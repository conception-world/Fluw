use serde_json::{Value, json};

pub const INSTRUCTIONS: &str = "These tools reach the project's Workspace in Fluw: Vault and Notes (markdown), Kanban boards and Canvas boards. Read what the author points you to before you write. Every change you make shows in the chat and can be undone. To show generated images or 3D models for review, use present_images or present_model and wait for the answer.";

fn text(description: &str) -> Value {
    json!({"type": "string", "description": description})
}

const READS: [&str; 4] = ["workspace_list", "note_read", "board_read", "canvas_read"];

fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    let mut def = json!({"name": name, "description": description, "inputSchema": {"type": "object", "properties": properties, "required": required}});
    if READS.contains(&name) {
        def["annotations"] = json!({"readOnlyHint": true});
    }
    def
}

pub fn tools() -> Value {
    let note = "Path relative to Workspace/, in Vault/ or Notes/, ending in .md. Example: Notes/Shop UI.md";
    let board = "Board path relative to Workspace/, in Kanban/, ending in .md. Example: Kanban/Update 3.md";
    let canvas = "Canvas path relative to Workspace/, in Canvas/, ending in .canvas. Example: Canvas/Shop flow.canvas";
    json!([
        tool(
            "open_file",
            "Opens a file in the Fluw editor on the author's screen. Workspace files open in their own view (note, board or canvas).",
            json!({"path": text("Path relative to Workspace/ (Kanban/Update 3.md) or to the project root (src/Shop.luau)."), "line": {"type": "integer", "minimum": 1, "description": "Line to show, for code files."}}),
            &["path"],
        ),
        tool(
            "workspace_list",
            "Lists the Workspace files: Vault and Notes pages, Kanban boards and Canvas boards, with paths relative to Workspace/.",
            json!({"tool": {"type": "string", "enum": ["vault", "notes", "kanban", "canvas"], "description": "Only this tool. Leave out for all."}}),
            &[],
        ),
        tool("note_read", "Reads a Vault or Notes page as markdown.", json!({"path": text(note)}), &["path"]),
        tool(
            "note_write",
            "Writes a Vault or Notes page as markdown, creating it or replacing its text.",
            json!({"path": text(note), "text": text("The whole page in markdown.")}),
            &["path", "text"],
        ),
        tool("board_read", "Reads a Kanban board: columns and cards with their ids.", json!({"path": text(board)}), &["path"]),
        tool(
            "board_add_card",
            "Adds a card to the end of a column.",
            json!({"path": text(board), "column": text("Column title, as on the board."), "text": text("Card text. Tags (#ui) and links ([[Shop UI]]) work as in Obsidian.")}),
            &["path", "column", "text"],
        ),
        tool(
            "board_move_card",
            "Moves a card to a column.",
            json!({"path": text(board), "card": text("Card id, from board_read."), "column": text("Column title."), "index": {"type": "integer", "minimum": 0, "description": "Position in the column. Leave out for the end."}}),
            &["path", "card", "column"],
        ),
        tool(
            "board_update_card",
            "Changes a card's text or checks it as done.",
            json!({"path": text(board), "card": text("Card id, from board_read."), "text": text("New card text."), "done": {"type": "boolean"}}),
            &["path", "card"],
        ),
        tool("canvas_read", "Reads a Canvas board: nodes and links as JSON Canvas.", json!({"path": text(canvas)}), &["path"]),
        tool(
            "canvas_add_node",
            "Adds a node to a Canvas board. A text node with color \"3\" is a sticky note. A file node shows a Workspace file (image, note or board).",
            json!({
                "path": text(canvas),
                "type": {"type": "string", "enum": ["text", "file", "link"]},
                "text": text("Markdown, for a text node."),
                "file": text("Path relative to Workspace/, for a file node."),
                "url": text("Address, for a link node."),
                "color": text("JSON Canvas color: \"1\" to \"6\" or #rrggbb."),
                "x": {"type": "integer"},
                "y": {"type": "integer"},
                "width": {"type": "integer", "minimum": 40},
                "height": {"type": "integer", "minimum": 40}
            }),
            &["path", "type"],
        ),
        tool(
            "canvas_link",
            "Links two nodes of a Canvas board with an arrow.",
            json!({"path": text(canvas), "from": text("Node id."), "to": text("Node id."), "label": text("Text on the arrow.")}),
            &["path", "from", "to"],
        ),
        tool(
            "present_images",
            "Shows generated images to the author in the chat and waits for the pick, up to 40 minutes. Fluw only shows the files; nothing is moved or deleted. Answers JSON: {\"action\":\"keep\",\"picked\":<path>}, or {\"action\":\"again\",\"note\":<what to change, optional>} to make new options.",
            json!({
                "title": text("What the images are, like Gold pack icon."),
                "paths": {"type": "array", "minItems": 1, "maxItems": 8, "items": {"type": "string"}, "description": "Absolute paths of the images (.png, .jpg, .jpeg, .bmp, .gif or .webp), or relative to the project root."},
                "note": text("Short detail shown next to the size, like transparent.")
            }),
            &["title", "paths"],
        ),
        tool(
            "present_model",
            "Shows a 3D model to the author in the chat with a preview and waits for the answer, up to 40 minutes. Answers the same JSON as present_images.",
            json!({"title": text("What the model is, like Gold chest."), "path": text("Absolute path of the .glb, .fbx or .obj file, or relative to the project root.")}),
            &["title", "path"],
        ),
    ])
}
