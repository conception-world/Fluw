use super::claude;
#[cfg(test)]
use super::launch;
#[cfg(test)]
use super::oneshot::{args as inline_args, env as inline_env};
use super::oneshot::{self, Out, parse};
use crate::accounts::Accounts;
use crate::chat_commands::blocking;
use crate::free::{self, Free};
use crate::process::kill_tree;
use crate::settings;
use crate::store::DataDir;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
#[cfg(test)]
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

#[derive(Default)]
pub struct Inlines {
    slots: Mutex<HashMap<(String, String), u32>>,
}

impl Inlines {
    fn slots(&self) -> MutexGuard<'_, HashMap<(String, String), u32>> {
        self.slots.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn put(&self, label: &str, id: &str, pid: u32) {
        let old = self.slots().insert((label.to_string(), id.to_string()), pid);
        if let Some(old) = old {
            kill_tree(old);
        }
    }

    fn take(&self, label: &str, id: &str) -> Option<u32> {
        self.slots().remove(&(label.to_string(), id.to_string()))
    }

    fn finish(&self, label: &str, id: &str, pid: u32) -> bool {
        let mut slots = self.slots();
        let key = (label.to_string(), id.to_string());
        if slots.get(&key) == Some(&pid) {
            slots.remove(&key);
            true
        } else {
            false
        }
    }

    pub fn close_label(&self, label: &str) {
        let doomed: Vec<u32> = {
            let mut slots = self.slots();
            let keys: Vec<_> = slots.keys().filter(|(l, _)| l == label).cloned().collect();
            keys.iter().filter_map(|k| slots.remove(k)).collect()
        };
        doomed.into_iter().for_each(kill_tree);
    }

    pub fn close_all(&self) {
        let doomed = std::mem::take(&mut *self.slots());
        doomed.into_values().for_each(kill_tree);
    }
}

pub fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '/' | ':'))
}

fn emit(app: &AppHandle, label: &str, id: &str, payload: Value) {
    let _ = app.emit_to(label, &format!("inline:{id}"), payload);
}

#[tauri::command]
pub async fn inline_edit(
    app: AppHandle,
    window: WebviewWindow,
    inlines: State<'_, Inlines>,
    free: State<'_, Arc<Free>>,
    accounts: State<'_, Arc<Accounts>>,
    data: State<'_, DataDir>,
    project: String,
    id: String,
    prompt: String,
    model: String,
) -> Result<(), String> {
    if !valid_id(&id) {
        return Err("Invalid inline edit id".into());
    }
    let label = window.label().to_string();
    let root = PathBuf::from(&project);
    let (free, accounts, settings_file) = (free.inner().clone(), accounts.inner().clone(), data.path("settings.json"));
    let mut child = blocking(move || {
        if !root.is_dir() {
            return Err(format!("{} isn't a folder", root.display()));
        }
        let enabled = settings::load(&settings_file).free_fluw_tasks;
        let ctx = if enabled { free::launch_ctx(&free, || accounts.prepare_free()).ok() } else { None };
        oneshot::spawn(&claude::locate()?, &root, &model, oneshot::free(enabled, ctx))
    })
    .await?;
    let pid = child.id();
    inlines.put(&label, &id, pid);
    let (Some(mut stdin), Some(stdout), Some(stderr)) = (child.stdin.take(), child.stdout.take(), child.stderr.take()) else {
        inlines.take(&label, &id);
        kill_tree(pid);
        return Err("Couldn't open the Claude Code pipes".into());
    };
    thread::spawn(move || {
        let _ = stdin.write_all(prompt.as_bytes());
    });
    let said = Arc::new(Mutex::new(String::new()));
    {
        let said = said.clone();
        thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                if !line.trim().is_empty() {
                    *said.lock().unwrap_or_else(|e| e.into_inner()) = line;
                }
            }
        });
    }
    thread::spawn(move || {
        let mut streamed = false;
        let mut ended = false;
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            match parse(&line) {
                Some(Out::Text(text)) => {
                    streamed = true;
                    emit(&app, &label, &id, json!({"text": text}));
                }
                Some(Out::Result { text, error }) => {
                    ended = true;
                    if error {
                        emit(&app, &label, &id, json!({"error": if text.is_empty() { "Claude Code stopped with an error".to_string() } else { text }}));
                    } else {
                        if !streamed {
                            emit(&app, &label, &id, json!({"text": text}));
                        }
                        emit(&app, &label, &id, json!({"done": true}));
                    }
                    break;
                }
                None => {}
            }
        }
        let _ = child.wait();
        if !app.state::<Inlines>().finish(&label, &id, pid) || ended {
            return;
        }
        let said = said.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let message = if said.is_empty() { "Claude Code closed before responding".to_string() } else { said };
        emit(&app, &label, &id, json!({"error": message}));
    });
    Ok(())
}

#[tauri::command]
pub async fn inline_stop(window: WebviewWindow, inlines: State<'_, Inlines>, id: String) -> Result<(), String> {
    if let Some(pid) = inlines.take(window.label(), &id) {
        blocking(move || {
            kill_tree(pid);
            Ok(())
        })
        .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn sleeper() -> std::process::Child {
        let mut c = if cfg!(windows) {
            let mut c = Command::new("cmd.exe");
            c.args(["/c", "ping -n 30 127.0.0.1"]);
            c
        } else {
            let mut c = Command::new("sleep");
            c.arg("30");
            c
        };
        c.stdout(Stdio::null()).stderr(Stdio::null()).stdin(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000);
        }
        c.spawn().unwrap()
    }

    #[test]
    fn args_have_no_tools_and_strict_mcp() {
        let args = inline_args("haiku", Path::new("D:/cfg/oneshot-settings.json"));
        assert!(args.windows(2).any(|w| w == ["--tools", ""]));
        assert!(args.contains(&"--strict-mcp-config".to_string()));
        assert!(args.windows(2).any(|w| w == ["--model", "haiku"]));
        assert!(args.windows(2).any(|w| w == ["--settings", "D:/cfg/oneshot-settings.json"]));
        assert!(!inline_args(" ", Path::new("s.json")).contains(&"--model".to_string()));
    }

    #[test]
    fn free_variables_enter_only_when_enabled_and_running() {
        let endpoint = Some(("http://127.0.0.1:4100".to_string(), "freellmapi-k".to_string()));
        let dir = Some(PathBuf::from("D:/cfg"));
        assert!(inline_env(false, endpoint.clone(), dir.clone()).is_empty());
        assert!(inline_env(true, None, dir.clone()).is_empty());
        assert!(inline_env(true, endpoint.clone(), None).is_empty());
        let env = inline_env(true, endpoint, dir);
        assert_eq!(env, [launch::free_env("http://127.0.0.1:4100", "freellmapi-k", launch::FREE_AUTO), vec![("CLAUDE_CONFIG_DIR".to_string(), "D:/cfg".to_string())]].concat());
        let expected: Vec<String> = ["--print", "--output-format", "stream-json", "--verbose", "--include-partial-messages", "--no-session-persistence", "--strict-mcp-config", "--tools", "", "--settings", "D:/cfg/oneshot-settings.json", "--model", "haiku"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(inline_args("haiku", Path::new("D:/cfg/oneshot-settings.json")), expected);
    }

    #[test]
    fn ids_match_the_event_name_rules() {
        assert!(valid_id("i3_mabc12"));
        assert!(valid_id("a:b/c-d"));
        assert!(!valid_id("a.b"));
        assert!(!valid_id(""));
        assert!(!valid_id("a b"));
    }

    #[test]
    fn parses_stream_lines() {
        let delta = r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"hi"}}}"#;
        assert_eq!(parse(delta), Some(Out::Text("hi".into())));
        let start = r#"{"type":"stream_event","event":{"type":"message_start"}}"#;
        assert_eq!(parse(start), None);
        assert_eq!(parse(r#"{"type":"result","is_error":false,"result":"done"}"#), Some(Out::Result { text: "done".into(), error: false }));
        assert_eq!(parse(r#"{"type":"result","is_error":true,"result":"bad"}"#), Some(Out::Result { text: "bad".into(), error: true }));
        assert_eq!(parse("not json"), None);
    }

    #[test]
    fn close_label_kills_only_that_window() {
        let inlines = Inlines::default();
        let (mut a, mut b) = (sleeper(), sleeper());
        inlines.put("p-a", "1", a.id());
        inlines.put("p-b", "1", b.id());
        inlines.close_label("p-a");
        assert!(a.wait().is_ok());
        assert!(inlines.take("p-b", "1").is_some());
        kill_tree(b.id());
        let _ = b.wait();
    }

    #[test]
    fn same_id_in_two_windows_is_independent_and_stop_takes_it() {
        let inlines = Inlines::default();
        let (mut a, mut b) = (sleeper(), sleeper());
        inlines.put("p-a", "x", a.id());
        inlines.put("p-b", "x", b.id());
        let pid = inlines.take("p-a", "x").unwrap();
        kill_tree(pid);
        let _ = a.wait();
        assert!(!inlines.finish("p-a", "x", pid));
        assert!(inlines.finish("p-b", "x", b.id()));
        kill_tree(b.id());
        let _ = b.wait();
    }
}
