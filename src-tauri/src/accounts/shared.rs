use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::sync::Mutex;

static PREPARING: Mutex<()> = Mutex::new(());

const LINKED: [&str; 5] = ["plugins", "skills", "agents", "commands", "hooks"];
const COPIED: [&str; 3] = ["settings.json", "CLAUDE.md", "keybindings.json"];
const CODEX_COPIED: [&str; 2] = ["config.toml", "AGENTS.md"];

fn same_target(link: &Path, target: &Path) -> bool {
    let Ok(found) = fs::read_link(link) else { return false };
    let found = if found.is_absolute() { found } else { link.parent().unwrap_or(Path::new(".")).join(found) };
    match (dunce::canonicalize(found), dunce::canonicalize(target)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

#[cfg(windows)]
fn make_link(link: &Path, target: &Path) -> Result<(), String> {
    if link.to_string_lossy().contains('%') || target.to_string_lossy().contains('%') {
        return Err(format!("Can't link {}: the path contains a % sign", link.display()));
    }
    let out = crate::process::command("cmd", Path::new("."))
        .arg("/C")
        .arg("mklink")
        .arg("/J")
        .arg(link)
        .arg(target)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("Couldn't link {}: {e}", link.display()))?;
    if out.status.success() { Ok(()) } else { Err(format!("Couldn't link {}", link.display())) }
}

#[cfg(not(windows))]
fn make_link(link: &Path, target: &Path) -> Result<(), String> {
    std::os::unix::fs::symlink(target, link).map_err(|e| format!("Couldn't link {}: {e}", link.display()))
}

pub fn unlink(link: &Path) {
    if fs::read_link(link).is_ok() {
        let _ = fs::remove_dir(link).or_else(|_| fs::remove_file(link));
    }
}

fn link(link: &Path, target: &Path) -> Result<(), String> {
    if fs::symlink_metadata(link).is_ok() {
        if same_target(link, target) {
            return Ok(());
        }
        if fs::read_link(link).is_err() {
            return Ok(());
        }
        unlink(link);
    }
    make_link(link, target)
}

fn copy_if_changed(from: &Path, to: &Path) -> Result<(), String> {
    let Ok(bytes) = fs::read(from) else { return Ok(()) };
    if fs::read(to).is_ok_and(|current| current == bytes) {
        return Ok(());
    }
    fs::write(to, bytes).map_err(|e| format!("Couldn't copy {}: {e}", from.display()))
}

fn read_json(path: &Path) -> Option<Value> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

fn merge_servers(primary_json: &Path, into: &Path) -> Result<(), String> {
    let Some(servers) = read_json(primary_json).and_then(|v| v.get("mcpServers").cloned()) else { return Ok(()) };
    let mut doc = read_json(into).filter(Value::is_object).unwrap_or_else(|| json!({}));
    if doc.get("mcpServers") == Some(&servers) {
        return Ok(());
    }
    doc["mcpServers"] = servers;
    let text = serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?;
    fs::write(into, text).map_err(|e| format!("Couldn't write {}: {e}", into.display()))
}

pub fn prepare_claude(primary: &Path, primary_json: &Path, dir: &Path) -> Result<(), String> {
    let _one = PREPARING.lock().unwrap_or_else(|e| e.into_inner());
    fs::create_dir_all(dir).map_err(|e| format!("Couldn't create the account folder: {e}"))?;
    for name in LINKED {
        let source = primary.join(name);
        if source.is_dir() {
            link(&dir.join(name), &source)?;
        }
    }
    for name in COPIED {
        copy_if_changed(&primary.join(name), &dir.join(name))?;
    }
    merge_servers(primary_json, &dir.join(".claude.json"))
}

pub fn prepare_codex(primary: &Path, dir: &Path) -> Result<(), String> {
    let _one = PREPARING.lock().unwrap_or_else(|e| e.into_inner());
    fs::create_dir_all(dir).map_err(|e| format!("Couldn't create the account folder: {e}"))?;
    for name in CODEX_COPIED {
        copy_if_changed(&primary.join(name), &dir.join(name))?;
    }
    Ok(())
}

pub fn release_links(dir: &Path) {
    for name in LINKED {
        unlink(&dir.join(name));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture {
        _root: tempfile::TempDir,
        primary: std::path::PathBuf,
        json: std::path::PathBuf,
        dir: std::path::PathBuf,
    }

    fn fixture() -> Fixture {
        let root = tempfile::tempdir().unwrap();
        let primary = root.path().join("home").join(".claude");
        fs::create_dir_all(primary.join("plugins")).unwrap();
        fs::create_dir_all(primary.join("skills").join("one")).unwrap();
        fs::create_dir_all(primary.join("projects").join("p")).unwrap();
        fs::write(primary.join("plugins").join("a.txt"), "plugin").unwrap();
        fs::write(primary.join("skills").join("one").join("SKILL.md"), "skill").unwrap();
        fs::write(primary.join("settings.json"), r#"{"theme":"dark"}"#).unwrap();
        fs::write(primary.join("CLAUDE.md"), "rules").unwrap();
        fs::write(primary.join(".credentials.json"), "SECRET-TOKEN").unwrap();
        fs::write(primary.join("history.jsonl"), "SECRET-HISTORY").unwrap();
        fs::write(primary.join("projects").join("p").join("s.jsonl"), "SECRET-SESSION").unwrap();
        let json = root.path().join("home").join(".claude.json");
        fs::write(&json, r#"{"oauthAccount":{"emailAddress":"x@y.z"},"userID":"SECRET-ID","mcpServers":{"roblox":{"command":"rbx"}}}"#).unwrap();
        let dir = root.path().join("data").join("accounts").join("claude").join("ab12cd");
        Fixture { primary, json, dir, _root: root }
    }

    #[test]
    fn extra_account_sees_the_shared_folders_and_files() {
        let f = fixture();
        prepare_claude(&f.primary, &f.json, &f.dir).unwrap();
        assert_eq!(fs::read_to_string(f.dir.join("plugins").join("a.txt")).unwrap(), "plugin");
        assert_eq!(fs::read_to_string(f.dir.join("skills").join("one").join("SKILL.md")).unwrap(), "skill");
        assert!(!f.dir.join("agents").exists());
        assert_eq!(fs::read_to_string(f.dir.join("settings.json")).unwrap(), r#"{"theme":"dark"}"#);
        assert_eq!(fs::read_to_string(f.dir.join("CLAUDE.md")).unwrap(), "rules");
        assert!(!f.dir.join("keybindings.json").exists());
        assert!(fs::read_link(f.dir.join("plugins")).is_ok());
    }

    #[test]
    fn credential_and_sessions_never_leak() {
        let f = fixture();
        prepare_claude(&f.primary, &f.json, &f.dir).unwrap();
        assert!(!f.dir.join(".credentials.json").exists());
        assert!(!f.dir.join("history.jsonl").exists());
        assert!(!f.dir.join("projects").exists());
        let own = fs::read_to_string(f.dir.join(".claude.json")).unwrap();
        assert!(own.contains("roblox"));
        assert!(!own.contains("SECRET") && !own.contains("oauthAccount"));
        for entry in fs::read_dir(&f.dir).unwrap().flatten() {
            if entry.path().is_file() {
                assert!(!fs::read_to_string(entry.path()).unwrap().contains("SECRET"));
            }
        }
    }

    #[test]
    fn mcp_servers_merge_without_wiping_the_rest() {
        let f = fixture();
        fs::create_dir_all(&f.dir).unwrap();
        fs::write(f.dir.join(".claude.json"), r#"{"oauthAccount":{"emailAddress":"mine@y.z"},"mcpServers":{"old":{}}}"#).unwrap();
        prepare_claude(&f.primary, &f.json, &f.dir).unwrap();
        let doc: Value = serde_json::from_str(&fs::read_to_string(f.dir.join(".claude.json")).unwrap()).unwrap();
        assert_eq!(doc["oauthAccount"]["emailAddress"], "mine@y.z");
        assert_eq!(doc["mcpServers"], json!({"roblox": {"command": "rbx"}}));
    }

    #[test]
    fn running_again_changes_nothing_until_the_source_changes() {
        let f = fixture();
        prepare_claude(&f.primary, &f.json, &f.dir).unwrap();
        let stamp = fs::metadata(f.dir.join("settings.json")).unwrap().modified().unwrap();
        let json_stamp = fs::metadata(f.dir.join(".claude.json")).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
        prepare_claude(&f.primary, &f.json, &f.dir).unwrap();
        assert_eq!(fs::metadata(f.dir.join("settings.json")).unwrap().modified().unwrap(), stamp);
        assert_eq!(fs::metadata(f.dir.join(".claude.json")).unwrap().modified().unwrap(), json_stamp);
        fs::write(f.primary.join("settings.json"), r#"{"theme":"light"}"#).unwrap();
        prepare_claude(&f.primary, &f.json, &f.dir).unwrap();
        assert_eq!(fs::read_to_string(f.dir.join("settings.json")).unwrap(), r#"{"theme":"light"}"#);
    }

    #[test]
    fn a_link_to_somewhere_else_is_repointed_and_a_real_folder_is_left_alone() {
        let f = fixture();
        fs::create_dir_all(&f.dir).unwrap();
        let other = f.dir.parent().unwrap().join("other");
        fs::create_dir_all(&other).unwrap();
        make_link(&f.dir.join("plugins"), &other).unwrap();
        fs::create_dir_all(f.dir.join("skills")).unwrap();
        prepare_claude(&f.primary, &f.json, &f.dir).unwrap();
        assert_eq!(fs::read_to_string(f.dir.join("plugins").join("a.txt")).unwrap(), "plugin");
        assert!(fs::read_link(f.dir.join("skills")).is_err());
        assert!(f.dir.join("skills").is_dir());
    }

    #[test]
    fn releasing_links_keeps_the_primary_content() {
        let f = fixture();
        prepare_claude(&f.primary, &f.json, &f.dir).unwrap();
        release_links(&f.dir);
        assert!(!f.dir.join("plugins").exists());
        fs::remove_dir_all(&f.dir).unwrap();
        assert_eq!(fs::read_to_string(f.primary.join("plugins").join("a.txt")).unwrap(), "plugin");
        assert_eq!(fs::read_to_string(f.primary.join("skills").join("one").join("SKILL.md")).unwrap(), "skill");
    }

    #[test]
    fn codex_copies_only_its_two_files() {
        let root = tempfile::tempdir().unwrap();
        let primary = root.path().join(".codex");
        fs::create_dir_all(&primary).unwrap();
        fs::write(primary.join("config.toml"), "model = 'x'").unwrap();
        fs::write(primary.join("AGENTS.md"), "rules").unwrap();
        fs::write(primary.join("auth.json"), "SECRET-TOKEN").unwrap();
        let dir = root.path().join("acc");
        prepare_codex(&primary, &dir).unwrap();
        assert_eq!(fs::read_to_string(dir.join("config.toml")).unwrap(), "model = 'x'");
        assert_eq!(fs::read_to_string(dir.join("AGENTS.md")).unwrap(), "rules");
        assert!(!dir.join("auth.json").exists());
    }

    #[cfg(windows)]
    #[test]
    fn paths_with_a_percent_sign_are_refused_for_junctions() {
        let root = tempfile::tempdir().unwrap();
        let target = root.path().join("t%PATH%");
        fs::create_dir_all(&target).unwrap();
        assert!(make_link(&root.path().join("link"), &target).is_err());
        assert!(!root.path().join("link").exists());
    }

    #[test]
    fn missing_primary_is_not_an_error() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("acc");
        prepare_claude(&root.path().join("nope"), &root.path().join("nope.json"), &dir).unwrap();
        assert!(dir.is_dir() && fs::read_dir(&dir).unwrap().next().is_none());
    }
}
