use super::runtime::write_atomic;
use super::{claude, codex, placelock};
use crate::chats::ChatMeta;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

const HANDOFF_EXCHANGES: usize = 20;
// AVISO: must stay above the 40 min answer wait plus the 10 min upload limit in tools, or the agent times out before Fluw answers
pub(crate) const TOOL_TIMEOUT_MS: &str = "3060000";
const HANDOFF_CHARS: usize = 30_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protocol {
    Claude,
    Codex,
}

#[derive(Clone)]
pub struct Launch {
    pub exe: PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub protocol: Protocol,
}

impl std::fmt::Debug for Launch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let names: Vec<&str> = self.env.iter().map(|(k, _)| k.as_str()).collect();
        f.debug_struct("Launch").field("exe", &self.exe).field("args", &self.args).field("env", &names).field("protocol", &self.protocol).finish()
    }
}

pub struct FreeCtx {
    pub endpoint: Option<(String, String)>,
    pub has_key: bool,
    pub config_dir: PathBuf,
}

pub struct LaunchCtx {
    pub project: PathBuf,
    pub dir: PathBuf,
    pub fluw_exe: PathBuf,
    pub account_dir: Option<PathBuf>,
    pub free: Option<FreeCtx>,
    pub mcp_off: Vec<String>,
    pub tools: Option<crate::tools::Endpoint>,
}

pub const FREE_NOT_RUNNING: &str = "Free models aren't running. Open Settings \u{2192} Free models";
pub const FREE_NO_KEY: &str = "Add a free model key in Settings \u{2192} Free models";

pub fn free_error(text: &str) -> bool {
    text == FREE_NOT_RUNNING || text == FREE_NO_KEY
}

pub const FREE_AUTO: &str = "auto";

pub fn free_model(meta: &ChatMeta) -> Option<&str> {
    Some(meta.model.trim()).filter(|m| !m.is_empty() && !meta.fallback)
}

fn claude_like(model: &str) -> bool {
    let m = model.to_ascii_lowercase();
    m.starts_with("claude") || ["default", "opus", "sonnet", "haiku", "opusplan"].iter().any(|a| m == *a || m.starts_with(&format!("{a}[")))
}

pub fn fit(operator: &str, model: &str, effort: &str, listed: Option<&[String]>) -> (String, String) {
    if operator == "free" {
        return (model.to_string(), String::new());
    }
    let fits = model.is_empty() || listed.is_some() || claude_like(model) == (operator == "claude");
    let model = if fits { model } else { "" };
    let effort = match listed {
        Some(efforts) if fits && !efforts.iter().any(|e| e == effort) => "",
        _ => effort,
    };
    (model.to_string(), effort.to_string())
}

pub fn flags_of(meta: &ChatMeta) -> (&str, bool) {
    if meta.operator == "free" { ("", false) } else { (meta.effort.as_str(), meta.ultracode) }
}

pub fn free_env(url: &str, key: &str, model: &str) -> Vec<(String, String)> {
    [
        ("ANTHROPIC_BASE_URL", url),
        ("ANTHROPIC_AUTH_TOKEN", key),
        ("ANTHROPIC_MODEL", model),
        ("CLAUDE_CODE_ENABLE_GATEWAY_MODEL_DISCOVERY", "1"),
        ("CLAUDE_CODE_AUTO_MODE_SERVER", "0"),
    ]
    .iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect()
}

fn claude_launch(meta: &ChatMeta, ctx: &LaunchCtx, mut env: Vec<(String, String)>, model: &str) -> Result<Launch, String> {
    let attachments = ctx.dir.join("anexos");
    fs::create_dir_all(&attachments).map_err(|e| e.to_string())?;
    let settings = ctx.dir.join("settings.json");
    let hooks = placelock::hooks(&ctx.fluw_exe, &ctx.project, &ctx.dir);
    let (effort, ultracode) = flags_of(meta);
    let mut wanted = claude::launch_settings(effort, ultracode, Some(hooks), &switchable(&ctx.mcp_off));
    let allow = format!("mcp__{}", crate::tools::NAME);
    match wanted["permissions"]["allow"].as_array_mut() {
        Some(list) => list.push(allow.into()),
        None => wanted["permissions"]["allow"] = serde_json::json!([allow]),
    }
    let body = serde_json::to_vec(&wanted).map_err(|e| e.to_string())?;
    write_atomic(&settings, &body).map_err(|e| e.to_string())?;
    let config = ctx.dir.join(crate::tools::CONFIG_FILE);
    write_atomic(&config, fluw_config(&ctx.fluw_exe, &ctx.dir).to_string().as_bytes()).map_err(|e| e.to_string())?;
    let lead = ctx.dir.join("lead.md");
    if meta.lead {
        write_atomic(&lead, claude::LEAD_PROMPT.as_bytes()).map_err(|e| e.to_string())?;
    }
    env.push(("MCP_TOOL_TIMEOUT".into(), TOOL_TIMEOUT_MS.into()));
    if let (Some(dir), false) = (&ctx.account_dir, env.iter().any(|(k, _)| k == "CLAUDE_CONFIG_DIR")) {
        env.push(("CLAUDE_CONFIG_DIR".into(), dir.to_string_lossy().into_owned()));
    }
    let mut args = claude::args(model, &meta.mode, meta.session_id.as_deref(), &settings, &[attachments], meta.lead.then_some(lead.as_path()));
    args.extend(["--mcp-config".to_string(), config.to_string_lossy().into_owned()]);
    Ok(Launch { exe: claude::locate()?, args, env, protocol: Protocol::Claude })
}

fn switchable(off: &[String]) -> Vec<String> {
    off.iter().filter(|n| !n.eq_ignore_ascii_case(crate::tools::NAME)).cloned().collect()
}

fn slash(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

pub fn fluw_config(exe: &Path, dir: &Path) -> Value {
    serde_json::json!({"mcpServers": {crate::tools::NAME: {"type": "stdio", "command": slash(exe), "args": ["--fluw-mcp", slash(dir)]}}})
}

pub fn codex_fluw(exe: &Path, dir: &Path) -> Vec<String> {
    let quote = |s: String| Value::String(s).to_string();
    [
        format!("mcp_servers.{}.command={}", crate::tools::NAME, quote(slash(exe))),
        format!("mcp_servers.{}.args=[\"--fluw-mcp\",{}]", crate::tools::NAME, quote(slash(dir))),
        format!("mcp_servers.{}.tool_timeout_sec=3060", crate::tools::NAME),
    ]
    .into_iter()
    .flat_map(|s| ["-c".to_string(), s])
    .collect()
}

pub fn launch(meta: &ChatMeta, ctx: &LaunchCtx) -> Result<Launch, String> {
    let tmp = ctx.dir.join("tmp");
    fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let mut env: Vec<(String, String)> = ["TMP", "TEMP", "TMPDIR"].iter().map(|k| (k.to_string(), tmp.to_string_lossy().into_owned())).collect();
    crate::tools::write_endpoint(&ctx.dir, ctx.tools.as_ref()).map_err(|e| e.to_string())?;
    match meta.operator.as_str() {
        "claude" => claude_launch(meta, ctx, env, &meta.model),
        "free" => {
            let free = ctx.free.as_ref().ok_or(FREE_NOT_RUNNING)?;
            let (url, key) = free.endpoint.as_ref().ok_or(FREE_NOT_RUNNING)?;
            if !free.has_key {
                return Err(FREE_NO_KEY.into());
            }
            let model = free_model(meta);
            env.extend(free_env(url, key, model.unwrap_or(FREE_AUTO)));
            env.push(("CLAUDE_CONFIG_DIR".into(), free.config_dir.to_string_lossy().into_owned()));
            claude_launch(meta, ctx, env, model.unwrap_or(""))
        }
        "codex" => {
            if let Some(dir) = &ctx.account_dir {
                env.push(("CODEX_HOME".into(), dir.to_string_lossy().into_owned()));
            }
            let config = ctx.account_dir.clone().or_else(|| crate::accounts::Homes::detect().ok().map(|h| h.codex)).map(|d| d.join("config.toml"));
            let mut args = vec!["app-server".to_string()];
            args.extend(codex_off(&switchable(&ctx.mcp_off), config.as_deref()));
            args.extend(codex_fluw(&ctx.fluw_exe, &ctx.dir));
            let (hooks, hook_env) = placelock::codex_hooks(&ctx.fluw_exe, &ctx.project, &ctx.dir);
            args.extend(hooks);
            env.extend(hook_env);
            Ok(Launch { exe: codex::locate()?, args, env, protocol: Protocol::Codex })
        }
        other => Err(format!("Unknown operator: {other}")),
    }
}

fn codex_off(off: &[String], config: Option<&Path>) -> Vec<String> {
    let (false, Some(config)) = (off.is_empty(), config) else { return Vec::new() };
    let known = crate::integrations::codex_keys(config);
    let bare = |n: &str| n.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    off.iter()
        .filter(|n| known.contains(n))
        .flat_map(|n| ["-c".to_string(), format!("mcp_servers.{}.enabled=false", if bare(n) { n.clone() } else { format!("{n:?}") })])
        .collect()
}

pub fn mcp_off_file(data: &Path, project: &str) -> PathBuf {
    data.join("projects").join(project_slug(project)).join("mcp-off.json")
}

pub fn disabled_mcp(data: &Path, project: &str) -> Vec<String> {
    fs::read_to_string(mcp_off_file(data, project)).ok().and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()).unwrap_or_default()
}

pub fn project_slug(project: &str) -> String {
    project.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect()
}

pub fn copy_claude_session(from: &Path, to: &Path, project: &str, session: &str) -> Result<(), String> {
    let relative = Path::new("projects").join(project_slug(project)).join(format!("{session}.jsonl"));
    let source = from.join(&relative);
    if !source.is_file() {
        return Err("The earlier session file wasn't found".into());
    }
    let target = to.join(&relative);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::copy(&source, &target).map_err(|e| e.to_string())?;
    let sibling = source.with_extension("");
    if sibling.is_dir() {
        copy_tree(&sibling, &target.with_extension(""))?;
    }
    Ok(())
}

fn copy_tree(from: &Path, to: &Path) -> Result<(), String> {
    fs::create_dir_all(to).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(from).map_err(|e| e.to_string())?.flatten() {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn find_rollout(dir: &Path, thread: &str, depth: usize) -> Option<PathBuf> {
    for entry in fs::read_dir(dir).ok()?.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if depth > 0 {
                if let Some(found) = find_rollout(&path, thread, depth - 1) {
                    return Some(found);
                }
            }
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with("rollout-") && name.contains(thread) && (name.ends_with(".jsonl") || name.ends_with(".zst")) {
            return Some(path);
        }
    }
    None
}

pub fn copy_codex_rollout(from: &Path, to: &Path, thread: &str) -> Result<(), String> {
    let sessions = from.join("sessions");
    let source = find_rollout(&sessions, thread, 3).ok_or("The earlier Codex session file wasn't found")?;
    let target = to.join("sessions").join(source.strip_prefix(&sessions).map_err(|e| e.to_string())?);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::copy(source, target).map(|_| ()).map_err(|e| e.to_string())
}

pub fn operator_label(operator: &str) -> &'static str {
    match operator {
        "codex" => "Codex",
        "free" => "Free models",
        _ => "Claude Code",
    }
}

fn assistant_text(line: &Value) -> String {
    if line["parent_tool_use_id"].is_string() {
        return String::new();
    }
    line["message"]["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|b| b["type"] == "text")
        .filter_map(|b| b["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

fn tail(text: &str, limit: usize) -> String {
    let count = text.chars().count();
    if count <= limit { text.to_string() } else { text.chars().skip(count - limit).collect() }
}

pub fn handoff(transcript: &[Value], from: &str) -> Option<String> {
    handoff_from(transcript, &format!("a {} chat", operator_label(from)))
}

pub fn handoff_from(transcript: &[Value], source: &str) -> Option<String> {
    let mut exchanges: Vec<(String, String)> = Vec::new();
    for line in transcript {
        match line["type"].as_str() {
            Some("fluw_user") => exchanges.push((line["text"].as_str().unwrap_or_default().to_string(), String::new())),
            Some("assistant") => {
                let said = assistant_text(line);
                if let (Some(last), false) = (exchanges.last_mut(), said.is_empty()) {
                    if !last.1.is_empty() {
                        last.1.push_str("\n\n");
                    }
                    last.1.push_str(&said);
                }
            }
            _ => {}
        }
    }
    let rendered: Vec<String> = exchanges
        .iter()
        .rev()
        .take(HANDOFF_EXCHANGES)
        .map(|(user, assistant)| {
            if assistant.is_empty() { format!("User: {user}") } else { format!("User: {user}\n\nAssistant: {assistant}") }
        })
        .collect();
    if rendered.is_empty() {
        return None;
    }
    let mut kept: Vec<String> = Vec::new();
    let mut used = 0;
    for entry in rendered {
        let size = entry.chars().count() + 2;
        if used + size > HANDOFF_CHARS {
            if kept.is_empty() {
                kept.push(tail(&entry, HANDOFF_CHARS));
            }
            break;
        }
        used += size;
        kept.push(entry);
    }
    kept.reverse();
    Some(format!("Continuing from {source}. Earlier messages:\n\n{}\n\nNew message:\n\n", kept.join("\n\n")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::Mutex;

    static ENV: Mutex<()> = Mutex::new(());

    fn meta(operator: &str) -> ChatMeta {
        serde_json::from_value(json!({
            "id": "c-1", "title": "New chat", "created": 1, "sessionId": "s9", "status": "idle",
            "unread": false, "model": "haiku", "activeModel": "", "mode": "plan", "effort": "high",
            "ultracode": false, "operator": operator, "added": 0, "removed": 0, "contextTokens": 0,
            "contextWindow": 0, "costUsd": 0.0, "remoteUrl": null
        }))
        .unwrap()
    }

    fn ctx(dir: &std::path::Path, account: Option<PathBuf>) -> LaunchCtx {
        LaunchCtx { project: dir.join("project"), dir: dir.join("chat"), fluw_exe: PathBuf::from("fluw.exe"), account_dir: account, free: None, mcp_off: Vec::new(), tools: None }
    }

    fn with_fluw(mut args: Vec<String>, c: &LaunchCtx) -> Vec<String> {
        args.extend(["--mcp-config".to_string(), c.dir.join(crate::tools::CONFIG_FILE).to_string_lossy().into_owned()]);
        args
    }

    fn fake(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("fluw-launch-{}-{name}", std::process::id()));
        fs::write(&path, "x").unwrap();
        path
    }

    #[test]
    fn a_model_from_the_other_agent_falls_back_to_the_default() {
        let s = |v: &[&str]| v.iter().map(|e| e.to_string()).collect::<Vec<_>>();
        assert_eq!(fit("codex", "haiku", "high", None), ("".into(), "high".into()));
        assert_eq!(fit("claude", "gpt-5.5", "medium", None), ("".into(), "medium".into()));
        assert_eq!(fit("claude", "sonnet[1m]", "high", None), ("sonnet[1m]".into(), "high".into()));
        assert_eq!(fit("codex", "gpt-5.5", "xhigh", None), ("gpt-5.5".into(), "xhigh".into()));
        assert_eq!(fit("claude", "haiku", "xhigh", Some(&s(&[]))), ("haiku".into(), "".into()));
        assert_eq!(fit("claude", "opus", "max", Some(&s(&["low", "high", "max"]))), ("opus".into(), "max".into()));
        assert_eq!(fit("codex", "gpt-5.5", "max", Some(&s(&["low", "high"]))), ("gpt-5.5".into(), "".into()));
        assert_eq!(fit("free", "glm-5.3-flash", "high", None), ("glm-5.3-flash".into(), "".into()));
    }

    #[test]
    fn free_never_gets_effort_or_ultracode() {
        let mut m = meta("free");
        m.ultracode = true;
        assert_eq!(flags_of(&m), ("", false));
        assert_eq!(flags_of(&meta("claude")), ("high", false));
    }

    #[test]
    fn claude_launch_matches_the_old_spawn() {
        let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let exe = fake("claude");
        unsafe { std::env::set_var("FLUW_CLAUDE", &exe) };
        let c = ctx(dir.path(), None);
        let launch = launch(&meta("claude"), &c).unwrap();
        assert_eq!(launch.protocol, Protocol::Claude);
        assert_eq!(launch.exe, exe);
        let settings = c.dir.join("settings.json");
        assert_eq!(launch.args, with_fluw(claude::args("haiku", "plan", Some("s9"), &settings, &[c.dir.join("anexos")], None), &c));
        let tmp = c.dir.join("tmp").to_string_lossy().into_owned();
        let mut env = ["TMP", "TEMP", "TMPDIR"].map(|k| (k.to_string(), tmp.clone())).to_vec();
        env.push(("MCP_TOOL_TIMEOUT".into(), TOOL_TIMEOUT_MS.into()));
        assert_eq!(launch.env, env);
        let written: Value = serde_json::from_str(&fs::read_to_string(&settings).unwrap()).unwrap();
        assert_eq!(written["effortLevel"], "high");
        assert!(written["hooks"].is_object());

        let mut lead = meta("claude");
        lead.lead = true;
        let led = super::launch(&lead, &c).unwrap();
        assert_eq!(led.args, with_fluw(claude::args("haiku", "plan", Some("s9"), &settings, &[c.dir.join("anexos")], Some(&c.dir.join("lead.md"))), &c));
        assert_eq!(fs::read_to_string(c.dir.join("lead.md")).unwrap(), claude::LEAD_PROMPT);

        let account = ctx(dir.path(), Some(PathBuf::from("D:/acc/1")));
        let with_account = super::launch(&meta("claude"), &account).unwrap();
        assert!(with_account.env.contains(&("CLAUDE_CONFIG_DIR".to_string(), "D:/acc/1".to_string())));
    }

    #[test]
    fn codex_launch_runs_the_app_server() {
        let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let exe = fake("codex");
        unsafe { std::env::set_var("FLUW_CODEX", &exe) };
        let c = ctx(dir.path(), None);
        let launch = launch(&meta("codex"), &c).unwrap();
        let mut expected = vec!["app-server".to_string()];
        expected.extend(codex_fluw(&c.fluw_exe, &c.dir));
        expected.extend(placelock::codex_hooks(&c.fluw_exe, &c.project, &c.dir).0);
        assert_eq!((launch.protocol, launch.exe, launch.args), (Protocol::Codex, exe, expected));
        assert!(launch.env.iter().all(|(k, _)| k != "CODEX_HOME"));
        let account = super::launch(&meta("codex"), &ctx(dir.path(), Some(PathBuf::from("D:/acc/2")))).unwrap();
        assert!(account.env.contains(&("CODEX_HOME".to_string(), "D:/acc/2".to_string())));
        assert!(super::launch(&meta("gemini"), &ctx(dir.path(), None)).unwrap_err().contains("Unknown operator"));
    }

    #[test]
    fn edge_codex_launch_carries_the_place_lock() {
        let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        unsafe { std::env::set_var("FLUW_CODEX", fake("codex-lock")) };
        let codex = launch(&meta("codex"), &ctx(dir.path(), None)).unwrap();
        assert!(codex.args.iter().any(|a| a.contains("place-lock")), "{:?}", codex.args);
        let project = slash(&dir.path().join("project"));
        assert!(codex.env.contains(&(placelock::ROOT_VAR.to_string(), project)));
    }

    #[test]
    fn turned_off_servers_reach_claude_deny_and_codex_config_flags() {
        let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        unsafe { std::env::set_var("FLUW_CLAUDE", fake("claude-off")) };
        unsafe { std::env::set_var("FLUW_CODEX", fake("codex-off")) };
        let data = dir.path().join("data");
        let project = "D:/Games/My Game";
        assert!(disabled_mcp(&data, project).is_empty());
        let file = mcp_off_file(&data, project);
        assert_eq!(file, data.join("projects").join("D--Games-My-Game").join("mcp-off.json"));
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, r#"["painter","only-claude","odd.name","fluw"]"#).unwrap();
        let off = disabled_mcp(&data, project);
        assert_eq!(off, ["painter", "only-claude", "odd.name", "fluw"]);

        let mut c = ctx(dir.path(), None);
        c.mcp_off = off.clone();
        launch(&meta("claude"), &c).unwrap();
        let written: Value = serde_json::from_str(&fs::read_to_string(c.dir.join("settings.json")).unwrap()).unwrap();
        assert_eq!(written["permissions"]["deny"], json!(["mcp__painter", "mcp__only-claude", "mcp__odd_name"]));

        let home = dir.path().join("codex-home");
        fs::create_dir_all(&home).unwrap();
        fs::write(home.join("config.toml"), "[mcp_servers.painter]\ncommand = \"p\"\n\n[mcp_servers.\"odd.name\"]\ncommand = \"o\"\n").unwrap();
        let mut c = ctx(dir.path(), Some(home));
        c.mcp_off = off;
        let codex = launch(&meta("codex"), &c).unwrap();
        assert_eq!(codex.args[..5], ["app-server", "-c", "mcp_servers.painter.enabled=false", "-c", "mcp_servers.\"odd.name\".enabled=false"]);
        assert_eq!(codex.args[5..11], codex_fluw(&c.fluw_exe, &c.dir));
    }

    fn free_ctx(dir: &std::path::Path, endpoint: Option<(&str, &str)>, has_key: bool) -> LaunchCtx {
        let mut c = ctx(dir, None);
        c.free = Some(FreeCtx { endpoint: endpoint.map(|(u, k)| (u.to_string(), k.to_string())), has_key, config_dir: dir.join("cfg") });
        c
    }

    #[test]
    fn free_launch_is_claude_code_pointed_at_the_router() {
        let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let exe = fake("claude-free");
        unsafe { std::env::set_var("FLUW_CLAUDE", &exe) };
        let c = free_ctx(dir.path(), Some(("http://127.0.0.1:4100", "freellmapi-secret")), true);
        let mut auto = meta("free");
        auto.model = String::new();
        let launch = launch(&auto, &c).unwrap();
        assert_eq!(launch.protocol, Protocol::Claude);
        let get = |k: &str| launch.env.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
        assert_eq!(get("ANTHROPIC_BASE_URL"), Some("http://127.0.0.1:4100"));
        assert_eq!(get("ANTHROPIC_AUTH_TOKEN"), Some("freellmapi-secret"));
        assert_eq!(get("ANTHROPIC_MODEL"), Some("auto"));
        assert_eq!(get("CLAUDE_CODE_ENABLE_GATEWAY_MODEL_DISCOVERY"), Some("1"));
        assert_eq!(get("CLAUDE_CODE_AUTO_MODE_SERVER"), Some("0"));
        assert_eq!(get("MCP_TOOL_TIMEOUT"), Some("3060000"));
        assert_eq!(get("CLAUDE_CONFIG_DIR"), Some(dir.path().join("cfg").to_string_lossy().as_ref()));
        assert!(!launch.args.contains(&"--model".to_string()));
        assert!(!launch.args.iter().any(|a| a.contains("freellmapi-secret")));
        let written = fs::read_to_string(c.dir.join("settings.json")).unwrap();
        assert!(!written.contains("freellmapi-secret"));
    }

    #[test]
    fn a_chosen_free_model_is_pinned_and_a_fallback_chat_stays_on_auto() {
        let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let exe = fake("claude-free-model");
        unsafe { std::env::set_var("FLUW_CLAUDE", &exe) };
        let c = free_ctx(dir.path(), Some(("http://127.0.0.1:4100", "k")), true);
        let mut pinned = meta("free");
        pinned.model = " glm-5.3-flash ".into();
        let launch = launch(&pinned, &c).unwrap();
        assert!(launch.env.contains(&("ANTHROPIC_MODEL".to_string(), "glm-5.3-flash".to_string())));
        assert_eq!(launch.args, with_fluw(claude::args("glm-5.3-flash", "plan", Some("s9"), &c.dir.join("settings.json"), &[c.dir.join("anexos")], None), &c));
        assert_eq!(free_model(&pinned), Some("glm-5.3-flash"));

        let mut fallback = meta("free");
        fallback.model = "opus".into();
        fallback.fallback = true;
        let launch = super::launch(&fallback, &c).unwrap();
        assert!(launch.env.contains(&("ANTHROPIC_MODEL".to_string(), FREE_AUTO.to_string())));
        assert!(!launch.args.contains(&"--model".to_string()));
        assert_eq!(free_model(&fallback), None);
    }

    #[test]
    fn free_launch_explains_a_stopped_service_and_a_missing_key() {
        let dir = tempfile::tempdir().unwrap();
        let stopped = launch(&meta("free"), &free_ctx(dir.path(), None, false)).unwrap_err();
        assert_eq!(stopped, "Free models aren't running. Open Settings \u{2192} Free models");
        let none = launch(&meta("free"), &ctx(dir.path(), None)).unwrap_err();
        assert_eq!(none, stopped);
        let keyless = launch(&meta("free"), &free_ctx(dir.path(), Some(("http://127.0.0.1:1", "k")), false)).unwrap_err();
        assert_eq!(keyless, "Add a free model key in Settings \u{2192} Free models");
        assert!(free_error(&stopped) && free_error(&keyless) && !free_error("other"));
    }

    #[test]
    fn claude_and_codex_never_get_the_router_variables() {
        let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let exe = fake("claude-plain");
        unsafe { std::env::set_var("FLUW_CLAUDE", &exe) };
        let c = free_ctx(dir.path(), Some(("http://127.0.0.1:4100", "k")), true);
        let plain = launch(&meta("claude"), &c).unwrap();
        assert!(plain.env.iter().all(|(k, _)| !k.starts_with("ANTHROPIC_") && k != "CLAUDE_CONFIG_DIR"));
    }

    #[test]
    fn every_agent_gets_the_fluw_server_and_only_the_file_has_the_token() {
        let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        unsafe { std::env::set_var("FLUW_CLAUDE", fake("claude-fluw")) };
        unsafe { std::env::set_var("FLUW_CODEX", fake("codex-fluw")) };
        let mut c = ctx(dir.path(), None);
        c.fluw_exe = PathBuf::from("C:\\Program Files\\Fluw\\fluw.exe");
        c.tools = Some(crate::tools::Endpoint { port: 4321, token: "tok-secret".into() });
        let chat = slash(&c.dir);
        for operator in ["claude", "codex"] {
            let launched = launch(&meta(operator), &c).unwrap();
            assert!(!launched.args.iter().any(|a| a.contains("tok-secret")), "{operator}");
            assert!(!launched.env.iter().any(|(_, v)| v.contains("tok-secret")), "{operator}");
            assert_eq!(crate::tools::mcp::read_endpoint(&c.dir), c.tools.clone());
        }
        let config: Value = serde_json::from_str(&fs::read_to_string(c.dir.join(crate::tools::CONFIG_FILE)).unwrap()).unwrap();
        assert_eq!(config, json!({"mcpServers": {"fluw": {"type": "stdio", "command": "C:/Program Files/Fluw/fluw.exe", "args": ["--fluw-mcp", chat]}}}));
        assert!(!config.to_string().contains("tok-secret"));
        let settings: Value = serde_json::from_str(&fs::read_to_string(c.dir.join("settings.json")).unwrap()).unwrap();
        assert_eq!(settings["permissions"]["allow"], json!(["mcp__fluw"]));
        let codex = codex_fluw(&c.fluw_exe, &c.dir);
        assert_eq!(codex[1], "mcp_servers.fluw.command=\"C:/Program Files/Fluw/fluw.exe\"");
        assert_eq!(codex[3], format!("mcp_servers.fluw.args=[\"--fluw-mcp\",\"{chat}\"]"));
        assert_eq!(codex[5], "mcp_servers.fluw.tool_timeout_sec=3060");
        let mut ultra = meta("claude");
        ultra.ultracode = true;
        launch(&ultra, &c).unwrap();
        let settings: Value = serde_json::from_str(&fs::read_to_string(c.dir.join("settings.json")).unwrap()).unwrap();
        assert_eq!(settings["permissions"]["allow"], json!(["Workflow", "mcp__fluw"]));
        c.tools = None;
        launch(&meta("claude"), &c).unwrap();
        assert!(!c.dir.join(crate::tools::MCP_FILE).exists());
    }

    #[test]
    fn the_project_slug_swaps_everything_but_letters_and_digits() {
        assert_eq!(project_slug("D:\\Fluw\\my app"), "D--Fluw-my-app");
        assert_eq!(project_slug("/home/a.b"), "-home-a-b");
    }

    #[test]
    fn a_claude_session_moves_to_the_same_place_in_the_other_folder() {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("a"), dir.path().join("b"));
        let place = from.join("projects").join("D--Fluw");
        fs::create_dir_all(&place).unwrap();
        fs::write(place.join("s1.jsonl"), "line\n").unwrap();
        fs::create_dir_all(place.join("s1").join("subagents")).unwrap();
        fs::write(place.join("s1").join("subagents").join("a.jsonl"), "sub").unwrap();
        copy_claude_session(&from, &to, "D:\\Fluw", "s1").unwrap();
        assert_eq!(fs::read_to_string(to.join("projects").join("D--Fluw").join("s1.jsonl")).unwrap(), "line\n");
        assert_eq!(fs::read_to_string(to.join("projects").join("D--Fluw").join("s1").join("subagents").join("a.jsonl")).unwrap(), "sub");
        assert!(copy_claude_session(&from, &to, "D:\\Fluw", "nope").is_err());
        assert!(copy_claude_session(&from, &to, "D:\\Other", "s1").is_err());
    }

    #[test]
    fn a_codex_rollout_is_found_by_thread_id_and_keeps_its_date_folders() {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("a"), dir.path().join("b"));
        let day = from.join("sessions").join("2026").join("12").join("17");
        fs::create_dir_all(&day).unwrap();
        fs::write(day.join("rollout-2026-12-17T10-00-00-thread-1.jsonl"), "one").unwrap();
        fs::write(day.join("rollout-2026-12-17T10-00-00-thread-2.jsonl.zst"), "two").unwrap();
        fs::write(day.join("notes-thread-3.jsonl"), "no").unwrap();
        copy_codex_rollout(&from, &to, "thread-2").unwrap();
        let copied = to.join("sessions").join("2026").join("12").join("17").join("rollout-2026-12-17T10-00-00-thread-2.jsonl.zst");
        assert_eq!(fs::read_to_string(copied).unwrap(), "two");
        assert!(copy_codex_rollout(&from, &to, "thread-3").is_err());
        assert!(copy_codex_rollout(&to.join("none"), &to, "thread-1").is_err());
    }

    fn said(text: &str) -> Value {
        json!({"type": "assistant", "message": {"content": [{"type": "text", "text": text}, {"type": "tool_use", "id": "t", "name": "Read", "input": {}}]}})
    }

    fn user(text: &str) -> Value {
        json!({"type": "fluw_user", "text": text})
    }

    #[test]
    fn handoff_keeps_the_last_exchanges_as_plain_text() {
        assert_eq!(handoff(&[json!({"type": "result"})], "claude"), None);
        let transcript = [user("hi"), said("hello"), said("second"), json!({"type": "result"}), user("again")];
        assert_eq!(
            handoff(&transcript, "claude").unwrap(),
            "Continuing from a Claude Code chat. Earlier messages:\n\nUser: hi\n\nAssistant: hello\n\nsecond\n\nUser: again\n\nNew message:\n\n"
        );
        assert!(handoff(&transcript, "codex").unwrap().starts_with("Continuing from a Codex chat."));
    }

    #[test]
    fn handoff_is_capped_by_count_and_size() {
        let many: Vec<Value> = (0..30).flat_map(|n| [user(&format!("q{n}")), said(&format!("a{n}"))]).collect();
        let text = handoff(&many, "claude").unwrap();
        assert!(text.contains("User: q10\n") && !text.contains("User: q9\n"));
        assert_eq!(text.matches("User: ").count(), 20);

        let big = "x".repeat(20_000);
        let heavy = [user("old"), said(&big), user("mid"), said(&big), user("new"), said("ok")];
        let text = handoff(&heavy, "claude").unwrap();
        assert!(!text.contains("User: old") && text.contains("User: new") && text.contains("User: mid"));
        assert!(text.chars().count() < HANDOFF_CHARS + 200);

        let one = [user(&"y".repeat(50_000))];
        let text = handoff(&one, "claude").unwrap();
        assert!(text.chars().count() < HANDOFF_CHARS + 200);
    }
}
