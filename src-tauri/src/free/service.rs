use super::admin::{self, Link};
use super::{Free, FreePhase};
use crate::process;
use crate::vault::Vault;
use std::ffi::OsString;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

const READY_WAIT: Duration = Duration::from_secs(20);
const STABLE: Duration = Duration::from_secs(60);
const MAX_FAILURES: u32 = 3;
const TICK: Duration = Duration::from_millis(100);

#[derive(Clone, Debug)]
pub struct Paths {
    pub node: PathBuf,
    pub server: PathBuf,
}

pub enum Located {
    Ready(Paths),
    NoNode,
    Missing,
}

pub fn locate_with(node: Option<OsString>, server: Option<OsString>, path_var: Option<OsString>, exe_dir: &Path, dev_dir: &Path) -> Located {
    let server_path = server.map(PathBuf::from).filter(|p| p.is_file()).or_else(|| {
        [exe_dir.join("resources/freellm/server.mjs"), dev_dir.join("resources/freellm/server.mjs")].into_iter().find(|p| p.is_file())
    });
    let Some(server_path) = server_path else { return Located::Missing };
    let is_cmd = server_path.extension().is_some_and(|e| e.eq_ignore_ascii_case("cmd"));
    let bundled = server_path.with_file_name("node.exe");
    let node_path = node.map(PathBuf::from).filter(|p| p.is_file()).or_else(|| bundled.is_file().then_some(bundled)).or_else(|| on_path(path_var.as_deref(), &["node.exe", "node"]));
    match node_path {
        Some(node) => Located::Ready(Paths { node, server: server_path }),
        None if is_cmd => Located::Ready(Paths { node: PathBuf::new(), server: server_path }),
        None => Located::NoNode,
    }
}

pub fn locate() -> Located {
    let exe_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(PathBuf::from)).unwrap_or_default();
    locate_with(std::env::var_os("FLUW_NODE"), std::env::var_os("FLUW_FREELLM"), std::env::var_os("PATH"), &exe_dir, Path::new(env!("CARGO_MANIFEST_DIR")))
}

fn on_path(path_var: Option<&std::ffi::OsStr>, names: &[&str]) -> Option<PathBuf> {
    std::env::split_paths(path_var?).flat_map(|dir| names.iter().map(move |n| dir.join(n))).find(|p| p.is_file())
}

fn free_port() -> Result<u16, String> {
    TcpListener::bind(("127.0.0.1", 0)).and_then(|l| l.local_addr()).map(|a| a.port()).map_err(|e| format!("No free port for the router: {e}"))
}

fn fresh_secret() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| format!("Couldn't make the free models key: {e}"))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

pub fn secret(dir: &Path, vault: &dyn Vault) -> Result<String, String> {
    let valid = |key: &String| key.len() == 64 && key.chars().all(|c| c.is_ascii_hexdigit());
    if let Some(key) = vault.get()?.filter(valid) {
        return Ok(key);
    }
    let key = match std::fs::read_to_string(dir.join("secret")).ok().map(|t| t.trim().to_string()).filter(valid) {
        Some(key) => key,
        None if dir.join("freeapi.db").exists() => return Err("The free models key is missing. Remove the free folder in Fluw's data to start over".into()),
        None => fresh_secret()?,
    };
    vault.set(&key)?;
    Ok(key)
}

fn stopped(when: &str, status: std::process::ExitStatus) -> String {
    match status.code() {
        Some(code) => format!("The free models router stopped {when}(exit code {code})"),
        None => format!("The free models router stopped {when}unexpectedly"),
    }
}

enum Outcome {
    Cancelled,
    Failed(String),
}

fn run_once(free: &Arc<Free>, generation: u64, paths: &Paths) -> Outcome {
    let dir = free.dir();
    let secret = match secret(&dir, free.vault()) {
        Ok(s) => s,
        Err(e) => return Outcome::Failed(e),
    };
    let port = match free_port() {
        Ok(p) => p,
        Err(e) => return Outcome::Failed(e),
    };
    let cwd = paths.server.parent().map(Path::to_path_buf).unwrap_or_default();
    let is_cmd = paths.server.extension().is_some_and(|e| e.eq_ignore_ascii_case("cmd"));
    let mut cmd = if is_cmd { process::command(&paths.server, &cwd) } else {
        let mut c = process::command(&paths.node, &cwd);
        c.arg(&paths.server);
        c
    };
    cmd.env("PORT", port.to_string())
        .env("HOST", "127.0.0.1")
        .env("FREEAPI_DB_PATH", dir.join("freeapi.db"))
        .env("ENCRYPTION_KEY", &secret)
        .env("NODE_ENV", "production")
        .env("FREEAPI_DESKTOP", "1")
        .env("CATALOG_SYNC_DISABLED", "1")
        .env("IMAGE_NORMALIZE", "off")
        .env("CUSTOM_MODEL_SYNC_INTERVAL_MS", "0")
        .env("FREEAPI_VERSION", free.version())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return Outcome::Failed(format!("Couldn't start the router: {e}")),
    };
    process::bind_to_job(&child);
    free.set_pid(generation, child.id());
    let started = Instant::now();
    loop {
        if !free.is_current(generation) {
            process::kill_tree(child.id());
            let _ = child.wait();
            return Outcome::Cancelled;
        }
        if let Ok(Some(status)) = child.try_wait() {
            return Outcome::Failed(stopped("while starting ", status));
        }
        if admin::alive(port) {
            break;
        }
        if started.elapsed() > READY_WAIT {
            process::kill_tree(child.id());
            let _ = child.wait();
            return Outcome::Failed("The router didn't start in 20 seconds".into());
        }
        thread::sleep(TICK);
    }
    let linked = admin::session(port).and_then(|token| {
        let link = Link { port, token: &token, hide: &[] };
        admin::anthropic_map(&link)?;
        let unified = admin::unified_key(&link)?;
        Ok((token, unified))
    });
    let (token, unified) = match linked {
        Ok(pair) => pair,
        Err(e) => {
            process::kill_tree(child.id());
            let _ = child.wait();
            return Outcome::Failed(e);
        }
    };
    if !free.set_running(generation, port, token, unified) {
        process::kill_tree(child.id());
        let _ = child.wait();
        return Outcome::Cancelled;
    }
    free.sync_nvidia_now();
    loop {
        if !free.is_current(generation) {
            process::kill_tree(child.id());
            let _ = child.wait();
            return Outcome::Cancelled;
        }
        if let Ok(Some(status)) = child.try_wait() {
            return Outcome::Failed(stopped("", status));
        }
        thread::sleep(TICK);
    }
}

pub fn supervise(free: Arc<Free>, generation: u64, paths: Paths) {
    let mut failures = 0u32;
    loop {
        if !free.set_phase(generation, FreePhase::Starting) {
            return;
        }
        let started = Instant::now();
        let message = match run_once(&free, generation, &paths) {
            Outcome::Cancelled => return,
            Outcome::Failed(message) => message,
        };
        if started.elapsed() > STABLE {
            failures = 0;
        }
        failures += 1;
        if !free.set_crashed(generation, message) || failures >= MAX_FAILURES {
            return;
        }
        let until = Instant::now() + free.retry_delay();
        while Instant::now() < until {
            if !free.is_current(generation) {
                return;
            }
            thread::sleep(Duration::from_millis(20));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::File;

    #[test]
    fn secret_is_made_once_and_kept_in_the_vault() {
        let dir = tempfile::tempdir().unwrap();
        let vault = File(dir.path().join("vault"));
        let first = secret(dir.path(), &vault).unwrap();
        assert_eq!(first.len(), 64);
        assert_eq!(vault.get().unwrap().as_deref(), Some(first.as_str()));
        assert!(!dir.path().join("secret").exists());
        assert_eq!(secret(dir.path(), &vault).unwrap(), first);
    }

    #[test]
    fn an_old_secret_file_is_copied_into_the_vault_and_left_for_older_builds() {
        let dir = tempfile::tempdir().unwrap();
        let old = "ab".repeat(32);
        std::fs::write(dir.path().join("secret"), format!("{old}\n")).unwrap();
        std::fs::write(dir.path().join("freeapi.db"), "").unwrap();
        let vault = File(dir.path().join("vault"));
        assert_eq!(secret(dir.path(), &vault).unwrap(), old);
        assert_eq!(vault.get().unwrap(), Some(old));
        assert!(dir.path().join("secret").exists());
    }

    #[test]
    fn a_lost_secret_next_to_a_database_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let vault = File(dir.path().join("vault"));
        std::fs::write(dir.path().join("freeapi.db"), "").unwrap();
        assert!(secret(dir.path(), &vault).unwrap_err().contains("key is missing"));
        std::fs::write(dir.path().join("secret"), "not hex").unwrap();
        assert!(secret(dir.path(), &vault).is_err());
    }

    #[test]
    fn locate_reports_what_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let server = dir.path().join("server.mjs");
        assert!(matches!(locate_with(None, Some(server.clone().into()), None, dir.path(), dir.path()), Located::Missing));
        std::fs::write(&server, "").unwrap();
        assert!(matches!(locate_with(None, Some(server.clone().into()), None, dir.path(), dir.path()), Located::NoNode));
        let node = dir.path().join("node.exe");
        std::fs::write(&node, "").unwrap();
        let path = std::env::join_paths([dir.path()]).unwrap();
        match locate_with(None, Some(server.clone().into()), Some(path), dir.path(), dir.path()) {
            Located::Ready(p) => assert_eq!(p.node, node),
            _ => panic!("expected ready"),
        }
        let bundled = tempfile::tempdir().unwrap();
        let near = bundled.path().join("server.mjs");
        std::fs::write(&near, "").unwrap();
        std::fs::write(bundled.path().join("node.exe"), "").unwrap();
        let path = std::env::join_paths([dir.path()]).unwrap();
        match locate_with(None, Some(near.into()), Some(path), dir.path(), dir.path()) {
            Located::Ready(p) => assert_eq!(p.node, bundled.path().join("node.exe")),
            _ => panic!("expected ready"),
        }
    }
}
