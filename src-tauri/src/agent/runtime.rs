use super::claude;
use super::codex;
use super::launch::{self, FreeCtx, LaunchCtx, Protocol};
use super::oneshot;
use super::placelock;
use super::signals::{self, Effect, Turn};
use super::summary;
use super::switch::{Pool, SettingsSource, Switching, provider_for};
use crate::accounts::{Accounts, Provider};
use crate::chats::{AutoNote, ChatMeta, Chats, title_from};
use crate::git;
use crate::windows;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStderr, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::thread::JoinHandle;
use std::time::Duration;

pub(super) const HANDOFF: &str = "handoff.txt";
pub const SLEEP_AFTER: Duration = Duration::from_secs(10 * 60);
pub const IDLE_CHECK: Duration = Duration::from_secs(60);
const MODES: [&str; 4] = ["default", "acceptEdits", "plan", "auto"];

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Restored {
    pub files: usize,
    pub undo: String,
}

pub trait Sink: Send + Sync + 'static {
    fn line(&self, project: &str, chat: &str, seq: Option<u64>, line: &Value);
    fn meta(&self, project: &str, meta: &ChatMeta);
    fn catalog(&self, project: &str, value: &Value);
}

pub(super) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

pub(super) fn proc_key(project: &str, id: &str) -> String {
    format!("{}|{id}", windows::key(project))
}

pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tag: String = crate::formats::random_bytes::<6>().iter().map(|b| format!("{b:02x}")).collect();
    let temp = path.with_file_name(format!(".{name}.{tag}{}", crate::workspace::TEMP_SUFFIX));
    let result = fs::write(&temp, bytes).and_then(|_| fs::rename(&temp, path));
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

struct Io {
    stdin: ChildStdin,
    ready: bool,
    queue: Vec<Value>,
}

fn put(stdin: &mut ChildStdin, value: &Value) -> Result<(), String> {
    let mut text = serde_json::to_string(value).map_err(|e| e.to_string())?;
    text.push('\n');
    stdin
        .write_all(text.as_bytes())
        .and_then(|_| stdin.flush())
        .map_err(|e| format!("The agent didn't get the message: {e}"))
}

pub(super) struct Proc {
    pub(super) serial: u64,
    pub(super) protocol: Protocol,
    pub(super) account: Option<String>,
    pub(super) free_url: Option<String>,
    pub(super) mcp_off: Vec<String>,
    pub(super) provider: Option<Provider>,
    pub(super) lead: bool,
    pub(super) replaced: AtomicBool,
    pub(super) codex: Mutex<codex::Session>,
    pub(super) project: String,
    pub(super) id: String,
    pub(super) child: Mutex<Child>,
    pub(super) io: Mutex<Io>,
    pub(super) turn: Mutex<Turn>,
    pub(super) asks: Mutex<HashSet<String>>,
    pub(super) deferred: Mutex<HashMap<String, Value>>,
    pub(super) streams: Mutex<Option<(ChildStdout, ChildStderr)>>,
    pub(super) reader: Mutex<Option<JoinHandle<()>>>,
    pub(super) killed: AtomicBool,
    pub(super) used: AtomicU64,
}

impl Proc {
    fn kill(&self) {
        if self.killed.swap(true, Ordering::SeqCst) {
            return;
        }
        let mut child = lock(&self.child);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let _ = Command::new("taskkill")
                .args(["/PID", &child.id().to_string(), "/T", "/F"])
                .creation_flags(0x0800_0000)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        let _ = child.kill();
        let _ = child.wait();
    }

    fn alive(&self) -> bool {
        !self.killed.load(Ordering::SeqCst)
    }

    fn touch(&self) {
        self.used.store(now_ms(), Ordering::SeqCst);
    }

    fn quiet_for(&self, now: u64) -> Duration {
        Duration::from_millis(now.saturating_sub(self.used.load(Ordering::SeqCst)))
    }
}

impl Drop for Proc {
    fn drop(&mut self) {
        self.kill();
    }
}

pub type FreeSource = Arc<dyn Fn() -> Result<FreeCtx, String> + Send + Sync>;
pub type NameSource = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;
pub type SecretSource = Arc<dyn Fn() -> Vec<String> + Send + Sync>;
pub(super) struct Core {
    pub(super) me: Weak<Core>,
    pub(super) chats: Arc<Chats>,
    pub(super) sink: Arc<dyn Sink>,
    pub(super) catalog_dir: PathBuf,
    pub(super) procs: Mutex<HashMap<String, Arc<Proc>>>,
    pub(super) launch: Mutex<()>,
    pub(super) free: Mutex<Option<FreeSource>>,
    pub(super) free_names: Mutex<Option<NameSource>>,
    pub(super) secrets: Mutex<Option<SecretSource>>,
    pub(super) pool: Mutex<Option<Arc<Pool>>>,
    pub(super) carry: Mutex<HashMap<String, String>>,
    pub(super) flow: Mutex<()>,
    pub(super) serial: AtomicU64,
    pub(super) switching: Switching,
}

fn inert() -> Effect {
    Effect { meta_changed: false, record: false, catalog: None, turn_end: false, init_done: false }
}

fn control_label(request_id: &str) -> Option<&'static str> {
    match request_id {
        "fluw-model" => Some("Model"),
        "fluw-mode" => Some("Mode"),
        "fluw-flags" => Some("Effort"),
        "fluw-remote" => Some("Remote control"),
        _ => None,
    }
}

fn error_text(response: &Value) -> String {
    response.get("error").and_then(Value::as_str).unwrap_or("unknown error").to_string()
}

impl Core {
    fn ingest(&self, project: &str, id: &str, turn: &mut Turn, line: &Value) -> Effect {
        if line.get("type").and_then(Value::as_str) == Some("stream_event") {
            self.sink.line(project, id, None, line);
            return inert();
        }
        let _flow = lock(&self.flow);
        let Ok(mut meta) = self.chats.get(project, id) else { return inert() };
        let spent_before = meta.cost_usd;
        let worked = meta.status == "running" || meta.status == "waiting";
        let summary_before = meta.summary.clone();
        let effect = signals::apply(&mut meta, turn, line);
        if meta.status == "waiting" && meta.summary != summary_before {
            meta.summary = self.redact(&meta.summary);
        }
        if meta.operator != "free" {
            crate::costs::add(&self.catalog_dir.with_file_name("costs.jsonl"), meta.cost_usd - spent_before, now_ms() as i64);
        }
        let seq = if effect.record { self.chats.append(project, id, line).ok() } else { None };
        self.sink.line(project, id, seq, line);
        if effect.meta_changed {
            if self.chats.save(project, &meta).is_ok() {
                self.sink.meta(project, &meta);
            }
        }
        if worked && (meta.status == "idle" || meta.status == "error") {
            if let Some(core) = self.me.upgrade() {
                let (project, id) = (project.to_string(), id.to_string());
                std::thread::spawn(move || core.summarize(&project, &id));
            }
        }
        if let Some(mut catalog) = effect.catalog.clone() {
            if meta.operator == "free" {
                if let Some(fields) = catalog.as_object_mut() {
                    fields.remove("models");
                }
            }
            let catalog = &catalog;
            self.store_catalog(project, catalog);
            self.sink.catalog(project, catalog);
        }
        effect
    }

    fn secrets(&self) -> Vec<String> {
        lock(&self.secrets).clone().map(|source| source()).unwrap_or_default()
    }

    fn redact(&self, text: &str) -> String {
        let secrets = self.secrets();
        crate::free::admin::redact(text, &secrets.iter().map(String::as_str).collect::<Vec<_>>())
    }

    fn summarize(&self, project: &str, id: &str) {
        let enabled = self.pool().is_some_and(|p| (p.settings)().free_fluw_tasks);
        let free = if enabled { self.free_ctx().ok() } else { None };
        let secrets = self.secrets();
        let env = oneshot::free(enabled, free);
        let ask = (!env.is_empty()).then(|| move |prompt: &str| oneshot::run(Path::new(project), prompt, "", env));
        let transcript = self.chats.transcript(project, id);
        let line = summary::line(&transcript, ask, &secrets.iter().map(String::as_str).collect::<Vec<_>>());
        if !line.is_empty() {
            let _ = self.update_meta(project, id, |m| {
                if m.status != "waiting" && summary::same_turn(&transcript, &self.chats.transcript(project, id)) {
                    m.summary = line;
                }
            });
        }
    }

    fn store_catalog(&self, project: &str, catalog: &Value) {
        if let Some(models) = catalog.get("models").filter(|m| m.as_array().is_some_and(|a| !a.is_empty())) {
            let _ = write_atomic(&self.catalog_dir.join("models.json"), models.to_string().as_bytes());
        }
        if let Some(commands) = catalog.get("commands") {
            let label = windows::label_for(&windows::key(project));
            let _ = write_atomic(&self.catalog_dir.join("commands").join(format!("{label}.json")), commands.to_string().as_bytes());
        }
    }

    pub(super) fn note(&self, project: &str, id: &str, line: Value) {
        self.ingest(project, id, &mut Turn::default(), &line);
    }

    fn settle(&self, project: &str, id: &str) {
        let busy = self.chats.get(project, id).is_ok_and(|m| m.status == "running" || m.status == "waiting");
        if busy && self.proc_of(project, id).is_none() && !self.switching.active(&proc_key(project, id)) {
            self.note(project, id, json!({"type": "fluw_exit"}));
        }
    }

    fn list(&self, project: &str) -> Vec<ChatMeta> {
        for meta in self.chats.list(project) {
            if meta.status == "running" || meta.status == "waiting" {
                self.settle(project, &meta.id);
            }
        }
        self.chats.list(project)
    }

    fn note_proc(&self, proc: &Proc, line: Value) -> Effect {
        let mut turn = lock(&proc.turn);
        self.ingest(&proc.project, &proc.id, &mut turn, &line)
    }

    pub(super) fn update_meta(&self, project: &str, id: &str, change: impl FnOnce(&mut ChatMeta)) -> Result<ChatMeta, String> {
        let _flow = lock(&self.flow);
        let mut meta = self.chats.get(project, id)?;
        let before = meta.clone();
        change(&mut meta);
        if meta != before {
            self.chats.save(project, &meta)?;
            self.sink.meta(project, &meta);
        }
        Ok(meta)
    }

    fn proc_of(&self, project: &str, id: &str) -> Option<Arc<Proc>> {
        lock(&self.procs).get(&proc_key(project, id)).filter(|p| p.alive()).cloned()
    }

    pub(super) fn free_ctx(&self) -> Result<FreeCtx, String> {
        let source = lock(&self.free).clone().ok_or(launch::FREE_NOT_RUNNING)?;
        source()
    }

    pub(super) fn free_name(&self, model: &str) -> Option<String> {
        let names = lock(&self.free_names).clone()?;
        names(model)
    }

    fn spawn(&self, project: &str, id: &str) -> Result<Arc<Proc>, String> {
        let meta = self.chats.get(project, id)?;
        let paid = self.pool().and_then(|pool| {
            let provider = provider_for(&meta.operator)?;
            let account = self.account_of(&pool, &meta, provider);
            Some((pool, provider, account))
        });
        if let Some((pool, _, account)) = &paid {
            pool.accounts.prepare(account)?;
        }
        let account_dir = paid.as_ref().and_then(|(pool, _, account)| {
            if pool.accounts.env_for(account).is_empty() { None } else { pool.accounts.config_dir(account) }
        });
        let ctx = LaunchCtx {
            project: PathBuf::from(project),
            dir: self.chats.dir(project, id)?,
            fluw_exe: std::env::current_exe().map_err(|e| e.to_string())?,
            account_dir,
            free: if meta.operator == "free" { Some(self.free_ctx()?) } else { None },
            mcp_off: self.mcp_off(project),
            tools: crate::tools::relay::current(),
        };
        let free_url = ctx.free.as_ref().and_then(|f| f.endpoint.as_ref().map(|(url, _)| url.clone()));
        let launch = launch::launch(&meta, &ctx)?;
        let label = launch::operator_label(&meta.operator);
        let mut command = crate::process::command(&launch.exe, Path::new(project));
        command.args(&launch.args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        for (key, value) in &launch.env {
            command.env(key, value);
        }
        let mut child = command.spawn().map_err(|e| format!("Couldn't start {label}: {e}"))?;
        crate::process::bind_to_job(&child);
        let (Some(mut stdin), Some(stdout), Some(stderr)) = (child.stdin.take(), child.stdout.take(), child.stderr.take()) else {
            let _ = child.kill();
            return Err(format!("Couldn't open the {label} pipes"));
        };
        let mut session = codex::Session::default();
        if let Some(summary) = lock(&self.carry).remove(&proc_key(project, id)) {
            session.summary_if_resume_fails(summary);
        }
        let handshake = match launch.protocol {
            Protocol::Claude => claude::initialize(),
            Protocol::Codex => {
                session.configure(&meta.mode, &meta.effort, &meta.model);
                if crate::studio::place(Path::new(project)).is_some() {
                    session.check_place_lock();
                }
                session.start(Path::new(project), meta.session_id.as_deref())
            }
        };
        if let Err(e) = put(&mut stdin, &handshake) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(e);
        }
        Ok(Arc::new(Proc {
            serial: self.serial.fetch_add(1, Ordering::SeqCst),
            protocol: launch.protocol,
            account: paid.as_ref().map(|(_, _, account)| account.clone()),
            free_url: free_url.clone(),
            mcp_off: ctx.mcp_off.clone(),
            provider: paid.as_ref().map(|(_, provider, _)| *provider),
            lead: meta.lead,
            replaced: AtomicBool::new(false),
            codex: Mutex::new(session),
            project: project.to_string(),
            id: id.to_string(),
            child: Mutex::new(child),
            io: Mutex::new(Io { stdin, ready: launch.protocol == Protocol::Codex, queue: Vec::new() }),
            turn: Mutex::new(Turn::default()),
            asks: Mutex::new(HashSet::new()),
            deferred: Mutex::new(HashMap::new()),
            streams: Mutex::new(Some((stdout, stderr))),
            reader: Mutex::new(None),
            killed: AtomicBool::new(false),
            used: AtomicU64::new(now_ms()),
        }))
    }

    fn mcp_off(&self, project: &str) -> Vec<String> {
        launch::disabled_mcp(self.catalog_dir.parent().unwrap_or(&self.catalog_dir), project)
    }

    fn stale(&self, proc: &Proc, project: &str, id: &str) -> bool {
        let Ok(meta) = self.chats.get(project, id) else { return false };
        if meta.status == "running" || meta.status == "waiting" {
            return false;
        }
        if proc.lead != meta.lead || self.mcp_off(project) != proc.mcp_off {
            return true;
        }
        if meta.operator == "free" {
            let url = self.free_ctx().ok().and_then(|f| f.endpoint.map(|(url, _)| url));
            return proc.free_url != url;
        }
        match (self.pool(), provider_for(&meta.operator)) {
            (Some(pool), Some(provider)) => proc.account.as_deref() != Some(self.account_of(&pool, &meta, provider).as_str()),
            _ => false,
        }
    }

    pub(super) fn ensure(self: &Arc<Self>, project: &str, id: &str, start: bool) -> Result<Arc<Proc>, String> {
        let _launch = lock(&self.launch);
        let current = self.proc_of(project, id).filter(|p| {
            let stale = self.stale(p, project, id);
            if stale {
                p.replaced.store(true, Ordering::SeqCst);
                let key = proc_key(project, id);
                self.close_where(false, false, |q| proc_key(&q.project, &q.id) == key);
            }
            !stale
        });
        let proc = match current {
            Some(p) => p,
            None => {
                let p = self.spawn(project, id).inspect_err(|e| {
                    if launch::free_error(e) {
                        self.note(project, id, json!({"type": "fluw_error", "text": e, "action": "free"}));
                    }
                })?;
                lock(&self.procs).insert(proc_key(project, id), p.clone());
                p
            }
        };
        proc.touch();
        if start {
            self.start(&proc);
        }
        Ok(proc)
    }

    fn warm(self: &Arc<Self>, project: &str, id: &str) {
        let Ok(meta) = self.chats.get(project, id) else { return };
        if matches!(meta.status.as_str(), "running" | "waiting") {
            return;
        }
        if meta.operator == "free" && !self.free_ctx().is_ok_and(|f| f.endpoint.is_some() && f.has_key) {
            return;
        }
        let _ = self.ensure(project, id, true);
    }

    pub(super) fn sleep_idle(&self, after: Duration) -> usize {
        let _launch = lock(&self.launch);
        let now = now_ms();
        let live: Vec<Arc<Proc>> = lock(&self.procs).values().cloned().collect();
        let quiet: Vec<String> = live
            .iter()
            .filter(|p| p.quiet_for(now) >= after && lock(&p.asks).is_empty())
            .filter(|p| !self.switching.active(&proc_key(&p.project, &p.id)))
            .filter(|p| self.chats.get(&p.project, &p.id).is_ok_and(|m| !matches!(m.status.as_str(), "running" | "waiting") && m.remote_url.is_none()))
            .map(|p| {
                p.replaced.store(true, Ordering::SeqCst);
                proc_key(&p.project, &p.id)
            })
            .collect();
        if !quiet.is_empty() {
            self.close_where(false, true, |p| quiet.contains(&proc_key(&p.project, &p.id)));
        }
        quiet.len()
    }

    fn start(self: &Arc<Self>, proc: &Arc<Proc>) {
        let Some((stdout, stderr)) = lock(&proc.streams).take() else { return };
        let (core, p) = (self.clone(), proc.clone());
        std::thread::spawn(move || core.read_stderr(&p, stderr));
        let (core, p) = (self.clone(), proc.clone());
        *lock(&proc.reader) = Some(std::thread::spawn(move || {
            core.read_stdout(&p, stdout);
            core.finish(&p);
        }));
    }

    fn read_stderr(&self, proc: &Proc, stderr: ChildStderr) {
        let mut reader = BufReader::new(stderr);
        let mut buf = Vec::new();
        loop {
            buf.clear();
            if !matches!(reader.read_until(b'\n', &mut buf), Ok(n) if n > 0) {
                break;
            }
            if proc.replaced.load(Ordering::SeqCst) {
                break;
            }
            let text = String::from_utf8_lossy(&buf);
            let text = text.trim();
            if !text.is_empty() {
                self.note_proc(proc, json!({"type": "fluw_stderr", "text": text}));
            }
        }
    }

    fn read_stdout(self: &Arc<Self>, proc: &Proc, stdout: ChildStdout) {
        let mut reader = BufReader::new(stdout);
        let mut buf = Vec::new();
        loop {
            buf.clear();
            if !matches!(reader.read_until(b'\n', &mut buf), Ok(n) if n > 0) {
                break;
            }
            if proc.replaced.load(Ordering::SeqCst) {
                break;
            }
            proc.touch();
            let text = String::from_utf8_lossy(&buf);
            let text = text.trim();
            if text.is_empty() {
                continue;
            }
            match serde_json::from_str::<Value>(text) {
                Ok(line) if line.is_object() => match proc.protocol {
                    Protocol::Claude => self.handle(proc, &line),
                    Protocol::Codex => self.handle_codex(proc, &line),
                },
                _ => {
                    self.note_proc(proc, json!({"type": "fluw_stderr", "text": text}));
                }
            }
        }
    }

    fn handle(self: &Arc<Self>, proc: &Proc, line: &Value) {
        if line.get("type").and_then(Value::as_str) == Some("control_request")
            && line.pointer("/request/subtype").and_then(Value::as_str) == Some("can_use_tool")
        {
            if let Some(id) = line.get("request_id").and_then(Value::as_str) {
                lock(&proc.asks).insert(id.to_string());
            }
        }
        let effect = self.note_proc(proc, line.clone());
        if let Some(response) = line.get("response").filter(|_| line.get("type").and_then(Value::as_str) == Some("control_response")) {
            if response.get("subtype").and_then(Value::as_str) == Some("error") {
                let request_id = response.get("request_id").and_then(Value::as_str).unwrap_or("");
                if request_id == "fluw-init" {
                    self.note_proc(proc, json!({"type": "fluw_error", "text": format!("Claude Code didn't initialize: {}", error_text(response))}));
                } else if let Some(label) = control_label(request_id) {
                    self.note_proc(proc, json!({"type": "fluw_notice", "text": format!("{label} didn't change: {}", error_text(response))}));
                }
            }
        }
        if effect.init_done {
            self.open_pipe(proc);
        }
        if effect.turn_end {
            lock(&proc.asks).clear();
            self.flush_deferred(proc);
            self.watch_model(proc, line);
        }
        if let (Some(provider), Some(account)) = (proc.provider, &proc.account) {
            self.watch_limit(proc, provider, account, line);
            if effect.turn_end && proc.protocol == Protocol::Claude && !proc.replaced.load(Ordering::SeqCst) {
                let _ = self.write(proc, &crate::accounts::usage::claude_request());
            }
        }
    }

    fn handle_codex(self: &Arc<Self>, proc: &Proc, line: &Value) {
        let out = lock(&proc.codex).handle(line);
        for translated in &out.lines {
            self.handle(proc, translated);
        }
        for message in &out.send {
            if let Err(e) = self.write(proc, message) {
                self.note_proc(proc, json!({"type": "fluw_error", "text": e}));
            }
        }
        if let (Some(limits), Some(provider), Some(account)) = (&out.limits, proc.provider, &proc.account) {
            self.watch_limit(proc, provider, account, limits);
        }
    }

    fn open_pipe(&self, proc: &Proc) {
        let failure = {
            let mut io = lock(&proc.io);
            io.ready = true;
            let queued = std::mem::take(&mut io.queue);
            queued.iter().find_map(|v| put(&mut io.stdin, v).err())
        };
        if let Some(text) = failure {
            self.note_proc(proc, json!({"type": "fluw_error", "text": text}));
        }
    }

    fn flush_deferred(&self, proc: &Proc) {
        let pending: Vec<(String, Value)> = lock(&proc.deferred).drain().collect();
        for (what, value) in pending {
            self.apply_setting(proc, &what, &value);
        }
    }

    fn apply_setting(&self, proc: &Proc, what: &str, value: &Value) {
        let Ok(meta) = self.chats.get(&proc.project, &proc.id) else { return };
        let written = match proc.protocol {
            Protocol::Claude => {
                let message = match what {
                    "model" if meta.operator == "free" => claude::set_model(launch::free_model(&meta).unwrap_or(launch::FREE_AUTO)),
                    "model" => claude::set_model(&meta.model),
                    "mode" => claude::set_mode(&meta.mode),
                    _ => {
                        let (effort, ultracode) = launch::flags_of(&meta);
                        claude::flags(effort, ultracode)
                    }
                };
                self.write(proc, &message)
            }
            Protocol::Codex => {
                let mut session = lock(&proc.codex);
                match what {
                    "model" => session.set_model(&meta.model),
                    "mode" => session.set_mode(&meta.mode),
                    "effort" => session.set_effort(&meta.effort),
                    _ => {}
                }
                Ok(())
            }
        };
        match written {
            Ok(()) => {
                self.note_proc(proc, json!({"type": "fluw_setting", "what": what, "value": value}));
            }
            Err(text) => {
                self.note_proc(proc, json!({"type": "fluw_error", "text": text}));
            }
        }
    }

    pub(super) fn write(&self, proc: &Proc, value: &Value) -> Result<(), String> {
        proc.touch();
        let mut io = lock(&proc.io);
        if io.ready {
            put(&mut io.stdin, value)
        } else {
            io.queue.push(value.clone());
            Ok(())
        }
    }

    fn finish(&self, proc: &Arc<Proc>) {
        {
            let mut procs = lock(&self.procs);
            let key = proc_key(&proc.project, &proc.id);
            if procs.get(&key).is_some_and(|p| p.serial == proc.serial) {
                procs.remove(&key);
            }
        }
        proc.killed.store(true, Ordering::SeqCst);
        lock(&proc.asks).clear();
        crate::tools::cancel(&proc.project, &proc.id);
        if !proc.replaced.load(Ordering::SeqCst) {
            self.note_proc(proc, json!({"type": "fluw_exit"}));
        }
        let _ = lock(&proc.child).wait();
    }

    fn send(self: &Arc<Self>, project: &str, id: &str, text: &str, attachments: &[String]) -> Result<(), String> {
        let files = self.chats.checked(project, id, attachments)?;
        self.route(project, id)?;
        let handoff_file = self.chats.dir(project, id)?.join(HANDOFF);
        let said = format!("{}{text}", fs::read_to_string(&handoff_file).unwrap_or_default());
        let claude_message = if self.chats.get(project, id)?.operator == "codex" { None } else { Some(claude::user(&said, &files)?) };
        self.update_meta(project, id, |m| {
            if m.title == "New chat" {
                m.title = title_from(text);
            }
        })?;
        let proc = match self.ensure(project, id, false) {
            Ok(p) => p,
            Err(e) => {
                if !launch::free_error(&e) {
                    self.note(project, id, json!({"type": "fluw_error", "text": e}));
                }
                return Err(e);
            }
        };
        let index_guard = git::index_lock();
        let mut user = json!({"type": "fluw_user", "text": text, "attachments": files, "ts": now_ms()});
        if git::is_repo(Path::new(project)) {
            match self.restore_point(project, id, "") {
                Ok(sha) => user["checkpoint"] = json!(sha),
                Err(e) => {
                    self.note_proc(&proc, json!({"type": "fluw_notice", "text": format!("Couldn't save a restore point: {e}")}));
                }
            }
        }
        self.note_proc(&proc, user);
        drop(index_guard);
        self.start(&proc);
        let messages = match (proc.protocol, claude_message) {
            (Protocol::Claude, Some(message)) => vec![message],
            _ => lock(&proc.codex).say(&said, &files),
        };
        for message in &messages {
            if let Err(e) = self.write(&proc, message) {
                self.note_proc(&proc, json!({"type": "fluw_error", "text": e}));
                return Err(e);
            }
        }
        let _ = fs::remove_file(handoff_file);
        Ok(())
    }

    fn set_operator(&self, project: &str, id: &str, operator: &str, model: Option<String>, effort: Option<String>) -> Result<ChatMeta, String> {
        if !matches!(operator, "claude" | "codex" | "free") {
            return Err("Unknown operator".into());
        }
        let meta = self.chats.get(project, id)?;
        if meta.status == "running" || meta.status == "waiting" {
            return Err("Stop the agent before changing the operator".into());
        }
        let (model, effort) = self.fit(project, id, operator, &model.unwrap_or_default(), &effort.unwrap_or_default());
        let on_fallback = meta.fallback
            && meta.operator == "free"
            && operator != "free"
            && self.pool().is_some_and(|pool| self.provider_of(&pool, &meta) == provider_for(operator));
        if on_fallback {
            return self.update_meta(project, id, |m| {
                m.model = model.clone();
                m.effort = effort.clone();
            });
        }
        if meta.operator == operator {
            let meta = self.update_meta(project, id, |m| {
                m.model = model.clone();
                m.effort = effort.clone();
            })?;
            if let Some(proc) = self.proc_of(project, id) {
                self.apply_setting(&proc, "model", &json!(model));
                self.apply_setting(&proc, "effort", &json!(effort));
            }
            return Ok(meta);
        }
        let handoff_file = self.chats.dir(project, id)?.join(HANDOFF);
        match launch::handoff(&self.chats.transcript(project, id), &meta.operator) {
            Some(text) => fs::write(&handoff_file, text).map_err(|e| e.to_string())?,
            None => {
                let _ = fs::remove_file(&handoff_file);
            }
        }
        let key = proc_key(project, id);
        self.close_where(true, false, |p| proc_key(&p.project, &p.id) == key);
        let meta = self.update_meta(project, id, |m| {
            m.operator = operator.to_string();
            m.model = model;
            m.effort = effort;
            m.session_id = None;
            m.active_model = String::new();
            m.context_tokens = 0;
            m.context_window = 0;
            m.remote_url = None;
            m.ultracode = false;
            m.account = None;
            m.fallback = false;
            m.lead = m.lead && operator != "codex";
        })?;
        self.note(project, id, json!({"type": "fluw_operator", "operator": operator, "label": launch::operator_label(operator)}));
        Ok(meta)
    }

    fn restore_point(&self, project: &str, id: &str, suffix: &str) -> Result<String, String> {
        let index = self.chats.dir(project, id)?.join("snapshot.index");
        let refname = format!("refs/fluw/{id}/{}{suffix}", now_ms());
        git::snapshot(Path::new(project), &index, Some(&refname), "Fluw restore point")
    }

    fn restore(&self, project: &str, id: &str, to: &str, label: &str) -> Result<Restored, String> {
        let _index = git::index_lock();
        let meta = self.chats.get(project, id)?;
        if meta.status == "running" || meta.status == "waiting" {
            return Err("Stop the agent before restoring files".into());
        }
        let dir = Path::new(project);
        let index = self.chats.dir(project, id)?.join("snapshot.index");
        let paths: Vec<String> = git::changes(dir, &index, to)?.into_iter().map(|f| f.path).collect();
        if paths.is_empty() {
            return Ok(Restored { files: 0, undo: String::new() });
        }
        let undo = self.restore_point(project, id, "-undo")?;
        git::restore(dir, to, &paths)?;
        self.note(project, id, json!({"type": "fluw_restored", "to": to, "label": label, "files": paths.len(), "ts": now_ms()}));
        Ok(Restored { files: paths.len(), undo })
    }

    fn reply(&self, project: &str, id: &str, request_id: &str, allow: bool, input: Option<Value>, message: Option<String>) -> Result<(), String> {
        let answered = || "This request was already answered".to_string();
        let proc = self.proc_of(project, id).ok_or_else(answered)?;
        if !lock(&proc.asks).remove(request_id) {
            return Err(answered());
        }
        let body = match proc.protocol {
            Protocol::Claude => claude::reply(request_id, allow, &input.unwrap_or_else(|| json!({})), message.as_deref().unwrap_or("")),
            Protocol::Codex => lock(&proc.codex).reply(request_id, allow).ok_or_else(answered)?,
        };
        self.note_proc(&proc, json!({"type": "fluw_reply", "requestId": request_id, "allow": allow}));
        if let Err(e) = self.write(&proc, &body) {
            self.note_proc(&proc, json!({"type": "fluw_error", "text": e}));
            return Err(e);
        }
        Ok(())
    }

    fn stop(&self, project: &str, id: &str) -> Result<(), String> {
        crate::tools::cancel(project, id);
        if self.switching.request_stop(&proc_key(project, id)) {
            self.note(project, id, json!({"type": "fluw_stopped"}));
            self.note(project, id, json!({"type": "fluw_exit"}));
            return Ok(());
        }
        let Some(proc) = self.proc_of(project, id) else {
            self.settle(project, id);
            return Ok(());
        };
        {
            let mut turn = lock(&proc.turn);
            let busy = self.chats.get(project, id).is_ok_and(|m| m.status == "running" || m.status == "waiting");
            if !busy {
                return Ok(());
            }
            turn.stopping = true;
            lock(&proc.asks).clear();
            self.ingest(project, id, &mut turn, &json!({"type": "fluw_stopped"}));
        }
        match proc.protocol {
            Protocol::Claude => self.write(&proc, &claude::interrupt()),
            Protocol::Codex => match lock(&proc.codex).interrupt() {
                Some(message) => self.write(&proc, &message),
                None => Ok(()),
            },
        }
    }

    fn set(&self, project: &str, id: &str, what: &str, value: &Value) -> Result<ChatMeta, String> {
        let text = || value.as_str().map(str::to_string).ok_or_else(|| format!("{what} needs text"));
        if what == "model" && self.chats.get(project, id)?.fallback {
            return Err("The model is fixed while your accounts are out".into());
        }
        if what == "lead" {
            let on = value.as_bool().ok_or("lead needs true or false")?;
            if on && self.chats.get(project, id)?.operator == "codex" {
                return Err("Lead works with Claude Code and Free models only".into());
            }
            let meta = self.update_meta(project, id, |m| m.lead = on)?;
            if on && meta.mode != "plan" {
                return self.set(project, id, "mode", &json!("plan"));
            }
            return Ok(meta);
        }
        let (model, mode, effort, ultracode) = match what {
            "model" => {
                let meta = self.chats.get(project, id)?;
                let (model, effort) = self.fit(project, id, &meta.operator, &text()?, &meta.effort);
                let changed = (effort != meta.effort).then_some(effort);
                (Some(model), None, changed, None)
            }
            "mode" => {
                let mode = text()?;
                if !MODES.contains(&mode.as_str()) {
                    return Err("Unknown mode".into());
                }
                (None, Some(mode), None, None)
            }
            "effort" => (None, None, Some(text()?), None),
            "ultracode" => (None, None, None, Some(value.as_bool().ok_or("ultracode needs true or false")?)),
            _ => return Err(format!("Unknown setting: {what}")),
        };
        let effort_changed = what == "model" && effort.is_some();
        let meta = self.update_meta(project, id, |m| {
            if let Some(v) = model {
                m.model = v;
            }
            if let Some(v) = mode {
                m.mode = v;
            }
            if let Some(v) = effort {
                m.effort = v;
            }
            if let Some(v) = ultracode {
                m.ultracode = v;
            }
        })?;
        if let Some(proc) = self.proc_of(project, id) {
            let mut changes = vec![(what.to_string(), value.clone())];
            if what == "model" && effort_changed {
                changes.push(("effort".into(), json!(meta.effort)));
            }
            for (what, value) in changes {
                if meta.status == "running" || meta.status == "waiting" {
                    lock(&proc.deferred).insert(what, value);
                } else {
                    self.apply_setting(&proc, &what, &value);
                }
            }
        }
        Ok(meta)
    }

    fn fit(&self, project: &str, id: &str, operator: &str, model: &str, effort: &str) -> (String, String) {
        let efforts = |list: &Value| list.as_array().map(|e| e.iter().filter_map(Value::as_str).map(str::to_string).collect::<Vec<_>>()).unwrap_or_default();
        let listed = match operator {
            "claude" => read_json_array(&self.catalog_dir.join("models.json")).as_array().and_then(|all| all.iter().find(|m| m["value"] == model).map(|m| efforts(&m["efforts"]))),
            "codex" => match codex::cached_models(self.codex_home(project, id).as_deref()) {
                Some(all) => match all.into_iter().find(|m| m.id == model) {
                    Some(m) => Some(m.efforts),
                    None if !model.is_empty() => return (String::new(), effort.to_string()),
                    None => None,
                },
                None => None,
            },
            _ => None,
        };
        launch::fit(operator, model, effort, listed.as_deref())
    }

    pub(super) fn codex_home(&self, project: &str, id: &str) -> Option<PathBuf> {
        let meta = self.chats.get(project, id).ok()?;
        let pool = self.pool()?;
        let account = self.account_of(&pool, &meta, Provider::Codex);
        if pool.accounts.env_for(&account).is_empty() { None } else { pool.accounts.config_dir(&account) }
    }

    fn remote(self: &Arc<Self>, project: &str, id: &str, on: bool) -> Result<(), String> {
        let meta = self.chats.get(project, id)?;
        if meta.operator == "codex" {
            return Err("Remote control works with Claude Code only".into());
        }
        let proc = self.ensure(project, id, true)?;
        if !on {
            self.update_meta(project, id, |m| m.remote_url = None)?;
        }
        self.write(&proc, &claude::remote(on, &format!("Fluw: {}", meta.title)))
    }

    pub(super) fn close_where(&self, join: bool, background: bool, matches: impl Fn(&Proc) -> bool) {
        let taken: Vec<Arc<Proc>> = {
            let mut procs = lock(&self.procs);
            let keys: Vec<String> = procs.iter().filter(|(_, p)| matches(p)).map(|(k, _)| k.clone()).collect();
            keys.iter().filter_map(|k| procs.remove(k)).collect()
        };
        let reap = move |taken: Vec<Arc<Proc>>| {
            for proc in taken {
                proc.kill();
                if join {
                    if let Some(handle) = lock(&proc.reader).take() {
                        let _ = handle.join();
                    }
                }
            }
        };
        if background {
            std::thread::spawn(move || reap(taken));
        } else {
            reap(taken);
        }
    }

    fn catalog(&self, project: &str) -> Value {
        let label = windows::label_for(&windows::key(project));
        json!({
            "models": read_json_array(&self.catalog_dir.join("models.json")),
            "commands": commands_for(&self.catalog_dir, &label),
        })
    }
}

fn read_json_array(path: &Path) -> Value {
    fs::read_to_string(path).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).unwrap_or_else(|| json!([]))
}

fn commands_for(catalog_dir: &Path, label: &str) -> Value {
    let dir = catalog_dir.join("commands");
    let own = dir.join(format!("{label}.json"));
    if own.is_file() {
        return read_json_array(&own);
    }
    let newest = fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .max_by_key(|(at, _)| *at);
    newest.map_or_else(|| json!([]), |(_, path)| read_json_array(&path))
}

#[derive(Clone)]
pub struct Runtime {
    core: Arc<Core>,
}

impl Runtime {
    pub fn new(chats: Arc<Chats>, sink: Arc<dyn Sink>, catalog_dir: PathBuf) -> Self {
        Self {
            core: Arc::new_cyclic(|me| Core {
                me: me.clone(),
                chats,
                sink,
                catalog_dir,
                procs: Mutex::new(HashMap::new()),
                launch: Mutex::new(()),
                free: Mutex::new(None),
                free_names: Mutex::new(None),
                secrets: Mutex::new(None),
                pool: Mutex::new(None),
                carry: Mutex::new(HashMap::new()),
                flow: Mutex::new(()),
                serial: AtomicU64::new(1),
                switching: Switching::default(),
            }),
        }
    }

    pub fn attach_free(&self, source: FreeSource) {
        *lock(&self.core.free) = Some(source);
    }

    pub fn attach_free_names(&self, names: NameSource) {
        *lock(&self.core.free_names) = Some(names);
    }

    pub fn attach_secrets(&self, secrets: SecretSource) {
        *lock(&self.core.secrets) = Some(secrets);
    }

    pub fn attach_accounts(&self, accounts: Arc<Accounts>, settings: SettingsSource) {
        *lock(&self.core.pool) = Some(Arc::new(Pool { accounts, settings }));
    }

    pub fn send(&self, project: &str, id: &str, text: &str, attachments: &[String]) -> Result<(), String> {
        self.core.send(project, id, text, attachments)
    }

    pub fn restore(&self, project: &str, id: &str, to: &str, label: &str) -> Result<Restored, String> {
        self.core.restore(project, id, to, label)
    }

    pub fn review_base(&self, project: &str, id: &str, sha: &str) -> Result<ChatMeta, String> {
        self.core.update_meta(project, id, |m| m.review_base = Some(sha.to_string()))
    }

    pub fn delete(&self, project: &str, id: &str) -> Result<(), String> {
        self.core.chats.dir(project, id)?;
        self.close(project, id);
        self.core.chats.delete(project, id)?;
        git::drop_refs(Path::new(project), &format!("refs/fluw/{id}/"));
        Ok(())
    }

    pub fn reply(&self, project: &str, id: &str, request_id: &str, allow: bool, input: Option<Value>, message: Option<String>) -> Result<(), String> {
        self.core.reply(project, id, request_id, allow, input, message)
    }

    pub fn stop(&self, project: &str, id: &str) -> Result<(), String> {
        self.core.stop(project, id)
    }

    pub fn chat_of_dir(&self, dir: &str) -> Option<(String, String)> {
        let same = |a: &Path| a.to_string_lossy().replace('\\', "/").eq_ignore_ascii_case(&dir.replace('\\', "/"));
        let procs = lock(&self.core.procs);
        procs.values().filter(|p| p.alive()).find(|p| self.core.chats.dir(&p.project, &p.id).is_ok_and(|d| same(&d))).map(|p| (p.project.clone(), p.id.clone()))
    }

    pub fn note(&self, project: &str, id: &str, line: Value) {
        match self.core.proc_of(project, id) {
            Some(proc) => {
                self.core.note_proc(&proc, line);
            }
            None => self.core.note(project, id, line),
        }
    }

    pub fn waiting(&self, project: &str, id: &str) -> bool {
        self.core.chats.get(project, id).is_ok_and(|m| m.status == "waiting")
    }

    pub fn set(&self, project: &str, id: &str, what: &str, value: &Value) -> Result<ChatMeta, String> {
        self.core.set(project, id, what, value)
    }

    pub fn set_operator(&self, project: &str, id: &str, operator: &str, model: Option<String>, effort: Option<String>) -> Result<ChatMeta, String> {
        self.core.set_operator(project, id, operator, model, effort)
    }

    pub fn codex_home(&self, project: &str, id: &str) -> Option<PathBuf> {
        self.core.codex_home(project, id)
    }

    pub fn route_under(&self, project: &str, id: &str, ceiling: u32) -> Result<(), String> {
        self.core.route_under(project, id, ceiling)
    }

    pub fn remote(&self, project: &str, id: &str, on: bool) -> Result<(), String> {
        self.core.remote(project, id, on)
    }

    pub fn list(&self, project: &str) -> Vec<ChatMeta> {
        self.core.list(project)
    }

    pub fn rename(&self, project: &str, id: &str, title: &str) -> Result<ChatMeta, String> {
        let title = title.trim();
        if title.is_empty() {
            return Err("The name can't be empty".into());
        }
        let title: String = title.chars().take(80).collect();
        self.core.update_meta(project, id, |m| m.title = title)
    }

    pub fn unlock_studio(&self, project: &str, id: &str, free: bool) -> Result<(), String> {
        let marker = self.core.chats.dir(project, id)?.join(placelock::FREE);
        if free {
            fs::write(&marker, "").map_err(|e| e.to_string())?;
        } else if let Err(e) = fs::remove_file(&marker) {
            if e.kind() != std::io::ErrorKind::NotFound {
                return Err(e.to_string());
            }
        }
        self.core.update_meta(project, id, |m| m.studio_free = free).map(|_| ())
    }

    pub fn set_auto(&self, project: &str, id: &str, auto: Option<AutoNote>) -> Result<ChatMeta, String> {
        self.core.update_meta(project, id, |m| m.auto = auto)
    }

    pub fn seen(&self, project: &str, id: &str) -> Result<ChatMeta, String> {
        self.core.update_meta(project, id, |m| m.unread = false)
    }

    pub fn catalog(&self, project: &str) -> Value {
        self.core.catalog(project)
    }

    pub fn close(&self, project: &str, id: &str) {
        let key = proc_key(project, id);
        self.core.close_where(true, false, |p| proc_key(&p.project, &p.id) == key);
    }

    pub fn close_project(&self, project: &str) {
        let key = windows::key(project);
        self.core.close_where(false, true, |p| windows::key(&p.project) == key);
    }

    pub fn close_label(&self, label: &str) {
        self.core.close_where(false, true, |p| windows::label_for(&windows::key(&p.project)) == label);
    }

    pub fn close_all(&self) {
        self.core.close_where(false, false, |_| true);
    }

    pub fn warm(&self, project: &str, id: &str) {
        self.core.warm(project, id)
    }

    pub fn sleep_idle(&self, after: Duration) -> usize {
        self.core.sleep_idle(after)
    }

    pub fn busy(&self) -> usize {
        let live: Vec<(String, String)> = lock(&self.core.procs).values().map(|p| (p.project.clone(), p.id.clone())).collect();
        live.iter().filter(|(project, id)| self.core.chats.get(project, id).is_ok_and(|m| m.status == "running" || m.status == "waiting")).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_with_no_catalog_yet_borrows_the_newest_one() {
        let dir = tempfile::tempdir().unwrap();
        let commands = dir.path().join("commands");
        fs::create_dir_all(&commands).unwrap();
        assert_eq!(commands_for(dir.path(), "p-new"), json!([]));
        fs::write(commands.join("p-old.json"), r#"[{"name":"old"}]"#).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        fs::write(commands.join("p-recent.json"), r#"[{"name":"makemodel"}]"#).unwrap();
        assert_eq!(commands_for(dir.path(), "p-new"), json!([{"name":"makemodel"}]));
        assert_eq!(commands_for(dir.path(), "p-old"), json!([{"name":"old"}]));
    }
}
