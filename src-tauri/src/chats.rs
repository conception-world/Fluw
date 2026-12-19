use crate::agent::claude::Attachment;
use crate::windows;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const IMAGE_MAX: u64 = 5 * 1024 * 1024;
const FILE_MAX: u64 = 50 * 1024 * 1024;
const ATTACH_MAX: usize = 10;
const IMAGE_EXT: [&str; 6] = ["png", "jpg", "jpeg", "gif", "webp", "bmp"];

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ChatMeta {
    pub id: String,
    pub title: String,
    pub created: u64,
    pub session_id: Option<String>,
    pub status: String,
    pub unread: bool,
    pub model: String,
    pub active_model: String,
    pub mode: String,
    pub effort: String,
    pub ultracode: bool,
    pub operator: String,
    pub added: u64,
    pub removed: u64,
    pub context_tokens: u64,
    pub context_window: u64,
    pub cost_usd: f64,
    pub remote_url: Option<String>,
    #[serde(default)]
    pub review_base: Option<String>,
    #[serde(default)]
    pub studio_free: bool,
    #[serde(default)]
    pub auto: Option<AutoNote>,
    #[serde(default)]
    pub account: Option<String>,
    #[serde(default)]
    pub fallback: bool,
    #[serde(default)]
    pub lead: bool,
    #[serde(default)]
    pub summary: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct AutoNote {
    pub rule: String,
    pub reason: String,
}

impl ChatMeta {
    fn fresh(id: String, created: u64) -> Self {
        Self {
            id,
            title: "New chat".into(),
            created,
            session_id: None,
            status: "idle".into(),
            unread: false,
            model: String::new(),
            active_model: String::new(),
            mode: "acceptEdits".into(),
            effort: String::new(),
            ultracode: false,
            operator: "claude".into(),
            added: 0,
            removed: 0,
            context_tokens: 0,
            context_window: 0,
            cost_usd: 0.0,
            remote_url: None,
            review_base: None,
            studio_free: false,
            auto: None,
            account: None,
            fallback: false,
            lead: false,
            summary: String::new(),
        }
    }
}

pub struct Chats {
    root: PathBuf,
    writing: Mutex<HashMap<String, u64>>,
}

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn now_ms() -> (u64, u32) {
    let d = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    (d.as_millis() as u64, d.subsec_nanos())
}

fn base36(mut n: u64) -> String {
    if n == 0 {
        return "0".into();
    }
    let mut out = Vec::new();
    while n > 0 {
        out.push(b"0123456789abcdefghijklmnopqrstuvwxyz"[(n % 36) as usize]);
        n /= 36;
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_default()
}

fn new_id(created: u64, nanos: u32) -> String {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let mix = (nanos as u64).wrapping_mul(0x9e37_79b9).wrapping_add(n.wrapping_mul(0x85eb_ca6b)) & 0xffff;
    format!("c-{}-{mix:04x}", base36(created))
}

fn without_bom(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

fn clean_name(name: &str) -> String {
    let swapped: String = name.chars().map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { '_' } else { c }).collect();
    let trimmed = swapped.trim_matches('.');
    if trimmed.is_empty() { "attachment".into() } else { trimmed.into() }
}

fn is_image(name: &str) -> bool {
    Path::new(name).extension().and_then(|e| e.to_str()).is_some_and(|e| IMAGE_EXT.contains(&e.to_ascii_lowercase().as_str()))
}

pub fn title_from(text: &str) -> String {
    let line = text.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).find(|l| !l.is_empty());
    match line {
        None => "New chat".into(),
        Some(l) if l.chars().count() > 60 => format!("{}…", l.chars().take(60).collect::<String>()),
        Some(l) => l,
    }
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Touched {
    pub chat: String,
    pub title: String,
    pub paths: Vec<String>,
}

fn relative_to(project: &str, raw: &str) -> Option<String> {
    let norm = |s: &str| s.replace('\\', "/");
    let (root, path) = (norm(project), norm(raw));
    let root = root.trim_end_matches('/');
    let rel = match path.get(..root.len()) {
        Some(head) if head.eq_ignore_ascii_case(root) && path[root.len()..].starts_with('/') => &path[root.len() + 1..],
        _ if path.starts_with('/') || path.contains(':') => return None,
        _ => path.as_str(),
    };
    let parts: Vec<&str> = rel.split('/').filter(|p| !p.is_empty() && *p != ".").collect();
    (!parts.is_empty() && !parts.contains(&"..")).then(|| parts.join("/"))
}

impl Chats {
    pub fn new(root: PathBuf) -> Self {
        Self { root, writing: Mutex::new(HashMap::new()) }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, u64>> {
        self.writing.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn project_dir(&self, project: &str) -> PathBuf {
        let label = windows::label_for(&windows::key(project));
        self.root.join(label.strip_prefix("p-").unwrap_or(&label))
    }

    pub fn dir(&self, project: &str, id: &str) -> Result<PathBuf, String> {
        let valid = id.len() > 2
            && id.starts_with("c-")
            && !id.contains("..")
            && id.bytes().all(|b| b.is_ascii_digit() || b.is_ascii_lowercase() || b == b'-');
        if valid { Ok(self.project_dir(project).join(id)) } else { Err("Unknown chat".into()) }
    }

    fn read_meta(path: &Path) -> Option<ChatMeta> {
        let text = fs::read_to_string(path).ok()?;
        serde_json::from_str(without_bom(&text)).ok()
    }

    pub fn list(&self, project: &str) -> Vec<ChatMeta> {
        let Ok(entries) = fs::read_dir(self.project_dir(project)) else { return Vec::new() };
        let mut all: Vec<ChatMeta> = entries.flatten().filter_map(|e| Self::read_meta(&e.path().join("chat.json"))).collect();
        all.sort_by(|a, b| b.created.cmp(&a.created));
        all
    }

    pub fn create(&self, project: &str) -> Result<ChatMeta, String> {
        let (created, nanos) = now_ms();
        let meta = ChatMeta::fresh(new_id(created, nanos), created);
        let dir = self.dir(project, &meta.id)?;
        fs::create_dir_all(dir.join("anexos")).map_err(|e| e.to_string())?;
        fs::create_dir_all(dir.join("tmp")).map_err(|e| e.to_string())?;
        self.save(project, &meta)?;
        Ok(meta)
    }

    pub fn get(&self, project: &str, id: &str) -> Result<ChatMeta, String> {
        Self::read_meta(&self.dir(project, id)?.join("chat.json")).ok_or_else(|| "That chat doesn't exist".to_string())
    }

    pub fn save(&self, project: &str, meta: &ChatMeta) -> Result<(), String> {
        let dir = self.dir(project, &meta.id)?;
        let _guard = self.lock();
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let target = dir.join("chat.json");
        let temp = dir.join("chat.json.tmp");
        let bytes = serde_json::to_vec_pretty(meta).map_err(|e| e.to_string())?;
        fs::write(&temp, bytes).map_err(|e| e.to_string())?;
        fs::rename(&temp, &target).map_err(|e| e.to_string())
    }

    pub fn rename(&self, project: &str, id: &str, title: &str) -> Result<ChatMeta, String> {
        let title = title.trim();
        if title.is_empty() {
            return Err("The name can't be empty".into());
        }
        let mut meta = self.get(project, id)?;
        meta.title = title.chars().take(80).collect();
        self.save(project, &meta)?;
        Ok(meta)
    }

    pub fn delete(&self, project: &str, id: &str) -> Result<(), String> {
        let dir = self.dir(project, id)?;
        let mut counters = self.lock();
        counters.remove(&dir.to_string_lossy().into_owned());
        match fs::remove_dir_all(&dir) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        }
    }

    pub fn append(&self, project: &str, id: &str, line: &Value) -> Result<u64, String> {
        let dir = self.dir(project, id)?;
        let mut counters = self.lock();
        let path = dir.join("transcript.jsonl");
        let seq = match counters.get(&dir.to_string_lossy().into_owned()) {
            Some(n) => *n,
            None => fs::read(&path).map(|b| b.iter().filter(|c| **c == b'\n').count() as u64).unwrap_or(0),
        };
        let mut stamped = line.clone();
        if let Some(obj) = stamped.as_object_mut() {
            obj.entry("ts").or_insert_with(|| json!(now_ms().0));
        }
        let mut text = serde_json::to_string(&stamped).map_err(|e| e.to_string())?;
        text.push('\n');
        let mut file = OpenOptions::new().create(true).append(true).open(&path).map_err(|e| e.to_string())?;
        file.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
        counters.insert(dir.to_string_lossy().into_owned(), seq + 1);
        Ok(seq)
    }

    pub fn lines_with(&self, project: &str, id: &str, needle: &str) -> Vec<Value> {
        let Ok(dir) = self.dir(project, id) else { return Vec::new() };
        let read = {
            let _guard = self.lock();
            fs::read(dir.join("transcript.jsonl"))
        };
        let Ok(bytes) = read else { return Vec::new() };
        let text = String::from_utf8_lossy(&bytes);
        without_bom(&text).lines().filter(|l| l.contains(needle)).filter_map(|l| serde_json::from_str(l.trim_end_matches('\r')).ok()).collect()
    }

    pub fn transcript(&self, project: &str, id: &str) -> Vec<Value> {
        let Ok(dir) = self.dir(project, id) else { return Vec::new() };
        let _guard = self.lock();
        let Ok(bytes) = fs::read(dir.join("transcript.jsonl")) else { return Vec::new() };
        let text = String::from_utf8_lossy(&bytes);
        let text = without_bom(&text);
        text.lines()
            .map(|l| l.trim_end_matches('\r'))
            .map(|l| serde_json::from_str(l).unwrap_or_else(|_| json!({"type": "fluw_stderr", "text": l})))
            .collect()
    }

    pub fn touched(&self, project: &str, id: &str, since: u64) -> Vec<String> {
        let mut found = std::collections::BTreeSet::new();
        for line in self.transcript(project, id) {
            if line.get("ts").and_then(Value::as_u64).unwrap_or(0) <= since {
                continue;
            }
            let blocks = line.pointer("/message/content").and_then(Value::as_array).into_iter().flatten();
            for block in blocks {
                if block.get("type").and_then(Value::as_str) != Some("tool_use") {
                    continue;
                }
                if !matches!(block.get("name").and_then(Value::as_str), Some("Edit" | "MultiEdit" | "Write" | "NotebookEdit")) {
                    continue;
                }
                let input = &block["input"];
                let raw = input.get("file_path").or_else(|| input.get("notebook_path")).and_then(Value::as_str);
                if let Some(rel) = raw.and_then(|r| relative_to(project, r)) {
                    found.insert(rel);
                }
            }
        }
        found.into_iter().collect()
    }

    pub fn touched_by_others(&self, project: &str, id: &str, paths: &[String], since: u64) -> Vec<Touched> {
        self.list(project)
            .into_iter()
            .filter(|m| m.id != id)
            .filter_map(|m| {
                let mine: Vec<String> = self.touched(project, &m.id, since).into_iter().filter(|p| paths.contains(p)).collect();
                (!mine.is_empty()).then(|| Touched { chat: m.id, title: m.title, paths: mine })
            })
            .collect()
    }

    pub fn attach(&self, project: &str, id: &str, name: &str, from: Option<&Path>, data: Option<&[u8]>) -> Result<Attachment, String> {
        let name = clean_name(name);
        let image = is_image(&name);
        let (limit, label) = if image { (IMAGE_MAX, "Image over 5 MB") } else { (FILE_MAX, "File over 50 MB") };
        let bytes: Vec<u8> = match (from, data) {
            (_, Some(d)) => d.to_vec(),
            (Some(p), None) => {
                let len = fs::metadata(p).map_err(|e| e.to_string())?.len();
                if len > limit {
                    return Err(label.into());
                }
                fs::read(p).map_err(|e| e.to_string())?
            }
            _ => return Err("Nothing to attach".into()),
        };
        if bytes.len() as u64 > limit {
            return Err(label.into());
        }
        let base = self.dir(project, id)?;
        let _guard = self.lock();
        let dir = base.join("anexos");
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let count = fs::read_dir(&dir).map_err(|e| e.to_string())?.count();
        let mut n = count + 1;
        let (path, mut file) = loop {
            let path = dir.join(format!("{n:03}-{name}"));
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(f) => break (path, f),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => n += 1,
                Err(e) => return Err(e.to_string()),
            }
        };
        file.write_all(&bytes).map_err(|e| e.to_string())?;
        Ok(Attachment { name, path: path.to_string_lossy().into_owned(), image })
    }

    pub fn checked(&self, project: &str, id: &str, paths: &[String]) -> Result<Vec<Attachment>, String> {
        if paths.len() > ATTACH_MAX {
            return Err("Up to 10 attachments per message".into());
        }
        let outside = || "That attachment isn't part of this chat".to_string();
        let dir = dunce::canonicalize(self.dir(project, id)?.join("anexos")).map_err(|_| outside())?;
        paths
            .iter()
            .map(|p| {
                let full = dunce::canonicalize(p).map_err(|_| outside())?;
                if full.parent() != Some(dir.as_path()) {
                    return Err(outside());
                }
                let file = full.file_name().and_then(|n| n.to_str()).ok_or_else(outside)?;
                let b = file.as_bytes();
                let name = if b.len() > 4 && b[..3].iter().all(u8::is_ascii_digit) && b[3] == b'-' { &file[4..] } else { file };
                Ok(Attachment { name: name.into(), path: full.to_string_lossy().into_owned(), image: is_image(name) })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chats() -> (tempfile::TempDir, Chats) {
        let dir = tempfile::tempdir().unwrap();
        let c = Chats::new(dir.path().join("chats"));
        (dir, c)
    }

    #[test]
    fn create_and_list_newest_first() {
        let (_d, c) = chats();
        let a = c.create("D:/p").unwrap();
        let mut b = c.create("D:/p").unwrap();
        b.created = a.created + 10;
        c.save("D:/p", &b).unwrap();
        assert_ne!(a.id, b.id);
        assert!(a.id.starts_with("c-"));
        assert_eq!(a.title, "New chat");
        assert_eq!(a.mode, "acceptEdits");
        let list = c.list("D:/p");
        assert_eq!(list.iter().map(|m| m.id.clone()).collect::<Vec<_>>(), vec![b.id, a.id]);
        assert!(c.list("D:/outro").is_empty());
    }

    #[test]
    fn rename_validates_and_cuts() {
        let (_d, c) = chats();
        let m = c.create("D:/p").unwrap();
        assert_eq!(c.rename("D:/p", &m.id, "  ").err().unwrap(), "The name can't be empty");
        let r = c.rename("D:/p", &m.id, &"a".repeat(100)).unwrap();
        assert_eq!(r.title.chars().count(), 80);
        assert_eq!(c.get("D:/p", &m.id).unwrap().title, r.title);
    }

    #[test]
    fn delete_removes_folder() {
        let (_d, c) = chats();
        let m = c.create("D:/p").unwrap();
        c.delete("D:/p", &m.id).unwrap();
        assert!(!c.dir("D:/p", &m.id).unwrap().exists());
        assert!(c.list("D:/p").is_empty());
    }

    #[test]
    fn append_counts_and_transcript_keeps_order() {
        let (d, c) = chats();
        let m = c.create("D:/p").unwrap();
        assert_eq!(c.append("D:/p", &m.id, &json!({"type":"a"})).unwrap(), 0);
        assert_eq!(c.append("D:/p", &m.id, &json!({"type":"b"})).unwrap(), 1);
        assert_eq!(c.append("D:/p", &m.id, &json!({"type":"c"})).unwrap(), 2);
        let path = c.dir("D:/p", &m.id).unwrap().join("transcript.jsonl");
        let mut f = OpenOptions::new().append(true).open(path).unwrap();
        f.write_all(b"not json\n").unwrap();
        let t = c.transcript("D:/p", &m.id);
        assert_eq!(t.len(), 4);
        assert_eq!(t[0]["type"], "a");
        assert_eq!(t[2]["type"], "c");
        assert_eq!(t[3], json!({"type":"fluw_stderr","text":"not json"}));
        let again = Chats::new(d.path().join("chats"));
        assert_eq!(again.append("D:/p", &m.id, &json!({"type":"d"})).unwrap(), 4);
    }

    fn edit(c: &Chats, id: &str, ts: u64, tool: &str, key: &str, path: &str) {
        let line = json!({"type":"assistant","ts":ts,"message":{"content":[{"type":"tool_use","name":tool,"input":{key:path}}]}});
        c.append("D:/p", id, &line).unwrap();
    }

    #[test]
    fn touched_reads_the_four_tools_after_since_inside_the_project() {
        let (_d, c) = chats();
        let m = c.create("D:/p").unwrap();
        edit(&c, &m.id, 100, "Edit", "file_path", "D:\\p\\old.luau");
        edit(&c, &m.id, 200, "Edit", "file_path", "D:\\p\\src\\a.luau");
        edit(&c, &m.id, 201, "MultiEdit", "file_path", "d:/P/b.luau");
        edit(&c, &m.id, 202, "Write", "file_path", "D:/p/c.luau");
        edit(&c, &m.id, 203, "NotebookEdit", "notebook_path", "D:/p/n.ipynb");
        edit(&c, &m.id, 204, "Write", "file_path", "D:/other/x.luau");
        edit(&c, &m.id, 205, "Read", "file_path", "D:/p/r.luau");
        assert_eq!(c.touched("D:/p", &m.id, 150), ["b.luau", "c.luau", "n.ipynb", "src/a.luau"]);
    }

    #[test]
    fn lines_with_parses_only_matching_lines() {
        let (_d, c) = chats();
        let m = c.create("D:/p").unwrap();
        c.append("D:/p", &m.id, &json!({"type":"a","request_id":"fluw-tool-12"})).unwrap();
        c.append("D:/p", &m.id, &json!({"type":"b"})).unwrap();
        let path = c.dir("D:/p", &m.id).unwrap().join("transcript.jsonl");
        let mut text = std::fs::read_to_string(&path).unwrap();
        text.push_str("not json fluw-tool-12\n");
        std::fs::write(&path, text).unwrap();
        let found = c.lines_with("D:/p", &m.id, "fluw-tool-12");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0]["type"], "a");
        assert!(c.lines_with("D:/p", "..", "x").is_empty());
    }

    #[test]
    fn append_stamps_lines_without_ts() {
        let (_d, c) = chats();
        let m = c.create("D:/p").unwrap();
        c.append("D:/p", &m.id, &json!({"type":"a"})).unwrap();
        c.append("D:/p", &m.id, &json!({"type":"b","ts":5})).unwrap();
        let t = c.transcript("D:/p", &m.id);
        assert!(t[0]["ts"].as_u64().unwrap() > 1_000_000_000_000);
        assert_eq!(t[1]["ts"], 5);
    }

    #[test]
    fn touched_by_others_skips_self_and_chats_without_overlap() {
        let (_d, c) = chats();
        let (me, a, b) = (c.create("D:/p").unwrap(), c.create("D:/p").unwrap(), c.create("D:/p").unwrap());
        c.rename("D:/p", &a.id, "Dash").unwrap();
        edit(&c, &me.id, 300, "Edit", "file_path", "D:/p/x.luau");
        edit(&c, &a.id, 300, "Edit", "file_path", "D:/p/x.luau");
        edit(&c, &a.id, 300, "Edit", "file_path", "D:/p/y.luau");
        edit(&c, &b.id, 300, "Edit", "file_path", "D:/p/z.luau");
        let paths = vec!["x.luau".to_string(), "q.luau".to_string()];
        let got = c.touched_by_others("D:/p", &me.id, &paths, 100);
        assert_eq!(got, vec![Touched { chat: a.id.clone(), title: "Dash".into(), paths: vec!["x.luau".into()] }]);
        assert!(c.touched_by_others("D:/p", &me.id, &paths, 300).is_empty());
    }

    #[test]
    fn blank_line_keeps_seq_aligned() {
        let (d, c) = chats();
        let m = c.create("D:/p").unwrap();
        c.append("D:/p", &m.id, &json!({"type":"a"})).unwrap();
        let path = c.dir("D:/p", &m.id).unwrap().join("transcript.jsonl");
        let mut f = OpenOptions::new().append(true).open(path).unwrap();
        f.write_all(b"\n").unwrap();
        let t = c.transcript("D:/p", &m.id);
        assert_eq!(t[1], json!({"type":"fluw_stderr","text":""}));
        let again = Chats::new(d.path().join("chats"));
        let seq = again.append("D:/p", &m.id, &json!({"type":"z"})).unwrap();
        assert_eq!(seq, 2);
        assert_eq!(again.transcript("D:/p", &m.id)[seq as usize]["type"], "z");
    }

    #[test]
    fn bad_ids_are_refused() {
        let (d, c) = chats();
        let m = c.create("D:/p").unwrap();
        let sibling = c.dir("D:/p", &m.id).unwrap();
        assert_eq!(c.delete("D:/p", "..").err().unwrap(), "Unknown chat");
        assert_eq!(c.get("D:/p", "../x").err().unwrap(), "Unknown chat");
        assert!(c.append("D:/p", "c-../x", &json!({})).is_err());
        assert!(c.transcript("D:/p", "..").is_empty());
        assert!(sibling.exists() && d.path().join("chats").exists());
    }

    #[test]
    fn attach_skips_taken_numbers() {
        let (_d, c) = chats();
        let m = c.create("D:/p").unwrap();
        c.attach("D:/p", &m.id, "a.txt", None, Some(b"1")).unwrap();
        c.attach("D:/p", &m.id, "a.txt", None, Some(b"2")).unwrap();
        let first = c.dir("D:/p", &m.id).unwrap().join("anexos").join("001-a.txt");
        fs::remove_file(first).unwrap();
        let again = c.attach("D:/p", &m.id, "a.txt", None, Some(b"3")).unwrap();
        assert!(again.path.ends_with("002-a.txt") == false && again.path.ends_with("003-a.txt"));
    }

    #[test]
    fn phase_one_chat_json_opens_without_review_base() {
        let (_d, c) = chats();
        let m = c.create("D:/p").unwrap();
        assert_eq!(m.review_base, None);
        let path = c.dir("D:/p", &m.id).unwrap().join("chat.json");
        let mut value: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        value.as_object_mut().unwrap().remove("reviewBase");
        fs::write(&path, value.to_string()).unwrap();
        assert_eq!(c.get("D:/p", &m.id).unwrap().review_base, None);
    }

    #[test]
    fn titles() {
        assert_eq!(title_from("\n\n  hello   world \nsecond"), "hello world");
        assert_eq!(title_from("   \n "), "New chat");
        let long = "x".repeat(61);
        assert_eq!(title_from(&long), format!("{}…", "x".repeat(60)));
        assert_eq!(title_from(&"x".repeat(60)), "x".repeat(60));
    }

    #[test]
    fn attach_numbers_cleans_and_limits() {
        let (_d, c) = chats();
        let m = c.create("D:/p").unwrap();
        let a = c.attach("D:/p", &m.id, "a.txt", None, Some(b"hi")).unwrap();
        let b = c.attach("D:/p", &m.id, "..b<>:c.PNG..", None, Some(b"x")).unwrap();
        assert!(a.path.ends_with("001-a.txt") && !a.image);
        assert_eq!(b.name, "b___c.PNG");
        assert!(b.path.ends_with("002-b___c.PNG") && b.image);
        assert_eq!(c.attach("D:/p", &m.id, "...", None, Some(b"x")).unwrap().name, "attachment");
        let big = vec![0u8; 5 * 1024 * 1024 + 1];
        assert_eq!(c.attach("D:/p", &m.id, "big.png", None, Some(&big)).err().unwrap(), "Image over 5 MB");
        assert!(c.attach("D:/p", &m.id, "big.bin", None, Some(&big)).is_ok());
    }

    #[test]
    fn attach_from_file() {
        let (d, c) = chats();
        let m = c.create("D:/p").unwrap();
        let src = d.path().join("s.txt");
        fs::write(&src, "abc").unwrap();
        let a = c.attach("D:/p", &m.id, "s.txt", Some(&src), None).unwrap();
        assert_eq!(fs::read_to_string(a.path).unwrap(), "abc");
    }

    #[test]
    fn checked_guards_paths_and_count() {
        let (d, c) = chats();
        let m = c.create("D:/p").unwrap();
        let a = c.attach("D:/p", &m.id, "a.png", None, Some(b"x")).unwrap();
        let ok = c.checked("D:/p", &m.id, &[a.path.clone()]).unwrap();
        assert_eq!(ok[0].name, "a.png");
        assert!(ok[0].image);
        let outside = d.path().join("o.txt");
        fs::write(&outside, "x").unwrap();
        let err = c.checked("D:/p", &m.id, &[outside.to_string_lossy().into_owned()]).err().unwrap();
        assert_eq!(err, "That attachment isn't part of this chat");
        let many = vec![a.path; 11];
        assert_eq!(c.checked("D:/p", &m.id, &many).err().unwrap(), "Up to 10 attachments per message");
    }
}
