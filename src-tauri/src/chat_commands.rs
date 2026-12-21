use crate::agent::claude::Attachment;
use crate::agent::runtime::{Runtime, Sink};
use crate::chats::{AutoNote, ChatMeta, Chats};
use crate::files;
use crate::windows;
use crate::workspace;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};

pub struct TauriSink {
    pub app: AppHandle,
}

impl TauriSink {
    fn emit(&self, project: &str, event: &str, payload: Value) {
        let label = windows::label_for(&windows::key(project));
        let _ = self.app.emit_to(label, event, payload);
    }
}

impl Sink for TauriSink {
    fn line(&self, project: &str, chat: &str, seq: Option<u64>, line: &Value) {
        self.emit(project, "chat:line", json!({"chat": chat, "seq": seq, "line": line}));
    }

    fn meta(&self, project: &str, meta: &ChatMeta) {
        self.emit(project, "chat:meta", json!(meta));
    }

    fn catalog(&self, project: &str, value: &Value) {
        self.emit(project, "chat:catalog", value.clone());
    }
}

pub(crate) async fn blocking<T: Send + 'static>(work: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    match tauri::async_runtime::spawn_blocking(work).await {
        Ok(result) => result,
        Err(e) => Err(e.to_string()),
    }
}

#[tauri::command]
pub async fn chat_list(runtime: State<'_, Runtime>, project: String) -> Result<Vec<ChatMeta>, String> {
    let runtime = runtime.inner().clone();
    blocking(move || Ok(runtime.list(&project))).await
}

#[tauri::command]
pub async fn chat_create(chats: State<'_, Arc<Chats>>, project: String) -> Result<ChatMeta, String> {
    let chats = chats.inner().clone();
    blocking(move || chats.create(&project)).await
}

#[tauri::command]
pub async fn chat_rename(runtime: State<'_, Runtime>, project: String, id: String, title: String) -> Result<ChatMeta, String> {
    let runtime = runtime.inner().clone();
    blocking(move || runtime.rename(&project, &id, &title)).await
}

#[tauri::command]
pub async fn chat_delete(app: AppHandle, runtime: State<'_, Runtime>, night: State<'_, Arc<crate::night::Night>>, project: String, id: String) -> Result<(), String> {
    let (runtime, night) = (runtime.inner().clone(), night.inner().clone());
    blocking(move || {
        runtime.delete(&project, &id)?;
        night.drop_chat(&project, &id)
    })
    .await?;
    let _ = app.emit(crate::night::CHANGED, ());
    Ok(())
}

#[tauri::command]
pub async fn chat_transcript(chats: State<'_, Arc<Chats>>, project: String, id: String) -> Result<Vec<Value>, String> {
    let chats = chats.inner().clone();
    blocking(move || Ok(chats.transcript(&project, &id))).await
}

#[tauri::command]
pub async fn chat_send(runtime: State<'_, Runtime>, project: String, id: String, text: String, attachments: Vec<String>) -> Result<(), String> {
    let runtime = runtime.inner().clone();
    blocking(move || runtime.send(&project, &id, &text, &attachments)).await
}

#[tauri::command(rename_all = "camelCase")]
pub async fn chat_reply(
    runtime: State<'_, Runtime>,
    project: String,
    id: String,
    request_id: String,
    allow: bool,
    input: Option<Value>,
    message: Option<String>,
) -> Result<(), String> {
    let runtime = runtime.inner().clone();
    blocking(move || runtime.reply(&project, &id, &request_id, allow, input, message)).await
}

#[tauri::command]
pub async fn chat_warm(runtime: State<'_, Runtime>, project: String, id: String) -> Result<(), String> {
    let runtime = runtime.inner().clone();
    blocking(move || {
        runtime.warm(&project, &id);
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn chat_stop(runtime: State<'_, Runtime>, project: String, id: String) -> Result<(), String> {
    let runtime = runtime.inner().clone();
    blocking(move || runtime.stop(&project, &id)).await
}

#[tauri::command]
pub async fn chat_set(runtime: State<'_, Runtime>, project: String, id: String, what: String, value: Value) -> Result<ChatMeta, String> {
    let runtime = runtime.inner().clone();
    blocking(move || runtime.set(&project, &id, &what, &value)).await
}

#[tauri::command]
pub async fn chat_set_auto(runtime: State<'_, Runtime>, project: String, id: String, auto: Option<AutoNote>) -> Result<ChatMeta, String> {
    let runtime = runtime.inner().clone();
    blocking(move || runtime.set_auto(&project, &id, auto)).await
}

#[tauri::command]
pub async fn chat_seen(runtime: State<'_, Runtime>, project: String, id: String) -> Result<(), String> {
    let runtime = runtime.inner().clone();
    blocking(move || runtime.seen(&project, &id).map(|_| ())).await
}

#[tauri::command]
pub async fn chat_mark_long(chats: State<'_, Arc<Chats>>, project: String, id: String, tokens: u64) -> Result<u64, String> {
    let chats = chats.inner().clone();
    blocking(move || chats.append(&project, &id, &json!({"type": "fluw_long_chat", "tokens": tokens}))).await
}

#[tauri::command]
pub async fn chat_set_operator(
    runtime: State<'_, Runtime>,
    project: String,
    id: String,
    operator: String,
    model: Option<String>,
    effort: Option<String>,
) -> Result<ChatMeta, String> {
    let runtime = runtime.inner().clone();
    blocking(move || runtime.set_operator(&project, &id, &operator, model, effort)).await
}

#[tauri::command]
pub async fn codex_models(runtime: State<'_, Runtime>, project: String, id: String) -> Result<Vec<crate::agent::codex::CodexModel>, String> {
    let runtime = runtime.inner().clone();
    blocking(move || crate::agent::codex::models(&crate::agent::codex::locate()?, runtime.codex_home(&project, &id).as_deref())).await
}

#[tauri::command]
pub async fn chat_unlock_studio(runtime: State<'_, Runtime>, project: String, id: String, free: bool) -> Result<(), String> {
    let runtime = runtime.inner().clone();
    blocking(move || runtime.unlock_studio(&project, &id, free)).await
}

#[tauri::command]
pub async fn chat_remote(runtime: State<'_, Runtime>, project: String, id: String, on: bool) -> Result<(), String> {
    let runtime = runtime.inner().clone();
    blocking(move || runtime.remote(&project, &id, on)).await
}

#[tauri::command]
pub async fn chat_catalog(runtime: State<'_, Runtime>, project: String) -> Result<Value, String> {
    let runtime = runtime.inner().clone();
    blocking(move || Ok(runtime.catalog(&project))).await
}

#[tauri::command]
pub async fn attachment_add(
    chats: State<'_, Arc<Chats>>,
    project: String,
    id: String,
    name: String,
    path: Option<String>,
    data: Option<String>,
) -> Result<Attachment, String> {
    let chats = chats.inner().clone();
    blocking(move || {
        let bytes = match data {
            Some(text) => Some(STANDARD.decode(text).map_err(|e| e.to_string())?),
            None => None,
        };
        chats.attach(&project, &id, &name, path.as_deref().map(Path::new), bytes.as_deref())
    })
    .await
}

#[tauri::command]
pub async fn project_files(project: String) -> Result<Vec<String>, String> {
    blocking(move || Ok(files::list(Path::new(&project)))).await
}

#[tauri::command]
pub async fn open_path(project: String, path: String) -> Result<(), String> {
    blocking(move || {
        let target = openable(&project, &path)?;
        tauri_plugin_opener::open_path(target.to_string_lossy().into_owned(), None::<&str>).map_err(|e| e.to_string())
    })
    .await
}

const BLOCKED: &[&str] = &[
    "exe", "bat", "cmd", "com", "ps1", "psm1", "psd1", "vbs", "vbe", "js", "jse", "wsf", "wsh", "ws", "msi", "msp", "msc", "scr", "lnk",
    "url", "hta", "cpl", "reg", "py", "pyw", "sh", "jar", "pif", "appx", "msix", "appxbundle", "msixbundle", "appinstaller", "chm",
    "inf", "scf", "gadget", "application", "settingcontent-ms", "library-ms", "diagcab", "xll",
];

fn openable(project: &str, path: &str) -> Result<std::path::PathBuf, String> {
    let root = dunce::canonicalize(project).map_err(|_| "That project folder doesn't exist".to_string())?;
    let target = dunce::canonicalize(path).map_err(|_| "That file doesn't exist".to_string())?;
    if !target.starts_with(&root) {
        return Err("That file is outside the project".into());
    }
    let ext = target.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if BLOCKED.contains(&ext.as_str()) {
        return Err("Fluw won't open executable files".into());
    }
    Ok(target)
}

fn web_url(url: &str) -> bool {
    (url.starts_with("http://") || url.starts_with("https://")) && !url.chars().any(|c| c.is_whitespace() || c.is_control() || c == '"' || c == '\'')
}

#[tauri::command]
pub async fn open_url(url: String) -> Result<(), String> {
    if !web_url(&url) {
        return Err("Only http and https links can be opened".into());
    }
    blocking(move || tauri_plugin_opener::open_url(url, None::<&str>).map_err(|e| e.to_string())).await
}

#[cfg(test)]
mod tests {
    use super::{openable, web_url};

    #[test]
    fn open_path_stays_inside_project() {
        let d = tempfile::tempdir().unwrap();
        let project = d.path().join("p");
        let other = d.path().join("o");
        std::fs::create_dir_all(project.join("src")).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(project.join("src/a.luau"), "x").unwrap();
        std::fs::write(project.join("run.BAT"), "x").unwrap();
        std::fs::write(other.join("b.txt"), "x").unwrap();
        let p = project.to_str().unwrap();
        assert!(openable(p, project.join("src/a.luau").to_str().unwrap()).is_ok());
        assert!(openable(p, other.join("b.txt").to_str().unwrap()).unwrap_err().contains("outside"));
        let dotdot = format!("{}/src/../../o/b.txt", p);
        assert!(openable(p, &dotdot).unwrap_err().contains("outside"));
        assert!(openable(p, project.join("run.BAT").to_str().unwrap()).unwrap_err().contains("executable"));
        assert!(openable(p, project.join("missing.txt").to_str().unwrap()).is_err());
    }

    #[test]
    fn only_plain_web_urls() {
        assert!(web_url("https://example.com/a?b=1"));
        assert!(web_url("http://localhost:3000"));
        assert!(!web_url("file:///C:/x"));
        assert!(!web_url("https://a.com/x y"));
        assert!(!web_url("https://a.com/\"x"));
        assert!(!web_url("https://a.com/'x"));
        assert!(!web_url("https://a.com/\u{7}"));
        assert!(!web_url("javascript:alert(1)"));
    }
}

#[tauri::command]
pub async fn fs_list_dir(project: String, path: String) -> Result<Vec<workspace::Entry>, String> {
    blocking(move || workspace::list_dir(Path::new(&project), &path)).await
}

#[tauri::command]
pub async fn fs_read_text(project: String, path: String) -> Result<String, String> {
    blocking(move || workspace::read_text(Path::new(&project), &path)).await
}

#[tauri::command]
pub async fn fs_write_text(project: String, path: String, text: String) -> Result<(), String> {
    blocking(move || workspace::write_text(Path::new(&project), &path, &text)).await
}

#[tauri::command]
pub async fn fs_write_bytes(project: String, path: String, base64: String) -> Result<(), String> {
    blocking(move || workspace::write_bytes(Path::new(&project), &path, &base64)).await
}

#[tauri::command]
pub async fn fs_read_bytes(project: String, path: String) -> Result<String, String> {
    blocking(move || workspace::read_bytes(Path::new(&project), &path)).await
}

#[tauri::command]
pub async fn fs_create_file(project: String, path: String) -> Result<(), String> {
    blocking(move || workspace::create_file(Path::new(&project), &path)).await
}

#[tauri::command]
pub async fn fs_create_dir(project: String, path: String) -> Result<(), String> {
    blocking(move || workspace::create_dir(Path::new(&project), &path)).await
}

#[tauri::command]
pub async fn fs_rename(project: String, from: String, to: String) -> Result<crate::space::Renamed, String> {
    blocking(move || {
        let root = Path::new(&project);
        crate::space::rename_in_project(root, &from, &to, || workspace::rename(root, &from, &to))
    })
    .await
}

#[tauri::command]
pub async fn fs_trash(project: String, path: String) -> Result<(), String> {
    blocking(move || workspace::trash(Path::new(&project), &path)).await
}

#[tauri::command]
pub async fn fs_reveal(project: String, path: String) -> Result<(), String> {
    blocking(move || workspace::reveal(Path::new(&project), &path)).await
}

#[tauri::command]
pub async fn fs_list_files(project: String) -> Result<Vec<String>, String> {
    blocking(move || Ok(files::list(Path::new(&project)))).await
}

#[tauri::command]
pub async fn search_text(project: String, query: crate::search::SearchQuery) -> Result<crate::search::SearchResult, String> {
    blocking(move || crate::search::search(Path::new(&project), &query)).await
}
