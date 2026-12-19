pub mod defs;
pub mod mcp;
pub mod present;
pub mod relay;
pub mod space_tools;

use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

pub const NAME: &str = "fluw";
pub const MCP_FILE: &str = "fluw-mcp.json";
pub const CONFIG_FILE: &str = "fluw-mcp-config.json";
pub const ASK_WAIT: Duration = Duration::from_secs(40 * 60);
pub const NO_ANSWER: &str = "The author didn't answer in 40 minutes.";
pub const STOPPED: &str = "The author stopped the chat.";
pub const NO_CHAT: &str = "This chat isn't running in Fluw.";
pub(crate) const ASK_PREFIX: &str = "fluw-tool-";

#[derive(Clone, PartialEq)]
pub struct Endpoint {
    pub port: u16,
    pub token: String,
}

impl std::fmt::Debug for Endpoint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Endpoint").field("port", &self.port).finish_non_exhaustive()
    }
}

pub fn write_endpoint(dir: &Path, endpoint: Option<&Endpoint>) -> std::io::Result<()> {
    let file = dir.join(MCP_FILE);
    match endpoint {
        Some(e) => crate::agent::runtime::write_atomic(&file, json!({"port": e.port, "token": e.token}).to_string().as_bytes()),
        None => match std::fs::remove_file(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        },
    }
}

pub trait Host: Send + Sync {
    fn chat_of(&self, dir: &str) -> Option<(String, String)>;
    fn note(&self, project: &str, chat: &str, line: Value);
    fn waiting(&self, project: &str, chat: &str) -> bool;
    fn open(&self, project: &str, path: &str, line: Option<u64>);
}

enum Answer {
    Cancel,
    Expired,
    Picked(Value),
}

struct Pending {
    chat: String,
    tx: Sender<Answer>,
    offer: present::Offer,
}

static PENDING: LazyLock<Mutex<HashMap<String, Pending>>> = LazyLock::new(Default::default);
static NEXT: AtomicU64 = AtomicU64::new(1);

fn pending() -> std::sync::MutexGuard<'static, HashMap<String, Pending>> {
    PENDING.lock().unwrap_or_else(|e| e.into_inner())
}

fn chat_key(project: &str, chat: &str) -> String {
    format!("{}|{chat}", crate::windows::key(project))
}

pub fn offered(project: &str, chat: &str, request_id: &str) -> Option<present::Offer> {
    pending().get(request_id).filter(|p| p.chat == chat_key(project, chat)).map(|p| p.offer.clone())
}

pub fn pick(request_id: &str, reply: Value) -> bool {
    let Some(waiting) = pending().remove(request_id) else { return false };
    let _ = waiting.tx.send(Answer::Picked(reply));
    true
}

pub fn cancel(project: &str, chat: &str) {
    let key = chat_key(project, chat);
    pending().retain(|_, p| {
        if p.chat != key {
            return true;
        }
        let _ = p.tx.send(Answer::Cancel);
        false
    });
}

fn required<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    args[key].as_str().map(str::trim).filter(|s| !s.is_empty()).ok_or_else(|| format!("{key} is missing"))
}

pub struct Tools {
    host: Arc<dyn Host>,
    wait: Duration,
}

impl Tools {
    pub fn new(host: Arc<dyn Host>) -> Self {
        Tools { host, wait: ASK_WAIT }
    }

    pub fn call(&self, dir: &str, tool: &str, args: &Value) -> Result<String, String> {
        self.run(dir, tool, args).map_err(crate::files::human)
    }

    fn run(&self, dir: &str, tool: &str, args: &Value) -> Result<String, String> {
        let (project, chat) = self.host.chat_of(dir).ok_or(NO_CHAT)?;
        let root = Path::new(&project);
        match tool {
            "open_file" => {
                let (file, shown) = space_tools::open_target(root, args)?;
                let rel = crate::workspace::rel_of(root, &file).unwrap_or(shown.clone());
                let line = args["line"].as_u64().filter(|_| !file.starts_with(crate::space::space(root)));
                self.host.open(&project, &rel, line);
                Ok(format!("Opened {shown}"))
            }
            "workspace_list" => space_tools::list(root, args),
            "note_read" => space_tools::note_read(root, args),
            "note_write" => space_tools::note_write(root, args),
            "board_read" => space_tools::serialized(root, args, || space_tools::board_read(root, args)),
            "board_add_card" => space_tools::serialized(root, args, || space_tools::board_add_card(root, &chat, args)),
            "board_move_card" => space_tools::serialized(root, args, || space_tools::board_move_card(root, args)),
            "board_update_card" => space_tools::serialized(root, args, || space_tools::board_update_card(root, args)),
            "canvas_read" => space_tools::canvas_read(root, args),
            "canvas_add_node" => space_tools::serialized(root, args, || space_tools::canvas_add_node(root, args)),
            "canvas_link" => space_tools::serialized(root, args, || space_tools::canvas_link(root, args)),
            "present_images" | "present_model" => {
                let (input, offer) = present::offer(root, tool, args)?;
                self.wait(&project, &chat, tool, input, offer).map(|reply| reply.to_string())
            }
            _ => Err(format!("Unknown tool {tool}")),
        }
    }

    fn wait(&self, project: &str, chat: &str, tool: &str, input: Value, offer: present::Offer) -> Result<Value, String> {
        let id = format!("{ASK_PREFIX}{}", NEXT.fetch_add(1, Ordering::Relaxed));
        let (tx, rx) = channel();
        pending().insert(id.clone(), Pending { chat: chat_key(project, chat), tx, offer });
        let request = json!({"subtype": "can_use_tool", "tool_name": format!("mcp__{NAME}__{tool}"), "input": input});
        self.host.note(project, chat, json!({"type": "control_request", "request_id": id, "request": request}));
        let settle = |allow: bool, reply: Option<&Value>| {
            let mut line = json!({"type": "fluw_reply", "requestId": id, "allow": allow});
            if let Some(reply) = reply {
                line["answer"] = reply.clone();
            }
            self.host.note(project, chat, line);
        };
        let answer = match rx.recv_timeout(self.wait) {
            Ok(answer) => answer,
            Err(RecvTimeoutError::Disconnected) => Answer::Cancel,
            Err(RecvTimeoutError::Timeout) => {
                if pending().remove(&id).is_some() { Answer::Expired } else { rx.recv().unwrap_or(Answer::Cancel) }
            }
        };
        match answer {
            Answer::Cancel => Err(STOPPED.into()),
            Answer::Expired => {
                if self.host.waiting(project, chat) {
                    settle(false, None);
                }
                Err(NO_ANSWER.into())
            }
            Answer::Picked(reply) => {
                settle(true, Some(&reply));
                Ok(reply)
            }
        }
    }
}

pub struct AppHost {
    pub runtime: crate::agent::runtime::Runtime,
    pub app: tauri::AppHandle,
}

impl Host for AppHost {
    fn chat_of(&self, dir: &str) -> Option<(String, String)> {
        self.runtime.chat_of_dir(dir)
    }

    fn note(&self, project: &str, chat: &str, line: Value) {
        self.runtime.note(project, chat, line);
    }

    fn waiting(&self, project: &str, chat: &str) -> bool {
        self.runtime.waiting(project, chat)
    }

    fn open(&self, project: &str, path: &str, line: Option<u64>) {
        use tauri::Emitter;
        let label = crate::windows::label_for(&crate::windows::key(project));
        let _ = self.app.emit_to(label, "tools:open", json!({"path": path, "line": line}));
    }
}

pub fn start(host: Arc<dyn Host>) -> std::io::Result<Endpoint> {
    let tools = Arc::new(Tools::new(host));
    let endpoint = relay::start(Arc::new(move |chat, tool, args| tools.call(chat, tool, args)))?;
    relay::publish(endpoint.clone());
    Ok(endpoint)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::space::{self, Tool};

    #[derive(Default)]
    struct FakeHost {
        project: String,
        dir: String,
        lines: Mutex<Vec<Value>>,
        opened: Mutex<Vec<(String, Option<u64>)>>,
        waiting: std::sync::atomic::AtomicBool,
    }

    impl Host for FakeHost {
        fn chat_of(&self, dir: &str) -> Option<(String, String)> {
            (dir == self.dir).then(|| (self.project.clone(), "c-12".to_string()))
        }
        fn note(&self, _: &str, _: &str, line: Value) {
            if line["type"] == "control_request" {
                self.waiting.store(true, Ordering::SeqCst);
            }
            if line["type"] == "fluw_reply" {
                self.waiting.store(false, Ordering::SeqCst);
            }
            self.lines.lock().unwrap().push(line);
        }
        fn waiting(&self, _: &str, _: &str) -> bool {
            self.waiting.load(Ordering::SeqCst)
        }
        fn open(&self, _: &str, path: &str, line: Option<u64>) {
            self.opened.lock().unwrap().push((path.to_string(), line));
        }
    }

    const DIR: &str = "D:/data/chats/p/c-12";

    fn setup(wait: Duration) -> (tempfile::TempDir, Arc<FakeHost>, Arc<Tools>) {
        let dir = tempfile::tempdir().unwrap();
        space::create(dir.path(), &Tool::ALL).unwrap();
        let host = Arc::new(FakeHost { project: dir.path().to_string_lossy().into_owned(), dir: DIR.into(), ..Default::default() });
        let tools = Arc::new(Tools { host: host.clone(), wait });
        (dir, host, tools)
    }

    fn request_id(host: &FakeHost) -> String {
        for _ in 0..200 {
            if let Some(line) = host.lines.lock().unwrap().iter().find(|l| l["type"] == "control_request") {
                return line["request_id"].as_str().unwrap().to_string();
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("no ask")
    }

    fn call_in_thread(tools: &Arc<Tools>, tool: &'static str, args: Value) -> std::thread::JoinHandle<Result<String, String>> {
        let tools = tools.clone();
        std::thread::spawn(move || tools.call(DIR, tool, &args))
    }

    #[test]
    fn workspace_tools_run_for_a_known_chat_only() {
        let (dir, host, tools) = setup(ASK_WAIT);
        assert_eq!(tools.call("D:/other", "workspace_list", &json!({})), Err(NO_CHAT.into()));
        assert_eq!(tools.call(DIR, "note_write", &json!({"path": "Notes/Shop UI.md", "text": "x"})), Ok("Created note \"Shop UI\" in Notes".into()));
        space::new_item(dir.path(), Tool::Kanban, "Update 3", false).unwrap();
        let added = tools.call(DIR, "board_add_card", &json!({"path": "Kanban/Update 3.md", "column": "To do", "text": "Shop UI"}));
        assert_eq!(added, Ok("Added card \"Shop UI\" to Update 3 / To do".into()));
        assert!(std::fs::read_to_string(dir.path().join("Workspace/Kanban/Update 3.md")).unwrap().contains("<!--fluw chat=c-12 agent-->"));
        assert_eq!(tools.call(DIR, "open_file", &json!({"path": "Notes/Shop UI.md", "line": 4})), Ok("Opened Notes/Shop UI.md".into()));
        std::fs::write(dir.path().join("main.luau"), "x").unwrap();
        tools.call(DIR, "open_file", &json!({"path": "main.luau", "line": 4})).unwrap();
        assert_eq!(*host.opened.lock().unwrap(), [("Workspace/Notes/Shop UI.md".to_string(), None), ("main.luau".to_string(), Some(4))]);
        assert_eq!(tools.call(DIR, "present_images", &json!({})), Err("title is missing".into()));
        assert_eq!(tools.call(DIR, "burn", &json!({})), Err("Unknown tool burn".into()));
        assert!(host.lines.lock().unwrap().is_empty());
    }

    #[test]
    fn simultaneous_board_writes_keep_every_card() {
        let (dir, _, tools) = setup(ASK_WAIT);
        space::new_item(dir.path(), Tool::Kanban, "Update 3", false).unwrap();
        let calls: Vec<_> = (0..8)
            .map(|n| call_in_thread(&tools, "board_add_card", json!({"path": "Kanban/Update 3.md", "column": "To do", "text": format!("Card {n}")})))
            .collect();
        for call in calls {
            call.join().unwrap().unwrap();
        }
        let board = crate::formats::read_board(&dir.path().to_string_lossy(), "Kanban/Update 3.md").unwrap();
        let mut texts: Vec<String> = board.columns[0].cards.iter().map(|c| c.text.clone()).collect();
        texts.sort();
        assert_eq!(texts, (0..8).map(|n| format!("Card {n}")).collect::<Vec<_>>());
    }

    fn offered_paths(dir: &tempfile::TempDir, names: &[&str]) -> Vec<String> {
        names
            .iter()
            .map(|n| {
                let p = dir.path().join(n);
                std::fs::write(&p, "x").unwrap();
                p.to_string_lossy().into_owned()
            })
            .collect()
    }

    #[test]
    fn present_images_waits_for_a_pick() {
        let (dir, host, tools) = setup(ASK_WAIT);
        let project = dir.path().to_string_lossy().into_owned();
        let paths = offered_paths(&dir, &["gold-1.png", "gold-2.png"]);
        let call = call_in_thread(&tools, "present_images", json!({"title": "Gold pack icon", "paths": paths, "note": "transparent"}));
        let id = request_id(&host);
        assert!(id.starts_with("fluw-tool-"));
        assert!(host.waiting("", ""));
        let ask = host.lines.lock().unwrap()[0].clone();
        assert_eq!(ask["request"], json!({"subtype": "can_use_tool", "tool_name": "mcp__fluw__present_images", "input": {"title": "Gold pack icon", "paths": paths, "note": "transparent"}}));
        assert_eq!(offered("D:/other", "c-12", &id), None);
        assert_eq!(offered(&project, "c-12", &id), Some(present::Offer { paths: paths.clone() }));
        let reply = |action: &str, picked: Option<&str>| present::reply(&project, "c-12", &id, action, picked, None);
        assert_eq!(reply("keep", Some("D:/elsewhere/x.png")), Err("Pick one of the options".into()));
        assert_eq!(reply("keep", None), Err("Pick one of the options".into()));
        assert_eq!(reply("send", Some(&paths[0])), Err("Unknown action send".into()));
        assert!(host.waiting("", ""));
        let kept = json!({"action": "keep", "picked": paths[1]});
        assert_eq!(reply("keep", Some(&paths[1])), Ok(kept.clone()));
        let text = call.join().unwrap().unwrap();
        assert_eq!(serde_json::from_str::<Value>(&text).unwrap(), kept);
        assert_eq!(host.lines.lock().unwrap()[1], json!({"type": "fluw_reply", "requestId": id, "allow": true, "answer": kept}));
        assert!(!host.waiting("", ""));
        assert_eq!(reply("keep", Some(&paths[0])), Err(present::ANSWERED.into()));
    }

    #[test]
    fn present_answers_keep_and_again() {
        let (dir, host, tools) = setup(ASK_WAIT);
        let project = dir.path().to_string_lossy().into_owned();
        let model = offered_paths(&dir, &["chest.glb"]);
        let call = call_in_thread(&tools, "present_model", json!({"title": "Gold chest", "path": "chest.glb"}));
        let id = request_id(&host);
        assert_eq!(host.lines.lock().unwrap()[0]["request"]["input"], json!({"title": "Gold chest", "path": model[0]}));
        present::reply(&project, "c-12", &id, "keep", Some(&model[0]), Some("ignored")).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&call.join().unwrap().unwrap()).unwrap(), json!({"action": "keep", "picked": model[0]}));

        host.lines.lock().unwrap().clear();
        let images = offered_paths(&dir, &["a.png", "b.png"]);
        let call = call_in_thread(&tools, "present_images", json!({"title": "Icon", "paths": images}));
        let id = request_id(&host);
        present::reply(&project, "c-12", &id, "again", None, Some("  rounder coin  ")).unwrap();
        assert_eq!(call.join().unwrap(), Ok(r#"{"action":"again","note":"rounder coin"}"#.into()));

        host.lines.lock().unwrap().clear();
        let call = call_in_thread(&tools, "present_images", json!({"title": "Icon", "paths": images}));
        let id = request_id(&host);
        present::reply(&project, "c-12", &id, "again", None, Some(" ")).unwrap();
        assert_eq!(call.join().unwrap(), Ok(r#"{"action":"again"}"#.into()));
        assert_eq!(tools.call(DIR, "present_model", &json!({"title": "x", "path": "a.png"})), Err("a.png isn't a .glb, .fbx, .obj file".into()));
    }

    #[test]
    fn present_without_an_answer_expires_or_stops() {
        let (dir, host, tools) = setup(Duration::from_millis(150));
        let images = offered_paths(&dir, &["a.png"]);
        assert_eq!(tools.call(DIR, "present_images", &json!({"title": "Icon", "paths": images})), Err(NO_ANSWER.into()));
        assert_eq!(host.lines.lock().unwrap()[1]["allow"], false);
        let (dir, host, tools) = setup(ASK_WAIT);
        let images = offered_paths(&dir, &["a.png"]);
        let call = call_in_thread(&tools, "present_images", json!({"title": "Icon", "paths": images}));
        request_id(&host);
        cancel(&dir.path().to_string_lossy(), "c-12");
        assert_eq!(call.join().unwrap(), Err(STOPPED.into()));
    }

    #[test]
    fn the_token_stays_out_of_debug_and_the_file_goes_when_the_relay_is_gone() {
        let endpoint = Endpoint { port: 4100, token: "secret-token".into() };
        assert!(!format!("{endpoint:?}").contains("secret"));
        let dir = tempfile::tempdir().unwrap();
        write_endpoint(dir.path(), Some(&endpoint)).unwrap();
        assert_eq!(mcp::read_endpoint(dir.path()), Some(endpoint));
        write_endpoint(dir.path(), None).unwrap();
        assert!(!dir.path().join(MCP_FILE).exists());
        write_endpoint(dir.path(), None).unwrap();
    }

    #[test]
    fn the_whole_path_from_stdio_to_the_workspace() {
        let chat_dir = tempfile::tempdir().unwrap();
        let dir = tempfile::tempdir().unwrap();
        space::create(dir.path(), &[Tool::Notes]).unwrap();
        let host = Arc::new(FakeHost { project: dir.path().to_string_lossy().into_owned(), dir: chat_dir.path().to_string_lossy().into_owned(), ..Default::default() });
        let tools = Arc::new(Tools::new(host));
        let endpoint = relay::start(Arc::new(move |chat, tool, args| tools.call(chat, tool, args))).unwrap();
        write_endpoint(chat_dir.path(), Some(&endpoint)).unwrap();
        let path = chat_dir.path().to_path_buf();
        let call: mcp::Call = Arc::new(move |tool, args| mcp::forward(&path, tool, args));
        let input = [
            json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "note_write", "arguments": {"path": "Notes/Plan.md", "text": "# Plan"}}}),
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "note_read"}}),
        ]
        .map(|v| v.to_string())
        .join("\n");
        struct Out(Arc<Mutex<Vec<u8>>>);
        impl std::io::Write for Out {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(buf);
                Ok(buf.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let out = Arc::new(Mutex::new(Vec::new()));
        mcp::serve(input.as_bytes(), Out(out.clone()), call);
        let text = String::from_utf8(out.lock().unwrap().clone()).unwrap();
        let lines: Vec<Value> = text.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        let by = |id: i64| lines.iter().find(|l| l["id"] == id).unwrap()["result"].clone();
        assert_eq!(by(1), json!({"content": [{"type": "text", "text": "Created note \"Plan\" in Notes"}], "isError": false}));
        assert_eq!(by(2)["isError"], true);
        assert_eq!(std::fs::read_to_string(dir.path().join("Workspace/Notes/Plan.md")).unwrap(), "# Plan");
        assert!(!text.contains(&endpoint.token));
    }
}
