use super::channel;
use crate::process;
use serde::Deserialize;
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Deserialize, Debug, Clone, PartialEq)]
pub struct Entry {
    pub pid: u32,
    pub port: u16,
    pub project_root: String,
    #[serde(default)]
    pub started_at: u64,
    pub editor: Option<String>,
}

#[derive(Deserialize)]
struct RegistryFile {
    version: u32,
    #[serde(default)]
    daemons: Vec<Value>,
}

#[derive(Clone)]
pub struct Registry {
    file: Option<PathBuf>,
    is_daemon: fn(u32) -> bool,
}

pub fn normalize(root: &str) -> String {
    let plain = match (root.strip_prefix(r"\\?\UNC\"), root.strip_prefix(r"\\?\")) {
        (Some(rest), _) => format!(r"\\{rest}"),
        (None, Some(rest)) => rest.to_string(),
        (None, None) => root.to_string(),
    };
    let plain = plain.replace('\\', "/").to_lowercase();
    let trimmed = plain.trim_end_matches('/');
    if trimmed.is_empty() || trimmed.ends_with(':') {
        format!("{trimmed}/")
    } else {
        trimmed.to_string()
    }
}

pub fn read(file: &Path) -> Vec<Entry> {
    let Ok(text) = std::fs::read_to_string(file) else { return Vec::new() };
    let Ok(parsed) = serde_json::from_str::<RegistryFile>(text.trim_start_matches('\u{feff}')) else {
        return Vec::new();
    };
    if parsed.version != 1 {
        return Vec::new();
    }
    parsed.daemons.into_iter().filter_map(|row| serde_json::from_value(row).ok()).collect()
}

pub fn find(entries: &[Entry], root: &Path) -> Option<Entry> {
    let want = normalize(&root.to_string_lossy());
    entries.iter().filter(|e| normalize(&e.project_root) == want).max_by_key(|e| e.started_at).cloned()
}

fn names_daemon(listing: &str) -> bool {
    listing.to_lowercase().contains("yeet-daemon")
}

pub fn is_daemon(pid: u32) -> bool {
    let pid = pid.to_string();
    let here = Path::new(".");
    let output = if cfg!(windows) {
        process::command("tasklist", here).args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"]).output()
    } else {
        process::command("ps", here).args(["-p", &pid, "-o", "comm="]).output()
    };
    output.is_ok_and(|o| names_daemon(&String::from_utf8_lossy(&o.stdout)))
}

impl Registry {
    pub fn system() -> Self {
        Self { file: dirs::home_dir().map(|home| home.join(".yeet").join("daemons.json")), is_daemon }
    }

    pub fn with(file: PathBuf, is_daemon: fn(u32) -> bool) -> Self {
        Self { file: Some(file), is_daemon }
    }

    pub fn live(&self, root: &Path) -> Option<Entry> {
        let entry = find(&read(self.file.as_deref()?), root)?;
        if !(self.is_daemon)(entry.pid) {
            return None;
        }
        let info = channel::discover(entry.port)?;
        (normalize(&info.project_root) == normalize(&root.to_string_lossy())).then_some(entry)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::net::TcpListener;
    use std::thread;

    fn daemon(root: &str) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let root = root.to_string();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let root = root.clone();
                thread::spawn(move || {
                    let Ok(mut ws) = tungstenite::accept(stream) else { return };
                    let _ = ws.read();
                    let info = json!({"type": "daemon_info", "project_root": root, "plugin_connected": false});
                    let _ = ws.send(tungstenite::Message::text(info.to_string()));
                    let _ = ws.read();
                });
            }
        });
        port
    }

    fn register(dir: &Path, rows: Vec<Value>) -> PathBuf {
        let file = dir.join("daemons.json");
        std::fs::write(&file, json!({"version": 1, "daemons": rows}).to_string()).unwrap();
        file
    }

    #[test]
    fn normalize_ignores_prefix_slashes_case_and_trailing_separator() {
        assert_eq!(normalize(r"\\?\C:\Jogos\Meu\"), "c:/jogos/meu");
        assert_eq!(normalize("C:/Jogos/Meu"), "c:/jogos/meu");
        assert_eq!(normalize(r"\\?\UNC\srv\share\x"), "//srv/share/x");
        assert_eq!(normalize(r"C:\"), "c:/");
    }

    #[test]
    fn read_skips_bad_rows_and_unknown_versions() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("daemons.json");
        assert!(read(&file).is_empty());
        std::fs::write(&file, "not json").unwrap();
        assert!(read(&file).is_empty());
        std::fs::write(&file, r#"{"version":2,"daemons":[]}"#).unwrap();
        assert!(read(&file).is_empty());
        let good = json!({"pid": 10, "port": 34872, "project_root": "C:\\a", "started_at": 5});
        std::fs::write(&file, format!("\u{feff}{}", json!({"version": 1, "daemons": [good, {"pid": "x"}]}))).unwrap();
        assert_eq!(read(&file), [Entry { pid: 10, port: 34872, project_root: "C:\\a".into(), started_at: 5, editor: None }]);
        let vscode = json!({"pid": 11, "port": 34873, "project_root": "C:\\b", "editor": "vscode"});
        std::fs::write(&file, json!({"version": 1, "daemons": [vscode]}).to_string()).unwrap();
        assert_eq!(read(&file)[0].editor.as_deref(), Some("vscode"));
    }

    #[test]
    fn live_finds_the_daemon_of_this_project() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("proj");
        let text = root.to_string_lossy().into_owned();
        let port = daemon(&text);
        let row = json!({"pid": 77, "port": port, "project_root": text, "started_at": 1});
        let registry = Registry::with(register(dir.path(), vec![row]), |_| true);
        assert_eq!(registry.live(&root).map(|e| (e.pid, e.port)), Some((77, port)));
    }

    #[test]
    fn live_ignores_other_projects_dead_pids_and_wrong_answers() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("proj");
        let text = root.to_string_lossy().into_owned();
        let port = daemon(&text);
        let other = daemon("C:/elsewhere");
        let row = |port: u16, project: &str| json!({"pid": 1, "port": port, "project_root": project});
        let elsewhere = Registry::with(register(dir.path(), vec![row(port, "C:/elsewhere")]), |_| true);
        assert_eq!(elsewhere.live(&root), None);
        let dead = Registry::with(register(dir.path(), vec![row(port, &text)]), |_| false);
        assert_eq!(dead.live(&root), None);
        let liar = Registry::with(register(dir.path(), vec![row(other, &text)]), |_| true);
        assert_eq!(liar.live(&root), None);
        let closed = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let gone = Registry::with(register(dir.path(), vec![row(closed, &text)]), |_| true);
        assert_eq!(gone.live(&root), None);
        assert_eq!(Registry::with(dir.path().join("none.json"), |_| true).live(&root), None);
    }

    #[test]
    fn edge_timing_of_a_closed_port_probe_and_a_tasklist_check() {
        let closed = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let started = std::time::Instant::now();
        assert!(channel::discover(closed).is_none());
        let probe = started.elapsed();
        let started = std::time::Instant::now();
        assert!(!is_daemon(u32::MAX - 1));
        let tasklist = started.elapsed();
        eprintln!("edge timing: discover on a closed port {probe:?}, tasklist for a dead pid {tasklist:?}");
        assert!(probe < std::time::Duration::from_secs(1), "{probe:?}");
    }

    #[test]
    fn only_a_process_named_yeet_daemon_counts() {
        assert!(names_daemon("\"yeet-daemon.exe\",\"123\",\"Console\""));
        assert!(!names_daemon("INFO: No tasks are running which match the specified criteria."));
        assert!(!is_daemon(std::process::id()));
    }
}
