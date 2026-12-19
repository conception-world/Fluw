use ignore::WalkBuilder;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const LIMIT: usize = 50_000;
const SECRETS: [&str; 3] = [".credentials.json", "auth.json", "oauth_creds.json"];

pub(crate) fn secret(name: &str) -> bool {
    SECRETS.contains(&name) || name == ".env" || name.starts_with(".env.")
}

pub const READ_ONLY: &str = "fluw:read-only";
pub const PROBE_PREFIX: &str = ".fluw-write-test-";

pub fn human(message: String) -> String {
    message.replace(READ_ONLY, "This folder is read-only. Edits can't be saved")
}

pub(crate) fn io_message(e: &io::Error) -> String {
    if e.kind() == io::ErrorKind::PermissionDenied { READ_ONLY.to_string() } else { e.to_string() }
}

pub fn writable(root: &Path) -> bool {
    let tag: String = crate::formats::random_bytes::<6>().iter().map(|b| format!("{b:02x}")).collect();
    let probe = root.join(format!("{PROBE_PREFIX}{tag}"));
    match fs::OpenOptions::new().write(true).create_new(true).open(&probe) {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

#[tauri::command]
pub async fn project_writable(project: String) -> Result<bool, String> {
    crate::chat_commands::blocking(move || Ok(writable(Path::new(&project)))).await
}

#[tauri::command]
pub async fn fs_save_as(window: tauri::WebviewWindow, default_path: String, text: String) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    crate::chat_commands::blocking(move || {
        let suggested: PathBuf = Path::new(&default_path).components().collect();
        let mut dialog = window.dialog().file().set_parent(&window);
        if let Some(name) = suggested.file_name() {
            dialog = dialog.set_file_name(name.to_string_lossy());
        }
        if let Some(dir) = suggested.parent().filter(|d| d.is_dir()) {
            dialog = dialog.set_directory(dir);
        }
        let Some(target) = dialog.blocking_save_file().and_then(|p| p.into_path().ok()) else { return Ok(None) };
        crate::agent::runtime::write_atomic(&target, text.as_bytes()).map_err(|e| io_message(&e))?;
        Ok(Some(target.to_string_lossy().into_owned()))
    })
    .await
}

pub fn list(root: &Path) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let walk = WalkBuilder::new(root).require_git(false).build();
    for entry in walk.flatten() {
        if !entry.file_type().is_some_and(|t| t.is_file()) {
            continue;
        }
        let name = entry.file_name().to_string_lossy();
        if secret(&name) {
            continue;
        }
        let Ok(rel) = entry.path().strip_prefix(root) else { continue };
        out.push(rel.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/"));
        if out.len() >= LIMIT {
            break;
        }
    }
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(root: &Path, rel: &str) {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "x").unwrap();
    }

    #[test]
    fn respects_gitignore_and_hides_hidden() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        touch(root, "src/a.luau");
        touch(root, "build/out.bin");
        touch(root, "notes.md");
        touch(root, ".hidden/x");
        fs::write(root.join(".gitignore"), "build/\n").unwrap();
        assert_eq!(list(root), vec!["notes.md", "src/a.luau"]);
    }

    #[test]
    fn never_lists_secrets() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for name in [".env", ".env.local", "auth.json", "oauth_creds.json", "sub/.credentials.json", "ok.txt"] {
            touch(root, name);
        }
        assert_eq!(list(root), vec!["ok.txt"]);
    }

    #[test]
    fn writable_folder_is_detected_and_leaves_nothing_behind() {
        let dir = tempfile::tempdir().unwrap();
        assert!(writable(dir.path()));
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn missing_folder_is_not_writable() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!writable(&dir.path().join("nope")));
    }

    #[test]
    fn only_permission_errors_become_the_read_only_code() {
        assert_eq!(io_message(&io::Error::from(io::ErrorKind::PermissionDenied)), READ_ONLY);
        assert_ne!(io_message(&io::Error::from(io::ErrorKind::NotFound)), READ_ONLY);
    }

    #[test]
    fn the_code_never_reaches_the_agent_as_text() {
        assert!(!human(READ_ONLY.to_string()).contains("fluw:"));
    }

    #[cfg(windows)]
    #[test]
    fn folder_with_denied_writes_is_not_writable_and_restores() {
        use std::process::Command;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().to_str().unwrap().to_string();
        let user = std::env::var("USERNAME").unwrap();
        let icacls = |args: &[&str]| Command::new("icacls").arg(&path).args(args).output().unwrap().status.success();
        assert!(icacls(&["/deny", &format!("{user}:(WD,AD)")]));
        let denied = !writable(dir.path());
        let save = crate::agent::runtime::write_atomic(&dir.path().join("a.txt"), b"x").map_err(|e| io_message(&e));
        assert!(icacls(&["/remove:d", &user]));
        assert!(denied);
        assert_eq!(save, Err(READ_ONLY.to_string()));
        assert!(writable(dir.path()));
    }
}
