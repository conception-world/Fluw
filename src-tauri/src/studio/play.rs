use super::{mcp_command, number, pick, place, text_of, Mcp, Studios};
use crate::chat_commands::blocking;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::PathBuf;
use tauri::{AppHandle, Manager, WebviewWindow};

const NO_PLACE: &str = "Fluw doesn't know this project's place yet. Open the place in Studio with Yeet on.";

#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    Edit,
    Play,
}

#[derive(Deserialize)]
struct Found {
    found: bool,
    #[serde(default)]
    source: String,
}

type Call<'a> = &'a dyn Fn(&str, Value) -> Result<Value, String>;

fn closed(place: u64) -> String {
    format!("Open place {place} in Studio")
}

fn tool(call: Call, name: &str, args: Value) -> Result<String, String> {
    let result = call(name, args)?;
    let text = text_of(&result);
    if result["isError"].as_bool() == Some(true) {
        return Err(text);
    }
    Ok(text)
}

fn listing(call: Call) -> Result<Value, String> {
    let text = tool(call, "list_roblox_studios", json!({}))?;
    serde_json::from_str(&text).map_err(|_| format!("Unexpected response from Studio: {text}"))
}

fn studio_id(call: Call, place: u64) -> Result<String, String> {
    pick(&tool(call, "list_roblox_studios", json!({}))?, place).ok_or_else(|| closed(place))
}

pub fn mode(call: Call, place: u64) -> Result<Mode, String> {
    let list = listing(call)?;
    let studio = list["studios"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|s| number(&s["placeId"]) == Some(place))
        .ok_or_else(|| closed(place))?;
    match studio["mode"].as_str() {
        Some("Edit") => Ok(Mode::Edit),
        Some("Play") => Ok(Mode::Play),
        _ => Err("Couldn't read Studio's mode".into()),
    }
}

pub fn play(call: Call, place: u64, start: bool) -> Result<(), String> {
    let studio = studio_id(call, place)?;
    tool(call, "start_stop_play", json!({ "studio_id": studio, "is_start": start })).map(|_| ())
}

pub fn mark(call: Call, place: u64, nonce: &str) -> Result<(), String> {
    let studio = studio_id(call, place)?;
    let code = format!("print({nonce:?})");
    tool(call, "execute_luau", json!({ "studio_id": studio, "code": code, "datamodel_type": "Edit" })).map(|_| ())
}

pub fn sources_code(paths: &[Vec<String>]) -> String {
    let name = |n: &String| Value::from(n.as_str()).to_string().replace(']', "\\u005d");
    let list = paths
        .iter()
        .map(|names| format!("[{}]", names.iter().map(name).collect::<Vec<_>>().join(",")))
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "local http = game:GetService(\"HttpService\")
local out = {{}}
for i, names in http:JSONDecode([==[[{list}]]==]) do
	local node = game
	for _, name in names do
		node = node and node:FindFirstChild(name)
	end
	local script = node and node:IsA(\"LuaSourceContainer\") and node
	out[i] = {{ found = script ~= nil and script ~= false, source = script and script.Source or \"\" }}
end
return http:JSONEncode(out)"
    )
}

pub fn parse_sources(text: &str, count: usize) -> Result<Vec<Option<String>>, String> {
    let line = text.lines().rev().find(|l| l.trim_start().starts_with('[')).unwrap_or(text);
    let rows: Vec<Found> = serde_json::from_str(line.trim()).map_err(|_| format!("Unexpected response from Studio: {text}"))?;
    if rows.len() != count {
        return Err(format!("Unexpected response from Studio: {text}"));
    }
    Ok(rows.into_iter().map(|r| r.found.then_some(r.source)).collect())
}

pub fn sources(call: Call, place: u64, paths: &[Vec<String>]) -> Result<Vec<Option<String>>, String> {
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    let studio = studio_id(call, place)?;
    let text = tool(call, "execute_luau", json!({ "studio_id": studio, "code": sources_code(paths), "datamodel_type": "Edit" }))?;
    parse_sources(&text, paths.len())
}

const WHO: &str = "local me = game:GetService(\"StudioService\"):GetUserId()
local n = 0
for _, p in game:GetService(\"Players\"):GetPlayers() do
	if p.UserId ~= me then
		n += 1
	end
end
return n";

pub fn others(call: Call, place: u64) -> Result<u64, String> {
    let studio = studio_id(call, place)?;
    let text = tool(call, "execute_luau", json!({ "studio_id": studio, "code": WHO, "datamodel_type": "Edit" }))?;
    text.lines().rev().find_map(|l| l.trim().parse().ok()).ok_or_else(|| format!("Unexpected response from Studio: {text}"))
}

async fn session<T: Send + 'static>(
    window: WebviewWindow,
    project: String,
    work: impl FnOnce(Call, u64) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let app: AppHandle = window.app_handle().clone();
    let label = window.label().to_string();
    blocking(move || {
        let root = PathBuf::from(&project);
        let place = place(&root).ok_or(NO_PLACE)?;
        let studios = app.state::<Studios>();
        let start = || Mcp::start(mcp_command(&root)?);
        work(&|name, args| studios.call_with(&label, &start, name, args), place)
    })
    .await
}

#[tauri::command]
pub async fn studio_mode(window: WebviewWindow, project: String) -> Result<Mode, String> {
    session(window, project, mode).await
}

#[tauri::command]
pub async fn studio_play(window: WebviewWindow, project: String, start: bool) -> Result<(), String> {
    session(window, project, move |call, place| play(call, place, start)).await
}

#[tauri::command]
pub async fn studio_sources(window: WebviewWindow, project: String, paths: Vec<Vec<String>>) -> Result<Vec<Option<String>>, String> {
    session(window, project, move |call, place| sources(call, place, &paths)).await
}

#[tauri::command]
pub async fn studio_mark(window: WebviewWindow, project: String, nonce: String) -> Result<(), String> {
    session(window, project, move |call, place| mark(call, place, &nonce)).await
}

#[tauri::command]
pub async fn studio_others(window: WebviewWindow, project: String) -> Result<u64, String> {
    session(window, project, others).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::process;
    use std::fs;
    use std::path::Path;

    fn fake() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("tests").join("fixtures").join("fake-studio-mcp").join("fake-studio-mcp.mjs")
    }

    fn rig(root: &Path, others: &str) -> Studios {
        let studios = Studios::default();
        let cwd = root.to_path_buf();
        let others = others.to_string();
        studios
            .call_with(
                "w",
                move || {
                    let mut cmd = process::command("node", &cwd);
                    cmd.arg(fake()).env("FAKE_STUDIO_ROOT", &cwd).env("FAKE_STUDIO_OTHERS", &others);
                    Mcp::start(cmd)
                },
                "list_roblox_studios",
                json!({}),
            )
            .unwrap();
        studios
    }

    fn names(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn the_five_commands_go_through_the_fake_mcp() {
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir_all(tmp.path().join("src")).unwrap();
        fs::write(tmp.path().join("src").join("A.luau"), "print('a')\r\n").unwrap();
        fs::write(
            tmp.path().join("sourcemap.json"),
            r#"{"name":"p","children":[{"name":"ServerScriptService","children":[{"name":"A","filePaths":["src/A.luau"]}]}]}"#,
        )
        .unwrap();
        let studios = rig(tmp.path(), "3");
        let call = |name: &str, args: Value| studios.call_with("w", || Err("restarted".to_string()), name, args);

        assert_eq!(mode(&call, 111), Ok(Mode::Edit));
        assert_eq!(mode(&call, 4242), Ok(Mode::Play));
        assert_eq!(mode(&call, 9), Err("Open place 9 in Studio".to_string()));

        play(&call, 4242, false).unwrap();
        assert_eq!(mode(&call, 4242), Ok(Mode::Edit));
        play(&call, 4242, true).unwrap();
        assert_eq!(mode(&call, 4242), Ok(Mode::Play));
        assert_eq!(play(&call, 9, true), Err("Open place 9 in Studio".to_string()));

        mark(&call, 4242, "Fluw Test abc-1").unwrap();
        let out = text_of(&call("get_console_output", json!({ "studio_id": "studio-teste" })).unwrap());
        assert!(out.lines().last().unwrap().contains("Fluw Test abc-1"));
        assert_eq!(mark(&call, 9, "x"), Err("Open place 9 in Studio".to_string()));

        let found = sources(&call, 4242, &[names(&["ServerScriptService", "A"]), names(&["ServerScriptService", "Nope"])]).unwrap();
        assert_eq!(found, vec![Some("print('a')\r\n".to_string()), None]);
        assert_eq!(sources(&call, 9, &[names(&["X"])]), Err("Open place 9 in Studio".to_string()));
        assert_eq!(sources(&call, 9, &[]), Ok(Vec::new()));

        assert_eq!(others(&call, 4242), Ok(3));
        assert_eq!(others(&call, 9), Err("Open place 9 in Studio".to_string()));
    }

    #[test]
    fn sources_code_carries_the_paths() {
        let code = sources_code(&[names(&["ServerScriptService", "A"])]);
        assert!(code.contains(r#"[==[[["ServerScriptService","A"]]]==]"#));
        let odd = sources_code(&[names(&["Workspace", "a]==]b"])]);
        assert_eq!(odd.matches("]==]").count(), 1);
    }

    #[test]
    fn parses_the_sources() {
        let text = r#"[{"found":true,"source":"x"},{"found":false,"source":""}]"#;
        assert_eq!(parse_sources(text, 2), Ok(vec![Some("x".to_string()), None]));
        assert_eq!(parse_sources(&format!("aviso\n{text}"), 2), Ok(vec![Some("x".to_string()), None]));
        assert!(parse_sources(text, 3).is_err());
    }

    #[test]
    fn mode_serializes_lowercase() {
        assert_eq!(serde_json::to_value(Mode::Play).unwrap(), json!("play"));
        assert_eq!(serde_json::to_value(Mode::Edit).unwrap(), json!("edit"));
    }
}
