use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;

pub const ANSWERED: &str = "This review was already answered";
const IMAGES: [&str; 6] = ["png", "jpg", "jpeg", "bmp", "gif", "webp"];
const MODELS: [&str; 3] = ["glb", "fbx", "obj"];
const MAX_IMAGES: usize = 8;
const MAX_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub paths: Vec<String>,
}

fn file(root: &Path, raw: &str, exts: &[&str]) -> Result<String, String> {
    let path = root.join(raw.trim());
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if !exts.contains(&ext.as_str()) {
        return Err(format!("{raw} isn't a .{} file", exts.join(", .")));
    }
    if !path.is_file() {
        return Err(format!("{raw} isn't a file"));
    }
    Ok(path.to_string_lossy().into_owned())
}

pub fn offer(root: &Path, tool: &str, args: &Value) -> Result<(Value, Offer), String> {
    let title = super::required(args, "title")?;
    if tool == "present_model" {
        let path = file(root, super::required(args, "path")?, &MODELS)?;
        return Ok((json!({"title": title, "path": path}), Offer { paths: vec![path] }));
    }
    let wrong = || format!("paths needs 1 to {MAX_IMAGES} image paths");
    let raw = args["paths"].as_array().filter(|a| (1..=MAX_IMAGES).contains(&a.len())).ok_or_else(wrong)?;
    let paths = raw.iter().map(|p| p.as_str().ok_or_else(wrong).and_then(|p| file(root, p, &IMAGES))).collect::<Result<Vec<_>, _>>()?;
    let mut input = json!({"title": title, "paths": paths});
    if let Some(note) = args["note"].as_str().map(str::trim).filter(|n| !n.is_empty()) {
        input["note"] = note.into();
    }
    Ok((input, Offer { paths }))
}

pub fn reply(project: &str, chat: &str, request_id: &str, action: &str, picked: Option<&str>, note: Option<&str>) -> Result<Value, String> {
    let offer = super::offered(project, chat, request_id).ok_or(ANSWERED)?;
    let reply = match action {
        "again" => match note.map(str::trim).filter(|n| !n.is_empty()) {
            Some(note) => json!({"action": "again", "note": note}),
            None => json!({"action": "again"}),
        },
        "keep" => json!({"action": "keep", "picked": picked.filter(|p| offer.paths.iter().any(|o| o == p)).ok_or("Pick one of the options")?}),
        _ => return Err(format!("Unknown action {action}")),
    };
    if super::pick(request_id, reply.clone()) { Ok(reply) } else { Err(ANSWERED.into()) }
}

pub fn presented(transcript: &[Value], request_id: &str, path: &str) -> bool {
    request_id.starts_with(super::ASK_PREFIX)
        && transcript.iter().any(|l| {
        let input = &l["request"]["input"];
        l["type"] == "control_request"
            && l["request_id"] == request_id
            && l.pointer("/request/tool_name").and_then(Value::as_str).is_some_and(|t| t.starts_with("mcp__fluw__present_"))
            && (input["path"] == path || input["paths"].as_array().is_some_and(|a| a.iter().any(|p| p == path)))
    })
}

fn read(path: &str) -> Result<String, String> {
    if std::fs::metadata(path).map_err(|e| e.to_string())?.len() > MAX_BYTES {
        return Err("File is too large to open".into());
    }
    Ok(STANDARD.encode(std::fs::read(path).map_err(|e| e.to_string())?))
}

#[tauri::command]
pub async fn present_file(chats: tauri::State<'_, Arc<crate::chats::Chats>>, project: String, id: String, request_id: String, path: String) -> Result<String, String> {
    let chats = chats.inner().clone();
    crate::chat_commands::blocking(move || {
        let open = super::offered(&project, &id, &request_id).is_some_and(|o| o.paths.contains(&path));
        if !open && !presented(&chats.lines_with(&project, &id, &request_id), &request_id, &path) {
            return Err("This file wasn't shown in this chat".into());
        }
        read(&path)
    })
    .await
}

#[tauri::command]
pub async fn present_reply(project: String, id: String, request_id: String, action: String, picked: Option<String>, note: Option<String>) -> Result<Value, String> {
    crate::chat_commands::blocking(move || reply(&project, &id, &request_id, &action, picked.as_deref(), note.as_deref())).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offers_only_real_images_and_models() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["a.png", "b.JPG", "c.txt", "s.glb"] {
            std::fs::write(dir.path().join(name), "x").unwrap();
        }
        let elsewhere = tempfile::tempdir().unwrap();
        let far = elsewhere.path().join("far.png");
        std::fs::write(&far, "x").unwrap();
        let far = far.to_string_lossy().into_owned();
        let (input, offer) = offer(dir.path(), "present_images", &json!({"title": "Icon", "paths": ["a.png", far, "b.JPG"], "note": " transparent "})).unwrap();
        let a = dir.path().join("a.png").to_string_lossy().into_owned();
        assert_eq!(offer, Offer { paths: vec![a.clone(), far.clone(), dir.path().join("b.JPG").to_string_lossy().into_owned()] });
        assert_eq!(input["note"], "transparent");
        assert_eq!(input["paths"][1], far);
        let no_note = super::offer(dir.path(), "present_images", &json!({"title": "Icon", "paths": [a]})).unwrap().0;
        assert!(no_note.get("note").is_none());
        let err = |tool: &str, args: Value| super::offer(dir.path(), tool, &args).unwrap_err();
        assert_eq!(err("present_images", json!({"paths": ["a.png"]})), "title is missing");
        assert_eq!(err("present_images", json!({"title": "x", "paths": []})), "paths needs 1 to 8 image paths");
        assert_eq!(err("present_images", json!({"title": "x", "paths": vec!["a.png"; 9]})), "paths needs 1 to 8 image paths");
        assert_eq!(err("present_images", json!({"title": "x", "paths": [3]})), "paths needs 1 to 8 image paths");
        assert_eq!(err("present_images", json!({"title": "x", "paths": ["c.txt"]})), "c.txt isn't a .png, .jpg, .jpeg, .bmp, .gif, .webp file");
        assert_eq!(err("present_images", json!({"title": "x", "paths": ["gone.png"]})), "gone.png isn't a file");
        assert_eq!(err("present_model", json!({"title": "x", "path": "a.png"})), "a.png isn't a .glb, .fbx, .obj file");
        let (input, offer) = super::offer(dir.path(), "present_model", &json!({"title": "Chest", "path": "s.glb"})).unwrap();
        assert_eq!(offer.paths.len(), 1);
        assert_eq!(input, json!({"title": "Chest", "path": dir.path().join("s.glb").to_string_lossy()}));
    }

    #[test]
    fn only_presented_paths_are_read() {
        let lines = [
            json!({"type": "control_request", "request_id": "fluw-tool-1", "request": {"tool_name": "mcp__fluw__present_images", "input": {"paths": ["D:/a.png", "D:/b.png"]}}}),
            json!({"type": "control_request", "request_id": "fluw-tool-2", "request": {"tool_name": "mcp__fluw__present_model", "input": {"path": "D:/m.glb"}}}),
            json!({"type": "control_request", "request_id": "fluw-tool-3", "request": {"tool_name": "Write", "input": {"path": "D:/secret.txt"}}}),
            json!({"type": "control_request", "request_id": "cli-4", "request": {"tool_name": "mcp__fluw__present_images", "input": {"paths": ["D:/x.png"]}}}),
        ];
        assert!(!presented(&lines, "cli-4", "D:/x.png"));
        assert!(presented(&lines, "fluw-tool-1", "D:/b.png"));
        assert!(presented(&lines, "fluw-tool-2", "D:/m.glb"));
        assert!(!presented(&lines, "fluw-tool-2", "D:/a.png"));
        assert!(!presented(&lines, "fluw-tool-1", "D:/c.png"));
        assert!(!presented(&lines, "fluw-tool-3", "D:/secret.txt"));
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.png");
        std::fs::write(&file, [1, 2, 3]).unwrap();
        assert_eq!(read(&file.to_string_lossy()), Ok("AQID".into()));
    }
}
