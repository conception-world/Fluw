use super::runtime::write_atomic;
use super::{claude, launch};
use crate::process::{self, kill_tree};
use serde_json::Value;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

const LIMIT: Duration = Duration::from_secs(90);
const SETTINGS: &str = "oneshot-settings.json";
const QUIET: &[u8] = br#"{"disableAllHooks":true}"#;

pub fn args(model: &str, settings: &Path) -> Vec<String> {
    let mut args: Vec<String> = [
        "--print",
        "--output-format",
        "stream-json",
        "--verbose",
        "--include-partial-messages",
        "--no-session-persistence",
        "--strict-mcp-config",
        "--tools",
        "",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    args.push("--settings".into());
    args.push(settings.to_string_lossy().into_owned());
    if !model.trim().is_empty() {
        args.push("--model".into());
        args.push(model.trim().into());
    }
    args
}

pub fn env(enabled: bool, endpoint: Option<(String, String)>, config_dir: Option<PathBuf>) -> Vec<(String, String)> {
    let (true, Some((url, key)), Some(dir)) = (enabled, endpoint, config_dir) else { return Vec::new() };
    let mut env = launch::free_env(&url, &key, launch::FREE_AUTO);
    env.push(("CLAUDE_CONFIG_DIR".into(), dir.to_string_lossy().into_owned()));
    env
}

pub fn free(enabled: bool, ctx: Option<launch::FreeCtx>) -> Vec<(String, String)> {
    match ctx.filter(|c| c.has_key) {
        Some(c) => env(enabled, c.endpoint, Some(c.config_dir)),
        None => Vec::new(),
    }
}

#[derive(Debug, PartialEq)]
pub enum Out {
    Text(String),
    Result { text: String, error: bool },
}

pub fn parse(line: &str) -> Option<Out> {
    let v: Value = serde_json::from_str(line).ok()?;
    match v["type"].as_str()? {
        "stream_event" => {
            let event = &v["event"];
            if event["type"] == "content_block_delta" && event["delta"]["type"] == "text_delta" {
                return Some(Out::Text(event["delta"]["text"].as_str()?.to_string()));
            }
            None
        }
        "result" => Some(Out::Result {
            text: v["result"].as_str().unwrap_or_default().to_string(),
            error: v["is_error"].as_bool().unwrap_or(false),
        }),
        _ => None,
    }
}

fn quiet_settings(env: &[(String, String)]) -> Result<PathBuf, String> {
    let dir = env.iter().find(|(k, _)| k == "CLAUDE_CONFIG_DIR").map(|(_, v)| PathBuf::from(v)).unwrap_or_else(|| std::env::temp_dir().join("fluw"));
    let file = dir.join(SETTINGS);
    if fs::read(&file).ok().as_deref() != Some(QUIET) {
        write_atomic(&file, QUIET).map_err(|e| format!("Couldn't prepare Claude Code: {e}"))?;
    }
    Ok(file)
}

pub fn spawn(exe: &Path, project: &Path, model: &str, env: Vec<(String, String)>) -> Result<Child, String> {
    let settings = quiet_settings(&env)?;
    process::command(exe, project)
        .envs(env)
        .args(args(model, &settings))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Couldn't start Claude Code: {e}"))
}

pub fn run(project: &Path, prompt: &str, model: &str, env: Vec<(String, String)>) -> Result<String, String> {
    if env.is_empty() {
        return Err("No Free endpoint for this call".into());
    }
    run_with(&claude::locate()?, project, prompt, model, env, LIMIT)
}

fn run_with(exe: &Path, project: &Path, prompt: &str, model: &str, env: Vec<(String, String)>, limit: Duration) -> Result<String, String> {
    let mut child = spawn(exe, project, model, env)?;
    process::bind_to_job(&child);
    let pid = child.id();
    let (Some(mut stdin), Some(stdout), Some(mut stderr)) = (child.stdin.take(), child.stdout.take(), child.stderr.take()) else {
        kill_tree(pid);
        let _ = child.wait();
        return Err("Couldn't open the Claude Code pipes".into());
    };
    let prompt = prompt.to_string();
    thread::spawn(move || stdin.write_all(prompt.as_bytes()));
    thread::spawn(move || std::io::copy(&mut stderr, &mut std::io::sink()));
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut streamed = String::new();
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            match parse(&line) {
                Some(Out::Text(text)) => streamed.push_str(&text),
                Some(Out::Result { text, error: true }) => return tx.send(Err(if text.is_empty() { "Claude Code stopped with an error".into() } else { text })),
                Some(Out::Result { text, .. }) => return tx.send(Ok(if text.is_empty() { streamed } else { text })),
                None => {}
            }
        }
        tx.send(Err("Claude Code closed before responding".into()))
    });
    let out = rx.recv_timeout(limit).unwrap_or_else(|_| Err("Claude Code took too long to answer".into()));
    if !matches!(child.try_wait(), Ok(Some(_))) {
        kill_tree(pid);
    }
    let _ = child.wait();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/fake-claude/fake-claude.cmd")
    }

    fn call(tmp: &Path, extra: &[(&str, &str)], limit: Duration) -> Result<String, String> {
        let mut env = vec![("TMP".to_string(), tmp.to_string_lossy().into_owned()), ("CLAUDE_CONFIG_DIR".to_string(), tmp.to_string_lossy().into_owned())];
        env.extend(extra.iter().map(|(k, v)| (k.to_string(), v.to_string())));
        run_with(&fake(), tmp, "Summarize this", "haiku", env, limit)
    }

    #[test]
    fn run_without_a_free_environment_never_reaches_the_cli() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(run(tmp.path(), "x", "", Vec::new()).is_err());
    }

    #[test]
    #[cfg(windows)]
    fn run_joins_the_answer_of_the_fake_and_passes_the_print_args() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(call(tmp.path(), &[("FAKE_PRINT", "Sorted by score")], Duration::from_secs(20)), Ok("Sorted by score".into()));
        let args: Vec<String> = serde_json::from_str(&std::fs::read_to_string(tmp.path().join("fake-args.json")).unwrap()).unwrap();
        let settings = tmp.path().join(SETTINGS);
        assert_eq!(args, super::args("haiku", &settings));
        assert!(args.windows(2).any(|w| w[0] == "--settings" && Path::new(&w[1]) == settings));
        let written: Value = serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
        assert_eq!(written, serde_json::json!({"disableAllHooks": true}));
        assert_eq!(call(tmp.path(), &[], Duration::from_secs(20)), Ok("Summarize this".into()));
    }

    #[test]
    #[cfg(windows)]
    fn run_returns_the_error_and_gives_up_when_it_takes_too_long() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(call(tmp.path(), &[("FAKE_PRINT_ERROR", "Overloaded")], Duration::from_secs(20)), Err("Overloaded".into()));
        let started = std::time::Instant::now();
        assert!(call(tmp.path(), &[("FAKE_PRINT_HANG", "1")], Duration::from_secs(2)).is_err());
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn free_env_only_when_enabled_with_a_key() {
        let ctx = |has_key: bool, endpoint: bool| {
            Some(launch::FreeCtx { endpoint: endpoint.then(|| ("http://127.0.0.1:4100".to_string(), "k".to_string())), has_key, config_dir: PathBuf::from("D:/cfg") })
        };
        assert!(free(false, ctx(true, true)).is_empty());
        assert!(free(true, ctx(false, true)).is_empty());
        assert!(free(true, ctx(true, false)).is_empty());
        assert!(free(true, None).is_empty());
        assert_eq!(free(true, ctx(true, true)), env(true, Some(("http://127.0.0.1:4100".into(), "k".into())), Some(PathBuf::from("D:/cfg"))));
    }
}
