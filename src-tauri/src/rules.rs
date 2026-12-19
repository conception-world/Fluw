use crate::accounts::Homes;
use crate::agent::launch::project_slug;
use crate::agent::runtime::write_atomic;
use crate::chat_commands::blocking;
use crate::settings;
use crate::store::DataDir;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter, Manager, State};

const OFF: &str = "off";

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleFile {
    pub path: String,
    pub label: String,
    pub scope: &'static str,
    pub readers: Vec<&'static str>,
    pub bytes: Option<u64>,
    pub mirror: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum MirrorState {
    Same,
    Written,
    Conflict,
    Off,
}

fn global_files(homes: &Homes) -> [(PathBuf, String, &'static [&'static str]); 2] {
    let codex_label = if homes.codex == homes.home.join(".codex") { "~/.codex/AGENTS.md".to_string() } else { homes.codex.join("AGENTS.md").to_string_lossy().into_owned() };
    [
        (homes.claude_dir().join("CLAUDE.md"), "~/.claude/CLAUDE.md".to_string(), &["claude", "free"]),
        (homes.codex.join("AGENTS.md"), codex_label, &["codex"]),
    ]
}

pub fn external_files(homes: &Homes) -> Vec<PathBuf> {
    global_files(homes).into_iter().map(|(path, _, _)| path).collect()
}

fn size(path: &Path) -> Option<u64> {
    fs::metadata(path).ok().filter(|m| m.is_file()).map(|m| m.len())
}

pub fn rule_files(project: &Path, homes: &Homes, mirror: bool) -> Vec<RuleFile> {
    let claude: &[&str] = &["claude", "free"];
    let mut out = Vec::new();
    let mut project_file = |rel: &str, readers: &[&'static str], always: bool, mirror: bool| {
        let bytes = size(&project.join(rel));
        if bytes.is_some() || always {
            out.push(RuleFile { path: rel.into(), label: rel.into(), scope: "project", readers: readers.to_vec(), bytes, mirror });
        }
    };
    project_file("CLAUDE.md", claude, true, false);
    project_file("CLAUDE.local.md", claude, false, false);
    project_file(".claude/CLAUDE.md", claude, false, false);
    project_file("AGENTS.md", &["codex"], true, mirror);
    for (path, label, readers) in global_files(homes) {
        let bytes = size(&path);
        if bytes.is_some() {
            out.push(RuleFile { path: path.to_string_lossy().into_owned(), label, scope: "global", readers: readers.to_vec(), bytes, mirror: false });
        }
    }
    out
}

fn digest(text: &str) -> String {
    Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

fn state_path(data: &Path, project: &Path) -> PathBuf {
    data.join("projects").join(project_slug(&project.to_string_lossy())).join("agents-mirror")
}

fn write_agents(project: &Path, state: &Path, text: &str) -> Result<MirrorState, String> {
    write_atomic(&project.join("AGENTS.md"), text.as_bytes()).map_err(|e| format!("Couldn't write AGENTS.md: {e}"))?;
    write_atomic(state, digest(text).as_bytes()).map_err(|e| e.to_string())?;
    Ok(MirrorState::Written)
}

pub fn sync(project: &Path, state: &Path, enabled: bool) -> Result<MirrorState, String> {
    let saved = fs::read_to_string(state).unwrap_or_default();
    if !enabled || saved.trim() == OFF {
        return Ok(MirrorState::Off);
    }
    let Ok(claude) = fs::read_to_string(project.join("CLAUDE.md")) else { return Ok(MirrorState::Same) };
    match fs::read_to_string(project.join("AGENTS.md")) {
        Err(_) => write_agents(project, state, &claude),
        Ok(agents) if agents == claude => {
            write_atomic(state, digest(&claude).as_bytes()).map_err(|e| e.to_string())?;
            Ok(MirrorState::Same)
        }
        Ok(agents) if digest(&agents) == saved.trim() => write_agents(project, state, &claude),
        Ok(_) => Ok(MirrorState::Conflict),
    }
}

pub fn resolve(project: &Path, state: &Path, replace: bool) -> Result<MirrorState, String> {
    if !replace {
        write_atomic(state, OFF.as_bytes()).map_err(|e| e.to_string())?;
        return Ok(MirrorState::Off);
    }
    let claude = fs::read_to_string(project.join("CLAUDE.md")).map_err(|_| "CLAUDE.md wasn't found".to_string())?;
    write_agents(project, state, &claude)
}

pub fn on_claude_changed(app: &AppHandle, label: &str, root: &Path) {
    let data = app.state::<DataDir>();
    let enabled = settings::load(&data.path("settings.json")).mirror_agents;
    match sync(root, &state_path(&data.path(""), root), enabled) {
        Ok(MirrorState::Conflict) => {
            let _ = app.emit_to(label, "rules:conflict", ());
        }
        Ok(_) => {}
        Err(e) => eprintln!("Fluw couldn't mirror CLAUDE.md: {e}"),
    }
}

#[tauri::command]
pub async fn rules_list(data: State<'_, DataDir>, accounts: State<'_, std::sync::Arc<crate::accounts::Accounts>>, project: String) -> Result<Vec<RuleFile>, String> {
    let mirror = settings::load(&data.path("settings.json")).mirror_agents;
    let homes = accounts.homes().clone();
    blocking(move || Ok(rule_files(Path::new(&project), &homes, mirror))).await
}

#[tauri::command]
pub async fn rules_mirror(data: State<'_, DataDir>, project: String, replace: bool) -> Result<MirrorState, String> {
    let state = state_path(&data.path(""), Path::new(&project));
    blocking(move || resolve(Path::new(&project), &state, replace)).await
}

#[tauri::command]
pub async fn rules_sync(data: State<'_, DataDir>, project: String) -> Result<MirrorState, String> {
    let root = data.path("");
    let state = state_path(&root, Path::new(&project));
    let enabled = settings::load(&data.path("settings.json")).mirror_agents;
    blocking(move || {
        if enabled && fs::read_to_string(&state).is_ok_and(|s| s.trim() == OFF) {
            let _ = fs::remove_file(&state);
        }
        sync(Path::new(&project), &state, enabled)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Rig {
        _dir: tempfile::TempDir,
        project: PathBuf,
        state: PathBuf,
        homes: Homes,
    }

    fn rig() -> Rig {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("p");
        fs::create_dir_all(&project).unwrap();
        let home = dir.path().join("h");
        fs::create_dir_all(home.join(".claude")).unwrap();
        let homes = Homes::new(home.clone(), home.join(".codex"));
        let state = dir.path().join("data/projects/p/agents-mirror");
        Rig { project, state, homes, _dir: dir }
    }

    fn put(path: PathBuf, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    #[test]
    fn list_without_files_keeps_the_two_project_rows() {
        let r = rig();
        let list = rule_files(&r.project, &r.homes, true);
        let names: Vec<_> = list.iter().map(|f| f.label.as_str()).collect();
        assert_eq!(names, ["CLAUDE.md", "AGENTS.md"]);
        assert!(list.iter().all(|f| f.bytes.is_none()));
        assert!(list[1].mirror && !list[0].mirror);
    }

    #[test]
    fn list_with_files_is_ordered_and_sized() {
        let r = rig();
        put(r.project.join("CLAUDE.md"), "abc");
        put(r.project.join(".claude/CLAUDE.md"), "x");
        put(r.project.join("CLAUDE.local.md"), "xy");
        put(r.homes.claude_dir().join("CLAUDE.md"), "global");
        put(r.homes.codex.join("AGENTS.md"), "codex");
        let list = rule_files(&r.project, &r.homes, false);
        let names: Vec<_> = list.iter().map(|f| f.label.as_str()).collect();
        assert_eq!(names, ["CLAUDE.md", "CLAUDE.local.md", ".claude/CLAUDE.md", "AGENTS.md", "~/.claude/CLAUDE.md", "~/.codex/AGENTS.md"]);
        assert_eq!(list[0].bytes, Some(3));
        assert!(!list[3].mirror);
        assert_eq!(list[4].scope, "global");
        assert_eq!(list[5].readers, ["codex"]);
    }

    #[test]
    fn mirror_writes_and_writes_again_on_the_next_change() {
        let r = rig();
        put(r.project.join("CLAUDE.md"), "one");
        assert_eq!(sync(&r.project, &r.state, true).unwrap(), MirrorState::Written);
        assert_eq!(fs::read_to_string(r.project.join("AGENTS.md")).unwrap(), "one");
        assert_eq!(sync(&r.project, &r.state, true).unwrap(), MirrorState::Same);
        put(r.project.join("CLAUDE.md"), "two");
        assert_eq!(sync(&r.project, &r.state, true).unwrap(), MirrorState::Written);
        assert_eq!(fs::read_to_string(r.project.join("AGENTS.md")).unwrap(), "two");
    }

    #[test]
    fn foreign_agents_file_is_a_conflict_until_replaced() {
        let r = rig();
        put(r.project.join("CLAUDE.md"), "claude");
        put(r.project.join("AGENTS.md"), "mine");
        assert_eq!(sync(&r.project, &r.state, true).unwrap(), MirrorState::Conflict);
        assert_eq!(fs::read_to_string(r.project.join("AGENTS.md")).unwrap(), "mine");
        assert_eq!(resolve(&r.project, &r.state, true).unwrap(), MirrorState::Written);
        assert_eq!(fs::read_to_string(r.project.join("AGENTS.md")).unwrap(), "claude");
        put(r.project.join("CLAUDE.md"), "claude 2");
        assert_eq!(sync(&r.project, &r.state, true).unwrap(), MirrorState::Written);
    }

    #[test]
    fn off_never_writes() {
        let r = rig();
        put(r.project.join("CLAUDE.md"), "claude");
        assert_eq!(sync(&r.project, &r.state, false).unwrap(), MirrorState::Off);
        assert!(!r.project.join("AGENTS.md").exists());
        put(r.project.join("AGENTS.md"), "mine");
        assert_eq!(resolve(&r.project, &r.state, false).unwrap(), MirrorState::Off);
        assert_eq!(sync(&r.project, &r.state, true).unwrap(), MirrorState::Off);
        assert_eq!(fs::read_to_string(r.project.join("AGENTS.md")).unwrap(), "mine");
    }

    #[test]
    fn no_claude_md_does_nothing() {
        let r = rig();
        assert_eq!(sync(&r.project, &r.state, true).unwrap(), MirrorState::Same);
        assert!(!r.project.join("AGENTS.md").exists());
    }
}
