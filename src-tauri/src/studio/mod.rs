mod mcp;
pub mod output;
pub mod play;

use crate::chat_commands::blocking;
use crate::process;
pub use mcp::Mcp;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tauri::WebviewWindow;

type Cell = Arc<Mutex<Option<Mcp>>>;

#[derive(Default)]
pub struct Studios {
    slots: Mutex<HashMap<String, Cell>>,
    used: Mutex<HashMap<String, Instant>>,
}

impl Studios {
    fn slots(&self) -> MutexGuard<'_, HashMap<String, Cell>> {
        self.slots.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn cell(&self, label: &str) -> Cell {
        self.slots().entry(label.to_string()).or_default().clone()
    }

    pub fn call_with(
        &self,
        label: &str,
        start: impl FnOnce() -> Result<Mcp, String>,
        tool: &str,
        args: Value,
    ) -> Result<Value, String> {
        let cell = self.cell(label);
        let mut guard = cell.lock().unwrap_or_else(|e| e.into_inner());
        let mut mcp = match guard.take() {
            Some(mcp) => mcp,
            None => start()?,
        };
        let result = mcp.call(tool, args)?;
        self.used.lock().unwrap_or_else(|e| e.into_inner()).insert(label.to_string(), Instant::now());
        *guard = Some(mcp);
        Ok(result)
    }

    pub fn close_idle(&self, after: Duration) {
        let quiet: Vec<Cell> = {
            let used = self.used.lock().unwrap_or_else(|e| e.into_inner());
            self.slots().iter().filter(|(label, _)| used.get(*label).is_some_and(|at| at.elapsed() >= after)).map(|(_, cell)| cell.clone()).collect()
        };
        for cell in quiet {
            if let Ok(mut guard) = cell.try_lock() {
                drop(guard.take());
            }
        }
    }

    pub fn call(&self, label: &str, project: &Path, tool: &str, args: Value) -> Result<Value, String> {
        let cwd = project.to_path_buf();
        self.call_with(label, move || Mcp::start(mcp_command(&cwd)?), tool, args)
    }

    pub fn close_label(&self, label: &str) {
        let doomed = self.slots().remove(label);
        if let Some(cell) = doomed {
            if let Ok(mut guard) = cell.try_lock() {
                drop(guard.take());
            }
        }
    }

    pub fn close_all(&self) {
        let labels: Vec<String> = self.slots().keys().cloned().collect();
        for label in labels {
            self.close_label(&label);
        }
    }
}

pub const MCP_OFF: &str = "The Studio MCP is off. In Roblox Studio, open Assistant, choose … › Manage MCP Servers and turn on Enable Studio as MCP server.";

pub fn mcp_path() -> Option<PathBuf> {
    let env = std::env::var("FLUW_STUDIO_MCP").ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    env.map(PathBuf::from)
        .or_else(|| std::env::var_os("LOCALAPPDATA").map(|dir| PathBuf::from(dir).join("Roblox").join("mcp.bat")))
}

pub fn mcp_command(cwd: &Path) -> Result<std::process::Command, String> {
    let path = mcp_path().filter(|p| p.is_file()).ok_or(MCP_OFF)?;
    let script = matches!(
        path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref(),
        Some("bat" | "cmd")
    );
    Ok(if script {
        let mut cmd = process::command("cmd", cwd);
        cmd.arg("/C").arg(&path);
        cmd
    } else {
        process::command(&path, cwd)
    })
}

pub(crate) fn number(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_str()?.trim().parse().ok())
}

pub fn text_of(result: &Value) -> String {
    result["content"].as_array().into_iter().flatten().filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join("\n")
}

pub fn pick(list: &str, place: u64) -> Option<String> {
    let value: Value = serde_json::from_str(list).ok()?;
    value["studios"]
        .as_array()?
        .iter()
        .find(|s| number(&s["placeId"]) == Some(place))
        .and_then(|s| match &s["id"] {
            Value::String(id) => Some(id.clone()),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        })
}

pub fn list_studios(studios: &Studios, label: &str, project: &Path) -> Result<String, String> {
    let result = studios.call(label, project, "list_roblox_studios", json!({}))?;
    Ok(text_of(&result))
}

pub fn running(listing: &str) -> bool {
    listing.lines().any(|line| {
        let name = line.trim().trim_start_matches('"').split('"').next().unwrap_or("").to_ascii_lowercase();
        name == "robloxstudiobeta.exe" || name == "robloxstudio.exe"
    })
}

fn listing() -> String {
    if let Ok(fake) = std::env::var("FLUW_TASKLIST") {
        return fake;
    }
    process_names().iter().map(|name| format!("\"{name}\"\n")).collect()
}

#[cfg(windows)]
fn process_names() -> Vec<String> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
    let mut names = Vec::new();
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return names;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snapshot, &mut entry) != 0;
        while more {
            let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
            names.push(String::from_utf16_lossy(&entry.szExeFile[..len]));
            more = Process32NextW(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
    }
    names
}

#[cfg(not(windows))]
fn process_names() -> Vec<String> {
    Vec::new()
}

pub const PLACE_FILES: [&str; 2] = [".yeet/active-place.json", LINK];
const LINK: &str = ".fluw/place.json";

fn place_in(path: &Path) -> Option<u64> {
    let text = std::fs::read_to_string(path).ok()?;
    let value: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    value.get("placeId")?.as_u64().filter(|id| *id > 0)
}

pub fn place(project: &Path) -> Option<u64> {
    PLACE_FILES
        .iter()
        .map(|file| project.join(file))
        .filter_map(|path| Some((std::fs::metadata(&path).ok()?.modified().ok()?, place_in(&path)?)))
        .max_by_key(|(at, _)| *at)
        .map(|(_, id)| id)
}

pub fn link(project: &Path, place: Option<u64>) -> Result<(), String> {
    let path = project.join(LINK);
    match place {
        Some(id) => {
            std::fs::create_dir_all(path.parent().unwrap_or(project)).map_err(|e| e.to_string())?;
            std::fs::write(&path, json!({ "placeId": id }).to_string()).map_err(|e| e.to_string())
        }
        None => match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        },
    }
}

#[derive(serde::Serialize, Debug, PartialEq)]
pub struct OpenPlace {
    pub place: u64,
    pub name: String,
}

pub fn open_places(list: &str) -> Vec<OpenPlace> {
    let Ok(value) = serde_json::from_str::<Value>(list) else { return Vec::new() };
    let mut found: Vec<OpenPlace> = value["studios"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| Some(OpenPlace { place: number(&s["placeId"]).filter(|id| *id > 0)?, name: s["name"].as_str().unwrap_or_default().to_string() }))
        .collect();
    found.dedup_by_key(|p| p.place);
    found
}

#[tauri::command]
pub async fn studio_running() -> Result<bool, String> {
    blocking(|| Ok(running(&listing()))).await
}

#[tauri::command]
pub async fn studio_place(_window: WebviewWindow, project: String) -> Result<Option<u64>, String> {
    blocking(move || Ok(place(Path::new(&project)))).await
}

#[tauri::command]
pub async fn studio_places(window: WebviewWindow, project: String) -> Result<Vec<OpenPlace>, String> {
    use tauri::Manager;
    let app = window.app_handle().clone();
    let label = window.label().to_string();
    blocking(move || {
        let list = list_studios(&app.state::<Studios>(), &label, Path::new(&project))?;
        Ok(open_places(&list))
    })
    .await
}

#[tauri::command]
pub async fn studio_link(project: String, place: Option<u64>) -> Result<Option<u64>, String> {
    blocking(move || {
        let root = PathBuf::from(&project);
        link(&root, place)?;
        Ok(self::place(&root))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const LIST: &str = r#"{"studios":[{"id":"a","placeId":111},{"id":"b","placeId":"4242"},{"id":7,"placeId":5},{"id":"c","file":"x.rbxl"}]}"#;

    impl Studios {
        fn live(&self) -> usize {
            let cells: Vec<Cell> = self.slots().values().cloned().collect();
            cells.iter().filter(|c| c.lock().unwrap().is_some()).count()
        }
    }

    fn fake() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("tests").join("fixtures").join("fake-studio-mcp").join("fake-studio-mcp.mjs")
    }

    fn node(cwd: &Path) -> Result<Mcp, String> {
        let mut cmd = process::command("node", cwd);
        cmd.arg(fake());
        Mcp::start(cmd)
    }

    fn dying(cwd: &Path) -> Result<Mcp, String> {
        let mut cmd = process::command("node", cwd);
        cmd.arg(fake()).env("FAKE_STUDIO_DIE", "get_console_output");
        Mcp::start(cmd)
    }

    #[test]
    fn the_newest_place_file_wins_and_unlinking_falls_back_to_yeet() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(place(tmp.path()), None);
        fs::create_dir_all(tmp.path().join(".yeet")).unwrap();
        fs::write(tmp.path().join(".yeet").join("active-place.json"), r#"{"placeId":10}"#).unwrap();
        assert_eq!(place(tmp.path()), Some(10));
        std::thread::sleep(std::time::Duration::from_millis(20));
        link(tmp.path(), Some(20)).unwrap();
        assert_eq!(place(tmp.path()), Some(20));
        std::thread::sleep(std::time::Duration::from_millis(20));
        fs::write(tmp.path().join(".yeet").join("active-place.json"), r#"{"placeId":30}"#).unwrap();
        assert_eq!(place(tmp.path()), Some(30));
        link(tmp.path(), None).unwrap();
        link(tmp.path(), None).unwrap();
        assert_eq!(place(tmp.path()), Some(30));
    }

    #[test]
    fn open_places_keep_only_published_ones() {
        let list = r#"{"studios":[{"id":"a","name":"Shop","placeId":111},{"id":"b","name":"Shop","placeId":"111"},{"id":"c","name":"Local","file":"x.rbxl"},{"id":"d","name":"New","placeId":0}]}"#;
        assert_eq!(open_places(list), [OpenPlace { place: 111, name: "Shop".into() }]);
        assert!(open_places("nope").is_empty());
    }

    #[test]
    fn pick_finds_the_studio_of_the_place() {
        assert_eq!(pick(LIST, 111).as_deref(), Some("a"));
        assert_eq!(pick(LIST, 4242).as_deref(), Some("b"));
        assert_eq!(pick(LIST, 5).as_deref(), Some("7"));
        assert_eq!(pick(LIST, 9), None);
        assert_eq!(pick("not json", 111), None);
    }

    #[test]
    fn mcp_lists_studios_through_the_fake() {
        let tmp = tempfile::tempdir().unwrap();
        let mut mcp = node(tmp.path()).unwrap();
        let list = text_of(&mcp.call("list_roblox_studios", json!({})).unwrap());
        assert_eq!(pick(&list, 4242).as_deref(), Some("studio-teste"));
        assert_eq!(pick(&list, 111).as_deref(), Some("studio-outra"));
        assert_eq!(pick(&list, 1), None);
    }

    #[test]
    fn a_dead_mcp_errors_and_the_next_call_starts_another() {
        let tmp = tempfile::tempdir().unwrap();
        let studios = Studios::default();
        let start = || node(tmp.path());
        let died = studios.call_with("p-a", || dying(tmp.path()), "get_console_output", json!({"studio_id": "studio-teste"}));
        assert!(died.is_err());
        assert_eq!(studios.live(), 0);
        let list = studios.call_with("p-a", start, "list_roblox_studios", json!({})).unwrap();
        assert!(text_of(&list).contains("studio-teste"));
        assert_eq!(studios.live(), 1);
        studios.close_label("p-a");
        assert_eq!(studios.live(), 0);
    }

    #[test]
    fn concurrent_calls_on_one_label_reuse_one_mcp() {
        let tmp = tempfile::tempdir().unwrap();
        let studios = Studios::default();
        let started = std::sync::atomic::AtomicUsize::new(0);
        let gate = std::sync::Barrier::new(4);
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    gate.wait();
                    let start = || {
                        started.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        node(tmp.path())
                    };
                    let list = studios.call_with("p-a", start, "list_roblox_studios", json!({})).unwrap();
                    assert!(text_of(&list).contains("studio-teste"));
                });
            }
        });
        assert_eq!(started.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert_eq!(studios.live(), 1);
        studios.close_all();
        assert_eq!(studios.live(), 0);
    }

    #[test]
    fn the_process_list_comes_from_windows_itself() {
        let me = std::env::current_exe().unwrap().file_name().unwrap().to_string_lossy().to_ascii_lowercase();
        assert!(process_names().iter().any(|n| n.to_ascii_lowercase() == me));
    }

    #[test]
    fn studio_running_reads_the_tasklist() {
        let with = "\r\n\"System\",\"4\",\"Services\",\"0\",\"24 K\"\r\n\"RobloxStudioBeta.exe\",\"4242\",\"Console\",\"1\",\"900.000 K\"\r\n";
        let without = "\"System\",\"4\",\"Services\",\"0\",\"24 K\"\r\n\"notepad.exe\",\"9\",\"Console\",\"1\",\"1 K\"\r\n";
        assert!(running(with));
        assert!(running("\"robloxstudio.exe\",\"1\""));
        assert!(!running(without));
        assert!(!running(""));
        unsafe { std::env::set_var("FLUW_TASKLIST", with) };
        assert!(running(&listing()));
        unsafe { std::env::set_var("FLUW_TASKLIST", without) };
        assert!(!running(&listing()));
        unsafe { std::env::remove_var("FLUW_TASKLIST") };
    }

    #[test]
    fn place_reads_the_active_place_file() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(place(tmp.path()), None);
        fs::create_dir_all(tmp.path().join(".yeet")).unwrap();
        let file = tmp.path().join(".yeet").join("active-place.json");
        fs::write(&file, r#"{ "placeId": 4242 }"#).unwrap();
        assert_eq!(place(tmp.path()), Some(4242));
        fs::write(&file, "{ quebrado").unwrap();
        assert_eq!(place(tmp.path()), None);
    }
}
