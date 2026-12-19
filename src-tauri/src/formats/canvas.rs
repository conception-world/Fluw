use serde::{Deserialize, Serialize};
use serde_json::{Map, Number, Value};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CanvasNode {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default = "zero")]
    pub x: Number,
    #[serde(default = "zero")]
    pub y: Number,
    #[serde(default = "zero")]
    pub width: Number,
    #[serde(default = "zero")]
    pub height: Number,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subpath: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn zero() -> Number {
    0.into()
}

impl CanvasNode {
    pub fn new(kind: &str, x: i64, y: i64, width: i64, height: i64) -> Self {
        CanvasNode {
            id: String::new(),
            kind: kind.into(),
            x: x.into(),
            y: y.into(),
            width: width.into(),
            height: height.into(),
            color: None,
            text: None,
            file: None,
            subpath: None,
            url: None,
            label: None,
            extra: Map::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CanvasEdge {
    pub id: String,
    pub from_node: String,
    pub to_node: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_side: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_side: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_end: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Canvas {
    #[serde(default)]
    pub nodes: Vec<CanvasNode>,
    #[serde(default)]
    pub edges: Vec<CanvasEdge>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

pub fn parse(text: &str) -> Result<Canvas, String> {
    if text.trim().is_empty() {
        return Ok(Canvas::default());
    }
    serde_json::from_str(text).map_err(|e| format!("The canvas isn't valid JSON Canvas: {e}"))
}

pub fn serialize(canvas: &Canvas) -> Result<String, String> {
    serde_json::to_string_pretty(canvas).map_err(|e| e.to_string())
}

fn new_id() -> String {
    let bytes = super::random_bytes::<8>();
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn fresh_id(canvas: &Canvas) -> String {
    loop {
        let id = new_id();
        if !canvas.nodes.iter().any(|n| n.id == id) && !canvas.edges.iter().any(|e| e.id == id) {
            return id;
        }
    }
}

pub fn add_node(canvas: &Canvas, mut node: CanvasNode) -> (Canvas, String) {
    let mut next = canvas.clone();
    let taken = next.nodes.iter().any(|n| n.id == node.id) || next.edges.iter().any(|e| e.id == node.id);
    if node.id.is_empty() || taken {
        node.id = fresh_id(&next);
    }
    let id = node.id.clone();
    next.nodes.push(node);
    (next, id)
}

pub fn link(canvas: &Canvas, from: &str, to: &str, label: Option<&str>) -> Result<(Canvas, String), String> {
    for end in [from, to] {
        if !canvas.nodes.iter().any(|n| n.id == end) {
            let ids: Vec<&str> = canvas.nodes.iter().map(|n| n.id.as_str()).collect();
            return Err(format!("No node with id \"{end}\". Nodes: {}", ids.join(", ")));
        }
    }
    let mut next = canvas.clone();
    let id = fresh_id(&next);
    next.edges.push(CanvasEdge {
        id: id.clone(),
        from_node: from.into(),
        to_node: to.into(),
        from_side: None,
        to_side: None,
        to_end: None,
        label: label.filter(|l| !l.is_empty()).map(String::from),
        extra: Map::new(),
    });
    Ok((next, id))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r##"{"nodes":[{"id":"a","type":"text","x":0,"y":10,"width":250,"height":60,"text":"Hi","color":"3","futureField":{"k":[1,2]}},{"id":"b","type":"hologram","x":-5,"y":0,"width":10,"height":10,"payload":"keep"}],"edges":[{"id":"e","fromNode":"a","toNode":"b","toEnd":"arrow","weight":3}],"metadata":{"v":1}}"##;

    #[test]
    fn preserves_unknown_fields_and_types() {
        let canvas = parse(SAMPLE).unwrap();
        let out: Value = serde_json::from_str(&serialize(&canvas).unwrap()).unwrap();
        assert_eq!(out, serde_json::from_str::<Value>(SAMPLE).unwrap());
        assert_eq!(canvas.nodes[1].kind, "hologram");
    }

    #[test]
    fn writes_two_space_indent() {
        let text = serialize(&parse(SAMPLE).unwrap()).unwrap();
        assert!(text.starts_with("{\n  \"nodes\": [\n    {\n      \"id\": \"a\""));
        assert_eq!(serialize(&Canvas::default()).unwrap(), "{\n  \"nodes\": [],\n  \"edges\": []\n}");
        assert_eq!(parse("").unwrap(), Canvas::default());
    }

    #[test]
    fn add_node_assigns_unique_id() {
        let canvas = parse(SAMPLE).unwrap();
        let mut node = CanvasNode::new("text", 0, 0, 250, 60);
        node.text = Some("x".into());
        let (next, id) = add_node(&canvas, node.clone());
        assert_eq!(next.nodes.len(), 3);
        assert_eq!(next.nodes[2].id, id);
        assert_eq!(id.len(), 16);
        node.id = "a".into();
        let (_, other) = add_node(&next, node);
        assert_ne!(other, "a");
    }

    #[test]
    fn link_validates_and_labels() {
        let canvas = parse(SAMPLE).unwrap();
        let (next, id) = link(&canvas, "b", "a", Some("depends")).unwrap();
        let edge = next.edges.iter().find(|e| e.id == id).unwrap();
        assert_eq!((edge.from_node.as_str(), edge.label.as_deref()), ("b", Some("depends")));
        assert_eq!(link(&canvas, "a", "zz", None).unwrap_err(), "No node with id \"zz\". Nodes: a, b");
    }
}
