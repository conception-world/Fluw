use super::claude::{self, Attachment};
use super::launch::{self, FreeCtx, Protocol};
use super::runtime::{Core, Proc, lock, proc_key};
use std::collections::HashMap;
use std::sync::Mutex;
use crate::accounts::usage as account_usage;
use crate::accounts::{Account, Accounts, Exhaustion, Provider};
use crate::chats::ChatMeta;
use crate::settings::{AllOut, Settings};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;

pub type SettingsSource = Arc<dyn Fn() -> Settings + Send + Sync>;

pub(super) struct Pool {
    pub accounts: Arc<Accounts>,
    pub settings: SettingsSource,
}

const LIMIT_GUESS_SECS: i64 = 5 * 3600;
const CONTINUE: &str = "Continue where you stopped: ";

pub(super) fn provider_for(operator: &str) -> Option<Provider> {
    match operator {
        "claude" => Some(Provider::Claude),
        "codex" => Some(Provider::Codex),
        _ => None,
    }
}

fn str_field(value: &Value, key: &str) -> String {
    value.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
}

#[derive(Default)]
pub(super) struct Switching(Mutex<HashMap<String, bool>>);

impl Switching {
    pub(super) fn begin(&self, key: &str) {
        lock(&self.0).insert(key.to_string(), false);
    }

    pub(super) fn end(&self, key: &str) {
        lock(&self.0).remove(key);
    }

    pub(super) fn active(&self, key: &str) -> bool {
        lock(&self.0).contains_key(key)
    }

    pub(super) fn request_stop(&self, key: &str) -> bool {
        lock(&self.0).get_mut(key).map(|stopped| *stopped = true).is_some()
    }

    pub(super) fn stopped(&self, key: &str) -> bool {
        lock(&self.0).get(key).copied().unwrap_or(false)
    }
}

struct Ctx<'a> {
    project: &'a str,
    id: &'a str,
    pool: &'a Pool,
    provider: Provider,
    join: bool,
}

impl Core {
    pub(super) fn pool(&self) -> Option<Arc<Pool>> {
        lock(&self.pool).clone()
    }

    fn free_ready(&self) -> Option<FreeCtx> {
        self.free_ctx().ok().filter(|f| f.endpoint.is_some() && f.has_key)
    }

    pub(super) fn provider_of(&self, pool: &Pool, meta: &ChatMeta) -> Option<Provider> {
        match meta.operator.as_str() {
            "free" if meta.fallback => Some(meta.account.as_deref().and_then(|a| pool.accounts.account(a)).map_or(Provider::Claude, |a| a.provider)),
            operator => provider_for(operator),
        }
    }

    pub(super) fn account_of(&self, pool: &Pool, meta: &ChatMeta, provider: Provider) -> String {
        meta.account
            .clone()
            .filter(|a| pool.accounts.account(a).is_some_and(|a| a.provider == provider))
            .or_else(|| pool.accounts.next_for(provider, None, &(pool.settings)()).map(|a| a.id))
            .unwrap_or_else(|| provider.as_str().to_string())
    }

    fn label_of(&self, pool: &Pool, id: &str) -> String {
        pool.accounts.account(id).map_or_else(|| id.to_string(), |a| a.label)
    }

    fn last_user(&self, project: &str, id: &str) -> (String, Vec<Attachment>) {
        self.chats
            .transcript(project, id)
            .iter()
            .rev()
            .find(|l| l["type"] == "fluw_user")
            .map(|l| (str_field(l, "text"), serde_json::from_value(l["attachments"].clone()).unwrap_or_default()))
            .unwrap_or_default()
    }

    fn leave(&self, project: &str, id: &str, join: bool) {
        let key = proc_key(project, id);
        self.close_where(join, false, |p| proc_key(&p.project, &p.id) == key);
    }

    fn carry_summary(&self, project: &str, id: &str, from: &str) -> Result<(), String> {
        let file = self.chats.dir(project, id)?.join(super::runtime::HANDOFF);
        match launch::handoff_from(&self.chats.transcript(project, id), from) {
            Some(text) => fs::write(&file, text).map_err(|e| e.to_string())?,
            None => {
                let _ = fs::remove_file(&file);
            }
        }
        self.update_meta(project, id, |m| {
            m.session_id = None;
            m.active_model = String::new();
            m.context_tokens = 0;
            m.context_window = 0;
        })
        .map(|_| ())
    }

    fn carry_session(&self, c: &Ctx, from_label: &str, source: &Path, target: &Path) -> Result<(), String> {
        let Some(session) = self.chats.get(c.project, c.id)?.session_id else { return Ok(()) };
        let copied = match c.provider {
            Provider::Claude => launch::copy_claude_session(source, target, c.project, &session),
            Provider::Codex => launch::copy_codex_rollout(source, target, &session),
        };
        if copied.is_err() {
            self.note(c.project, c.id, json!({"type": "fluw_account", "kind": "summary", "from": from_label}));
            return self.carry_summary(c.project, c.id, from_label);
        }
        if c.provider == Provider::Codex {
            if let Some(text) = launch::handoff_from(&self.chats.transcript(c.project, c.id), from_label) {
                lock(&self.carry).insert(proc_key(c.project, c.id), text);
            }
        }
        Ok(())
    }

    fn switch_account(&self, c: &Ctx, from: &str, to: &Account, why: &Exhaustion) -> Result<(), String> {
        c.pool.accounts.prepare(&to.id)?;
        self.leave(c.project, c.id, c.join);
        let from_label = self.label_of(c.pool, from);
        if let (Some(source), Some(target)) = (c.pool.accounts.config_dir(from), c.pool.accounts.config_dir(&to.id)) {
            self.carry_session(c, &from_label, &source, &target)?;
        }
        self.update_meta(c.project, c.id, |m| m.account = Some(to.id.clone()))?;
        self.note(
            c.project,
            c.id,
            json!({
                "type": "fluw_account", "kind": "switched", "from": from_label, "to": to.label,
                "hit": why.hit, "weekly": why.weekly, "percent": why.percent, "resetsAt": why.resets_at
            }),
        );
        Ok(())
    }

    fn fall_to_free(&self, c: &Ctx, from: &str, free: &FreeCtx) -> Result<(), String> {
        self.leave(c.project, c.id, c.join);
        let from_label = self.label_of(c.pool, from);
        match (c.provider, c.pool.accounts.config_dir(from)) {
            (Provider::Claude, Some(dir)) => self.carry_session(c, &from_label, &dir, &free.config_dir)?,
            _ => self.carry_summary(c.project, c.id, &from_label)?,
        }
        self.update_meta(c.project, c.id, |m| {
            m.operator = "free".into();
            m.fallback = true;
            m.account = Some(from.to_string());
            m.active_model = String::new();
        })
        .map(|_| ())
    }

    fn come_back(&self, c: &Ctx, to: &Account) -> Result<(), String> {
        c.pool.accounts.prepare(&to.id)?;
        self.leave(c.project, c.id, true);
        match (c.provider, self.free_ctx().ok(), c.pool.accounts.config_dir(&to.id)) {
            (Provider::Claude, Some(free), Some(target)) => self.carry_session(c, "Free models", &free.config_dir, &target)?,
            _ => self.carry_summary(c.project, c.id, "Free models")?,
        }
        self.update_meta(c.project, c.id, |m| {
            m.operator = c.provider.as_str().into();
            m.fallback = false;
            m.account = Some(to.id.clone());
            m.active_model = String::new();
            m.lead = m.lead && c.provider != Provider::Codex;
        })?;
        self.note(c.project, c.id, json!({"type": "fluw_account", "kind": "back", "to": to.label}));
        Ok(())
    }

    fn already_told(&self, c: &Ctx, free: bool) -> bool {
        for line in self.chats.transcript(c.project, c.id).iter().rev() {
            match line["type"].as_str() {
                Some("fluw_user") => return false,
                Some("fluw_account") => return line["kind"] == "allOut" && line["free"] == free,
                _ => {}
            }
        }
        false
    }

    fn all_out(&self, c: &Ctx, from: &str, settings: &Settings) -> Result<bool, String> {
        let free = Some(&settings.when_all_out).filter(|w| **w == AllOut::Free).and_then(|_| self.free_ready());
        if !self.already_told(c, free.is_some()) {
            self.note(
                c.project,
                c.id,
                json!({
                    "type": "fluw_account", "kind": "allOut", "provider": c.provider.display(),
                    "free": free.is_some(), "resetsAt": c.pool.accounts.first_reset(c.provider, settings)
                }),
            );
        }
        match free {
            Some(free) => self.fall_to_free(c, from, &free).map(|_| true),
            None => Ok(false),
        }
    }

    pub(super) fn route(&self, project: &str, id: &str) -> Result<(), String> {
        self.route_with(project, id, |_| {})
    }

    pub(super) fn route_under(&self, project: &str, id: &str, ceiling: u32) -> Result<(), String> {
        self.route_with(project, id, |s| {
            s.switch_at.five_hour = s.switch_at.five_hour.min(ceiling);
            s.switch_at.weekly = s.switch_at.weekly.min(ceiling);
            s.when_all_out = AllOut::Wait;
        })
    }

    fn route_with(&self, project: &str, id: &str, adjust: impl FnOnce(&mut Settings)) -> Result<(), String> {
        let Some(pool) = self.pool() else { return Ok(()) };
        let meta = self.chats.get(project, id)?;
        if meta.status == "running" || meta.status == "waiting" {
            return Ok(());
        }
        let Some(provider) = self.provider_of(&pool, &meta) else { return Ok(()) };
        let mut settings = (pool.settings)();
        adjust(&mut settings);
        let c = Ctx { project, id, pool: &pool, provider, join: true };
        let out = |from: &str| match self.all_out(&c, from, &settings)? {
            true => Ok(()),
            false => Err(format!("Every {} account is at its limit", provider.display())),
        };
        if meta.fallback {
            if let Some(next) = pool.accounts.next_for(provider, None, &settings) {
                self.come_back(&c, &next)?;
            }
            return Ok(());
        }
        let current = meta.account.clone().filter(|a| pool.accounts.account(a).is_some_and(|a| a.provider == provider));
        let Some(current) = current else {
            return match pool.accounts.next_for(provider, None, &settings) {
                Some(first) => self.update_meta(project, id, |m| m.account = Some(first.id.clone())).map(|_| ()),
                None if pool.accounts.list().iter().any(|a| a.provider == provider && a.logged_in) => out(provider.as_str()),
                None => Ok(()),
            };
        };
        let Some(why) = pool.accounts.exhaustion(&current, &settings) else { return Ok(()) };
        match pool.accounts.next_for(provider, Some(&current), &settings) {
            Some(next) => self.switch_account(&c, &current, &next, &why),
            None if why.hit => out(&current),
            None => Ok(()),
        }
    }

    pub(super) fn watch_limit(self: &Arc<Self>, proc: &Proc, provider: Provider, account: &str, line: &Value) {
        let Some(pool) = self.pool() else { return };
        account_usage::observe(&pool.accounts, account, line);
        if let Some(until) = account_usage::limit_hit(provider, line) {
            self.rotate(proc, &pool, provider, account, until);
        }
    }

    fn rotate(self: &Arc<Self>, proc: &Proc, pool: &Pool, provider: Provider, account: &str, until: Option<i64>) {
        if proc.replaced.swap(true, Ordering::SeqCst) {
            return;
        }
        let until = until.unwrap_or_else(|| crate::accounts::now_secs() + LIMIT_GUESS_SECS);
        pool.accounts.mark_limited(account, until);
        let (project, id) = (proc.project.as_str(), proc.id.as_str());
        let c = Ctx { project, id, pool, provider, join: false };
        let key = proc_key(project, id);
        let resume = self.chats.get(project, id).is_ok_and(|m| matches!(m.status.as_str(), "running" | "waiting" | "error"));
        self.switching.begin(&key);
        if let Err(e) = self.rotate_inner(&c, account, until, resume) {
            self.leave(project, id, false);
            self.note(project, id, json!({"type": "fluw_error", "text": e}));
            self.note(project, id, json!({"type": "fluw_exit"}));
        }
        self.switching.end(&key);
    }

    fn stopped(&self, c: &Ctx) -> bool {
        self.switching.stopped(&proc_key(c.project, c.id))
    }

    fn rotate_inner(self: &Arc<Self>, c: &Ctx, account: &str, until: i64, resume: bool) -> Result<(), String> {
        let settings = (c.pool.settings)();
        let (text, files) = self.last_user(c.project, c.id);
        let why = c.pool.accounts.exhaustion(account, &settings).unwrap_or(Exhaustion { weekly: false, percent: 100.0, hit: true, resets_at: Some(until) });
        let moved = match c.pool.accounts.next_for(c.provider, Some(account), &settings) {
            Some(next) => self.switch_account(c, account, &next, &why).map(|_| true)?,
            None => self.all_out(c, account, &settings)?,
        };
        if !moved {
            self.leave(c.project, c.id, false);
            self.note(c.project, c.id, json!({"type": "fluw_exit"}));
            return Ok(());
        }
        if !resume || self.stopped(c) {
            return Ok(());
        }
        let handoff_file = self.chats.dir(c.project, c.id)?.join(super::runtime::HANDOFF);
        let said = format!("{}{CONTINUE}{text}", fs::read_to_string(&handoff_file).unwrap_or_default());
        if self.resend(c.project, c.id, &said, &files)? {
            let _ = fs::remove_file(handoff_file);
        }
        Ok(())
    }

    fn resend(self: &Arc<Self>, project: &str, id: &str, said: &str, files: &[Attachment]) -> Result<bool, String> {
        let key = proc_key(project, id);
        let proc = self.ensure(project, id, true)?;
        let messages = match proc.protocol {
            Protocol::Claude => vec![claude::user(said, files)?],
            Protocol::Codex => lock(&proc.codex).say(said, files),
        };
        if self.switching.stopped(&key) {
            self.leave(project, id, false);
            return Ok(false);
        }
        for message in &messages {
            self.write(&proc, message)?;
        }
        Ok(true)
    }

    pub(super) fn watch_model(self: &Arc<Self>, proc: &Proc, line: &Value) {
        if proc.free_url.is_none() || !model_unavailable(line) {
            return;
        }
        let Ok(meta) = self.chats.get(&proc.project, &proc.id) else { return };
        let Some(model) = launch::free_model(&meta).filter(|_| meta.operator == "free").map(str::to_string) else { return };
        if proc.replaced.swap(true, Ordering::SeqCst) {
            return;
        }
        let (project, id) = (proc.project.as_str(), proc.id.as_str());
        let key = proc_key(project, id);
        let resume = matches!(meta.status.as_str(), "running" | "waiting" | "error");
        self.switching.begin(&key);
        if let Err(e) = self.fall_to_auto(project, id, &model, resume) {
            self.leave(project, id, false);
            self.note(project, id, json!({"type": "fluw_error", "text": e}));
            self.note(project, id, json!({"type": "fluw_exit"}));
        }
        self.switching.end(&key);
    }

    fn fall_to_auto(self: &Arc<Self>, project: &str, id: &str, model: &str, resume: bool) -> Result<(), String> {
        let (text, files) = self.last_user(project, id);
        let name = self.free_name(model).unwrap_or_else(|| model.to_string());
        self.note(project, id, json!({"type": "fluw_account", "kind": "freeAuto", "model": model, "name": name}));
        self.update_meta(project, id, |m| m.model = String::new())?;
        self.leave(project, id, false);
        if !resume || self.switching.stopped(&proc_key(project, id)) {
            return Ok(());
        }
        self.update_meta(project, id, |m| m.status = "running".into())?;
        if !self.resend(project, id, &text, &files)? {
            self.note(project, id, json!({"type": "fluw_exit"}));
        }
        Ok(())
    }
}

const MODEL_GONE: [(u64, &str); 3] = [(404, "not_found_error"), (429, "rate_limit_error"), (503, "overloaded_error")];

pub(super) fn model_unavailable(line: &Value) -> bool {
    line["type"] == "result"
        && line["is_error"] == true
        && MODEL_GONE.iter().any(|(status, kind)| line["api_error_status"] == *status && line["api_error_type"] == *kind)
}

#[cfg(test)]
mod tests {
    use super::{Switching, model_unavailable};
    use serde_json::json;

    #[test]
    fn only_the_router_saying_the_model_is_gone_or_out_counts_as_unavailable() {
        let result = |status: u64, kind: &str| json!({"type": "result", "is_error": true, "api_error_status": status, "api_error_type": kind});
        assert!(model_unavailable(&result(404, "not_found_error")));
        assert!(model_unavailable(&result(429, "rate_limit_error")));
        assert!(model_unavailable(&result(503, "overloaded_error")));
        assert!(!model_unavailable(&result(401, "authentication_error")));
        assert!(!model_unavailable(&result(502, "api_error")));
        assert!(!model_unavailable(&result(404, "api_error")));
        assert!(!model_unavailable(&json!({"type": "result", "is_error": true, "result": "API Error: Connection error."})));
        assert!(!model_unavailable(&json!({"type": "result", "is_error": false, "api_error_status": 404, "api_error_type": "not_found_error"})));
        assert!(!model_unavailable(&json!({"type": "assistant", "is_error": true, "api_error_status": 404, "api_error_type": "not_found_error"})));
    }

    #[test]
    fn a_stop_during_a_switch_is_remembered_until_the_switch_ends() {
        let switching = Switching::default();
        assert!(!switching.active("a") && !switching.request_stop("a") && !switching.stopped("a"));
        switching.begin("a");
        assert!(switching.active("a") && !switching.stopped("a"));
        assert!(!switching.active("b") && !switching.request_stop("b"));
        assert!(switching.request_stop("a") && switching.stopped("a"));
        switching.end("a");
        assert!(!switching.active("a") && !switching.stopped("a"));
        switching.begin("a");
        assert!(!switching.stopped("a"));
    }
}
