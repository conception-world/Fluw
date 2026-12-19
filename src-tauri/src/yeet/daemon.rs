use regex::Regex;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::LazyLock;

pub const VERSION: &str = "0.7.0";
pub const LOG_LINES: usize = 500;
pub const LINE_MAX: usize = 4096;

static TOKEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^yeet-auth-token:\s*([0-9a-fA-F]{16,})\s*$").unwrap());
static PORT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^yeet-port:\s*(\d{1,5})\s*$").unwrap());
static PROGRESS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^yeet-progress:\s*scanned\s+(\d+)\s+files\s*$").unwrap());
static OWNER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\(pid (\d+), port \d+\)").unwrap());
static ANSI: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\x1b\[[0-9;]*m").unwrap());

#[derive(Debug, PartialEq, Eq)]
pub enum Marker {
    Token(String),
    Port(u16),
    Progress(u64),
}

pub fn marker(line: &str) -> Option<Marker> {
    if let Some(caps) = TOKEN.captures(line) {
        return Some(Marker::Token(caps[1].to_string()));
    }
    if let Some(caps) = PROGRESS.captures(line) {
        return caps[1].parse().ok().map(Marker::Progress);
    }
    let port: u16 = PORT.captures(line)?[1].parse().ok()?;
    (port > 0).then_some(Marker::Port(port))
}

pub fn locked(line: &str) -> Option<Option<u32>> {
    line.contains("another yeet-daemon is already serving").then(|| OWNER.captures(line).and_then(|caps| caps[1].parse().ok()))
}

pub fn clean(line: &str) -> String {
    let mut line = ANSI.replace_all(line.trim_end_matches('\r'), "").into_owned();
    if line.len() > LINE_MAX {
        let cut = (0..=LINE_MAX).rev().find(|&i| line.is_char_boundary(i)).unwrap_or(0);
        line.truncate(cut);
        line.push('…');
    }
    line
}

pub fn binary_name() -> &'static str {
    if cfg!(windows) { "yeet-daemon.exe" } else { "yeet-daemon" }
}

pub fn resolve(configured: &str, exe_dir: &Path) -> Result<PathBuf, String> {
    let configured = configured.trim();
    let path = if configured.is_empty() { exe_dir.join(binary_name()) } else { PathBuf::from(configured) };
    if path.is_file() { Ok(path) } else { Err("Yeet daemon not found. Run npm run yeet-daemon".into()) }
}

pub fn spawn(bin: &Path, root: &Path) -> Result<Child, String> {
    let mut cmd = crate::process::command(bin, root);
    cmd.arg(root).env("YEET_EDITOR", "fluw").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    if std::env::var_os("RUST_LOG").is_none() {
        cmd.env("RUST_LOG", "yeet_daemon=info");
    }
    let child = cmd.spawn().map_err(|e| format!("The Yeet daemon didn't start: {e}"))?;
    crate::process::bind_to_job(&child);
    Ok(child)
}

#[derive(Default)]
pub struct Log(VecDeque<String>);

impl Log {
    pub fn push(&mut self, line: String) {
        if self.0.len() == LOG_LINES {
            self.0.pop_front();
        }
        self.0.push_back(line);
    }

    pub fn lines(&self) -> Vec<String> {
        self.0.iter().cloned().collect()
    }

    pub fn tail(&self, n: usize) -> Vec<String> {
        self.0.iter().skip(self.0.len().saturating_sub(n)).cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_token_and_port_markers() {
        let token = "a".repeat(64);
        assert_eq!(marker(&format!("yeet-auth-token: {token}")), Some(Marker::Token(token)));
        assert_eq!(marker("yeet-port: 34873"), Some(Marker::Port(34873)));
        assert_eq!(marker("yeet-port:34872  "), Some(Marker::Port(34872)));
        assert_eq!(marker("yeet-port: 0"), None);
        assert_eq!(marker("yeet-port: 70000"), None);
        assert_eq!(marker("INFO yeet-port: 34872"), None);
        assert_eq!(marker("yeet-auth-token: xyz"), None);
        assert_eq!(marker("yeet-daemon starting version=\"0.7.0\""), None);
        assert_eq!(marker("yeet-progress: scanned 1234 files"), Some(Marker::Progress(1234)));
        assert_eq!(marker("yeet-progress: scanned 0 files"), Some(Marker::Progress(0)));
        assert_eq!(marker("INFO yeet-progress: scanned 3 files"), None);
    }

    #[test]
    fn reads_the_owner_from_the_second_daemon_error() {
        let tail = ". Stop it, or connect to it, instead of starting a second one; this daemon exits without touching .yeet/";
        assert_eq!(locked(&format!("Error: another yeet-daemon is already serving c:/jogos/x (pid 4321, port 34873){tail}")), Some(Some(4321)));
        assert_eq!(locked(&format!("Error: another yeet-daemon is already serving c:/jogos/x{tail}")), Some(None));
        assert_eq!(locked("Error: load default.project.json"), None);
    }

    #[test]
    fn clean_strips_ansi_and_carriage_return() {
        assert_eq!(clean("\u{1b}[32m INFO\u{1b}[0m pronto\r"), " INFO pronto");
    }

    #[test]
    fn clean_caps_a_long_line_on_a_char_boundary() {
        let long = "é".repeat(LINE_MAX);
        let line = clean(&long);
        assert!(line.len() <= LINE_MAX + '…'.len_utf8());
        assert!(line.ends_with('…'));
        assert_eq!(clean(&"a".repeat(LINE_MAX)), "a".repeat(LINE_MAX));
    }

    #[test]
    fn resolve_prefers_configured_path_then_sidecar() {
        let dir = tempfile::tempdir().unwrap();
        let sidecar = dir.path().join(binary_name());
        assert!(resolve("", dir.path()).unwrap_err().contains("npm run yeet-daemon"));
        std::fs::write(&sidecar, "").unwrap();
        assert_eq!(resolve("  ", dir.path()).unwrap(), sidecar);
        let custom = dir.path().join("outro.exe");
        assert!(resolve(&custom.to_string_lossy(), dir.path()).is_err());
        std::fs::write(&custom, "").unwrap();
        assert_eq!(resolve(&custom.to_string_lossy(), dir.path()).unwrap(), custom);
    }

    #[test]
    fn log_keeps_last_lines() {
        let mut log = Log::default();
        for i in 0..(LOG_LINES + 3) {
            log.push(format!("l{i}"));
        }
        let lines = log.lines();
        assert_eq!(lines.len(), LOG_LINES);
        assert_eq!(lines[0], "l3");
        assert_eq!(log.tail(2), [format!("l{}", LOG_LINES + 1), format!("l{}", LOG_LINES + 2)]);
        assert!(Log::default().tail(5).is_empty());
    }
}
