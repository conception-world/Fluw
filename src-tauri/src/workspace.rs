use crate::git::safe_rel;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ignore::WalkBuilder;
use serde::Serialize;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub(crate) const MAX_TEXT: u64 = 5 * 1024 * 1024;
const MAX_BYTES: u64 = 64 * 1024 * 1024;
// AVISO: yeet-daemon pins *.fluw-tmp as ignored (tests/edge_fluw.rs); change both together.
pub const TEMP_SUFFIX: &str = ".fluw-tmp";
const SNIFF: usize = 8 * 1024;

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub name: String,
    pub path: String,
    pub dir: bool,
}

static EXTERNAL: std::sync::OnceLock<Vec<PathBuf>> = std::sync::OnceLock::new();

pub fn allow_external(paths: Vec<PathBuf>) {
    let _ = EXTERNAL.set(paths);
}

fn resolve(dir: &Path, rel: &str) -> Result<PathBuf, String> {
    if let Some(path) = EXTERNAL.get().and_then(|list| list.iter().find(|p| p.as_path() == Path::new(rel))) {
        return Ok(path.clone());
    }
    safe_rel(dir, rel)
}

fn join_rel(parent: &str, name: &str) -> String {
    if parent.is_empty() { name.to_string() } else { format!("{parent}/{name}") }
}

pub fn list_dir(dir: &Path, rel: &str) -> Result<Vec<Entry>, String> {
    let target = if rel.is_empty() { dir.to_path_buf() } else { resolve(dir, rel)? };
    let walk = WalkBuilder::new(&target).max_depth(Some(1)).hidden(false).require_git(false).build();
    let mut out: Vec<Entry> = Vec::new();
    for entry in walk.flatten() {
        if entry.depth() == 0 {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == ".git" {
            continue;
        }
        let dir = entry.file_type().is_some_and(|t| t.is_dir());
        out.push(Entry { path: join_rel(rel, &name), name, dir });
    }
    out.sort_by(|a, b| b.dir.cmp(&a.dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    Ok(out)
}

pub fn read_text(dir: &Path, rel: &str) -> Result<String, String> {
    let path = resolve(dir, rel)?;
    let size = fs::metadata(&path).map_err(|e| e.to_string())?.len();
    if size > MAX_TEXT {
        return Err("File is too large to open".into());
    }
    let mut file = fs::File::open(&path).map_err(|e| e.to_string())?;
    let mut head = vec![0u8; SNIFF.min(size as usize)];
    file.read_exact(&mut head).map_err(|e| e.to_string())?;
    if head.contains(&0) {
        return Err("Binary file".into());
    }
    let mut bytes = head;
    file.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    String::from_utf8(bytes).map_err(|_| "Binary file".to_string())
}

pub fn write_text(dir: &Path, rel: &str, text: &str) -> Result<(), String> {
    write_atomic(&resolve(dir, rel)?, text.as_bytes())
}

pub fn write_bytes(dir: &Path, rel: &str, base64: &str) -> Result<(), String> {
    let bytes = STANDARD.decode(base64).map_err(|e| e.to_string())?;
    let path = resolve(dir, rel)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    write_atomic(&path, &bytes)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let temp = path.with_file_name(format!(".{name}{TEMP_SUFFIX}"));
    let result = fs::File::create(&temp)
        .and_then(|mut f| f.write_all(bytes).and_then(|_| f.sync_all()))
        .and_then(|_| fs::rename(&temp, path));
    if let Err(e) = result {
        let _ = fs::remove_file(&temp);
        return Err(crate::files::io_message(&e));
    }
    Ok(())
}

pub fn read_bytes(dir: &Path, rel: &str) -> Result<String, String> {
    let path = resolve(dir, rel)?;
    if fs::metadata(&path).map_err(|e| e.to_string())?.len() > MAX_BYTES {
        return Err("File is too large to open".into());
    }
    Ok(STANDARD.encode(fs::read(&path).map_err(|e| e.to_string())?))
}

pub fn create_file(dir: &Path, rel: &str) -> Result<(), String> {
    let path = resolve(dir, rel)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::OpenOptions::new().write(true).create_new(true).open(&path).map(|_| ()).map_err(|e| {
        if e.kind() == std::io::ErrorKind::AlreadyExists { format!("{rel} already exists") } else { e.to_string() }
    })
}

pub fn create_dir(dir: &Path, rel: &str) -> Result<(), String> {
    let path = resolve(dir, rel)?;
    if path.exists() {
        return Err(format!("{rel} already exists"));
    }
    fs::create_dir_all(&path).map_err(|e| e.to_string())
}

pub fn rename(dir: &Path, from: &str, to: &str) -> Result<(), String> {
    let source = resolve(dir, from)?;
    let target = resolve(dir, to)?;
    if !source.exists() {
        return Err(format!("{from} doesn't exist"));
    }
    if target.exists() && !from.eq_ignore_ascii_case(to) {
        return Err(format!("{to} already exists"));
    }
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::rename(&source, &target).map_err(|e| e.to_string())
}

pub fn trash(dir: &Path, rel: &str) -> Result<(), String> {
    trash::delete(resolve(dir, rel)?).map_err(|e| e.to_string())
}

pub fn reveal(dir: &Path, rel: &str) -> Result<(), String> {
    let path = resolve(dir, rel)?;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let shown = path.to_string_lossy().replace('/', "\\");
        std::process::Command::new("explorer")
            .current_dir(dir)
            .raw_arg(format!("/select,\"{shown}\""))
            .creation_flags(0x0800_0000)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Err("Reveal is only available on Windows".into())
    }
}

pub fn rel_of(root: &Path, path: &Path) -> Option<String> {
    let rel = dunce::simplified(path).strip_prefix(dunce::simplified(root)).ok()?;
    let parts: Vec<_> = rel.components().map(|c| c.as_os_str().to_string_lossy()).collect();
    (!parts.is_empty()).then(|| parts.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(root: &Path, rel: &str, text: &str) {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    #[test]
    fn list_respects_gitignore_hides_git_and_sorts_folders_first() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        touch(root, "b.txt", "x");
        touch(root, "A.txt", "x");
        touch(root, "src/a.luau", "x");
        touch(root, "build/out.bin", "x");
        touch(root, ".git/HEAD", "x");
        fs::write(root.join(".gitignore"), "build/\n").unwrap();
        let names: Vec<_> = list_dir(root, "").unwrap().into_iter().map(|e| (e.name, e.dir)).collect();
        assert_eq!(
            names,
            [("src".to_string(), true), (".gitignore".into(), false), ("A.txt".into(), false), ("b.txt".into(), false)]
        );
        let nested = list_dir(root, "src").unwrap();
        assert_eq!(nested[0].path, "src/a.luau");
    }

    #[test]
    fn read_refuses_binary_and_large_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("a.bin"), [1u8, 0, 2]).unwrap();
        fs::write(root.join("big.txt"), vec![b'a'; MAX_TEXT as usize + 1]).unwrap();
        touch(root, "ok.txt", "oi");
        assert_eq!(read_text(root, "a.bin").unwrap_err(), "Binary file");
        assert_eq!(read_text(root, "big.txt").unwrap_err(), "File is too large to open");
        assert_eq!(read_text(root, "ok.txt").unwrap(), "oi");
        assert_eq!(read_bytes(root, "ok.txt").unwrap(), STANDARD.encode("oi"));
    }

    #[test]
    fn write_replaces_atomically_without_leftovers() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        touch(root, "a.txt", "velho");
        write_text(root, "a.txt", "novo").unwrap();
        assert_eq!(fs::read_to_string(root.join("a.txt")).unwrap(), "novo");
        assert_eq!(fs::read_dir(root).unwrap().count(), 1);
    }

    #[test]
    fn write_bytes_decodes_into_new_folders_and_stays_inside() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write_bytes(root, "Workspace/Notes/attachments/a-1.png", &STANDARD.encode([137u8, 80, 0, 255])).unwrap();
        assert_eq!(fs::read(root.join("Workspace/Notes/attachments/a-1.png")).unwrap(), vec![137u8, 80, 0, 255]);
        assert_eq!(fs::read_dir(root.join("Workspace/Notes/attachments")).unwrap().count(), 1);
        assert!(write_bytes(root, "../fora.png", "AA==").is_err());
        assert!(write_bytes(root, "x.png", "not base64").is_err());
    }

    #[test]
    fn create_and_rename_refuse_existing_targets() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        create_file(root, "a.txt").unwrap();
        create_file(root, "d/b.txt").unwrap();
        assert!(create_file(root, "a.txt").is_err());
        create_dir(root, "pasta").unwrap();
        assert!(create_dir(root, "pasta").is_err());
        assert!(rename(root, "a.txt", "d/b.txt").is_err());
        assert!(rename(root, "nada.txt", "novo/x.txt").is_err());
        assert!(!root.join("novo").exists());
        rename(root, "a.txt", "c.txt").unwrap();
        assert!(root.join("c.txt").is_file() && !root.join("a.txt").exists());
    }

    #[test]
    fn every_command_refuses_escapes() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        touch(root, "ok.txt", "x");
        let absolute = root.join("ok.txt").to_string_lossy().into_owned();
        for bad in ["../x", "a/../../x", absolute.as_str(), "C:/x"] {
            assert!(list_dir(root, bad).is_err(), "{bad}");
            assert!(read_text(root, bad).is_err(), "{bad}");
            assert!(write_text(root, bad, "x").is_err(), "{bad}");
            assert!(read_bytes(root, bad).is_err(), "{bad}");
            assert!(create_file(root, bad).is_err(), "{bad}");
            assert!(create_dir(root, bad).is_err(), "{bad}");
            assert!(rename(root, bad, "z").is_err(), "{bad}");
            assert!(rename(root, "ok.txt", bad).is_err(), "{bad}");
            assert!(trash(root, bad).is_err(), "{bad}");
            assert!(reveal(root, bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn rel_of_maps_inside_paths_only() {
        let root = PathBuf::from("/proj");
        assert_eq!(rel_of(&root, &root.join("a/b.txt")).as_deref(), Some("a/b.txt"));
        assert_eq!(rel_of(&root, &root), None);
        assert_eq!(rel_of(&root, Path::new("/outro/x")), None);
    }
}
