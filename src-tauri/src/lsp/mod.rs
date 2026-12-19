mod download;
mod framing;

pub(crate) use download::{curl, sha256_hex};

use crate::chat_commands::blocking;
use crate::store::DataDir;
use framing::{Decoder, encode};
use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

struct Slot {
    id: u64,
    child: Option<Child>,
    sender: Option<Sender<String>>,
}

impl Drop for Slot {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

#[derive(Default)]
pub struct Lsps {
    slots: Mutex<HashMap<String, Slot>>,
    next: AtomicU64,
}

impl Lsps {
    fn slots(&self) -> MutexGuard<'_, HashMap<String, Slot>> {
        self.slots.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn reserve(&self, label: &str) -> u64 {
        let id = self.next.fetch_add(1, Ordering::SeqCst) + 1;
        let old = self.slots().insert(label.to_string(), Slot { id, child: None, sender: None });
        drop(old);
        id
    }

    fn fill(&self, label: &str, id: u64, child: Child, sender: Sender<String>) -> Result<(), Child> {
        let mut slots = self.slots();
        match slots.get_mut(label) {
            Some(slot) if slot.id == id => {
                slot.child = Some(child);
                slot.sender = Some(sender);
                Ok(())
            }
            _ => Err(child),
        }
    }

    fn alive(&self, label: &str, id: u64) -> bool {
        self.slots().get(label).is_some_and(|s| s.id == id)
    }

    fn remove(&self, label: &str) {
        let old = self.slots().remove(label);
        drop(old);
    }

    pub fn close_label(&self, label: &str) {
        self.remove(label);
    }

    pub fn close_all(&self) {
        let doomed = std::mem::take(&mut *self.slots());
        drop(doomed);
    }
}

fn pump(rx: Receiver<String>, mut out: impl Write) {
    for message in rx {
        if out.write_all(&encode(&message)).and_then(|_| out.flush()).is_err() {
            break;
        }
    }
}

fn last_line(lines: &VecDeque<String>) -> Option<String> {
    lines.iter().rev().find(|l| !l.trim().is_empty()).map(|l| l.trim().to_string())
}

fn status(app: &AppHandle, label: &str, state: &str) {
    let _ = app.emit_to(label, "lsp:status", state);
}

fn spawn(app: &AppHandle, root: &PathBuf) -> Result<(Child, Option<String>), String> {
    let bin = app.state::<DataDir>().path("bin");
    let install = download::ensure(&bin)?;
    let mut cmd = download::command(&install.exe);
    cmd.arg("lsp");
    if let Some(types) = &install.types {
        cmd.arg("--definitions").arg(format!("@roblox={}", types.display()));
    }
    if let Some(docs) = &install.docs {
        cmd.arg("--docs").arg(docs);
    }
    let child = cmd
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("luau-lsp didn't start: {e}"))?;
    Ok((child, install.warning))
}

#[tauri::command]
pub async fn lsp_start(app: AppHandle, window: WebviewWindow, lsps: State<'_, Lsps>, project: String) -> Result<Option<String>, String> {
    let label = window.label().to_string();
    let root = PathBuf::from(&project);
    if !root.is_dir() {
        return Err(format!("{project} isn't a folder"));
    }
    let id = lsps.reserve(&label);
    status(&app, &label, "starting");
    let started = {
        let app = app.clone();
        blocking(move || spawn(&app, &root)).await
    };
    let fail = |message: String| {
        if lsps.alive(&label, id) {
            lsps.remove(&label);
            status(&app, &label, "error");
        }
        message
    };
    let (mut child, warning) = started.map_err(fail)?;
    let (Some(stdin), Some(mut stdout), Some(stderr)) = (child.stdin.take(), child.stdout.take(), child.stderr.take()) else {
        let _ = child.kill();
        return Err(fail("luau-lsp didn't open its pipes".into()));
    };
    let (sender, receiver) = channel();
    if let Err(mut stale) = lsps.fill(&label, id, child, sender) {
        let _ = stale.kill();
        let _ = stale.wait();
        return Ok(None);
    }
    std::thread::spawn(move || pump(receiver, stdin));
    let tail = Arc::new(Mutex::new(VecDeque::<String>::new()));
    let stderr_tail = tail.clone();
    let stderr_thread = std::thread::spawn(move || {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            let mut lines = stderr_tail.lock().unwrap_or_else(|e| e.into_inner());
            if lines.len() == 20 {
                lines.pop_front();
            }
            lines.push_back(line);
        }
    });
    let reader_app = app.clone();
    std::thread::spawn(move || {
        let mut decoder = Decoder::default();
        let mut buf = [0u8; 16 * 1024];
        loop {
            match stdout.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    for message in decoder.push(&buf[..n]) {
                        let _ = reader_app.emit_to(label.as_str(), "lsp:message", message);
                    }
                }
            }
        }
        let lsps = reader_app.state::<Lsps>();
        let _ = stderr_thread.join();
        if lsps.alive(&label, id) {
            lsps.remove(&label);
            if let Some(line) = last_line(&tail.lock().unwrap_or_else(|e| e.into_inner())) {
                let _ = reader_app.emit_to(label.as_str(), "lsp:error", line);
            }
            status(&reader_app, &label, "error");
        }
    });
    status(&app, window.label(), "ready");
    Ok(warning)
}

#[tauri::command]
pub fn lsp_send(window: WebviewWindow, lsps: State<'_, Lsps>, message: String) -> Result<(), String> {
    let sender = lsps.slots().get(window.label()).and_then(|s| s.sender.clone()).ok_or_else(|| "luau-lsp isn't running".to_string())?;
    sender.send(message).map_err(|_| "luau-lsp isn't running".to_string())
}

#[tauri::command]
pub async fn lsp_stop(app: AppHandle, window: WebviewWindow, lsps: State<'_, Lsps>) -> Result<(), String> {
    let old = lsps.slots().remove(window.label());
    blocking(move || {
        drop(old);
        Ok(())
    })
    .await?;
    status(&app, window.label(), "off");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sleeper() -> Child {
        let (program, args): (&str, &[&str]) = if cfg!(windows) { ("cmd.exe", &["/c", "ping -n 30 127.0.0.1"]) } else { ("/bin/sh", &["-c", "sleep 30"]) };
        let mut cmd = download::command(program);
        cmd.args(args).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap()
    }

    #[derive(Clone, Default)]
    struct Sink(Arc<Mutex<Vec<u8>>>);

    impl Write for Sink {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn pump_writes_messages_in_send_order() {
        let (tx, rx) = channel();
        let sink = Sink::default();
        let writer = std::thread::spawn({
            let sink = sink.clone();
            move || pump(rx, sink)
        });
        let sent: Vec<String> = (0..200).map(|i| format!(r#"{{"id":{i}}}"#)).collect();
        for m in &sent {
            tx.send(m.clone()).unwrap();
        }
        drop(tx);
        writer.join().unwrap();
        let mut decoder = Decoder::default();
        assert_eq!(decoder.push(&sink.0.lock().unwrap()), sent);
    }

    #[test]
    fn last_line_skips_blank_lines() {
        let lines: VecDeque<String> = ["boom".into(), "crash: bad".into(), "  ".into()].into();
        assert_eq!(last_line(&lines).as_deref(), Some("crash: bad"));
        assert_eq!(last_line(&VecDeque::new()), None);
    }

    #[test]
    fn newer_reservation_rejects_the_older_start() {
        let lsps = Lsps::default();
        let first = lsps.reserve("p-a");
        let second = lsps.reserve("p-a");
        let child = sleeper();
        assert!(lsps.fill("p-a", first, child, channel().0).is_err());
        assert!(lsps.alive("p-a", second));
    }

    #[test]
    fn close_label_only_kills_that_window() {
        let lsps = Lsps::default();
        for label in ["p-a", "p-b"] {
            let id = lsps.reserve(label);
            lsps.fill(label, id, sleeper(), channel().0).ok().unwrap();
        }
        lsps.close_label("p-a");
        assert!(lsps.slots().contains_key("p-b") && !lsps.slots().contains_key("p-a"));
        lsps.close_all();
        assert!(lsps.slots().is_empty());
    }
}
