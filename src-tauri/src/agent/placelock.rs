use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::Path;

pub const MATCHER: &str = "mcp__.*[Rr]oblox.*__.*";
pub const LIST_MATCHER: &str = "mcp__.*[Rr]oblox.*__list_roblox_studios";
pub const GUARD_MATCHER: &str = "Write|Edit|MultiEdit|NotebookEdit|Bash|PowerShell";
pub const FREE: &str = "studio-free";
pub const MAP: &str = "studio-map.json";
pub const ROOT_VAR: &str = "FLUW_PLACE_ROOT";
pub const MAP_VAR: &str = "FLUW_PLACE_MAP";
pub const FREE_VAR: &str = "FLUW_PLACE_FREE";

const LIST: &str = "list_roblox_studios";
use crate::studio::PLACE_FILES;
const FILE_TOOLS: [&str; 4] = ["Write", "Edit", "MultiEdit", "NotebookEdit"];
const PATCH_HEADERS: [&str; 4] = ["*** Add File:", "*** Update File:", "*** Delete File:", "*** Move to:"];
const WRITERS: &[&str] = &[
    "set-content", "sc", "add-content", "ac", "out-file", "clear-content", "clc", "remove-item", "ri", "rm", "del", "erase", "rd", "rmdir", "move-item",
    "mi", "mv", "move", "rename-item", "rni", "ren", "new-item", "ni", "tee", "tee-object", "truncate", "touch", "unlink", "shred",
];
const COPIERS: &[&str] = &["cp", "copy", "copy-item", "cpi", "ln", "install"];
const DOTNET_WRITES: [&str; 7] = ["]::writeall", "]::appendall", "]::delete(", "]::move(", "]::copy(", "]::create(", "]::replace("];
const GUARDED: &str = "Only the user picks the Studio place (.yeet/active-place.json and .fluw/place.json). To work on another place, ask the user to link it in Fluw or to unlock Studio.";

fn roblox_tool(name: &str) -> Option<&str> {
    let (server, tool) = name.strip_prefix("mcp__")?.split_once("__")?;
    server.to_lowercase().contains("roblox").then_some(tool)
}

fn place_of(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_str()?.trim().parse().ok())
}

fn collect(value: &Value, out: &mut Vec<(String, u64, String)>) {
    match value {
        Value::String(text) => {
            if let Ok(inner) = serde_json::from_str::<Value>(text)
                && (inner.is_object() || inner.is_array())
            {
                collect(&inner, out);
            }
        }
        Value::Array(items) => items.iter().for_each(|v| collect(v, out)),
        Value::Object(map) => {
            for studio in map.get("studios").and_then(Value::as_array).into_iter().flatten() {
                let id = match &studio["id"] {
                    Value::String(id) => Some(id.clone()),
                    Value::Number(n) => Some(n.to_string()),
                    _ => None,
                };
                if let (Some(id), Some(place)) = (id, place_of(&studio["placeId"])) {
                    out.push((id, place, studio["name"].as_str().unwrap_or_default().to_string()));
                }
            }
            map.iter().filter(|(k, _)| *k != "studios").for_each(|(_, v)| collect(v, out));
        }
        _ => {}
    }
}

fn read_map(path: &Path) -> BTreeMap<String, u64> {
    fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn locked(place: u64) -> String {
    format!("Studio is locked to place {place}. Call list_roblox_studios and use its studio_id")
}

fn allowed(payload: &Value, place: u64, map: &BTreeMap<String, u64>) -> bool {
    match &payload["tool_input"]["studio_id"] {
        Value::String(id) => map.get(id) == Some(&place),
        Value::Number(id) => map.get(&id.to_string()) == Some(&place),
        _ => !map.is_empty() && map.values().all(|p| *p == place),
    }
}

pub fn respond(payload: &Value, place: u64, map_path: &Path) -> Option<Value> {
    let tool = roblox_tool(payload["tool_name"].as_str().unwrap_or_default())?;
    if payload["hook_event_name"] == "PostToolUse" {
        if tool != LIST {
            return None;
        }
        let mut found = Vec::new();
        collect(&payload["tool_response"], &mut found);
        let map: BTreeMap<&str, u64> = found.iter().map(|(id, p, _)| (id.as_str(), *p)).collect();
        let _ = fs::write(map_path, serde_json::to_string(&map).unwrap_or_default());
        let mine: Vec<Value> = found.iter().filter(|(_, p, _)| *p == place).map(|(id, _, name)| json!({"id": id, "name": name})).collect();
        let output = if mine.is_empty() {
            format!("This project is on place {place}, but no Studio with that place is open. Open the place in Studio and call list_roblox_studios again.")
        } else {
            json!({"studios": mine}).to_string()
        };
        return Some(json!({"hookSpecificOutput": {"hookEventName": "PostToolUse", "updatedToolOutput": output}}));
    }
    if tool == LIST || allowed(payload, place, &read_map(map_path)) {
        return None;
    }
    Some(json!({"hookSpecificOutput": {
        "hookEventName": "PreToolUse",
        "permissionDecision": "deny",
        "permissionDecisionReason": locked(place)
    }}))
}

fn is_place_file(word: &str) -> bool {
    let path = word.trim_matches(|c: char| matches!(c, '"' | '\'' | '`' | '(' | ')' | ',' | ';')).replace('\\', "/").to_lowercase();
    PLACE_FILES.iter().any(|file| path == *file || path.ends_with(&format!("/{file}")))
}

fn text_of(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(items) => items.iter().map(text_of).collect::<Vec<_>>().join(" "),
        Value::Object(map) => map.values().map(text_of).collect::<Vec<_>>().join("\n"),
        _ => String::new(),
    }
}

fn segment_writes(segment: &str) -> bool {
    let lowered = segment.replace('\\', "/").to_lowercase();
    if !PLACE_FILES.iter().any(|file| lowered.contains(file)) {
        return false;
    }
    let words: Vec<&str> = segment.split_whitespace().collect();
    let redirected = words.iter().enumerate().any(|(i, word)| {
        word.rsplit_once('>').is_some_and(|(_, target)| is_place_file(if target.is_empty() { words.get(i + 1).copied().unwrap_or_default() } else { target }))
    });
    let verb = |word: &str| word.trim_matches(|c: char| matches!(c, '"' | '\'' | '`' | '(' | '&' | '.')).to_lowercase();
    let wrote = words.iter().any(|word| {
        let verb = verb(word);
        WRITERS.contains(&verb.as_str())
            || (COPIERS.contains(&verb.as_str()) && words.last().is_some_and(|last| is_place_file(last)))
            || (matches!(verb.as_str(), "sed" | "perl") && words.iter().any(|w| w.starts_with("-i") || *w == "--in-place"))
    });
    let lower = segment.to_lowercase();
    redirected || wrote || DOTNET_WRITES.iter().any(|call| lower.contains(call))
}

fn writes_place(command: &str) -> bool {
    let patched = command.lines().any(|line| PATCH_HEADERS.iter().any(|h| line.trim().strip_prefix(h).is_some_and(|path| is_place_file(path.trim()))));
    patched || command.split(['\n', ';', '|', '&']).any(segment_writes)
}

fn guard(payload: &Value) -> Option<Value> {
    let tool = payload["tool_name"].as_str().unwrap_or_default();
    if payload["hook_event_name"] != "PreToolUse" || roblox_tool(tool).is_some() {
        return None;
    }
    let input = &payload["tool_input"];
    let hit = if FILE_TOOLS.contains(&tool) {
        ["file_path", "notebook_path"].iter().any(|key| input[key].as_str().is_some_and(is_place_file))
    } else {
        writes_place(&text_of(input))
    };
    if !hit {
        return None;
    }
    Some(json!({"hookSpecificOutput": {
        "hookEventName": "PreToolUse",
        "permissionDecision": "deny",
        "permissionDecisionReason": GUARDED
    }}))
}

fn slash(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

pub fn hooks(exe: &Path, root: &Path, chat_dir: &Path) -> Value {
    let command = format!(
        "\"{}\" --fluw-hook place-lock --root \"{}\" --map \"{}\" --free \"{}\"",
        slash(exe),
        slash(root),
        slash(&chat_dir.join(MAP)),
        slash(&chat_dir.join(FREE))
    );
    let group = |matcher: &str| json!({"matcher": matcher, "hooks": [{"type": "command", "command": command}]});
    json!({"PreToolUse": [group(MATCHER), group(GUARD_MATCHER)], "PostToolUse": [group(LIST_MATCHER)]})
}

fn codex_command(exe: &Path) -> String {
    let name = exe.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let exe = if name.is_empty() || name.contains(char::is_whitespace) { format!("\"{}\"", slash(exe)) } else { name };
    format!("{exe} --fluw-hook place-lock --codex")
}

fn trusted_hash(event: &str, matcher: &str, command: &str) -> String {
    use sha2::{Digest, Sha256};
    let hooked = json!({"event_name": event, "hooks": [{"async": false, "command": command, "timeout": 600, "type": "command"}], "matcher": matcher});
    let digest = Sha256::digest(hooked.to_string().as_bytes());
    format!("sha256:{}", digest.iter().map(|b| format!("{b:02x}")).collect::<String>())
}

pub fn codex_hooks(exe: &Path, root: &Path, chat_dir: &Path) -> (Vec<String>, Vec<(String, String)>) {
    let command = codex_command(exe);
    let quote = |s: &str| Value::String(s.to_string()).to_string();
    let source = if cfg!(windows) { r"C:\<session-flags>\config.toml" } else { "/<session-flags>/config.toml" };
    let groups = [("PreToolUse", "pre_tool_use", ".*"), ("PostToolUse", "post_tool_use", LIST_MATCHER)];
    let mut args = Vec::new();
    let mut trust = Vec::new();
    for (event, key, matcher) in groups {
        args.push(format!("hooks.{event}=[{{matcher={},hooks=[{{type=\"command\",command={}}}]}}]", quote(matcher), quote(&command)));
        trust.push(format!("{}={{trusted_hash={}}}", quote(&format!("{source}:{key}:0:0")), quote(&trusted_hash(key, matcher, &command))));
    }
    args.push(format!("hooks.state={{{}}}", trust.join(",")));
    let mut path = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).collect::<Vec<_>>();
    if let Some(dir) = exe.parent().filter(|d| !d.as_os_str().is_empty()) {
        path.insert(0, dir.to_path_buf());
    }
    let env = [
        (ROOT_VAR, slash(root)),
        (MAP_VAR, slash(&chat_dir.join(MAP))),
        (FREE_VAR, slash(&chat_dir.join(FREE))),
        ("PATH", std::env::join_paths(path).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()),
    ];
    (args.into_iter().flat_map(|a| ["-c".to_string(), a]).collect(), env.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

pub fn codex_lock_on(listing: &Value) -> bool {
    let entries = listing["data"].as_array().into_iter().flatten();
    entries.flat_map(|entry| entry["hooks"].as_array().into_iter().flatten()).any(|hook| {
        hook["eventName"] == "preToolUse"
            && hook["enabled"] != false
            && matches!(hook["trustStatus"].as_str(), Some("trusted" | "managed"))
            && hook["command"].as_str().is_some_and(|c| c.contains("--fluw-hook place-lock"))
    })
}

fn arg(args: &[String], name: &str) -> Option<String> {
    let var = match name {
        "--root" => ROOT_VAR,
        "--map" => MAP_VAR,
        "--free" => FREE_VAR,
        _ => "",
    };
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned().or_else(|| std::env::var(var).ok().filter(|v| !v.is_empty()))
}

pub fn run(args: &[String]) -> i32 {
    if arg(args, "--root").is_none() || arg(args, "--map").is_none() {
        eprintln!("Usage: fluw --fluw-hook place-lock --root <project> --map <file> [--free <file>] [--codex]");
        return 1;
    }
    let mut input = String::new();
    if std::io::stdin().read_to_string(&mut input).is_err() {
        return 0;
    }
    let codex = args.iter().any(|a| a == "--codex");
    if let Some(out) = handle(args, &input).filter(|out| !(codex && out["hookSpecificOutput"]["hookEventName"] == "PostToolUse")) {
        println!("{out}");
    }
    0
}

fn handle(args: &[String], input: &str) -> Option<Value> {
    if arg(args, "--free").is_some_and(|path| Path::new(&path).exists()) {
        return None;
    }
    let payload = serde_json::from_str::<Value>(input).ok()?;
    let place = crate::studio::place(Path::new(&arg(args, "--root")?))?;
    guard(&payload).or_else(|| respond(&payload, place, Path::new(&arg(args, "--map")?)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LISTING: &str = r#"{"studios":[{"id":"s1","placeId":10,"name":"Shop"},{"id":"s2","placeId":"20","name":"Other"}]}"#;
    const REASON: &str = "Studio is locked to place 10. Call list_roblox_studios and use its studio_id";

    fn pre(tool: &str, input: Value) -> Value {
        json!({"hook_event_name": "PreToolUse", "tool_name": tool, "tool_input": input})
    }

    fn denied(out: Option<Value>) -> bool {
        out.is_some_and(|v| v["hookSpecificOutput"]["permissionDecision"] == "deny" && v["hookSpecificOutput"]["permissionDecisionReason"] == REASON)
    }

    fn listed(dir: &Path, listing: &str) -> std::path::PathBuf {
        let map = dir.join(MAP);
        let payload = json!({"hook_event_name": "PostToolUse", "tool_name": "mcp__roblox__list_roblox_studios", "tool_response": [{"type": "text", "text": listing}]});
        respond(&payload, 10, &map);
        map
    }

    fn project(place: Option<&str>) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        if let Some(body) = place {
            fs::create_dir(dir.path().join(".yeet")).unwrap();
            fs::write(dir.path().join(".yeet").join("active-place.json"), body).unwrap();
        }
        dir
    }

    fn args(root: &Path, dir: &Path) -> Vec<String> {
        let s = |p: &Path| p.to_string_lossy().into_owned();
        ["--root".to_string(), s(root), "--map".into(), s(&dir.join(MAP)), "--free".into(), s(&dir.join(FREE))].into()
    }

    #[test]
    fn listing_writes_the_map_and_shows_only_this_place() {
        let dir = tempfile::tempdir().unwrap();
        let map = dir.path().join(MAP);
        let payload = json!({"hook_event_name": "PostToolUse", "tool_name": "mcp__roblox__list_roblox_studios", "tool_response": [{"type": "text", "text": LISTING}]});
        let out = respond(&payload, 10, &map).unwrap();
        let shown: Value = serde_json::from_str(out["hookSpecificOutput"]["updatedToolOutput"].as_str().unwrap()).unwrap();
        assert_eq!(shown, json!({"studios": [{"id": "s1", "name": "Shop"}]}));
        assert_eq!(read_map(&map), BTreeMap::from([("s1".to_string(), 10), ("s2".to_string(), 20)]));
    }

    #[test]
    fn listing_without_this_place_explains() {
        let dir = tempfile::tempdir().unwrap();
        let payload = json!({"hook_event_name": "PostToolUse", "tool_name": "mcp__roblox__list_roblox_studios", "tool_response": "{\"studios\":[]}"});
        let out = respond(&payload, 10, &dir.path().join(MAP)).unwrap();
        assert!(out["hookSpecificOutput"]["updatedToolOutput"].as_str().unwrap().contains("no Studio with that place"));
    }

    #[test]
    fn denies_another_place_and_an_unknown_studio() {
        let dir = tempfile::tempdir().unwrap();
        let map = listed(dir.path(), LISTING);
        assert_eq!(respond(&pre("mcp__roblox__execute_luau", json!({"studio_id": "s1"})), 10, &map), None);
        assert!(denied(respond(&pre("mcp__roblox__execute_luau", json!({"studio_id": "s2"})), 10, &map)));
        assert!(denied(respond(&pre("mcp__roblox__execute_luau", json!({"studio_id": "s9"})), 10, &map)));
        assert!(denied(respond(&pre("mcp__roblox__execute_luau", json!({"studio_id": 20})), 10, &map)));
        assert_eq!(respond(&pre("mcp__roblox__list_roblox_studios", json!({})), 10, &map), None);
        assert_eq!(respond(&pre("Bash", json!({"command": "ls"})), 10, &map), None);
        assert_eq!(respond(&pre("mcp__claude_ai_Google_Drive__read_file_content", json!({})), 10, &map), None);
    }

    #[test]
    fn a_call_without_studio_id_needs_a_map_with_only_this_place() {
        let dir = tempfile::tempdir().unwrap();
        let tool = pre("mcp__roblox__execute_luau", json!({}));
        let empty = dir.path().join(MAP);
        assert!(denied(respond(&tool, 10, &empty)));
        let mixed = listed(dir.path(), LISTING);
        assert!(denied(respond(&tool, 10, &mixed)));
        let only_mine = listed(dir.path(), r#"{"studios":[{"id":"s1","placeId":10,"name":"Shop"}]}"#);
        assert_eq!(respond(&tool, 10, &only_mine), None);
        let none_open = listed(dir.path(), r#"{"studios":[]}"#);
        assert!(denied(respond(&tool, 10, &none_open)));
    }

    #[test]
    fn hooks_point_to_this_exe_and_the_chat_folder() {
        let value = hooks(Path::new(r"C:\Apps\Fluw\fluw.exe"), Path::new(r"D:\Games\Shop"), Path::new(r"C:\Data\chats\c-1"));
        let command = "\"C:/Apps/Fluw/fluw.exe\" --fluw-hook place-lock --root \"D:/Games/Shop\" --map \"C:/Data/chats/c-1/studio-map.json\" --free \"C:/Data/chats/c-1/studio-free\"";
        assert_eq!(
            value,
            json!({
                "PreToolUse": [
                    {"matcher": MATCHER, "hooks": [{"type": "command", "command": command}]},
                    {"matcher": GUARD_MATCHER, "hooks": [{"type": "command", "command": command}]}
                ],
                "PostToolUse": [{"matcher": LIST_MATCHER, "hooks": [{"type": "command", "command": command}]}]
            })
        );
    }

    fn blocked(out: Option<Value>) -> bool {
        out.is_some_and(|v| v["hookSpecificOutput"]["permissionDecision"] == "deny" && v["hookSpecificOutput"]["permissionDecisionReason"] == GUARDED)
    }

    #[test]
    fn edge_an_agent_cannot_move_the_lock_by_rewriting_active_place() {
        let root = project(Some(r#"{"placeId": 10}"#));
        let chat = tempfile::tempdir().unwrap();
        let args = args(root.path(), chat.path());
        fs::write(chat.path().join(MAP), r#"{"s1": 10, "s2": 20}"#).unwrap();
        let call = pre("mcp__roblox__execute_luau", json!({"studio_id": "s2"})).to_string();
        assert!(denied(handle(&args, &call)));
        let file = root.path().join(".yeet").join("active-place.json");
        let writes = [
            pre("Write", json!({"file_path": file, "content": "{\"placeId\": 20}"})),
            pre("Edit", json!({"file_path": file, "old_string": "10", "new_string": "20"})),
            pre("Bash", json!({"command": "echo '{\"placeId\":20}' > .yeet/active-place.json"})),
            pre("PowerShell", json!({"command": "Set-Content .yeet\\active-place.json '{\"placeId\":20}'"})),
            pre("apply_patch", json!({"command": "*** Update File: .yeet/active-place.json"})),
            pre("Write", json!({"file_path": root.path().join(".fluw").join("place.json"), "content": "{\"placeId\": 20}"})),
            pre("Bash", json!({"command": "echo '{\"placeId\":20}' > .fluw/place.json"})),
            pre("PowerShell", json!({"command": "Remove-Item .fluw\\place.json"})),
        ];
        for write in &writes {
            assert!(blocked(handle(&args, &write.to_string())), "{write}");
        }
        assert_eq!(handle(&args, &pre("Write", json!({"file_path": root.path().join("src").join("a.luau")})).to_string()), None);
        assert!(denied(handle(&args, &call)));
        let matchers: Vec<Value> = hooks(Path::new("fluw.exe"), root.path(), chat.path())["PreToolUse"].as_array().unwrap().iter().map(|g| g["matcher"].clone()).collect();
        assert!(["Write", "Edit", "Bash", "PowerShell"].iter().all(|t| matchers.iter().any(|m| m.as_str().unwrap().split('|').any(|x| x == *t))));
    }

    #[test]
    fn the_guard_lets_agents_read_and_mention_the_place_file() {
        let root = project(Some(r#"{"placeId": 10}"#));
        let chat = tempfile::tempdir().unwrap();
        let args = args(root.path(), chat.path());
        let src = root.path().join("src").join("foo.rs");
        let fine = [
            pre("Bash", json!({"command": "grep -rn active-place.json src"})),
            pre("Bash", json!({"command": "cat .yeet/active-place.json"})),
            pre("Bash", json!({"command": "cat .yeet/active-place.json 2>&1 | head -5"})),
            pre("Bash", json!({"command": "cp .yeet/active-place.json /tmp/place.json"})),
            pre("PowerShell", json!({"command": "Get-Content .yeet\\active-place.json"})),
            pre("PowerShell", json!({"command": "type .yeet\\active-place.json"})),
            pre("Edit", json!({"file_path": src, "old_string": "a", "new_string": "read .yeet/active-place.json"})),
            pre("Write", json!({"file_path": src, "content": "fs::write(\".yeet/active-place.json\", x)"})),
            pre("Read", json!({"file_path": root.path().join(".yeet").join("active-place.json")})),
            pre("shell", json!({"command": ["cat", ".yeet/active-place.json"]})),
        ];
        for call in &fine {
            assert_eq!(handle(&args, &call.to_string()), None, "{call}");
        }
        let file = root.path().join(".yeet").join("active-place.json");
        let writes = [
            pre("Write", json!({"file_path": file, "content": "{}"})),
            pre("MultiEdit", json!({"file_path": file.to_string_lossy().replace('\\', "/"), "edits": []})),
            pre("NotebookEdit", json!({"notebook_path": file})),
            pre("Bash", json!({"command": "rm .yeet/active-place.json"})),
            pre("Bash", json!({"command": "mv /tmp/x.json ./.yeet/active-place.json"})),
            pre("Bash", json!({"command": "echo {} >>.yeet/active-place.json"})),
            pre("Bash", json!({"command": "cat a.json | tee .yeet/active-place.json"})),
            pre("Bash", json!({"command": "sed -i s/10/20/ .yeet/active-place.json"})),
            pre("Bash", json!({"command": "git rm .yeet/active-place.json"})),
            pre("PowerShell", json!({"command": "Remove-Item .yeet\\active-place.json"})),
            pre("PowerShell", json!({"command": "[IO.File]::WriteAllText('.yeet\\active-place.json', '{}')"})),
            pre("apply_patch", json!({"input": "*** Begin Patch\n*** Delete File: .yeet/active-place.json\n*** End Patch"})),
            pre("shell", json!({"command": ["bash", "-lc", "echo x > .yeet/active-place.json"]})),
        ];
        for write in &writes {
            assert!(blocked(handle(&args, &write.to_string())), "{write}");
        }
    }

    #[test]
    fn the_guard_stays_off_in_a_project_without_a_place() {
        let root = project(None);
        let chat = tempfile::tempdir().unwrap();
        let args = args(root.path(), chat.path());
        let file = root.path().join(".yeet").join("active-place.json");
        assert_eq!(handle(&args, &pre("Write", json!({"file_path": file, "content": "{}"})).to_string()), None);
        assert_eq!(handle(&args, &pre("Bash", json!({"command": "rm .yeet/active-place.json"})).to_string()), None);
    }

    #[test]
    fn codex_hooks_are_trusted_session_flags_that_read_the_chat_from_env() {
        assert_eq!(trusted_hash("pre_tool_use", "mcp__.*", "echo hi"), "sha256:769c29d19510ad20ab86414df550d725c3a2d4ef26388408df4461010b824c68");
        let (args, env) = codex_hooks(Path::new("C:/Program Files/Fluw/fluw.exe"), Path::new("D:/Games/Shop"), Path::new("C:/Data/chats/c-1"));
        let command = "fluw.exe --fluw-hook place-lock --codex";
        assert_eq!(args.iter().step_by(2).collect::<Vec<_>>(), ["-c", "-c", "-c"]);
        assert_eq!(args[1], format!("hooks.PreToolUse=[{{matcher=\".*\",hooks=[{{type=\"command\",command=\"{command}\"}}]}}]"));
        assert!(args[3].starts_with("hooks.PostToolUse=[{matcher=\"mcp__.*[Rr]oblox.*__list_roblox_studios\""));
        assert!(args[5].contains(&trusted_hash("pre_tool_use", ".*", command)) && args[5].contains(&trusted_hash("post_tool_use", LIST_MATCHER, command)));
        assert!(args[5].contains(":pre_tool_use:0:0") && args[5].contains(":post_tool_use:0:0"));
        let var = |k: &str| env.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone()).unwrap();
        assert_eq!(var(ROOT_VAR), "D:/Games/Shop");
        assert_eq!(var(MAP_VAR), "C:/Data/chats/c-1/studio-map.json");
        assert_eq!(var(FREE_VAR), "C:/Data/chats/c-1/studio-free");
        assert!(std::env::split_paths(&var("PATH")).next().is_some_and(|d| d == Path::new("C:/Program Files/Fluw")));
        assert_eq!(codex_command(Path::new("C:/My Apps/Fluw App.exe")), "\"C:/My Apps/Fluw App.exe\" --fluw-hook place-lock --codex");
    }

    fn listing(hooks: Value) -> Value {
        json!({"data": [{"cwd": "C:/w", "errors": [], "warnings": [], "hooks": hooks}]})
    }

    #[test]
    fn the_codex_lock_counts_only_as_a_trusted_enabled_pre_tool_use_hook() {
        let hook = |event: &str, trust: &str, enabled: bool, command: &str| json!({"eventName": event, "trustStatus": trust, "enabled": enabled, "command": command});
        let ours = "fluw.exe --fluw-hook place-lock --codex";
        assert!(codex_lock_on(&listing(json!([hook("preToolUse", "trusted", true, ours)]))));
        assert!(codex_lock_on(&listing(json!([hook("preToolUse", "managed", true, ours)]))));
        assert!(!codex_lock_on(&listing(json!([hook("preToolUse", "untrusted", true, ours)]))));
        assert!(!codex_lock_on(&listing(json!([hook("preToolUse", "modified", true, ours)]))));
        assert!(!codex_lock_on(&listing(json!([hook("preToolUse", "trusted", false, ours)]))));
        assert!(!codex_lock_on(&listing(json!([hook("postToolUse", "trusted", true, ours)]))));
        assert!(!codex_lock_on(&listing(json!([hook("preToolUse", "trusted", true, "echo hi")]))));
        assert!(!codex_lock_on(&json!({})));
    }

    fn hooks_list(exe: &Path, home: &Path, cwd: &Path, args: &[String], env: &[(String, String)]) -> Value {
        use std::io::{BufRead, BufReader, Write};
        let mut cmd = crate::process::command(exe, cwd);
        cmd.arg("app-server").args(args).env("CODEX_HOME", home).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null());
        for (key, value) in env {
            cmd.env(key, value);
        }
        let mut child = cmd.spawn().unwrap();
        let mut stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if let Ok(value) = serde_json::from_str::<Value>(&line)
                    && tx.send(value).is_err()
                {
                    break;
                }
            }
        });
        let mut put = |v: Value| writeln!(stdin, "{v}").and_then(|_| stdin.flush()).unwrap();
        put(json!({"id": 1, "method": "initialize", "params": {"clientInfo": {"name": "fluw", "title": "Fluw", "version": "0"}}}));
        let mut answer = |id: u64| loop {
            let msg = rx.recv_timeout(std::time::Duration::from_secs(20)).expect("Codex didn't answer");
            if msg["id"] == id && msg.get("method").is_none() {
                break msg;
            }
        };
        answer(1);
        put(json!({"method": "initialized"}));
        put(json!({"id": 2, "method": "hooks/list", "params": {"cwds": [cwd.to_string_lossy()]}}));
        let listed = answer(2);
        crate::process::kill_tree(child.id());
        let _ = child.wait();
        listed["result"].clone()
    }

    #[test]
    #[ignore = "runs the installed Codex; run by hand with --ignored"]
    fn codex_loads_the_lock_as_trusted_next_to_the_users_own_hooks() {
        let Some(exe) = crate::agent::codex::find(None, std::env::var_os("PATH").as_deref()) else {
            eprintln!("codex not installed, skipped");
            return;
        };
        let home = tempfile::tempdir().unwrap();
        let cwd = tempfile::tempdir().unwrap();
        let key = format!("{}:pre_tool_use:0:0", home.path().join("config.toml").display());
        let user = format!(
            "[[hooks.PreToolUse]]\nmatcher = \"Bash\"\nhooks = [{{ type = \"command\", command = \"echo user-pre\" }}]\n\n[hooks.state.'{key}']\ntrusted_hash = \"{}\"\n",
            trusted_hash("pre_tool_use", "Bash", "echo user-pre")
        );
        fs::write(home.path().join("config.toml"), user).unwrap();
        let (args, env) = codex_hooks(Path::new("C:/Apps/Fluw/fluw.exe"), cwd.path(), home.path());
        let listed = hooks_list(&exe, home.path(), cwd.path(), &args, &env);
        assert!(codex_lock_on(&listed), "{listed}");
        let hooks = listed["data"][0]["hooks"].as_array().cloned().unwrap_or_default();
        let user = hooks.iter().find(|h| h["command"] == "echo user-pre").unwrap_or_else(|| panic!("{listed}"));
        assert_eq!((user["eventName"].as_str(), user["trustStatus"].as_str()), (Some("preToolUse"), Some("trusted")), "{listed}");
        let bare = hooks_list(&exe, home.path(), cwd.path(), &[], &[]);
        assert!(!codex_lock_on(&bare), "{bare}");
    }

    #[test]
    fn handle_reads_the_place_at_call_time_and_honours_the_free_marker() {
        let root = project(None);
        let chat = tempfile::tempdir().unwrap();
        let args = args(root.path(), chat.path());
        let call = pre("mcp__roblox__execute_luau", json!({"studio_id": "s2"})).to_string();
        fs::write(chat.path().join(MAP), r#"{"s2": 20}"#).unwrap();
        assert_eq!(handle(&args, &call), None);
        fs::create_dir(root.path().join(".yeet")).unwrap();
        fs::write(root.path().join(".yeet").join("active-place.json"), r#"{"placeId": 10}"#).unwrap();
        assert!(denied(handle(&args, &call)));
        fs::write(chat.path().join(FREE), "").unwrap();
        assert_eq!(handle(&args, &call), None);
        fs::remove_file(chat.path().join(FREE)).unwrap();
        assert!(denied(handle(&args, &call)));
        assert_eq!(handle(&args, "not json"), None);
    }
}
