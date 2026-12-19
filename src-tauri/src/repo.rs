use crate::chat_commands::blocking;
use crate::git::{commit_id, identity_if_missing, run, run_bytes, safe_rel as inner_safe_rel};
use crate::workspace::MAX_TEXT;
use serde::Serialize;
use std::ffi::OsStr;
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GitFile {
    pub path: String,
    pub from: Option<String>,
    pub status: &'static str,
}

#[derive(Serialize, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct RepoStatus {
    pub branch: Option<String>,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub operation: Option<&'static str>,
    pub staged: Vec<GitFile>,
    pub changes: Vec<GitFile>,
    pub conflicts: Vec<GitFile>,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Branch {
    pub name: String,
    pub current: bool,
    pub remote: bool,
    pub upstream: Option<String>,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LogEntry {
    pub sha: String,
    pub short: String,
    pub subject: String,
    pub author: String,
    pub time: i64,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DiffTexts {
    pub left: String,
    pub right: String,
    pub binary: bool,
}

fn no_prompt() -> [(&'static str, &'static OsStr); 1] {
    [("GIT_TERMINAL_PROMPT", OsStr::new("0"))]
}

fn safe_rel(dir: &Path, path: &str) -> Result<std::path::PathBuf, String> {
    let joined = inner_safe_rel(dir, path)?;
    let first = path.split(['/', '\\']).next().unwrap_or("");
    if first.eq_ignore_ascii_case(".git") {
        return Err(format!("{path} is outside the project"));
    }
    Ok(joined)
}

fn status_name(code: char) -> &'static str {
    match code {
        'A' | 'C' => "added",
        'D' => "deleted",
        'R' => "renamed",
        _ => "modified",
    }
}

fn parse_status(out: &str) -> RepoStatus {
    let mut status = RepoStatus::default();
    let mut fields = out.split('\0').filter(|f| !f.is_empty());
    while let Some(field) = fields.next() {
        if let Some(header) = field.strip_prefix("# ") {
            match header.split_once(' ') {
                Some(("branch.head", name)) => status.branch = (name != "(detached)").then(|| name.to_string()),
                Some(("branch.upstream", name)) => status.upstream = Some(name.to_string()),
                Some(("branch.ab", counts)) => {
                    let mut parts = counts.split(' ').map(|p| p[1..].parse().unwrap_or(0));
                    status.ahead = parts.next().unwrap_or(0);
                    status.behind = parts.next().unwrap_or(0);
                }
                _ => {}
            }
            continue;
        }
        let kind = field.as_bytes()[0];
        let parts: Vec<&str> = field.splitn(match kind { b'1' => 9, b'2' => 10, b'u' => 11, _ => 2 }, ' ').collect();
        match kind {
            b'?' if parts.len() == 2 => status.changes.push(GitFile { path: parts[1].to_string(), from: None, status: "untracked" }),
            b'u' if parts.len() == 11 => status.conflicts.push(GitFile { path: parts[10].to_string(), from: None, status: "conflicted" }),
            b'1' | b'2' if parts.len() >= 9 => {
                let renamed = kind == b'2';
                let path = parts[if renamed { 9 } else { 8 }].to_string();
                let from = if renamed { fields.next().map(str::to_string) } else { None };
                let mut xy = parts[1].chars();
                let (x, y) = (xy.next().unwrap_or('.'), xy.next().unwrap_or('.'));
                if x != '.' {
                    status.staged.push(GitFile { path: path.clone(), from, status: status_name(x) });
                }
                if y != '.' {
                    status.changes.push(GitFile { path, from: None, status: status_name(y) });
                }
            }
            _ => {}
        }
    }
    status
}

fn operation(dir: &Path) -> Option<&'static str> {
    let git_dir = run(dir, &["rev-parse", "--absolute-git-dir"], &[]).ok()?;
    let git_dir = Path::new(&git_dir);
    if git_dir.join("MERGE_HEAD").exists() {
        Some("merge")
    } else if git_dir.join("rebase-merge").exists() || git_dir.join("rebase-apply").exists() {
        Some("rebase")
    } else {
        None
    }
}

pub fn status(dir: &Path) -> Result<RepoStatus, String> {
    let out = run(dir, &["status", "--porcelain=v2", "--branch", "-z", "--untracked-files=all"], &[("GIT_OPTIONAL_LOCKS", OsStr::new("0"))])?;
    let mut status = parse_status(&out);
    status.operation = operation(dir);
    for list in [&mut status.staged, &mut status.changes, &mut status.conflicts] {
        list.sort_by(|a, b| a.path.cmp(&b.path));
    }
    Ok(status)
}

fn checked<'a>(dir: &Path, paths: &'a [String]) -> Result<Vec<&'a str>, String> {
    paths.iter().map(|p| safe_rel(dir, p).map(|_| p.as_str())).collect()
}

fn with_paths(dir: &Path, head: &[&str], paths: &[String]) -> Result<(), String> {
    if paths.is_empty() {
        return Ok(());
    }
    let paths = checked(dir, paths)?;
    let mut args = head.to_vec();
    args.push("--");
    args.extend(paths);
    run(dir, &args, &[]).map(|_| ())
}

fn has_head(dir: &Path) -> bool {
    run(dir, &["rev-parse", "--verify", "-q", "HEAD"], &[]).is_ok()
}

pub fn stage(dir: &Path, paths: &[String]) -> Result<(), String> {
    with_paths(dir, &["add", "-A"], paths)
}

pub fn unstage(dir: &Path, paths: &[String]) -> Result<(), String> {
    if has_head(dir) {
        with_paths(dir, &["restore", "--staged"], paths)
    } else {
        with_paths(dir, &["rm", "-r", "-q", "--cached"], paths)
    }
}

pub fn resolve(dir: &Path, path: &str) -> Result<(), String> {
    with_paths(dir, &["add"], &[path.to_string()])
}

pub fn discard(dir: &Path, paths: &[String]) -> Result<(), String> {
    for path in checked(dir, paths)? {
        let spec = format!("HEAD:{path}");
        if run(dir, &["cat-file", "-e", &spec], &[]).is_ok() {
            run(dir, &["restore", "--source=HEAD", "--staged", "--worktree", "--", path], &[])?;
            continue;
        }
        if run(dir, &["ls-files", "--error-unmatch", "--", path], &[]).is_ok() {
            run(dir, &["rm", "-q", "--cached", "--", path], &[])?;
        }
        let file = dir.join(path);
        if file.exists() {
            trash::delete(&file).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

pub fn commit(dir: &Path, message: &str, all: bool) -> Result<String, String> {
    if message.trim().is_empty() {
        return Err("Enter a commit message".into());
    }
    if all {
        run(dir, &["add", "-A"], &[])?;
    }
    if run(dir, &["diff", "--cached", "--quiet"], &[]).is_ok() && has_head(dir) {
        return Err("Nothing to commit".into());
    }
    run(dir, &["commit", "-q", "-m", message], &identity_if_missing(dir, &[]))?;
    run(dir, &["rev-parse", "HEAD"], &[])
}

fn blob(dir: &Path, spec: &str) -> Option<Vec<u8>> {
    let size = run(dir, &["cat-file", "-s", spec], &[]).ok().and_then(|n| n.trim().parse::<u64>().ok());
    match size {
        None => Some(Vec::new()),
        Some(n) if n > MAX_TEXT => None,
        Some(_) => Some(run_bytes(dir, &["cat-file", "blob", spec]).unwrap_or_default()),
    }
}

fn disk(file: &Path) -> Option<Vec<u8>> {
    match std::fs::metadata(file) {
        Ok(m) if m.len() > MAX_TEXT => None,
        _ => Some(std::fs::read(file).unwrap_or_default()),
    }
}

fn texts(left: Option<Vec<u8>>, right: Option<Vec<u8>>) -> DiffTexts {
    let (Some(left), Some(right)) = (left, right) else {
        return DiffTexts { left: String::new(), right: String::new(), binary: true };
    };
    DiffTexts {
        binary: left.contains(&0) || right.contains(&0),
        left: String::from_utf8_lossy(&left).into_owned(),
        right: String::from_utf8_lossy(&right).into_owned(),
    }
}

pub fn diff(dir: &Path, path: &str, staged: bool) -> Result<DiffTexts, String> {
    let file = safe_rel(dir, path)?;
    Ok(if staged {
        texts(blob(dir, &format!("HEAD:{path}")), blob(dir, &format!(":{path}")))
    } else {
        texts(blob(dir, &format!(":{path}")), disk(&file))
    })
}

pub fn branches(dir: &Path) -> Result<Vec<Branch>, String> {
    let out = run(
        dir,
        &["for-each-ref", "--format=%(refname)%09%(refname:short)%09%(HEAD)%09%(upstream:short)", "refs/heads", "refs/remotes"],
        &[],
    )?;
    let mut list: Vec<Branch> = out
        .lines()
        .filter_map(|line| {
            let mut parts = line.split('\t');
            let (full, name, head, upstream) = (parts.next()?, parts.next()?, parts.next()?, parts.next().unwrap_or(""));
            (!full.ends_with("/HEAD")).then(|| Branch {
                name: name.to_string(),
                current: head == "*",
                remote: full.starts_with("refs/remotes/"),
                upstream: (!upstream.is_empty()).then(|| upstream.to_string()),
            })
        })
        .collect();
    list.sort_by(|a, b| a.remote.cmp(&b.remote).then_with(|| a.name.cmp(&b.name)));
    Ok(list)
}

fn branch_name(dir: &Path, name: &str) -> Result<(), String> {
    if name.starts_with('-') || run(dir, &["check-ref-format", "--branch", name], &[]).is_err() {
        return Err(format!("{name} is not a valid branch name"));
    }
    Ok(())
}

pub fn switch(dir: &Path, name: &str) -> Result<(), String> {
    branch_name(dir, name)?;
    let local = run(dir, &["rev-parse", "--verify", "-q", &format!("refs/heads/{name}")], &[]).is_ok();
    let remote = run(dir, &["rev-parse", "--verify", "-q", &format!("refs/remotes/{name}")], &[]).is_ok();
    if !local && remote {
        run(dir, &["switch", "--track", name], &[]).map(|_| ())
    } else {
        run(dir, &["switch", name], &[]).map(|_| ())
    }
}

pub fn create_branch(dir: &Path, name: &str, from: Option<&str>) -> Result<(), String> {
    branch_name(dir, name)?;
    let mut args = vec!["switch", "-c", name];
    if let Some(from) = from {
        if from.starts_with('-') {
            return Err(format!("{from} is not a valid starting point"));
        }
        args.push(from);
    }
    run(dir, &args, &[]).map(|_| ())
}

fn upstream(dir: &Path) -> Option<String> {
    run(dir, &["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"], &[]).ok()
}

fn push_args(branch: Option<&str>, has_upstream: bool) -> Result<Vec<String>, String> {
    match (has_upstream, branch) {
        (true, _) => Ok(vec!["push".into()]),
        (false, Some(branch)) => Ok(vec!["push".into(), "-u".into(), "origin".into(), branch.into()]),
        (false, None) => Err("Switch to a branch before pushing".into()),
    }
}

fn current_branch(dir: &Path) -> Option<String> {
    run(dir, &["symbolic-ref", "--short", "-q", "HEAD"], &[]).ok().filter(|b| !b.is_empty())
}

fn network(dir: &Path, args: &[String], done: &str) -> Result<String, String> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let out = run(dir, &args, &no_prompt())?;
    Ok(if out.is_empty() { done.to_string() } else { out })
}

pub fn pull(dir: &Path) -> Result<String, String> {
    network(dir, &["pull".into(), "--ff-only".into()], "Already up to date")
}

pub fn push(dir: &Path) -> Result<String, String> {
    let args = push_args(current_branch(dir).as_deref(), upstream(dir).is_some())?;
    network(dir, &args, "Pushed")
}

pub fn sync(dir: &Path) -> Result<String, String> {
    if upstream(dir).is_some() {
        pull(dir)?;
    }
    push(dir)
}

pub fn continue_operation(dir: &Path) -> Result<(), String> {
    match operation(dir) {
        Some("merge") => run(dir, &["commit", "--no-edit"], &identity_if_missing(dir, &[])).map(|_| ()),
        Some(_) => {
            let mut env = identity_if_missing(dir, &[]);
            env.push(("GIT_EDITOR", OsStr::new("true")));
            run(dir, &["rebase", "--continue"], &env).map(|_| ())
        }
        None => Err("Nothing to continue".into()),
    }
}

pub fn abort_operation(dir: &Path) -> Result<(), String> {
    match operation(dir) {
        Some("merge") => run(dir, &["merge", "--abort"], &[]).map(|_| ()),
        Some(_) => run(dir, &["rebase", "--abort"], &[]).map(|_| ()),
        None => Err("Nothing to abort".into()),
    }
}

pub fn log(dir: &Path, skip: u32, limit: u32) -> Result<Vec<LogEntry>, String> {
    if !has_head(dir) {
        return Ok(Vec::new());
    }
    let (skip, limit) = (skip.to_string(), limit.to_string());
    let out = run(dir, &["log", "-z", "--skip", &skip, "-n", &limit, "--format=%H%x1f%h%x1f%s%x1f%an%x1f%at"], &[])?;
    Ok(out
        .split('\0')
        .filter_map(|record| {
            let mut f = record.split('\x1f');
            Some(LogEntry {
                sha: f.next()?.trim().to_string(),
                short: f.next()?.to_string(),
                subject: f.next()?.to_string(),
                author: f.next()?.to_string(),
                time: f.next()?.parse().ok()?,
            })
        })
        .collect())
}

pub fn commit_files(dir: &Path, sha: &str) -> Result<Vec<GitFile>, String> {
    let sha = commit_id(dir, sha)?;
    let out = run(dir, &["diff-tree", "--root", "-r", "-z", "--name-status", "-M", "--no-commit-id", &sha], &[])?;
    let mut fields = out.split('\0').filter(|f| !f.is_empty());
    let mut files = Vec::new();
    while let Some(code) = fields.next() {
        let code = code.chars().next().unwrap_or('M');
        let Some(first) = fields.next() else { break };
        if code == 'R' || code == 'C' {
            let Some(path) = fields.next() else { break };
            files.push(GitFile { path: path.to_string(), from: (code == 'R').then(|| first.to_string()), status: status_name(code) });
        } else {
            files.push(GitFile { path: first.to_string(), from: None, status: status_name(code) });
        }
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(files)
}

pub fn commit_diff(dir: &Path, sha: &str, path: &str) -> Result<DiffTexts, String> {
    safe_rel(dir, path)?;
    let sha = commit_id(dir, sha)?;
    let from = commit_files(dir, &sha)?.into_iter().find(|f| f.path == path).and_then(|f| f.from);
    let old = from.as_deref().unwrap_or(path);
    safe_rel(dir, old)?;
    Ok(texts(blob(dir, &format!("{sha}^:{old}")), blob(dir, &format!("{sha}:{path}"))))
}

pub fn publish(dir: &Path, name: &str, private: bool) -> Result<String, String> {
    if name.is_empty() || name.starts_with('-') {
        return Err("Enter a repository name".into());
    }
    let mut command = Command::new("gh");
    command
        .args(["repo", "create", name, "--source", ".", "--push", if private { "--private" } else { "--public" }])
        .current_dir(dir)
        .stdin(Stdio::null())
        .env("GIT_TERMINAL_PROMPT", "0");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let out = command.output().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound { "Install the GitHub CLI (gh) to publish".to_string() } else { format!("Couldn't run gh: {e}") }
    })?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    if out.status.success() {
        return Ok(stdout.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim().to_string());
    }
    let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
    Err(if err.is_empty() { "gh repo create failed".into() } else { err })
}

fn clone_name(url: &str) -> Result<String, String> {
    let last = url.trim().trim_end_matches(['/', '\\']).rsplit(['/', '\\', ':']).next().unwrap_or("");
    let name = last.strip_suffix(".git").unwrap_or(last);
    if name.is_empty() || name.starts_with('-') || name == "." || name == ".." {
        return Err("Couldn't find a repository name in that URL".into());
    }
    Ok(name.to_string())
}

pub fn clone(url: &str, parent: &Path) -> Result<String, String> {
    let url = url.trim();
    if url.starts_with('-') {
        return Err("Enter a valid repository URL".into());
    }
    let name = clone_name(url)?;
    let target = parent.join(&name);
    if target.exists() {
        return Err(format!("{name} already exists in that folder"));
    }
    run(parent, &["clone", "--", url, &name], &no_prompt())?;
    Ok(target.to_string_lossy().into_owned())
}

#[tauri::command]
pub async fn repo_status(project: String) -> Result<RepoStatus, String> {
    blocking(move || status(Path::new(&project))).await
}

#[tauri::command]
pub async fn repo_stage(project: String, paths: Vec<String>) -> Result<(), String> {
    blocking(move || stage(Path::new(&project), &paths)).await
}

#[tauri::command]
pub async fn repo_unstage(project: String, paths: Vec<String>) -> Result<(), String> {
    blocking(move || unstage(Path::new(&project), &paths)).await
}

#[tauri::command]
pub async fn repo_discard(project: String, paths: Vec<String>) -> Result<(), String> {
    blocking(move || discard(Path::new(&project), &paths)).await
}

#[tauri::command]
pub async fn repo_resolve(project: String, path: String) -> Result<(), String> {
    blocking(move || resolve(Path::new(&project), &path)).await
}

#[tauri::command]
pub async fn repo_commit(project: String, message: String, all: bool) -> Result<String, String> {
    blocking(move || commit(Path::new(&project), &message, all)).await
}

#[tauri::command]
pub async fn repo_diff(project: String, path: String, staged: bool) -> Result<DiffTexts, String> {
    blocking(move || diff(Path::new(&project), &path, staged)).await
}

#[tauri::command]
pub async fn repo_branches(project: String) -> Result<Vec<Branch>, String> {
    blocking(move || branches(Path::new(&project))).await
}

#[tauri::command]
pub async fn repo_switch(project: String, name: String) -> Result<(), String> {
    blocking(move || switch(Path::new(&project), &name)).await
}

#[tauri::command]
pub async fn repo_create_branch(project: String, name: String, from: Option<String>) -> Result<(), String> {
    blocking(move || create_branch(Path::new(&project), &name, from.as_deref())).await
}

#[tauri::command]
pub async fn repo_pull(project: String) -> Result<String, String> {
    blocking(move || pull(Path::new(&project))).await
}

#[tauri::command]
pub async fn repo_push(project: String) -> Result<String, String> {
    blocking(move || push(Path::new(&project))).await
}

#[tauri::command]
pub async fn repo_sync(project: String) -> Result<String, String> {
    blocking(move || sync(Path::new(&project))).await
}

#[tauri::command]
pub async fn repo_continue(project: String) -> Result<(), String> {
    blocking(move || continue_operation(Path::new(&project))).await
}

#[tauri::command]
pub async fn repo_abort(project: String) -> Result<(), String> {
    blocking(move || abort_operation(Path::new(&project))).await
}

#[tauri::command]
pub async fn repo_log(project: String, skip: u32, limit: u32) -> Result<Vec<LogEntry>, String> {
    blocking(move || log(Path::new(&project), skip, limit)).await
}

#[tauri::command]
pub async fn repo_commit_files(project: String, sha: String) -> Result<Vec<GitFile>, String> {
    blocking(move || commit_files(Path::new(&project), &sha)).await
}

#[tauri::command]
pub async fn repo_commit_diff(project: String, sha: String, path: String) -> Result<DiffTexts, String> {
    blocking(move || commit_diff(Path::new(&project), &sha, &path)).await
}

#[tauri::command]
pub async fn repo_publish(project: String, name: String, private: bool) -> Result<String, String> {
    blocking(move || publish(Path::new(&project), &name, private)).await
}

#[tauri::command]
pub async fn repo_clone(url: String, parent: String) -> Result<String, String> {
    blocking(move || clone(&url, Path::new(&parent))).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn g(dir: &Path, args: &[&str]) -> String {
        let out = Command::new("git").args(["-c", "user.name=t", "-c", "user.email=t@t"]).args(args).current_dir(dir).output().unwrap();
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    fn repo() -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        g(t.path(), &["init", "-q", "-b", "main"]);
        for (k, v) in [("core.autocrlf", "false"), ("user.name", "t"), ("user.email", "t@t")] {
            g(t.path(), &["config", k, v]);
        }
        t
    }

    fn write(dir: &Path, name: &str, text: &str) {
        let p = dir.join(name);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }

    fn commit_all(dir: &Path, msg: &str) {
        g(dir, &["add", "-A"]);
        g(dir, &["commit", "-q", "-m", msg]);
    }

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    fn file(path: &str, from: Option<&str>, status: &'static str) -> GitFile {
        GitFile { path: path.into(), from: from.map(Into::into), status }
    }

    #[test]
    fn status_reports_modified_new_deleted_renamed_and_untracked() {
        let t = repo();
        let d = t.path();
        write(d, "mod.txt", "one\n");
        write(d, "del.txt", "two\n");
        write(d, "old name.txt", "a long enough body for rename detection\nline2\nline3\n");
        commit_all(d, "base");
        write(d, "mod.txt", "changed\n");
        fs::remove_file(d.join("del.txt")).unwrap();
        g(d, &["mv", "old name.txt", "new name.txt"]);
        write(d, "dir/new.txt", "n");
        g(d, &["add", "dir/new.txt"]);
        write(d, "loose/u.txt", "u");
        let st = status(d).unwrap();
        assert_eq!(st.branch.as_deref(), Some("main"));
        assert_eq!(st.upstream, None);
        assert_eq!(st.operation, None);
        assert_eq!(st.staged, vec![file("dir/new.txt", None, "added"), file("new name.txt", Some("old name.txt"), "renamed")]);
        assert_eq!(st.changes, vec![file("del.txt", None, "deleted"), file("loose/u.txt", None, "untracked"), file("mod.txt", None, "modified")]);
        assert!(st.conflicts.is_empty());
    }

    #[test]
    fn status_in_empty_repo_has_no_commits_yet() {
        let t = repo();
        write(t.path(), "a.txt", "a");
        let st = status(t.path()).unwrap();
        assert_eq!(st.branch.as_deref(), Some("main"));
        assert_eq!(st.changes, vec![file("a.txt", None, "untracked")]);
    }

    fn conflicted() -> tempfile::TempDir {
        let t = repo();
        let d = t.path();
        write(d, "c.txt", "base\n");
        commit_all(d, "base");
        g(d, &["switch", "-q", "-c", "other"]);
        write(d, "c.txt", "other\n");
        commit_all(d, "other");
        g(d, &["switch", "-q", "main"]);
        write(d, "c.txt", "main\n");
        commit_all(d, "main");
        let out = Command::new("git").args(["merge", "other"]).current_dir(d).output().unwrap();
        assert!(!out.status.success());
        t
    }

    #[test]
    fn status_reports_conflict_and_merge_operation() {
        let t = conflicted();
        let st = status(t.path()).unwrap();
        assert_eq!(st.conflicts, vec![file("c.txt", None, "conflicted")]);
        assert!(st.staged.is_empty() && st.changes.is_empty());
        assert_eq!(st.operation, Some("merge"));
    }

    #[test]
    fn resolve_then_continue_finishes_the_merge() {
        let t = conflicted();
        let d = t.path();
        write(d, "c.txt", "resolved\n");
        resolve(d, "c.txt").unwrap();
        assert!(status(d).unwrap().conflicts.is_empty());
        continue_operation(d).unwrap();
        assert_eq!(status(d).unwrap().operation, None);
        assert_eq!(g(d, &["rev-list", "--parents", "-n1", "HEAD"]).split(' ').count(), 3);
    }

    #[test]
    fn abort_cancels_the_merge() {
        let t = conflicted();
        abort_operation(t.path()).unwrap();
        let st = status(t.path()).unwrap();
        assert_eq!(st.operation, None);
        assert!(st.conflicts.is_empty());
        assert!(continue_operation(t.path()).is_err());
    }

    #[test]
    fn stage_and_unstage_round_trip() {
        let t = repo();
        let d = t.path();
        write(d, "a.txt", "a");
        commit_all(d, "base");
        write(d, "a.txt", "b");
        write(d, "n.txt", "n");
        stage(d, &s(&["a.txt", "n.txt"])).unwrap();
        let st = status(d).unwrap();
        assert_eq!(st.staged, vec![file("a.txt", None, "modified"), file("n.txt", None, "added")]);
        assert!(st.changes.is_empty());
        unstage(d, &s(&["a.txt", "n.txt"])).unwrap();
        let st = status(d).unwrap();
        assert!(st.staged.is_empty());
        assert_eq!(st.changes, vec![file("a.txt", None, "modified"), file("n.txt", None, "untracked")]);
    }

    #[test]
    fn unstage_works_before_the_first_commit() {
        let t = repo();
        write(t.path(), "a.txt", "a");
        stage(t.path(), &s(&["a.txt"])).unwrap();
        unstage(t.path(), &s(&["a.txt"])).unwrap();
        assert_eq!(status(t.path()).unwrap().changes, vec![file("a.txt", None, "untracked")]);
    }

    #[test]
    fn paths_outside_the_project_are_rejected() {
        let t = repo();
        assert!(stage(t.path(), &s(&["../x"])).is_err());
        assert!(discard(t.path(), &s(&["C:/x"])).is_err());
        assert!(diff(t.path(), "../x", false).is_err());
    }

    #[test]
    fn discard_restores_tracked_and_trashes_untracked() {
        let t = repo();
        let d = t.path();
        write(d, "a.txt", "keep");
        commit_all(d, "base");
        write(d, "a.txt", "edited");
        g(d, &["add", "a.txt"]);
        write(d, "a.txt", "edited more");
        write(d, "u/new.txt", "x");
        discard(d, &s(&["a.txt", "u/new.txt"])).unwrap();
        assert_eq!(fs::read_to_string(d.join("a.txt")).unwrap(), "keep");
        assert!(!d.join("u/new.txt").exists());
        let st = status(d).unwrap();
        assert!(st.staged.is_empty() && st.changes.is_empty());
    }

    #[test]
    fn discard_of_a_staged_new_file_removes_it() {
        let t = repo();
        let d = t.path();
        write(d, "a.txt", "a");
        commit_all(d, "base");
        write(d, "n.txt", "n");
        g(d, &["add", "n.txt"]);
        discard(d, &s(&["n.txt"])).unwrap();
        assert!(!d.join("n.txt").exists());
        let st = status(d).unwrap();
        assert!(st.staged.is_empty() && st.changes.is_empty());
    }

    #[test]
    fn commit_all_stages_everything_and_returns_the_sha() {
        let t = repo();
        let d = t.path();
        write(d, "a.txt", "a");
        write(d, "b.txt", "b");
        let sha = commit(d, "first", true).unwrap();
        assert_eq!(sha, g(d, &["rev-parse", "HEAD"]));
        let st = status(d).unwrap();
        assert!(st.staged.is_empty() && st.changes.is_empty());
        write(d, "a.txt", "a2");
        assert_eq!(commit(d, "second", false).unwrap_err(), "Nothing to commit");
        g(d, &["checkout", "-q", "--", "a.txt"]);
        assert_eq!(commit(d, "again", true).unwrap_err(), "Nothing to commit");
        assert!(commit(d, "  ", true).is_err());
    }

    #[test]
    fn commit_without_all_takes_only_the_index() {
        let t = repo();
        let d = t.path();
        write(d, "a.txt", "a");
        write(d, "b.txt", "b");
        stage(d, &s(&["a.txt"])).unwrap();
        commit(d, "only a", false).unwrap();
        assert_eq!(status(d).unwrap().changes, vec![file("b.txt", None, "untracked")]);
    }

    #[test]
    fn commit_hook_failure_comes_back_with_its_output() {
        let t = repo();
        let d = t.path();
        write(d, ".git/hooks/pre-commit", "#!/bin/sh\necho hook says no >&2\nexit 1\n");
        write(d, "a.txt", "a");
        let err = commit(d, "blocked", true).unwrap_err();
        assert!(err.contains("hook says no"), "{err}");
    }

    #[test]
    fn log_is_paginated_newest_first() {
        let t = repo();
        let d = t.path();
        assert!(log(d, 0, 10).unwrap().is_empty());
        for i in 1..=5 {
            write(d, "a.txt", &i.to_string());
            commit_all(d, &format!("c{i}"));
        }
        let page = log(d, 0, 2).unwrap();
        assert_eq!(page.iter().map(|e| e.subject.as_str()).collect::<Vec<_>>(), ["c5", "c4"]);
        assert_eq!(page[0].author, "t");
        assert_eq!(page[0].sha.len(), 40);
        assert!(page[0].sha.starts_with(&page[0].short));
        assert!(page[0].time > 1_600_000_000);
        let next = log(d, 2, 10).unwrap();
        assert_eq!(next.iter().map(|e| e.subject.as_str()).collect::<Vec<_>>(), ["c3", "c2", "c1"]);
    }

    #[test]
    fn diff_unstaged_compares_index_with_disk() {
        let t = repo();
        let d = t.path();
        write(d, "a.txt", "one\n");
        commit_all(d, "base");
        write(d, "a.txt", "two\n");
        let df = diff(d, "a.txt", false).unwrap();
        assert_eq!((df.left.as_str(), df.right.as_str(), df.binary), ("one\n", "two\n", false));
        write(d, "u.txt", "new\n");
        let df = diff(d, "u.txt", false).unwrap();
        assert_eq!((df.left.as_str(), df.right.as_str()), ("", "new\n"));
        fs::remove_file(d.join("a.txt")).unwrap();
        assert_eq!(diff(d, "a.txt", false).unwrap().right, "");
    }

    #[test]
    fn diff_staged_compares_head_with_index() {
        let t = repo();
        let d = t.path();
        write(d, "a.txt", "one\n");
        commit_all(d, "base");
        write(d, "a.txt", "two\n");
        g(d, &["add", "a.txt"]);
        write(d, "a.txt", "three\n");
        let df = diff(d, "a.txt", true).unwrap();
        assert_eq!((df.left.as_str(), df.right.as_str()), ("one\n", "two\n"));
        write(d, "n.txt", "n\n");
        g(d, &["add", "n.txt"]);
        assert_eq!(diff(d, "n.txt", true).unwrap().left, "");
    }

    #[test]
    fn diff_flags_binary_files() {
        let t = repo();
        let d = t.path();
        fs::write(d.join("b.bin"), [0u8, 1, 2]).unwrap();
        assert!(diff(d, "b.bin", false).unwrap().binary);
    }

    #[test]
    fn branches_create_and_switch() {
        let t = repo();
        let d = t.path();
        write(d, "a.txt", "a");
        commit_all(d, "base");
        create_branch(d, "feature", None).unwrap();
        assert_eq!(status(d).unwrap().branch.as_deref(), Some("feature"));
        create_branch(d, "from-main", Some("main")).unwrap();
        switch(d, "main").unwrap();
        let list = branches(d).unwrap();
        assert_eq!(list.iter().map(|b| (b.name.as_str(), b.current)).collect::<Vec<_>>(), [("feature", false), ("from-main", false), ("main", true)]);
        assert!(list.iter().all(|b| !b.remote && b.upstream.is_none()));
        assert!(switch(d, "missing").is_err());
        assert!(create_branch(d, "bad name", None).is_err());
        assert!(switch(d, "-f").is_err());
    }

    #[test]
    fn remote_branches_are_listed_and_tracked_on_switch() {
        let origin = repo();
        write(origin.path(), "a.txt", "a");
        commit_all(origin.path(), "base");
        g(origin.path(), &["branch", "side"]);
        let parent = tempfile::tempdir().unwrap();
        let url = origin.path().to_string_lossy().into_owned();
        let target = clone(&url, parent.path()).unwrap();
        let work = Path::new(&target);
        let list = branches(work).unwrap();
        assert!(list.iter().any(|b| b.remote && b.name == "origin/side"));
        assert!(!list.iter().any(|b| b.name.ends_with("HEAD")));
        let main = list.iter().find(|b| b.current).unwrap();
        assert_eq!(main.upstream.as_deref(), Some("origin/main"));
        switch(work, "origin/side").unwrap();
        assert_eq!(status(work).unwrap().branch.as_deref(), Some("side"));
        assert_eq!(status(work).unwrap().upstream.as_deref(), Some("origin/side"));
    }

    #[test]
    fn commit_files_and_diff_cover_root_and_rename() {
        let t = repo();
        let d = t.path();
        write(d, "a.txt", "alpha\nbeta\ngamma\ndelta\n");
        write(d, "gone.txt", "g");
        commit_all(d, "root");
        let root = g(d, &["rev-parse", "HEAD"]);
        assert_eq!(commit_files(d, &root).unwrap(), vec![file("a.txt", None, "added"), file("gone.txt", None, "added")]);
        assert_eq!(commit_diff(d, &root, "a.txt").unwrap().left, "");
        write(d, "a.txt", "alpha\nbeta\ngamma\ndelta\nepsilon\n");
        fs::remove_file(d.join("gone.txt")).unwrap();
        commit_all(d, "second");
        let second = g(d, &["rev-parse", "HEAD"]);
        assert_eq!(commit_files(d, &second).unwrap(), vec![file("a.txt", None, "modified"), file("gone.txt", None, "deleted")]);
        let df = commit_diff(d, &second, "a.txt").unwrap();
        assert!(df.right.ends_with("epsilon\n") && !df.left.contains("epsilon"));
        assert!(commit_files(d, "nothex!").is_err());
        assert!(commit_diff(d, &second, "../x").is_err());
    }

    #[test]
    fn push_args_set_upstream_only_when_missing() {
        assert_eq!(push_args(Some("main"), true).unwrap(), ["push"]);
        assert_eq!(push_args(Some("feat"), false).unwrap(), ["push", "-u", "origin", "feat"]);
        assert!(push_args(None, false).is_err());
    }

    #[test]
    fn clone_name_comes_from_the_last_url_segment() {
        assert_eq!(clone_name("https://github.com/a/b.git").unwrap(), "b");
        assert_eq!(clone_name("https://github.com/a/b/").unwrap(), "b");
        assert_eq!(clone_name("git@github.com:a/b.git").unwrap(), "b");
        assert_eq!(clone_name("D:\\x\\proj").unwrap(), "proj");
        assert!(clone_name("https://").is_err());
        assert!(clone_name("--upload-pack=x").is_err());
    }

    #[test]
    fn clone_creates_the_folder_and_refuses_to_overwrite() {
        let origin = repo();
        write(origin.path(), "a.txt", "a");
        commit_all(origin.path(), "base");
        let url = origin.path().to_string_lossy().into_owned();
        let parent = tempfile::tempdir().unwrap();
        let target = clone(&url, parent.path()).unwrap();
        assert!(Path::new(&target).join("a.txt").exists());
        assert!(clone(&url, parent.path()).is_err());
        assert!(clone("-evil", parent.path()).is_err());
    }

    #[test]
    fn publish_rejects_bad_names_before_running_gh() {
        let t = repo();
        assert!(publish(t.path(), "", true).is_err());
        assert!(publish(t.path(), "--source", true).is_err());
    }

    #[test]
    fn commit_diff_of_a_rename_reads_the_old_path() {
        let t = repo();
        let d = t.path();
        write(d, "old.txt", "alpha\nbeta\ngamma\ndelta\nepsilon\n");
        commit_all(d, "base");
        g(d, &["mv", "old.txt", "new.txt"]);
        commit_all(d, "move");
        let sha = g(d, &["rev-parse", "HEAD"]);
        let df = commit_diff(d, &sha, "new.txt").unwrap();
        assert_eq!(df.left, df.right);
        assert!(df.left.starts_with("alpha"));
    }

    #[test]
    fn git_internals_are_rejected_in_any_case() {
        let t = repo();
        let d = t.path();
        for bad in [".git/HEAD", ".GIT/HEAD", ".Git\\config"] {
            assert!(discard(d, &s(&[bad])).is_err(), "{bad}");
            assert!(stage(d, &s(&[bad])).is_err(), "{bad}");
            assert!(diff(d, bad, false).is_err(), "{bad}");
        }
        assert!(d.join(".git/HEAD").exists());
    }

    #[test]
    fn oversized_diff_sides_come_back_binary_and_empty() {
        let t = repo();
        let d = t.path();
        write(d, "big.txt", &"a".repeat(MAX_TEXT as usize + 1));
        let df = diff(d, "big.txt", false).unwrap();
        assert!(df.binary && df.left.is_empty() && df.right.is_empty());
    }
}
