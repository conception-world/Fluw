use super::Provider;
use crate::agent::runtime::write_atomic;
use crate::agent::claude;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{LazyLock, Mutex, mpsc};
use std::time::{Duration, SystemTime};

const TIMEOUT: Duration = Duration::from_secs(5);
const NPM_TIMEOUT: Duration = Duration::from_secs(10);
const LATEST_AGE: u64 = 24 * 60 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    Vscode,
    Store,
    Npm,
    Own,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Cli {
    pub provider: Provider,
    pub installed: bool,
    pub version: Option<String>,
    pub latest: Option<String>,
    pub install_call: String,
    pub update_call: Option<String>,
}

pub fn origin_of(exe: &Path) -> Origin {
    let text = exe.to_string_lossy().replace('\\', "/").to_lowercase();
    let in_npm = exe.parent().and_then(Path::file_name).is_some_and(|n| n.eq_ignore_ascii_case("npm"));
    if text.contains("/.vscode/extensions/anthropic.claude-code-") {
        Origin::Vscode
    } else if text.contains("/windowsapps/") {
        Origin::Store
    } else if in_npm || text.contains("/npm/node_modules/") {
        Origin::Npm
    } else {
        Origin::Own
    }
}

pub fn update_line(provider: Provider, origin: Origin, call: &str) -> Option<String> {
    match (origin, provider) {
        (Origin::Npm, Provider::Claude) => Some("npm i -g @anthropic-ai/claude-code@latest".into()),
        (Origin::Npm, Provider::Codex) => Some("npm i -g @openai/codex@latest".into()),
        (Origin::Own, _) => Some(format!("{call} update")),
        _ => None,
    }
}

pub fn install_line(provider: Provider) -> String {
    match provider {
        Provider::Claude if cfg!(windows) => "irm https://claude.ai/install.ps1 | iex".into(),
        Provider::Claude => "curl -fsSL https://claude.ai/install.sh | bash".into(),
        Provider::Codex => "npm install -g @openai/codex".into(),
    }
}

pub fn lookup(name: &str, path_var: Option<&OsStr>) -> Option<PathBuf> {
    let names: Vec<String> = if cfg!(windows) { vec![format!("{name}.exe"), format!("{name}.cmd")] } else { vec![name.to_string()] };
    let path_var = path_var?;
    std::env::split_paths(path_var).find_map(|dir| names.iter().map(|n| dir.join(n)).find(|p| p.is_file()))
}

pub fn find_exe(provider: Provider, over: Option<PathBuf>, path_var: Option<&OsStr>, home: Option<&Path>) -> Option<PathBuf> {
    match provider {
        Provider::Claude => claude::find(over, path_var, home),
        Provider::Codex => over.filter(|p| p.is_file()).or_else(|| lookup("codex", path_var)),
    }
}

pub fn ps_quote(text: &str) -> String {
    text.chars()
        .flat_map(|c| {
            let n = if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}') { 2 } else { 1 };
            std::iter::repeat_n(c, n)
        })
        .collect()
}

pub fn invocation(name: &str, exe: Option<&Path>, path_var: Option<&OsStr>) -> String {
    match exe {
        Some(exe) if lookup(name, path_var).as_deref() != Some(exe) => {
            let text = exe.to_string_lossy();
            if text.chars().any(char::is_control) {
                return name.to_string();
            }
            if cfg!(windows) {
                format!("& '{}'", ps_quote(&text))
            } else {
                format!("'{}'", text.replace('\'', r"'\''"))
            }
        }
        _ => name.to_string(),
    }
}

pub fn output(mut cmd: Command, timeout: Duration) -> Option<Output> {
    let child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().ok()?;
    crate::process::bind_to_job(&child);
    let pid = child.id();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(child.wait_with_output());
    });
    match rx.recv_timeout(timeout) {
        Ok(out) => out.ok(),
        Err(_) => {
            crate::process::kill_tree(pid);
            None
        }
    }
}

fn run(exe: &Path, args: &[&str], timeout: Duration) -> Option<(bool, String)> {
    let mut cmd = crate::process::command(exe, Path::new("."));
    cmd.args(args);
    let out = output(cmd, timeout)?;
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    Some((out.status.success(), text))
}

pub fn first_line(out: &str) -> String {
    out.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default().chars().take(40).collect()
}

pub fn version_number(line: &str) -> Option<String> {
    line.split_whitespace()
        .map(|t| t.trim_start_matches('v'))
        .find(|t| t.chars().next().is_some_and(|c| c.is_ascii_digit()) && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-'))
        .map(String::from)
}

pub fn cli_version(exe: &Path) -> Option<String> {
    run(exe, &["--version"], TIMEOUT)
        .filter(|(ok, _)| *ok)
        .and_then(|(_, out)| version_number(&first_line(&out)))
}

type Stamp = (PathBuf, SystemTime, u64);
static VERSIONS: LazyLock<Mutex<BTreeMap<Stamp, String>>> = LazyLock::new(Mutex::default);

pub fn cached_version(exe: &Path, read: impl Fn(&Path) -> Option<String>) -> Option<String> {
    let Some(stamp) = std::fs::metadata(exe).ok().and_then(|m| Some((exe.to_path_buf(), m.modified().ok()?, m.len()))) else {
        return read(exe);
    };
    if let Some(found) = VERSIONS.lock().unwrap_or_else(|e| e.into_inner()).get(&stamp) {
        return Some(found.clone());
    }
    let version = read(exe)?;
    VERSIONS.lock().unwrap_or_else(|e| e.into_inner()).insert(stamp, version.clone());
    Some(version)
}

#[derive(Serialize, Deserialize, Default)]
struct Cache {
    #[serde(flatten)]
    entries: BTreeMap<String, Fetched>,
}

#[derive(Serialize, Deserialize, Clone)]
struct Fetched {
    version: Option<String>,
    at: u64,
}

pub fn latest_cached(file: &Path, key: &str, now: u64, fetch: impl FnOnce() -> Option<String>) -> Option<String> {
    let mut cache: Cache = std::fs::read_to_string(file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    if let Some(found) = cache.entries.get(key).filter(|f| now.saturating_sub(f.at) < LATEST_AGE) {
        return found.version.clone();
    }
    let previous = cache.entries.get(key).and_then(|f| f.version.clone());
    let version = fetch().or(previous);
    cache.entries.insert(key.into(), Fetched { version: version.clone(), at: now });
    if let Ok(text) = serde_json::to_string(&cache) {
        let _ = write_atomic(file, text.as_bytes());
    }
    version
}

pub fn npm_latest(package: &str) -> Option<String> {
    let npm = if cfg!(windows) { "npm.cmd" } else { "npm" };
    run(Path::new(npm), &["view", package, "version"], NPM_TIMEOUT)
        .filter(|(ok, _)| *ok)
        .and_then(|(_, out)| version_number(&first_line(&out)))
}

pub fn latest_for(provider: Provider, file: &Path, now: u64) -> Option<String> {
    match provider {
        Provider::Codex => latest_cached(file, "codex", now, || npm_latest("@openai/codex")),
        Provider::Claude => None,
    }
}

pub fn status(provider: Provider, exe: Option<&Path>, path_var: Option<&OsStr>, latest: impl FnOnce() -> Option<String>) -> Cli {
    let version = exe.and_then(|exe| cached_version(exe, cli_version));
    let installed = version.is_some();
    let call = invocation(provider.as_str(), exe, path_var);
    let update_call = exe.filter(|_| installed).map(origin_of).and_then(|o| update_line(provider, o, &call));
    Cli {
        provider,
        installed,
        latest: if installed { latest() } else { None },
        version,
        install_call: if provider == Provider::Codex && lookup("npm", path_var).is_none() { String::new() } else { install_line(provider) },
        update_call,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn the_version_is_read_once_until_the_exe_changes() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("tool.exe");
        fs::write(&exe, "a").unwrap();
        let calls = std::cell::Cell::new(0);
        let read = |_: &Path| {
            calls.set(calls.get() + 1);
            Some(format!("1.{}", calls.get()))
        };
        assert_eq!(cached_version(&exe, &read).as_deref(), Some("1.1"));
        assert_eq!(cached_version(&exe, &read).as_deref(), Some("1.1"));
        assert_eq!(calls.get(), 1);
        fs::write(&exe, "bb").unwrap();
        assert_eq!(cached_version(&exe, &read).as_deref(), Some("1.2"));
        let missing = dir.path().join("gone.exe");
        assert_eq!(cached_version(&missing, |_: &Path| None), None);
    }

    #[test]
    fn origin_comes_from_the_exe_path() {
        let at = |p: &str| origin_of(Path::new(p));
        assert_eq!(at("C:/Users/a/.vscode/extensions/anthropic.claude-code-2.1.335-win32-x64/resources/native-binary/claude.exe"), Origin::Vscode);
        assert_eq!(at("C:/Program Files/WindowsApps/OpenAI.Codex_26.1111.9664.0_x64__2p2nqsd0c76g0/app/resources/codex.exe"), Origin::Store);
        assert_eq!(at("C:/Users/a/AppData/Roaming/npm/codex.cmd"), Origin::Npm);
        assert_eq!(at("C:/Users/a/AppData/Roaming/npm/node_modules/@openai/codex/bin/codex.js"), Origin::Npm);
        assert_eq!(at("C:/Users/a/.local/bin/claude.exe"), Origin::Own);
    }

    #[test]
    fn update_command_follows_the_origin() {
        assert_eq!(update_line(Provider::Claude, Origin::Own, "claude").as_deref(), Some("claude update"));
        assert_eq!(update_line(Provider::Codex, Origin::Own, "& 'C:/x/codex.exe'").as_deref(), Some("& 'C:/x/codex.exe' update"));
        assert_eq!(update_line(Provider::Claude, Origin::Npm, "claude").as_deref(), Some("npm i -g @anthropic-ai/claude-code@latest"));
        assert_eq!(update_line(Provider::Codex, Origin::Npm, "codex").as_deref(), Some("npm i -g @openai/codex@latest"));
        assert_eq!(update_line(Provider::Claude, Origin::Vscode, "claude"), None);
        assert_eq!(update_line(Provider::Codex, Origin::Store, "codex"), None);
    }

    #[test]
    fn install_commands() {
        assert_eq!(install_line(Provider::Codex), "npm install -g @openai/codex");
        assert!(install_line(Provider::Claude).contains("claude.ai/install"));
    }

    #[cfg(windows)]
    #[test]
    fn powershell_call_doubles_every_quote_kind() {
        let path = std::env::join_paths(Vec::<PathBuf>::new()).unwrap();
        let curly = Path::new("C:\\Users\\D\u{2019}Angelo\\claude.exe");
        assert_eq!(invocation("claude", Some(curly), Some(&path)), "& 'C:\\Users\\D\u{2019}\u{2019}Angelo\\claude.exe'");
        let all = Path::new("C:\\a'b\u{2018}c\u{201A}d\u{201B}e.exe");
        assert_eq!(invocation("claude", Some(all), Some(&path)), "& 'C:\\a''b\u{2018}\u{2018}c\u{201A}\u{201A}d\u{201B}\u{201B}e.exe'");
    }

    #[test]
    fn control_characters_fall_back_to_the_name() {
        let path = std::env::join_paths(Vec::<PathBuf>::new()).unwrap();
        assert_eq!(invocation("claude", Some(Path::new("C:\\x\nclaude.exe")), Some(&path)), "claude");
    }

    #[test]
    fn call_is_the_name_on_path_and_the_quoted_path_elsewhere() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join(if cfg!(windows) { "codex.exe" } else { "codex" });
        fs::write(&exe, "").unwrap();
        let path = std::env::join_paths([dir.path()]).unwrap();
        assert_eq!(invocation("codex", Some(&exe), Some(&path)), "codex");
        assert_eq!(invocation("codex", None, Some(&path)), "codex");
        let other = Path::new("D:/Meu App/it's/codex.exe");
        let quoted = if cfg!(windows) { "& 'D:/Meu App/it''s/codex.exe'" } else { r"'D:/Meu App/it'\''s/codex.exe'" };
        assert_eq!(invocation("codex", Some(other), Some(&path)), quoted);
    }

    #[test]
    fn version_is_the_number_in_the_first_line() {
        assert_eq!(version_number("2.1.346 (Claude Code)").as_deref(), Some("2.1.346"));
        assert_eq!(version_number("codex-cli 0.174.0").as_deref(), Some("0.174.0"));
        assert_eq!(version_number("v1.2.3-beta.1").as_deref(), Some("1.2.3-beta.1"));
        assert_eq!(version_number("no number here"), None);
        assert_eq!(first_line("\n  2.1.334 (Claude Code)  \nmais"), "2.1.334 (Claude Code)");
    }

    #[test]
    fn latest_is_fetched_once_a_day_and_survives_a_failed_fetch() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("latest.json");
        let t0 = 1_000_000;
        assert_eq!(latest_cached(&file, "codex", t0, || Some("0.99.2".into())).as_deref(), Some("0.99.2"));
        assert_eq!(latest_cached(&file, "codex", t0 + 3600, || panic!("fetched again")).as_deref(), Some("0.99.2"));
        assert_eq!(latest_cached(&file, "codex", t0 + LATEST_AGE + 1, || None).as_deref(), Some("0.99.2"));
        assert_eq!(latest_cached(&file, "codex", t0 + LATEST_AGE + 60, || panic!("retried too soon")).as_deref(), Some("0.99.2"));
        assert_eq!(latest_cached(&file, "codex", t0 + 3 * LATEST_AGE, || Some("1.0.0".into())).as_deref(), Some("1.0.0"));
    }

    #[test]
    fn missing_cli_is_not_installed_and_offers_the_installer() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(if cfg!(windows) { "npm.cmd" } else { "npm" }), "").unwrap();
        let cli = status(Provider::Codex, None, Some(dir.path().as_os_str()), || panic!("no latest without the cli"));
        assert!(!cli.installed && cli.version.is_none() && cli.update_call.is_none() && cli.latest.is_none());
        assert_eq!(cli.install_call, "npm install -g @openai/codex");
    }

    #[test]
    fn codex_without_npm_has_no_install_command() {
        assert_eq!(status(Provider::Codex, None, None, || None).install_call, "");
        assert_eq!(status(Provider::Claude, None, None, || None).install_call, install_line(Provider::Claude));
    }

    #[cfg(windows)]
    #[test]
    fn installed_cli_reports_version_and_update_call() {
        let dir = tempfile::tempdir().unwrap();
        let fake = dir.path().join("codex.cmd");
        fs::write(&fake, "@echo off\r\necho codex-cli 0.98.0\r\n").unwrap();
        let cli = status(Provider::Codex, Some(&fake), None, || Some("0.99.2".into()));
        assert!(cli.installed);
        assert_eq!(cli.version.as_deref(), Some("0.98.0"));
        assert_eq!(cli.latest.as_deref(), Some("0.99.2"));
        assert_eq!(cli.update_call, Some(format!("& '{}' update", fake.display())));
    }
}
