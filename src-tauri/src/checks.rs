use crate::git;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Check {
    pub name: String,
    pub run: String,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CheckResult {
    pub name: String,
    pub ok: bool,
    pub output: String,
}

#[derive(Deserialize)]
struct File {
    #[serde(default)]
    check: Vec<Check>,
}

pub fn defs(dir: &Path) -> Result<Vec<Check>, String> {
    if let Ok(bytes) = git::run_bytes(dir, &["show", "HEAD:./.fluw/project.toml"]) {
        let text = String::from_utf8_lossy(&bytes);
        let text = text.trim_start_matches('\u{feff}');
        return toml::from_str::<File>(text)
            .map(|f| f.check)
            .map_err(|e| format!(".fluw/project.toml has an error: {e}"));
    }
    let committed = |name: &str| git::run(dir, &["cat-file", "-e", &format!("HEAD:./{name}")], &[]).is_ok();
    let mut found = Vec::new();
    if committed("selene.toml") {
        found.push(Check { name: "Selene".into(), run: "selene .".into() });
    }
    if committed("stylua.toml") || committed(".stylua.toml") {
        found.push(Check { name: "StyLua".into(), run: "stylua --check .".into() });
    }
    Ok(found)
}

fn tail(text: &str, max: usize) -> String {
    let count = text.chars().count();
    text.chars().skip(count.saturating_sub(max)).collect()
}

fn pump(mut source: impl Read + Send + 'static, sink: Arc<Mutex<Vec<u8>>>) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let mut chunk = [0u8; 4096];
        while let Ok(n) = source.read(&mut chunk) {
            if n == 0 {
                break;
            }
            sink.lock().unwrap().extend_from_slice(&chunk[..n]);
        }
    })
}

fn kill_tree(child: &mut std::process::Child) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = Command::new("taskkill")
            .args(["/T", "/F", "/PID", &child.id().to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(0x0800_0000)
            .status();
    }
    let _ = child.kill();
}

fn run_one(dir: &Path, check: &Check, limit: Duration) -> CheckResult {
    let failed = |output: String| CheckResult { name: check.name.clone(), ok: false, output };
    #[cfg(windows)]
    let mut command = {
        use std::os::windows::process::CommandExt;
        let mut c = Command::new("cmd");
        c.arg("/C").raw_arg(&check.run).creation_flags(0x0800_0000);
        c.env("NoDefaultCurrentDirectoryInExePath", "1");
        c
    };
    #[cfg(not(windows))]
    let mut command = {
        let mut c = Command::new("sh");
        c.args(["-c", &check.run]);
        c
    };
    command.current_dir(dir).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(e) => return failed(format!("Couldn't run the check: {e}")),
    };
    let buffer = Arc::new(Mutex::new(Vec::new()));
    let readers: Vec<_> = [
        child.stdout.take().map(|s| pump(s, buffer.clone())),
        child.stderr.take().map(|s| pump(s, buffer.clone())),
    ]
    .into_iter()
    .flatten()
    .collect();
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status.success()),
            Ok(None) if start.elapsed() >= limit => break None,
            Ok(None) => thread::sleep(Duration::from_millis(100)),
            Err(e) => return failed(format!("Couldn't wait for the check: {e}")),
        }
    };
    if status.is_none() {
        kill_tree(&mut child);
        let _ = child.wait();
    } else {
        for reader in readers {
            let _ = reader.join();
        }
    }
    let text = String::from_utf8_lossy(&buffer.lock().unwrap()).trim().to_string();
    let mut output = tail(&text, 4000);
    if status.is_none() {
        output.push_str(&format!("\nStopped after {}s", limit.as_secs()));
    }
    CheckResult { name: check.name.clone(), ok: status == Some(true), output }
}

pub fn run_all(dir: &Path, defs: &[Check], limit: Duration) -> Vec<CheckResult> {
    defs.iter().map(|check| run_one(dir, check, limit)).collect()
}

pub fn commit(dir: &Path, paths: &[String], message: &str) -> Result<String, String> {
    if paths.is_empty() {
        return Err("Nothing to commit".to_string());
    }
    for path in paths {
        git::safe_rel(dir, path)?;
    }
    let mut known_args = vec!["ls-files", "--"];
    known_args.extend(paths.iter().map(String::as_str));
    let known = git::run(dir, &known_args, &[])?;
    let known: Vec<&str> = known.lines().collect();
    let kept: Vec<&String> = paths.iter().filter(|p| dir.join(p).exists() || known.contains(&p.as_str())).collect();
    if kept.is_empty() {
        return Err("Nothing to commit".to_string());
    }
    let env = git::identity_if_missing(dir, &[]);
    let pathspec: Vec<&str> = kept.iter().map(|p| p.as_str()).collect();
    let mut add = vec!["add", "-A", "--"];
    add.extend(&pathspec);
    git::run(dir, &add, &[])?;
    let mut commit = vec!["commit", "-q", "-m", message, "--"];
    commit.extend(&pathspec);
    git::run(dir, &commit, &env)?;
    git::run(dir, &["rev-parse", "HEAD"], &[])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn git(dir: &Path, args: &[&str]) -> String {
        let out = Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(args)
            .current_dir(dir)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    fn repo() -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        git(t.path(), &["init", "-q"]);
        git(t.path(), &["config", "core.autocrlf", "false"]);
        t
    }

    fn commit_all(dir: &Path) {
        git(dir, &["add", "-A"]);
        git(dir, &["commit", "-q", "--allow-empty", "-m", "c"]);
    }

    fn write(dir: &Path, name: &str, text: &str) {
        fs::write(dir.join(name), text).unwrap();
    }

    const TWO: &str = "[[check]]\nname = \"One\"\nrun = \"echo 1\"\n\n[[check]]\nname = \"Two\"\nrun = \"echo 2\"\n";

    #[test]
    fn defs_empty_without_any_config() {
        let t = repo();
        commit_all(t.path());
        assert_eq!(defs(t.path()).unwrap(), vec![]);
    }

    #[test]
    fn defs_reads_only_committed_project_toml_with_bom() {
        let t = repo();
        commit_all(t.path());
        fs::create_dir_all(t.path().join(".fluw")).unwrap();
        write(t.path(), ".fluw/project.toml", &format!("\u{feff}{TWO}"));
        assert_eq!(defs(t.path()).unwrap(), vec![]);
        commit_all(t.path());
        let got = defs(t.path()).unwrap();
        assert_eq!(got.iter().map(|c| (c.name.as_str(), c.run.as_str())).collect::<Vec<_>>(), vec![("One", "echo 1"), ("Two", "echo 2")]);
    }

    #[test]
    fn defs_reports_broken_project_toml() {
        let t = repo();
        fs::create_dir_all(t.path().join(".fluw")).unwrap();
        write(t.path(), ".fluw/project.toml", "[[check]\nname =");
        commit_all(t.path());
        assert!(defs(t.path()).unwrap_err().contains(".fluw/project.toml"));
    }

    #[test]
    fn defs_detects_selene_and_stylua() {
        let t = repo();
        write(t.path(), "selene.toml", "");
        write(t.path(), ".stylua.toml", "");
        commit_all(t.path());
        let got = defs(t.path()).unwrap();
        assert_eq!(
            got,
            vec![
                Check { name: "Selene".into(), run: "selene .".into() },
                Check { name: "StyLua".into(), run: "stylua --check .".into() },
            ]
        );
    }

    #[test]
    fn run_all_reports_ok_failure_timeout_and_tail() {
        let t = tempfile::tempdir().unwrap();
        let check = |name: &str, run: &str| Check { name: name.into(), run: run.into() };
        let got = run_all(t.path(), &[check("a", "echo ok"), check("b", "exit 3")], Duration::from_secs(10));
        assert!(got[0].ok && got[0].output.contains("ok"));
        assert!(!got[1].ok);
        let slow = run_all(t.path(), &[check("s", "ping -n 4 127.0.0.1 >nul")], Duration::from_secs(1));
        assert!(!slow[0].ok);
        assert!(slow[0].output.ends_with("Stopped after 1s"), "{}", slow[0].output);
        write(t.path(), "big.txt", &"x".repeat(5000));
        let big = run_all(t.path(), &[check("big", "type big.txt")], Duration::from_secs(10));
        assert_eq!(big[0].output.chars().count(), 4000);
    }

    #[cfg(windows)]
    #[test]
    fn run_all_keeps_quoted_arguments_intact() {
        let t = tempfile::tempdir().unwrap();
        fs::create_dir(t.path().join("src dir")).unwrap();
        write(t.path(), "src dir/f.txt", "x");
        let check = Check { name: "q".into(), run: "dir \"src dir\"".into() };
        let got = run_all(t.path(), &[check], Duration::from_secs(10));
        assert!(got[0].ok, "{}", got[0].output);
    }

    #[test]
    fn commit_takes_only_the_listed_paths() {
        let t = repo();
        write(t.path(), "a.txt", "a");
        write(t.path(), "gone.txt", "g");
        write(t.path(), "other.txt", "o");
        commit_all(t.path());
        write(t.path(), "a.txt", "a2");
        fs::remove_file(t.path().join("gone.txt")).unwrap();
        write(t.path(), "other.txt", "o2");
        let sha = commit(t.path(), &["a.txt".into(), "gone.txt".into()], "msg").unwrap();
        assert_eq!(sha, git(t.path(), &["rev-parse", "HEAD"]));
        let shown = git(t.path(), &["show", "--name-status", "--format=", "HEAD"]);
        let mut lines: Vec<&str> = shown.lines().collect();
        lines.sort();
        assert_eq!(lines, vec!["D\tgone.txt", "M\ta.txt"]);
        assert_eq!(git(t.path(), &["status", "--porcelain"]), "M other.txt");
    }

    #[test]
    fn commit_skips_deleted_paths_git_never_knew() {
        let t = repo();
        write(t.path(), "a.txt", "a");
        commit_all(t.path());
        write(t.path(), "a.txt", "a2");
        let sha = commit(t.path(), &["a.txt".into(), "tmp.txt".into()], "msg").unwrap();
        assert_eq!(sha, git(t.path(), &["rev-parse", "HEAD"]));
        assert_eq!(git(t.path(), &["show", "--name-only", "--format=", "HEAD"]), "a.txt");
        assert_eq!(commit(t.path(), &["tmp.txt".into()], "msg").unwrap_err(), "Nothing to commit");
    }

    #[test]
    fn commit_surfaces_hook_output() {
        let t = repo();
        write(t.path(), "a.txt", "a");
        commit_all(t.path());
        write(t.path(), ".git/hooks/pre-commit", "#!/bin/sh\necho hook said no\nexit 1\n");
        write(t.path(), "a.txt", "b");
        let err = commit(t.path(), &["a.txt".into()], "msg").unwrap_err();
        assert!(err.contains("hook said no"), "{err}");
    }

    #[test]
    fn commit_treats_brackets_literally() {
        let t = repo();
        write(t.path(), "a[1].txt", "x");
        write(t.path(), "a1.txt", "y");
        commit_all(t.path());
        write(t.path(), "a[1].txt", "x2");
        write(t.path(), "a1.txt", "y2");
        commit(t.path(), &["a[1].txt".into()], "msg").unwrap();
        assert_eq!(git(t.path(), &["show", "--name-only", "--format=", "HEAD"]), "a[1].txt");
        assert_eq!(git(t.path(), &["status", "--porcelain"]), "M a1.txt");
    }
}
