use serde::Serialize;
use serde_json::{json, Map, Value};
use std::collections::HashSet;
use std::fs;
use std::path::Path;

const SERVICES: [&str; 4] = ["ServerScriptService", "ReplicatedStorage", "ReplicatedFirst", "ServerStorage"];
const STARTER_PLAYER: [&str; 2] = ["StarterPlayerScripts", "StarterCharacterScripts"];
const GITIGNORE: [&str; 10] = [
    ".yeet/",
    "build/",
    "*.rbxm",
    "*.rbxl",
    "*.rbxlx",
    "Packages/",
    "ServerPackages/",
    "DevPackages/",
    "node_modules/",
    "sourcemap.json",
];
const AUTOGENERATE: &str = "luau-lsp.sourcemap.autogenerate";
const PROJECT_FILES: [&str; 2] = ["default.project.json", "sourcemap.json"];

#[derive(Serialize, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub created: Vec<String>,
    pub skipped: Vec<String>,
    pub conflicts: Vec<String>,
}

fn mount(name: &str, path: String) -> Value {
    json!({ "$className": name, "$path": path })
}

fn template() -> (Value, Vec<String>) {
    let mut tree = Map::new();
    tree.insert("$className".into(), "DataModel".into());
    let mut dirs = Vec::new();
    for service in SERVICES {
        tree.insert(service.into(), mount(service, format!("src/{service}")));
        dirs.push(format!("src/{service}"));
    }
    let mut player = Map::new();
    player.insert("$className".into(), "StarterPlayer".into());
    for child in STARTER_PLAYER {
        player.insert(child.into(), mount(child, format!("src/StarterPlayer/{child}")));
        dirs.push(format!("src/StarterPlayer/{child}"));
    }
    tree.insert("StarterPlayer".into(), Value::Object(player));
    (Value::Object(tree), dirs)
}

fn sourcemap_children(node: &Value, depth: usize) -> Vec<Value> {
    let Some(map) = node.as_object() else { return Vec::new() };
    let mut children: Vec<(&String, Value)> = map
        .iter()
        .filter(|(key, value)| !key.starts_with('$') && value.is_object())
        .map(|(key, value)| {
            let class = value["$className"]
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| if depth == 0 { key.clone() } else { "Folder".into() });
            let child = json!({
                "children": sourcemap_children(value, depth + 1),
                "className": class,
                "filePaths": [],
                "name": key,
            });
            (key, child)
        })
        .collect();
    children.sort_by(|a, b| a.0.cmp(b.0));
    children.into_iter().map(|(_, child)| child).collect()
}

fn sourcemap(name: &str, tree: &Value) -> Value {
    json!({
        "children": sourcemap_children(tree, 0),
        "className": "DataModel",
        "filePaths": [],
        "generatedBy": "yeet",
        "name": name,
    })
}

fn merged_gitignore(existing: Option<&str>) -> Option<String> {
    let Some(text) = existing else {
        return Some(GITIGNORE.join("\n") + "\n");
    };
    let have: HashSet<&str> = text.lines().map(str::trim).collect();
    let missing: Vec<&str> = GITIGNORE.iter().copied().filter(|line| !have.contains(line)).collect();
    if missing.is_empty() {
        return None;
    }
    let sep = if text.is_empty() || text.ends_with('\n') { "" } else { "\n" };
    Some(format!("{text}{sep}{}\n", missing.join("\n")))
}

fn merged_vscode(existing: Option<&str>) -> Option<String> {
    let mut settings = match existing {
        None => Map::new(),
        Some(text) => match serde_json::from_str::<Value>(text) {
            Ok(Value::Object(map)) => map,
            _ => return None,
        },
    };
    if settings.contains_key(AUTOGENERATE) {
        return None;
    }
    settings.insert(AUTOGENERATE.into(), Value::Bool(false));
    pretty(&Value::Object(settings)).ok()
}

pub fn conflicts(root: &Path) -> Vec<String> {
    PROJECT_FILES.iter().filter(|f| root.join(f).exists()).map(|f| f.to_string()).collect()
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    fs::write(path, text).map_err(|e| format!("Couldn't write {}: {e}", path.display()))
}

fn backup(path: &Path, next: &str) -> Result<(), String> {
    if fs::read(path).is_ok_and(|now| now == next.as_bytes()) {
        return Ok(());
    }
    let named = |suffix: String| {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        std::path::PathBuf::from(name)
    };
    let bak = std::iter::once(named(".bak".into())).chain((1..).map(|n| named(format!(".bak.{n}")))).find(|p| !p.exists()).unwrap_or_default();
    fs::copy(path, &bak).map(|_| ()).map_err(|e| format!("Couldn't copy {} to {}: {e}", path.display(), bak.display()))
}

fn read_optional(path: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("Couldn't read {}: {e}", path.display())),
    }
}

fn pretty(value: &Value) -> Result<String, String> {
    serde_json::to_string_pretty(value).map(|text| text + "\n").map_err(|e| e.to_string())
}

pub fn create(root: &Path, name: &str, overwrite: bool) -> Result<Outcome, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Give the project a name.".into());
    }
    let clashes = conflicts(root);
    if !clashes.is_empty() && !overwrite {
        return Ok(Outcome { conflicts: clashes, ..Outcome::default() });
    }
    let (tree, dirs) = template();
    let project = pretty(&json!({ "name": name, "tree": tree }))?;
    let map = pretty(&sourcemap(name, &tree))?;
    for file in &clashes {
        backup(&root.join(file), if file == "sourcemap.json" { &map } else { &project })?;
    }
    let mut out = Outcome::default();
    write(&root.join("default.project.json"), &project)?;
    out.created.push("default.project.json".into());
    for dir in dirs {
        if !root.join(&dir).is_dir() {
            fs::create_dir_all(root.join(&dir)).map_err(|e| format!("Couldn't create {dir}: {e}"))?;
            out.created.push(dir);
        }
    }
    write(&root.join("sourcemap.json"), &map)?;
    out.created.push("sourcemap.json".into());
    let gitignore = root.join(".gitignore");
    match merged_gitignore(read_optional(&gitignore)?.as_deref()) {
        Some(text) => {
            write(&gitignore, &text)?;
            out.created.push(".gitignore".into());
        }
        None => out.skipped.push(".gitignore".into()),
    }
    let settings = root.join(".vscode").join("settings.json");
    let current = read_optional(&settings)?;
    match merged_vscode(current.as_deref()) {
        Some(text) => {
            if current.is_some() {
                backup(&settings, &text)?;
            }
            fs::create_dir_all(root.join(".vscode")).map_err(|e| format!("Couldn't create .vscode: {e}"))?;
            write(&settings, &text)?;
            out.created.push(".vscode/settings.json".into());
        }
        None => out.skipped.push(".vscode/settings.json".into()),
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_json(path: &Path) -> Value {
        serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
    }

    #[test]
    fn creates_the_project_in_an_empty_folder() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let out = create(root, " My Game ", false).unwrap();
        assert!(out.conflicts.is_empty() && out.skipped.is_empty());
        let project = read_json(&root.join("default.project.json"));
        assert_eq!(project["name"], "My Game");
        assert_eq!(project["tree"]["$className"], "DataModel");
        assert_eq!(project["tree"]["ReplicatedStorage"], json!({"$className": "ReplicatedStorage", "$path": "src/ReplicatedStorage"}));
        assert_eq!(
            project["tree"]["StarterPlayer"]["StarterCharacterScripts"]["$path"],
            "src/StarterPlayer/StarterCharacterScripts"
        );
        for dir in ["ServerScriptService", "ReplicatedStorage", "ReplicatedFirst", "ServerStorage", "StarterPlayer/StarterPlayerScripts", "StarterPlayer/StarterCharacterScripts"] {
            assert!(root.join("src").join(dir).is_dir(), "{dir}");
        }
        let map = read_json(&root.join("sourcemap.json"));
        assert_eq!(map["generatedBy"], "yeet");
        assert_eq!(map["name"], "My Game");
        let names: Vec<&str> = map["children"].as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["ReplicatedFirst", "ReplicatedStorage", "ServerScriptService", "ServerStorage", "StarterPlayer"]);
        assert_eq!(fs::read_to_string(root.join(".gitignore")).unwrap(), GITIGNORE.join("\n") + "\n");
        assert_eq!(read_json(&root.join(".vscode/settings.json")), json!({AUTOGENERATE: false}));
        assert!(out.created.contains(&"default.project.json".to_string()));
        assert!(out.created.contains(&"src/ServerStorage".to_string()));
    }

    #[test]
    fn existing_files_come_back_as_conflicts_and_nothing_changes() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("sourcemap.json"), "old").unwrap();
        let out = create(root, "Game", false).unwrap();
        assert_eq!(out, Outcome { conflicts: vec!["sourcemap.json".into()], ..Outcome::default() });
        assert_eq!(fs::read_to_string(root.join("sourcemap.json")).unwrap(), "old");
        assert!(!root.join("default.project.json").exists());
        assert!(!root.join("src").exists());
        assert!(!root.join(".gitignore").exists());
    }

    #[test]
    fn overwrite_backs_up_both_files_first() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("default.project.json"), "old project").unwrap();
        fs::write(root.join("sourcemap.json"), "old map").unwrap();
        fs::create_dir(root.join(".vscode")).unwrap();
        fs::write(root.join(".vscode/settings.json"), r#"{"a": 1}"#).unwrap();
        let out = create(root, "Game", true).unwrap();
        assert!(out.conflicts.is_empty());
        assert_eq!(fs::read_to_string(root.join("default.project.json.bak")).unwrap(), "old project");
        assert_eq!(fs::read_to_string(root.join("sourcemap.json.bak")).unwrap(), "old map");
        assert_eq!(fs::read_to_string(root.join(".vscode/settings.json.bak")).unwrap(), r#"{"a": 1}"#);
        assert_eq!(read_json(&root.join("default.project.json"))["name"], "Game");
    }

    #[test]
    fn gitignore_never_duplicates_a_line() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join(".gitignore"), "target/\nnode_modules/").unwrap();
        create(root, "Game", false).unwrap();
        let text = fs::read_to_string(root.join(".gitignore")).unwrap();
        assert!(text.starts_with("target/\nnode_modules/\n.yeet/\n"));
        for line in GITIGNORE {
            assert_eq!(text.lines().filter(|l| *l == line).count(), 1, "{line}");
        }
        let out = create(root, "Game", true).unwrap();
        assert_eq!(fs::read_to_string(root.join(".gitignore")).unwrap(), text);
        assert!(out.skipped.contains(&".gitignore".to_string()));
    }

    #[test]
    fn vscode_settings_keep_key_order_and_skip_commented_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join(".vscode")).unwrap();
        let file = root.join(".vscode/settings.json");
        fs::write(&file, r#"{"z": 1, "a": {"y": 2, "b": 3}, "m": 4}"#).unwrap();
        create(root, "Game", false).unwrap();
        let keys: Vec<String> = read_json(&file).as_object().unwrap().keys().cloned().collect();
        assert_eq!(keys, ["z", "a", "m", AUTOGENERATE]);
        let inner: Vec<String> = read_json(&file)["a"].as_object().unwrap().keys().cloned().collect();
        assert_eq!(inner, ["y", "b"]);

        let commented = "{ // keep me\n  \"a\": 1\n}";
        fs::write(&file, commented).unwrap();
        let out = create(root, "Game", true).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), commented);
        assert!(out.skipped.contains(&".vscode/settings.json".to_string()));
        assert_eq!(fs::read_to_string(root.join(".vscode/settings.json.bak")).unwrap(), r#"{"z": 1, "a": {"y": 2, "b": 3}, "m": 4}"#);
    }

    #[test]
    fn a_name_is_required() {
        let dir = tempfile::tempdir().unwrap();
        assert!(create(dir.path(), "   ", false).is_err());
        assert!(!dir.path().join("default.project.json").exists());
    }

    const CUSTOM: &str = r#"{"name":"Mine","tree":{"$className":"DataModel","ServerScriptService":{"$path":"game/server"}}}"#;

    #[test]
    fn edge_overwrite_leaves_scripts_alone_and_backs_up_a_custom_tree() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("default.project.json"), CUSTOM).unwrap();
        fs::create_dir_all(root.join("game/server")).unwrap();
        fs::write(root.join("game/server/Main.server.luau"), "print(1)").unwrap();
        fs::create_dir_all(root.join("src/ServerScriptService")).unwrap();
        fs::write(root.join("src/ServerScriptService/A.server.luau"), "print(2)").unwrap();
        let out = create(root, "Game", true).unwrap();
        assert_eq!(fs::read_to_string(root.join("game/server/Main.server.luau")).unwrap(), "print(1)");
        assert_eq!(fs::read_to_string(root.join("src/ServerScriptService/A.server.luau")).unwrap(), "print(2)");
        assert_eq!(fs::read_to_string(root.join("default.project.json.bak")).unwrap(), CUSTOM);
        assert!(!out.created.contains(&"src/ServerScriptService".to_string()));
        assert!(read_json(&root.join("default.project.json"))["tree"]["ServerScriptService"]["$path"] == "src/ServerScriptService");
    }

    #[test]
    fn edge_a_second_overwrite_keeps_the_first_backup() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("default.project.json"), CUSTOM).unwrap();
        create(root, "Game", true).unwrap();
        create(root, "Game 2", true).unwrap();
        let kept = fs::read_dir(root).unwrap().flatten().filter(|e| e.path().is_file()).any(|e| fs::read_to_string(e.path()).is_ok_and(|t| t == CUSTOM));
        assert!(kept, "the user's default.project.json is gone");
        assert_eq!(fs::read_to_string(root.join("default.project.json.bak")).unwrap(), CUSTOM);
        assert!(root.join("default.project.json.bak.1").is_file());
        let rules = crate::watcher::ignore_rules(root);
        for bak in ["default.project.json.bak", "default.project.json.bak.1", "sourcemap.json.bak"] {
            assert!(!rules.matched(root.join(bak), false).is_ignore(), "{bak} is hidden from git");
        }
    }

    #[test]
    fn an_overwrite_that_changes_nothing_makes_no_backup() {
        let dir = tempfile::tempdir().unwrap();
        create(dir.path(), "Game", false).unwrap();
        create(dir.path(), "Game", true).unwrap();
        let baks: Vec<String> = fs::read_dir(dir.path()).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.contains(".bak")).collect();
        assert!(baks.is_empty(), "{baks:?}");
    }

    #[test]
    fn an_unreadable_gitignore_stops_the_run() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join(".gitignore")).unwrap();
        assert!(create(dir.path(), "Game", false).is_err());
        assert!(dir.path().join(".gitignore").is_dir());
    }
}
