use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone)]
pub struct Attachment {
    pub name: String,
    pub path: String,
    pub image: bool,
}

fn exe_name() -> &'static str {
    if cfg!(windows) { "claude.exe" } else { "claude" }
}

fn path_names() -> &'static [&'static str] {
    if cfg!(windows) { &["claude.exe", "claude.cmd"] } else { &["claude"] }
}

fn version_of(dir_name: &str) -> Option<Vec<u32>> {
    let rest = dir_name.strip_prefix("anthropic.claude-code-")?;
    let version = rest.split('-').next()?;
    version.split('.').map(|n| n.parse().ok()).collect()
}

pub fn find(env: Option<PathBuf>, path_var: Option<&OsStr>, home: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = env.filter(|p| p.is_file()) {
        return Some(p);
    }
    if let Some(var) = path_var {
        for dir in std::env::split_paths(var) {
            for name in path_names() {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    let extensions = home?.join(".vscode").join("extensions");
    std::fs::read_dir(extensions)
        .ok()?
        .filter_map(Result::ok)
        .filter_map(|e| {
            let version = version_of(&e.file_name().to_string_lossy())?;
            let exe = e.path().join("resources").join("native-binary").join(exe_name());
            exe.is_file().then_some((version, exe))
        })
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, exe)| exe)
}

pub fn locate() -> Result<PathBuf, String> {
    find(
        std::env::var_os("FLUW_CLAUDE").map(PathBuf::from),
        std::env::var_os("PATH").as_deref(),
        dirs::home_dir().as_deref(),
    )
    .ok_or_else(|| "Couldn't find Claude Code. Install the CLI first.".to_string())
}

pub const LEAD_PROMPT: &str = "You are the lead of this task. First explore and write a plan; wait until it is approved.
Then keep the plan as a todo list with TodoWrite and update it as work moves.
Split independent parts across subagents with the Task tool, running them in parallel only when they touch different files. Give each subagent the exact files it owns, the interfaces it must match and how to check its work.
When a subagent finishes, read its changes and check them against the plan and the other parts before marking the todo done. Fix mismatches yourself or send the subagent back with what is wrong.
Finish by checking that the parts work together (run the project's tests or checks when there are any) and report what changed, what was checked and what is left.";

pub fn args(model: &str, mode: &str, resume: Option<&str>, settings: &Path, add_dirs: &[PathBuf], append: Option<&Path>) -> Vec<String> {
    let mut out: Vec<String> = [
        "--print",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
        "--include-partial-messages",
        "--permission-prompt-tool",
        "stdio",
        "--settings",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    out.push(settings.to_string_lossy().into_owned());
    out.push("--permission-mode".into());
    out.push(mode.into());
    if !model.trim().is_empty() {
        out.push("--model".into());
        out.push(model.trim().into());
    }
    if let Some(id) = resume {
        out.push("--resume".into());
        out.push(id.into());
    }
    for dir in add_dirs {
        out.push("--add-dir".into());
        out.push(dir.to_string_lossy().into_owned());
    }
    if let Some(file) = append {
        out.push("--append-system-prompt-file".into());
        out.push(file.to_string_lossy().into_owned());
    }
    out
}

pub fn launch_settings(effort: &str, ultracode: bool, hooks: Option<Value>, mcp_off: &[String]) -> Value {
    let mut settings = if ultracode {
        json!({"effortLevel": "xhigh", "ultracode": true, "permissions": {"allow": ["Workflow"]}})
    } else if !effort.is_empty() {
        json!({"effortLevel": effort})
    } else {
        json!({})
    };
    if let Some(hooks) = hooks {
        settings["hooks"] = hooks;
    }
    if !mcp_off.is_empty() {
        settings["permissions"]["deny"] = mcp_off.iter().map(|n| format!("mcp__{}", n.replace(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-', "_"))).collect();
        settings["deniedMcpServers"] = mcp_off.iter().map(|n| json!({"serverName": n})).collect();
    }
    settings
}

fn control(request_id: &str, request: Value) -> Value {
    json!({"type": "control_request", "request_id": request_id, "request": request})
}

pub fn initialize() -> Value {
    control("fluw-init", json!({"subtype": "initialize"}))
}

pub fn interrupt() -> Value {
    control("fluw-stop", json!({"subtype": "interrupt"}))
}

pub fn set_model(model: &str) -> Value {
    let model = if model.trim().is_empty() { Value::Null } else { json!(model.trim()) };
    control("fluw-model", json!({"subtype": "set_model", "model": model}))
}

pub fn set_mode(mode: &str) -> Value {
    control("fluw-mode", json!({"subtype": "set_permission_mode", "mode": mode}))
}

pub fn flags(effort: &str, ultracode: bool) -> Value {
    let effort = if ultracode {
        json!("xhigh")
    } else if effort.is_empty() {
        Value::Null
    } else {
        json!(effort)
    };
    let permissions = if ultracode { json!({"allow": ["Workflow"]}) } else { Value::Null };
    control(
        "fluw-flags",
        json!({"subtype": "apply_flag_settings", "settings": {"effortLevel": effort, "ultracode": ultracode, "permissions": permissions}}),
    )
}

pub fn remote(enabled: bool, name: &str) -> Value {
    control("fluw-remote", json!({"subtype": "remote_control", "enabled": enabled, "name": name}))
}

pub fn reply(request_id: &str, allow: bool, input: &Value, message: &str) -> Value {
    let body = if allow {
        json!({"behavior": "allow", "updatedInput": input})
    } else {
        let message = if message.is_empty() { "The person denied it in Fluw." } else { message };
        json!({"behavior": "deny", "message": message})
    };
    json!({"type": "control_response", "response": {"subtype": "success", "request_id": request_id, "response": body}})
}

fn mime_of(path: &str) -> Option<&'static str> {
    match Path::new(path).extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        _ => None,
    }
}

pub fn user(text: &str, files: &[Attachment]) -> Result<Value, String> {
    if files.is_empty() {
        return Ok(json!({"type": "user", "message": {"role": "user", "content": text}}));
    }
    let mut body = text.to_string();
    for file in files.iter().filter(|f| !f.image) {
        if !body.is_empty() {
            body.push('\n');
        }
        if file.path.contains(' ') {
            body.push_str(&format!("@\"{}\"", file.path));
        } else {
            body.push_str(&format!("@{}", file.path));
        }
    }
    let mut content = Vec::new();
    if !body.is_empty() {
        content.push(json!({"type": "text", "text": body}));
    }
    for file in files.iter().filter(|f| f.image) {
        let mime = mime_of(&file.path).ok_or_else(|| format!("Unsupported image type: {}", file.name))?;
        let bytes = std::fs::read(&file.path).map_err(|e| format!("Couldn't read {}: {e}", file.name))?;
        content.push(json!({"type": "image", "source": {"type": "base64", "media_type": mime, "data": STANDARD.encode(bytes)}}));
    }
    Ok(json!({"type": "user", "message": {"role": "user", "content": content}}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn touch(p: &Path) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, b"x").unwrap();
    }

    fn ext(home: &Path, version: &str) -> PathBuf {
        home.join(".vscode/extensions")
            .join(format!("anthropic.claude-code-{version}-win32-x64"))
            .join("resources/native-binary")
            .join(exe_name())
    }

    #[test]
    fn find_prefers_env_then_path_then_extension() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let env = root.join("env").join("claude.exe");
        touch(&env);
        let bin = root.join("bin");
        touch(&bin.join("claude.cmd"));
        touch(&bin.join("claude.exe"));
        touch(&bin.join("claude"));
        let home = root.join("home");
        let old = ext(&home, "2.1.9");
        let new = ext(&home, "2.1.10");
        touch(&old);
        touch(&new);
        let path_var = std::env::join_paths([&bin]).unwrap();

        assert_eq!(find(Some(env.clone()), Some(&path_var), Some(&home)), Some(env));
        let missing = root.join("nope").join("claude.exe");
        let from_path = find(Some(missing), Some(&path_var), Some(&home)).unwrap();
        assert_eq!(from_path.parent().unwrap(), bin);
        assert!(path_names().contains(&from_path.file_name().unwrap().to_str().unwrap()));
        assert_eq!(find(None, None, Some(&home)), Some(new));
        assert_eq!(find(None, None, Some(&root.join("empty"))), None);
    }

    #[test]
    fn args_new_and_resumed() {
        let settings = Path::new("S/settings.json");
        let new = args("haiku", "acceptEdits", None, settings, &[], None);
        let expected: Vec<String> = [
            "--print", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose",
            "--include-partial-messages", "--permission-prompt-tool", "stdio", "--settings", "S/settings.json",
            "--permission-mode", "acceptEdits", "--model", "haiku",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        assert_eq!(new, expected);

        let resumed = args(" ", "plan", Some("abc"), settings, &[PathBuf::from("C:/d/anexos")], None);
        assert!(!resumed.contains(&"--model".to_string()));
        assert_eq!(resumed[resumed.len() - 4..], ["--resume", "abc", "--add-dir", "C:/d/anexos"]);
        assert!(!resumed.contains(&"--append-system-prompt-file".to_string()));
    }

    #[test]
    fn args_carry_the_lead_prompt() {
        let lead = args("haiku", "plan", Some("abc"), Path::new("S/settings.json"), &[], Some(Path::new("S/lead.md")));
        assert_eq!(lead[lead.len() - 2..], ["--append-system-prompt-file", "S/lead.md"]);
        assert!(LEAD_PROMPT.starts_with("You are the lead of this task. First explore and write a plan; wait until it is approved.\nThen keep"));
        assert!(LEAD_PROMPT.ends_with("report what changed, what was checked and what is left."));
        assert_eq!(LEAD_PROMPT.lines().count(), 5);
    }

    #[test]
    fn settings_for_effort_and_ultracode() {
        assert_eq!(
            launch_settings("high", true, None, &[]),
            json!({"effortLevel": "xhigh", "ultracode": true, "permissions": {"allow": ["Workflow"]}})
        );
        assert_eq!(launch_settings("high", false, None, &[]), json!({"effortLevel": "high"}));
        assert_eq!(launch_settings("", false, None, &[]), json!({}));
        let off = ["painter".to_string(), "blender".to_string()];
        assert_eq!(
            launch_settings("", false, None, &off),
            json!({"permissions": {"deny": ["mcp__painter", "mcp__blender"]}, "deniedMcpServers": [{"serverName": "painter"}, {"serverName": "blender"}]})
        );
        assert_eq!(
            launch_settings("high", true, None, &off)["permissions"],
            json!({"allow": ["Workflow"], "deny": ["mcp__painter", "mcp__blender"]})
        );

        assert_eq!(
            launch_settings("", false, Some(json!({"PreToolUse": []})), &[]),
            json!({"hooks": {"PreToolUse": []}})
        );
        assert_eq!(
            launch_settings("high", false, Some(json!({"PostToolUse": []})), &[]),
            json!({"effortLevel": "high", "hooks": {"PostToolUse": []}})
        );

        let settings = |v: Value| v["request"]["settings"].clone();
        assert_eq!(
            settings(flags("high", true)),
            json!({"effortLevel": "xhigh", "ultracode": true, "permissions": {"allow": ["Workflow"]}})
        );
        assert_eq!(settings(flags("high", false)), json!({"effortLevel": "high", "ultracode": false, "permissions": null}));
        assert_eq!(settings(flags("", false)), json!({"effortLevel": null, "ultracode": false, "permissions": null}));
    }

    #[test]
    fn control_messages() {
        assert_eq!(initialize(), json!({"type": "control_request", "request_id": "fluw-init", "request": {"subtype": "initialize"}}));
        assert_eq!(interrupt()["request_id"], "fluw-stop");
        assert_eq!(set_model("")["request"]["model"], Value::Null);
        assert_eq!(set_model("opus")["request"], json!({"subtype": "set_model", "model": "opus"}));
        assert_eq!(set_mode("plan")["request"], json!({"subtype": "set_permission_mode", "mode": "plan"}));
        assert_eq!(remote(true, "n")["request"], json!({"subtype": "remote_control", "enabled": true, "name": "n"}));
    }

    #[test]
    fn user_message_shapes() {
        let dir = tempfile::tempdir().unwrap();
        let img = dir.path().join("a.png");
        fs::write(&img, b"PNG").unwrap();
        let attach = |name: &str, path: &str, image: bool| Attachment { name: name.into(), path: path.into(), image };

        assert_eq!(user("hi", &[]).unwrap(), json!({"type": "user", "message": {"role": "user", "content": "hi"}}));

        let doc = user("look", &[attach("a", "C:/x/a.md", false), attach("b", "C:/my dir/b.md", false)]).unwrap();
        assert_eq!(doc["message"]["content"], json!([{"type": "text", "text": "look\n@C:/x/a.md\n@\"C:/my dir/b.md\""}]));

        let image = attach("a.png", img.to_str().unwrap(), true);
        let with_image = user("see", &[image.clone()]).unwrap();
        let content = with_image["message"]["content"].as_array().unwrap();
        assert_eq!(content[0], json!({"type": "text", "text": "see"}));
        assert_eq!(
            content[1],
            json!({"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": STANDARD.encode(b"PNG")}})
        );

        let only_image = user("", &[image]).unwrap();
        let content = only_image["message"]["content"].as_array().unwrap();
        assert_eq!(content.len(), 1);
        assert_eq!(content[0]["type"], "image");

        assert!(user("", &[attach("gone.png", "Z:/gone.png", true)]).is_err());
    }

    #[test]
    fn reply_allow_and_deny() {
        let input = json!({"a": 1});
        assert_eq!(
            reply("r1", true, &input, ""),
            json!({"type": "control_response", "response": {"subtype": "success", "request_id": "r1", "response": {"behavior": "allow", "updatedInput": {"a": 1}}}})
        );
        assert_eq!(
            reply("r1", false, &input, "")["response"]["response"],
            json!({"behavior": "deny", "message": "The person denied it in Fluw."})
        );
        assert_eq!(reply("r1", false, &input, "no")["response"]["response"]["message"], "no");
    }
}
