use crate::lsp::sha256_hex;
use std::fs;
use std::path::{Path, PathBuf};

// AVISO: muda junto com daemon::VERSION; é o SHA-256 do Yeet.rbxm publicado nessa release.
const SHA256: &str = "96ff0d591c4036b05b1ac9103ae4df3586fd193dcd2f11ec0a1c8bc6f7c2fece";

pub fn folder() -> PathBuf {
    dirs::data_local_dir().unwrap_or_default().join("Roblox").join("Plugins")
}

pub fn url() -> String {
    format!("https://github.com/conception-world/Yeet/releases/download/v{}/Yeet.rbxm", super::daemon::VERSION)
}

pub fn installed(dir: &Path) -> bool {
    fs::read_dir(dir).into_iter().flatten().flatten().any(|entry| {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        name.starts_with("yeet") && (name.ends_with(".rbxm") || name.ends_with(".rbxmx"))
    })
}

pub fn install(dir: &Path, fetch: impl FnOnce(&str, &Path) -> Result<(), String>) -> Result<(), String> {
    install_checked(dir, &url(), SHA256, fetch)
}

fn install_checked(dir: &Path, url: &str, expected: &str, fetch: impl FnOnce(&str, &Path) -> Result<(), String>) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("Couldn't create the Studio plugins folder: {e}"))?;
    let part = dir.join("Yeet.rbxm.part");
    let result = fetch(url, &part).and_then(|()| {
        let bytes = fs::read(&part).map_err(|e| format!("Couldn't read the downloaded plugin: {e}"))?;
        if sha256_hex(&bytes) != expected {
            return Err("The downloaded Yeet plugin isn't the expected file. Try again".into());
        }
        fs::rename(&part, dir.join("Yeet.rbxm")).map_err(|e| format!("Couldn't save the Yeet plugin: {e}"))
    });
    let _ = fs::remove_file(&part);
    result
}

pub fn has_project(root: &Path) -> bool {
    root.join("default.project.json").is_file()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(bytes: &'static [u8]) -> impl FnOnce(&str, &Path) -> Result<(), String> {
        move |_, dest| fs::write(dest, bytes).map_err(|e| e.to_string())
    }

    #[test]
    fn finds_any_yeet_plugin_file() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!installed(dir.path()));
        assert!(!installed(&dir.path().join("missing")));
        fs::write(dir.path().join("Quadro.rbxm"), "x").unwrap();
        assert!(!installed(dir.path()));
        fs::write(dir.path().join("YeetDev.rbxm"), "x").unwrap();
        assert!(installed(dir.path()));
    }

    #[test]
    fn saves_the_plugin_only_when_the_hash_matches() {
        let dir = tempfile::tempdir().unwrap();
        let plugins = dir.path().join("Plugins");
        install_checked(&plugins, "u", &sha256_hex(b"plugin"), write(b"plugin")).unwrap();
        assert_eq!(fs::read(plugins.join("Yeet.rbxm")).unwrap(), b"plugin");
        assert!(!plugins.join("Yeet.rbxm.part").exists());

        let other = dir.path().join("Other");
        assert!(install_checked(&other, "u", &sha256_hex(b"plugin"), write(b"tampered")).is_err());
        assert!(!other.join("Yeet.rbxm").exists());
        assert!(!other.join("Yeet.rbxm.part").exists());

        assert_eq!(install_checked(&other, "u", "h", |_, _| Err("offline".into())), Err("offline".into()));
    }

    #[test]
    fn project_needs_its_project_file() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!has_project(dir.path()));
        fs::write(dir.path().join("default.project.json"), "{}").unwrap();
        assert!(has_project(dir.path()));
    }

    #[test]
    #[ignore = "downloads the real plugin from GitHub"]
    fn downloads_the_pinned_release() {
        let dir = tempfile::tempdir().unwrap();
        install(dir.path(), crate::lsp::curl).unwrap();
        assert!(installed(dir.path()));
    }
}
