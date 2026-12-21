#![cfg(windows)]

use fluw_lib::agent::runtime::{Runtime, Sink};
use fluw_lib::chats::{ChatMeta, Chats};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Once};
use std::time::{Duration, Instant};

#[derive(Default)]
struct Recorder {
    lines: Mutex<Vec<(Option<u64>, Value)>>,
    metas: Mutex<Vec<ChatMeta>>,
    catalogs: Mutex<Vec<Value>>,
}

impl Sink for Recorder {
    fn line(&self, _project: &str, _chat: &str, seq: Option<u64>, line: &Value) {
        self.lines.lock().unwrap().push((seq, line.clone()));
    }

    fn meta(&self, _project: &str, meta: &ChatMeta) {
        self.metas.lock().unwrap().push(meta.clone());
    }

    fn catalog(&self, _project: &str, value: &Value) {
        self.catalogs.lock().unwrap().push(value.clone());
    }
}

struct Env {
    _dir: tempfile::TempDir,
    project: String,
    chats: Arc<Chats>,
    recorder: Arc<Recorder>,
    runtime: Runtime,
    id: String,
}

impl Drop for Env {
    fn drop(&mut self) {
        self.runtime.close_all();
    }
}

static ONCE: Once = Once::new();

fn setup() -> Env {
    ONCE.call_once(|| {
        let fake = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fake-claude.cmd");
        unsafe { std::env::set_var("FLUW_CLAUDE", fake) };
        let codex = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("tests").join("fixtures").join("fake-codex").join("fake-codex.cmd");
        unsafe { std::env::set_var("FLUW_CODEX", codex) };
    });
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
    let project = dunce::canonicalize(&project).unwrap().to_string_lossy().into_owned();
    let chats = Arc::new(Chats::new(dir.path().join("data")));
    let recorder = Arc::new(Recorder::default());
    let runtime = Runtime::new(chats.clone(), recorder.clone(), dir.path().join("catalog"));
    let id = chats.create(&project).unwrap().id;
    Env { _dir: dir, project, chats, recorder, runtime, id }
}

fn wait(what: &str, mut condition: impl FnMut() -> bool) {
    let start = Instant::now();
    while !condition() {
        assert!(start.elapsed() < Duration::from_secs(10), "timed out waiting for {what} (is node on PATH?)");
        std::thread::sleep(Duration::from_millis(25));
    }
}

impl Env {
    fn meta(&self) -> ChatMeta {
        self.chats.get(&self.project, &self.id).unwrap()
    }

    fn transcript(&self) -> Vec<Value> {
        self.chats.transcript(&self.project, &self.id)
    }

    fn has(&self, kind: &str) -> bool {
        self.transcript().iter().any(|l| l["type"] == kind)
    }

    fn count(&self, kind: &str) -> usize {
        self.transcript().iter().filter(|l| l["type"] == kind).count()
    }

    fn wait_status(&self, status: &str) {
        wait(&format!("status {status}"), || self.meta().status == status);
    }

    fn send(&self, text: &str) {
        self.runtime.send(&self.project, &self.id, text, &[]).unwrap();
    }

    fn args_file(&self) -> Value {
        let path: PathBuf = self.chats.dir(&self.project, &self.id).unwrap().join("tmp").join("fake-args.json");
        wait("fake-args.json", || path.is_file());
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }
}

fn git(dir: &str, args: &[&str]) -> String {
    let out = std::process::Command::new("git").args(["-c", "user.name=t", "-c", "user.email=t@t"]).args(args).current_dir(dir).output().unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn with_repo() -> Env {
    let env = setup();
    std::fs::write(Path::new(&env.project).join("a.txt"), "one\n").unwrap();
    git(&env.project, &["init", "-q"]);
    git(&env.project, &["config", "core.autocrlf", "false"]);
    git(&env.project, &["add", "-A"]);
    git(&env.project, &["commit", "-q", "-m", "first"]);
    env
}

impl Env {
    fn refs(&self) -> Vec<String> {
        git(&self.project, &["for-each-ref", "--format=%(refname)", &format!("refs/fluw/{}/", self.id)])
            .lines()
            .map(str::to_string)
            .filter(|l| !l.is_empty())
            .collect()
    }

    fn user_line(&self) -> Value {
        self.transcript().into_iter().find(|l| l["type"] == "fluw_user").unwrap()
    }
}

#[test]
fn send_saves_a_restore_point_and_keeps_the_stage() {
    let env = with_repo();
    std::fs::write(Path::new(&env.project).join("staged.txt"), "s\n").unwrap();
    git(&env.project, &["add", "staged.txt"]);
    std::fs::write(Path::new(&env.project).join("loose.txt"), "l\n").unwrap();
    let stage = git(&env.project, &["diff", "--cached", "--name-status"]);
    env.send("oi");
    wait("result", || env.has("result"));
    let refs = env.refs();
    assert_eq!(refs.len(), 1);
    assert!(refs[0].starts_with(&format!("refs/fluw/{}/", env.id)));
    assert_eq!(env.user_line()["checkpoint"], git(&env.project, &["rev-parse", &refs[0]]));
    assert_eq!(git(&env.project, &["diff", "--cached", "--name-status"]), stage);
    assert!(!env.has("fluw_notice"));
}

#[test]
fn send_without_git_has_no_checkpoint() {
    let env = setup();
    env.send("oi");
    wait("result", || env.has("result"));
    assert!(env.user_line().get("checkpoint").is_none());
    assert!(!env.has("fluw_notice"));
}

#[test]
fn failed_restore_point_is_a_notice_and_the_message_still_goes() {
    let env = with_repo();
    std::fs::create_dir_all(env.chats.dir(&env.project, &env.id).unwrap().join("snapshot.index").join("x")).unwrap();
    env.send("oi");
    wait("result", || env.has("result"));
    let notice = env.transcript().into_iter().find(|l| l["type"] == "fluw_notice").unwrap();
    assert!(notice["text"].as_str().unwrap().starts_with("Couldn't save a restore point"));
    assert!(env.user_line().get("checkpoint").is_none());
    assert!(env.transcript().iter().any(|l| l["type"] == "assistant" && l["message"]["content"][0]["text"] == "echo: oi"));
}

#[test]
fn restore_refuses_while_the_agent_runs() {
    let env = with_repo();
    let head = git(&env.project, &["rev-parse", "HEAD"]);
    let mut meta = env.meta();
    meta.status = "running".into();
    env.chats.save(&env.project, &meta).unwrap();
    assert_eq!(env.runtime.restore(&env.project, &env.id, &head, "x").unwrap_err(), "Stop the agent before restoring files");
    meta.status = "waiting".into();
    env.chats.save(&env.project, &meta).unwrap();
    assert_eq!(env.runtime.restore(&env.project, &env.id, &head, "x").unwrap_err(), "Stop the agent before restoring files");
}

#[test]
fn restore_brings_files_back_and_can_be_undone() {
    let env = with_repo();
    env.send("oi");
    wait("result", || env.has("result"));
    env.wait_status("idle");
    let point = env.user_line()["checkpoint"].as_str().unwrap().to_string();
    let dir = Path::new(&env.project);
    std::fs::write(dir.join("a.txt"), "two\n").unwrap();
    std::fs::write(dir.join("b.txt"), "new\n").unwrap();
    let restored = env.runtime.restore(&env.project, &env.id, &point, "oi").unwrap();
    assert_eq!(restored.files, 2);
    assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), "one\n");
    assert!(!dir.join("b.txt").exists());
    let undo_ref = env.refs().into_iter().find(|r| r.ends_with("-undo")).unwrap();
    assert_eq!(git(&env.project, &["rev-parse", &undo_ref]), restored.undo);
    let line = env.transcript().into_iter().find(|l| l["type"] == "fluw_restored").unwrap();
    assert_eq!(line["to"], point.as_str());
    assert_eq!(line["label"], "oi");
    assert_eq!(line["files"], 2);
    assert!(line["ts"].as_u64().is_some());
    env.runtime.restore(&env.project, &env.id, &restored.undo, "").unwrap();
    assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), "two\n");
    assert_eq!(std::fs::read_to_string(dir.join("b.txt")).unwrap(), "new\n");
}

#[test]
fn restore_right_after_send_is_refused() {
    let env = with_repo();
    env.send("slow");
    let point = env.user_line()["checkpoint"].as_str().unwrap().to_string();
    assert_eq!(env.runtime.restore(&env.project, &env.id, &point, "slow").unwrap_err(), "Stop the agent before restoring files");
    env.runtime.stop(&env.project, &env.id).unwrap();
    env.wait_status("idle");
}

#[test]
fn restore_with_nothing_to_change_leaves_no_trace() {
    let env = with_repo();
    let head = git(&env.project, &["rev-parse", "HEAD"]);
    let restored = env.runtime.restore(&env.project, &env.id, &head, "x").unwrap();
    assert_eq!(restored.files, 0);
    assert_eq!(restored.undo, "");
    assert!(env.refs().is_empty());
    assert!(!env.has("fluw_restored"));
}

#[test]
fn deleting_the_chat_drops_its_refs() {
    let env = with_repo();
    env.send("oi");
    wait("result", || env.has("result"));
    assert_eq!(env.refs().len(), 1);
    let other = env.chats.create(&env.project).unwrap().id;
    git(&env.project, &["update-ref", &format!("refs/fluw/{other}/1"), "HEAD"]);
    env.runtime.delete(&env.project, &env.id).unwrap();
    assert!(env.refs().is_empty());
    assert!(env.chats.get(&env.project, &env.id).is_err());
    assert_eq!(git(&env.project, &["for-each-ref", "--format=%(refname)", &format!("refs/fluw/{other}/")]), format!("refs/fluw/{other}/1"));
}

#[test]
fn echo_and_process_reuse() {
    let env = setup();
    env.send("oi");
    wait("result", || env.has("result"));
    env.wait_status("idle");
    let kinds: Vec<String> = env.transcript().iter().map(|l| l["type"].as_str().unwrap().to_string()).collect();
    assert_eq!(kinds.first().map(String::as_str), Some("fluw_user"));
    assert!(kinds.contains(&"system".to_string()));
    assert!(env.transcript().iter().any(|l| l["type"] == "assistant" && l["message"]["content"][0]["text"] == "echo: oi"));
    assert!(!kinds.contains(&"stream_event".to_string()));
    let meta = env.meta();
    assert_eq!(meta.title, "oi");
    assert_eq!(meta.session_id.as_deref(), Some("s-1"));
    assert!((meta.cost_usd - 0.01).abs() < 1e-9);
    assert!(env.recorder.catalogs.lock().unwrap().iter().any(|c| c["models"].as_array().is_some_and(|m| m.len() == 2)));
    let catalog = env.runtime.catalog(&env.project);
    assert_eq!(catalog["models"].as_array().unwrap().len(), 2);
    assert!(catalog["commands"].as_array().unwrap().iter().any(|c| c["name"] == "revisar"));
    let pid = env.args_file()["pid"].clone();
    env.send("de novo");
    wait("second result", || env.count("result") == 2);
    assert_eq!(env.args_file()["pid"], pid);
}

#[test]
fn permission_flow() {
    let env = setup();
    env.send("please write");
    env.wait_status("waiting");
    let id = env.id.clone();
    env.runtime.reply(&env.project, &id, "r1", true, Some(json!({"file_path": "a.txt", "content": "one\ntwo"})), None).unwrap();
    env.wait_status("idle");
    assert_eq!(env.meta().added, 2);
    let kinds: Vec<String> = env.transcript().iter().map(|l| l["type"].as_str().unwrap().to_string()).collect();
    let reply_at = kinds.iter().position(|k| k == "fluw_reply").unwrap();
    let result_at = kinds.iter().position(|k| k == "result").unwrap();
    let tool_result_at = env.transcript().iter().position(|l| l["type"] == "user").unwrap();
    assert!(reply_at < tool_result_at && tool_result_at < result_at);
    let again = env.runtime.reply(&env.project, &id, "r1", true, None, None);
    assert_eq!(again.unwrap_err(), "This request was already answered");
}

#[test]
fn a_finished_turn_gets_a_one_line_summary_from_its_first_sentence_without_free() {
    let env = setup();
    env.send("oi. Then more words");
    env.wait_status("idle");
    wait("summary", || env.meta().summary == "echo: oi");
}

#[test]
fn waiting_shows_the_request_as_the_summary() {
    let env = setup();
    env.send("please write");
    env.wait_status("waiting");
    assert_eq!(env.meta().summary, "Asks to edit a.txt");
    let id = env.id.clone();
    env.runtime.reply(&env.project, &id, "r1", true, None, None).unwrap();
    env.wait_status("idle");
    assert_eq!(env.meta().summary, "");
}

#[test]
fn with_free_models_on_the_summary_comes_from_the_router() {
    let env = setup();
    attach_free(&env, Some(("http://127.0.0.1:4100", "freellmapi-k")), true);
    rig(&env).sign_in("claude");
    env.send("oi");
    env.wait_status("idle");
    wait("router summary", || env.meta().summary == "Summary from the router");
}

#[test]
fn with_fluws_own_tasks_off_the_summary_never_calls_claude_code() {
    let env = setup();
    attach_free(&env, Some(("http://127.0.0.1:4100", "freellmapi-k")), true);
    let rig = rig(&env);
    rig.sign_in("claude");
    rig.set(|s| s.free_fluw_tasks = false);
    env.send("oi");
    env.wait_status("idle");
    wait("summary", || env.meta().summary == "echo: oi");
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(env.meta().summary, "echo: oi");
}

#[test]
fn with_fluws_own_tasks_off_a_finished_turn_never_wakes_the_router() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let env = setup();
    let asked = Arc::new(AtomicUsize::new(0));
    let (count, config_dir) = (asked.clone(), env._dir.path().join("free-config"));
    env.runtime.attach_free(Arc::new(move || {
        count.fetch_add(1, Ordering::SeqCst);
        Ok(fluw_lib::agent::launch::FreeCtx { endpoint: None, has_key: false, config_dir: config_dir.clone() })
    }));
    let rig = rig(&env);
    rig.sign_in("claude");
    rig.set(|s| s.free_fluw_tasks = false);
    env.send("oi");
    env.wait_status("idle");
    wait("summary", || env.meta().summary == "echo: oi");
    assert_eq!(asked.load(Ordering::SeqCst), 0);
}

#[test]
fn the_free_key_never_reaches_a_summary_even_with_fluws_own_tasks_off() {
    let env = setup();
    attach_free(&env, Some(("http://127.0.0.1:4100", "freellmapi-k")), true);
    env.runtime.attach_secrets(Arc::new(|| vec!["freellmapi-k".to_string()]));
    let rig = rig(&env);
    rig.sign_in("claude");
    rig.set(|s| s.free_fluw_tasks = false);
    env.send("freellmapi-k leaked");
    env.wait_status("idle");
    wait("summary", || env.meta().summary == "echo: ••• leaked");
}

#[test]
fn a_waiting_summary_hides_the_session_token_without_asking_the_router() {
    let env = setup();
    let asked = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = asked.clone();
    env.runtime.attach_free(Arc::new(move || {
        flag.store(true, std::sync::atomic::Ordering::SeqCst);
        Err("not running".into())
    }));
    env.runtime.attach_secrets(Arc::new(|| vec!["session-tok".to_string(), "unified-k".to_string()]));
    env.send("please write to session-tok.txt");
    env.wait_status("waiting");
    assert_eq!(env.meta().summary, "Asks to edit •••.txt");
    assert!(!asked.load(std::sync::atomic::Ordering::SeqCst));
}

#[test]
fn stop_and_settings() {
    let env = setup();
    env.send("slow");
    wait("streaming", || env.recorder.lines.lock().unwrap().iter().any(|(seq, l)| seq.is_none() && l["type"] == "stream_event"));
    env.runtime.stop(&env.project, &env.id).unwrap();
    wait("result after stop", || env.has("result"));
    env.wait_status("idle");
    assert!(env.has("fluw_stopped"));
    let meta = env.runtime.set(&env.project, &env.id, "mode", &json!("plan")).unwrap();
    assert_eq!(meta.mode, "plan");
    wait("fluw_setting", || env.has("fluw_setting"));
    let setting = env.transcript().into_iter().find(|l| l["type"] == "fluw_setting").unwrap();
    assert_eq!(setting["what"], "mode");
    assert_eq!(setting["value"], "plan");
    assert!(env.runtime.set(&env.project, &env.id, "mode", &json!("nope")).is_err());
}

#[test]
fn relaunch_resumes_session() {
    let env = setup();
    env.send("um");
    wait("first result", || env.has("result"));
    env.wait_status("idle");
    let first = env.args_file();
    assert!(!first["args"].as_array().unwrap().contains(&json!("--resume")));
    env.runtime.close(&env.project, &env.id);
    assert!(env.has("fluw_exit"));
    env.send("dois");
    wait("second result", || env.count("result") == 2);
    let second = env.args_file();
    assert_ne!(second["pid"], first["pid"]);
    let args: Vec<&str> = second["args"].as_array().unwrap().iter().map(|a| a.as_str().unwrap()).collect();
    let at = args.iter().position(|a| *a == "--resume").unwrap();
    assert_eq!(args[at + 1], "s-1");
}

#[test]
fn an_idle_chat_goes_to_sleep_quietly_and_wakes_up_resuming_the_session() {
    let env = setup();
    env.send("um");
    wait("first result", || env.has("result"));
    env.wait_status("idle");
    let first = env.args_file();
    assert_eq!(env.runtime.sleep_idle(Duration::from_secs(3600)), 0);
    assert_eq!(env.runtime.sleep_idle(Duration::ZERO), 1);
    assert!(!env.has("fluw_exit"));
    env.send("dois");
    wait("second result", || env.count("result") == 2);
    let second = env.args_file();
    assert_ne!(second["pid"], first["pid"]);
    let args: Vec<&str> = second["args"].as_array().unwrap().iter().map(|a| a.as_str().unwrap()).collect();
    let at = args.iter().position(|a| *a == "--resume").unwrap();
    assert_eq!(args[at + 1], "s-1");
}

#[test]
fn a_busy_chat_or_one_with_remote_control_stays_awake() {
    let env = setup();
    env.send("slow");
    env.wait_status("running");
    assert_eq!(env.runtime.sleep_idle(Duration::ZERO), 0);
    env.runtime.stop(&env.project, &env.id).unwrap();
    env.wait_status("idle");
    let mut meta = env.meta();
    meta.remote_url = Some("https://claude.ai/code/x".into());
    env.chats.save(&env.project, &meta).unwrap();
    assert_eq!(env.runtime.sleep_idle(Duration::ZERO), 0);
}

#[test]
fn warming_up_starts_the_agent_before_the_message_and_the_message_reuses_it() {
    let env = setup();
    env.runtime.warm(&env.project, &env.id);
    let warmed = env.args_file();
    env.send("oi");
    wait("result", || env.has("result"));
    assert_eq!(env.args_file()["pid"], warmed["pid"]);
    assert!(!env.has("fluw_error"));
}

#[test]
fn warming_up_a_free_chat_without_the_router_stays_silent() {
    let env = setup();
    attach_free(&env, None, false);
    env.runtime.set_operator(&env.project, &env.id, "free", None, None).unwrap();
    env.runtime.warm(&env.project, &env.id);
    std::thread::sleep(Duration::from_millis(300));
    assert!(!env.has("fluw_error"));
    assert!(!env.chats.dir(&env.project, &env.id).unwrap().join("tmp").join("fake-args.json").is_file());
}

#[test]
fn late_reply_after_stop_is_refused() {
    let env = setup();
    env.send("please write");
    env.wait_status("waiting");
    env.runtime.stop(&env.project, &env.id).unwrap();
    wait("result after stop", || env.has("result"));
    env.wait_status("idle");
    let late = env.runtime.reply(&env.project, &env.id, "r1", true, None, None);
    assert_eq!(late.unwrap_err(), "This request was already answered");
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(env.meta().status, "idle");
    assert!(!env.has("fluw_reply"));
}

#[test]
fn rename_during_a_turn_keeps_status_and_emits_meta() {
    let env = setup();
    env.send("slow");
    wait("streaming", || env.recorder.lines.lock().unwrap().iter().any(|(_, l)| l["type"] == "stream_event"));
    let renamed = env.runtime.rename(&env.project, &env.id, "  Better name ").unwrap();
    assert_eq!(renamed.title, "Better name");
    assert_eq!(renamed.status, "running");
    assert!(env.recorder.metas.lock().unwrap().iter().any(|m| m.title == "Better name" && m.status == "running"));
    assert!(env.runtime.rename(&env.project, &env.id, "   ").is_err());
    env.runtime.stop(&env.project, &env.id).unwrap();
    env.wait_status("idle");
    assert_eq!(env.meta().title, "Better name");
}

#[test]
fn list_settles_a_chat_left_running_by_a_dead_process() {
    let env = setup();
    let mut meta = env.meta();
    meta.status = "running".into();
    meta.remote_url = Some("https://x".into());
    env.chats.save(&env.project, &meta).unwrap();
    let listed = env.runtime.list(&env.project);
    assert_eq!(listed[0].status, "idle");
    assert_eq!(listed[0].remote_url, None);
    let kinds: Vec<String> = env.transcript().iter().map(|l| l["type"].as_str().unwrap().to_string()).collect();
    assert_eq!(kinds, ["fluw_exit"]);
    assert_eq!(env.transcript().len(), 1);
    meta.status = "waiting".into();
    env.chats.save(&env.project, &meta).unwrap();
    env.runtime.stop(&env.project, &env.id).unwrap();
    assert_eq!(env.meta().status, "idle");
    assert_eq!(env.count("fluw_exit"), 2);
}

#[test]
fn spawn_writes_the_place_lock_hooks_and_unlock_toggles_the_marker() {
    let env = setup();
    env.send("um");
    wait("result", || env.has("result"));
    env.wait_status("idle");
    let dir = env.chats.dir(&env.project, &env.id).unwrap();
    let settings: Value = serde_json::from_slice(&std::fs::read(dir.join("settings.json")).unwrap()).unwrap();
    let command = settings["hooks"]["PreToolUse"][0]["hooks"][0]["command"].as_str().unwrap();
    assert!(command.contains("--fluw-hook place-lock --root "));
    assert!(command.contains("studio-free"));
    assert_eq!(settings["hooks"]["PostToolUse"][0]["matcher"], "mcp__.*[Rr]oblox.*__list_roblox_studios");
    env.runtime.unlock_studio(&env.project, &env.id, true).unwrap();
    assert!(dir.join("studio-free").exists());
    assert!(env.meta().studio_free);
    env.runtime.unlock_studio(&env.project, &env.id, false).unwrap();
    assert!(!dir.join("studio-free").exists());
    assert!(!env.meta().studio_free);
    env.runtime.unlock_studio(&env.project, &env.id, false).unwrap();
}

fn codex_env() -> Env {
    let env = setup();
    env.runtime.set_operator(&env.project, &env.id, "codex", None, None).unwrap();
    env
}

fn said(env: &Env) -> Vec<String> {
    env.transcript()
        .iter()
        .filter(|l| l["type"] == "assistant")
        .filter_map(|l| l["message"]["content"][0]["text"].as_str().map(str::to_string))
        .collect()
}

#[test]
fn codex_turn_translates_to_claude_lines() {
    let env = codex_env();
    env.send("oi");
    wait("result", || env.has("result"));
    env.wait_status("idle");
    assert_eq!(said(&env), ["Entrada: text:oi"]);
    let meta = env.meta();
    assert_eq!((meta.operator.as_str(), meta.session_id.as_deref(), meta.title.as_str()), ("codex", Some("thread-falso"), "oi"));
    assert!(env.transcript().iter().any(|l| l["type"] == "fluw_operator" && l["label"] == "Codex"));
    env.send("de novo");
    wait("second result", || env.count("result") == 2);
    assert_eq!(said(&env).last().unwrap(), "Entrada: text:de novo");
}

#[test]
fn codex_plan_becomes_todos() {
    let env = codex_env();
    env.send("PLANO?");
    wait("result", || env.has("result"));
    let todos = env
        .transcript()
        .into_iter()
        .find(|l| l["type"] == "assistant" && l["message"]["content"][0]["name"] == "TodoWrite")
        .unwrap();
    assert_eq!(todos["message"]["content"][0]["input"]["todos"][1], json!({"content": "Montar a tela", "status": "in_progress"}));
}

#[test]
fn codex_approval_card_and_reply() {
    let env = codex_env();
    env.send("FAKE-APROVAR");
    env.wait_status("waiting");
    let ask = env.transcript().into_iter().find(|l| l["type"] == "control_request").unwrap();
    assert_eq!(ask["request"]["tool_name"], "ApplyPatch");
    let request_id = ask["request_id"].as_str().unwrap().to_string();
    env.runtime.reply(&env.project, &env.id, &request_id, true, None, None).unwrap();
    env.wait_status("idle");
    assert!(Path::new(&env.project).join("novo.luau").is_file());
    assert_eq!(said(&env).last().unwrap(), "Pronto.");
    assert_eq!(
        env.runtime.reply(&env.project, &env.id, &request_id, true, None, None).unwrap_err(),
        "This request was already answered"
    );
}

#[test]
fn codex_denied_approval_finishes_the_turn() {
    let env = codex_env();
    env.send("FAKE-APROVAR");
    env.wait_status("waiting");
    let request_id = env.transcript().into_iter().find(|l| l["type"] == "control_request").unwrap()["request_id"].as_str().unwrap().to_string();
    env.runtime.reply(&env.project, &env.id, &request_id, false, None, None).unwrap();
    env.wait_status("idle");
    assert!(!Path::new(&env.project).join("novo.luau").exists());
    assert_eq!(said(&env).last().unwrap(), "Sem permiss\u{e3}o.");
}

#[test]
fn switching_operator_carries_the_history_once() {
    let env = setup();
    env.send("oi");
    wait("result", || env.has("result"));
    env.wait_status("idle");
    let meta = env.runtime.set_operator(&env.project, &env.id, "codex", Some("gpt-falso-astra".into()), Some("high".into())).unwrap();
    assert_eq!((meta.operator.as_str(), meta.model.as_str(), meta.effort.as_str(), meta.session_id), ("codex", "gpt-falso-astra", "high", None));
    assert!(env.has("fluw_exit"));
    env.send("agora vai");
    wait("codex result", || env.count("result") == 2);
    let reply = said(&env).pop().unwrap();
    assert!(reply.starts_with("Entrada: text:Continuing from a Claude Code chat."), "{reply}");
    assert!(reply.contains("User: oi\n\nAssistant: echo: oi"), "{reply}");
    assert!(reply.ends_with("New message:\n\nagora vai"), "{reply}");
    let shown = env.transcript().into_iter().filter(|l| l["type"] == "fluw_user").last().unwrap();
    assert_eq!(shown["text"], "agora vai");
    env.send("e depois");
    wait("third result", || env.count("result") == 3);
    assert_eq!(said(&env).pop().unwrap(), "Entrada: text:e depois");
    env.wait_status("idle");
    env.runtime.set_operator(&env.project, &env.id, "claude", None, None).unwrap();
    env.send("de volta");
    wait("claude result", || env.count("result") == 4);
    let back = said(&env).pop().unwrap();
    assert!(back.starts_with("echo: Continuing from a Codex chat."), "{back}");
}

#[test]
fn operator_switch_is_refused_while_running_and_for_unknown_operators() {
    let env = setup();
    env.send("slow");
    wait("streaming", || env.recorder.lines.lock().unwrap().iter().any(|(_, l)| l["type"] == "stream_event"));
    assert_eq!(
        env.runtime.set_operator(&env.project, &env.id, "codex", None, None).unwrap_err(),
        "Stop the agent before changing the operator"
    );
    env.runtime.stop(&env.project, &env.id).unwrap();
    env.wait_status("idle");
    assert_eq!(env.runtime.set_operator(&env.project, &env.id, "gemini", None, None).unwrap_err(), "Unknown operator");
    assert_eq!(env.meta().operator, "claude");
}

#[test]
fn codex_models_come_from_the_short_lived_app_server() {
    setup();
    let exe = fluw_lib::agent::codex::locate().unwrap();
    let models = fluw_lib::agent::codex::models(&exe, None).unwrap();
    assert_eq!(models.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["gpt-falso-sol", "gpt-falso-astra"]);
    assert_eq!(models[1].efforts, ["minimal", "low", "medium", "high", "xhigh"]);
}

fn attach_free(env: &Env, endpoint: Option<(&str, &str)>, has_key: bool) {
    let config_dir = env._dir.path().join("free-config");
    let endpoint = endpoint.map(|(u, k)| (u.to_string(), k.to_string()));
    env.runtime.attach_free(Arc::new(move || Ok(fluw_lib::agent::launch::FreeCtx { endpoint: endpoint.clone(), has_key, config_dir: config_dir.clone() })));
}

#[test]
fn a_free_chat_starts_claude_code_with_the_router_variables_and_no_secret_on_disk() {
    let env = setup();
    attach_free(&env, Some(("http://127.0.0.1:4777", "freellmapi-topsecret")), true);
    env.runtime.set_operator(&env.project, &env.id, "free", None, None).unwrap();
    env.send("hello");
    env.wait_status("idle");
    let path = env.chats.dir(&env.project, &env.id).unwrap().join("tmp").join("fake-env.json");
    wait("fake-env.json", || path.is_file());
    let vars: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(vars["ANTHROPIC_BASE_URL"], "http://127.0.0.1:4777");
    assert_eq!(vars["ANTHROPIC_AUTH_TOKEN"], "freellmapi-topsecret");
    assert_eq!(vars["ANTHROPIC_MODEL"], "auto");
    assert_eq!(vars["CLAUDE_CODE_ENABLE_GATEWAY_MODEL_DISCOVERY"], "1");
    assert_eq!(vars["CLAUDE_CODE_AUTO_MODE_SERVER"], "0");
    assert!(vars["CLAUDE_CONFIG_DIR"].as_str().unwrap().ends_with("free-config"));
    let dir = env.chats.dir(&env.project, &env.id).unwrap();
    let everything = std::fs::read_to_string(dir.join("settings.json")).unwrap() + &serde_json::to_string(&env.transcript()).unwrap();
    assert!(!everything.contains("topsecret"));
    assert_eq!(env.meta().operator, "free");
}

#[test]
fn a_free_model_change_reaches_the_open_process_and_auto_goes_back_to_the_router_default() {
    let env = setup();
    attach_free(&env, Some(("http://127.0.0.1:4777", "k")), true);
    env.runtime.set_operator(&env.project, &env.id, "free", Some("minimax-m3.1-flash".into()), None).unwrap();
    env.send("hello");
    env.wait_status("idle");
    let tmp = env.chats.dir(&env.project, &env.id).unwrap().join("tmp");
    let vars: Value = serde_json::from_str(&std::fs::read_to_string(tmp.join("fake-env.json")).unwrap()).unwrap();
    assert_eq!(vars["ANTHROPIC_MODEL"], "minimax-m3.1-flash");
    let args = env.args_file()["args"].clone();
    let at = args.as_array().unwrap().iter().position(|a| a == "--model").unwrap();
    assert_eq!(args[at + 1], "minimax-m3.1-flash");
    env.runtime.set(&env.project, &env.id, "model", &json!("glm-5.3-flash")).unwrap();
    env.runtime.set(&env.project, &env.id, "model", &json!("")).unwrap();
    let models = tmp.join("fake-models.txt");
    wait("both model changes", || std::fs::read_to_string(&models).is_ok_and(|t| t.lines().count() == 2));
    assert_eq!(std::fs::read_to_string(&models).unwrap(), "glm-5.3-flash\nauto\n");
}

fn free_on(env: &Env, model: &str) {
    attach_free(env, Some(("http://127.0.0.1:4777", "k")), true);
    env.runtime.attach_free_names(Arc::new(|id| (id == "glm-5.3-flash").then(|| "GLM 5.3 Flash".to_string())));
    env.runtime.set_operator(&env.project, &env.id, "free", Some(model.into()), None).unwrap();
}

fn free_autos(env: &Env) -> Vec<Value> {
    env.transcript()
        .into_iter()
        .filter(|l| l["type"] == "fluw_account" && l["kind"] == "freeAuto")
        .map(|mut l| {
            l.as_object_mut().unwrap().remove("ts");
            l
        })
        .collect()
}

#[test]
fn a_fixed_free_model_that_is_gone_falls_back_to_auto_says_so_and_resends_once() {
    for (model, status, name) in [("glm-5.3-flash", 404, "GLM 5.3 Flash"), ("kimi-k3-nvidia-direct", 429, "kimi-k3-nvidia-direct")] {
        let env = setup();
        free_on(&env, model);
        let text = format!("FAKE-MODEL-GONE:{status} hi");
        env.send(&text);
        wait("the reply on Auto", || env.transcript().iter().any(|l| l["type"] == "assistant" && l["message"]["model"] == "auto"));
        env.wait_status("idle");
        assert_eq!(free_autos(&env), vec![json!({"type": "fluw_account", "kind": "freeAuto", "model": model, "name": name})]);
        assert_eq!(env.meta().model, "");
        assert_eq!((env.count("fluw_user"), env.count("result")), (1, 2));
        let reply = env.transcript().into_iter().filter(|l| l["type"] == "assistant").last().unwrap();
        assert_eq!(reply["message"]["content"][0]["text"], format!("echo: {text}"));
        let tmp = env.chats.dir(&env.project, &env.id).unwrap().join("tmp");
        let vars: Value = serde_json::from_str(&std::fs::read_to_string(tmp.join("fake-env.json")).unwrap()).unwrap();
        assert_eq!(vars["ANTHROPIC_MODEL"], "auto");
        assert!(!env.args_file()["args"].as_array().unwrap().contains(&json!("--model")));
    }
}

#[test]
fn the_fall_to_auto_happens_once_and_other_errors_stay_plain_errors() {
    let env = setup();
    free_on(&env, "glm-5.3-flash");
    env.send("FAKE-MODEL-GONE:404! hi");
    wait("the second failure", || env.count("result") == 2);
    env.wait_status("error");
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!((free_autos(&env).len(), env.count("result"), env.meta().model.as_str()), (1, 2, ""));

    let env = setup();
    free_on(&env, "glm-5.3-flash");
    env.send("FAKE-MODEL-GONE:401 hi");
    env.wait_status("error");
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!((free_autos(&env).len(), env.count("result"), env.meta().model.as_str()), (0, 1, "glm-5.3-flash"));

    let env = setup();
    free_on(&env, "");
    env.send("FAKE-MODEL-GONE:404! hi");
    env.wait_status("error");
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!((free_autos(&env).len(), env.count("result")), (0, 1));
}

#[test]
fn a_free_chat_without_the_service_or_a_key_says_so_with_the_settings_action() {
    let env = setup();
    attach_free(&env, None, false);
    env.runtime.set_operator(&env.project, &env.id, "free", None, None).unwrap();
    let error = env.runtime.send(&env.project, &env.id, "hello", &[]).unwrap_err();
    assert_eq!(error, "Free models aren't running. Open Settings \u{2192} Free models");
    let line = env.transcript().into_iter().find(|l| l["type"] == "fluw_error").unwrap();
    assert_eq!((line["text"].as_str(), line["action"].as_str()), (Some(error.as_str()), Some("free")));

    attach_free(&env, Some(("http://127.0.0.1:4777", "k")), false);
    let error = env.runtime.send(&env.project, &env.id, "again", &[]).unwrap_err();
    assert_eq!(error, "Add a free model key in Settings \u{2192} Free models");
}

use fluw_lib::accounts::{Accounts, Homes, Provider};
use fluw_lib::settings::{AllOut, Settings, SwitchAt};

struct Rig {
    accounts: Arc<Accounts>,
    home: PathBuf,
    settings: Arc<Mutex<Settings>>,
}

fn rig(env: &Env) -> Rig {
    let home = env._dir.path().join("home");
    std::fs::create_dir_all(home.join(".claude")).unwrap();
    std::fs::create_dir_all(home.join(".codex")).unwrap();
    let homes = Homes::new(home.clone(), home.join(".codex"));
    let accounts = Arc::new(Accounts::new(env._dir.path().join("accounts-data"), homes));
    let settings = Arc::new(Mutex::new(Settings { when_all_out: AllOut::Free, ..Settings::default() }));
    let source = settings.clone();
    env.runtime.attach_accounts(accounts.clone(), Arc::new(move || source.lock().unwrap().clone()));
    Rig { accounts, home, settings }
}

impl Rig {
    fn sign_in(&self, id: &str) {
        let account = self.accounts.account(id).unwrap();
        let dir = self.accounts.config_dir(id).unwrap();
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(if account.provider == Provider::Claude { ".credentials.json" } else { "auth.json" }), "x").unwrap();
    }

    fn second(&self, provider: Provider) -> String {
        let id = self.accounts.add(provider, "Studio").unwrap();
        self.sign_in(&id);
        id
    }

    fn dir(&self, id: &str) -> PathBuf {
        self.accounts.config_dir(id).unwrap()
    }

    fn read_five_hour(&self, id: &str, percent: &'static str) {
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("tests").join("fixtures").join("fake-claude").join("fake-claude.mjs");
        let read = self
            .accounts
            .refresh_with(id, true, move |_, _| {
                let mut cmd = std::process::Command::new("node");
                cmd.arg(&fixture).env("FAKE_FIVE", percent);
                Ok(cmd)
            })
            .unwrap();
        read.join().unwrap();
    }

    fn set(&self, change: impl FnOnce(&mut Settings)) {
        change(&mut self.settings.lock().unwrap());
    }
}

fn session_file(dir: &Path, project: &str, session: &str) -> PathBuf {
    dir.join("projects").join(fluw_lib::agent::launch::project_slug(project)).join(format!("{session}.jsonl"))
}

fn put_session(dir: &Path, project: &str, session: &str) {
    let file = session_file(dir, project, session);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, "{\"kept\":true}\n").unwrap();
}

impl Env {
    fn fake_env(&self) -> Value {
        let path = self.chats.dir(&self.project, &self.id).unwrap().join("tmp").join("fake-env.json");
        wait("fake-env.json", || path.is_file());
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    fn accounts_notes(&self) -> Vec<Value> {
        self.transcript().into_iter().filter(|l| l["type"] == "fluw_account").collect()
    }

    fn echoes(&self) -> Vec<String> {
        said(self)
    }
}

fn claude_chat() -> (Env, Rig, String) {
    let env = setup();
    let rig = rig(&env);
    rig.sign_in("claude");
    let second = rig.second(Provider::Claude);
    env.send("hello");
    env.wait_status("idle");
    assert_eq!(env.meta().account.as_deref(), Some("claude"));
    put_session(&rig.dir("claude"), &env.project, "s-1");
    (env, rig, second)
}

#[test]
fn a_limit_in_the_middle_of_a_turn_moves_to_the_next_account_and_resends_the_message() {
    let (env, rig, second) = claude_chat();
    env.send("FAKE-LIMIT:primary");
    wait("the resent message", || env.echoes().iter().any(|t| t == "echo: Continue where you stopped: FAKE-LIMIT:primary"));
    env.wait_status("idle");
    assert_eq!(env.meta().account.as_deref(), Some(second.as_str()));
    assert!(session_file(&rig.dir(&second), &env.project, "s-1").is_file());
    let notes = env.accounts_notes();
    assert_eq!(notes.len(), 1);
    assert_eq!((notes[0]["kind"].as_str(), notes[0]["from"].as_str(), notes[0]["to"].as_str(), notes[0]["hit"].as_bool()), (Some("switched"), Some("Personal"), Some("Studio"), Some(true)));
    assert!(notes[0]["resetsAt"].as_i64().unwrap() > 1_000_000_000);
    let vars = env.fake_env();
    assert_eq!(vars["CLAUDE_CONFIG_DIR"].as_str().map(PathBuf::from), Some(rig.dir(&second)));
    let args = env.args_file();
    let args: Vec<&str> = args["args"].as_array().unwrap().iter().map(|a| a.as_str().unwrap()).collect();
    assert_eq!(args[args.iter().position(|a| *a == "--resume").unwrap() + 1], "s-1");
    assert!(!env.has("fluw_exit") && !env.has("fluw_error"));
    assert_eq!(env.transcript().iter().filter(|l| l["type"] == "result" && l["is_error"] == true).count(), 0);
    assert!(rig.accounts.account("claude").unwrap().limited_until.is_some());
    assert_eq!(env.transcript().iter().filter(|l| l["type"] == "fluw_user").count(), 2);
}

#[test]
fn passing_the_switch_threshold_moves_the_next_message_to_the_next_account() {
    let (env, rig, second) = claude_chat();
    rig.set(|s| s.switch_at = SwitchAt { five_hour: 90, weekly: 100 });
    let tmp = env.chats.dir(&env.project, &env.id).unwrap().join("tmp");
    std::fs::write(tmp.join("fake-five"), "92").unwrap();
    env.send("one more");
    wait("the usage reading", || rig.accounts.exhaustion("claude", &rig.settings.lock().unwrap()).is_some());
    env.wait_status("idle");
    env.send("two");
    wait("echo on the second account", || env.echoes().iter().any(|t| t == "echo: two"));
    env.wait_status("idle");
    assert_eq!(env.meta().account.as_deref(), Some(second.as_str()));
    let notes = env.accounts_notes();
    assert_eq!((notes[0]["hit"].as_bool(), notes[0]["weekly"].as_bool(), notes[0]["percent"].as_f64()), (Some(false), Some(false), Some(92.0)));
    assert_eq!(env.fake_env()["CLAUDE_CONFIG_DIR"].as_str().map(PathBuf::from), Some(rig.dir(&second)));
    assert!(session_file(&rig.dir(&second), &env.project, "s-1").is_file());
}

#[test]
fn the_night_ceiling_moves_the_chat_to_an_account_under_it_before_stopping() {
    let (env, rig, second) = claude_chat();
    rig.read_five_hour("claude", "85");
    rig.read_five_hour(&second, "85");
    env.runtime.route_under(&env.project, &env.id, 80).unwrap();
    assert_eq!(env.meta().account.as_deref(), Some("claude"));
    rig.read_five_hour(&second, "10");
    env.runtime.route_under(&env.project, &env.id, 80).unwrap();
    assert_eq!(env.meta().account.as_deref(), Some(second.as_str()));
    assert!(session_file(&rig.dir(&second), &env.project, "s-1").is_file());
    assert!(!env.accounts_notes().iter().any(|n| n["kind"] == "allOut"));
}

#[test]
fn every_account_at_its_limit_continues_on_free_models_and_comes_back_when_one_resets() {
    let (env, rig, second) = claude_chat();
    attach_free(&env, Some(("http://127.0.0.1:4777", "freellmapi-topsecret")), true);
    env.send("FAKE-LIMIT:*");
    wait("the free reply", || env.echoes().iter().any(|t| t == "echo: Continue where you stopped: FAKE-LIMIT:*"));
    env.wait_status("idle");
    let meta = env.meta();
    assert_eq!((meta.operator.as_str(), meta.fallback, meta.account.as_deref()), ("free", true, Some(second.as_str())));
    let kinds: Vec<String> = env.accounts_notes().iter().map(|n| n["kind"].as_str().unwrap().to_string()).collect();
    assert_eq!(kinds, ["switched", "allOut"]);
    let out = &env.accounts_notes()[1];
    assert_eq!((out["provider"].as_str(), out["free"].as_bool()), (Some("Claude Code"), Some(true)));
    assert!(out["resetsAt"].as_i64().unwrap() > 1_000_000_000);
    assert_eq!(env.fake_env()["ANTHROPIC_BASE_URL"], "http://127.0.0.1:4777");
    assert!(session_file(&env._dir.path().join("free-config"), &env.project, "s-1").is_file());
    let everything = serde_json::to_string(&env.transcript()).unwrap();
    assert!(!everything.contains("topsecret"));

    env.send("still out");
    env.wait_status("idle");
    assert_eq!(env.meta().operator, "free");
    assert_eq!(env.accounts_notes().len(), 2);

    rig.accounts.mark_limited("claude", 1);
    rig.read_five_hour("claude", "10");
    env.send("again");
    wait("the paid reply", || env.echoes().iter().any(|t| t == "echo: again") && env.meta().operator == "claude");
    env.wait_status("idle");
    let meta = env.meta();
    assert_eq!((meta.operator.as_str(), meta.fallback, meta.account.as_deref()), ("claude", false, Some("claude")));
    let back = env.accounts_notes().pop().unwrap();
    assert_eq!((back["kind"].as_str(), back["to"].as_str()), (Some("back"), Some("Personal")));
    assert!(session_file(&rig.home.join(".claude"), &env.project, "s-1").is_file());
    assert!(env.fake_env().get("ANTHROPIC_BASE_URL").is_none());
}

#[test]
fn waiting_for_the_reset_stops_the_turn_with_a_notice_instead_of_using_free_models() {
    let (env, rig, _second) = claude_chat();
    rig.set(|s| s.when_all_out = AllOut::Wait);
    attach_free(&env, Some(("http://127.0.0.1:4777", "k")), true);
    env.send("FAKE-LIMIT:*");
    wait("the exit", || env.has("fluw_exit"));
    env.wait_status("idle");
    let out = env.accounts_notes().pop().unwrap();
    assert_eq!((out["kind"].as_str(), out["free"].as_bool()), (Some("allOut"), Some(false)));
    assert_eq!(env.meta().operator, "claude");
    let error = env.runtime.send(&env.project, &env.id, "next", &[]).unwrap_err();
    assert_eq!(error, "Every Claude Code account is at its limit");
    assert!(env.runtime.send(&env.project, &env.id, "and again", &[]).is_err());
    let told = env.accounts_notes().iter().filter(|n| n["kind"] == "allOut").count();
    assert_eq!(told, 1);
}

#[test]
fn an_invalid_attachment_is_refused_before_any_account_switch() {
    let (env, rig, _second) = claude_chat();
    rig.set(|s| s.switch_at = SwitchAt { five_hour: 90, weekly: 100 });
    rig.read_five_hour("claude", "95");
    let refused = env.runtime.send(&env.project, &env.id, "x", &["C:/elsewhere/nope.txt".to_string()]);
    assert!(refused.is_err());
    assert_eq!(env.meta().account.as_deref(), Some("claude"));
    assert!(env.accounts_notes().is_empty());
}

#[test]
fn free_models_are_skipped_when_the_service_is_not_ready() {
    let (env, _rig, _second) = claude_chat();
    attach_free(&env, None, false);
    env.send("FAKE-LIMIT:*");
    wait("the exit", || env.has("fluw_exit"));
    env.wait_status("idle");
    assert_eq!(env.meta().operator, "claude");
    assert_eq!(env.accounts_notes().pop().unwrap()["free"], false);
}

fn codex_chat() -> (Env, Rig, String) {
    let env = codex_env();
    let rig = rig(&env);
    rig.sign_in("codex");
    let second = rig.second(Provider::Codex);
    env.send("hi");
    env.wait_status("idle");
    assert_eq!((env.meta().account.as_deref(), env.meta().session_id.as_deref()), (Some("codex"), Some("thread-falso")));
    (env, rig, second)
}

fn put_rollout(home: &Path, body: &str) {
    let day = home.join("sessions").join("2026").join("12").join("17");
    std::fs::create_dir_all(&day).unwrap();
    std::fs::write(day.join("rollout-2026-12-17T10-00-00-thread-falso.jsonl"), body).unwrap();
}

#[test]
fn a_codex_limit_copies_the_rollout_and_resumes_the_same_thread() {
    let (env, rig, second) = codex_chat();
    put_rollout(&rig.home.join(".codex"), "one\n");
    env.send("FAKE-LIMIT:primary");
    wait("the resent message", || said(&env).iter().any(|t| t == "Entrada: text:Continue where you stopped: FAKE-LIMIT:primary"));
    env.wait_status("idle");
    assert_eq!(env.meta().account.as_deref(), Some(second.as_str()));
    let copied = rig.dir(&second).join("sessions").join("2026").join("12").join("17").join("rollout-2026-12-17T10-00-00-thread-falso.jsonl");
    assert_eq!(std::fs::read_to_string(copied).unwrap(), "one\n");
    let note = env.accounts_notes().pop().unwrap();
    assert_eq!((note["kind"].as_str(), note["from"].as_str(), note["to"].as_str(), note["hit"].as_bool()), (Some("switched"), Some("Personal"), Some("Studio"), Some(true)));
    assert_eq!(env.meta().session_id.as_deref(), Some("thread-falso"));
    assert!(!env.has("fluw_exit") && !env.has("fluw_error"));
}

#[test]
fn a_codex_resume_that_fails_starts_a_new_thread_with_the_summary() {
    let (env, rig, second) = codex_chat();
    put_rollout(&rig.home.join(".codex"), "CORRUPT\n");
    env.send("FAKE-LIMIT:primary");
    wait("the summary reply", || said(&env).iter().any(|t| t.starts_with("Entrada: text:Continuing from Personal.")));
    env.wait_status("idle");
    let reply = said(&env).pop().unwrap();
    assert!(reply.contains("User: hi") && reply.ends_with("New message:\n\nContinue where you stopped: FAKE-LIMIT:primary"), "{reply}");
    assert_eq!(env.meta().account.as_deref(), Some(second.as_str()));
    assert!(!env.has("fluw_error"));
}

#[test]
fn a_codex_session_that_cannot_be_copied_goes_by_the_summary_alone() {
    let (env, _rig, second) = codex_chat();
    env.send("FAKE-LIMIT:primary");
    wait("the summary reply", || said(&env).iter().any(|t| t.starts_with("Entrada: text:Continuing from Personal.")));
    env.wait_status("idle");
    let reply = said(&env).pop().unwrap();
    assert!(reply.ends_with("New message:\n\nContinue where you stopped: FAKE-LIMIT:primary"), "{reply}");
    assert_eq!(env.meta().account.as_deref(), Some(second.as_str()));
    assert!(!env.has("fluw_error"));
}

#[test]
fn a_codex_chat_back_from_free_models_never_keeps_lead_on() {
    let (env, rig, _second) = codex_chat();
    attach_free(&env, Some(("http://127.0.0.1:4777", "k")), true);
    env.send("FAKE-LIMIT:*");
    wait("the free fallback", || env.meta().operator == "free");
    env.wait_status("idle");
    assert!(env.runtime.set(&env.project, &env.id, "lead", &json!(true)).unwrap().lead);
    env.wait_status("idle");
    rig.accounts.mark_limited("codex", 1);
    let reset = json!({"method": "account/rateLimits/updated", "params": {"rateLimits": {"primary": {"usedPercent": 10, "windowDurationMins": 300, "resetsAt": 1}, "rateLimitReachedType": null}}});
    fluw_lib::accounts::usage::observe(&rig.accounts, "codex", &reset);
    env.send("again");
    wait("back on codex", || env.meta().operator == "codex");
    env.wait_status("idle");
    assert!(!env.meta().lead);
}

#[test]
fn a_second_all_out_in_wait_mode_is_announced_again_on_a_new_turn() {
    let env = setup();
    let rig = rig(&env);
    rig.sign_in("claude");
    rig.set(|s| s.when_all_out = AllOut::Wait);
    env.send("hello");
    env.wait_status("idle");
    env.send("FAKE-LIMIT:*");
    wait("the first notice", || env.accounts_notes().iter().any(|n| n["kind"] == "allOut"));
    env.wait_status("idle");
    rig.accounts.mark_limited("claude", 1);
    rig.read_five_hour("claude", "10");
    env.send("FAKE-LIMIT:*");
    wait("the second notice", || env.accounts_notes().iter().filter(|n| n["kind"] == "allOut").count() == 2);
    env.wait_status("idle");
}

#[test]
fn a_fallback_chat_keeps_its_session_when_the_operator_is_set_to_its_own_provider() {
    let (env, _rig, _second) = claude_chat();
    attach_free(&env, Some(("http://127.0.0.1:4777", "k")), true);
    env.send("FAKE-LIMIT:*");
    wait("the free reply", || env.echoes().iter().any(|t| t == "echo: Continue where you stopped: FAKE-LIMIT:*"));
    env.wait_status("idle");
    let before = env.meta();
    assert_eq!((before.operator.as_str(), before.fallback), ("free", true));
    let operators = env.count("fluw_operator");
    let after = env.runtime.set_operator(&env.project, &env.id, "claude", Some("sonnet".into()), Some("high".into())).unwrap();
    assert_eq!((after.operator.as_str(), after.fallback, after.session_id.clone(), after.account.clone()), ("free", true, before.session_id.clone(), before.account.clone()));
    assert_eq!((after.model.as_str(), after.effort.as_str()), ("sonnet", "high"));
    assert_eq!(env.count("fluw_operator"), operators);
    let picked_free = env.runtime.set_operator(&env.project, &env.id, "free", Some("m".into()), None).unwrap();
    assert!(picked_free.fallback);
    let refused = env.runtime.set(&env.project, &env.id, "model", &json!("glm-5.3-flash")).unwrap_err();
    assert!(refused.contains("fixed"));
    assert_eq!(env.meta().model, picked_free.model);
}

#[test]
fn a_free_chat_restarts_its_process_when_the_router_moves_to_another_port() {
    let env = setup();
    attach_free(&env, Some(("http://127.0.0.1:4777", "k")), true);
    env.runtime.set_operator(&env.project, &env.id, "free", None, None).unwrap();
    env.send("one");
    env.wait_status("idle");
    assert_eq!(env.fake_env()["ANTHROPIC_BASE_URL"], "http://127.0.0.1:4777");
    attach_free(&env, Some(("http://127.0.0.1:4888", "k")), true);
    env.send("two");
    wait("the new url", || env.fake_env()["ANTHROPIC_BASE_URL"] == "http://127.0.0.1:4888");
    env.wait_status("idle");
    assert_eq!(env.echoes().iter().filter(|t| t.as_str() == "echo: two").count(), 1);
}

#[test]
fn a_chat_restarts_its_process_when_its_account_changes_under_it() {
    let (env, rig, second) = claude_chat();
    env.send("same");
    env.wait_status("idle");
    let mut meta = env.meta();
    meta.account = Some(second.clone());
    env.chats.save(&env.project, &meta).unwrap();
    env.send("moved");
    env.wait_status("idle");
    wait("the second account process", || env.fake_env()["CLAUDE_CONFIG_DIR"].as_str().map(PathBuf::from) == Some(rig.dir(&second)));
}

#[test]
fn a_free_chat_does_not_overwrite_the_model_catalog_of_paid_chats() {
    let env = setup();
    attach_free(&env, Some(("http://127.0.0.1:4777", "k")), true);
    env.runtime.set_operator(&env.project, &env.id, "free", None, None).unwrap();
    env.send("hello");
    env.wait_status("idle");
    wait("the init reply", || env.has("system") || env.has("result"));
    assert_eq!(env.runtime.catalog(&env.project)["models"], json!([]));
    assert!(env.recorder.catalogs.lock().unwrap().iter().all(|c| c.get("models").is_none()));
    env.runtime.set_operator(&env.project, &env.id, "claude", None, None).unwrap();
    env.send("hi");
    wait("paid models", || env.runtime.catalog(&env.project)["models"].as_array().is_some_and(|m| !m.is_empty()));
}

#[test]
fn a_limit_reported_after_the_turn_finished_switches_the_account_without_resending() {
    let (env, _rig, second) = claude_chat();
    env.send("LATE-LIMIT");
    wait("the account switch", || env.meta().account.as_deref() == Some(second.as_str()));
    env.wait_status("idle");
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(env.count("fluw_user"), 2);
    assert!(env.echoes().iter().all(|t| !t.contains("Continue where you stopped")));
    assert!(!env.has("fluw_error"));
}

fn arg_list(args: &Value) -> Vec<String> {
    args["args"].as_array().unwrap().iter().map(|a| a.as_str().unwrap().to_string()).collect()
}

#[test]
fn lead_turns_on_plan_mode_and_restarts_the_process_with_the_lead_prompt() {
    let env = setup();
    env.send("one");
    env.wait_status("idle");
    let first = env.args_file();
    assert!(!arg_list(&first).contains(&"--append-system-prompt-file".to_string()));
    let meta = env.runtime.set(&env.project, &env.id, "lead", &json!(true)).unwrap();
    assert!(meta.lead);
    assert_eq!(meta.mode, "plan");
    env.send("two");
    wait("the lead process", || env.args_file()["pid"] != first["pid"]);
    env.wait_status("idle");
    let args = arg_list(&env.args_file());
    let at = args.iter().position(|a| a == "--append-system-prompt-file").unwrap();
    assert_eq!(std::fs::read_to_string(&args[at + 1]).unwrap(), fluw_lib::agent::claude::LEAD_PROMPT);
    let resume = args.iter().position(|a| a == "--resume").unwrap();
    assert_eq!(args[resume + 1], "s-1");
    let mode = args.iter().position(|a| a == "--permission-mode").unwrap();
    assert_eq!(args[mode + 1], "plan");

    let off = env.runtime.set(&env.project, &env.id, "lead", &json!(false)).unwrap();
    assert_eq!((off.lead, off.mode.as_str()), (false, "plan"));
    let lead_pid = env.args_file()["pid"].clone();
    env.send("three");
    wait("the plain process", || env.args_file()["pid"] != lead_pid);
    assert!(!arg_list(&env.args_file()).contains(&"--append-system-prompt-file".to_string()));
}

#[test]
fn lead_set_during_a_turn_waits_for_the_turn_to_end() {
    let env = setup();
    env.send("slow");
    env.wait_status("running");
    let pid = env.args_file()["pid"].clone();
    env.runtime.set(&env.project, &env.id, "lead", &json!(true)).unwrap();
    env.runtime.stop(&env.project, &env.id).unwrap();
    env.wait_status("idle");
    wait("the deferred mode", || env.transcript().iter().any(|l| l["type"] == "fluw_setting" && l["what"] == "mode"));
    assert!(!env.transcript().iter().any(|l| l["type"] == "fluw_setting" && l["what"] != "mode"));
    assert_eq!(env.args_file()["pid"], pid);
    env.send("next");
    wait("the lead process", || env.args_file()["pid"] != pid);
    assert!(arg_list(&env.args_file()).contains(&"--append-system-prompt-file".to_string()));
}

#[test]
fn switching_to_codex_turns_lead_off_and_codex_refuses_it() {
    let env = setup();
    env.runtime.set(&env.project, &env.id, "lead", &json!(true)).unwrap();
    let meta = env.runtime.set_operator(&env.project, &env.id, "codex", None, None).unwrap();
    assert!(!meta.lead);
    assert!(env.runtime.set(&env.project, &env.id, "lead", &json!(true)).is_err());
    assert!(env.runtime.set(&env.project, &env.id, "lead", &json!("yes")).is_err());
}

#[test]
fn turning_a_server_off_relaunches_an_idle_chat_with_the_deny_rule() {
    let env = setup();
    env.send("um");
    wait("first result", || env.has("result"));
    env.wait_status("idle");
    let first = env.args_file()["pid"].clone();
    let off = fluw_lib::agent::launch::mcp_off_file(env._dir.path(), &env.project);
    std::fs::create_dir_all(off.parent().unwrap()).unwrap();
    std::fs::write(&off, r#"["painter"]"#).unwrap();
    env.send("dois");
    wait("second result", || env.count("result") == 2);
    assert_ne!(env.args_file()["pid"], first);
    let dir = env.chats.dir(&env.project, &env.id).unwrap();
    let settings: Value = serde_json::from_slice(&std::fs::read(dir.join("settings.json")).unwrap()).unwrap();
    assert_eq!(settings["permissions"]["deny"], json!(["mcp__painter"]));
}
