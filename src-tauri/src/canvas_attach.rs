use std::fs;
use std::path::Path;

const IMAGE: [&str; 7] = ["png", "jpg", "jpeg", "gif", "webp", "bmp", "svg"];

pub fn attach(project: &Path, source: &Path) -> Result<String, String> {
    let ext = source.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if !IMAGE.contains(&ext.as_str()) {
        return Err("Only images can be copied to the canvas".into());
    }
    if !source.is_file() {
        return Err(format!("{} isn't a file", source.display()));
    }
    let stem = source.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "image".into());
    let rel = (1..1000)
        .map(|n| if n == 1 { format!("Canvas/attachments/{stem}.{ext}") } else { format!("Canvas/attachments/{stem} {n}.{ext}") })
        .find(|rel| crate::space::resolve(project, rel).is_ok_and(|(_, p)| !p.exists()))
        .ok_or_else(|| format!("{stem}.{ext} already exists"))?;
    let (_, target) = crate::space::resolve(project, &rel)?;
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::copy(source, &target).map_err(|e| e.to_string())?;
    Ok(rel)
}

#[tauri::command]
pub async fn canvas_attach(project: String, source: String) -> Result<String, String> {
    crate::chat_commands::blocking(move || attach(Path::new(&project), Path::new(&source))).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_images_under_a_free_name_and_refuses_the_rest() {
        let project = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let png = outside.path().join("shop.PNG");
        fs::write(&png, "x").unwrap();
        assert_eq!(attach(project.path(), &png).unwrap(), "Canvas/attachments/shop.png");
        assert_eq!(attach(project.path(), &png).unwrap(), "Canvas/attachments/shop 2.png");
        assert_eq!(fs::read_to_string(project.path().join("Workspace/Canvas/attachments/shop 2.png")).unwrap(), "x");
        let script = outside.path().join("a.luau");
        fs::write(&script, "x").unwrap();
        assert!(attach(project.path(), &script).is_err());
        assert!(attach(project.path(), &outside.path().join("gone.png")).is_err());
    }
}
