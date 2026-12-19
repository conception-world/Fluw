use crate::formats::{self, board, canvas};
use crate::space::{self, Tool};
use serde_json::Value;
use std::path::{Path, PathBuf};

const MAX_NOTE: usize = 200_000;
const MAX_CARD: usize = 2_000;
const NO_SPACE: &str = "This project has no Workspace yet. The author creates it in the Workspace tab.";

fn text<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    args[key].as_str().map(str::trim).filter(|s| !s.is_empty()).ok_or_else(|| format!("{key} is missing"))
}

fn rel(path: &str) -> String {
    let path = path.trim().replace('\\', "/");
    path.strip_prefix("Workspace/").unwrap_or(&path).to_string()
}

pub(super) fn target(project: &Path, path: &str, tools: &[Tool], ext: &str) -> Result<(String, PathBuf), String> {
    let rel = rel(path);
    let (tool, file) = space::resolve(project, &rel)?;
    let ok_ext = file.extension().is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case(ext));
    if !tools.contains(&tool) || !ok_ext {
        let folders: Vec<&str> = tools.iter().map(|t| t.folder()).collect();
        return Err(format!("{rel} isn't a .{ext} file in {}", folders.join(" or ")));
    }
    if !space::space(project).join(tool.folder()).is_dir() {
        return Err(format!("{} is off in this Workspace. The author turns it on in the Workspace tab.", tool.folder()));
    }
    Ok((rel, file))
}

pub fn serialized<T>(project: &Path, args: &Value, work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    match args["path"].as_str().and_then(|p| space::resolve(project, &rel(p)).ok()) {
        Some((_, file)) => formats::locked(&file, work),
        None => work(),
    }
}

fn stem(path: &str) -> String {
    Path::new(path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

fn label(text: &str) -> String {
    let first = text.lines().next().unwrap_or_default().trim();
    if first.chars().count() > 60 { format!("{}…", first.chars().take(59).collect::<String>()) } else { first.to_string() }
}

fn project_str(project: &Path) -> String {
    project.to_string_lossy().into_owned()
}

pub fn list(project: &Path, args: &Value) -> Result<String, String> {
    if !space::space(project).is_dir() {
        return Err(NO_SPACE.into());
    }
    let only: Option<Tool> = args.get("tool").filter(|v| !v.is_null()).map(|v| serde_json::from_value(v.clone()).map_err(|_| "tool is vault, notes, kanban or canvas".to_string())).transpose()?;
    let mut out = Vec::new();
    for tool in Tool::ALL.into_iter().filter(|t| only.is_none_or(|o| o == *t)) {
        if !space::space(project).join(tool.folder()).is_dir() {
            out.push(format!("{}/ (off)", tool.folder()));
            continue;
        }
        out.push(format!("{}/", tool.folder()));
        for item in space::list(project, tool)? {
            out.push(format!("  {}{}", item.path, if item.dir { "/" } else { "" }));
        }
    }
    Ok(out.join("\n"))
}

pub fn note_read(project: &Path, args: &Value) -> Result<String, String> {
    let (rel, file) = target(project, text(args, "path")?, &[Tool::Vault, Tool::Notes], "md")?;
    std::fs::read_to_string(&file).map_err(|_| format!("{rel} doesn't exist"))
}

pub fn note_write(project: &Path, args: &Value) -> Result<String, String> {
    let (rel, file) = target(project, text(args, "path")?, &[Tool::Vault, Tool::Notes], "md")?;
    let body = args["text"].as_str().ok_or("text is missing")?;
    if body.chars().count() > MAX_NOTE {
        return Err(format!("The note is longer than {MAX_NOTE} characters"));
    }
    let existed = file.is_file();
    crate::agent::runtime::write_atomic(&file, body.as_bytes()).map_err(|e| crate::files::io_message(&e))?;
    let folder = rel.split('/').next().unwrap_or_default();
    Ok(format!("{} note \"{}\" in {folder}", if existed { "Updated" } else { "Created" }, stem(&rel)))
}

fn read_board(project: &Path, args: &Value) -> Result<(String, board::Board), String> {
    let (rel, file) = target(project, text(args, "path")?, &[Tool::Kanban], "md")?;
    if !file.is_file() {
        return Err(format!("{rel} doesn't exist"));
    }
    let parsed = formats::read_board(&project_str(project), &rel)?;
    Ok((rel, parsed))
}

fn write_board(project: &Path, rel: &str, value: board::Board) -> Result<(), String> {
    formats::write_board(&project_str(project), rel, value).map(|_| ())
}

fn find_card<'a>(value: &'a board::Board, id: &str) -> Result<&'a board::Card, String> {
    value.columns.iter().flat_map(|c| &c.cards).find(|c| c.id == id.trim_start_matches('^')).ok_or_else(|| format!("No card with id \"{id}\""))
}

pub fn board_read(project: &Path, args: &Value) -> Result<String, String> {
    let (rel, value) = read_board(project, args)?;
    let mut out = vec![format!("# {}", stem(&rel))];
    for column in &value.columns {
        out.push(format!("\n## {}", column.title));
        for card in &column.cards {
            let mut line = format!("- [{}] {} ^{}", if card.done { "x" } else { " " }, card.text.replace('\n', "\n    "), card.id);
            if card.by_agent {
                line.push_str(" (added by an agent)");
            }
            out.push(line);
        }
    }
    Ok(out.join("\n"))
}

pub fn board_add_card(project: &Path, chat: &str, args: &Value) -> Result<String, String> {
    let (rel, value) = read_board(project, args)?;
    let column = text(args, "column")?;
    let body = text(args, "text")?;
    if body.chars().count() > MAX_CARD {
        return Err(format!("The card is longer than {MAX_CARD} characters"));
    }
    let (next, id) = board::add_card(&value, column, body)?;
    let patch = board::CardPatch { by_agent: Some(true), chat: Some(Some(chat.to_string())).filter(|_| !chat.is_empty()), ..Default::default() };
    let next = board::update_card(&next, &id, &patch)?;
    let title = next.columns.iter().find(|c| c.cards.iter().any(|k| k.id == id)).map(|c| c.title.clone()).unwrap_or_default();
    write_board(project, &rel, next)?;
    Ok(format!("Added card \"{}\" to {} / {title}", label(body), stem(&rel)))
}

pub fn board_move_card(project: &Path, args: &Value) -> Result<String, String> {
    let (rel, value) = read_board(project, args)?;
    let id = text(args, "card")?.trim_start_matches('^').to_string();
    let card = label(&find_card(&value, &id)?.text);
    let index = args["index"].as_u64().map(|n| n as usize).unwrap_or(usize::MAX);
    let next = board::move_card(&value, &id, text(args, "column")?, index)?;
    let title = next.columns.iter().find(|c| c.cards.iter().any(|k| k.id == id)).map(|c| c.title.clone()).unwrap_or_default();
    write_board(project, &rel, next)?;
    Ok(format!("Moved card \"{card}\" to {title}"))
}

pub fn board_update_card(project: &Path, args: &Value) -> Result<String, String> {
    let (rel, value) = read_board(project, args)?;
    let id = text(args, "card")?.trim_start_matches('^').to_string();
    let new_text = args["text"].as_str().map(str::trim).filter(|t| !t.is_empty()).map(String::from);
    if new_text.as_ref().is_some_and(|t| t.chars().count() > MAX_CARD) {
        return Err(format!("The card is longer than {MAX_CARD} characters"));
    }
    let done = args["done"].as_bool();
    if new_text.is_none() && done.is_none() {
        return Err("Give text or done".into());
    }
    let before = label(&find_card(&value, &id)?.text);
    let next = board::update_card(&value, &id, &board::CardPatch { text: new_text.clone(), done, ..Default::default() })?;
    write_board(project, &rel, next)?;
    let card = new_text.as_deref().map(label).unwrap_or(before);
    Ok(match (new_text.is_some(), done) {
        (false, Some(true)) => format!("Checked card \"{card}\""),
        (false, _) => format!("Unchecked card \"{card}\""),
        _ => format!("Updated card \"{card}\""),
    })
}

fn read_canvas(project: &Path, args: &Value) -> Result<(String, canvas::Canvas), String> {
    let (rel, file) = target(project, text(args, "path")?, &[Tool::Canvas], "canvas")?;
    if !file.is_file() {
        return Err(format!("{rel} doesn't exist"));
    }
    let value = formats::read_canvas(&project_str(project), &rel)?;
    Ok((rel, value))
}

pub fn canvas_read(project: &Path, args: &Value) -> Result<String, String> {
    let (_, value) = read_canvas(project, args)?;
    canvas::serialize(&value)
}

fn number(args: &Value, key: &str) -> Option<i64> {
    args[key].as_i64()
}

pub fn canvas_add_node(project: &Path, args: &Value) -> Result<String, String> {
    let (at, value) = read_canvas(project, args)?;
    let kind = text(args, "type")?;
    let right = value.nodes.iter().filter_map(|n| Some(n.x.as_f64()? + n.width.as_f64()?)).fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| m.max(v))));
    let x = number(args, "x").unwrap_or_else(|| right.map_or(0, |r| r as i64 + 40));
    let y = number(args, "y").unwrap_or(0);
    let mut node = canvas::CanvasNode::new(kind, x, y, number(args, "width").unwrap_or(260).max(40), number(args, "height").unwrap_or(140).max(40));
    let opt = |key: &str| args[key].as_str().map(str::trim).filter(|s| !s.is_empty()).map(String::from);
    node.color = opt("color");
    let what = match kind {
        "text" => {
            node.text = Some(opt("text").ok_or("text is missing")?);
            if node.color.as_deref() == Some("3") { "sticky note" } else { "text node" }
        }
        "file" => {
            let file = rel(&opt("file").ok_or("file is missing")?);
            space::resolve(project, &file)?;
            node.file = Some(file);
            "file node"
        }
        "link" => {
            node.url = Some(opt("url").ok_or("url is missing")?);
            "link node"
        }
        _ => return Err("type is text, file or link".into()),
    };
    let (next, id) = canvas::add_node(&value, node);
    formats::write_canvas(&project_str(project), &at, &next)?;
    Ok(format!("Added {what} {id} to {}", stem(&at)))
}

pub fn canvas_link(project: &Path, args: &Value) -> Result<String, String> {
    let (rel, value) = read_canvas(project, args)?;
    let (next, _) = canvas::link(&value, text(args, "from")?, text(args, "to")?, args["label"].as_str())?;
    formats::write_canvas(&project_str(project), &rel, &next)?;
    Ok(format!("Linked 2 nodes in {}", stem(&rel)))
}

pub fn open_target(project: &Path, args: &Value) -> Result<(PathBuf, String), String> {
    let path = text(args, "path")?;
    let in_space = rel(path);
    if let Ok((_, file)) = space::resolve(project, &in_space) {
        if file.exists() {
            return Ok((file, in_space));
        }
    }
    let shown = path.replace('\\', "/");
    let file = crate::git::safe_rel(project, &shown)?;
    if !file.is_file() {
        return Err(format!("{shown} doesn't exist"));
    }
    Ok((file, shown))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn workspace() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        space::create(dir.path(), &Tool::ALL).unwrap();
        dir
    }

    #[test]
    fn notes_round_trip_inside_vault_and_notes_only() {
        let dir = workspace();
        let p = dir.path();
        assert_eq!(note_write(p, &json!({"path": "Notes/Shop UI.md", "text": "# Shop\n"})).unwrap(), "Created note \"Shop UI\" in Notes");
        assert_eq!(note_write(p, &json!({"path": "Workspace/Notes/Shop UI.md", "text": "# Shop 2\n"})).unwrap(), "Updated note \"Shop UI\" in Notes");
        assert_eq!(note_read(p, &json!({"path": "Notes/Shop UI.md"})).unwrap(), "# Shop 2\n");
        assert_eq!(note_write(p, &json!({"path": "Vault/Lore/World.md", "text": "x"})).unwrap(), "Created note \"World\" in Vault");
        assert!(p.join("Workspace/Vault/Lore/World.md").is_file());
        for bad in ["Kanban/a.md", "Notes/a.txt", "../a.md", "Vault/.obsidian/a.md", "C:/a.md"] {
            assert!(note_write(p, &json!({"path": bad, "text": "x"})).is_err(), "{bad}");
        }
        assert!(note_read(p, &json!({"path": "Notes/none.md"})).unwrap_err().contains("doesn't exist"));
        assert!(note_read(p, &json!({})).unwrap_err().contains("path is missing"));
    }

    #[test]
    fn a_tool_thats_off_or_a_missing_workspace_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        assert_eq!(list(p, &json!({})).unwrap_err(), NO_SPACE);
        space::create(p, &[Tool::Kanban]).unwrap();
        assert!(note_write(p, &json!({"path": "Notes/a.md", "text": "x"})).unwrap_err().contains("Notes is off"));
        assert!(!p.join("Workspace/Notes").exists());
    }

    #[test]
    fn lists_the_workspace() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        space::create(p, &[Tool::Notes, Tool::Kanban]).unwrap();
        space::new_item(p, Tool::Notes, "Shop UI", false).unwrap();
        space::new_item(p, Tool::Kanban, "Update 3", false).unwrap();
        assert_eq!(list(p, &json!({})).unwrap(), "Vault/ (off)\nNotes/\n  Notes/Shop UI.md\nKanban/\n  Kanban/Update 3.md\nCanvas/ (off)");
        assert_eq!(list(p, &json!({"tool": "kanban"})).unwrap(), "Kanban/\n  Kanban/Update 3.md");
        assert!(list(p, &json!({"tool": "other"})).is_err());
    }

    #[test]
    fn board_cards_are_added_moved_and_updated_by_the_agent() {
        let dir = workspace();
        let p = dir.path();
        space::new_item(p, Tool::Kanban, "Update 3", false).unwrap();
        let args = |extra: Value| {
            let mut a = json!({"path": "Kanban/Update 3.md"});
            a.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            a
        };
        assert_eq!(board_add_card(p, "c-12", &args(json!({"column": "To do", "text": "Shop UI"}))).unwrap(), "Added card \"Shop UI\" to Update 3 / To do");
        let saved = std::fs::read_to_string(p.join("Workspace/Kanban/Update 3.md")).unwrap();
        assert!(saved.contains("- [ ] Shop UI <!--fluw chat=c-12 agent--> ^"), "{saved}");
        let read = board_read(p, &args(json!({}))).unwrap();
        assert!(read.starts_with("# Update 3\n\n## To do\n- [ ] Shop UI ^") && read.contains("(added by an agent)"), "{read}");
        let id = read.split('^').nth(1).unwrap()[..6].to_string();
        assert_eq!(board_move_card(p, &args(json!({"card": id, "column": "Doing"}))).unwrap(), "Moved card \"Shop UI\" to Doing");
        assert_eq!(board_update_card(p, &args(json!({"card": format!("^{id}"), "done": true}))).unwrap(), "Checked card \"Shop UI\"");
        assert_eq!(board_update_card(p, &args(json!({"card": id, "text": "Shop UI v2"}))).unwrap(), "Updated card \"Shop UI v2\"");
        let board = formats::read_board(&project_str(p), "Kanban/Update 3.md").unwrap();
        let card = &board.columns[1].cards[0];
        assert_eq!((card.text.as_str(), card.done, card.by_agent, card.chat.as_deref()), ("Shop UI v2", true, true, Some("c-12")));
        assert!(board_add_card(p, "c-12", &args(json!({"column": "Nope", "text": "x"}))).is_err());
        assert!(board_move_card(p, &args(json!({"card": "zzzzzz", "column": "Done"}))).unwrap_err().contains("No card"));
        assert!(board_update_card(p, &args(json!({"card": id}))).is_err());
        assert!(board_read(p, &json!({"path": "Kanban/none.md"})).unwrap_err().contains("doesn't exist"));
        assert!(board_read(p, &json!({"path": "Notes/x.md"})).is_err());
    }

    #[test]
    fn canvas_nodes_and_links() {
        let dir = workspace();
        let p = dir.path();
        space::new_item(p, Tool::Canvas, "Shop flow", false).unwrap();
        let path = "Canvas/Shop flow.canvas";
        let first = canvas_add_node(p, &json!({"path": path, "type": "text", "text": "Buy", "color": "3"})).unwrap();
        assert!(first.starts_with("Added sticky note ") && first.ends_with(" to Shop flow"), "{first}");
        let second = canvas_add_node(p, &json!({"path": path, "type": "file", "file": "Kanban/Update 3.md"})).unwrap();
        assert!(second.starts_with("Added file node "));
        assert!(canvas_add_node(p, &json!({"path": path, "type": "file", "file": "../x.md"})).is_err());
        assert!(canvas_add_node(p, &json!({"path": path, "type": "group"})).is_err());
        let value = formats::read_canvas(&project_str(p), path).unwrap();
        assert_eq!(value.nodes.len(), 2);
        assert_eq!(value.nodes[1].x.as_i64(), Some(300));
        let (a, b) = (value.nodes[0].id.clone(), value.nodes[1].id.clone());
        assert_eq!(canvas_link(p, &json!({"path": path, "from": a, "to": b, "label": "opens"})).unwrap(), "Linked 2 nodes in Shop flow");
        assert!(canvas_link(p, &json!({"path": path, "from": a, "to": "nope"})).is_err());
        let read: Value = serde_json::from_str(&canvas_read(p, &json!({"path": path})).unwrap()).unwrap();
        assert_eq!(read["edges"][0]["label"], "opens");
        assert_eq!(read["nodes"][0]["color"], "3");
    }

    #[test]
    fn open_targets_workspace_or_project_files() {
        let dir = workspace();
        let p = dir.path();
        space::new_item(p, Tool::Notes, "Shop UI", false).unwrap();
        std::fs::create_dir_all(p.join("src")).unwrap();
        std::fs::write(p.join("src/Shop.luau"), "x").unwrap();
        let (file, shown) = open_target(p, &json!({"path": "Notes/Shop UI.md"})).unwrap();
        assert_eq!((file, shown.as_str()), (p.join("Workspace").join("Notes/Shop UI.md"), "Notes/Shop UI.md"));
        assert_eq!(open_target(p, &json!({"path": "src/Shop.luau"})).unwrap().1, "src/Shop.luau");
        assert!(open_target(p, &json!({"path": "../x"})).is_err());
        assert!(open_target(p, &json!({"path": "src/none.luau"})).is_err());
    }
}
