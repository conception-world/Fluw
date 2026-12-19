use super::channel::{self, Host};
use super::daemon::{self, Marker};
use super::registry::Registry;
use crate::process;
use serde::Serialize;
use serde_json::json;
use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const PORT_SILENCE: Duration = Duration::from_secs(30);
const PAIR_EVERY: Duration = Duration::from_secs(30);
// AVISO: the daemon drains for up to 1.5 s and then writes the base; a kill before 2.5 s loses edits.
const SHUTDOWN_WAIT: Duration = Duration::from_secs(3);
const TAKE_OVER_WAIT: Duration = Duration::from_secs(5);
const OWNER_WAIT: Duration = Duration::from_secs(15);
const TICK: Duration = Duration::from_millis(100);
const RESTART_AFTER: [Duration; 3] = [Duration::from_secs(1), Duration::from_secs(5), Duration::from_secs(30)];
const STEADY: Duration = Duration::from_secs(60);
const SHUTDOWN_LINE: &str = "shutdown: requested by the extension";
const CHANNEL_DOWN: &str = "The channel to the daemon dropped. Reconnecting.";
const NOT_RUNNING: &str = "Start Yeet first.";
const STILL_STARTING: &str = "Yeet is still starting. Try again in a moment.";
const TAKEN: &str = "Another editor is running Yeet. Take over to sync from Fluw.";
const OWNER_STARTING: &str = "The other Yeet is still starting. Try again in a moment.";
const OWNER_STARTING_LOG: &str = "The other Yeet is still starting. Taking over once it is ready.";
const TAKEN_OVER: &str = "Another editor took over Yeet.";
const NO_TOKEN: &str = "The Yeet daemon reported its port but no auth token. Update the daemon.";
static NEXT_SERIAL: AtomicU64 = AtomicU64::new(1);

#[derive(Serialize, Clone, Debug, PartialEq, Default)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Phase {
    #[default]
    Stopped,
    Starting {
        #[serde(skip_serializing_if = "Option::is_none")]
        scanned: Option<u64>,
    },
    Running { port: u16 },
    Crashed { message: String },
    Taken {
        pid: u32,
        port: u16,
        #[serde(skip_serializing_if = "Option::is_none")]
        editor: Option<String>,
    },
    Locked {
        #[serde(skip_serializing_if = "Option::is_none")]
        pid: Option<u32>,
    },
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub phase: Phase,
    pub connected: bool,
    pub remember: bool,
    pub daemon_found: bool,
}

pub trait Ui: Send + Sync + 'static {
    fn changed(&self, phase: &Phase, connected: bool);
    fn log(&self, line: &str);
    fn running(&self);
    fn remember(&self) -> bool;
    fn pick_folder(&self, prompt: &str) -> Option<String>;
    fn open_project(&self, path: &str);
}

#[derive(Default)]
struct Yeet {
    phase: Phase,
    connected: bool,
    serial: u64,
    proc: Option<Proc>,
    log: daemon::Log,
    heard: Option<Instant>,
    up_since: Option<Instant>,
    target: Option<(PathBuf, PathBuf)>,
    restarts: usize,
}

struct Proc {
    child: Child,
    outbox: Sender<String>,
    root: PathBuf,
    addr: Option<(u16, String)>,
    pairs: bool,
}

impl Proc {
    fn shut(mut self) {
        if let Some((port, token)) = self.addr.take()
            && channel::shutdown(port, &token)
        {
            let end = Instant::now() + SHUTDOWN_WAIT;
            while Instant::now() < end && matches!(self.child.try_wait(), Ok(None)) {
                thread::sleep(Duration::from_millis(25));
            }
        }
    }
}

impl Drop for Proc {
    fn drop(&mut self) {
        if !matches!(self.child.try_wait(), Ok(Some(_))) {
            process::kill_tree(self.child.id());
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
        if self.pairs {
            let _ = fs::remove_file(pairing_file(&self.root));
        }
    }
}

pub struct Yeets {
    slots: Mutex<HashMap<String, Yeet>>,
    port_timeout: Duration,
    owner_wait: Duration,
    registry: Registry,
    closing: Mutex<Vec<(String, JoinHandle<()>)>>,
}

impl Default for Yeets {
    fn default() -> Self {
        Self::new(PORT_SILENCE)
    }
}

pub fn pairing_file(root: &Path) -> PathBuf {
    root.join(".yeet").join("pairing")
}

pub fn write_pairing(root: &Path) -> Result<(), String> {
    fs::create_dir_all(root.join(".yeet")).map_err(|e| e.to_string())?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    fs::write(pairing_file(root), now.to_string()).map_err(|e| format!("Couldn't write .yeet/pairing: {e}"))
}

fn sync_kind(from: &str) -> Result<&'static str, String> {
    match from {
        "studio" => Ok("bulk_sync_from_studio_request"),
        "ide" => Ok("bulk_sync_from_ide_request"),
        _ => Err("Invalid sync direction.".into()),
    }
}

fn next_serial() -> u64 {
    NEXT_SERIAL.fetch_add(1, Ordering::Relaxed)
}

struct WindowHost {
    yeets: Arc<Yeets>,
    label: String,
    serial: u64,
    ui: Arc<dyn Ui>,
}

impl Host for WindowHost {
    fn alive(&self) -> bool {
        self.yeets.current(&self.label, self.serial, |_| ()).is_some()
    }

    fn connected(&self, up: bool) {
        let changed = self.yeets.current(&self.label, self.serial, |y| std::mem::replace(&mut y.connected, up) != up);
        if changed == Some(true) {
            self.yeets.emit(&self.label, &*self.ui);
        }
    }

    fn authed(&self) {
        if self.yeets.current(&self.label, self.serial, |_| self.ui.running()).is_some() {
            self.yeets.emit(&self.label, &*self.ui);
        }
    }

    fn pick_folder(&self, prompt: &str) -> Option<String> {
        self.ui.pick_folder(prompt)
    }

    fn open_project(&self, path: &str) {
        self.ui.open_project(path);
    }
}

impl Yeets {
    pub fn new(port_timeout: Duration) -> Self {
        Self::with_registry(port_timeout, Registry::system())
    }

    pub fn with_registry(port_timeout: Duration, registry: Registry) -> Self {
        Self { slots: Mutex::new(HashMap::new()), port_timeout, owner_wait: OWNER_WAIT, registry, closing: Mutex::new(Vec::new()) }
    }

    fn slots(&self) -> MutexGuard<'_, HashMap<String, Yeet>> {
        self.slots.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn current<T>(&self, label: &str, serial: u64, f: impl FnOnce(&mut Yeet) -> T) -> Option<T> {
        let mut slots = self.slots();
        let yeet = slots.get_mut(label).filter(|y| y.serial == serial)?;
        Some(f(yeet))
    }

    fn emit(&self, label: &str, ui: &dyn Ui) {
        let (phase, connected) = self.state(label);
        ui.changed(&phase, connected);
    }

    fn hear(&self, label: &str, serial: u64) {
        self.current(label, serial, |y| y.heard = Some(Instant::now()));
    }

    fn push_log(&self, label: &str, serial: u64, ui: &dyn Ui, line: String) {
        if self.current(label, serial, |y| y.log.push(line.clone())).is_some() {
            ui.log(&line);
        }
    }

    fn crash(self: &Arc<Self>, label: &str, serial: u64, ui: &Arc<dyn Ui>, message: &str, retry: bool) {
        let remember = retry && ui.remember();
        let taken = self.current(label, serial, |y| {
            if y.up_since.is_some_and(|t| t.elapsed() >= STEADY) {
                y.restarts = 0;
            }
            let wait = RESTART_AFTER.get(y.restarts).copied().filter(|_| remember && y.target.is_some());
            let first = wait.map_or_else(|| message.to_string(), |w| format!("{message} Restarting in {} s.", w.as_secs()));
            let tail = y.log.tail(5);
            y.serial = next_serial();
            y.phase = Phase::Crashed { message: if tail.is_empty() { first.clone() } else { format!("{first}\n{}", tail.join("\n")) } };
            y.connected = false;
            y.up_since = None;
            let again = wait.zip(y.target.clone()).map(|(wait, target)| {
                y.restarts += 1;
                (wait, target, y.serial, first)
            });
            (y.proc.take(), again)
        });
        let Some((proc, again)) = taken else { return };
        drop(proc);
        self.emit(label, &**ui);
        let Some((wait, (root, bin), serial, first)) = again else { return };
        self.push_log(label, serial, &**ui, format!("Yeet stopped: {first}"));
        let (this, name, ui) = (self.clone(), label.to_string(), ui.clone());
        thread::spawn(move || {
            let end = Instant::now() + wait;
            while Instant::now() < end {
                thread::sleep(TICK);
                if this.current(&name, serial, |_| ()).is_none() {
                    return;
                }
            }
            let _ = this.begin(&name, &root, &bin, ui, Some(serial));
        });
    }

    fn running(&self, label: &str, serial: u64, ui: &dyn Ui, port: u16, token: String) {
        let moved = self.current(label, serial, |y| {
            let starting = matches!(y.phase, Phase::Starting { .. });
            if starting {
                y.phase = Phase::Running { port };
                y.up_since = Some(Instant::now());
                if let Some(proc) = y.proc.as_mut() {
                    proc.addr = Some((port, token));
                    proc.pairs = true;
                }
            }
            starting
        });
        if moved == Some(true) {
            self.emit(label, ui);
        }
    }

    fn scanned(&self, label: &str, serial: u64, ui: &dyn Ui, files: u64) {
        let moved = self.current(label, serial, |y| {
            let starting = matches!(y.phase, Phase::Starting { .. });
            if starting {
                y.phase = Phase::Starting { scanned: Some(files) };
            }
            starting
        });
        if moved == Some(true) {
            self.emit(label, ui);
        }
    }

    fn exited(self: &Arc<Self>, label: &str, serial: u64, ui: &Arc<dyn Ui>, locked: Option<Option<u32>>) {
        let taken = self.current(label, serial, |y| (y.proc.take(), y.log.tail(20).iter().any(|l| l.contains(SHUTDOWN_LINE))));
        let Some((Some(mut proc), taken_over)) = taken else { return };
        let code = proc.child.wait().ok().and_then(|s| s.code());
        drop(proc);
        if let Some(pid) = locked {
            let moved = self.current(label, serial, |y| {
                y.serial = next_serial();
                y.phase = Phase::Locked { pid };
                y.connected = false;
                y.up_since = None;
            });
            if moved.is_some() {
                self.emit(label, &**ui);
            }
            return;
        }
        if taken_over {
            return self.crash(label, serial, ui, TAKEN_OVER, false);
        }
        let message = code.map_or_else(|| "The Yeet daemon closed.".to_string(), |c| format!("The Yeet daemon closed (code {c})."));
        self.crash(label, serial, ui, &message, true);
    }

    fn read_stdout(
        self: &Arc<Self>,
        label: &str,
        serial: u64,
        ui: Arc<dyn Ui>,
        stdout: ChildStdout,
        inbox: Receiver<String>,
        errors: JoinHandle<Option<Option<u32>>>,
    ) {
        let mut token: Option<String> = None;
        let mut inbox = Some(inbox);
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            let line = daemon::clean(&line);
            self.hear(label, serial);
            match daemon::marker(&line) {
                Some(Marker::Token(t)) => {
                    token = Some(t);
                    continue;
                }
                Some(Marker::Progress(files)) => {
                    self.scanned(label, serial, &*ui, files);
                    continue;
                }
                Some(Marker::Port(port)) => match (token.clone(), inbox.take()) {
                    (Some(token), Some(rx)) => {
                        self.running(label, serial, &*ui, port, token.clone());
                        let host = WindowHost { yeets: self.clone(), label: label.to_string(), serial, ui: ui.clone() };
                        thread::spawn(move || {
                            if channel::run(port, &token, &rx, &host).is_some() {
                                let message = "The daemon rejected the token. Stop and start again.";
                                host.yeets.crash(&host.label, serial, &host.ui, message, false);
                            }
                        });
                    }
                    (None, Some(_)) => {
                        self.push_log(label, serial, &*ui, line);
                        return self.crash(label, serial, &ui, NO_TOKEN, false);
                    }
                    _ => {}
                },
                None => {}
            }
            self.push_log(label, serial, &*ui, line);
        }
        let locked = errors.join().ok().flatten();
        self.exited(label, serial, &ui, locked);
    }

    fn tick(self: &Arc<Self>, label: &str, serial: u64, root: &Path, ui: &Arc<dyn Ui>) {
        let mut paired: Option<Instant> = None;
        loop {
            thread::sleep(TICK);
            let Some((phase, heard)) = self.current(label, serial, |y| (y.phase.clone(), y.heard)) else { return };
            match phase {
                Phase::Starting { .. } if heard.is_none_or(|t| t.elapsed() >= self.port_timeout) => {
                    let message = format!("The Yeet daemon didn't report the port and was silent for {} s.", self.port_timeout.as_secs_f32());
                    return self.crash(label, serial, ui, &message, true);
                }
                Phase::Running { .. } if paired.is_none_or(|t| t.elapsed() >= PAIR_EVERY) => {
                    let _ = write_pairing(root);
                    if self.current(label, serial, |_| ()).is_none() {
                        let _ = fs::remove_file(pairing_file(root));
                        return;
                    }
                    paired = Some(Instant::now());
                }
                Phase::Starting { .. } | Phase::Running { .. } => {}
                _ => return,
            }
        }
    }

    pub fn start(self: &Arc<Self>, label: &str, root: &Path, bin: &Path, ui: Arc<dyn Ui>) -> Result<(), String> {
        self.begin(label, root, bin, ui, None)
    }

    fn begin(self: &Arc<Self>, label: &str, root: &Path, bin: &Path, ui: Arc<dyn Ui>, after: Option<u64>) -> Result<(), String> {
        let ours = |y: Option<&Yeet>| match after {
            Some(serial) => y.is_some_and(|y| y.serial == serial),
            None => !y.is_some_and(|y| matches!(y.phase, Phase::Starting { .. } | Phase::Running { .. })),
        };
        if !ours(self.slots().get(label)) {
            return Ok(());
        }
        self.await_closing(root);
        if !ours(self.slots().get(label)) {
            return Ok(());
        }
        let fresh = after.is_none();
        if let Some(entry) = self.registry.live(root) {
            let doomed = {
                let mut slots = self.slots();
                if !ours(slots.get(label)) {
                    return Ok(());
                }
                let yeet = slots.entry(label.to_string()).or_default();
                yeet.serial = next_serial();
                yeet.phase = Phase::Taken { pid: entry.pid, port: entry.port, editor: entry.editor.clone() };
                yeet.connected = false;
                if fresh {
                    yeet.log = daemon::Log::default();
                }
                yeet.proc.take()
            };
            drop(doomed);
            self.emit(label, &*ui);
            return Ok(());
        }
        let serial = next_serial();
        let doomed = {
            let mut slots = self.slots();
            if !ours(slots.get(label)) {
                return Ok(());
            }
            let yeet = slots.entry(label.to_string()).or_default();
            yeet.serial = serial;
            yeet.phase = Phase::Starting { scanned: None };
            yeet.connected = false;
            yeet.heard = Some(Instant::now());
            yeet.target = Some((root.to_path_buf(), bin.to_path_buf()));
            if fresh {
                yeet.log = daemon::Log::default();
                yeet.restarts = 0;
            }
            yeet.proc.take()
        };
        drop(doomed);
        self.emit(label, &*ui);
        if let Err(message) = self.launch(label, serial, root, bin, ui.clone()) {
            self.crash(label, serial, &ui, &message, true);
        }
        Ok(())
    }

    fn await_closing(&self, root: &Path) {
        let want = super::registry::normalize(&root.to_string_lossy());
        let draining: Vec<_> = {
            let mut handles = self.closing.lock().unwrap_or_else(|e| e.into_inner());
            let (same, rest) = std::mem::take(&mut *handles).into_iter().partition(|(held, _)| *held == want);
            *handles = rest;
            same
        };
        for (_, handle) in draining {
            let _ = handle.join();
        }
    }

    fn launch(self: &Arc<Self>, label: &str, serial: u64, root: &Path, bin: &Path, ui: Arc<dyn Ui>) -> Result<(), String> {
        let mut child = daemon::spawn(bin, root)?;
        let (stdout, stderr) = (child.stdout.take(), child.stderr.take());
        let (outbox, inbox) = mpsc::channel();
        let proc = Proc { child, outbox, root: root.to_path_buf(), addr: None, pairs: false };
        let (Some(stdout), Some(stderr)) = (stdout, stderr) else {
            return Err("The Yeet daemon started with no output.".into());
        };
        let mut slot = Some(proc);
        if self.current(label, serial, |y| y.proc = slot.take()).is_none() {
            return Ok(());
        }
        let (this, name, window_ui) = (self.clone(), label.to_string(), ui.clone());
        let errors = thread::spawn(move || {
            let mut locked = None;
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                let line = daemon::clean(&line);
                this.hear(&name, serial);
                locked = locked.or(daemon::locked(&line));
                if !matches!(daemon::marker(&line), Some(Marker::Token(_))) {
                    this.push_log(&name, serial, &*window_ui, line);
                }
            }
            locked
        });
        let (this, name, window_ui) = (self.clone(), label.to_string(), ui.clone());
        thread::spawn(move || this.read_stdout(&name, serial, window_ui, stdout, inbox, errors));
        let (this, name, root) = (self.clone(), label.to_string(), root.to_path_buf());
        thread::spawn(move || this.tick(&name, serial, &root, &ui));
        Ok(())
    }

    pub fn take_over(self: &Arc<Self>, label: &str, root: &Path, bin: &Path, ui: Arc<dyn Ui>) -> Result<(), String> {
        if !matches!(self.state(label).0, Phase::Taken { .. } | Phase::Locked { .. }) {
            return Ok(());
        }
        let mut owner = self.registry.live(root);
        if owner.is_none() && self.locked_by_a_live_owner(label) {
            ui.log(OWNER_STARTING_LOG);
            let end = Instant::now() + self.owner_wait;
            while owner.is_none() && Instant::now() < end {
                thread::sleep(TICK);
                if !matches!(self.state(label).0, Phase::Locked { .. }) {
                    return Ok(());
                }
                owner = self.registry.live(root);
            }
            if owner.is_none() {
                return Err(OWNER_STARTING.into());
            }
        }
        if let Some(other) = owner {
            let token = fs::read_to_string(root.join(".yeet").join("auth-token")).unwrap_or_default();
            let token = token.trim();
            let asked = !token.is_empty() && channel::shutdown(other.port, token);
            if !(asked && process::wait_exit(other.pid, SHUTDOWN_WAIT)) {
                if self.registry.live(root).is_some_and(|e| e.pid == other.pid) {
                    process::kill_tree(other.pid);
                }
                if !process::wait_exit(other.pid, TAKE_OVER_WAIT) {
                    return Err("The other Yeet daemon didn't stop. Close Yeet in the other editor and try again.".into());
                }
            }
        }
        if let Some(yeet) = self.slots().get_mut(label) {
            if !matches!(yeet.phase, Phase::Taken { .. } | Phase::Locked { .. }) {
                return Ok(());
            }
            yeet.phase = Phase::Stopped;
        }
        self.start(label, root, bin, ui)
    }

    fn locked_by_a_live_owner(&self, label: &str) -> bool {
        match self.state(label).0 {
            Phase::Locked { pid } => pid.is_none_or(|pid| !process::wait_exit(pid, Duration::ZERO)),
            _ => false,
        }
    }

    pub fn stop(&self, label: &str, ui: &dyn Ui) {
        let proc = {
            let mut slots = self.slots();
            let yeet = slots.entry(label.to_string()).or_default();
            yeet.serial = next_serial();
            yeet.phase = Phase::Stopped;
            yeet.connected = false;
            yeet.restarts = 0;
            yeet.proc.take()
        };
        if let Some(proc) = proc {
            proc.shut();
        }
        self.emit(label, ui);
    }

    pub fn state(&self, label: &str) -> (Phase, bool) {
        self.slots().get(label).map(|y| (y.phase.clone(), y.connected)).unwrap_or_default()
    }

    pub fn sync(&self, label: &str, from: &str) -> Result<(), String> {
        let message = json!({ "type": sync_kind(from)? }).to_string();
        match self.slots().get(label) {
            Some(Yeet { proc: Some(proc), connected: true, phase: Phase::Running { .. }, .. }) => proc.outbox.send(message).map_err(|_| CHANNEL_DOWN.to_string()),
            Some(Yeet { phase: Phase::Running { .. }, .. }) => Err(CHANNEL_DOWN.into()),
            Some(Yeet { phase: Phase::Starting { .. }, .. }) => Err(STILL_STARTING.into()),
            Some(Yeet { phase: Phase::Taken { .. } | Phase::Locked { .. }, .. }) => Err(TAKEN.into()),
            _ => Err(NOT_RUNNING.into()),
        }
    }

    pub fn log(&self, label: &str) -> Vec<String> {
        self.slots().get(label).map(|y| y.log.lines()).unwrap_or_default()
    }

    pub fn plugin_port(&self, label: &str) -> Option<u16> {
        match self.state(label).0 {
            Phase::Running { port } | Phase::Taken { port, .. } => Some(port),
            _ => None,
        }
    }

    pub fn close_label(&self, label: &str) {
        let doomed = self.slots().remove(label).and_then(|mut y| y.proc.take());
        if let Some(proc) = doomed {
            let _ = fs::remove_file(pairing_file(&proc.root));
            let held = super::registry::normalize(&proc.root.to_string_lossy());
            let closing = thread::spawn(move || proc.shut());
            let mut handles = self.closing.lock().unwrap_or_else(|e| e.into_inner());
            handles.retain(|(_, h)| !h.is_finished());
            handles.push((held, closing));
        }
    }

    pub fn close_all(&self) {
        let doomed: Vec<Proc> = std::mem::take(&mut *self.slots()).into_values().filter_map(|mut y| y.proc.take()).collect();
        thread::scope(|s| {
            for proc in doomed {
                s.spawn(move || proc.shut());
            }
        });
        for (_, closing) in std::mem::take(&mut *self.closing.lock().unwrap_or_else(|e| e.into_inner())) {
            let _ = closing.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    #[derive(Default)]
    struct TestUi {
        seen: Mutex<Vec<(Phase, bool, bool)>>,
        lines: Mutex<Vec<String>>,
        remember: AtomicBool,
        watch: Mutex<Option<u32>>,
        stopped_alive: Mutex<Vec<bool>>,
        running_delay: Mutex<Duration>,
    }

    impl Ui for TestUi {
        fn changed(&self, phase: &Phase, connected: bool) {
            self.seen.lock().unwrap().push((phase.clone(), connected, self.remember.load(Ordering::SeqCst)));
            if let (Phase::Stopped, Some(pid)) = (phase, *self.watch.lock().unwrap()) {
                self.stopped_alive.lock().unwrap().push(alive(pid));
            }
        }
        fn log(&self, line: &str) {
            self.lines.lock().unwrap().push(line.to_string());
        }
        fn running(&self) {
            thread::sleep(*self.running_delay.lock().unwrap());
            self.remember.store(true, Ordering::SeqCst);
        }
        fn remember(&self) -> bool {
            self.remember.load(Ordering::SeqCst)
        }
        fn pick_folder(&self, _prompt: &str) -> Option<String> {
            None
        }
        fn open_project(&self, _path: &str) {}
    }

    struct Rig {
        yeets: Arc<Yeets>,
        ui: Arc<TestUi>,
        dir: tempfile::TempDir,
    }

    impl Drop for Rig {
        fn drop(&mut self) {
            self.yeets.close_all();
        }
    }

    fn fake() -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("tests").join("fixtures").join("fake-yeet-daemon");
        dir.join("fake-yeet-daemon.cmd")
    }

    struct Foreign(Child);

    impl Drop for Foreign {
        fn drop(&mut self) {
            process::kill_tree(self.0.id());
            let _ = self.0.wait();
        }
    }

    fn spawn_fake(root: &Path) -> (Foreign, u16) {
        let mut child = daemon::spawn(&fake(), root).unwrap();
        let stdout = child.stdout.take().unwrap();
        let mut port = 0;
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Some(Marker::Port(p)) = daemon::marker(&daemon::clean(&line)) {
                port = p;
                break;
            }
        }
        assert_ne!(port, 0);
        (Foreign(child), port)
    }

    fn foreign_daemon(rig: &Rig) -> (Foreign, u16, PathBuf) {
        let (child, port) = spawn_fake(rig.dir.path());
        let file = rig.dir.path().join("daemons.json");
        let row = json!({"pid": child.0.id(), "port": port, "project_root": rig.dir.path().to_string_lossy(), "started_at": 1});
        fs::write(&file, json!({"version": 1, "daemons": [row]}).to_string()).unwrap();
        (child, port, file)
    }

    fn alive(pid: u32) -> bool {
        !process::wait_exit(pid, Duration::ZERO)
    }

    fn end(mut foreign: Foreign) {
        process::kill_tree(foreign.0.id());
        let _ = foreign.0.wait();
    }

    #[test]
    fn edge_a_rejected_token_never_counts_as_a_shutdown() {
        let rig = rig(Duration::from_secs(10), json!({"strictToken": true}));
        let (child, port) = spawn_fake(rig.dir.path());
        let started = Instant::now();
        assert!(!channel::shutdown(port, "wrong"));
        assert!(started.elapsed() < Duration::from_secs(2), "{:?}", started.elapsed());
        thread::sleep(Duration::from_millis(200));
        assert!(!rig.dir.path().join(".yeet").join("fake-shutdown").exists());
        let token = fs::read_to_string(rig.dir.path().join(".yeet").join("auth-token")).unwrap();
        assert!(channel::shutdown(port, token.trim()));
        drop(child);
    }

    #[test]
    fn edge_take_over_starts_when_the_other_editor_already_stopped() {
        let mut rig = rig(Duration::from_secs(10), json!({}));
        let (child, _port, file) = foreign_daemon(&rig);
        rig.yeets = Arc::new(Yeets::with_registry(Duration::from_secs(10), Registry::with(file, alive)));
        rig.start();
        assert!(matches!(rig.yeets.state("p-a").0, Phase::Taken { .. }));
        end(child);
        rig.yeets.take_over("p-a", rig.dir.path(), &fake(), rig.ui.clone()).unwrap();
        rig.running_and_connected();
    }

    #[test]
    fn edge_take_over_uses_the_daemon_running_now_not_the_one_seen_at_start() {
        let mut rig = rig(Duration::from_secs(10), json!({}));
        let (first, _port, file) = foreign_daemon(&rig);
        rig.yeets = Arc::new(Yeets::with_registry(Duration::from_secs(10), Registry::with(file, alive)));
        rig.start();
        assert!(matches!(rig.yeets.state("p-a").0, Phase::Taken { .. }));
        end(first);
        let (second, _port, _file) = foreign_daemon(&rig);
        rig.yeets.take_over("p-a", rig.dir.path(), &fake(), rig.ui.clone()).unwrap();
        rig.running_and_connected();
        assert!(soon(Duration::from_secs(3), || !alive(second.0.id())));
        assert!(rig.dir.path().join(".yeet").join("fake-shutdown").exists());
    }

    #[test]
    fn edge_take_over_never_touches_another_projects_daemon_that_reused_the_pid() {
        let mut rig = rig(Duration::from_secs(10), json!({}));
        let other = tempfile::tempdir().unwrap();
        fs::write(other.path().join(".fake-yeet.json"), "{}").unwrap();
        let (stranger, port) = spawn_fake(other.path());
        rig.yeets = Arc::new(Yeets::with_registry(Duration::from_secs(10), Registry::with(rig.dir.path().join("none.json"), alive)));
        rig.yeets.slots().insert("p-a".into(), Yeet { phase: Phase::Taken { pid: stranger.0.id(), port, editor: None }, ..Default::default() });
        rig.yeets.take_over("p-a", rig.dir.path(), &fake(), rig.ui.clone()).unwrap();
        rig.running_and_connected();
        assert!(channel::discover(port).is_some());
        assert!(!other.path().join(".yeet").join("fake-shutdown").exists());
        drop(stranger);
    }

    #[test]
    fn a_live_daemon_of_the_project_makes_start_return_taken() {
        let mut rig = rig(Duration::from_secs(10), json!({}));
        let (child, port, file) = foreign_daemon(&rig);
        rig.yeets = Arc::new(Yeets::with_registry(Duration::from_secs(10), Registry::with(file, |_| true)));
        rig.start();
        assert_eq!(rig.yeets.state("p-a"), (Phase::Taken { pid: child.0.id(), port, editor: None }, false));
        assert!(rig.yeets.log("p-a").is_empty());
        assert!(!rig.ui.remember.load(Ordering::SeqCst));
        assert!(rig.yeets.sync("p-a", "ide").is_err());
        assert_eq!(rig.yeets.plugin_port("p-a"), Some(port));
        assert!(channel::plugin_connected(port));
    }

    #[test]
    fn take_over_kills_the_foreign_daemon_and_runs_our_own() {
        let mut rig = rig(Duration::from_secs(10), json!({}));
        let (child, port, file) = foreign_daemon(&rig);
        rig.yeets = Arc::new(Yeets::with_registry(Duration::from_secs(10), Registry::with(file, |_| true)));
        rig.start();
        assert!(matches!(rig.yeets.state("p-a").0, Phase::Taken { .. }));
        rig.yeets.take_over("p-a", rig.dir.path(), &fake(), rig.ui.clone()).unwrap();
        rig.running_and_connected();
        rig.wait("remember", |r| r.ui.remember.load(Ordering::SeqCst));
        let mut child = child;
        assert!(child.0.wait().is_ok());
        assert!(channel::discover(port).is_none());
    }

    #[test]
    fn take_over_does_nothing_unless_taken() {
        let rig = rig(Duration::from_secs(10), json!({}));
        rig.yeets.take_over("p-a", rig.dir.path(), &fake(), rig.ui.clone()).unwrap();
        assert_eq!(rig.yeets.state("p-a"), (Phase::Stopped, false));
    }

    #[test]
    fn taken_phase_matches_the_frontend_type() {
        assert_eq!(serde_json::to_value(Phase::Taken { pid: 7, port: 34873, editor: None }).unwrap(), json!({"kind": "taken", "pid": 7, "port": 34873}));
        let vscode = Phase::Taken { pid: 7, port: 34873, editor: Some("vscode".into()) };
        assert_eq!(serde_json::to_value(vscode).unwrap(), json!({"kind": "taken", "pid": 7, "port": 34873, "editor": "vscode"}));
        assert_eq!(serde_json::to_value(Phase::Locked { pid: Some(9) }).unwrap(), json!({"kind": "locked", "pid": 9}));
        assert_eq!(serde_json::to_value(Phase::Locked { pid: None }).unwrap(), json!({"kind": "locked"}));
        assert_eq!(serde_json::to_value(Phase::Starting { scanned: Some(12) }).unwrap(), json!({"kind": "starting", "scanned": 12}));
    }

    fn rig(timeout: Duration, options: serde_json::Value) -> Rig {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(".fake-yeet.json"), options.to_string()).unwrap();
        Rig { yeets: Arc::new(Yeets::with_registry(timeout, Registry::with(dir.path().join("no-daemons.json"), |_| false))), ui: Arc::new(TestUi::default()), dir }
    }

    impl Rig {
        fn start(&self) {
            self.yeets.start("p-a", self.dir.path(), &fake(), self.ui.clone()).unwrap();
        }

        fn wait(&self, what: &str, done: impl Fn(&Rig) -> bool) {
            let end = Instant::now() + Duration::from_secs(20);
            while !done(self) {
                assert!(Instant::now() < end, "timed out waiting for {what}");
                thread::sleep(Duration::from_millis(50));
            }
        }

        fn running_and_connected(&self) {
            self.wait("running and connected", |r| matches!(r.yeets.state("p-a"), (Phase::Running { .. }, true)));
        }

        fn crashed(&self) -> String {
            self.wait("crash", |r| matches!(r.yeets.state("p-a").0, Phase::Crashed { .. }));
            match self.yeets.state("p-a").0 {
                Phase::Crashed { message } => message,
                _ => unreachable!(),
            }
        }
    }

    #[test]
    fn start_runs_pairs_and_stop_cleans_up() {
        let rig = rig(Duration::from_secs(10), json!({}));
        rig.start();
        rig.running_and_connected();
        let pairing = pairing_file(rig.dir.path());
        rig.wait("pairing file", |_| pairing.is_file());
        assert!(rig.yeets.plugin_port("p-a").is_some());
        rig.yeets.stop("p-a", &*rig.ui);
        assert_eq!(rig.yeets.state("p-a"), (Phase::Stopped, false));
        assert!(!pairing.exists());
        assert_eq!(rig.ui.seen.lock().unwrap().last().unwrap().0, Phase::Stopped);
    }

    #[test]
    fn silent_daemon_crashes_after_the_injected_timeout() {
        let rig = rig(Duration::from_millis(400), json!({"mode": "silent"}));
        rig.start();
        let started = Instant::now();
        assert!(rig.crashed().contains("didn't report the port"));
        assert!(started.elapsed() < Duration::from_secs(5));
        assert!(!rig.ui.remember.load(Ordering::SeqCst));
        assert!(rig.ui.seen.lock().unwrap().iter().all(|(_, _, remember)| !remember));
    }

    #[test]
    fn rejected_token_crashes() {
        let rig = rig(Duration::from_secs(10), json!({"mode": "reject"}));
        rig.start();
        assert!(rig.crashed().contains("rejected the token"));
    }

    #[test]
    fn remember_turns_on_only_once_the_daemon_says_auth_ok() {
        let rig = rig(Duration::from_secs(10), json!({}));
        rig.start();
        rig.running_and_connected();
        rig.wait("remember", |r| r.ui.remember.load(Ordering::SeqCst));
        let seen = rig.ui.seen.lock().unwrap().clone();
        assert_eq!(seen[0], (Phase::Starting { scanned: None }, false, false));
        let running = seen.iter().find(|(phase, _, _)| matches!(phase, Phase::Running { .. })).unwrap();
        assert!(!running.2);
        assert!(seen.last().unwrap().2);
    }

    #[test]
    fn an_old_daemon_without_auth_ok_is_remembered_after_its_first_frame() {
        let rig = rig(Duration::from_secs(10), json!({"legacy": true, "legacyFrameAfterMs": 1200}));
        rig.start();
        rig.running_and_connected();
        thread::sleep(Duration::from_millis(500));
        assert!(!rig.ui.remember.load(Ordering::SeqCst));
        rig.wait("remember", |r| r.ui.remember.load(Ordering::SeqCst));
    }

    #[test]
    fn a_rejected_token_never_restarts_even_when_remembered() {
        let rig = rig(Duration::from_secs(10), json!({"mode": "reject"}));
        rig.ui.remember.store(true, Ordering::SeqCst);
        rig.start();
        let message = rig.crashed();
        assert!(message.contains("rejected the token") && !message.contains("Restarting"), "{message}");
        thread::sleep(Duration::from_millis(1500));
        assert!(matches!(rig.yeets.state("p-a").0, Phase::Crashed { .. }));
        assert!(!rig.yeets.log("p-a").iter().any(|l| l.starts_with("Yeet stopped: ")));
    }

    #[test]
    fn the_daemon_is_told_that_fluw_runs_it() {
        let rig = rig(Duration::from_secs(10), json!({}));
        rig.start();
        rig.running_and_connected();
        assert_eq!(fs::read_to_string(rig.dir.path().join(".yeet").join("editor")).unwrap(), "fluw");
    }

    #[test]
    fn scanning_shows_the_file_count_and_stays_out_of_the_log() {
        let rig = rig(Duration::from_secs(10), json!({"delayMs": 1500, "progressEveryMs": 100}));
        rig.start();
        rig.wait("a file count", |r| matches!(r.yeets.state("p-a").0, Phase::Starting { scanned: Some(n) } if n > 0));
        rig.running_and_connected();
        assert!(rig.yeets.log("p-a").iter().all(|l| !l.contains("yeet-progress")));
    }

    const SECOND: &str = ". Stop it, or connect to it, instead of starting a second one; this daemon exits without touching .yeet/";

    #[test]
    fn a_second_daemon_on_the_folder_shows_the_owner_and_never_restarts() {
        for (owner, pid) in [(" (pid 4321, port 34873)", Some(4321)), ("", None)] {
            let error = format!("Error: another yeet-daemon is already serving c:/jogos/x{owner}{SECOND}");
            let rig = rig(Duration::from_secs(10), json!({"mode": "die", "code": 1, "error": error}));
            rig.ui.remember.store(true, Ordering::SeqCst);
            rig.start();
            rig.wait("locked", |r| matches!(r.yeets.state("p-a").0, Phase::Locked { .. }));
            assert_eq!(rig.yeets.state("p-a"), (Phase::Locked { pid }, false));
            thread::sleep(Duration::from_millis(1500));
            assert_eq!(rig.yeets.state("p-a").0, Phase::Locked { pid });
            assert!(rig.yeets.log("p-a").iter().any(|l| l.contains("already serving")));
            assert!(rig.yeets.sync("p-a", "ide").is_err());
            assert_eq!(rig.yeets.plugin_port("p-a"), None);
        }
    }

    #[test]
    fn take_over_from_a_locked_folder_stops_the_registry_owner_and_runs_ours() {
        let mut rig = rig(Duration::from_secs(10), json!({}));
        let (child, _port, file) = foreign_daemon(&rig);
        rig.yeets = Arc::new(Yeets::with_registry(Duration::from_secs(10), Registry::with(file, alive)));
        rig.yeets.slots().insert("p-a".into(), Yeet { phase: Phase::Locked { pid: Some(1) }, ..Default::default() });
        rig.yeets.take_over("p-a", rig.dir.path(), &fake(), rig.ui.clone()).unwrap();
        rig.running_and_connected();
        assert!(soon(Duration::from_secs(3), || !alive(child.0.id())));
        assert!(rig.dir.path().join(".yeet").join("fake-shutdown").exists());
    }

    #[test]
    fn reopening_the_project_waits_for_our_own_daemon_that_is_still_draining() {
        let rig = rig(Duration::from_secs(10), json!({"lock": true, "shutdownMs": 1500}));
        rig.start();
        rig.running_and_connected();
        rig.yeets.close_label("p-a");
        rig.yeets.start("p-b", rig.dir.path(), &fake(), rig.ui.clone()).unwrap();
        rig.wait("running again", |r| matches!(r.yeets.state("p-b"), (Phase::Running { .. }, true)));
        assert!(rig.ui.seen.lock().unwrap().iter().all(|(phase, _, _)| !matches!(phase, Phase::Locked { .. })));
    }

    #[test]
    fn take_over_while_the_owner_is_still_scanning_waits_for_its_registry_entry() {
        let mut rig = rig(Duration::from_secs(10), json!({}));
        let (child, port) = spawn_fake(rig.dir.path());
        let file = rig.dir.path().join("daemons.json");
        let mut yeets = Yeets::with_registry(Duration::from_secs(10), Registry::with(file.clone(), alive));
        yeets.owner_wait = Duration::from_secs(10);
        rig.yeets = Arc::new(yeets);
        rig.yeets.slots().insert("p-a".into(), Yeet { phase: Phase::Locked { pid: None }, ..Default::default() });
        let (root, pid) = (rig.dir.path().to_string_lossy().to_string(), child.0.id());
        let writer = thread::spawn(move || {
            thread::sleep(Duration::from_millis(600));
            let row = json!({"pid": pid, "port": port, "project_root": root, "started_at": 1});
            fs::write(file, json!({"version": 1, "daemons": [row]}).to_string()).unwrap();
        });
        rig.yeets.take_over("p-a", rig.dir.path(), &fake(), rig.ui.clone()).unwrap();
        writer.join().unwrap();
        assert!(rig.ui.lines.lock().unwrap().iter().any(|l| l.contains("still starting")));
        rig.running_and_connected();
        assert!(soon(Duration::from_secs(3), || !alive(child.0.id())));
        assert!(rig.dir.path().join(".yeet").join("fake-shutdown").exists());
    }

    #[test]
    fn take_over_says_so_when_the_owner_never_shows_up_in_the_registry() {
        let mut rig = rig(Duration::from_secs(10), json!({}));
        let mut yeets = Yeets::with_registry(Duration::from_secs(10), Registry::with(rig.dir.path().join("none.json"), alive));
        yeets.owner_wait = Duration::from_millis(300);
        rig.yeets = Arc::new(yeets);
        rig.yeets.slots().insert("p-a".into(), Yeet { phase: Phase::Locked { pid: None }, ..Default::default() });
        let error = rig.yeets.take_over("p-a", rig.dir.path(), &fake(), rig.ui.clone()).unwrap_err();
        assert!(error.contains("still starting"), "{error}");
        assert_eq!(rig.yeets.state("p-a").0, Phase::Locked { pid: None });
    }

    #[test]
    fn a_stop_while_take_over_waits_for_the_owner_cancels_the_take_over() {
        let mut rig = rig(Duration::from_secs(10), json!({}));
        let (child, port) = spawn_fake(rig.dir.path());
        let file = rig.dir.path().join("daemons.json");
        let mut yeets = Yeets::with_registry(Duration::from_secs(10), Registry::with(file.clone(), alive));
        yeets.owner_wait = Duration::from_secs(10);
        rig.yeets = Arc::new(yeets);
        rig.yeets.slots().insert("p-a".into(), Yeet { phase: Phase::Locked { pid: None }, ..Default::default() });
        let (root, pid) = (rig.dir.path().to_string_lossy().to_string(), child.0.id());
        let (yeets, ui) = (rig.yeets.clone(), rig.ui.clone());
        let stopper = thread::spawn(move || {
            thread::sleep(Duration::from_millis(400));
            yeets.stop("p-a", ui.as_ref());
            thread::sleep(Duration::from_millis(400));
            let row = json!({"pid": pid, "port": port, "project_root": root, "started_at": 1});
            fs::write(file, json!({"version": 1, "daemons": [row]}).to_string()).unwrap();
        });
        rig.yeets.take_over("p-a", rig.dir.path(), &fake(), rig.ui.clone()).unwrap();
        stopper.join().unwrap();
        assert_eq!(rig.yeets.state("p-a").0, Phase::Stopped);
        assert!(alive(child.0.id()));
        assert!(!rig.dir.path().join(".yeet").join("fake-shutdown").exists());
    }

    #[test]
    fn a_stop_never_lets_a_late_auth_turn_remember_back_on() {
        let rig = rig(Duration::from_secs(10), json!({}));
        rig.start();
        rig.running_and_connected();
        rig.wait("first auth", |r| r.ui.remember.load(Ordering::SeqCst));
        rig.ui.remember.store(false, Ordering::SeqCst);
        let serial = rig.yeets.slots().get("p-a").unwrap().serial;
        *rig.ui.running_delay.lock().unwrap() = Duration::from_millis(600);
        let host = WindowHost { yeets: rig.yeets.clone(), label: "p-a".into(), serial, ui: rig.ui.clone() };
        let late = thread::spawn(move || host.authed());
        thread::sleep(Duration::from_millis(200));
        rig.yeets.stop("p-a", &*rig.ui);
        let at_stop = rig.ui.remember.load(Ordering::SeqCst);
        late.join().unwrap();
        assert_eq!(rig.ui.remember.load(Ordering::SeqCst), at_stop);
        rig.ui.remember.store(false, Ordering::SeqCst);
        let stale = WindowHost { yeets: rig.yeets.clone(), label: "p-a".into(), serial, ui: rig.ui.clone() };
        stale.authed();
        assert!(!rig.ui.remember.load(Ordering::SeqCst));
    }

    #[test]
    fn the_locked_path_leaves_the_owners_pairing_file_alone() {
        let error = format!("Error: another yeet-daemon is already serving c:/jogos/x{SECOND}");
        let rig = rig(Duration::from_secs(10), json!({"mode": "die", "code": 1, "error": error}));
        write_pairing(rig.dir.path()).unwrap();
        rig.start();
        rig.wait("locked", |r| matches!(r.yeets.state("p-a").0, Phase::Locked { .. }));
        assert!(pairing_file(rig.dir.path()).is_file());
    }

    #[test]
    fn start_names_the_editor_that_owns_the_daemon() {
        let mut rig = rig(Duration::from_secs(10), json!({}));
        let (child, port, file) = foreign_daemon(&rig);
        let row = json!({"pid": child.0.id(), "port": port, "project_root": rig.dir.path().to_string_lossy(), "editor": "vscode"});
        fs::write(&file, json!({"version": 1, "daemons": [row]}).to_string()).unwrap();
        rig.yeets = Arc::new(Yeets::with_registry(Duration::from_secs(10), Registry::with(file, |_| true)));
        rig.start();
        assert_eq!(rig.yeets.state("p-a").0, Phase::Taken { pid: child.0.id(), port, editor: Some("vscode".into()) });
    }

    #[test]
    fn stop_gives_the_daemon_time_to_drain_and_write_the_base() {
        let rig = rig(Duration::from_secs(10), json!({"shutdownMs": 2600}));
        rig.start();
        rig.running_and_connected();
        rig.yeets.stop("p-a", &*rig.ui);
        assert!(rig.dir.path().join(".yeet").join("fake-flushed").exists());
    }

    #[test]
    fn ansi_never_reaches_the_log() {
        let rig = rig(Duration::from_secs(10), json!({}));
        rig.start();
        rig.running_and_connected();
        rig.wait("log line", |r| r.yeets.log("p-a").iter().any(|l| l == " INFO yeet-daemon starting"));
        assert!(rig.yeets.log("p-a").iter().all(|l| !l.contains('\u{1b}')));
        assert!(rig.ui.lines.lock().unwrap().iter().all(|l| !l.contains('\u{1b}')));
    }

    #[test]
    fn the_log_keeps_only_500_lines() {
        let rig = rig(Duration::from_secs(10), json!({"lines": 600}));
        rig.start();
        rig.wait("full log", |r| r.yeets.log("p-a").iter().any(|l| l.starts_with("yeet-port")));
        let log = rig.yeets.log("p-a");
        assert_eq!(log.len(), daemon::LOG_LINES);
        assert_eq!(log.last().unwrap().split(':').next(), Some("yeet-port"));
        assert!(!log.contains(&"line 0".to_string()));
    }

    #[test]
    fn sync_reaches_the_daemon_and_needs_a_channel() {
        let rig = rig(Duration::from_secs(10), json!({}));
        assert!(rig.yeets.sync("p-a", "ide").is_err());
        rig.start();
        rig.running_and_connected();
        assert!(rig.yeets.sync("p-a", "sideways").is_err());
        rig.yeets.sync("p-a", "ide").unwrap();
        rig.yeets.sync("p-a", "studio").unwrap();
        rig.wait("daemon to receive both", |r| {
            let log = r.yeets.log("p-a");
            log.contains(&"got bulk_sync_from_ide_request".to_string()) && log.contains(&"got bulk_sync_from_studio_request".to_string())
        });
    }

    #[test]
    fn pairing_file_holds_unix_seconds() {
        let dir = tempfile::tempdir().unwrap();
        write_pairing(dir.path()).unwrap();
        let secs: u64 = fs::read_to_string(pairing_file(dir.path())).unwrap().parse().unwrap();
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
        assert!(now.abs_diff(secs) <= 2);
    }

    #[test]
    fn phase_and_status_match_the_frontend_types() {
        assert_eq!(serde_json::to_value(Phase::Stopped).unwrap(), json!({"kind": "stopped"}));
        assert_eq!(serde_json::to_value(Phase::Running { port: 34872 }).unwrap(), json!({"kind": "running", "port": 34872}));
        assert_eq!(serde_json::to_value(Phase::Crashed { message: "x".into() }).unwrap(), json!({"kind": "crashed", "message": "x"}));
        let status = Status { phase: Phase::Starting { scanned: None }, connected: false, remember: true, daemon_found: true };
        assert_eq!(
            serde_json::to_value(status).unwrap(),
            json!({"phase": {"kind": "starting"}, "connected": false, "remember": true, "daemonFound": true})
        );
    }

    #[test]
    fn sync_kind_maps_directions() {
        assert_eq!(sync_kind("studio"), Ok("bulk_sync_from_studio_request"));
        assert_eq!(sync_kind("ide"), Ok("bulk_sync_from_ide_request"));
        assert!(sync_kind("outro").is_err());
    }

    fn soon(within: Duration, done: impl Fn() -> bool) -> bool {
        let end = Instant::now() + within;
        while !done() {
            if Instant::now() >= end {
                return false;
            }
            thread::sleep(Duration::from_millis(25));
        }
        true
    }

    fn port_of(yeets: &Yeets, label: &str) -> u16 {
        match yeets.state(label).0 {
            Phase::Running { port } => port,
            other => panic!("not running: {other:?}"),
        }
    }

    fn child_pid(yeets: &Yeets, label: &str) -> u32 {
        yeets.slots().get(label).and_then(|y| y.proc.as_ref()).map(|p| p.child.id()).unwrap()
    }

    #[test]
    fn edge_start_reaches_connected_fast() {
        let rig = rig(Duration::from_secs(10), json!({}));
        let started = Instant::now();
        rig.start();
        rig.running_and_connected();
        let took = started.elapsed();
        eprintln!("edge timing: start to connected {took:?}");
        assert!(took < Duration::from_secs(3), "{took:?}");
    }

    #[test]
    fn edge_a_missing_binary_crashes_with_the_reason() {
        let rig = rig(Duration::from_secs(10), json!({}));
        let missing = rig.dir.path().join("nope").join(daemon::binary_name());
        rig.yeets.start("p-a", rig.dir.path(), &missing, rig.ui.clone()).unwrap();
        assert!(rig.crashed().contains("didn't start"));
        assert!(!rig.ui.remember.load(Ordering::SeqCst));
    }

    #[test]
    fn edge_a_daemon_that_dies_at_start_shows_the_code_and_stderr() {
        let rig = rig(Duration::from_secs(10), json!({"mode": "die", "code": 3, "error": "Error: load default.project.json"}));
        let started = Instant::now();
        rig.start();
        let message = rig.crashed();
        eprintln!("edge timing: dead daemon reported in {:?}", started.elapsed());
        assert!(message.contains("code 3"), "{message}");
        assert!(message.contains("default.project.json"), "{message}");
        assert!(started.elapsed() < Duration::from_secs(3));
        assert!(!rig.ui.remember.load(Ordering::SeqCst));
        thread::sleep(Duration::from_millis(1500));
        assert!(matches!(rig.yeets.state("p-a").0, Phase::Crashed { .. }), "a daemon Fluw doesn't remember came back");
    }

    #[test]
    fn edge_a_slow_daemon_inside_the_timeout_still_connects() {
        let rig = rig(Duration::from_secs(10), json!({"delayMs": 1500}));
        let started = Instant::now();
        rig.start();
        rig.running_and_connected();
        eprintln!("edge timing: slow daemon connected in {:?}", started.elapsed());
        assert!(started.elapsed() >= Duration::from_millis(1500));
    }

    #[test]
    fn edge_a_daemon_still_scanning_is_not_killed_by_the_port_timeout() {
        let rig = rig(Duration::from_millis(1000), json!({"delayMs": 2500, "progressEveryMs": 100}));
        rig.start();
        rig.wait("running or crashed", |r| matches!(r.yeets.state("p-a").0, Phase::Running { .. } | Phase::Crashed { .. }));
        assert!(matches!(rig.yeets.state("p-a").0, Phase::Running { .. }), "{:?}", rig.yeets.state("p-a").0);
    }

    #[test]
    fn edge_a_port_without_a_token_names_the_token() {
        let rig = rig(Duration::from_millis(1500), json!({"noToken": true}));
        rig.start();
        let message = rig.crashed();
        assert!(message.contains("token"), "{message}");
    }

    #[test]
    fn edge_a_daemon_that_exits_while_connected_turns_into_crashed() {
        let rig = rig(Duration::from_secs(10), json!({"exitAfterMs": 1500, "exitCode": 4}));
        rig.start();
        rig.running_and_connected();
        let pairing = pairing_file(rig.dir.path());
        rig.wait("pairing file", |_| pairing.is_file());
        let up = Instant::now();
        let message = rig.crashed();
        eprintln!("edge timing: exit noticed {:?} after connect (daemon exits 1500 ms after the port)", up.elapsed());
        assert!(message.contains("code 4"), "{message}");
        assert!(!rig.yeets.state("p-a").1);
        assert!(!pairing.exists());
        assert!(rig.yeets.sync("p-a", "ide").is_err());
        assert!(rig.ui.remember.load(Ordering::SeqCst));
    }

    #[test]
    fn edge_a_remembered_daemon_that_dies_comes_back() {
        let rig = rig(Duration::from_secs(10), json!({"exitAfterMs": 800}));
        rig.start();
        rig.running_and_connected();
        rig.crashed();
        fs::write(rig.dir.path().join(".fake-yeet.json"), "{}").unwrap();
        assert!(soon(Duration::from_secs(10), || matches!(rig.yeets.state("p-a"), (Phase::Running { .. }, true))));
        assert!(rig.yeets.log("p-a").iter().any(|l| l.starts_with("Yeet stopped: ") && l.ends_with("Restarting in 1 s.")));
        let crashed = rig.ui.seen.lock().unwrap().iter().find_map(|(p, _, _)| match p {
            Phase::Crashed { message } => Some(message.clone()),
            _ => None,
        });
        assert!(crashed.unwrap().contains("Restarting in 1 s."));
    }

    #[test]
    fn edge_stop_lets_the_daemon_shut_down_cleanly() {
        let rig = rig(Duration::from_secs(10), json!({}));
        rig.start();
        rig.running_and_connected();
        rig.yeets.stop("p-a", &*rig.ui);
        let marker = rig.dir.path().join(".yeet").join("fake-shutdown");
        assert!(soon(Duration::from_secs(3), || marker.exists()));
    }

    #[test]
    fn edge_stop_shows_stopped_only_once_the_daemon_is_gone() {
        let rig = rig(Duration::from_secs(10), json!({}));
        rig.start();
        rig.running_and_connected();
        *rig.ui.watch.lock().unwrap() = Some(child_pid(&rig.yeets, "p-a"));
        rig.yeets.stop("p-a", &*rig.ui);
        assert_eq!(*rig.ui.stopped_alive.lock().unwrap(), [false]);
    }

    #[test]
    fn edge_app_exit_waits_for_a_window_that_is_still_closing() {
        let rig = rig(Duration::from_secs(10), json!({}));
        rig.start();
        rig.running_and_connected();
        let pid = child_pid(&rig.yeets, "p-a");
        rig.yeets.close_label("p-a");
        rig.yeets.close_all();
        assert!(!alive(pid));
        assert!(rig.dir.path().join(".yeet").join("fake-shutdown").exists());
    }

    #[test]
    fn edge_closing_the_window_kills_the_daemon_and_clears_pairing() {
        let rig = rig(Duration::from_secs(10), json!({}));
        rig.start();
        rig.running_and_connected();
        let port = port_of(&rig.yeets, "p-a");
        let pairing = pairing_file(rig.dir.path());
        rig.wait("pairing file", |_| pairing.is_file());
        let started = Instant::now();
        rig.yeets.close_label("p-a");
        eprintln!("edge timing: close_label took {:?}", started.elapsed());
        assert!(soon(Duration::from_secs(3), || channel::discover(port).is_none()));
        assert!(soon(Duration::from_secs(3), || rig.dir.path().join(".yeet").join("fake-shutdown").exists()));
        assert!(!pairing.exists());
        assert_eq!(rig.yeets.state("p-a"), (Phase::Stopped, false));
    }

    #[test]
    fn edge_take_over_time_from_click_to_connected() {
        let mut rig = rig(Duration::from_secs(10), json!({}));
        let (_child, port, file) = foreign_daemon(&rig);
        rig.yeets = Arc::new(Yeets::with_registry(Duration::from_secs(10), Registry::with(file, |_| true)));
        let started = Instant::now();
        rig.start();
        eprintln!("edge timing: start that finds a live daemon returns taken in {:?}", started.elapsed());
        let clicked = Instant::now();
        rig.yeets.take_over("p-a", rig.dir.path(), &fake(), rig.ui.clone()).unwrap();
        rig.running_and_connected();
        eprintln!("edge timing: take over to connected {:?}", clicked.elapsed());
        assert_ne!(port_of(&rig.yeets, "p-a"), port);
        assert!(clicked.elapsed() < Duration::from_secs(8));
    }

    #[test]
    fn edge_take_over_asks_the_other_daemon_to_shut_down() {
        let mut rig = rig(Duration::from_secs(10), json!({}));
        let (_child, _port, file) = foreign_daemon(&rig);
        rig.yeets = Arc::new(Yeets::with_registry(Duration::from_secs(10), Registry::with(file, |_| true)));
        rig.start();
        rig.yeets.take_over("p-a", rig.dir.path(), &fake(), rig.ui.clone()).unwrap();
        assert!(rig.dir.path().join(".yeet").join("fake-shutdown").exists());
    }

    #[test]
    fn edge_two_windows_on_two_projects_run_side_by_side() {
        let rig = rig(Duration::from_secs(10), json!({}));
        let other = tempfile::tempdir().unwrap();
        fs::write(other.path().join(".fake-yeet.json"), "{}").unwrap();
        let other_ui = Arc::new(TestUi::default());
        rig.start();
        rig.yeets.start("p-b", other.path(), &fake(), other_ui.clone()).unwrap();
        rig.running_and_connected();
        rig.wait("p-b running", |r| matches!(r.yeets.state("p-b"), (Phase::Running { .. }, true)));
        assert_ne!(port_of(&rig.yeets, "p-a"), port_of(&rig.yeets, "p-b"));
        rig.yeets.stop("p-a", &*rig.ui);
        thread::sleep(Duration::from_millis(300));
        assert!(matches!(rig.yeets.state("p-b"), (Phase::Running { .. }, true)));
        rig.yeets.sync("p-b", "ide").unwrap();
        assert!(pairing_file(other.path()).exists() || soon(Duration::from_secs(2), || pairing_file(other.path()).exists()));
        assert!(!pairing_file(rig.dir.path()).exists());
        assert!(other_ui.seen.lock().unwrap().iter().all(|(phase, _, _)| *phase != Phase::Stopped));
    }

    #[test]
    fn edge_a_second_fluw_on_the_same_project_sees_taken_and_take_over_crashes_the_first() {
        let first = rig(Duration::from_secs(10), json!({}));
        first.start();
        first.running_and_connected();
        let port = port_of(&first.yeets, "p-a");
        let pid = child_pid(&first.yeets, "p-a");
        let file = first.dir.path().join("daemons.json");
        let row = json!({"pid": pid, "port": port, "project_root": first.dir.path().to_string_lossy(), "started_at": 1});
        fs::write(&file, json!({"version": 1, "daemons": [row]}).to_string()).unwrap();
        let second = Rig {
            yeets: Arc::new(Yeets::with_registry(Duration::from_secs(10), Registry::with(file, |_| true))),
            ui: Arc::new(TestUi::default()),
            dir: tempfile::tempdir().unwrap(),
        };
        second.yeets.start("p-a", first.dir.path(), &fake(), second.ui.clone()).unwrap();
        assert_eq!(second.yeets.state("p-a"), (Phase::Taken { pid, port, editor: None }, false));
        second.yeets.take_over("p-a", first.dir.path(), &fake(), second.ui.clone()).unwrap();
        second.running_and_connected();
        let message = first.crashed();
        assert!(message.contains("took over"), "{message}");
        thread::sleep(Duration::from_millis(1500));
        assert!(matches!(first.yeets.state("p-a").0, Phase::Crashed { .. }), "the first Fluw fought back");
    }

    #[test]
    fn edge_lines_from_a_stopped_daemon_never_reach_the_next_one() {
        let rig = rig(Duration::from_secs(10), json!({"tickMs": 20}));
        rig.start();
        rig.running_and_connected();
        rig.wait("a tick", |r| r.yeets.log("p-a").iter().any(|l| l.starts_with("tick ")));
        let old = rig.yeets.log("p-a").into_iter().find(|l| l.starts_with("tick ")).unwrap();
        rig.yeets.stop("p-a", &*rig.ui);
        let mark = rig.ui.lines.lock().unwrap().len();
        rig.start();
        rig.running_and_connected();
        thread::sleep(Duration::from_millis(400));
        assert!(!rig.yeets.log("p-a").contains(&old));
        assert!(!rig.ui.lines.lock().unwrap()[mark..].contains(&old));
    }

    #[test]
    fn edge_sync_while_stopped_says_yeet_is_off() {
        let rig = rig(Duration::from_secs(10), json!({}));
        let err = rig.yeets.sync("p-a", "studio").unwrap_err();
        assert!(!err.contains("Reconnecting"), "{err}");
    }

    #[test]
    fn edge_a_huge_log_line_is_capped() {
        let rig = rig(Duration::from_secs(10), json!({"bigLine": 1_000_000}));
        rig.start();
        rig.running_and_connected();
        let longest = rig.yeets.log("p-a").iter().map(String::len).max().unwrap_or(0);
        assert!(longest <= 10_000, "{longest}");
    }
}
