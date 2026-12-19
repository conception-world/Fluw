use super::{Accounts, Entry, Provider, Window, now_secs};
use serde_json::{Value, json};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub const THROTTLE: Duration = Duration::from_secs(30);
pub const WATCH_EVERY: Duration = Duration::from_secs(15 * 60);
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(15);
pub const SILENT: &str = "The CLI didn't respond in time.";
pub const CLOSED: &str = "The CLI closed without responding.";
pub const CLAUDE_ID: &str = "fluw-usage";
pub const INIT_ID: &str = "fluw-init";
pub const CLAUDE_ARGS: [&str; 7] =
    ["--print", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--strict-mcp-config"];
const CLAUDE_WINDOWS: [(&str, &str); 4] = [
    ("five_hour", "5 hours"),
    ("seven_day", "Weekly (7 days)"),
    ("seven_day_opus", "Weekly · Opus"),
    ("seven_day_sonnet", "Weekly · Sonnet"),
];

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reading {
    pub email: Option<String>,
    pub plan: Option<String>,
    pub windows: Vec<Window>,
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn parse_iso(text: &str) -> Option<i64> {
    let (date, time) = text.split_once('T')?;
    let mut d = date.split('-');
    let (y, m, day) = (d.next()?.parse().ok()?, d.next()?.parse().ok()?, d.next()?.parse().ok()?);
    let (clock, offset) = if let Some(body) = time.strip_suffix('Z') {
        (body, 0)
    } else {
        let at = time.rfind(['+', '-']).filter(|&p| p > 0)?;
        let (hh, mm) = time[at + 1..].split_once(':')?;
        let secs = hh.parse::<i64>().ok()? * 3600 + mm.parse::<i64>().ok()? * 60;
        (&time[..at], if time.as_bytes()[at] == b'-' { -secs } else { secs })
    };
    let mut c = clock.split(':');
    let h: i64 = c.next()?.parse().ok()?;
    let mi: i64 = c.next()?.parse().ok()?;
    let s = c.next().map_or(Some(0.0), |s| s.parse::<f64>().ok())? as i64;
    Some(days_from_civil(y, m, day) * 86_400 + h * 3600 + mi * 60 + s - offset)
}

pub fn epoch_of(value: &Value) -> Option<i64> {
    match value {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)).map(|t| if t > 100_000_000_000 { t / 1000 } else { t }),
        Value::String(s) => parse_iso(s),
        _ => None,
    }
}

fn window(key: String, label: String, value: &Value, percent: &str, reset: &str) -> Option<Window> {
    let percent = value[percent].as_f64()?;
    Some(Window { key, label, percent, resets_at: epoch_of(&value[reset]), blocked: percent >= 100.0 })
}

pub fn claude_reading(msg: &Value) -> Result<Reading, String> {
    let response = &msg["response"];
    if response["subtype"] == "error" {
        return Err(response["error"].as_str().unwrap_or("Claude Code refused the request.").to_string());
    }
    let body = &response["response"];
    let limits = &body["rate_limits"];
    let make = |key: &str, label: &str, value: &Value| window(key.to_string(), label.to_string(), value, "utilization", "resets_at");
    let mut windows: Vec<Window> = CLAUDE_WINDOWS.iter().filter_map(|(key, label)| make(key, label, &limits[*key])).collect();
    for scoped in limits["model_scoped"].as_array().into_iter().flatten() {
        if let Some(name) = scoped["display_name"].as_str() {
            windows.extend(make(&format!("model:{name}"), &format!("{name} limit"), scoped));
        }
    }
    windows.extend(make("seven_day_oauth_apps", "Connected apps", &limits["seven_day_oauth_apps"]));
    if limits["extra_usage"]["is_enabled"] == true {
        windows.extend(make("extra_usage", "Extra usage", &limits["extra_usage"]));
    }
    let email = body["email"].as_str().or_else(|| body["account"]["email"].as_str()).map(String::from);
    Ok(Reading { email, plan: body["subscription_type"].as_str().map(String::from), windows })
}

pub fn claude_email(json_file: &Path) -> Option<String> {
    let text = fs::read_to_string(json_file).ok()?;
    let doc: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    doc["oauthAccount"]["emailAddress"].as_str().map(String::from)
}

pub fn duration_label(mins: Option<u64>) -> String {
    match mins {
        Some(300) => "5 hours".into(),
        Some(10080) => "Weekly (7 days)".into(),
        Some(1440) => "1 day".into(),
        Some(m) if m > 0 && m % 1440 == 0 => format!("{} days", m / 1440),
        Some(60) => "1 hour".into(),
        Some(m) if m > 0 && m % 60 == 0 => format!("{} hours", m / 60),
        Some(m) => format!("{m} min"),
        None => "Limit".into(),
    }
}

pub fn codex_reading(result: &Value, account: &Value) -> Reading {
    let main = &result["rateLimits"];
    let main_id = main["limitId"].as_str().unwrap_or("codex");
    let mut snapshots: Vec<(&str, &Value)> = vec![(main_id, main)];
    let mut others: Vec<(&str, &Value)> = result["rateLimitsByLimitId"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(id, s)| id.as_str() != main_id && s.is_object())
        .map(|(id, s)| (id.as_str(), s))
        .collect();
    others.sort_by_key(|(id, _)| *id);
    snapshots.extend(others);
    let mut windows = Vec::new();
    for (id, snapshot) in &snapshots {
        let extra = *id != main_id;
        let name = snapshot["limitName"].as_str().unwrap_or(id);
        let mut found: Vec<Window> = ["primary", "secondary"]
            .iter()
            .filter_map(|slot| {
                let value = &snapshot[*slot];
                let duration = duration_label(value["windowDurationMins"].as_u64());
                let (key, label) = if extra { (format!("{id}:{slot}"), format!("{name} · {duration}")) } else { (slot.to_string(), duration) };
                window(key, label, value, "usedPercent", "resetsAt")
            })
            .collect();
        if snapshot["rateLimitReachedType"].is_string()
            && let Some(top) = found.iter_mut().max_by(|a, b| a.percent.total_cmp(&b.percent))
        {
            top.blocked = true;
        }
        windows.extend(found);
    }
    let acct = &account["result"]["account"];
    let plan = main["planType"].as_str().or_else(|| acct["planType"].as_str());
    Reading { email: acct["email"].as_str().map(String::from), plan: plan.map(String::from), windows }
}

pub fn codex_refusal(error: &Value) -> Result<Reading, String> {
    if error["data"]["reason"] == "usageUnavailable" {
        return Ok(Reading::default());
    }
    Err(error["message"].as_str().unwrap_or("Codex refused the request.").to_string())
}

pub fn reading_from(provider: Provider, answer: &Value) -> Result<Reading, String> {
    match provider {
        Provider::Claude => claude_reading(answer),
        Provider::Codex if answer["limits"].get("result").is_some() => Ok(codex_reading(&answer["limits"]["result"], &answer["account"])),
        Provider::Codex => codex_refusal(&answer["limits"]["error"]),
    }
}

fn overlay(into: &mut Value, from: &Value) {
    for (key, value) in from.as_object().into_iter().flatten().filter(|(_, v)| !v.is_null()) {
        into[key.as_str()] = value.clone();
    }
}

pub fn codex_merge(raw: &mut Value, update: &Value) {
    let id = update["limitId"].as_str().unwrap_or("codex");
    if raw["rateLimits"]["limitId"].as_str().unwrap_or("codex") == id {
        overlay(&mut raw["rateLimits"], update);
    }
    if raw["rateLimitsByLimitId"].is_object() {
        overlay(&mut raw["rateLimitsByLimitId"][id], update);
    }
}

impl Entry {
    pub(super) fn apply(&mut self, reading: Reading, now: i64) {
        if reading.email.is_some() {
            self.email = reading.email;
        }
        if reading.plan.is_some() {
            self.plan = reading.plan;
        }
        self.windows = reading.windows;
        self.read_at = now;
    }
}

fn block(entry: &mut Entry, key: Option<&str>, resets: Option<i64>) -> bool {
    let mut changed = false;
    if let Some(key) = key {
        match entry.windows.iter_mut().find(|w| w.key == key) {
            Some(w) => {
                changed |= !w.blocked;
                w.blocked = true;
                w.percent = 100.0;
            }
            None => {
                entry.windows.push(Window { key: key.into(), label: key.into(), percent: 100.0, resets_at: resets, blocked: true });
                changed = true;
            }
        }
    }
    if resets.is_some() && entry.limited_until != resets {
        entry.limited_until = resets;
        changed = true;
    }
    changed
}

fn note_utilization(entry: &mut Entry, info: &Value) -> bool {
    let (Some(key), Some(raw)) = (info["rateLimitType"].as_str(), info["utilization"].as_f64()) else { return false };
    let percent = if raw <= 1.0 { raw * 100.0 } else { raw };
    let resets = epoch_of(&info["resetsAt"]);
    match entry.windows.iter_mut().find(|w| w.key == key) {
        Some(w) if w.percent == percent && (resets.is_none() || w.resets_at == resets) => return false,
        Some(w) => {
            w.percent = percent;
            w.blocked = percent >= 100.0;
            w.resets_at = resets.or(w.resets_at);
        }
        None => {
            let label = CLAUDE_WINDOWS.iter().find(|(k, _)| *k == key).map_or(key, |(_, l)| l);
            entry.windows.push(Window { key: key.into(), label: label.into(), percent, resets_at: resets, blocked: percent >= 100.0 });
        }
    }
    true
}

fn apply_live(entry: &mut Entry, msg: &Value, now: i64) -> bool {
    match entry.stored.provider {
        Provider::Claude if msg["type"] == "control_response" && msg["response"]["request_id"] == CLAUDE_ID => match claude_reading(msg) {
            Ok(reading) => {
                entry.apply(reading, now);
                true
            }
            Err(_) => false,
        },
        Provider::Claude if msg["type"] == "rate_limit_event" => {
            let info = &msg["rate_limit_info"];
            if info["status"] == "rejected" {
                block(entry, info["rateLimitType"].as_str(), epoch_of(&info["resetsAt"]))
            } else {
                note_utilization(entry, info)
            }
        }
        Provider::Codex if msg["method"] == "account/rateLimits/updated" => {
            codex_merge(&mut entry.raw, &msg["params"]["rateLimits"]);
            let reading = codex_reading(&entry.raw, &Value::Null);
            entry.apply(reading, now);
            true
        }
        Provider::Codex if msg["result"]["rateLimits"].is_object() => {
            entry.raw = msg["result"].clone();
            let reading = codex_reading(&entry.raw, &Value::Null);
            entry.apply(reading, now);
            true
        }
        _ => false,
    }
}

fn account_wide(kind: &Value) -> bool {
    kind.as_str().is_none_or(|k| super::FIVE_HOUR.contains(&k) || super::WEEKLY.contains(&k))
}

pub fn limit_hit(provider: Provider, msg: &Value) -> Option<Option<i64>> {
    match provider {
        Provider::Claude if msg["type"] == "rate_limit_event" && msg["rate_limit_info"]["status"] == "rejected" && account_wide(&msg["rate_limit_info"]["rateLimitType"]) => {
            Some(epoch_of(&msg["rate_limit_info"]["resetsAt"]))
        }
        Provider::Codex if msg["method"] == "account/rateLimits/updated" && msg["params"]["rateLimits"]["rateLimitReachedType"].is_string() => {
            let limits = &msg["params"]["rateLimits"];
            let top = ["primary", "secondary"]
                .iter()
                .map(|slot| &limits[*slot])
                .filter(|w| w.is_object())
                .max_by(|a, b| a["usedPercent"].as_f64().unwrap_or(0.0).total_cmp(&b["usedPercent"].as_f64().unwrap_or(0.0)));
            Some(top.and_then(|w| epoch_of(&w["resetsAt"])))
        }
        _ => None,
    }
}

pub fn observe(accounts: &Accounts, account: &str, msg: &Value) -> bool {
    let now = now_secs();
    let changed = accounts.with_entry(account, |entry| apply_live(entry, msg, now)).unwrap_or(false);
    if changed {
        accounts.emit();
    }
    changed
}

pub enum Step {
    Wait,
    Send(Vec<Value>),
    Done(Value),
}

pub fn claude_request() -> Value {
    json!({"type": "control_request", "request_id": CLAUDE_ID, "request": {"subtype": "get_usage", "skip_behaviors": true}})
}

pub fn claude_initialize() -> Value {
    json!({"type": "control_request", "request_id": INIT_ID, "request": {"subtype": "initialize"}})
}

pub fn codex_first() -> Value {
    json!({"id": 1, "method": "initialize", "params": {"clientInfo": {"name": "fluw", "title": "Fluw", "version": env!("CARGO_PKG_VERSION")}}})
}

fn claude_step(msg: &Value) -> Step {
    if msg["type"] != "control_response" {
        return Step::Wait;
    }
    match msg["response"]["request_id"].as_str() {
        Some(INIT_ID) => Step::Send(vec![claude_request()]),
        Some(CLAUDE_ID) => Step::Done(msg.clone()),
        _ => Step::Wait,
    }
}

fn codex_step() -> impl FnMut(&Value) -> Step {
    let mut account = Value::Null;
    move |msg| {
        if msg.get("method").is_some() {
            return Step::Wait;
        }
        match msg["id"].as_u64() {
            Some(1) if msg.get("error").is_some() => Step::Done(json!({"limits": msg})),
            Some(1) => Step::Send(vec![
                json!({"method": "initialized"}),
                json!({"id": 2, "method": "account/read", "params": {"refreshToken": false}}),
                json!({"id": 3, "method": "account/rateLimits/read", "params": {}}),
            ]),
            Some(2) => {
                account = msg.clone();
                Step::Wait
            }
            Some(3) => Step::Done(json!({"limits": msg, "account": account.clone()})),
            _ => Step::Wait,
        }
    }
}

fn put(stdin: &mut impl Write, value: &Value) -> Result<(), String> {
    writeln!(stdin, "{value}").and_then(|()| stdin.flush()).map_err(|_| CLOSED.to_string())
}

pub fn exchange(
    stdin: &mut impl Write,
    lines: &Receiver<String>,
    first: &Value,
    step: &mut impl FnMut(&Value) -> Step,
    timeout: Duration,
) -> Result<Value, String> {
    let deadline = Instant::now() + timeout;
    put(stdin, first)?;
    loop {
        let line = lines.recv_timeout(deadline.saturating_duration_since(Instant::now())).map_err(|e| match e {
            RecvTimeoutError::Timeout => SILENT.to_string(),
            RecvTimeoutError::Disconnected => CLOSED.to_string(),
        })?;
        let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
        match step(&msg) {
            Step::Wait => {}
            Step::Send(messages) => messages.iter().try_for_each(|m| put(stdin, m))?,
            Step::Done(answer) => return Ok(answer),
        }
    }
}

pub fn talk(mut cmd: Command, first: &Value, step: &mut impl FnMut(&Value) -> Step, timeout: Duration) -> Result<Value, String> {
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Couldn't open the CLI: {e}"))?;
    let (tx, rx) = mpsc::channel();
    let stdout = child.stdout.take();
    thread::spawn(move || {
        let Some(stdout) = stdout else { return };
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let answer = match child.stdin.take() {
        Some(mut stdin) => exchange(&mut stdin, &rx, first, step, timeout),
        None => Err(CLOSED.to_string()),
    };
    crate::process::kill_tree(child.id());
    let _ = child.kill();
    let _ = child.wait();
    answer
}

pub fn probe(provider: Provider, mut cmd: Command, timeout: Duration) -> Result<Value, String> {
    match provider {
        Provider::Claude => {
            cmd.args(CLAUDE_ARGS);
            talk(cmd, &claude_initialize(), &mut claude_step, timeout)
        }
        Provider::Codex => {
            cmd.arg("app-server");
            talk(cmd, &codex_first(), &mut codex_step(), timeout)
        }
    }
}

struct Release<'a> {
    accounts: &'a Accounts,
    id: &'a str,
}

impl Drop for Release<'_> {
    fn drop(&mut self) {
        self.accounts.with_entry(self.id, |e| e.busy = false);
    }
}

impl Accounts {
    pub(super) fn begin(&self, id: &str, force: bool, now: Instant) -> Option<Provider> {
        let logged_in = self.logged_in(id);
        let mut inner = self.lock();
        let entry = inner.iter_mut().find(|e| e.stored.id == id)?;
        let recent = entry.asked.is_some_and(|at| now.saturating_duration_since(at) < THROTTLE);
        if !logged_in || entry.busy || (!force && recent) {
            return None;
        }
        entry.asked = Some(now);
        entry.busy = true;
        Some(entry.stored.provider)
    }

    fn finish(&self, id: &str, provider: Provider, answer: Result<Value, String>, now: i64) {
        let email_file = self.claude_json(id);
        self.with_entry(id, |entry| {
            entry.busy = false;
            let Ok(answer) = answer else {
                entry.read_at = now;
                return;
            };
            match reading_from(provider, &answer) {
                Ok(mut reading) => {
                    if provider == Provider::Codex && answer["limits"].get("result").is_some() {
                        entry.raw = answer["limits"]["result"].clone();
                    }
                    if reading.email.is_none() && entry.email.is_none() {
                        reading.email = email_file.as_deref().and_then(claude_email);
                    }
                    entry.apply(reading, now);
                }
                Err(_) => entry.read_at = now,
            }
        });
    }

    pub fn refresh_with(
        self: &Arc<Self>,
        id: &str,
        force: bool,
        make: impl FnOnce(&Accounts, &str) -> Result<Command, String> + Send + 'static,
    ) -> Option<JoinHandle<()>> {
        let provider = self.begin(id, force, Instant::now())?;
        let this = self.clone();
        let id = id.to_string();
        Some(thread::spawn(move || {
            let guard = Release { accounts: &this, id: &id };
            let answer = make(&this, &id).and_then(|cmd| probe(provider, cmd, PROBE_TIMEOUT));
            this.finish(&id, provider, answer, now_secs());
            drop(guard);
            this.emit();
        }))
    }

    pub fn refresh(self: &Arc<Self>, id: &str, force: bool) -> Option<JoinHandle<()>> {
        self.refresh_with(id, force, |accounts, id| accounts.probe_command(id))
    }

    pub fn refresh_all(self: &Arc<Self>, force: bool) {
        let ids: Vec<String> = self.lock().iter().map(|e| e.stored.id.clone()).collect();
        for id in ids {
            self.refresh(&id, force);
        }
    }
}

#[cfg(test)]
pub(crate) fn fake(name: &str, tmp: &Path, extra: &[(&str, &str)]) -> Command {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures").join(name).join(format!("{name}.mjs"));
    let mut cmd = Command::new("node");
    cmd.arg(script).env("TMP", tmp).env("TEMP", tmp).env("TMPDIR", tmp).envs(extra.iter().copied());
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(body: Value) -> Value {
        json!({"type": "control_response", "response": {"subtype": "success", "request_id": "fluw-usage", "response": body}})
    }

    fn rows(r: &Reading) -> Vec<(&str, &str, f64, bool)> {
        r.windows.iter().map(|w| (w.key.as_str(), w.label.as_str(), w.percent, w.blocked)).collect()
    }

    fn snapshot(id: &str, name: Option<&str>, primary: f64, secondary: f64) -> Value {
        json!({
            "limitId": id, "limitName": name, "normalModelSlug": null,
            "primary": {"usedPercent": primary, "windowDurationMins": 300, "resetsAt": 1796410800},
            "secondary": {"usedPercent": secondary, "windowDurationMins": 10080, "resetsAt": 1796785200},
            "credits": null, "individualLimit": null, "spendControlReached": null, "planType": "plus", "rateLimitReachedType": null
        })
    }

    #[test]
    fn iso_dates_become_epoch_seconds() {
        assert_eq!(parse_iso("2026-12-04T19:00:00Z"), Some(1_796_410_800));
        assert_eq!(parse_iso("2026-12-04T19:00:00.250Z"), Some(1_796_410_800));
        assert_eq!(parse_iso("2026-12-04T16:00:00-03:00"), Some(1_796_410_800));
        assert_eq!(parse_iso("2026-12-04T20:30:00+01:30"), Some(1_796_410_800));
        assert_eq!(parse_iso("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_iso("tomorrow"), None);
        assert_eq!(epoch_of(&json!(1_796_410_800)), Some(1_796_410_800));
        assert_eq!(epoch_of(&json!(1_796_410_800_000_i64)), Some(1_796_410_800));
        assert_eq!(epoch_of(&Value::Null), None);
    }

    #[test]
    fn claude_windows_in_order_with_labels() {
        let w = |p: f64| json!({"utilization": p, "utilization_precise": p, "resets_at": "2026-12-04T19:00:00Z"});
        let r = claude_reading(&reply(json!({
            "session": {}, "subscription_type": "max", "rate_limits_available": true, "behaviors": null,
            "rate_limits": {
                "seven_day_oauth_apps": w(5.0), "seven_day_sonnet": w(30.0), "seven_day_opus": w(20.0),
                "seven_day": w(85.0), "five_hour": w(42.4),
                "model_scoped": [
                    {"display_name": "Fable", "utilization": 100, "resets_at": null},
                    {"display_name": "Vazio", "utilization": null, "resets_at": null}
                ],
                "extra_usage": {"is_enabled": true, "monthly_limit": 50, "used_credits": 10, "utilization": 20}
            }
        })))
        .unwrap();
        assert_eq!(r.plan.as_deref(), Some("max"));
        assert_eq!(
            rows(&r),
            [
                ("five_hour", "5 hours", 42.4, false),
                ("seven_day", "Weekly (7 days)", 85.0, false),
                ("seven_day_opus", "Weekly · Opus", 20.0, false),
                ("seven_day_sonnet", "Weekly · Sonnet", 30.0, false),
                ("model:Fable", "Fable limit", 100.0, true),
                ("seven_day_oauth_apps", "Connected apps", 5.0, false),
                ("extra_usage", "Extra usage", 20.0, false),
            ]
        );
        assert_eq!(r.windows[0].resets_at, Some(1_796_410_800));
        assert_eq!(r.windows[4].resets_at, None);
    }

    #[test]
    fn claude_without_plan_limits_or_refused() {
        let api = claude_reading(&reply(json!({"subscription_type": null, "rate_limits_available": false, "rate_limits": null}))).unwrap();
        assert_eq!((api.plan, api.windows.len()), (None, 0));
        let partial = claude_reading(&reply(json!({
            "subscription_type": "pro", "rate_limits_available": true,
            "rate_limits": {"five_hour": null, "seven_day": {"utilization": null, "resets_at": null}, "extra_usage": {"is_enabled": false, "utilization": 0}}
        })))
        .unwrap();
        assert!(partial.windows.is_empty());
        let refused = claude_reading(&json!({"type": "control_response", "response": {
            "subtype": "error", "request_id": "fluw-usage", "error": "Unknown control request subtype: get_usage"
        }}));
        assert_eq!(refused.unwrap_err(), "Unknown control request subtype: get_usage");
        let named = claude_reading(&reply(json!({"subscription_type": "pro", "account": {"email": "ma@example.com"}}))).unwrap();
        assert_eq!(named.email.as_deref(), Some("ma@example.com"));
    }

    #[test]
    fn codex_main_limit_uses_plain_keys_and_extra_limits_are_prefixed() {
        let one = codex_reading(&json!({"rateLimits": snapshot("codex", None, 25.0, 60.0), "rateLimitsByLimitId": null}), &Value::Null);
        assert_eq!(one.plan.as_deref(), Some("plus"));
        assert_eq!(rows(&one), [("primary", "5 hours", 25.0, false), ("secondary", "Weekly (7 days)", 60.0, false)]);
        assert_eq!(one.windows[0].resets_at, Some(1_796_410_800));
        let mut spark = snapshot("codex_spark", Some("GPT-Spark"), 99.5, 40.0);
        spark["rateLimitReachedType"] = json!("rate_limit_reached");
        let many = codex_reading(
            &json!({
                "rateLimits": snapshot("codex", None, 25.0, 60.0),
                "rateLimitsByLimitId": {"codex_spark": spark, "codex": snapshot("codex", None, 25.0, 60.0)}
            }),
            &json!({"id": 2, "result": {"account": {"type": "chatgpt", "email": "ma@example.com", "planType": "pro"}}}),
        );
        assert_eq!(
            rows(&many),
            [
                ("primary", "5 hours", 25.0, false),
                ("secondary", "Weekly (7 days)", 60.0, false),
                ("codex_spark:primary", "GPT-Spark · 5 hours", 99.5, true),
                ("codex_spark:secondary", "GPT-Spark · Weekly (7 days)", 40.0, false),
            ]
        );
        assert_eq!(many.email.as_deref(), Some("ma@example.com"));
        assert_eq!(many.plan.as_deref(), Some("plus"));
    }

    #[test]
    fn codex_labels_follow_the_window_length() {
        let labels: Vec<String> =
            [Some(300), Some(10080), Some(60), Some(120), Some(1440), Some(4320), Some(45), None].into_iter().map(duration_label).collect();
        assert_eq!(labels, ["5 hours", "Weekly (7 days)", "1 hour", "2 hours", "1 day", "3 days", "45 min", "Limit"]);
    }

    #[test]
    fn codex_refusals() {
        assert_eq!(codex_refusal(&json!({"code": -32600, "message": "usage unavailable", "data": {"reason": "usageUnavailable"}})), Ok(Reading::default()));
        assert_eq!(codex_refusal(&json!({"code": -32603, "message": "gateway caiu"})).unwrap_err(), "gateway caiu");
    }

    #[test]
    fn codex_updates_merge_into_the_last_read() {
        let mut raw = json!({"rateLimits": snapshot("codex", None, 25.0, 60.0), "rateLimitsByLimitId": {"codex": snapshot("codex", None, 25.0, 60.0)}});
        codex_merge(&mut raw, &json!({
            "limitId": "codex", "limitName": null, "secondary": null, "planType": null,
            "primary": {"usedPercent": 31, "windowDurationMins": 300, "resetsAt": 1796410800}
        }));
        assert_eq!(raw["rateLimits"]["primary"]["usedPercent"], 31);
        assert_eq!(raw["rateLimits"]["secondary"]["usedPercent"], 60.0);
        assert_eq!(raw["rateLimits"]["planType"], "plus");
        codex_merge(&mut raw, &json!({"limitId": "codex_spark", "primary": {"usedPercent": 5, "windowDurationMins": 300, "resetsAt": null}}));
        assert_eq!(raw["rateLimits"]["primary"]["usedPercent"], 31);
        let mut fresh = Value::Null;
        codex_merge(&mut fresh, &json!({"limitId": null, "planType": "pro", "primary": {"usedPercent": 12, "windowDurationMins": 300, "resetsAt": null}}));
        let r = codex_reading(&fresh, &Value::Null);
        assert_eq!(rows(&r), [("primary", "5 hours", 12.0, false)]);
        assert_eq!(r.plan.as_deref(), Some("pro"));
    }

    fn lines(list: &[&str]) -> Receiver<String> {
        let (tx, rx) = mpsc::channel();
        for line in list {
            tx.send(line.to_string()).unwrap();
        }
        rx
    }

    fn written(stdin: Vec<u8>) -> Vec<Value> {
        String::from_utf8(stdin).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }

    #[test]
    fn claude_talk_waits_for_initialize_then_asks_once() {
        let rx = lines(&[
            r#"{"type":"control_response","response":{"subtype":"success","request_id":"fluw-init","response":{}}}"#,
            r#"{"type":"system","subtype":"init","session_id":"s"}"#,
            "não é json",
            r#"{"type":"control_response","response":{"subtype":"success","request_id":"fluw-usage","response":{"subscription_type":"pro"}}}"#,
        ]);
        let mut stdin = Vec::<u8>::new();
        let answer = exchange(&mut stdin, &rx, &claude_initialize(), &mut claude_step, Duration::from_secs(1)).unwrap();
        assert_eq!(answer["response"]["response"]["subscription_type"], "pro");
        assert_eq!(written(stdin), [claude_initialize(), claude_request()]);
        assert_eq!(
            claude_request(),
            json!({"type": "control_request", "request_id": "fluw-usage", "request": {"subtype": "get_usage", "skip_behaviors": true}})
        );
    }

    #[test]
    fn codex_talk_initializes_reads_the_account_then_the_limits() {
        let rx = lines(&[
            r#"{"id":1,"result":{"userAgent":"codex"}}"#,
            r#"{"method":"account/updated","params":{}}"#,
            r#"{"id":2,"result":{"account":{"type":"chatgpt","email":"ma@example.com","planType":"plus"}}}"#,
            r#"{"id":3,"result":{"rateLimits":{"limitId":"codex","primary":{"usedPercent":25,"windowDurationMins":300,"resetsAt":1796410800}}}}"#,
        ]);
        let mut stdin = Vec::<u8>::new();
        let answer = exchange(&mut stdin, &rx, &codex_first(), &mut codex_step(), Duration::from_secs(1)).unwrap();
        let methods: Vec<String> = written(stdin).iter().map(|m| m["method"].as_str().unwrap().to_string()).collect();
        assert_eq!(methods, ["initialize", "initialized", "account/read", "account/rateLimits/read"]);
        let r = reading_from(Provider::Codex, &answer).unwrap();
        assert_eq!((r.email.as_deref(), r.plan.as_deref(), r.windows.len()), (Some("ma@example.com"), Some("plus"), 1));
        let refused = lines(&[r#"{"id":1,"error":{"code":-32600,"message":"sem login"}}"#]);
        let answer = exchange(&mut Vec::<u8>::new(), &refused, &codex_first(), &mut codex_step(), Duration::from_secs(1)).unwrap();
        assert_eq!(reading_from(Provider::Codex, &answer).unwrap_err(), "sem login");
    }

    #[test]
    fn an_old_codex_without_account_read_still_gives_limits() {
        let rx = lines(&[
            r#"{"id":1,"result":{}}"#,
            r#"{"id":2,"error":{"code":-32601,"message":"unknown"}}"#,
            r#"{"id":3,"result":{"rateLimits":{"limitId":"codex","planType":"plus","primary":{"usedPercent":25,"windowDurationMins":300,"resetsAt":null}}}}"#,
        ]);
        let answer = exchange(&mut Vec::<u8>::new(), &rx, &codex_first(), &mut codex_step(), Duration::from_secs(1)).unwrap();
        let r = reading_from(Provider::Codex, &answer).unwrap();
        assert_eq!((r.email, r.plan.as_deref(), r.windows.len()), (None, Some("plus"), 1));
    }

    #[test]
    fn silence_and_early_exit_end_the_talk() {
        let (tx, rx) = mpsc::channel::<String>();
        let quiet = exchange(&mut Vec::<u8>::new(), &rx, &claude_initialize(), &mut claude_step, Duration::from_millis(50));
        assert_eq!(quiet.unwrap_err(), SILENT);
        drop(tx);
        let gone = exchange(&mut Vec::<u8>::new(), &rx, &claude_initialize(), &mut claude_step, Duration::from_secs(1));
        assert_eq!(gone.unwrap_err(), CLOSED);
    }

    #[test]
    fn probe_asks_the_fake_claude_without_a_message() {
        let tmp = tempfile::tempdir().unwrap();
        let stdin = tmp.path().join("stdin.jsonl");
        let cmd = fake("fake-claude", tmp.path(), &[("FAKE_STDIN", stdin.to_str().unwrap()), ("CLAUDE_CONFIG_DIR", "C:/conta")]);
        let r = claude_reading(&probe(Provider::Claude, cmd, Duration::from_secs(20)).unwrap()).unwrap();
        assert_eq!(r.plan.as_deref(), Some("max"));
        assert_eq!(
            rows(&r),
            [("five_hour", "5 hours", 41.0, false), ("seven_day", "Weekly (7 days)", 85.0, false), ("model:Fable", "Fable limit", 100.0, true)]
        );
        let args: Vec<String> = serde_json::from_str(&fs::read_to_string(tmp.path().join("fake-args.json")).unwrap()).unwrap();
        assert_eq!(args, CLAUDE_ARGS);
        assert_eq!(fs::read_to_string(tmp.path().join("fake-config-dir.txt")).unwrap(), "C:/conta");
        let sent: Vec<Value> = fs::read_to_string(&stdin).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert_eq!(sent, [claude_initialize(), claude_request()]);
    }

    #[test]
    fn a_panicking_probe_frees_the_account() {
        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("home");
        fs::create_dir_all(home.join(".claude")).unwrap();
        fs::write(home.join(".claude").join(".credentials.json"), "x").unwrap();
        let homes = crate::accounts::Homes::new(home.clone(), home.join(".codex"));
        let accounts = Arc::new(Accounts::new(root.path().join("data"), homes));
        let handle = accounts.refresh_with("claude", true, |_, _| panic!("boom")).unwrap();
        assert!(handle.join().is_err());
        assert!(!accounts.lock().iter().any(|e| e.busy));
    }

    #[test]
    fn a_silent_claude_times_out_and_is_closed() {
        let tmp = tempfile::tempdir().unwrap();
        let start = Instant::now();
        let err = probe(Provider::Claude, fake("fake-claude", tmp.path(), &[("FAKE_USAGE", "mudo")]), Duration::from_secs(2)).unwrap_err();
        assert_eq!(err, SILENT);
        assert!(start.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn limit_hit_reads_only_a_rejection_and_its_reset() {
        let event = |status: &str, resets: Value| json!({"type": "rate_limit_event", "rate_limit_info": {"status": status, "rateLimitType": "five_hour", "resetsAt": resets}});
        assert_eq!(limit_hit(Provider::Claude, &event("rejected", json!(1796410800))), Some(Some(1796410800)));
        assert_eq!(limit_hit(Provider::Claude, &event("rejected", Value::Null)), Some(None));
        assert_eq!(limit_hit(Provider::Claude, &event("allowed_warning", json!(1))), None);
        let typed = |kind: Value| json!({"type": "rate_limit_event", "rate_limit_info": {"status": "rejected", "rateLimitType": kind, "resetsAt": 5}});
        assert_eq!(limit_hit(Provider::Claude, &typed(json!("seven_day"))), Some(Some(5)));
        assert_eq!(limit_hit(Provider::Claude, &typed(Value::Null)), Some(Some(5)));
        assert_eq!(limit_hit(Provider::Claude, &typed(json!("seven_day_opus"))), None);
        assert_eq!(limit_hit(Provider::Claude, &typed(json!("seven_day_sonnet"))), None);
        assert_eq!(limit_hit(Provider::Codex, &event("rejected", json!(1))), None);
        let update = |reached: Value| json!({"method": "account/rateLimits/updated", "params": {"rateLimits": {
            "primary": {"usedPercent": 100, "resetsAt": 1796410800}, "secondary": {"usedPercent": 60, "resetsAt": 1796785200}, "rateLimitReachedType": reached}}});
        assert_eq!(limit_hit(Provider::Codex, &update(json!("rate_limit_reached"))), Some(Some(1796410800)));
        assert_eq!(limit_hit(Provider::Codex, &update(Value::Null)), None);
        assert_eq!(limit_hit(Provider::Claude, &update(json!("x"))), None);
    }

    #[test]
    fn allowed_events_record_the_window_utilization() {
        let accounts = Accounts::new(tempfile::tempdir().unwrap().keep(), crate::accounts::Homes::new("h".into(), "c".into()));
        let event = |status: &str, utilization: f64| json!({"type": "rate_limit_event", "rate_limit_info": {"status": status, "rateLimitType": "five_hour", "utilization": utilization, "resetsAt": 1796410800}});
        assert!(observe(&accounts, "claude", &event("allowed_warning", 0.92)));
        let w = accounts.list()[0].windows.clone();
        assert_eq!((w[0].key.as_str(), w[0].percent, w[0].blocked, w[0].resets_at), ("five_hour", 92.0, false, Some(1796410800)));
        assert!(!observe(&accounts, "claude", &event("allowed", 0.92)));
        assert!(observe(&accounts, "claude", &event("allowed", 45.0)));
        assert_eq!(accounts.list()[0].windows[0].percent, 45.0);
        assert!(!observe(&accounts, "claude", &json!({"type": "rate_limit_event", "rate_limit_info": {"status": "allowed"}})));
    }
}
