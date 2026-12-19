pub mod board;
pub mod canvas;

use crate::agent::runtime::write_atomic;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

pub const CHANGED: &str = "changed on disk";
pub const GONE: &str = "file is gone";

static LOCKS: LazyLock<Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>> = LazyLock::new(Default::default);

pub fn locked<T>(file: &Path, work: impl FnOnce() -> T) -> T {
    let key = std::fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
    let lock = LOCKS.lock().unwrap_or_else(|e| e.into_inner()).entry(key).or_default().clone();
    let _held = lock.lock().unwrap_or_else(|e| e.into_inner());
    work()
}

fn unchanged(file: &Path, same: impl FnOnce(&str) -> bool) -> Result<(), String> {
    match std::fs::read_to_string(file) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(GONE.into()),
        Err(e) => Err(e.to_string()),
        Ok(text) if same(&text) => Ok(()),
        Ok(_) => Err(CHANGED.into()),
    }
}

pub(crate) fn random_bytes<const N: usize>() -> [u8; N] {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let mut bytes = [0u8; N];
    if getrandom::fill(&mut bytes).is_ok() {
        return bytes;
    }
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
    let mut state = nanos ^ COUNTER.fetch_add(1, Ordering::Relaxed).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    for byte in bytes.iter_mut() {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        *byte = (state >> 33) as u8;
    }
    bytes
}

pub fn resolve(project: &str, path: &str) -> Result<PathBuf, String> {
    let project = Path::new(project);
    let root = crate::space::space(project);
    let given = Path::new(path);
    let relative = given.strip_prefix(&root).unwrap_or(given);
    let relative = relative.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/");
    crate::space::resolve(project, &relative).map(|(_, file)| file)
}

pub fn read_board(project: &str, path: &str) -> Result<board::Board, String> {
    let file = resolve(project, path)?;
    let text = std::fs::read_to_string(&file).map_err(|e| e.to_string())?;
    let mut parsed = board::parse(&text);
    if board::ensure_ids(&mut parsed) > 0 {
        write_atomic(&file, board::serialize(&parsed).as_bytes()).map_err(|e| crate::files::io_message(&e))?;
    }
    Ok(parsed)
}

#[tauri::command]
pub fn canvas_text(value: canvas::Canvas) -> Result<String, String> {
    canvas::serialize(&value)
}

#[tauri::command]
pub fn board_text(value: board::Board) -> String {
    board::serialize(&value)
}

pub fn write_board(project: &str, path: &str, mut value: board::Board) -> Result<board::Board, String> {
    let file = resolve(project, path)?;
    board::ensure_ids(&mut value);
    let text = board::serialize(&value);
    write_atomic(&file, text.as_bytes()).map_err(|e| crate::files::io_message(&e))?;
    let mut echo = board::parse(&text);
    board::ensure_ids(&mut echo);
    Ok(echo)
}

pub fn read_canvas(project: &str, path: &str) -> Result<canvas::Canvas, String> {
    let text = std::fs::read_to_string(resolve(project, path)?).map_err(|e| e.to_string())?;
    canvas::parse(&text)
}

pub fn write_canvas(project: &str, path: &str, value: &canvas::Canvas) -> Result<(), String> {
    write_atomic(&resolve(project, path)?, canvas::serialize(value)?.as_bytes()).map_err(|e| crate::files::io_message(&e))
}

pub fn save_board(project: &str, path: &str, base: &board::Board, value: board::Board) -> Result<board::Board, String> {
    let file = resolve(project, path)?;
    locked(&file, || {
        unchanged(&file, |text| {
            let mut disk = board::parse(text);
            board::ensure_ids(&mut disk) == 0 && disk == *base
        })?;
        write_board(project, path, value)
    })
}

fn loose(value: serde_json::Value) -> serde_json::Value {
    use serde_json::Value;
    match value {
        Value::Number(n) => n.as_f64().map_or(Value::Number(n), Value::from),
        Value::Array(items) => Value::Array(items.into_iter().map(loose).collect()),
        Value::Object(map) => Value::Object(map.into_iter().map(|(k, v)| (k, loose(v))).collect()),
        other => other,
    }
}

pub fn save_canvas(project: &str, path: &str, base: &canvas::Canvas, value: &canvas::Canvas) -> Result<(), String> {
    let file = resolve(project, path)?;
    locked(&file, || {
        let base = loose(serde_json::to_value(base).map_err(|e| e.to_string())?);
        unchanged(&file, |text| canvas::parse(text).ok().and_then(|c| serde_json::to_value(c).ok()).is_some_and(|c| loose(c) == base))?;
        write_canvas(project, path, value)
    })
}

#[tauri::command]
pub async fn board_read(project: String, path: String) -> Result<board::Board, String> {
    crate::chat_commands::blocking(move || locked(&resolve(&project, &path)?, || read_board(&project, &path))).await
}

#[tauri::command]
pub async fn board_write(project: String, path: String, board: board::Board, base: board::Board) -> Result<board::Board, String> {
    crate::chat_commands::blocking(move || save_board(&project, &path, &base, board)).await
}

#[tauri::command]
pub async fn canvas_read(project: String, path: String) -> Result<canvas::Canvas, String> {
    crate::chat_commands::blocking(move || read_canvas(&project, &path)).await
}

#[tauri::command]
pub async fn canvas_write(project: String, path: String, canvas: canvas::Canvas, base: canvas::Canvas) -> Result<(), String> {
    crate::chat_commands::blocking(move || save_canvas(&project, &path, &base, &canvas)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_stays_inside_workspace() {
        assert!(resolve("D:/p", "Kanban/a.md").unwrap().ends_with("Workspace/Kanban/a.md"));
        assert!(resolve("D:/p", "../x.md").is_err());
        assert!(resolve("D:/p", "C:/other/x.md").is_err());
    }

    #[test]
    fn read_adds_ids_and_write_is_atomic() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().to_str().unwrap();
        std::fs::create_dir_all(dir.path().join("Workspace/Kanban")).unwrap();
        std::fs::write(dir.path().join("Workspace/Kanban/b.md"), "## A\n\n- [ ] one\n\n").unwrap();
        let board = read_board(project, "Kanban/b.md").unwrap();
        let id = board.columns[0].cards[0].id.clone();
        assert_eq!(id.len(), 6);
        assert!(std::fs::read_to_string(dir.path().join("Workspace/Kanban/b.md")).unwrap().contains(&format!("^{id}")));
        assert_eq!(read_board(project, "Kanban/b.md").unwrap().columns[0].cards[0].id, id);
        let mut edited = board.clone();
        edited.columns[0].cards[0].done = true;
        edited.columns[0].cards[0].text = "one #ui".into();
        let echoed = write_board(project, "Kanban/b.md", edited).unwrap();
        assert_eq!(echoed, read_board(project, "Kanban/b.md").unwrap());
        assert_eq!(echoed.columns[0].cards[0].tags, vec!["ui"]);
        assert_eq!(echoed.columns[0].cards[0].mark, Some('x'));
        let names: Vec<String> = std::fs::read_dir(dir.path().join("Workspace/Kanban")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(names, ["b.md"]);
        write_canvas(project, "Canvas/c.canvas", &canvas::Canvas::default()).unwrap();
        assert_eq!(read_canvas(project, "Canvas/c.canvas").unwrap(), canvas::Canvas::default());
    }

    #[test]
    fn a_ui_save_over_an_unseen_agent_write_is_refused_and_a_gone_file_stays_gone() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().to_str().unwrap();
        std::fs::create_dir_all(dir.path().join("Workspace/Kanban")).unwrap();
        std::fs::write(dir.path().join("Workspace/Kanban/b.md"), "## A\n\n- [ ] one\n\n").unwrap();
        let seen = read_board(project, "Kanban/b.md").unwrap();
        let (agent, _) = board::add_card(&seen, &seen.columns[0].id, "agent card").unwrap();
        write_board(project, "Kanban/b.md", agent).unwrap();
        let mut mine = seen.clone();
        mine.columns[0].cards[0].done = true;
        assert_eq!(save_board(project, "Kanban/b.md", &seen, mine.clone()), Err(CHANGED.into()));
        assert!(std::fs::read_to_string(dir.path().join("Workspace/Kanban/b.md")).unwrap().contains("agent card"));
        let now = read_board(project, "Kanban/b.md").unwrap();
        let echo = save_board(project, "Kanban/b.md", &now, now.clone()).unwrap();
        assert!(save_board(project, "Kanban/b.md", &echo, echo.clone()).is_ok());

        let first = canvas::Canvas::default();
        write_canvas(project, "Canvas/c.canvas", &first).unwrap();
        let mut agent = first.clone();
        agent.edges.clear();
        agent.extra.insert("agent".into(), serde_json::json!(true));
        write_canvas(project, "Canvas/c.canvas", &agent).unwrap();
        assert_eq!(save_canvas(project, "Canvas/c.canvas", &first, &first), Err(CHANGED.into()));
        assert!(save_canvas(project, "Canvas/c.canvas", &agent, &agent).is_ok());
        std::fs::write(dir.path().join("Workspace/Canvas/c.canvas"), r#"{"nodes":[{"id":"a","type":"text","x":10.0,"y":0,"width":1,"height":1}],"edges":[]}"#).unwrap();
        let from_ui: canvas::Canvas = serde_json::from_str(r#"{"nodes":[{"id":"a","type":"text","x":10,"y":0,"width":1,"height":1}],"edges":[]}"#).unwrap();
        assert!(save_canvas(project, "Canvas/c.canvas", &from_ui, &from_ui).is_ok());

        std::fs::remove_file(dir.path().join("Workspace/Kanban/b.md")).unwrap();
        assert_eq!(save_board(project, "Kanban/b.md", &echo, echo.clone()), Err(GONE.into()));
        assert!(!dir.path().join("Workspace/Kanban/b.md").exists());
    }
}
