use super::{mcp_command, mcp_path, number, pick, place, text_of, Mcp, Studios};
use crate::chat_commands::blocking;
use serde::Serialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, WebviewWindow};

#[derive(Serialize, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Console {
    Ready { place: u64, text: String },
    NoPlace,
    NoMcp { path: String },
    Closed { place: u64, others: Vec<u64> },
    Failed { message: String },
}

fn others(list: &str) -> Vec<u64> {
    let Ok(value) = serde_json::from_str::<Value>(list) else { return Vec::new() };
    value["studios"].as_array().into_iter().flatten().filter_map(|s| number(&s["placeId"])).collect()
}

pub fn read(studios: &Studios, label: &str, project: &Path, mcp: Option<PathBuf>, start: impl Fn() -> Result<Mcp, String>) -> Console {
    let Some(place) = place(project) else { return Console::NoPlace };
    if !mcp.as_deref().is_some_and(Path::is_file) {
        return Console::NoMcp { path: mcp.map(|p| p.display().to_string()).unwrap_or_default() };
    }
    let failed = |message: String| Console::Failed { message };
    let list = match studios.call_with(label, &start, "list_roblox_studios", json!({})) {
        Ok(result) => text_of(&result),
        Err(message) => return failed(message),
    };
    let Some(id) = pick(&list, place) else { return Console::Closed { place, others: others(&list) } };
    match studios.call_with(label, &start, "get_console_output", json!({ "studio_id": id })) {
        Ok(result) if result["isError"].as_bool() == Some(true) => failed(text_of(&result)),
        Ok(result) => Console::Ready { place, text: text_of(&result) },
        Err(message) => failed(message),
    }
}

#[tauri::command]
pub async fn studio_output(window: WebviewWindow, project: String) -> Result<Console, String> {
    let app: AppHandle = window.app_handle().clone();
    let label = window.label().to_string();
    blocking(move || {
        let root = PathBuf::from(&project);
        let studios = app.state::<Studios>();
        Ok(read(&studios, &label, &root, mcp_path(), || Mcp::start(mcp_command(&root)?)))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::process;
    use std::fs;

    fn fake() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("tests").join("fixtures").join("fake-studio-mcp").join("fake-studio-mcp.mjs")
    }

    fn start(cwd: &Path) -> impl Fn() -> Result<Mcp, String> + '_ {
        move || {
            let mut cmd = process::command("node", cwd);
            cmd.arg(fake());
            Mcp::start(cmd)
        }
    }

    fn linked(dir: &Path, place: u64) {
        fs::create_dir_all(dir.join(".yeet")).unwrap();
        fs::write(dir.join(".yeet").join("active-place.json"), format!(r#"{{"placeId":{place}}}"#)).unwrap();
    }

    #[test]
    fn studio_output_reports_each_of_the_four_states() {
        let tmp = tempfile::tempdir().unwrap();
        let studios = Studios::default();
        let go = |mcp: Option<PathBuf>| read(&studios, "w", tmp.path(), mcp, start(tmp.path()));

        assert_eq!(go(Some(fake())), Console::NoPlace);

        linked(tmp.path(), 4242);
        let missing = tmp.path().join("nada.bat");
        assert_eq!(go(Some(missing.clone())), Console::NoMcp { path: missing.display().to_string() });
        assert_eq!(go(None), Console::NoMcp { path: String::new() });

        let Console::Ready { place, text } = go(Some(fake())) else { panic!("expected ready") };
        assert_eq!(place, 4242);
        assert!(text.contains("Players.Player1.PlayerScripts.Hello:4"));

        linked(tmp.path(), 777);
        assert_eq!(go(Some(fake())), Console::Closed { place: 777, others: vec![111, 4242] });

        linked(tmp.path(), 4242);
        let dying = |cwd: &Path| {
            let mut cmd = process::command("node", cwd);
            cmd.arg(fake()).env("FAKE_STUDIO_DIE", "get_console_output");
            Mcp::start(cmd)
        };
        let other = Studios::default();
        let Console::Failed { message } = read(&other, "w", tmp.path(), Some(fake()), || dying(tmp.path())) else { panic!("expected failed") };
        assert!(!message.is_empty());
    }

    #[test]
    fn a_quiet_studio_link_closes_and_the_next_call_opens_it_again() {
        let tmp = tempfile::tempdir().unwrap();
        linked(tmp.path(), 4242);
        let studios = Studios::default();
        let starts = std::cell::Cell::new(0);
        let counted = || {
            starts.set(starts.get() + 1);
            start(tmp.path())()
        };
        let go = || read(&studios, "w", tmp.path(), Some(fake()), &counted);
        assert!(matches!(go(), Console::Ready { .. }));
        studios.close_idle(std::time::Duration::from_secs(600));
        assert!(matches!(go(), Console::Ready { .. }));
        assert_eq!(starts.get(), 1);
        studios.close_idle(std::time::Duration::ZERO);
        assert!(matches!(go(), Console::Ready { .. }));
        assert_eq!(starts.get(), 2);
    }

    #[test]
    fn console_serializes_with_a_kind_tag() {
        let json = serde_json::to_value(Console::Closed { place: 1, others: vec![2] }).unwrap();
        assert_eq!(json, json!({ "kind": "closed", "place": 1, "others": [2] }));
        assert_eq!(serde_json::to_value(Console::NoPlace).unwrap(), json!({ "kind": "noPlace" }));
    }
}
