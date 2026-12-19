pub mod channel;
pub mod create;
pub mod daemon;
pub mod plugin;
pub mod registry;
pub mod runtime;

use crate::chat_commands::blocking;
use crate::store::DataDir;
use runtime::{Phase, Status, Ui, Yeets};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

fn exe_dir() -> PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_default()
}

fn configured() -> String {
    std::env::var("FLUW_YEET_DAEMON").unwrap_or_default()
}

fn daemon_bin() -> Result<PathBuf, String> {
    daemon::resolve(&configured(), &exe_dir())
}

struct WindowUi {
    app: AppHandle,
    label: String,
    project: String,
}

impl WindowUi {
    fn new(window: &WebviewWindow, project: String) -> Arc<Self> {
        Arc::new(Self { app: window.app_handle().clone(), label: window.label().to_string(), project })
    }
}

fn status(data: &DataDir, project: &str, phase: Phase, connected: bool) -> Status {
    Status { phase, connected, remember: data.yeet_on(project), daemon_found: daemon_bin().is_ok() }
}

impl Ui for WindowUi {
    fn changed(&self, phase: &Phase, connected: bool) {
        let status = status(&self.app.state::<DataDir>(), &self.project, phase.clone(), connected);
        let _ = self.app.emit_to(self.label.as_str(), "yeet:changed", status);
    }

    fn log(&self, line: &str) {
        let _ = self.app.emit_to(self.label.as_str(), "yeet:log", line);
    }

    fn running(&self) {
        let _ = self.app.state::<DataDir>().set_yeet(&self.project, true);
    }

    fn remember(&self) -> bool {
        self.app.state::<DataDir>().yeet_on(&self.project)
    }

    fn pick_folder(&self, prompt: &str) -> Option<String> {
        let window = self.app.get_webview_window(&self.label)?;
        let title = if prompt.trim().is_empty() { "Choose the folder" } else { prompt };
        let picked = self.app.dialog().file().set_title(title).set_parent(&window).blocking_pick_folder()?;
        picked.into_path().ok().map(|p| p.to_string_lossy().into_owned())
    }

    fn open_project(&self, path: &str) {
        let _ = self.app.emit_to(self.label.as_str(), "yeet:open", path);
    }
}

fn current_status(window: &WebviewWindow, yeets: &Yeets, project: &str) -> Status {
    let (phase, connected) = yeets.state(window.label());
    status(&window.state::<DataDir>(), project, phase, connected)
}

#[tauri::command]
pub async fn yeet_status(window: WebviewWindow, yeets: State<'_, Arc<Yeets>>, project: String) -> Result<Status, String> {
    let yeets = yeets.inner().clone();
    blocking(move || Ok(current_status(&window, &yeets, &project))).await
}

#[tauri::command]
pub async fn yeet_start(window: WebviewWindow, yeets: State<'_, Arc<Yeets>>, project: String) -> Result<Status, String> {
    let yeets = yeets.inner().clone();
    blocking(move || {
        let bin = daemon_bin()?;
        let ui = WindowUi::new(&window, project.clone());
        yeets.start(window.label(), Path::new(&project), &bin, ui)?;
        Ok(current_status(&window, &yeets, &project))
    })
    .await
}

#[tauri::command]
pub async fn yeet_take_over(window: WebviewWindow, yeets: State<'_, Arc<Yeets>>, project: String) -> Result<Status, String> {
    let yeets = yeets.inner().clone();
    blocking(move || {
        let bin = daemon_bin()?;
        let ui = WindowUi::new(&window, project.clone());
        yeets.take_over(window.label(), Path::new(&project), &bin, ui)?;
        Ok(current_status(&window, &yeets, &project))
    })
    .await
}

#[tauri::command]
pub async fn yeet_create(
    window: WebviewWindow,
    yeets: State<'_, Arc<Yeets>>,
    project: String,
    name: String,
    overwrite: bool,
) -> Result<create::Outcome, String> {
    let yeets = yeets.inner().clone();
    blocking(move || {
        if let Some(reason) = create_blocked(&yeets.state(window.label()).0) {
            return Err(reason.into());
        }
        create::create(Path::new(&project), &name, overwrite)
    })
    .await
}

fn create_blocked(phase: &Phase) -> Option<&'static str> {
    match phase {
        Phase::Starting { .. } | Phase::Running { .. } => Some("Stop Yeet before creating the project."),
        Phase::Taken { .. } | Phase::Locked { .. } => Some("Stop Yeet in the other editor before creating the project."),
        Phase::Stopped | Phase::Crashed { .. } => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_waits_for_any_daemon_of_the_project_to_stop() {
        assert!(create_blocked(&Phase::Running { port: 1 }).is_some());
        assert!(create_blocked(&Phase::Starting { scanned: None }).is_some());
        assert!(create_blocked(&Phase::Taken { pid: 1, port: 1, editor: None }).unwrap().contains("other editor"));
        assert!(create_blocked(&Phase::Locked { pid: None }).unwrap().contains("other editor"));
        assert_eq!(create_blocked(&Phase::Stopped), None);
        assert_eq!(create_blocked(&Phase::Crashed { message: String::new() }), None);
    }
}

#[tauri::command]
pub async fn yeet_stop(window: WebviewWindow, yeets: State<'_, Arc<Yeets>>, project: String) -> Result<Status, String> {
    let yeets = yeets.inner().clone();
    blocking(move || {
        yeets.stop(window.label(), &*WindowUi::new(&window, project.clone()));
        window.state::<DataDir>().set_yeet(&project, false)?;
        Ok(current_status(&window, &yeets, &project))
    })
    .await
}

#[tauri::command]
pub async fn yeet_sync(window: WebviewWindow, yeets: State<'_, Arc<Yeets>>, from: String) -> Result<(), String> {
    let yeets = yeets.inner().clone();
    blocking(move || yeets.sync(window.label(), &from)).await
}

#[tauri::command]
pub async fn yeet_pair(project: String) -> Result<(), String> {
    blocking(move || runtime::write_pairing(Path::new(&project))).await
}

#[tauri::command]
pub async fn yeet_plugin_installed() -> Result<bool, String> {
    blocking(|| Ok(plugin::installed(&plugin::folder()))).await
}

#[tauri::command]
pub async fn yeet_plugin_install() -> Result<(), String> {
    blocking(|| plugin::install(&plugin::folder(), crate::lsp::curl)).await
}

#[tauri::command]
pub async fn yeet_has_project(project: String) -> Result<bool, String> {
    blocking(move || Ok(plugin::has_project(Path::new(&project)))).await
}

#[tauri::command]
pub async fn yeet_plugin(window: WebviewWindow, yeets: State<'_, Arc<Yeets>>) -> Result<bool, String> {
    let yeets = yeets.inner().clone();
    blocking(move || Ok(yeets.plugin_port(window.label()).is_some_and(channel::plugin_connected))).await
}

#[tauri::command]
pub async fn yeet_log(window: WebviewWindow, yeets: State<'_, Arc<Yeets>>) -> Result<Vec<String>, String> {
    let yeets = yeets.inner().clone();
    blocking(move || Ok(yeets.log(window.label()))).await
}
