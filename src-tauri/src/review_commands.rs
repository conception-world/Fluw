use crate::agent::runtime::{Restored, Runtime};
use crate::chat_commands::blocking;
use crate::chats::{Chats, Touched};
use crate::checks::{self, CheckResult};
use crate::git::{self, FileChange, FileDiff};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tauri::State;

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Changes {
    pub base: String,
    pub files: Vec<FileChange>,
}

fn review_index(chats: &Chats, project: &str) -> Result<PathBuf, String> {
    let dir = chats.project_dir(project);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir.join("review.index"))
}

#[tauri::command]
pub async fn git_ready(project: String) -> Result<bool, String> {
    blocking(move || Ok(git::is_repo(Path::new(&project)))).await
}

#[tauri::command]
pub async fn git_init(project: String) -> Result<(), String> {
    blocking(move || {
        let _index = git::index_lock();
        let dir = Path::new(&project);
        if git::is_repo(dir) {
            return Err("This project already has a repository".into());
        }
        git::init(dir)
    })
    .await
}

#[tauri::command]
pub async fn review_changes(chats: State<'_, Arc<Chats>>, project: String, base: String) -> Result<Changes, String> {
    let chats = chats.inner().clone();
    blocking(move || {
        let _index = git::index_lock();
        let files = git::changes(Path::new(&project), &review_index(&chats, &project)?, &base)?;
        Ok(Changes { base, files })
    })
    .await
}

#[tauri::command]
pub async fn review_file(chats: State<'_, Arc<Chats>>, project: String, base: String, path: String) -> Result<FileDiff, String> {
    let chats = chats.inner().clone();
    blocking(move || {
        let _index = git::index_lock();
        git::file_diff(Path::new(&project), &review_index(&chats, &project)?, &base, &path)
    })
    .await
}

#[tauri::command]
pub async fn review_discard(
    chats: State<'_, Arc<Chats>>,
    project: String,
    base: String,
    path: String,
    hunk: Option<usize>,
    stamp: String,
) -> Result<(), String> {
    let chats = chats.inner().clone();
    blocking(move || {
        let _index = git::index_lock();
        let dir = Path::new(&project);
        match hunk {
            None => git::discard_file(dir, &base, &path, &stamp),
            Some(i) => git::discard_hunk(dir, &review_index(&chats, &project)?, &base, &path, i, &stamp),
        }
    })
    .await
}

#[tauri::command]
pub async fn review_checks(project: String) -> Result<Vec<CheckResult>, String> {
    blocking(move || {
        let dir = Path::new(&project);
        Ok(match checks::defs(dir) {
            Ok(defs) => checks::run_all(dir, &defs, Duration::from_secs(300)),
            Err(output) => vec![CheckResult { name: "Checks".into(), ok: false, output }],
        })
    })
    .await
}

#[tauri::command]
pub async fn review_commit(
    chats: State<'_, Arc<Chats>>,
    runtime: State<'_, Runtime>,
    project: String,
    id: String,
    base: String,
    message: String,
) -> Result<String, String> {
    let (chats, runtime) = (chats.inner().clone(), runtime.inner().clone());
    blocking(move || {
        let _index = git::index_lock();
        chats.get(&project, &id)?;
        let dir = Path::new(&project);
        let paths: Vec<String> = git::changes(dir, &review_index(&chats, &project)?, &base)?.into_iter().map(|f| f.path).collect();
        let sha = checks::commit(dir, &paths, &message)?;
        runtime.review_base(&project, &id, &sha)?;
        Ok(sha)
    })
    .await
}

#[tauri::command]
pub async fn chat_restore(runtime: State<'_, Runtime>, project: String, id: String, to: String, label: String) -> Result<Restored, String> {
    let runtime = runtime.inner().clone();
    blocking(move || runtime.restore(&project, &id, &to, &label)).await
}

#[tauri::command]
pub async fn chat_touched_by_others(chats: State<'_, Arc<Chats>>, project: String, id: String, paths: Vec<String>, since: u64) -> Result<Vec<Touched>, String> {
    let chats = chats.inner().clone();
    blocking(move || {
        chats.get(&project, &id)?;
        Ok(chats.touched_by_others(&project, &id, &paths, since))
    })
    .await
}

#[tauri::command]
pub async fn review_point_time(project: String, rev: String) -> Result<u64, String> {
    blocking(move || {
        let dir = Path::new(&project);
        let sha = git::commit_id(dir, &rev)?;
        let secs = git::run(dir, &["show", "-s", "--format=%ct", &sha], &[])?;
        secs.trim().parse::<u64>().map(|s| s * 1000).map_err(|e| e.to_string())
    })
    .await
}
