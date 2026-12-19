use crate::chat_commands::blocking;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

pub const FILE: &str = ".fluw/auto.md";
const DEFAULT_RULES: &str = include_str!("../../../src/agent/auto-default.md");

pub fn read(root: &Path) -> Result<Option<String>, String> {
    match fs::read(root.join(FILE)) {
        Ok(bytes) => String::from_utf8(bytes).map(Some).map_err(|_| format!("{FILE} isn't UTF-8 text.")),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("Couldn't read {FILE}: {e}")),
    }
}

pub fn create(root: &Path) -> Result<String, String> {
    let path = root.join(FILE);
    if !path.exists() {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| format!("Couldn't create {FILE}: {e}"))?;
        }
        fs::write(&path, DEFAULT_RULES).map_err(|e| format!("Couldn't create {FILE}: {e}"))?;
    }
    Ok(FILE.into())
}

#[tauri::command]
pub async fn auto_rules(project: String) -> Result<Option<String>, String> {
    blocking(move || read(Path::new(&project))).await
}

#[tauri::command]
pub async fn auto_rules_create(project: String) -> Result<String, String> {
    blocking(move || create(Path::new(&project))).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_project_rules_or_nothing() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(read(dir.path()), Ok(None));
        fs::create_dir(dir.path().join(".fluw")).unwrap();
        fs::write(dir.path().join(FILE), "## Default\nUse: claude\n").unwrap();
        assert_eq!(read(dir.path()), Ok(Some("## Default\nUse: claude\n".to_string())));
        fs::write(dir.path().join(FILE), [0xff, 0xfe, 0x00]).unwrap();
        assert_eq!(read(dir.path()), Err(format!("{FILE} isn't UTF-8 text.")));
        fs::remove_file(dir.path().join(FILE)).unwrap();
        fs::create_dir(dir.path().join(FILE)).unwrap();
        assert!(read(dir.path()).unwrap_err().starts_with(&format!("Couldn't read {FILE}: ")));
    }

    #[test]
    fn create_writes_the_app_rules_once() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(create(dir.path()).unwrap(), FILE);
        assert_eq!(fs::read_to_string(dir.path().join(FILE)).unwrap(), DEFAULT_RULES);
        fs::write(dir.path().join(FILE), "mine").unwrap();
        create(dir.path()).unwrap();
        assert_eq!(fs::read_to_string(dir.path().join(FILE)).unwrap(), "mine");
    }
}
