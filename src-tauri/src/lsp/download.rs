use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::process::Command;
use std::time::{Duration, SystemTime};

pub const VERSION: &str = "1.70.1";
const TYPES_URL: &str =
    "https://raw.githubusercontent.com/JohnnyMorganz/luau-lsp/main/scripts/globalTypes.PluginSecurity.d.luau";
const DOCS_URL: &str =
    "https://raw.githubusercontent.com/MaximumADHD/Roblox-Client-Tracker/roblox/api-docs/en-us.json";
const TYPES_MAX_AGE: Duration = Duration::from_secs(7 * 86_400);
static LOCK: Mutex<()> = Mutex::new(());

pub struct Install {
    pub exe: PathBuf,
    pub types: Option<PathBuf>,
    pub docs: Option<PathBuf>,
    pub warning: Option<String>,
}

pub fn command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    command
}

fn asset() -> Result<(&'static str, &'static str), String> {
    if cfg!(windows) {
        Ok(("luau-lsp-win64.zip", "64225b9738102a30de6ee09fb28e5a3827edc402ecf2a6364af570312468159f"))
    } else if cfg!(target_os = "macos") {
        Ok(("luau-lsp-macos.zip", "7d3936e8dec6dc77547abd061d2e950da392562a5f94858b880f23dba50d84cd"))
    } else {
        Err("This system has no luau-lsp binary configured.".into())
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

pub fn is_stale(path: &Path, max_age: Duration, now: SystemTime) -> bool {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| now.duration_since(t).ok())
        .is_none_or(|age| age > max_age)
}

pub(crate) fn curl(url: &str, dest: &Path) -> Result<(), String> {
    let status = command("curl")
        .args(["-fsSL", "--retry", "2", "--connect-timeout", "15", "--speed-limit", "1024", "--speed-time", "30", "-o"])
        .arg(dest)
        .arg(url)
        .status()
        .map_err(|e| format!("Couldn't find curl: {e}"))?;
    if status.success() { Ok(()) } else { Err(format!("Download failed: {url}")) }
}

fn fetch_if_stale(url: &str, dest: &Path, fetch: impl FnOnce(&str, &Path) -> Result<(), String>) -> Result<PathBuf, String> {
    let mut failed = None;
    if is_stale(dest, TYPES_MAX_AGE, SystemTime::now()) {
        let part = dest.with_extension("part");
        match fetch(url, &part) {
            Ok(()) => {
                let _ = fs::rename(&part, dest);
            }
            Err(e) => failed = Some(e),
        }
    }
    if dest.exists() { Ok(dest.to_path_buf()) } else { Err(failed.unwrap_or_else(|| format!("Download failed: {url}"))) }
}

fn install(dir: &Path, exe: &Path, fetch: impl FnOnce(&Path) -> Result<(), String>) -> Result<(), String> {
    let done = dir.join(".ok");
    if done.exists() && exe.exists() {
        return Ok(());
    }
    let _ = fs::remove_dir_all(dir);
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    fetch(dir)?;
    if !exe.exists() {
        return Err("Couldn't extract luau-lsp.".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(exe, fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
    }
    fs::write(&done, VERSION).map_err(|e| e.to_string())
}

fn fetch_release(dir: &Path) -> Result<(), String> {
    let (name, sha) = asset()?;
    let zip = dir.join(name);
    curl(&format!("https://github.com/JohnnyMorganz/luau-lsp/releases/download/{VERSION}/{name}"), &zip)?;
    let bytes = fs::read(&zip).map_err(|e| e.to_string())?;
    if sha256_hex(&bytes) != sha {
        let _ = fs::remove_file(&zip);
        return Err("The downloaded luau-lsp doesn't match the expected hash.".into());
    }
    let extracted = command("tar").arg("-xf").arg(&zip).arg("-C").arg(dir).status();
    let _ = fs::remove_file(&zip);
    if extracted.is_ok_and(|s| s.success()) { Ok(()) } else { Err("Couldn't extract luau-lsp.".into()) }
}

pub fn ensure(bin: &Path) -> Result<Install, String> {
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = bin.join(format!("luau-lsp-{VERSION}"));
    let exe = dir.join(if cfg!(windows) { "luau-lsp.exe" } else { "luau-lsp" });
    install(&dir, &exe, fetch_release)?;
    let types = fetch_if_stale(TYPES_URL, &bin.join("roblox-types.d.luau"), curl);
    let docs = fetch_if_stale(DOCS_URL, &bin.join("roblox-docs.json"), curl).ok();
    let warning = types.as_ref().err().map(|e| format!("Roblox types couldn't be downloaded, so Luau checks miss Roblox APIs. {e}"));
    Ok(Install { exe, types: types.ok(), docs, warning })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_known_vector() {
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn stale_when_missing_or_old() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("tipos.d.luau");
        let week = Duration::from_secs(7 * 86_400);
        assert!(is_stale(&file, week, SystemTime::now()));
        fs::write(&file, "x").unwrap();
        assert!(!is_stale(&file, week, SystemTime::now()));
        assert!(is_stale(&file, week, SystemTime::now() + Duration::from_secs(8 * 86_400)));
    }

    #[test]
    fn interrupted_install_is_retried_and_finished_one_is_kept() {
        let bin = tempfile::tempdir().unwrap();
        let dir = bin.path().join("luau-lsp");
        let exe = dir.join("luau-lsp.exe");
        let partial = install(&dir, &exe, |d| {
            fs::write(d.join("luau-lsp.exe"), "metade").unwrap();
            Err("interrompido".into())
        });
        assert!(partial.is_err());
        install(&dir, &exe, |d| fs::write(d.join("luau-lsp.exe"), "inteiro").map_err(|e| e.to_string())).unwrap();
        assert_eq!(fs::read_to_string(&exe).unwrap(), "inteiro");
        install(&dir, &exe, |_| panic!("should not download again")).unwrap();
        fs::remove_file(&exe).unwrap();
        install(&dir, &exe, |d| fs::write(d.join("luau-lsp.exe"), "de novo").map_err(|e| e.to_string())).unwrap();
        assert_eq!(fs::read_to_string(&exe).unwrap(), "de novo");
    }

    #[test]
    fn a_failed_types_download_is_reported_unless_an_older_copy_exists() {
        let bin = tempfile::tempdir().unwrap();
        let dest = bin.path().join("roblox-types.d.luau");
        let offline = |_: &str, _: &Path| Err("Download failed: types".to_string());
        assert_eq!(fetch_if_stale("types", &dest, offline), Err("Download failed: types".into()));
        fetch_if_stale("types", &dest, |_, part| fs::write(part, "types").map_err(|e| e.to_string())).unwrap();
        assert_eq!(fs::read_to_string(&dest).unwrap(), "types");
        let old = SystemTime::now() - Duration::from_secs(8 * 86_400);
        fs::File::options().write(true).open(&dest).unwrap().set_modified(old).unwrap();
        assert_eq!(fetch_if_stale("types", &dest, offline), Ok(dest.clone()));
    }
}
