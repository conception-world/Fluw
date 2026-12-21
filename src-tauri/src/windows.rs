use crate::store::DataDir;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

pub const HOME: &str = "home";
pub const REST_AFTER: Duration = Duration::from_secs(60);

#[derive(Default)]
pub struct Resting(Mutex<HashMap<String, Instant>>);

impl Resting {
    fn blur(&self, label: &str, at: Instant) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).entry(label.to_string()).or_insert(at);
    }

    fn focus(&self, label: &str) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).remove(label);
    }

    fn due(&self, now: Instant, after: Duration) -> Vec<String> {
        let mut map = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let due: Vec<String> =
            map.iter().filter(|(_, since)| now.saturating_duration_since(**since) >= after).map(|(label, _)| label.clone()).collect();
        for label in &due {
            map.remove(label);
        }
        due
    }

    pub fn rest_idle(&self, app: &AppHandle) {
        for label in self.due(Instant::now(), REST_AFTER) {
            if let Some(window) = app.get_webview_window(&label) {
                set_memory(&window, true);
            }
        }
    }
}

#[cfg(windows)]
fn set_memory(window: &WebviewWindow, low: bool) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    };
    use windows_core::Interface;
    let level = if low { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW } else { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL };
    let _ = window.with_webview(move |webview| unsafe {
        if let Ok(core) = webview.controller().CoreWebView2().and_then(|core| core.cast::<ICoreWebView2_19>()) {
            let _ = core.SetMemoryUsageTargetLevel(level);
        }
    });
}

#[cfg(not(windows))]
fn set_memory(_: &WebviewWindow, _: bool) {}

#[tauri::command]
pub fn window_focus(window: WebviewWindow, focused: bool, resting: State<'_, Resting>) {
    if focused {
        resting.focus(window.label());
        set_memory(&window, false);
    } else {
        resting.blur(window.label(), Instant::now());
    }
}

static OPENING: Mutex<()> = Mutex::new(());

pub fn key(path: &str) -> String {
    let key = path.replace('\\', "/");
    if cfg!(any(windows, target_os = "macos")) { key.to_lowercase() } else { key }
}

pub fn label_for(key: &str) -> String {
    let hash = key.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3));
    format!("p-{hash:016x}")
}

pub fn resolve(path: &Path) -> Result<PathBuf, String> {
    let root = dunce::canonicalize(path).map_err(|_| format!("Folder not found: {}", path.display()))?;
    if !root.is_dir() {
        return Err(format!("{} is not a folder", root.display()));
    }
    Ok(root)
}

fn focus(window: &WebviewWindow) -> Result<(), String> {
    let _ = window.unminimize();
    window.set_focus().map_err(|e| e.to_string())
}

fn build(app: &AppHandle, label: &str, title: &str, project: Option<&Path>, size: (f64, f64)) -> Result<(), String> {
    let value = serde_json::to_string(&project.map(|p| p.to_string_lossy())).map_err(|e| e.to_string())?;
    let script = format!("window.__FLUW_PROJECT__ = {value};");
    WebviewWindowBuilder::new(app, label, WebviewUrl::App("index.html".into()))
        .title(title)
        .inner_size(size.0, size.1)
        .min_inner_size(720.0, 480.0)
        .decorations(false)
        .data_directory(app.state::<DataDir>().path("webview"))
        .initialization_script(&script)
        .disable_drag_drop_handler()
        .build()
        .map(|window| {
            let zoom = crate::settings::load(&crate::settings::path(&app.state::<DataDir>())).appearance.zoom;
            if zoom != 100 {
                let _ = window.set_zoom(f64::from(zoom) / 100.0);
            }
        })
        .map_err(|e| e.to_string())
}

pub fn open_project(app: &AppHandle, path: &Path) -> Result<(), String> {
    let root = resolve(path)?;
    let text = root.to_string_lossy().to_string();
    let label = label_for(&key(&text));
    let _opening = OPENING.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(window) = app.get_webview_window(&label) {
        return focus(&window);
    }
    let name = root.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| text.clone());
    build(app, &label, &format!("{name} — Fluw"), Some(&root), (1440.0, 900.0))?;
    app.state::<crate::watcher::Watchers>().start(app, &label, &root);
    if let Err(e) = app.state::<DataDir>().touch_recent(&text, &name) {
        eprintln!("Fluw couldn't save the recent list: {e}");
    }
    Ok(())
}

pub fn open_home(app: &AppHandle) -> Result<(), String> {
    match app.get_webview_window(HOME) {
        Some(window) => focus(&window),
        None => build(app, HOME, "Fluw", None, (960.0, 640.0)),
    }
}

pub fn open_initial(app: &AppHandle, args: &[String]) -> Result<(), String> {
    match args.iter().skip(1).find(|a| !a.starts_with('-')) {
        Some(path) => open_project(app, Path::new(path)).or_else(|_| open_home(app)),
        None => open_home(app),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_uses_forward_slashes() {
        assert!(!key(r"D:\Games\Jogo").contains('\\'));
    }

    #[cfg(windows)]
    #[test]
    fn key_ignores_case_on_windows() {
        assert_eq!(key(r"D:\Games\Jogo"), key("d:/games/jogo"));
    }

    #[test]
    fn label_is_stable_and_distinct() {
        let a = label_for("d:/games/a");
        assert_eq!(a, label_for("d:/games/a"));
        assert_ne!(a, label_for("d:/games/b"));
        assert!(a.starts_with("p-"));
        assert_eq!(a.len(), 18);
    }

    #[test]
    fn a_window_rests_only_after_it_stays_out_of_focus_long_enough() {
        let rest = Resting::default();
        let start = Instant::now();
        let after = Duration::from_secs(60);
        rest.blur("p-a", start);
        rest.blur("p-b", start);
        rest.blur("p-a", start + Duration::from_secs(50));
        rest.focus("p-b");
        assert!(rest.due(start + Duration::from_secs(59), after).is_empty());
        assert_eq!(rest.due(start + after, after), vec!["p-a".to_string()]);
        assert!(rest.due(start + after * 3, after).is_empty());
    }

    #[test]
    fn resolve_rejects_missing_and_files() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.txt");
        std::fs::write(&file, "x").unwrap();
        assert!(resolve(&dir.path().join("nada")).unwrap_err().starts_with("Folder not found"));
        assert!(resolve(&file).unwrap_err().ends_with("is not a folder"));
        assert!(resolve(dir.path()).unwrap().is_dir());
    }
}
