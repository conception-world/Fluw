use crate::accounts::usage::PROBE_TIMEOUT;
use crate::accounts::{Account, Accounts, FIVE_HOUR, Provider, WEEKLY};
use crate::agent::runtime::{Runtime, write_atomic};
use crate::chat_commands::blocking;
use crate::chats::{ChatMeta, Chats, title_from};
use crate::free::admin::redact;
use crate::settings::{self, NightSettings, minute_of};
use crate::store::DataDir;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State};

pub const CHANGED: &str = "night:changed";
const QUEUE: &str = "night.json";
const REPORT: &str = "night-report.json";
const MINUTE: u64 = 60_000;
const LEFT: &str = "That message already left the queue";
static COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NightItem {
    pub id: String,
    pub project: String,
    pub chat: String,
    pub title: String,
    pub text: String,
    pub attachments: Vec<String>,
    pub created: u64,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    Done,
    Error,
    NeedsYou,
    Ceiling,
    Time,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NightResult {
    pub project: String,
    pub chat: String,
    pub title: String,
    pub outcome: Outcome,
    pub summary: String,
    pub at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ceiling: Option<u32>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NightReport {
    pub started: u64,
    pub ended: u64,
    pub results: Vec<NightResult>,
}

pub struct Night {
    root: PathBuf,
    file: Mutex<()>,
    turn: Mutex<()>,
    stop: AtomicBool,
}

fn same_project(a: &str, b: &str) -> bool {
    let norm = |p: &str| crate::windows::key(p).trim_end_matches('/').to_string();
    norm(a) == norm(b)
}

impl Night {
    pub fn new(root: PathBuf) -> Self {
        Self { root, file: Mutex::new(()), turn: Mutex::new(()), stop: AtomicBool::new(false) }
    }

    fn lock(&self) -> MutexGuard<'_, ()> {
        self.file.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn turn(&self) -> MutexGuard<'_, ()> {
        self.turn.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn read<T: DeserializeOwned>(&self, name: &str) -> Option<T> {
        let text = fs::read_to_string(self.root.join(name)).ok()?;
        serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
    }

    fn write<T: Serialize>(&self, name: &str, value: &T) -> Result<(), String> {
        let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
        write_atomic(&self.root.join(name), text.as_bytes()).map_err(|e| format!("Couldn't save the night queue: {e}"))
    }

    fn edit<R>(&self, change: impl FnOnce(&mut Vec<NightItem>) -> R) -> Result<R, String> {
        let _guard = self.lock();
        let mut items: Vec<NightItem> = self.read(QUEUE).unwrap_or_default();
        let out = change(&mut items);
        self.write(QUEUE, &items)?;
        Ok(out)
    }

    pub fn list(&self) -> Vec<NightItem> {
        let _guard = self.lock();
        self.read(QUEUE).unwrap_or_default()
    }

    pub fn add(&self, project: &str, chat: &str, title: &str, text: &str, attachments: Vec<String>, created: u64) -> Result<NightItem, String> {
        let item = NightItem {
            id: format!("n-{created}-{}", COUNTER.fetch_add(1, Ordering::Relaxed)),
            project: project.to_string(),
            chat: chat.to_string(),
            title: if title == "New chat" { title_from(text) } else { title.to_string() },
            text: text.to_string(),
            attachments,
            created,
        };
        self.edit(|items| items.push(item.clone()))?;
        Ok(item)
    }

    pub fn remove(&self, id: &str) -> Result<Option<NightItem>, String> {
        self.edit(|items| items.iter().position(|i| i.id == id).map(|at| items.remove(at)))
    }

    fn restore(&self, item: NightItem, at: usize) -> Result<(), String> {
        self.edit(|items| items.insert(at.min(items.len()), item))
    }

    pub fn drop_chat(&self, project: &str, chat: &str) -> Result<(), String> {
        self.edit(|items| items.retain(|i| !(i.chat == chat && same_project(&i.project, project))))
    }

    pub fn report(&self) -> Option<NightReport> {
        let _guard = self.lock();
        self.read(REPORT)
    }

    fn record(&self, started: u64, now: u64, result: &NightResult) -> Result<(), String> {
        let _guard = self.lock();
        let mut report = self.read::<NightReport>(REPORT).filter(|r| r.started == started).unwrap_or(NightReport { started, ended: now, results: Vec::new() });
        report.ended = now;
        report.results.push(result.clone());
        self.write(REPORT, &report)
    }

    pub fn clear(&self, project: &str) -> Result<(), String> {
        let _guard = self.lock();
        let Some(mut report) = self.read::<NightReport>(REPORT) else { return Ok(()) };
        report.results.retain(|r| !same_project(&r.project, project));
        if report.results.is_empty() {
            return fs::remove_file(self.root.join(REPORT)).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e.to_string()) });
        }
        self.write(REPORT, &report)
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }
}

pub trait Host {
    fn now(&self) -> u64;
    fn minute(&self) -> u32;
    fn pause(&self, d: Duration);
    fn settings(&self) -> NightSettings;
    fn chat(&self, project: &str, chat: &str) -> Result<Option<ChatMeta>, String>;
    fn send(&self, item: &NightItem) -> Result<(), String>;
    fn over(&self, item: &NightItem, meta: &ChatMeta, ceiling: u32) -> bool;
    fn awake(&self, on: bool);
    fn secrets(&self) -> Vec<String>;
    fn changed(&self);
}

pub struct Timing {
    pub tick: Duration,
    pub poll: Duration,
    pub waiting: u64,
    pub summary: u64,
}

pub const TIMING: Timing = Timing { tick: Duration::from_secs(60), poll: Duration::from_secs(1), waiting: 10 * MINUTE, summary: MINUTE };

pub fn due(prev: u32, now: u32, start: u32) -> bool {
    match prev.cmp(&now) {
        std::cmp::Ordering::Equal => false,
        std::cmp::Ordering::Less => prev < start && start <= now,
        std::cmp::Ordering::Greater => start > prev || start <= now,
    }
}

fn in_use<'a>(accounts: &'a [Account], meta: &ChatMeta) -> Option<&'a Account> {
    let provider = match meta.operator.as_str() {
        "claude" => Provider::Claude,
        "codex" => Provider::Codex,
        _ => return None,
    };
    meta.account
        .as_deref()
        .and_then(|id| accounts.iter().find(|a| a.id == id && a.provider == provider))
        .or_else(|| accounts.iter().find(|a| a.provider == provider && a.logged_in))
}

pub fn fresh(mut start: impl FnMut() -> Option<JoinHandle<()>>, pause: impl Fn(Duration), tries: u64) {
    for _ in 0..tries {
        if let Some(probe) = start() {
            let _ = probe.join();
            return;
        }
        pause(Duration::from_secs(1));
    }
}

pub fn over(accounts: &[Account], meta: &ChatMeta, ceiling: u32, now: i64) -> bool {
    in_use(accounts, meta).is_some_and(|a| {
        a.windows.iter().any(|w| {
            let key = w.key.as_str();
            (FIVE_HOUR.contains(&key) || WEEKLY.contains(&key)) && w.resets_at.is_none_or(|t| t > now) && (w.blocked || w.percent >= f64::from(ceiling))
        })
    })
}

pub fn step(night: &Night, host: &impl Host, timing: &Timing, prev: u32) -> u32 {
    let now = host.minute();
    let settings = host.settings();
    let Some(start) = minute_of(&settings.start) else { return now };
    let since = u64::from((now + 1440 - start) % 1440) * MINUTE;
    let length = u64::from(settings.hours) * 60 * MINUTE;
    if !due(prev, now, start) || since >= length || night.list().is_empty() {
        return now;
    }
    let clock = host.now();
    run_night(night, host, timing, &settings, (clock - clock % MINUTE).saturating_sub(since) + length);
    host.minute()
}

pub fn watch(night: &Night, host: &impl Host, timing: &Timing) {
    let mut prev = host.minute();
    while !night.stopped() {
        host.pause(timing.tick);
        prev = step(night, host, timing, prev);
    }
}

enum End {
    Idle,
    Error,
    NeedsYou(u64),
    Gone,
}

fn follow(night: &Night, host: &impl Host, timing: &Timing, item: &NightItem) -> End {
    let mut since = None;
    loop {
        let Ok(Some(meta)) = host.chat(&item.project, &item.chat) else { return End::Gone };
        match meta.status.as_str() {
            "running" => since = None,
            "waiting" => {
                let start = *since.get_or_insert(host.now());
                if host.now().saturating_sub(start) >= timing.waiting {
                    return End::NeedsYou(start);
                }
            }
            "error" => return End::Error,
            _ => return End::Idle,
        }
        if night.stopped() {
            return End::Gone;
        }
        host.pause(timing.poll);
    }
}

fn result(item: &NightItem, meta: &ChatMeta, outcome: Outcome, summary: String, at: u64) -> NightResult {
    NightResult { project: item.project.clone(), chat: item.chat.clone(), title: meta.title.clone(), outcome, summary, at, ceiling: None }
}

enum Claim {
    Sent(ChatMeta, Result<(), String>),
    Busy,
    Again,
    Failed,
}

fn claim(night: &Night, host: &impl Host, item: &NightItem) -> Claim {
    let _turn = night.turn();
    match host.chat(&item.project, &item.chat) {
        Ok(Some(meta)) if busy(&meta) => Claim::Busy,
        Ok(Some(meta)) => match night.remove(&item.id) {
            Ok(Some(_)) => {
                let sent = host.send(item);
                Claim::Sent(meta, sent)
            }
            Ok(None) => Claim::Again,
            Err(_) => Claim::Failed,
        },
        _ => Claim::Again,
    }
}

fn play(night: &Night, host: &impl Host, timing: &Timing, item: &NightItem, meta: ChatMeta, sent: Result<(), String>) -> Option<NightResult> {
    let before = meta.summary.clone();
    if let Err(e) = sent {
        return Some(result(item, &meta, Outcome::Error, e, host.now()));
    }
    let (outcome, at) = match follow(night, host, timing, item) {
        End::Gone => return None,
        End::NeedsYou(since) => (Outcome::NeedsYou, since),
        End::Error => (Outcome::Error, host.now()),
        End::Idle => (Outcome::Done, host.now()),
    };
    let mut meta = host.chat(&item.project, &item.chat).ok().flatten()?;
    let deadline = host.now() + timing.summary;
    while outcome != Outcome::NeedsYou && meta.summary == before && host.now() < deadline && !night.stopped() {
        host.pause(timing.poll);
        meta = host.chat(&item.project, &item.chat).ok().flatten()?;
    }
    let summary = if outcome == Outcome::Error && meta.summary == before { String::new() } else { meta.summary.clone() };
    Some(result(item, &meta, outcome, summary, at))
}

fn keep(night: &Night, host: &impl Host, started: u64, results: &mut Vec<NightResult>, mut r: NightResult) {
    let secrets = host.secrets();
    let hide: Vec<&str> = secrets.iter().map(String::as_str).collect();
    r.title = redact(&r.title, &hide);
    r.summary = redact(&r.summary, &hide);
    let _ = night.record(started, host.now(), &r);
    results.push(r);
    host.changed();
}

pub fn run_night(night: &Night, host: &impl Host, timing: &Timing, settings: &NightSettings, end: u64) -> NightReport {
    let started = host.now();
    let mut skipped: Vec<String> = Vec::new();
    let mut results = Vec::new();
    host.awake(true);
    while !night.stopped() {
        let Some(item) = night.list().into_iter().find(|i| !skipped.contains(&i.id)) else { break };
        let meta = match host.chat(&item.project, &item.chat) {
            Ok(Some(meta)) => meta,
            Ok(None) => {
                if night.remove(&item.id).is_err() {
                    skipped.push(item.id);
                }
                host.changed();
                continue;
            }
            Err(_) => {
                skipped.push(item.id);
                continue;
            }
        };
        if host.over(&item, &meta, settings.ceiling) {
            let stop = NightResult { ceiling: Some(settings.ceiling), ..result(&item, &meta, Outcome::Ceiling, String::new(), host.now()) };
            keep(night, host, started, &mut results, stop);
            break;
        }
        if host.now() >= end {
            keep(night, host, started, &mut results, result(&item, &meta, Outcome::Time, String::new(), host.now()));
            break;
        }
        match claim(night, host, &item) {
            Claim::Busy => {
                if !matches!(follow(night, host, timing, &item), End::Idle | End::Error) {
                    skipped.push(item.id);
                }
            }
            Claim::Again => {}
            Claim::Failed => skipped.push(item.id),
            Claim::Sent(meta, sent) => {
                host.changed();
                if let Some(r) = play(night, host, timing, &item, meta, sent) {
                    keep(night, host, started, &mut results, r);
                }
            }
        }
    }
    host.awake(false);
    host.changed();
    NightReport { started, ended: host.now(), results }
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

#[cfg(windows)]
fn local_minute() -> u32 {
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    let mut t = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut t) };
    u32::from(t.wHour) * 60 + u32::from(t.wMinute)
}

#[cfg(not(windows))]
fn local_minute() -> u32 {
    ((now_ms() / MINUTE) % 1440) as u32
}

#[cfg(windows)]
fn keep_awake(on: bool) {
    use windows_sys::Win32::System::Power::{ES_CONTINUOUS, ES_SYSTEM_REQUIRED, SetThreadExecutionState};
    unsafe { SetThreadExecutionState(if on { ES_CONTINUOUS | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS }) };
}

#[cfg(not(windows))]
fn keep_awake(_on: bool) {}

struct Live {
    app: AppHandle,
}

impl Host for Live {
    fn now(&self) -> u64 {
        now_ms()
    }

    fn minute(&self) -> u32 {
        local_minute()
    }

    fn pause(&self, d: Duration) {
        std::thread::sleep(d);
    }

    fn settings(&self) -> NightSettings {
        settings::load(&self.app.state::<DataDir>().path("settings.json")).night
    }

    fn chat(&self, project: &str, chat: &str) -> Result<Option<ChatMeta>, String> {
        lookup(&self.app.state::<Arc<Chats>>(), project, chat)
    }

    fn send(&self, item: &NightItem) -> Result<(), String> {
        self.app.state::<Runtime>().send(&item.project, &item.chat, &item.text, &item.attachments)
    }

    fn over(&self, item: &NightItem, meta: &ChatMeta, ceiling: u32) -> bool {
        let accounts = self.app.state::<Arc<Accounts>>().inner().clone();
        if let Some(id) = in_use(&accounts.list(), meta).filter(|a| a.logged_in).map(|a| a.id.clone()) {
            fresh(|| accounts.refresh(&id, true), std::thread::sleep, PROBE_TIMEOUT.as_secs() + 5);
        }
        let now = (now_ms() / 1000) as i64;
        if !over(&accounts.list(), meta, ceiling, now) {
            return false;
        }
        if self.app.state::<Runtime>().route_under(&item.project, &item.chat, ceiling).is_err() {
            return true;
        }
        let moved = self.chat(&item.project, &item.chat).ok().flatten();
        over(&accounts.list(), moved.as_ref().unwrap_or(meta), ceiling, now)
    }

    fn awake(&self, on: bool) {
        keep_awake(on);
    }

    fn secrets(&self) -> Vec<String> {
        self.app.try_state::<Arc<crate::free::Free>>().map(|f| f.secrets()).unwrap_or_default()
    }

    fn changed(&self) {
        let _ = self.app.emit(CHANGED, ());
    }
}

pub fn start(app: AppHandle) {
    let night = app.state::<Arc<Night>>().inner().clone();
    std::thread::spawn(move || watch(&night, &Live { app }, &TIMING));
}

fn busy(meta: &ChatMeta) -> bool {
    meta.status == "running" || meta.status == "waiting"
}

pub fn lookup(chats: &Chats, project: &str, chat: &str) -> Result<Option<ChatMeta>, String> {
    let folder = Path::new(project);
    if !folder.is_dir() {
        return if folder.ancestors().last().is_some_and(Path::is_dir) { Ok(None) } else { Err("The project's drive isn't available".into()) };
    }
    match chats.get(project, chat) {
        Ok(meta) => Ok(Some(meta)),
        Err(e) => match chats.dir(project, chat).map(|d| d.join("chat.json").try_exists()) {
            Err(_) | Ok(Ok(false)) => Ok(None),
            _ => Err(e),
        },
    }
}

pub fn send_now(night: &Night, id: &str, chat: impl FnOnce(&NightItem) -> Result<Option<ChatMeta>, String>, send: impl FnOnce(&NightItem) -> Result<(), String>) -> Result<(), String> {
    let _turn = night.turn();
    let list = night.list();
    let at = list.iter().position(|i| i.id == id).ok_or(LEFT)?;
    let item = &list[at];
    let Some(meta) = chat(item)? else {
        night.remove(id)?;
        return Err("That chat doesn't exist".into());
    };
    if busy(&meta) {
        return Err("Wait for this chat to finish first".into());
    }
    let item = night.remove(id)?.ok_or(LEFT)?;
    if let Err(e) = send(&item) {
        night.restore(item, at)?;
        return Err(e);
    }
    Ok(())
}

#[tauri::command]
pub async fn night_list(night: State<'_, Arc<Night>>) -> Result<Vec<NightItem>, String> {
    let night = night.inner().clone();
    blocking(move || Ok(night.list())).await
}

#[tauri::command]
pub async fn night_add(app: AppHandle, night: State<'_, Arc<Night>>, chats: State<'_, Arc<Chats>>, project: String, chat: String, text: String, attachments: Vec<String>) -> Result<NightItem, String> {
    let (night, chats) = (night.inner().clone(), chats.inner().clone());
    let item = blocking(move || {
        let meta = chats.get(&project, &chat)?;
        chats.checked(&project, &chat, &attachments)?;
        night.add(&project, &chat, &meta.title, &text, attachments, now_ms())
    })
    .await?;
    let _ = app.emit(CHANGED, ());
    Ok(item)
}

#[tauri::command]
pub async fn night_remove(app: AppHandle, night: State<'_, Arc<Night>>, id: String) -> Result<(), String> {
    let night = night.inner().clone();
    blocking(move || night.remove(&id).map(|_| ())).await?;
    let _ = app.emit(CHANGED, ());
    Ok(())
}

#[tauri::command]
pub async fn night_send_now(app: AppHandle, night: State<'_, Arc<Night>>, chats: State<'_, Arc<Chats>>, runtime: State<'_, Runtime>, id: String) -> Result<(), String> {
    let (night, chats, runtime) = (night.inner().clone(), chats.inner().clone(), runtime.inner().clone());
    let done = blocking(move || {
        send_now(&night, &id, |i| lookup(&chats, &i.project, &i.chat), |i| runtime.send(&i.project, &i.chat, &i.text, &i.attachments))
    })
    .await;
    let _ = app.emit(CHANGED, ());
    done
}

#[tauri::command]
pub async fn night_report(night: State<'_, Arc<Night>>) -> Result<Option<NightReport>, String> {
    let night = night.inner().clone();
    blocking(move || Ok(night.report())).await
}

#[tauri::command]
pub async fn night_clear(app: AppHandle, night: State<'_, Arc<Night>>, project: String) -> Result<(), String> {
    let night = night.inner().clone();
    blocking(move || night.clear(&project)).await?;
    let _ = app.emit(CHANGED, ());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounts::Window;
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;

    const P: &str = "D:/Game";

    struct Plan {
        runs: u64,
        ends: &'static str,
        summary: &'static str,
    }

    struct Fake<'a> {
        night: Option<&'a Night>,
        stop_at: Option<u64>,
        steal: Option<&'static str>,
        offline: Option<&'static str>,
        peek: RefCell<Vec<Vec<(String, Outcome)>>>,
        clock: Cell<u64>,
        base: u32,
        settings: NightSettings,
        chats: RefCell<HashMap<String, ChatMeta>>,
        plans: HashMap<String, Plan>,
        started: RefCell<HashMap<String, u64>>,
        sent: RefCell<Vec<String>>,
        over_after: Option<usize>,
        awake: RefCell<Vec<bool>>,
        secrets: Vec<String>,
    }

    fn meta(id: &str, title: &str) -> ChatMeta {
        let mut m: ChatMeta = serde_json::from_value(serde_json::json!({
            "id": id, "title": title, "created": 1, "sessionId": null, "status": "idle", "unread": false,
            "model": "", "activeModel": "", "mode": "acceptEdits", "effort": "", "ultracode": false, "operator": "claude",
            "added": 0, "removed": 0, "contextTokens": 0, "contextWindow": 0, "costUsd": 0.0, "remoteUrl": null
        }))
        .unwrap();
        m.summary = "old summary".into();
        m
    }

    impl Fake<'_> {
        fn new(minute: u32) -> Self {
            Self {
                night: None,
                stop_at: None,
                steal: None,
                offline: None,
                peek: RefCell::new(Vec::new()),
                clock: Cell::new(0),
                base: minute,
                settings: NightSettings::default(),
                chats: RefCell::new(HashMap::new()),
                plans: HashMap::new(),
                started: RefCell::new(HashMap::new()),
                sent: RefCell::new(Vec::new()),
                over_after: None,
                awake: RefCell::new(Vec::new()),
                secrets: Vec::new(),
            }
        }

        fn with(mut self, id: &str, runs_min: u64, ends: &'static str, summary: &'static str) -> Self {
            self.chats.borrow_mut().insert(id.into(), meta(id, &format!("Chat {id}")));
            self.plans.insert(id.into(), Plan { runs: runs_min * MINUTE, ends, summary });
            self
        }
    }

    impl Host for Fake<'_> {
        fn now(&self) -> u64 {
            self.clock.get()
        }

        fn minute(&self) -> u32 {
            (self.base + (self.clock.get() / MINUTE) as u32) % 1440
        }

        fn pause(&self, d: Duration) {
            self.clock.set(self.clock.get() + d.as_millis() as u64);
            if let (Some(at), Some(night)) = (self.stop_at, self.night) {
                if self.clock.get() >= at {
                    night.stop();
                }
            }
        }

        fn settings(&self) -> NightSettings {
            self.settings.clone()
        }

        fn chat(&self, project: &str, chat: &str) -> Result<Option<ChatMeta>, String> {
            if self.offline == Some(chat) {
                return Err("offline".into());
            }
            if project != P {
                return Ok(None);
            }
            let Some(mut m) = self.chats.borrow().get(chat).cloned() else { return Ok(None) };
            if let (Some(at), Some(plan)) = (self.started.borrow().get(chat), self.plans.get(chat)) {
                if self.now() - at < plan.runs {
                    m.status = "running".into();
                } else {
                    m.status = plan.ends.into();
                    m.summary = plan.summary.into();
                }
            }
            Ok(Some(m))
        }

        fn send(&self, item: &NightItem) -> Result<(), String> {
            if let Some(night) = self.night {
                self.peek.borrow_mut().push(night.report().map(|r| outcomes(&r)).unwrap_or_default());
            }
            self.sent.borrow_mut().push(item.chat.clone());
            self.started.borrow_mut().insert(item.chat.clone(), self.now());
            Ok(())
        }

        fn over(&self, _item: &NightItem, meta: &ChatMeta, ceiling: u32) -> bool {
            assert_eq!(ceiling, self.settings.ceiling);
            if let (Some(chat), Some(night)) = (self.steal, self.night) {
                if let Some(item) = night.list().into_iter().find(|i| i.chat == chat && meta.id == chat) {
                    night.remove(&item.id).unwrap();
                }
            }
            self.over_after.is_some_and(|n| self.sent.borrow().len() >= n)
        }

        fn awake(&self, on: bool) {
            self.awake.borrow_mut().push(on);
        }

        fn secrets(&self) -> Vec<String> {
            self.secrets.clone()
        }

        fn changed(&self) {}
    }

    fn queue(night: &Night, chats: &[&str]) {
        for c in chats {
            night.add(P, c, &format!("Chat {c}"), &format!("do {c}"), vec![], 1).unwrap();
        }
    }

    fn outcomes(report: &NightReport) -> Vec<(String, Outcome)> {
        report.results.iter().map(|r| (r.chat.clone(), r.outcome)).collect()
    }

    fn left(night: &Night) -> Vec<String> {
        night.list().into_iter().map(|i| i.chat).collect()
    }

    fn night_end(host: &Fake) -> u64 {
        host.now() + u64::from(host.settings.hours) * 60 * MINUTE
    }

    fn rig() -> (tempfile::TempDir, Night) {
        let dir = tempfile::tempdir().unwrap();
        let night = Night::new(dir.path().to_path_buf());
        (dir, night)
    }

    #[test]
    fn starts_at_the_start_time_only_when_something_is_queued() {
        let (_dir, night) = rig();
        let host = Fake::new(22 * 60 + 58).with("c-a", 5, "idle", "Done a");
        let mut prev = host.minute();
        host.pause(TIMING.tick);
        prev = step(&night, &host, &TIMING, prev);
        host.pause(TIMING.tick);
        step(&night, &host, &TIMING, prev);
        assert!(host.sent.borrow().is_empty());
        assert!(night.report().is_none());

        let (_dir, night) = rig();
        queue(&night, &["c-a"]);
        let host = Fake::new(22 * 60 + 58).with("c-a", 5, "idle", "Done a");
        let mut prev = host.minute();
        host.pause(TIMING.tick);
        prev = step(&night, &host, &TIMING, prev);
        assert!(host.sent.borrow().is_empty());
        host.pause(TIMING.tick);
        prev = step(&night, &host, &TIMING, prev);
        assert_eq!(*host.sent.borrow(), ["c-a"]);
        assert_eq!(*host.awake.borrow(), [true, false]);
        assert!(left(&night).is_empty());
        let report = night.report().unwrap();
        assert_eq!(outcomes(&report), [("c-a".to_string(), Outcome::Done)]);
        assert_eq!(report.results[0].summary, "Done a");
        assert_eq!(report.results[0].title, "Chat c-a");
        queue(&night, &["c-a"]);
        for _ in 0..60 {
            host.pause(TIMING.tick);
            prev = step(&night, &host, &TIMING, prev);
        }
        assert_eq!(host.sent.borrow().len(), 1);
    }

    #[test]
    fn due_wraps_around_midnight() {
        assert!(due(1439, 0, 0));
        assert!(due(1438, 1, 1439));
        assert!(!due(1380, 1380, 1380));
        assert!(!due(1381, 1390, 1380));
        assert!(due(1379, 1381, 1380));
    }

    #[test]
    fn stops_at_the_usage_ceiling_and_keeps_the_rest() {
        let (_dir, night) = rig();
        queue(&night, &["c-a", "c-b", "c-c"]);
        let mut host = Fake::new(0).with("c-a", 5, "idle", "Done a").with("c-b", 5, "idle", "Done b").with("c-c", 5, "idle", "Done c");
        host.over_after = Some(1);
        let report = run_night(&night, &host, &TIMING, &host.settings(), night_end(&host));
        assert_eq!(outcomes(&report), [("c-a".to_string(), Outcome::Done), ("c-b".to_string(), Outcome::Ceiling)]);
        assert_eq!(left(&night), ["c-b", "c-c"]);
        assert_eq!(report.results[1].ceiling, Some(80));
        assert_eq!(report.results[0].ceiling, None);
        assert_eq!(*host.awake.borrow(), [true, false]);
    }

    #[test]
    fn stops_at_the_end_of_the_night() {
        let (_dir, night) = rig();
        queue(&night, &["c-a", "c-b"]);
        let mut host = Fake::new(0).with("c-a", 70, "idle", "Done a").with("c-b", 5, "idle", "Done b");
        host.settings.hours = 1;
        let report = run_night(&night, &host, &TIMING, &host.settings(), night_end(&host));
        assert_eq!(outcomes(&report), [("c-a".to_string(), Outcome::Done), ("c-b".to_string(), Outcome::Time)]);
        assert_eq!(left(&night), ["c-b"]);
        assert_eq!(*host.sent.borrow(), ["c-a"]);
    }

    #[test]
    fn a_chat_left_waiting_becomes_needs_you_and_the_queue_goes_on() {
        let (_dir, night) = rig();
        queue(&night, &["c-a", "c-b"]);
        let host = Fake::new(0).with("c-a", 2, "waiting", "Asks to run selene").with("c-b", 5, "idle", "Done b");
        let timing = Timing { waiting: 3 * MINUTE, ..TIMING };
        let report = run_night(&night, &host, &timing, &host.settings(), night_end(&host));
        assert_eq!(outcomes(&report), [("c-a".to_string(), Outcome::NeedsYou), ("c-b".to_string(), Outcome::Done)]);
        assert_eq!(report.results[0].at, 2 * MINUTE);
        assert!(left(&night).is_empty());
    }

    #[test]
    fn deleted_chats_and_gone_projects_are_dropped_quietly() {
        let (_dir, night) = rig();
        queue(&night, &["c-gone", "c-a"]);
        night.add("D:/Missing", "c-a", "x", "y", vec![], 1).unwrap();
        let host = Fake::new(0).with("c-a", 5, "idle", "Done a");
        let report = run_night(&night, &host, &TIMING, &host.settings(), night_end(&host));
        assert_eq!(outcomes(&report), [("c-a".to_string(), Outcome::Done)]);
        assert!(left(&night).is_empty());
    }

    #[test]
    fn items_that_did_not_run_wait_on_disk_for_the_next_night() {
        let (dir, night) = rig();
        queue(&night, &["c-a", "c-b"]);
        let mut host = Fake::new(0).with("c-a", 5, "idle", "Done a").with("c-b", 5, "idle", "Done b");
        host.over_after = Some(0);
        run_night(&night, &host, &TIMING, &host.settings(), night_end(&host));
        let reopened = Night::new(dir.path().to_path_buf());
        assert_eq!(left(&reopened), ["c-a", "c-b"]);
        assert!(host.sent.borrow().is_empty());
    }

    #[test]
    fn a_busy_chat_is_awaited_before_its_message_goes() {
        let (_dir, night) = rig();
        queue(&night, &["c-a"]);
        let host = Fake::new(0).with("c-a", 5, "idle", "Done a");
        host.started.borrow_mut().insert("c-a".into(), 0);
        let report = run_night(&night, &host, &TIMING, &host.settings(), night_end(&host));
        assert_eq!(outcomes(&report), [("c-a".to_string(), Outcome::Done)]);
        assert_eq!(*host.sent.borrow(), ["c-a"]);
    }

    #[test]
    fn the_report_never_carries_a_secret() {
        let (_dir, night) = rig();
        queue(&night, &["c-a"]);
        let mut host = Fake::new(0).with("c-a", 1, "idle", "Used key sk-free-123 and tok-9");
        host.secrets = vec!["sk-free-123".into(), "tok-9".into(), String::new()];
        run_night(&night, &host, &TIMING, &host.settings(), night_end(&host));
        let text = fs::read_to_string(_dir.path().join(REPORT)).unwrap();
        assert!(!text.contains("sk-free-123") && !text.contains("tok-9"));
        assert_eq!(night.report().unwrap().results[0].summary, "Used key ••• and •••");
    }

    #[test]
    fn queue_files_and_clearing() {
        let (dir, night) = rig();
        let a = night.add(P, "c-a", "New chat", "Make the daily rewards keep a streak", vec!["x.png".into()], 5).unwrap();
        night.add("d:\\game\\", "c-b", "B", "b", vec![], 6).unwrap();
        night.add("D:/Other", "c-a", "C", "c", vec![], 7).unwrap();
        assert_eq!(a.title, title_from("Make the daily rewards keep a streak"));
        assert!(dir.path().join(QUEUE).is_file());
        night.drop_chat(P, "c-b").unwrap();
        assert_eq!(night.list().iter().map(|i| i.title.as_str()).collect::<Vec<_>>(), [a.title.as_str(), "C"]);
        assert_eq!(night.remove(&a.id).unwrap().unwrap().attachments, ["x.png"]);
        assert!(night.remove(&a.id).unwrap().is_none());

        let r = |project: &str| NightResult { project: project.into(), chat: "c-a".into(), title: "t".into(), outcome: Outcome::Done, summary: String::new(), at: 1, ceiling: None };
        night.record(1, 2, &r(P)).unwrap();
        night.record(1, 2, &r("D:/Other")).unwrap();
        night.clear("d:\\game").unwrap();
        assert_eq!(night.report().unwrap().results, [r("D:/Other")]);
        night.clear("D:/Other").unwrap();
        assert!(night.report().is_none());
        night.clear("D:/Other").unwrap();
    }

    #[test]
    fn outcomes_use_the_shared_names() {
        let text = serde_json::to_string(&[Outcome::Done, Outcome::Error, Outcome::NeedsYou, Outcome::Ceiling, Outcome::Time]).unwrap();
        assert_eq!(text, r#"["done","error","needsYou","ceiling","time"]"#);
    }

    #[test]
    fn the_ceiling_reads_the_account_in_use() {
        let window = |key: &str, percent: f64, resets_at: Option<i64>| Window { key: key.into(), label: String::new(), percent, resets_at, blocked: false };
        let account = |id: &str, provider: Provider, windows: Vec<Window>| Account {
            id: id.into(),
            provider,
            label: id.into(),
            email: None,
            plan: None,
            primary: false,
            logged_in: true,
            windows,
            read_at: 0,
            limited_until: None,
        };
        let list = [
            account("first", Provider::Claude, vec![window("five_hour", 20.0, None)]),
            account("second", Provider::Claude, vec![window("five_hour", 10.0, None), window("seven_day", 85.0, Some(2000))]),
            account("codex", Provider::Codex, vec![window("primary", 81.0, None)]),
        ];
        let mut m = meta("c-a", "A");
        assert!(!over(&list, &m, 80, 1000));
        m.account = Some("second".into());
        assert!(over(&list, &m, 80, 1000));
        assert!(!over(&list, &m, 80, 3000));
        assert!(!over(&list, &m, 90, 1000));
        m.operator = "codex".into();
        assert!(over(&list, &m, 80, 1000));
        m.operator = "free".into();
        assert!(!over(&list, &m, 1, 1000));
    }

    #[test]
    fn a_pc_that_wakes_after_the_night_runs_nothing_and_keeps_the_queue() {
        let (_dir, night) = rig();
        queue(&night, &["c-a"]);
        let host = Fake::new(22 * 60 + 40).with("c-a", 5, "idle", "Done a");
        let prev = host.minute();
        host.pause(Duration::from_millis((9 * 60 + 20) * MINUTE));
        step(&night, &host, &TIMING, prev);
        assert!(host.sent.borrow().is_empty());
        assert!(host.awake.borrow().is_empty());
        assert_eq!(left(&night), ["c-a"]);
    }

    #[test]
    fn a_pc_that_wakes_inside_the_night_runs_only_until_the_scheduled_end() {
        let (_dir, night) = rig();
        queue(&night, &["c-a", "c-b"]);
        let mut host = Fake::new(22 * 60 + 40).with("c-a", 70, "idle", "Done a").with("c-b", 5, "idle", "Done b");
        host.settings.hours = 4;
        let prev = host.minute();
        host.pause(Duration::from_millis((3 * 60 + 20) * MINUTE));
        step(&night, &host, &TIMING, prev);
        assert_eq!(*host.sent.borrow(), ["c-a"]);
        assert_eq!(outcomes(&night.report().unwrap()), [("c-a".to_string(), Outcome::Done), ("c-b".to_string(), Outcome::Time)]);
        assert_eq!(left(&night), ["c-b"]);
        assert_eq!(*host.awake.borrow(), [true, false]);
    }

    #[test]
    fn an_item_claimed_elsewhere_is_not_sent_again() {
        let (_dir, night) = rig();
        queue(&night, &["c-a", "c-b"]);
        let mut host = Fake::new(0).with("c-a", 5, "idle", "Done a").with("c-b", 5, "idle", "Done b");
        host.night = Some(&night);
        host.steal = Some("c-a");
        let report = run_night(&night, &host, &TIMING, &host.settings(), night_end(&host));
        assert_eq!(*host.sent.borrow(), ["c-b"]);
        assert_eq!(outcomes(&report), [("c-b".to_string(), Outcome::Done)]);
    }

    #[test]
    fn a_queue_that_cannot_be_saved_sends_nothing() {
        let (dir, night) = rig();
        queue(&night, &["c-a", "c-b"]);
        let file = dir.path().join(QUEUE);
        let mut perms = fs::metadata(&file).unwrap().permissions();
        perms.set_readonly(true);
        fs::set_permissions(&file, perms.clone()).unwrap();
        let host = Fake::new(0).with("c-a", 5, "idle", "Done a").with("c-b", 5, "idle", "Done b");
        run_night(&night, &host, &TIMING, &host.settings(), night_end(&host));
        perms.set_readonly(false);
        fs::set_permissions(&file, perms).unwrap();
        assert!(host.sent.borrow().is_empty());
        assert_eq!(left(&night), ["c-a", "c-b"]);
        assert_eq!(*host.awake.borrow(), [true, false]);
    }

    #[test]
    fn each_result_is_on_disk_as_soon_as_it_is_known() {
        let (dir, night) = rig();
        let old = serde_json::json!({"started": 5, "ended": 6, "results": [{"project": P, "chat": "c-old", "title": "Old", "outcome": "done", "summary": "", "at": 5}]});
        fs::write(dir.path().join(REPORT), old.to_string()).unwrap();
        queue(&night, &["c-a", "c-b", "c-c"]);
        let mut host = Fake::new(0).with("c-a", 5, "idle", "Done a").with("c-b", 5, "error", "Broke b").with("c-c", 5, "idle", "Done c");
        host.night = Some(&night);
        run_night(&night, &host, &TIMING, &host.settings(), night_end(&host));
        let a = ("c-a".to_string(), Outcome::Done);
        let b = ("c-b".to_string(), Outcome::Error);
        assert_eq!(host.peek.borrow()[1..], [vec![a.clone()], vec![a.clone(), b.clone()]]);
        assert_eq!(outcomes(&Night::new(dir.path().to_path_buf()).report().unwrap()), [a, b, ("c-c".to_string(), Outcome::Done)]);
    }

    #[test]
    fn an_error_does_not_reuse_the_previous_summary() {
        let (_dir, night) = rig();
        queue(&night, &["c-a"]);
        let host = Fake::new(0).with("c-a", 1, "error", "old summary");
        let report = run_night(&night, &host, &Timing { summary: 2 * MINUTE, ..TIMING }, &host.settings(), night_end(&host));
        assert_eq!(outcomes(&report), [("c-a".to_string(), Outcome::Error)]);
        assert_eq!(report.results[0].summary, "");
    }

    #[test]
    fn stop_ends_the_follow_and_the_summary_wait_and_releases_the_wake_lock() {
        let (_dir, night) = rig();
        queue(&night, &["c-a"]);
        let mut host = Fake::new(0).with("c-a", 120, "idle", "Done a");
        host.night = Some(&night);
        host.stop_at = Some(30 * MINUTE);
        let report = run_night(&night, &host, &TIMING, &host.settings(), night_end(&host));
        assert!(host.now() < 32 * MINUTE);
        assert!(report.results.is_empty());
        assert_eq!(*host.awake.borrow(), [true, false]);

        let (_dir, night) = rig();
        queue(&night, &["c-a"]);
        let mut host = Fake::new(0).with("c-a", 5, "idle", "old summary");
        host.night = Some(&night);
        host.stop_at = Some(10 * MINUTE);
        let report = run_night(&night, &host, &Timing { summary: 120 * MINUTE, ..TIMING }, &host.settings(), night_end(&host));
        assert!(host.now() < 12 * MINUTE);
        assert_eq!(outcomes(&report), [("c-a".to_string(), Outcome::Done)]);
        assert_eq!(*host.awake.borrow(), [true, false]);
    }

    #[test]
    fn a_chat_that_cannot_be_read_tonight_stays_queued() {
        let (_dir, night) = rig();
        queue(&night, &["c-a", "c-b"]);
        let mut host = Fake::new(0).with("c-a", 5, "idle", "Done a").with("c-b", 5, "idle", "Done b");
        host.offline = Some("c-a");
        let report = run_night(&night, &host, &TIMING, &host.settings(), night_end(&host));
        assert_eq!(outcomes(&report), [("c-b".to_string(), Outcome::Done)]);
        assert_eq!(left(&night), ["c-a"]);
    }

    #[test]
    fn lookup_drops_only_what_is_really_gone() {
        let data = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let p = project.path().to_str().unwrap();
        let chats = Chats::new(data.path().to_path_buf());
        let made = chats.create(p).unwrap();
        assert_eq!(lookup(&chats, p, &made.id).unwrap().map(|m| m.id), Some(made.id.clone()));
        assert_eq!(lookup(&chats, p, "c-nope"), Ok(None));
        assert_eq!(lookup(&chats, project.path().join("gone").to_str().unwrap(), &made.id), Ok(None));
        let file = chats.dir(p, &made.id).unwrap().join("chat.json");
        fs::remove_file(&file).unwrap();
        fs::create_dir(&file).unwrap();
        assert!(lookup(&chats, p, &made.id).is_err());
    }

    #[test]
    fn send_now_claims_the_item_before_sending_and_puts_it_back_on_failure() {
        let (_dir, night) = rig();
        queue(&night, &["c-a", "c-b"]);
        let id = |chat: &str| night.list().into_iter().find(|i| i.chat == chat).unwrap().id;
        let idle = |i: &NightItem| Ok(Some(meta(&i.chat, "A")));
        let a = id("c-a");
        assert_eq!(send_now(&night, &a, idle, |_| Err("boom".into())), Err("boom".into()));
        assert_eq!(left(&night), ["c-a", "c-b"]);
        let busy = |i: &NightItem| Ok(Some(ChatMeta { status: "running".into(), ..meta(&i.chat, "A") }));
        assert!(send_now(&night, &a, busy, |_| panic!("sent to a busy chat")).is_err());
        assert!(send_now(&night, &a, |_| Err("offline".into()), |_| panic!("sent offline")).is_err());
        assert_eq!(left(&night), ["c-a", "c-b"]);
        let sends = Cell::new(0);
        assert_eq!(send_now(&night, &a, idle, |_| Ok(sends.set(sends.get() + 1))), Ok(()));
        assert_eq!(send_now(&night, &a, idle, |_| Ok(sends.set(sends.get() + 1))), Err(LEFT.into()));
        assert_eq!(sends.get(), 1);
        assert!(send_now(&night, &id("c-b"), |_| Ok(None), |_| panic!("sent to a gone chat")).is_err());
        assert!(left(&night).is_empty());
    }

    #[test]
    fn the_ceiling_waits_for_a_reading_taken_now() {
        let read = Arc::new(AtomicBool::new(false));
        let tries = Cell::new(0);
        fresh(
            || {
                tries.set(tries.get() + 1);
                let read = read.clone();
                (tries.get() == 3).then(|| {
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(50));
                        read.store(true, Ordering::SeqCst);
                    })
                })
            },
            |_| {},
            20,
        );
        assert!(read.load(Ordering::SeqCst));
        assert_eq!(tries.get(), 3);
        let tries = Cell::new(0);
        fresh(|| { tries.set(tries.get() + 1); None }, |_| {}, 20);
        assert_eq!(tries.get(), 20);
        fresh(|| Some(std::thread::spawn(|| panic!("probe died"))), |_| {}, 20);
    }
}
