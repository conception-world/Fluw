pub mod index;

use crate::chat_commands::blocking;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

const ROOT: &str = "Workspace";
const VAULT_LIMIT: usize = 5_000;
const NEW_BOARD: &str = "---\n\nkanban-plugin: board\n\n---\n\n## To do\n\n\n\n## Doing\n\n\n\n## Done\n\n\n\n\n%% kanban:settings\n```\n{\"kanban-plugin\":\"board\"}\n```\n%%\n";
const NEW_CANVAS: &str = "{\n  \"nodes\": [],\n  \"edges\": []\n}\n";

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum Tool {
    Vault,
    Notes,
    Kanban,
    Canvas,
}

impl Tool {
    pub const ALL: [Tool; 4] = [Tool::Vault, Tool::Notes, Tool::Kanban, Tool::Canvas];

    pub fn folder(self) -> &'static str {
        match self {
            Tool::Vault => "Vault",
            Tool::Notes => "Notes",
            Tool::Kanban => "Kanban",
            Tool::Canvas => "Canvas",
        }
    }

    fn ext(self) -> &'static str {
        if self == Tool::Canvas { "canvas" } else { "md" }
    }

    fn of_folder(name: &str) -> Option<Tool> {
        Tool::ALL.into_iter().find(|t| t.folder() == name)
    }
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Tools {
    pub vault: bool,
    pub notes: bool,
    pub kanban: bool,
    pub canvas: bool,
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SpaceInfo {
    pub root: Option<String>,
    pub tools: Tools,
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SpaceItem {
    pub tool: Tool,
    pub path: String,
    pub name: String,
    pub dir: bool,
    pub modified: u64,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Renamed {
    pub path: String,
    pub links: usize,
    pub failed: Vec<String>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Changed {
    pub tool: Tool,
}

pub(crate) fn space(project: &Path) -> PathBuf {
    project.join(ROOT)
}

pub fn info(project: &Path) -> SpaceInfo {
    let root = space(project);
    let on = |t: Tool| root.join(t.folder()).is_dir();
    SpaceInfo {
        root: root.is_dir().then(|| root.to_string_lossy().replace('\\', "/")),
        tools: Tools { vault: on(Tool::Vault), notes: on(Tool::Notes), kanban: on(Tool::Kanban), canvas: on(Tool::Canvas) },
    }
}

pub fn create(project: &Path, tools: &[Tool]) -> Result<SpaceInfo, String> {
    if tools.is_empty() {
        return Err("Pick at least one tool".into());
    }
    let root = space(project);
    for tool in tools {
        let dir = root.join(tool.folder());
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        if *tool == Tool::Vault {
            fs::create_dir_all(dir.join(".obsidian")).map_err(|e| e.to_string())?;
        }
    }
    Ok(info(project))
}

fn check_name(name: &str) -> Result<&str, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Name can't be empty".into());
    }
    if name == "." || name == ".." || name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']) {
        return Err("Name can't contain / \\ : * ? \" < > | or be ..".into());
    }
    let stem = name.split('.').next().unwrap_or("").trim().to_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.as_bytes()[3].is_ascii_digit());
    if device || name.ends_with('.') || name.chars().any(char::is_control) {
        return Err(format!("{name} isn't a valid file name on Windows"));
    }
    Ok(name)
}

pub(crate) fn resolve(project: &Path, rel: &str) -> Result<(Tool, PathBuf), String> {
    let outside = || format!("{rel} is outside the workspace");
    let parts: Vec<_> = Path::new(rel).components().collect();
    if rel.contains(':') || parts.len() < 2 || !parts.iter().all(|c| matches!(c, Component::Normal(_))) {
        return Err(outside());
    }
    if parts.iter().any(|c| hidden(&c.as_os_str().to_string_lossy())) {
        return Err(outside());
    }
    let tool = Tool::of_folder(&parts[0].as_os_str().to_string_lossy()).ok_or_else(outside)?;
    let path = space(project).join(rel);
    let inside = real(&path).strip_prefix(real(&space(project))).map(Path::to_path_buf).map_err(|_| outside())?;
    if inside.components().any(|c| hidden(&c.as_os_str().to_string_lossy())) {
        return Err(outside());
    }
    Ok((tool, path))
}

fn real(path: &Path) -> PathBuf {
    let mut rest = Vec::new();
    let mut at = path;
    loop {
        if let Ok(found) = fs::canonicalize(at) {
            return rest.into_iter().rev().fold(found, |p: PathBuf, n| p.join(n));
        }
        match (at.parent(), at.file_name()) {
            (Some(parent), Some(name)) => {
                rest.push(name.to_os_string());
                at = parent;
            }
            _ => return path.to_path_buf(),
        }
    }
}

fn rel_path(project: &Path, path: &Path) -> String {
    path.strip_prefix(space(project)).map(|p| p.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/")).unwrap_or_default()
}

fn modified(meta: &fs::Metadata) -> u64 {
    meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn hidden(name: &str) -> bool {
    name.starts_with('.')
}

fn walk(project: &Path, tool: Tool, dir: &Path, out: &mut Vec<SpaceItem>) {
    let Ok(read) = fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = read.flatten().filter(|e| !hidden(&e.file_name().to_string_lossy())).collect();
    entries.sort_by(|a, b| {
        let is_dir = |e: &fs::DirEntry| e.file_type().is_ok_and(|t| t.is_dir());
        is_dir(b).cmp(&is_dir(a)).then_with(|| a.file_name().to_string_lossy().to_lowercase().cmp(&b.file_name().to_string_lossy().to_lowercase()))
    });
    for entry in entries {
        if out.len() >= VAULT_LIMIT {
            return;
        }
        let Ok(meta) = entry.metadata() else { continue };
        let path = entry.path();
        out.push(SpaceItem { tool, path: rel_path(project, &path), name: entry.file_name().to_string_lossy().into_owned(), dir: meta.is_dir(), modified: modified(&meta) });
        if meta.is_dir() {
            walk(project, tool, &path, out);
        }
    }
}

pub fn list(project: &Path, tool: Tool) -> Result<Vec<SpaceItem>, String> {
    let dir = space(project).join(tool.folder());
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    if tool == Tool::Vault {
        walk(project, tool, &dir, &mut out);
        return Ok(out);
    }
    for entry in fs::read_dir(&dir).map_err(|e| e.to_string())?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Ok(meta) = entry.metadata() else { continue };
        if hidden(&name) || !meta.is_file() || !name.to_lowercase().ends_with(&format!(".{}", tool.ext())) {
            continue;
        }
        out.push(SpaceItem { tool, path: rel_path(project, &entry.path()), name, dir: false, modified: modified(&meta) });
    }
    out.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    Ok(out)
}

fn with_ext(name: &str, ext: &str) -> String {
    if ext.is_empty() || name.to_lowercase().ends_with(&format!(".{}", ext.to_lowercase())) { name.to_string() } else { format!("{name}.{ext}") }
}

pub fn new_item(project: &Path, tool: Tool, name: &str, dir: bool) -> Result<String, String> {
    let name = check_name(name)?;
    if dir && tool != Tool::Vault {
        return Err("Folders are only for the Vault".into());
    }
    let parent = space(project).join(tool.folder());
    fs::create_dir_all(&parent).map_err(|e| e.to_string())?;
    let file = |n: u32| {
        let base = if n == 1 { name.to_string() } else { format!("{name} {n}") };
        parent.join(if dir { base } else { with_ext(&base, tool.ext()) })
    };
    let Some(target) = (1..1000).map(file).find(|p| !p.exists()) else {
        return Err(format!("{name} already exists"));
    };
    if dir {
        fs::create_dir(&target).map_err(|e| e.to_string())?;
    } else {
        let body = match tool {
            Tool::Kanban => NEW_BOARD,
            Tool::Canvas => NEW_CANVAS,
            _ => "",
        };
        fs::write(&target, body).map_err(|e| e.to_string())?;
    }
    Ok(rel_path(project, &target))
}

fn relocate(project: &Path, tool: Tool, source: &Path, target: &Path) -> Result<Renamed, String> {
    index::relocate_with(project, tool, &rel_path(project, source), &rel_path(project, target), || fs::rename(source, target).map_err(|e| e.to_string()))
}

pub(crate) fn rename_in_project(project: &Path, from: &str, to: &str, op: impl FnOnce() -> Result<(), String>) -> Result<Renamed, String> {
    let inside = |p: &str| p.replace('\\', "/").strip_prefix(&format!("{ROOT}/")).filter(|r| r.starts_with("Vault/")).map(str::to_string);
    match (inside(from), inside(to)) {
        (Some(a), Some(b)) => index::relocate_with(project, Tool::Vault, &a, &b, op).map(|r| Renamed { path: to.to_string(), ..r }),
        _ => op().map(|_| Renamed { path: to.to_string(), links: 0, failed: Vec::new() }),
    }
}

pub fn new_at(project: &Path, rel: &str) -> Result<String, String> {
    let parts: Vec<&str> = rel.split('/').collect();
    for part in &parts[1..] {
        if check_name(part)? != *part {
            return Err(format!("{part} isn't a valid name"));
        }
    }
    let (tool, _) = resolve(project, rel)?;
    let (_, path) = resolve(project, &with_ext(rel, tool.ext()))?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::OpenOptions::new().write(true).create_new(true).open(&path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::AlreadyExists { format!("{rel} already exists") } else { e.to_string() }
    })?;
    Ok(rel_path(project, &path))
}

pub fn rename(project: &Path, rel: &str, name: &str) -> Result<Renamed, String> {
    let name = check_name(name)?;
    let (tool, source) = resolve(project, rel)?;
    if !source.exists() {
        return Err(format!("{rel} doesn't exist"));
    }
    let ext = if source.is_dir() { String::new() } else { source.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default() };
    let target = source.with_file_name(with_ext(name, &ext));
    let same = source.file_name().map(|n| n.to_string_lossy().to_lowercase()) == target.file_name().map(|n| n.to_string_lossy().to_lowercase());
    if target.exists() && !same {
        return Err(format!("{} already exists", target.file_name().unwrap_or_default().to_string_lossy()));
    }
    relocate(project, tool, &source, &target)
}

pub fn move_to_dir(project: &Path, rel: &str, dir: &str) -> Result<Renamed, String> {
    let (tool, source) = resolve(project, rel)?;
    let Some(name) = source.file_name().filter(|_| source.exists()).map(|n| n.to_string_lossy().into_owned()) else {
        return Err(format!("{rel} doesn't exist"));
    };
    let (into, target) = resolve(project, &format!("{}/{name}", dir.trim_end_matches('/')))?;
    if into != tool {
        return Err(format!("{name} can only move inside {}", tool.folder()));
    }
    if target == source {
        return Ok(Renamed { path: rel_path(project, &source), links: 0, failed: Vec::new() });
    }
    if real(&target).starts_with(real(&source)) {
        return Err(format!("Can't move {name} into itself"));
    }
    if target.exists() {
        return Err(format!("{name} already exists in {dir}"));
    }
    if !target.parent().is_some_and(Path::is_dir) {
        return Err(format!("{dir} doesn't exist"));
    }
    relocate(project, tool, &source, &target)
}

pub fn trash(project: &Path, rel: &str) -> Result<(), String> {
    let (_, path) = resolve(project, rel)?;
    trash::delete(path).map_err(|e| e.to_string())
}

pub fn changed_tools(paths: &[String]) -> Vec<Tool> {
    if paths.is_empty() {
        return Tool::ALL.to_vec();
    }
    Tool::ALL
        .into_iter()
        .filter(|t| {
            let prefix = format!("{ROOT}/{}", t.folder());
            paths.iter().any(|p| (p == &prefix || p.starts_with(&format!("{prefix}/"))) && !p.split('/').any(hidden))
        })
        .collect()
}

#[tauri::command]
pub async fn space_info(project: String) -> Result<SpaceInfo, String> {
    blocking(move || Ok(info(Path::new(&project)))).await
}

#[tauri::command]
pub async fn space_create(project: String, tools: Vec<Tool>) -> Result<SpaceInfo, String> {
    blocking(move || create(Path::new(&project), &tools)).await
}

#[tauri::command]
pub async fn space_list(project: String, tool: Tool) -> Result<Vec<SpaceItem>, String> {
    blocking(move || list(Path::new(&project), tool)).await
}

#[tauri::command]
pub async fn space_new(project: String, tool: Tool, name: String, dir: bool) -> Result<String, String> {
    blocking(move || new_item(Path::new(&project), tool, &name, dir)).await
}

#[tauri::command]
pub async fn space_new_at(project: String, path: String) -> Result<String, String> {
    blocking(move || new_at(Path::new(&project), &path)).await
}

#[tauri::command]
pub async fn space_rename(project: String, path: String, name: String) -> Result<Renamed, String> {
    blocking(move || rename(Path::new(&project), &path, &name)).await
}

#[tauri::command]
pub async fn space_move(project: String, path: String, dir: String) -> Result<Renamed, String> {
    blocking(move || move_to_dir(Path::new(&project), &path, &dir)).await
}

#[tauri::command]
pub async fn space_trash(project: String, path: String) -> Result<(), String> {
    blocking(move || trash(Path::new(&project), &path)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(items: &[SpaceItem]) -> Vec<&str> {
        items.iter().map(|i| i.path.as_str()).collect()
    }

    #[test]
    fn creates_only_the_tools_asked_and_more_later() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        assert_eq!(info(p).root, None);
        let got = create(p, &[Tool::Vault, Tool::Kanban]).unwrap();
        assert!(got.root.unwrap().ends_with("/Workspace"));
        assert_eq!(got.tools, Tools { vault: true, notes: false, kanban: true, canvas: false });
        assert!(p.join("Workspace/Vault/.obsidian").is_dir());
        assert!(!p.join("Workspace/Notes").exists());
        assert_eq!(create(p, &[Tool::Canvas]).unwrap().tools, Tools { vault: true, notes: false, kanban: true, canvas: true });
        assert!(create(p, &[]).is_err());
    }

    #[test]
    fn lists_vault_as_tree_and_others_flat() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        create(p, &[Tool::Vault, Tool::Notes, Tool::Canvas]).unwrap();
        fs::create_dir_all(p.join("Workspace/Vault/References")).unwrap();
        fs::write(p.join("Workspace/Vault/References/shop.png"), "x").unwrap();
        fs::write(p.join("Workspace/Vault/Lore.md"), "x").unwrap();
        fs::write(p.join("Workspace/Vault/.obsidian/app.json"), "{}").unwrap();
        fs::write(p.join("Workspace/Notes/Shop UI.md"), "x").unwrap();
        fs::write(p.join("Workspace/Notes/image.png"), "x").unwrap();
        fs::create_dir_all(p.join("Workspace/Notes/attachments")).unwrap();
        fs::write(p.join("Workspace/Canvas/Shop flow.canvas"), "{}").unwrap();
        assert_eq!(paths(&list(p, Tool::Vault).unwrap()), ["Vault/References", "Vault/References/shop.png", "Vault/Lore.md"]);
        let notes = list(p, Tool::Notes).unwrap();
        assert_eq!(paths(&notes), ["Notes/Shop UI.md"]);
        assert_eq!((notes[0].tool, notes[0].name.as_str(), notes[0].dir), (Tool::Notes, "Shop UI.md", false));
        assert!(notes[0].modified > 0);
        assert_eq!(paths(&list(p, Tool::Canvas).unwrap()), ["Canvas/Shop flow.canvas"]);
        assert!(list(p, Tool::Kanban).unwrap().is_empty());
    }

    #[test]
    fn new_items_get_extension_template_and_a_free_name() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        assert_eq!(new_item(p, Tool::Notes, "Untitled", false).unwrap(), "Notes/Untitled.md");
        assert_eq!(new_item(p, Tool::Notes, "Untitled", false).unwrap(), "Notes/Untitled 2.md");
        assert_eq!(new_item(p, Tool::Kanban, "Update 3", false).unwrap(), "Kanban/Update 3.md");
        assert!(fs::read_to_string(p.join("Workspace/Kanban/Update 3.md")).unwrap().contains("kanban-plugin: board"));
        assert_eq!(new_item(p, Tool::Canvas, "Flow", false).unwrap(), "Canvas/Flow.canvas");
        assert_eq!(new_item(p, Tool::Vault, "Lore", true).unwrap(), "Vault/Lore");
        assert!(p.join("Workspace/Vault/Lore").is_dir());
        assert!(new_item(p, Tool::Notes, "Lore", true).is_err());
    }

    #[test]
    fn renames_keep_extension_and_refuse_bad_names() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        new_item(p, Tool::Notes, "Shop", false).unwrap();
        new_item(p, Tool::Notes, "Taken", false).unwrap();
        assert_eq!(rename(p, "Notes/Shop.md", "Shop UI").unwrap().path, "Notes/Shop UI.md");
        assert!(p.join("Workspace/Notes/Shop UI.md").is_file());
        assert_eq!(rename(p, "Notes/Shop UI.md", "shop ui").unwrap().path, "Notes/shop ui.md");
        assert!(rename(p, "Notes/shop ui.md", "Taken").unwrap_err().contains("already exists"));
        for bad in ["", "  ", "a/b", "a\\b", ".."] {
            assert!(rename(p, "Notes/shop ui.md", bad).is_err(), "{bad:?}");
            assert!(new_item(p, Tool::Notes, bad, false).is_err(), "{bad:?}");
        }
        new_item(p, Tool::Vault, "Refs", true).unwrap();
        assert_eq!(rename(p, "Vault/Refs", "References").unwrap().path, "Vault/References");
    }

    #[test]
    fn refuses_paths_outside_the_workspace() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        create(p, &[Tool::Notes]).unwrap();
        fs::write(p.join("secret.txt"), "x").unwrap();
        let abs = p.join("secret.txt").to_string_lossy().into_owned();
        for bad in ["../secret.txt", "Notes/../../secret.txt", "Notes", "Other/a.md", "/etc/passwd", abs.as_str(), "C:/x.md", ""] {
            assert!(rename(p, bad, "x").unwrap_err().contains("outside the workspace"), "{bad:?}");
            assert!(trash(p, bad).unwrap_err().contains("outside the workspace"), "{bad:?}");
        }
        assert!(p.join("secret.txt").is_file());
    }

    #[test]
    fn refuses_hidden_parts() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        create(p, &[Tool::Vault]).unwrap();
        for bad in ["Vault/.obsidian", "Vault/.obsidian/app.json", "Vault/a/.git/x.md", "Vault/.hidden.md"] {
            assert!(resolve(p, bad).unwrap_err().contains("outside the workspace"), "{bad:?}");
        }
        assert!(resolve(p, "Vault/new/deep/a.md").is_ok());
    }

    #[test]
    fn a_path_longer_than_max_path_still_resolves() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        create(p, &[Tool::Vault]).unwrap();
        let deep = (0..12).map(|n| format!("folder-with-a-long-name-{n:02}")).collect::<Vec<_>>().join("/");
        let rel = format!("Vault/{deep}/note.md");
        let full = space(p).join(&rel);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(&full, "x").unwrap();
        assert!(full.to_string_lossy().len() > 300);
        assert_eq!(resolve(p, &rel).unwrap().1, full);
        assert!(resolve(p, &format!("Vault/{deep}/new.md")).is_ok());
    }

    #[test]
    fn a_short_name_cant_reach_a_hidden_folder() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        create(p, &[Tool::Vault]).unwrap();
        fs::write(space(p).join("Vault/.obsidian/app.json"), "{}").unwrap();
        let short = space(p).join("Vault").join("OBSIDI~1");
        if !short.join("app.json").is_file() {
            eprintln!("skipped: this volume doesn't make 8.3 short names");
            return;
        }
        for bad in ["Vault/OBSIDI~1/app.json", "Vault/OBSIDI~1/new.json", "Vault/OBSIDI~1"] {
            assert!(resolve(p, bad).unwrap_err().contains("outside the workspace"), "{bad:?}");
        }
    }

    fn link_dir(target: &Path, link: &Path) -> bool {
        #[cfg(windows)]
        {
            if std::os::windows::fs::symlink_dir(target, link).is_ok() {
                return true;
            }
            std::process::Command::new("cmd")
                .args(["/c", "mklink", "/J"])
                .arg(link)
                .arg(target)
                .output()
                .is_ok_and(|o| o.status.success())
        }
        #[cfg(not(windows))]
        {
            std::os::unix::fs::symlink(target, link).is_ok()
        }
    }

    #[test]
    fn a_link_inside_the_workspace_cant_reach_out() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("project");
        create(&p, &[Tool::Notes]).unwrap();
        let away = dir.path().join("away");
        fs::create_dir_all(&away).unwrap();
        fs::write(away.join("secret.md"), "x").unwrap();
        if !link_dir(&away, &p.join("Workspace").join("Notes").join("out")) {
            eprintln!("skipped: this machine can't create a junction or symlink");
            return;
        }
        for bad in ["Notes/out/secret.md", "Notes/out/new.md", "Notes/out"] {
            assert!(resolve(&p, bad).unwrap_err().contains("outside the workspace"), "{bad:?}");
        }
        assert!(trash(&p, "Notes/out/secret.md").is_err());
        assert!(away.join("secret.md").is_file());
        assert!(resolve(&p, "Notes/inside.md").is_ok());
    }

    #[test]
    fn changed_tools_maps_paths_and_skips_obsidian_churn() {
        let got = changed_tools(&["Workspace/Notes/a.md".into(), "Workspace/Vault/x/y.md".into(), "src/a.luau".into()]);
        assert_eq!(got, [Tool::Vault, Tool::Notes]);
        assert!(changed_tools(&["Workspace/Vault/.obsidian/workspace.json".into(), "Workspace/Kanbanx/a.md".into()]).is_empty());
        assert_eq!(changed_tools(&[]), Tool::ALL.to_vec());
    }

    #[test]
    fn disk_change_reaches_space_tools() {
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        create(&root, &[Tool::Kanban]).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let _guard = crate::watcher::watch(
            &root,
            move |change| {
                let _ = tx.send(changed_tools(&change.paths));
            },
            || {},
        )
        .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(100));
        fs::write(root.join("Workspace/Kanban/Bugs.md"), NEW_BOARD).unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            if rx.recv_timeout(left).expect("no event in 5 s").contains(&Tool::Kanban) {
                break;
            }
        }
    }
}
