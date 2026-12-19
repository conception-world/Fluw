use crate::chat_commands::blocking;
use base64::Engine;
use portable_pty::{native_pty_system, Child, ChildKiller, CommandBuilder, MasterPty, PtySize};
use serde_json::json;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

pub struct Term {
    master: Box<dyn MasterPty + Send>,
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    killer: Box<dyn ChildKiller + Send + Sync>,
}

impl Drop for Term {
    fn drop(&mut self) {
        let _ = self.killer.kill();
    }
}

struct Spawned {
    term: Term,
    reader: Box<dyn Read + Send>,
    child: Box<dyn Child + Send + Sync>,
}

#[derive(Default)]
pub struct Terminals {
    slots: Mutex<HashMap<(String, String), Term>>,
}

impl Terminals {
    fn slots(&self) -> MutexGuard<'_, HashMap<(String, String), Term>> {
        self.slots.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn close_label(&self, label: &str) {
        let doomed: Vec<_> = {
            let mut slots = self.slots();
            let keys: Vec<_> = slots.keys().filter(|(l, _)| l == label).cloned().collect();
            keys.iter().filter_map(|k| slots.remove(k)).collect()
        };
        drop(doomed);
    }

    pub fn close_all(&self) {
        let doomed = std::mem::take(&mut *self.slots());
        drop(doomed);
    }
}

fn size(cols: u16, rows: u16) -> PtySize {
    PtySize { cols: cols.max(2), rows: rows.max(1), pixel_width: 0, pixel_height: 0 }
}

fn shell(chosen: &str) -> (String, &'static [&'static str]) {
    let path = Path::new(chosen);
    if !chosen.is_empty() && path.is_file() {
        let bash = path.file_stem().is_some_and(|s| s.eq_ignore_ascii_case("bash"));
        return (chosen.to_string(), if bash { &["--login", "-i"] } else { &[] });
    }
    if cfg!(windows) {
        return ("powershell.exe".to_string(), &[]);
    }
    (std::env::var("SHELL").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "/bin/zsh".to_string()), &[])
}

fn spawn(program: &str, args: &[&str], cwd: &Path, cols: u16, rows: u16) -> Result<Spawned, String> {
    let pair = native_pty_system().openpty(size(cols, rows)).map_err(|e| e.to_string())?;
    let mut cmd = CommandBuilder::new(program);
    cmd.args(args);
    cmd.cwd(cwd);
    cmd.env("TERM", "xterm-256color");
    cmd.env("COLORTERM", "truecolor");
    let child = pair.slave.spawn_command(cmd).map_err(|e| format!("Couldn't open the terminal ({program}): {e}"))?;
    drop(pair.slave);
    let reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
    let writer = pair.master.take_writer().map_err(|e| e.to_string())?;
    Ok(Spawned {
        term: Term { killer: child.clone_killer(), writer: Arc::new(Mutex::new(writer)), master: pair.master },
        reader,
        child,
    })
}

#[tauri::command]
pub async fn term_open(
    app: AppHandle,
    window: WebviewWindow,
    terms: State<'_, Terminals>,
    data: State<'_, crate::store::DataDir>,
    project: String,
    id: String,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    let label = window.label().to_string();
    let cwd = if project.is_empty() { dirs::home_dir().ok_or("Can't find your home folder")? } else { std::path::PathBuf::from(&project) };
    let settings = crate::settings::path(&data);
    let Spawned { term, mut reader, mut child } = blocking(move || {
        if !cwd.is_dir() {
            return Err(format!("{} isn't a folder", cwd.display()));
        }
        let (program, args) = shell(&crate::settings::load(&settings).editor.shell);
        spawn(&program, args, &cwd, cols, rows)
    })
    .await?;
    let replaced = terms.slots().insert((label.clone(), id.clone()), term);
    drop(replaced);
    {
        let (app, label, id) = (app.clone(), label.clone(), id.clone());
        thread::spawn(move || {
            let mut buf = [0u8; 8192];
            let event = format!("term:data:{id}");
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let data = base64::engine::general_purpose::STANDARD.encode(&buf[..n]);
                        let _ = app.emit_to(label.as_str(), &event, json!(data));
                    }
                }
            }
            let _ = app.emit_to(label.as_str(), &format!("term:exit:{id}"), json!(null));
        });
    }
    let key = (label.clone(), id.clone());
    thread::spawn(move || {
        let _ = child.wait();
        let removed = app.state::<Terminals>().slots().remove(&key);
        drop(removed);
    });
    Ok(())
}

#[tauri::command]
pub async fn term_write(window: WebviewWindow, terms: State<'_, Terminals>, id: String, data: String) -> Result<(), String> {
    let writer = terms.slots().get(&(window.label().to_string(), id)).map(|t| t.writer.clone()).ok_or_else(|| "The terminal has already closed".to_string())?;
    blocking(move || {
        let mut writer = writer.lock().unwrap_or_else(|e| e.into_inner());
        writer.write_all(data.as_bytes()).and_then(|_| writer.flush()).map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub async fn term_resize(window: WebviewWindow, terms: State<'_, Terminals>, id: String, cols: u16, rows: u16) -> Result<(), String> {
    let slots = terms.slots();
    match slots.get(&(window.label().to_string(), id)) {
        Some(t) => t.master.resize(size(cols, rows)).map_err(|e| e.to_string()),
        None => Ok(()),
    }
}

#[tauri::command]
pub async fn term_close(window: WebviewWindow, terms: State<'_, Terminals>, id: String) -> Result<(), String> {
    let removed = terms.slots().remove(&(window.label().to_string(), id));
    blocking(move || {
        drop(removed);
        Ok(())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    fn command() -> (&'static str, &'static [&'static str]) {
        if cfg!(windows) { ("cmd.exe", &["/c", "cd"]) } else { ("/bin/sh", &["-c", "pwd"]) }
    }

    #[test]
    fn spawn_runs_in_cwd() {
        let dir = tempfile::tempdir().unwrap();
        let (program, args) = command();
        let Spawned { term, mut reader, mut child } = spawn(program, args, dir.path(), 200, 24).unwrap();
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while let Ok(n) = reader.read(&mut buf) {
                if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                    break;
                }
            }
        });
        let name = dir.path().file_name().unwrap().to_string_lossy().to_string();
        let mut out = String::new();
        while !out.contains(&name) {
            let chunk = rx.recv_timeout(Duration::from_secs(10)).expect("the terminal didn't respond");
            out.push_str(&String::from_utf8_lossy(&chunk));
            if out.contains("\x1b[6n") {
                out = out.replace("\x1b[6n", "");
                term.writer.lock().unwrap().write_all(b"\x1b[1;1R").unwrap();
            }
        }
        child.wait().unwrap();
        drop(term);
    }

    #[test]
    fn dropping_term_kills_long_running_child() {
        let dir = tempfile::tempdir().unwrap();
        let (program, args): (&str, &[&str]) = if cfg!(windows) { ("cmd.exe", &["/c", "ping -n 30 127.0.0.1"]) } else { ("/bin/sh", &["-c", "sleep 30"]) };
        let Spawned { term, reader: _reader, mut child } = spawn(program, args, dir.path(), 80, 24).unwrap();
        drop(term);
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let _ = tx.send(child.wait());
        });
        rx.recv_timeout(Duration::from_secs(5)).expect("the shell didn't die when the Term was dropped").unwrap();
    }

    #[test]
    fn close_label_only_kills_that_window() {
        let dir = tempfile::tempdir().unwrap();
        let terms = Terminals::default();
        for (label, id) in [("p-a", "1"), ("p-a", "2"), ("p-b", "3")] {
            let (program, args): (&str, &[&str]) = if cfg!(windows) { ("cmd.exe", &["/c", "ping -n 30 127.0.0.1"]) } else { ("/bin/sh", &["-c", "sleep 30"]) };
            let s = spawn(program, args, dir.path(), 80, 24).unwrap();
            terms.slots().insert((label.into(), id.into()), s.term);
        }
        terms.close_label("p-a");
        let mut left: Vec<_> = terms.slots().keys().map(|(_, id)| id.clone()).collect();
        left.sort();
        assert_eq!(left, ["3"]);
        terms.close_all();
        assert!(terms.slots().is_empty());
    }

    #[test]
    fn same_id_in_two_windows_stays_independent() {
        let dir = tempfile::tempdir().unwrap();
        let terms = Terminals::default();
        for label in ["p-a", "p-b"] {
            let (program, args): (&str, &[&str]) = if cfg!(windows) { ("cmd.exe", &["/c", "ping -n 30 127.0.0.1"]) } else { ("/bin/sh", &["-c", "sleep 30"]) };
            let s = spawn(program, args, dir.path(), 80, 24).unwrap();
            terms.slots().insert((label.into(), "t1_0".into()), s.term);
        }
        assert_eq!(terms.slots().len(), 2);
        let removed = terms.slots().remove(&("p-a".to_string(), "t1_0".to_string()));
        drop(removed);
        assert!(terms.slots().contains_key(&("p-b".to_string(), "t1_0".to_string())));
        terms.close_all();
    }
}
