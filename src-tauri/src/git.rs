use serde::Serialize;
use std::ffi::OsStr;
use std::collections::HashMap;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FileChange {
    pub path: String,
    pub status: String,
    pub added: u32,
    pub removed: u32,
    pub binary: bool,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HunkLine {
    pub sign: char,
    pub text: String,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Hunk {
    pub old_start: usize,
    pub old_lines: usize,
    pub new_start: usize,
    pub new_lines: usize,
    pub lines: Vec<HunkLine>,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FileDiff {
    pub path: String,
    pub binary: bool,
    pub stamp: String,
    pub hunks: Vec<Hunk>,
}

fn git(dir: &Path, args: &[&str], envs: &[(&str, &OsStr)]) -> Result<Vec<u8>, String> {
    let mut command = Command::new("git");
    command.args(["-c", "core.quotepath=off"]).args(args).current_dir(dir).stdin(Stdio::null()).env("GIT_LITERAL_PATHSPECS", "1");
    for (key, value) in envs {
        command.env(key, value);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let out = command.output().map_err(|e| format!("Couldn't run git: {e}"))?;
    if out.status.success() {
        return Ok(out.stdout);
    }
    let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
    Err(if err.is_empty() { format!("git {} failed", args.first().unwrap_or(&"")) } else { err })
}

pub fn run(dir: &Path, args: &[&str], envs: &[(&str, &OsStr)]) -> Result<String, String> {
    let out = git(dir, args, envs)?;
    Ok(String::from_utf8_lossy(&out).trim_end_matches(['\r', '\n']).to_string())
}

pub fn run_bytes(dir: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    git(dir, args, &[])
}

fn identity_with<'a>(env: &[(&'a str, &'a OsStr)]) -> Vec<(&'a str, &'a OsStr)> {
    let mut all = env.to_vec();
    all.extend([
        ("GIT_AUTHOR_NAME", OsStr::new("Fluw")),
        ("GIT_AUTHOR_EMAIL", OsStr::new("fluw@fluw.local")),
        ("GIT_COMMITTER_NAME", OsStr::new("Fluw")),
        ("GIT_COMMITTER_EMAIL", OsStr::new("fluw@fluw.local")),
    ]);
    all
}

pub(crate) fn identity_if_missing<'a>(dir: &Path, env: &[(&'a str, &'a OsStr)]) -> Vec<(&'a str, &'a OsStr)> {
    let has_email = run(dir, &["config", "user.email"], env).is_ok_and(|s| !s.trim().is_empty());
    if has_email { env.to_vec() } else { identity_with(env) }
}

static INDEX: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub fn index_lock() -> std::sync::MutexGuard<'static, ()> {
    INDEX.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn is_repo(dir: &Path) -> bool {
    run(dir, &["rev-parse", "--is-inside-work-tree"], &[]).is_ok_and(|s| s == "true")
}

pub fn init(dir: &Path) -> Result<(), String> {
    init_with(dir, &[])
}

fn init_with(dir: &Path, env: &[(&str, &OsStr)]) -> Result<(), String> {
    run(dir, &["init", "-q"], env)?;
    run(dir, &["add", "-A"], env)?;
    let env = identity_if_missing(dir, env);
    run(dir, &["commit", "-q", "--allow-empty", "-m", "Initial commit"], &env)?;
    Ok(())
}

pub fn snapshot(dir: &Path, index: &Path, refname: Option<&str>, message: &str) -> Result<String, String> {
    let env = [("GIT_INDEX_FILE", index.as_os_str())];
    let head = run(dir, &["rev-parse", "--verify", "-q", "HEAD"], &[]).ok().filter(|s| !s.is_empty());
    match &head {
        Some(h) => run(dir, &["read-tree", h], &env)?,
        None => run(dir, &["read-tree", "--empty"], &env)?,
    };
    run(dir, &["add", "-A", "--", "."], &env)?;
    let tree = run(dir, &["write-tree"], &env)?;
    let mut args = vec!["commit-tree", tree.as_str(), "-m", message];
    if let Some(h) = &head {
        args.extend(["-p", h.as_str()]);
    }
    let sha = run(dir, &args, &identity_with(&env))?;
    if let Some(r) = refname {
        run(dir, &["update-ref", r, &sha], &[])?;
    }
    Ok(sha)
}

pub fn commit_id(dir: &Path, rev: &str) -> Result<String, String> {
    let missing = || format!("Restore point {rev} not found");
    if !(4..=64).contains(&rev.len()) || !rev.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(missing());
    }
    run(dir, &["rev-parse", "--verify", "-q", "--end-of-options", &format!("{rev}^{{commit}}")], &[]).map_err(|_| missing())
}

pub fn changes(dir: &Path, index: &Path, base: &str) -> Result<Vec<FileChange>, String> {
    let base = commit_id(dir, base)?;
    let now = snapshot(dir, index, None, "Fluw now")?;
    let diff = |kind: &str| run(dir, &["diff-tree", "-r", "-z", "--no-renames", "--relative", kind, "--end-of-options", &base, &now, "--", "."], &[]);
    let names = diff("--name-status")?;
    let nums = diff("--numstat")?;
    let mut status = HashMap::new();
    let mut fields = names.split('\0').filter(|s| !s.is_empty());
    while let (Some(code), Some(path)) = (fields.next(), fields.next()) {
        status.insert(path, code);
    }
    let mut files: Vec<FileChange> = nums
        .split('\0')
        .filter_map(|record| {
            let mut parts = record.splitn(3, '\t');
            let (added, removed, path) = (parts.next()?, parts.next()?, parts.next()?);
            let status = match status.get(path) {
                Some(&"A") => "added",
                Some(&"D") => "deleted",
                _ => "modified",
            };
            Some(FileChange {
                path: path.to_string(),
                status: status.to_string(),
                added: added.parse().unwrap_or(0),
                removed: removed.parse().unwrap_or(0),
                binary: added == "-",
            })
        })
        .collect();
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(files)
}

fn parse_header(line: &str) -> Option<Hunk> {
    let rest = line.strip_prefix("@@ -")?;
    let (old, rest) = rest.split_once(" +")?;
    let (new, _) = rest.split_once(" @@")?;
    let range = |s: &str| -> Option<(usize, usize)> {
        match s.split_once(',') {
            Some((start, count)) => Some((start.parse().ok()?, count.parse().ok()?)),
            None => Some((s.parse().ok()?, 1)),
        }
    };
    let (old_start, old_lines) = range(old)?;
    let (new_start, new_lines) = range(new)?;
    Some(Hunk { old_start, old_lines, new_start, new_lines, lines: Vec::new() })
}

pub fn file_diff(dir: &Path, index: &Path, base: &str, path: &str) -> Result<FileDiff, String> {
    safe_rel(dir, path)?;
    let base = commit_id(dir, base)?;
    let now = snapshot(dir, index, None, "Fluw now")?;
    let patch = run(dir, &["diff-tree", "-p", "-U3", "--no-renames", "--relative", "--end-of-options", &base, &now, "--", path], &[])?;
    let mut diff = FileDiff { path: path.to_string(), binary: false, stamp: stamp(dir, path)?, hunks: Vec::new() };
    for line in patch.lines() {
        if line.starts_with("Binary files") {
            diff.binary = true;
        } else if let Some(hunk) = parse_header(line) {
            diff.hunks.push(hunk);
        } else if let Some(hunk) = diff.hunks.last_mut()
            && let Some(sign @ ('+' | '-' | ' ')) = line.chars().next()
        {
            hunk.lines.push(HunkLine { sign, text: line[1..].trim_end_matches('\r').to_string() });
        }
    }
    Ok(diff)
}

pub fn restore(dir: &Path, from: &str, paths: &[String]) -> Result<(), String> {
    let from = commit_id(dir, from)?;
    let targets = paths.iter().map(|p| safe_rel(dir, p).map(|full| (p, full))).collect::<Result<Vec<_>, _>>()?;
    for (path, full) in targets {
        let spec = format!("{from}:./{path}");
        if run(dir, &["cat-file", "-e", &spec], &[]).is_ok() {
            let bytes = run_bytes(dir, &["cat-file", "--filters", &spec])?;
            if let Some(parent) = full.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            fs::write(&full, bytes).map_err(|e| format!("Couldn't write {path}: {e}"))?;
        } else if full.exists() {
            fs::remove_file(&full).map_err(|e| format!("Couldn't delete {path}: {e}"))?;
        }
    }
    Ok(())
}

fn changed_since(path: &str) -> String {
    format!("{path} changed since you opened it. Review it again")
}

pub fn discard_file(dir: &Path, base: &str, path: &str, stamp_seen: &str) -> Result<(), String> {
    let base = commit_id(dir, base)?;
    if stamp(dir, path)? != stamp_seen {
        return Err(changed_since(path));
    }
    restore(dir, &base, &[path.to_string()])
}

pub fn discard_hunk(dir: &Path, index: &Path, base: &str, path: &str, hunk: usize, stamp_seen: &str) -> Result<(), String> {
    let full = safe_rel(dir, path)?;
    commit_id(dir, base)?;
    let changed = || changed_since(path);
    if stamp(dir, path)? != stamp_seen {
        return Err(changed());
    }
    let diff = file_diff(dir, index, base, path)?;
    let hunk = diff.hunks.get(hunk).ok_or_else(changed)?;
    let content = if full.exists() { fs::read_to_string(&full).map_err(|e| format!("Couldn't read {path}: {e}"))? } else { String::new() };
    let eol = if content.contains("\r\n") { "\r\n" } else { "\n" };
    let final_newline = content.is_empty() || content.ends_with('\n');
    let mut lines: Vec<&str> = content.lines().collect();
    let side = |skip: char| hunk.lines.iter().filter(|l| l.sign != skip).map(|l| l.text.as_str()).collect::<Vec<_>>();
    let (now, before) = (side('-'), side('+'));
    let start = if hunk.new_lines == 0 { hunk.new_start } else { hunk.new_start - 1 };
    if lines.get(start..start + now.len()) != Some(&now[..]) {
        return Err(changed());
    }
    lines.splice(start..start + now.len(), before);
    let mut out = lines.join(eol);
    if final_newline && !lines.is_empty() {
        out.push_str(eol);
    }
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(&full, out).map_err(|e| format!("Couldn't write {path}: {e}"))
}

pub fn stamp(dir: &Path, path: &str) -> Result<String, String> {
    if !safe_rel(dir, path)?.is_file() {
        return Ok(String::new());
    }
    run(dir, &["hash-object", "--", path], &[])
}

pub fn safe_rel(dir: &Path, path: &str) -> Result<PathBuf, String> {
    let rel = Path::new(path);
    if path.is_empty() || path.contains(':') || !rel.components().all(|c| matches!(c, Component::Normal(_))) {
        return Err(format!("{path} is outside the project"));
    }
    Ok(dir.join(rel))
}

pub fn drop_refs(dir: &Path, prefix: &str) {
    if let Ok(refs) = run(dir, &["for-each-ref", "--format=%(refname)", prefix], &[]) {
        for r in refs.lines().filter(|r| !r.is_empty()) {
            let _ = run(dir, &["update-ref", "-d", r], &[]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        git(dir, &["commit", "-q", "-m", "c"]);
    }

    fn index(t: &tempfile::TempDir) -> PathBuf {
        t.path().join(".git").join("fluw-index")
    }

    #[test]
    fn init_commits_existing_files_and_respects_gitignore() {
        let t = tempfile::tempdir().unwrap();
        fs::write(t.path().join("a.txt"), "a").unwrap();
        fs::write(t.path().join(".gitignore"), "ignored.txt\n").unwrap();
        fs::write(t.path().join("ignored.txt"), "x").unwrap();
        assert!(!is_repo(t.path()));
        init(t.path()).unwrap();
        assert!(is_repo(t.path()));
        let files = git(t.path(), &["ls-tree", "-r", "--name-only", "HEAD"]);
        assert_eq!(files.lines().collect::<Vec<_>>(), vec![".gitignore", "a.txt"]);
    }

    #[test]
    fn init_works_without_user_email() {
        let t = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        fs::write(t.path().join("a.txt"), "a").unwrap();
        let global = home.path().join("gitconfig");
        let env = [
            ("HOME", home.path().as_os_str()),
            ("USERPROFILE", home.path().as_os_str()),
            ("XDG_CONFIG_HOME", home.path().as_os_str()),
            ("GIT_CONFIG_GLOBAL", global.as_os_str()),
            ("GIT_CONFIG_NOSYSTEM", OsStr::new("1")),
        ];
        init_with(t.path(), &env).unwrap();
        assert_eq!(git(t.path(), &["log", "--format=%ae"]), "fluw@fluw.local");
    }

    #[test]
    fn snapshot_leaves_user_stage_and_log_alone() {
        let t = repo();
        fs::write(t.path().join("a.txt"), "a").unwrap();
        commit_all(t.path());
        fs::write(t.path().join("a.txt"), "b").unwrap();
        fs::write(t.path().join("s.txt"), "s").unwrap();
        git(t.path(), &["add", "s.txt"]);
        let staged = git(t.path(), &["diff", "--cached", "--name-only"]);
        let log = git(t.path(), &["log", "--oneline"]).lines().count();
        let sha = snapshot(t.path(), &index(&t), Some("refs/fluw/c1/1"), "Fluw checkpoint").unwrap();
        assert_eq!(git(t.path(), &["diff", "--cached", "--name-only"]), staged);
        assert_eq!(git(t.path(), &["log", "--oneline"]).lines().count(), log);
        assert_eq!(git(t.path(), &["rev-parse", "refs/fluw/c1/1"]), sha);
        assert_eq!(git(t.path(), &["show", &format!("{sha}:a.txt")]), "b");
    }

    #[test]
    fn snapshot_works_without_head() {
        let t = repo();
        fs::write(t.path().join("a.txt"), "a").unwrap();
        let sha = snapshot(t.path(), &index(&t), None, "Fluw now").unwrap();
        assert_eq!(git(t.path(), &["rev-list", "--parents", "-n", "1", &sha]), sha);
        assert_eq!(git(t.path(), &["show", &format!("{sha}:a.txt")]), "a");
    }

    #[test]
    fn snapshot_skips_hooks() {
        let t = repo();
        fs::write(t.path().join("a.txt"), "a").unwrap();
        commit_all(t.path());
        fs::write(t.path().join(".git/hooks/pre-commit"), "#!/bin/sh\nexit 1\n").unwrap();
        fs::write(t.path().join("a.txt"), "b").unwrap();
        assert!(snapshot(t.path(), &index(&t), None, "Fluw now").is_ok());
    }

    #[test]
    fn changes_lists_modified_added_deleted_sorted() {
        let t = repo();
        fs::write(t.path().join(".gitignore"), "ignored.txt\n").unwrap();
        fs::write(t.path().join("a.txt"), "1\n2\n3\n").unwrap();
        fs::write(t.path().join("c.txt"), "c\nc\n").unwrap();
        fs::write(t.path().join("z.bin"), [0u8, 1, 2]).unwrap();
        commit_all(t.path());
        let base = snapshot(t.path(), &index(&t), None, "base").unwrap();
        fs::write(t.path().join("a.txt"), "1\ntwo\n3\nfour\n").unwrap();
        fs::write(t.path().join("b.txt"), "b\n").unwrap();
        fs::remove_file(t.path().join("c.txt")).unwrap();
        fs::write(t.path().join("ignored.txt"), "x").unwrap();
        fs::write(t.path().join("z.bin"), [0u8, 9, 9]).unwrap();
        let got = changes(t.path(), &index(&t), &base).unwrap();
        let fc = |path: &str, status: &str, added, removed, binary| FileChange {
            path: path.into(),
            status: status.into(),
            added,
            removed,
            binary,
        };
        assert_eq!(
            got,
            vec![
                fc("a.txt", "modified", 2, 1, false),
                fc("b.txt", "added", 1, 0, false),
                fc("c.txt", "deleted", 0, 2, false),
                fc("z.bin", "modified", 0, 0, true),
            ]
        );
    }

    #[test]
    fn changes_in_subfolder_are_relative() {
        let t = repo();
        let game = t.path().join("game");
        fs::create_dir_all(game.join("src")).unwrap();
        fs::write(game.join("src/a.luau"), "a\n").unwrap();
        fs::write(t.path().join("out.txt"), "o\n").unwrap();
        commit_all(t.path());
        let base = snapshot(&game, &index(&t), None, "base").unwrap();
        fs::write(game.join("src/a.luau"), "b\n").unwrap();
        fs::write(t.path().join("out.txt"), "p\n").unwrap();
        let got = changes(&game, &index(&t), &base).unwrap();
        assert_eq!(got.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), vec!["src/a.luau"]);
    }

    fn two_hunks(t: &tempfile::TempDir, eol: &str) -> String {
        let text = |a: &str, b: &str| -> String {
            (1..=50)
                .map(|i| match i {
                    2 => format!("{a}{eol}"),
                    40 => format!("{b}{eol}"),
                    _ => format!("line {i}{eol}"),
                })
                .collect()
        };
        fs::write(t.path().join("a.txt"), text("line 2", "line 40")).unwrap();
        commit_all(t.path());
        let base = snapshot(t.path(), &index(t), None, "base").unwrap();
        fs::write(t.path().join("a.txt"), text("two", "forty")).unwrap();
        base
    }

    #[test]
    fn file_diff_parses_two_hunks_with_context() {
        let t = repo();
        let base = two_hunks(&t, "\n");
        let d = file_diff(t.path(), &index(&t), &base, "a.txt").unwrap();
        assert!(!d.binary);
        assert_eq!(d.stamp, git(t.path(), &["hash-object", "a.txt"]));
        assert_eq!(d.hunks.len(), 2);
        let (h1, h2) = (&d.hunks[0], &d.hunks[1]);
        assert_eq!((h1.old_start, h1.old_lines, h1.new_start, h1.new_lines), (1, 5, 1, 5));
        assert_eq!((h2.old_start, h2.old_lines, h2.new_start, h2.new_lines), (37, 7, 37, 7));
        let signs: String = h2.lines.iter().map(|l| l.sign).collect();
        assert_eq!(signs, "   -+   ");
        assert_eq!(h2.lines[3], HunkLine { sign: '-', text: "line 40".into() });
        assert_eq!(h2.lines[4], HunkLine { sign: '+', text: "forty".into() });
    }

    #[test]
    fn restore_brings_files_back_byte_exact() {
        let t = repo();
        fs::write(t.path().join("a.txt"), "old\r\nline\r\n").unwrap();
        fs::write(t.path().join("c.txt"), "c\r\n").unwrap();
        commit_all(t.path());
        let from = snapshot(t.path(), &index(&t), None, "point").unwrap();
        fs::write(t.path().join("a.txt"), "new\n").unwrap();
        fs::write(t.path().join("b.txt"), "b").unwrap();
        fs::remove_file(t.path().join("c.txt")).unwrap();
        let paths = ["a.txt", "b.txt", "c.txt"].map(String::from);
        restore(t.path(), &from, &paths).unwrap();
        assert_eq!(fs::read(t.path().join("a.txt")).unwrap(), b"old\r\nline\r\n");
        assert!(!t.path().join("b.txt").exists());
        assert_eq!(fs::read(t.path().join("c.txt")).unwrap(), b"c\r\n");
    }

    #[test]
    fn restore_keeps_crlf_with_autocrlf() {
        let t = repo();
        git(t.path(), &["config", "core.autocrlf", "true"]);
        fs::write(t.path().join("a.txt"), "old\r\nline\r\n").unwrap();
        commit_all(t.path());
        let from = snapshot(t.path(), &index(&t), None, "point").unwrap();
        fs::write(t.path().join("a.txt"), "new\r\n").unwrap();
        restore(t.path(), &from, &["a.txt".to_string()]).unwrap();
        assert_eq!(fs::read(t.path().join("a.txt")).unwrap(), b"old\r\nline\r\n");
    }

    #[test]
    fn restore_rejects_unknown_point() {
        let t = repo();
        fs::write(t.path().join("a.txt"), "a").unwrap();
        assert!(restore(t.path(), "0000000000000000000000000000000000000000", &["a.txt".to_string()]).is_err());
        assert!(t.path().join("a.txt").exists());
    }

    #[test]
    fn revisions_from_the_screen_are_checked() {
        let t = repo();
        fs::write(t.path().join("a.txt"), "a").unwrap();
        commit_all(t.path());
        let head = git(t.path(), &["rev-parse", "HEAD"]);
        let tree = git(t.path(), &["rev-parse", "HEAD^{tree}"]);
        for bad in ["--output=x", "HEAD", "abc", &tree, "0000000000000000000000000000000000000000"] {
            assert!(changes(t.path(), &index(&t), bad).is_err(), "{bad}");
            assert!(file_diff(t.path(), &index(&t), bad, "a.txt").is_err(), "{bad}");
            assert!(discard_hunk(t.path(), &index(&t), bad, "a.txt", 0, "").is_err(), "{bad}");
            assert!(restore(t.path(), bad, &["a.txt".to_string()]).is_err(), "{bad}");
        }
        assert!(!t.path().join("x").exists());
        assert_eq!(commit_id(t.path(), &head[..8]).unwrap(), head);
        assert!(file_diff(t.path(), &index(&t), &head, "../a.txt").is_err());
    }

    #[test]
    fn discard_file_checks_the_stamp() {
        let t = repo();
        fs::write(t.path().join("a.txt"), "a\n").unwrap();
        commit_all(t.path());
        let head = git(t.path(), &["rev-parse", "HEAD"]);
        fs::write(t.path().join("a.txt"), "b\n").unwrap();
        let seen = stamp(t.path(), "a.txt").unwrap();
        fs::write(t.path().join("a.txt"), "c\n").unwrap();
        assert!(discard_file(t.path(), &head, "a.txt", &seen).unwrap_err().contains("changed since you opened it"));
        assert_eq!(fs::read_to_string(t.path().join("a.txt")).unwrap(), "c\n");
        let seen = stamp(t.path(), "a.txt").unwrap();
        discard_file(t.path(), &head, "a.txt", &seen).unwrap();
        assert_eq!(fs::read_to_string(t.path().join("a.txt")).unwrap(), "a\n");
        fs::write(t.path().join("new.txt"), "n").unwrap();
        let seen = stamp(t.path(), "new.txt").unwrap();
        discard_file(t.path(), &head, "new.txt", &seen).unwrap();
        assert!(!t.path().join("new.txt").exists());
    }

    #[test]
    fn discard_hunk_undoes_only_that_hunk() {
        let t = repo();
        let base = two_hunks(&t, "\n");
        let d = file_diff(t.path(), &index(&t), &base, "a.txt").unwrap();
        discard_hunk(t.path(), &index(&t), &base, "a.txt", 1, &d.stamp).unwrap();
        let text = fs::read_to_string(t.path().join("a.txt")).unwrap();
        assert!(text.contains("two\n"));
        assert!(text.contains("line 40\n"));
        assert!(!text.contains("forty"));
        assert!(text.ends_with("line 50\n"));
    }

    #[test]
    fn discard_hunk_refuses_stale_stamp() {
        let t = repo();
        let base = two_hunks(&t, "\n");
        let d = file_diff(t.path(), &index(&t), &base, "a.txt").unwrap();
        fs::write(t.path().join("a.txt"), "edited\n").unwrap();
        let err = discard_hunk(t.path(), &index(&t), &base, "a.txt", 1, &d.stamp).unwrap_err();
        assert!(err.contains("changed"), "{err}");
        assert_eq!(fs::read_to_string(t.path().join("a.txt")).unwrap(), "edited\n");
    }

    #[test]
    fn discard_hunk_keeps_crlf() {
        let t = repo();
        let base = two_hunks(&t, "\r\n");
        let d = file_diff(t.path(), &index(&t), &base, "a.txt").unwrap();
        discard_hunk(t.path(), &index(&t), &base, "a.txt", 1, &d.stamp).unwrap();
        let bytes = fs::read(t.path().join("a.txt")).unwrap();
        let text = String::from_utf8(bytes).unwrap();
        assert_eq!(text.matches("\r\n").count(), 50);
        assert_eq!(text.matches('\n').count(), 50);
        assert!(text.contains("two\r\n") && text.contains("line 40\r\n"));
    }

    #[test]
    fn safe_rel_rejects_escapes() {
        let dir = Path::new("D:/proj");
        for bad in ["../x", "C:/x", "/x", "a/../../x", ""] {
            assert!(safe_rel(dir, bad).is_err(), "{bad}");
        }
        assert_eq!(safe_rel(dir, "src/a.luau").unwrap(), dir.join("src/a.luau"));
    }

    #[test]
    fn drop_refs_removes_only_that_chat() {
        let t = repo();
        fs::write(t.path().join("a.txt"), "a").unwrap();
        commit_all(t.path());
        let head = git(t.path(), &["rev-parse", "HEAD"]);
        for r in ["refs/fluw/c1/1", "refs/fluw/c1/2", "refs/fluw/c2/1"] {
            git(t.path(), &["update-ref", r, &head]);
        }
        drop_refs(t.path(), "refs/fluw/c1/");
        assert_eq!(git(t.path(), &["for-each-ref", "--format=%(refname)", "refs/fluw/"]), "refs/fluw/c2/1");
    }
}
