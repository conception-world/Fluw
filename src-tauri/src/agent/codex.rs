use super::claude::Attachment;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::ffi::OsStr;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{LazyLock, Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const RATE_LIMITS_UPDATED: &str = "account/rateLimits/updated";
pub const LOCK_OFF: &str = "Studio place lock is off for this Codex chat. Codex can use any open Studio, so check the studio_id it picks.";

pub fn find(env: Option<PathBuf>, path_var: Option<&OsStr>) -> Option<PathBuf> {
    if let Some(p) = env.filter(|p| p.is_file()) {
        return Some(p);
    }
    let names: &[&str] = if cfg!(windows) { &["codex.exe", "codex.cmd"] } else { &["codex"] };
    std::env::split_paths(path_var?).find_map(|dir| names.iter().map(|n| dir.join(n)).find(|p| p.is_file()))
}

pub fn locate() -> Result<PathBuf, String> {
    find(std::env::var_os("FLUW_CODEX").map(PathBuf::from), std::env::var_os("PATH").as_deref())
        .ok_or_else(|| "Couldn't find Codex. Install the CLI first.".to_string())
}

pub fn approval_for(mode: &str) -> &'static str {
    if mode == "default" { "untrusted" } else { "on-request" }
}

enum Pending {
    Init,
    Thread,
    Turn,
    Limits,
    Hooks,
    Other,
}

static SESSIONS: AtomicU64 = AtomicU64::new(0);

#[derive(Default)]
pub struct Session {
    tag: u64,
    next: u64,
    pending: HashMap<u64, Pending>,
    boot: Option<(String, Value)>,
    thread: Option<String>,
    queue: Vec<(String, Vec<Attachment>)>,
    approvals: HashMap<String, (Value, bool)>,
    started: HashMap<String, Value>,
    model: Option<String>,
    approval: Option<&'static str>,
    effort: Option<String>,
    turn: Option<String>,
    stopping: bool,
    window: u64,
    up: bool,
    summary: Option<String>,
    prefix: Option<String>,
    resumed: Option<Value>,
    lock_check: bool,
}

#[derive(Default, Debug)]
pub struct Handled {
    pub send: Vec<Value>,
    pub lines: Vec<Value>,
    pub limits: Option<Value>,
}

fn note(text: &str) -> Value {
    json!({"type": "fluw_error", "text": text})
}

fn assistant(blocks: Value) -> Value {
    json!({"type": "assistant", "message": {"role": "assistant", "content": blocks}})
}

pub fn plan_line<'a>(entries: impl Iterator<Item = (&'a Value, &'a Value)>) -> Value {
    let todos: Vec<Value> = entries
        .map(|(content, status)| {
            let status = match status.as_str().unwrap_or_default() {
                "completed" => "completed",
                "inProgress" | "in_progress" => "in_progress",
                _ => "pending",
            };
            json!({"content": content.as_str().unwrap_or_default(), "status": status})
        })
        .collect();
    assistant(json!([{"type": "tool_use", "id": "codex-plan", "name": "TodoWrite", "input": {"todos": todos}}]))
}

fn tool_use(item: &Value) -> Option<Value> {
    let (name, input) = match item["type"].as_str()? {
        "commandExecution" => ("Bash".to_string(), json!({"command": item["command"]})),
        "fileChange" => ("ApplyPatch".to_string(), json!({"changes": item["changes"]})),
        "mcpToolCall" => (format!("mcp__{}__{}", item["server"].as_str()?, item["tool"].as_str()?), item["arguments"].clone()),
        _ => return None,
    };
    Some(assistant(json!([{"type": "tool_use", "id": item["id"], "name": name, "input": input}])))
}

fn completed(item: &Value) -> Vec<Value> {
    let text = |t: &str| assistant(json!([{"type": "text", "text": t}]));
    let result = |content: String, is_error: bool| {
        json!({"type": "user", "message": {"role": "user", "content": [
            {"type": "tool_result", "tool_use_id": item["id"], "content": content, "is_error": is_error}
        ]}})
    };
    match item["type"].as_str() {
        Some("agentMessage") => item["text"].as_str().filter(|t| !t.is_empty()).map(text).into_iter().collect(),
        Some("plan") => item["text"].as_str().map(|t| text(&format!("**Plan**\n\n{t}"))).into_iter().collect(),
        Some("commandExecution") => vec![result(
            item["aggregatedOutput"].as_str().unwrap_or_default().to_string(),
            item["exitCode"].as_i64().is_some_and(|code| code != 0),
        )],
        Some("fileChange") => {
            let status = item["status"].as_str().unwrap_or_default();
            let label = match status {
                "completed" => "Applied.",
                "declined" => "Declined.",
                "failed" => "Failed.",
                _ => "In progress.",
            };
            vec![result(label.to_string(), status != "completed")]
        }
        Some("mcpToolCall") => match item["error"]["message"].as_str() {
            Some(e) => vec![result(e.to_string(), true)],
            None => vec![result(item["result"].to_string(), false)],
        },
        _ => Vec::new(),
    }
}

fn elicitation_answer(id: &Value, allow: bool) -> Value {
    let content = if allow { json!({}) } else { Value::Null };
    json!({"id": id, "result": {"action": if allow { "accept" } else { "decline" }, "content": content, "_meta": null}})
}

impl Session {
    fn request(&mut self, method: &str, params: Value, kind: Pending) -> Value {
        self.next += 1;
        self.pending.insert(self.next, kind);
        json!({"id": self.next, "method": method, "params": params})
    }

    fn card_id(&mut self, id: &Value) -> String {
        if self.tag == 0 {
            self.tag = SESSIONS.fetch_add(1, Ordering::Relaxed) + 1;
        }
        format!("codex-{}-{}", self.tag, id)
    }

    pub fn configure(&mut self, mode: &str, effort: &str, model: &str) {
        self.approval = Some(approval_for(mode));
        self.set_effort(effort);
        self.set_model(model);
    }

    pub fn set_mode(&mut self, mode: &str) {
        self.approval = Some(approval_for(mode));
    }

    pub fn set_effort(&mut self, effort: &str) {
        self.effort = Some(effort.trim().to_string()).filter(|e| !e.is_empty());
    }

    pub fn set_model(&mut self, model: &str) {
        self.model = Some(model.trim().to_string()).filter(|m| !m.is_empty());
    }

    pub fn summary_if_resume_fails(&mut self, summary: String) {
        self.summary = Some(summary);
    }

    pub fn check_place_lock(&mut self) {
        self.lock_check = true;
    }

    pub fn up(&self) -> bool {
        self.up
    }

    pub fn read_limits(&mut self) -> Value {
        self.request("account/rateLimits/read", json!({}), Pending::Limits)
    }

    pub fn start(&mut self, cwd: &Path, resume: Option<&str>) -> Value {
        let mut params = json!({
            "cwd": cwd.to_string_lossy(),
            "approvalPolicy": self.approval.unwrap_or("on-request"),
            "sandbox": "workspace-write"
        });
        if let Some(model) = &self.model {
            params["model"] = json!(model);
        }
        let method = match resume {
            Some(id) => {
                params["threadId"] = json!(id);
                "thread/resume"
            }
            None => "thread/start",
        };
        self.boot = Some((method.to_string(), params));
        let client = json!({"clientInfo": {"name": "fluw", "title": "Fluw", "version": env!("CARGO_PKG_VERSION")}});
        self.request("initialize", client, Pending::Init)
    }

    fn input(text: &str, files: &[Attachment]) -> Vec<Value> {
        let mut items = Vec::new();
        if !text.is_empty() {
            items.push(json!({"type": "text", "text": text, "text_elements": []}));
        }
        items.extend(files.iter().map(|file| {
            if file.image {
                json!({"type": "localImage", "path": file.path})
            } else {
                json!({"type": "mention", "name": file.name, "path": file.path})
            }
        }));
        if items.is_empty() {
            items.push(json!({"type": "text", "text": "", "text_elements": []}));
        }
        items
    }

    fn turn(&mut self, thread: &str, text: &str, files: &[Attachment]) -> Value {
        let mut params = json!({"threadId": thread, "input": Self::input(text, files)});
        if let Some(model) = &self.model {
            params["model"] = json!(model);
        }
        if let Some(approval) = self.approval {
            params["approvalPolicy"] = json!(approval);
        }
        if let Some(effort) = &self.effort {
            params["effort"] = json!(effort);
        }
        self.request("turn/start", params, Pending::Turn)
    }

    fn flush(&mut self, out: &mut Handled) {
        let Some(thread) = self.thread.clone() else { return };
        for (text, files) in std::mem::take(&mut self.queue) {
            let text = match self.prefix.take() {
                Some(prefix) => format!("{prefix}{text}"),
                None => text,
            };
            let turn = self.turn(&thread, &text, &files);
            out.send.push(turn);
        }
    }

    pub fn say(&mut self, text: &str, files: &[Attachment]) -> Vec<Value> {
        self.queue.push((text.to_string(), files.to_vec()));
        let mut out = Handled::default();
        self.flush(&mut out);
        out.send
    }

    pub fn reply(&mut self, request_id: &str, allow: bool) -> Option<Value> {
        let (id, elicitation) = self.approvals.remove(request_id)?;
        Some(if elicitation {
            elicitation_answer(&id, allow)
        } else {
            json!({"id": id, "result": {"decision": if allow { "accept" } else { "decline" }}})
        })
    }

    pub fn interrupt(&mut self) -> Option<Value> {
        self.stopping = true;
        self.take_interrupt()
    }

    fn take_interrupt(&mut self) -> Option<Value> {
        let (thread, turn) = (self.thread.clone()?, self.turn.clone()?);
        if !std::mem::take(&mut self.stopping) {
            return None;
        }
        Some(self.request("turn/interrupt", json!({"threadId": thread, "turnId": turn}), Pending::Other))
    }

    pub fn handle(&mut self, msg: &Value) -> Handled {
        let mut out = Handled::default();
        match (msg.get("method").and_then(Value::as_str), msg.get("id")) {
            (Some(method), Some(id)) => self.server_request(method, id.clone(), &msg["params"], &mut out),
            (Some(method), None) => self.notification(method, &msg["params"], &mut out),
            (None, Some(id)) => self.response(id.as_u64().unwrap_or_default(), msg, &mut out),
            (None, None) => {}
        }
        out
    }

    fn learn_turn(&mut self, id: Option<&str>, out: &mut Handled) {
        if let Some(id) = id {
            self.turn = Some(id.to_string());
            out.send.extend(self.take_interrupt());
        }
    }

    fn response(&mut self, id: u64, msg: &Value, out: &mut Handled) {
        let error = msg["error"]["message"].as_str();
        match self.pending.remove(&id) {
            Some(Pending::Init) => {
                if let Some(e) = error {
                    out.lines.push(note(&format!("Codex didn't start: {e}")));
                    return;
                }
                self.up = true;
                out.send.push(json!({"method": "initialized"}));
                if let Some((method, params)) = self.boot.take() {
                    self.resumed = Some(params.clone()).filter(|_| method == "thread/resume");
                    let cwd = params["cwd"].clone();
                    let boot = self.request(&method, params, Pending::Thread);
                    out.send.push(boot);
                    if self.lock_check {
                        let hooks = self.request("hooks/list", json!({"cwds": [cwd]}), Pending::Hooks);
                        out.send.push(hooks);
                    }
                }
            }
            Some(Pending::Hooks) => {
                if error.is_some() || !super::placelock::codex_lock_on(&msg["result"]) {
                    out.lines.push(json!({"type": "fluw_notice", "text": LOCK_OFF}));
                }
            }
            Some(Pending::Thread) => {
                let resumed = self.resumed.take();
                if let (Some(_), Some(mut params), Some(summary)) = (error, resumed, self.summary.take()) {
                    params.as_object_mut().map(|p| p.remove("threadId"));
                    self.prefix = Some(summary);
                    let boot = self.request("thread/start", params, Pending::Thread);
                    out.send.push(boot);
                    return;
                }
                if let Some(e) = error {
                    out.lines.push(note(&format!("Codex couldn't open the conversation: {e}")));
                    return;
                }
                let Some(thread) = msg["result"]["thread"]["id"].as_str().map(String::from) else { return };
                let mut init = json!({"type": "system", "subtype": "init", "session_id": thread});
                if let Some(model) = msg["result"]["model"].as_str() {
                    init["model"] = json!(model);
                }
                out.lines.push(init);
                self.thread = Some(thread);
                self.flush(out);
            }
            Some(Pending::Turn) => {
                if let Some(e) = error {
                    out.lines.push(note(e));
                } else {
                    self.learn_turn(msg["result"]["turn"]["id"].as_str(), out);
                }
            }
            Some(Pending::Limits) => out.limits = Some(msg.clone()),
            Some(Pending::Other) | None => {
                if let Some(e) = error {
                    out.lines.push(note(e));
                }
            }
        }
    }

    fn elicitation(&mut self, id: Value, params: &Value, out: &mut Handled) {
        let meta = &params["_meta"];
        let (Some(server), Some(tool), "mcp_tool_call") =
            (params["serverName"].as_str(), meta["tool_name"].as_str(), meta["codex_approval_kind"].as_str().unwrap_or_default())
        else {
            out.send.push(elicitation_answer(&id, false));
            return;
        };
        if server == crate::tools::NAME {
            out.send.push(elicitation_answer(&id, true));
            return;
        }
        let request_id = self.card_id(&id);
        self.approvals.insert(request_id.clone(), (id, true));
        out.lines.push(json!({"type": "control_request", "request_id": request_id, "request": {
            "subtype": "can_use_tool", "tool_name": format!("mcp__{server}__{tool}"), "input": meta["tool_params"].clone(), "tool_use_id": ""
        }}));
    }

    fn server_request(&mut self, method: &str, id: Value, params: &Value, out: &mut Handled) {
        if method == "mcpServer/elicitation/request" {
            return self.elicitation(id, params, out);
        }
        let item = params["itemId"].as_str().unwrap_or_default().to_string();
        let (tool, input) = match method {
            "item/commandExecution/requestApproval" => {
                ("Bash", json!({"command": params["command"], "cwd": params["cwd"], "description": params["reason"]}))
            }
            "item/fileChange/requestApproval" => {
                let changes = self.started.get(&item).map(|i| i["changes"].clone()).unwrap_or_else(|| json!([]));
                ("ApplyPatch", json!({"changes": changes, "description": params["reason"]}))
            }
            _ => {
                out.send.push(json!({"id": id, "error": {"code": -32601, "message": format!("Fluw does not handle {method}.")}}));
                return;
            }
        };
        let request_id = self.card_id(&id);
        self.approvals.insert(request_id.clone(), (id, false));
        out.lines.push(json!({"type": "control_request", "request_id": request_id, "request": {
            "subtype": "can_use_tool", "tool_name": tool, "input": input, "tool_use_id": item
        }}));
    }

    fn notification(&mut self, method: &str, params: &Value, out: &mut Handled) {
        let item = &params["item"];
        match method {
            "item/started" => {
                if let Some(id) = item["id"].as_str() {
                    self.started.insert(id.to_string(), item.clone());
                }
                out.lines.extend(tool_use(item));
            }
            "item/completed" => {
                if let Some(id) = item["id"].as_str() {
                    self.started.remove(id);
                }
                out.lines.extend(completed(item));
            }
            "turn/started" => self.learn_turn(params["turn"]["id"].as_str(), out),
            "turn/completed" => {
                self.turn = None;
                self.stopping = false;
                let status = params["turn"]["status"].as_str().unwrap_or("completed");
                let mut line = json!({"type": "result", "subtype": status, "is_error": status == "failed", "session_id": self.thread});
                if let Some(e) = params["turn"]["error"]["message"].as_str() {
                    line["result"] = json!(e);
                }
                out.lines.push(line);
            }
            "turn/plan/updated" => out.lines.push(plan_line(params["plan"].as_array().into_iter().flatten().map(|s| (&s["step"], &s["status"])))),
            RATE_LIMITS_UPDATED => out.limits = Some(json!({"method": method, "params": params})),
            "thread/tokenUsage/updated" => {
                let usage = &params["tokenUsage"];
                self.window = usage["modelContextWindow"].as_u64().unwrap_or(self.window);
                out.lines.push(json!({
                    "type": "fluw_usage",
                    "contextTokens": usage["last"]["totalTokens"].as_u64().unwrap_or(0),
                    "contextWindow": self.window
                }));
            }
            "error" if !params["willRetry"].as_bool().unwrap_or(false) => {
                out.lines.push(note(params["error"]["message"].as_str().unwrap_or("Codex hit an error.")));
            }
            _ => {}
        }
    }
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CodexModel {
    pub id: String,
    pub label: String,
    pub efforts: Vec<String>,
}

pub fn models_of(result: &Value) -> Vec<CodexModel> {
    let text = |v: &Value| v.as_str().unwrap_or_default().trim().to_string();
    let mut found: Vec<(bool, CodexModel)> = result["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|m| m["hidden"] != true)
        .filter_map(|m| {
            let id = [text(&m["model"]), text(&m["id"])].into_iter().find(|v| !v.is_empty())?;
            let label = Some(text(&m["displayName"])).filter(|l| !l.is_empty()).unwrap_or_else(|| id.clone());
            let efforts = m["supportedReasoningEfforts"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|e| text(&e["reasoningEffort"]))
                .filter(|e| !e.is_empty())
                .collect();
            Some((m["isDefault"] == true, CodexModel { id, label, efforts }))
        })
        .collect();
    found.sort_by_key(|(default, _)| !default);
    found.into_iter().map(|(_, m)| m).collect()
}

const MODELS_FRESH: Duration = Duration::from_secs(6 * 3600);
static MODELS: LazyLock<Mutex<HashMap<PathBuf, (Instant, Vec<CodexModel>)>>> = LazyLock::new(Default::default);
static BUSY: OnceLock<Mutex<()>> = OnceLock::new();

pub fn cached_models(home: Option<&Path>) -> Option<Vec<CodexModel>> {
    let key = home.map(Path::to_path_buf).unwrap_or_default();
    MODELS.lock().unwrap_or_else(|e| e.into_inner()).get(&key).filter(|(at, _)| at.elapsed() < MODELS_FRESH).map(|(_, list)| list.clone())
}

pub fn models(exe: &Path, home: Option<&Path>) -> Result<Vec<CodexModel>, String> {
    let _one = BUSY.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    if let Some(cached) = cached_models(home) {
        return Ok(cached);
    }
    let found = probe_models(exe, home)?;
    MODELS.lock().unwrap_or_else(|e| e.into_inner()).insert(home.map(Path::to_path_buf).unwrap_or_default(), (Instant::now(), found.clone()));
    Ok(found)
}

fn probe_models(exe: &Path, home: Option<&Path>) -> Result<Vec<CodexModel>, String> {
    let mut command = crate::process::command(exe, Path::new("."));
    if let Some(home) = home {
        command.env("CODEX_HOME", home);
    }
    let mut child = command
        .arg("app-server")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Couldn't start Codex: {e}"))?;
    let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        crate::process::kill_tree(child.id());
        return Err("Couldn't open the Codex pipes".into());
    };
    let (tx, rx) = mpsc::channel::<Value>();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Ok(value) = serde_json::from_str::<Value>(&line) {
                if tx.send(value).is_err() {
                    break;
                }
            }
        }
    });
    let outcome = ask_models(&mut stdin, &rx);
    drop(stdin);
    crate::process::kill_tree(child.id());
    let _ = child.wait();
    outcome
}

fn ask_models(stdin: &mut impl Write, rx: &mpsc::Receiver<Value>) -> Result<Vec<CodexModel>, String> {
    let put = |stdin: &mut dyn Write, value: Value| writeln!(stdin, "{value}").and_then(|_| stdin.flush()).map_err(|e| e.to_string());
    let wait = |id: u64| -> Result<Value, String> {
        loop {
            let msg = rx.recv_timeout(Duration::from_secs(15)).map_err(|_| "Codex didn't answer".to_string())?;
            if msg["id"] == json!(id) && msg.get("method").is_none() {
                return match msg["error"]["message"].as_str() {
                    Some(e) => Err(e.to_string()),
                    None => Ok(msg["result"].clone()),
                };
            }
        }
    };
    put(stdin, json!({"id": 1, "method": "initialize", "params": {"clientInfo": {"name": "fluw", "title": "Fluw", "version": env!("CARGO_PKG_VERSION")}}}))?;
    wait(1)?;
    put(stdin, json!({"method": "initialized"}))?;
    put(stdin, json!({"id": 2, "method": "model/list", "params": {"limit": 100}}))?;
    let models = models_of(&wait(2)?);
    if models.is_empty() { Err("Codex sent no models".into()) } else { Ok(models) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opened(s: &mut Session) -> Handled {
        let init = s.start(Path::new("C:/w"), None);
        s.handle(&json!({"id": init["id"], "result": {}}))
    }

    fn with_thread(s: &mut Session) -> Handled {
        let h = opened(s);
        s.handle(&json!({"id": h.send[1]["id"], "result": {"thread": {"id": "th1"}}}))
    }

    fn message(text: &str) -> Attachment {
        Attachment { name: text.into(), path: format!("C:/a/{text}"), image: text.ends_with(".png") }
    }

    #[test]
    fn turn_plan_becomes_todos() {
        let mut s = Session::default();
        let h = s.handle(&json!({"method": "turn/plan/updated", "params": {"threadId": "th1", "turnId": "u1", "explanation": null, "plan": [
            {"step": "Ler", "status": "completed"}, {"step": "Montar", "status": "inProgress"}, {"step": "Conferir", "status": "pending"}
        ]}}));
        let block = &h.lines[0]["message"]["content"][0];
        assert_eq!((block["type"].clone(), block["name"].clone()), (json!("tool_use"), json!("TodoWrite")));
        assert_eq!(
            block["input"]["todos"],
            json!([
                {"content": "Ler", "status": "completed"}, {"content": "Montar", "status": "in_progress"}, {"content": "Conferir", "status": "pending"}
            ])
        );
    }

    #[test]
    fn handshake_then_queued_message() {
        let mut s = Session::default();
        s.configure("acceptEdits", "", "gpt-5");
        let init = s.start(Path::new("C:/w"), None);
        assert_eq!(init["method"], "initialize");
        assert_eq!(init["params"]["clientInfo"]["name"], "fluw");
        assert!(s.say("oi", &[]).is_empty());
        assert!(!s.up());
        let h = s.handle(&json!({"id": init["id"], "result": {"userAgent": "codex"}}));
        assert!(s.up());
        assert_eq!(h.send[0], json!({"method": "initialized"}));
        let boot = &h.send[1];
        assert_eq!(boot["method"], "thread/start");
        assert_eq!(boot["params"]["cwd"], "C:/w");
        assert_eq!(boot["params"]["approvalPolicy"], "on-request");
        assert_eq!(boot["params"]["sandbox"], "workspace-write");
        assert_eq!(boot["params"]["model"], "gpt-5");
        let h = s.handle(&json!({"id": boot["id"], "result": {"thread": {"id": "th1"}}}));
        assert_eq!(h.lines, vec![json!({"type": "system", "subtype": "init", "session_id": "th1"})]);
        assert_eq!(h.send[0]["method"], "turn/start");
        assert_eq!(
            h.send[0]["params"],
            json!({"threadId": "th1", "input": [{"type": "text", "text": "oi", "text_elements": []}], "model": "gpt-5", "approvalPolicy": "on-request"})
        );
        assert_eq!(s.say("de novo", &[])[0]["params"]["input"][0]["text"], "de novo");
    }

    #[test]
    fn a_chat_on_a_place_warns_when_codex_didnt_load_the_lock() {
        let lock = |trust: &str| json!({"data": [{"cwd": "C:/w", "errors": [], "warnings": [], "hooks": [
            {"eventName": "preToolUse", "trustStatus": trust, "enabled": true, "command": "fluw.exe --fluw-hook place-lock --codex"}
        ]}]});
        let warned = vec![json!({"type": "fluw_notice", "text": LOCK_OFF})];
        for (answer, lines) in [
            (json!({"result": lock("untrusted")}), warned.clone()),
            (json!({"error": {"message": "unknown method"}}), warned.clone()),
            (json!({"result": lock("trusted")}), Vec::new()),
        ] {
            let mut s = Session::default();
            s.check_place_lock();
            let h = opened(&mut s);
            assert_eq!(h.send[1]["method"], "thread/start");
            assert_eq!((h.send[2]["method"].clone(), h.send[2]["params"].clone()), (json!("hooks/list"), json!({"cwds": ["C:/w"]})));
            let mut answer = answer;
            answer["id"] = h.send[2]["id"].clone();
            assert_eq!(s.handle(&answer).lines, lines);
        }
        let mut plain = Session::default();
        assert!(opened(&mut plain).send.iter().all(|m| m["method"] != "hooks/list"));
    }

    #[test]
    fn resume_uses_thread_resume() {
        let mut s = Session::default();
        let init = s.start(Path::new("C:/w"), Some("th9"));
        let h = s.handle(&json!({"id": init["id"], "result": {}}));
        assert_eq!(h.send[1]["method"], "thread/resume");
        assert_eq!(h.send[1]["params"]["threadId"], "th9");
        assert!(h.send[1]["params"].get("model").is_none());
    }

    #[test]
    fn a_failed_resume_starts_a_new_thread_with_the_summary_in_front_of_the_message() {
        let mut s = Session::default();
        s.summary_if_resume_fails("Continuing from a chat.\n\nNew message:\n\n".into());
        let init = s.start(Path::new("C:/w"), Some("th9"));
        s.say("go on", &[]);
        let h = s.handle(&json!({"id": init["id"], "result": {}}));
        assert_eq!(h.send[1]["method"], "thread/resume");
        let failed = s.handle(&json!({"id": h.send[1]["id"], "error": {"message": "no rollout found"}}));
        assert!(failed.lines.is_empty());
        assert_eq!(failed.send[0]["method"], "thread/start");
        assert!(failed.send[0]["params"].get("threadId").is_none());
        assert_eq!(failed.send[0]["params"]["cwd"], "C:/w");
        let started = s.handle(&json!({"id": failed.send[0]["id"], "result": {"thread": {"id": "th10"}}}));
        assert_eq!(started.lines[0]["session_id"], "th10");
        assert_eq!(started.send[0]["params"]["input"][0]["text"], "Continuing from a chat.\n\nNew message:\n\ngo on");
        assert_eq!(s.say("next", &[])[0]["params"]["input"][0]["text"], "next");
    }

    #[test]
    fn a_failed_resume_without_a_summary_stays_an_error_and_a_good_one_drops_it() {
        let mut s = Session::default();
        let init = s.start(Path::new("C:/w"), Some("th9"));
        let h = s.handle(&json!({"id": init["id"], "result": {}}));
        let failed = s.handle(&json!({"id": h.send[1]["id"], "error": {"message": "no rollout found"}}));
        assert_eq!(failed.lines[0]["text"], "Codex couldn't open the conversation: no rollout found");
        let mut s = Session::default();
        s.summary_if_resume_fails("old\n".into());
        let init = s.start(Path::new("C:/w"), Some("th9"));
        let h = s.handle(&json!({"id": init["id"], "result": {}}));
        s.handle(&json!({"id": h.send[1]["id"], "result": {"thread": {"id": "th9"}}}));
        assert_eq!(s.say("hi", &[])[0]["params"]["input"][0]["text"], "hi");
    }

    #[test]
    fn mode_effort_and_model_ride_on_turns() {
        let mut s = Session::default();
        s.configure("default", " high ", "");
        let h = opened(&mut s);
        assert_eq!(h.send[1]["params"]["approvalPolicy"], "untrusted");
        s.handle(&json!({"id": h.send[1]["id"], "result": {"thread": {"id": "th1"}}}));
        let turn = s.say("a", &[]).remove(0)["params"].clone();
        assert_eq!((turn["approvalPolicy"].as_str(), turn["effort"].as_str()), (Some("untrusted"), Some("high")));
        assert!(turn.get("model").is_none());
        s.set_mode("acceptEdits");
        s.set_effort("");
        s.set_model(" gpt-6 ");
        let turn = s.say("b", &[]).remove(0)["params"].clone();
        assert_eq!((turn["approvalPolicy"].as_str(), turn["model"].as_str()), (Some("on-request"), Some("gpt-6")));
        assert!(turn.get("effort").is_none());
    }

    #[test]
    fn errors_become_notes() {
        let mut s = Session::default();
        let init = s.start(Path::new("C:/w"), None);
        let h = s.handle(&json!({"id": init["id"], "error": {"code": -1, "message": "sem login"}}));
        assert!(h.send.is_empty() && !s.up());
        assert_eq!(h.lines, vec![json!({"type": "fluw_error", "text": "Codex didn't start: sem login"})]);
        let err = s.handle(&json!({"method": "error", "params": {"error": {"message": "caiu"}, "willRetry": false}}));
        assert_eq!(err.lines, vec![json!({"type": "fluw_error", "text": "caiu"})]);
        let retry = s.handle(&json!({"method": "error", "params": {"error": {"message": "x"}, "willRetry": true}}));
        assert!(retry.lines.is_empty());
    }

    #[test]
    fn thread_and_turn_errors_become_notes() {
        let mut s = Session::default();
        let h = opened(&mut s);
        let failed = s.handle(&json!({"id": h.send[1]["id"], "error": {"message": "thread sumiu"}}));
        assert_eq!(failed.lines[0]["text"], "Codex couldn't open the conversation: thread sumiu");
        let mut s = Session::default();
        with_thread(&mut s);
        let ask = s.say("oi", &[]).remove(0);
        let refused = s.handle(&json!({"id": ask["id"], "error": {"message": "sem cota"}}));
        assert_eq!(refused.lines, vec![json!({"type": "fluw_error", "text": "sem cota"})]);
    }

    #[test]
    fn approvals_become_permission_lines() {
        let mut s = Session::default();
        s.handle(&json!({"method": "item/started", "params": {"item": {
            "type": "fileChange", "id": "i2", "status": "inProgress",
            "changes": [{"path": "a.luau", "kind": {"type": "update"}, "diff": "-1\n+2"}]
        }}}));
        let h = s.handle(&json!({"id": 7, "method": "item/fileChange/requestApproval", "params": {"itemId": "i2", "reason": null}}));
        let ask = &h.lines[0];
        assert_eq!(ask["type"], "control_request");
        let card7 = ask["request_id"].as_str().unwrap().to_string();
        assert_eq!(ask["request"]["subtype"], "can_use_tool");
        assert_eq!(ask["request"]["tool_name"], "ApplyPatch");
        assert_eq!(ask["request"]["input"]["changes"][0]["path"], "a.luau");
        let h = s.handle(&json!({"id": 8, "method": "item/commandExecution/requestApproval", "params": {"itemId": "i3", "command": "selene src", "cwd": "C:/w"}}));
        assert_eq!(h.lines[0]["request"]["tool_name"], "Bash");
        assert_eq!(h.lines[0]["request"]["input"]["command"], "selene src");
        let card8 = h.lines[0]["request_id"].as_str().unwrap().to_string();
        assert_eq!(s.reply(&card7, true), Some(json!({"id": 7, "result": {"decision": "accept"}})));
        assert_eq!(s.reply(&card8, false), Some(json!({"id": 8, "result": {"decision": "decline"}})));
        assert_eq!(s.reply(&card8, true), None);
        let other = s.handle(&json!({"id": 9, "method": "account/chatgptAuthTokens/refresh", "params": {}}));
        assert_eq!(other.send[0]["id"], 9);
        assert_eq!(other.send[0]["error"]["code"], -32601);
    }

    fn elicitation(id: u64) -> Value {
        json!({"id": id, "method": "mcpServer/elicitation/request", "params": {
            "threadId": "th", "turnId": "u", "serverName": "roblox", "mode": "form",
            "_meta": {"codex_approval_kind": "mcp_tool_call", "tool_name": "execute_luau", "tool_params": {"studio_id": "s1", "code": "x"}},
            "message": "Allow?", "requestedSchema": {"type": "object", "properties": {}}
        }})
    }

    #[test]
    fn fluw_calls_are_approved_without_a_card() {
        let mut s = Session::default();
        let mut ask = elicitation(7);
        ask["params"]["serverName"] = json!("fluw");
        ask["params"]["_meta"]["tool_name"] = json!("note_write");
        let h = s.handle(&ask);
        assert!(h.lines.is_empty());
        assert_eq!(h.send, [json!({"id": 7, "result": {"action": "accept", "content": {}, "_meta": null}})]);
        let other = s.handle(&elicitation(8));
        assert!(other.send.is_empty());
        assert_eq!(other.lines[0]["request"]["tool_name"], "mcp__roblox__execute_luau");
    }

    #[test]
    fn mcp_elicitation_becomes_permission_line() {
        let mut s = Session::default();
        let h = s.handle(&elicitation(0));
        assert!(h.send.is_empty());
        let ask = &h.lines[0];
        let card0 = ask["request_id"].as_str().unwrap().to_string();
        assert_eq!(ask["request"]["subtype"], "can_use_tool");
        assert_eq!(ask["request"]["tool_name"], "mcp__roblox__execute_luau");
        assert_eq!(ask["request"]["input"]["studio_id"], "s1");
        assert_eq!(s.reply(&card0, true), Some(json!({"id": 0, "result": {"action": "accept", "content": {}, "_meta": null}})));
        let card1 = s.handle(&elicitation(1)).lines[0]["request_id"].as_str().unwrap().to_string();
        assert_eq!(s.reply(&card1, false), Some(json!({"id": 1, "result": {"action": "decline", "content": null, "_meta": null}})));
    }

    #[test]
    fn unsupported_elicitations_are_declined() {
        let mut s = Session::default();
        let other = s.handle(&json!({"id": 3, "method": "mcpServer/elicitation/request", "params": {
            "serverName": "x", "mode": "url", "_meta": {"codex_approval_kind": "other"}, "message": "?"
        }}));
        assert!(other.lines.is_empty());
        assert_eq!(other.send[0], json!({"id": 3, "result": {"action": "decline", "content": null, "_meta": null}}));
    }

    #[test]
    fn card_ids_are_unique_across_sessions() {
        let mut a = Session::default();
        let mut b = Session::default();
        let first = a.handle(&elicitation(0)).lines[0]["request_id"].as_str().unwrap().to_string();
        let second = b.handle(&elicitation(0)).lines[0]["request_id"].as_str().unwrap().to_string();
        assert_ne!(first, second);
        assert!(b.reply(&first, true).is_none());
        assert!(a.reply(&first, true).is_some());
    }

    #[test]
    fn items_become_claude_lines() {
        let mut s = Session::default();
        let started = s.handle(&json!({"method": "item/started", "params": {"item": {"type": "commandExecution", "id": "i1", "command": "ls", "aggregatedOutput": null, "exitCode": null}}}));
        assert_eq!(started.lines[0]["message"]["content"][0], json!({"type": "tool_use", "id": "i1", "name": "Bash", "input": {"command": "ls"}}));
        let done = s.handle(&json!({"method": "item/completed", "params": {"item": {"type": "commandExecution", "id": "i1", "command": "ls", "aggregatedOutput": "a.luau\n", "exitCode": 1}}}));
        assert_eq!(
            done.lines[0]["message"]["content"][0],
            json!({"type": "tool_result", "tool_use_id": "i1", "content": "a.luau\n", "is_error": true})
        );
        let patch = s.handle(&json!({"method": "item/completed", "params": {"item": {"type": "fileChange", "id": "i2", "changes": [], "status": "completed"}}}));
        assert_eq!(patch.lines[0]["message"]["content"][0]["content"], "Applied.");
        let mcp = s.handle(&json!({"method": "item/started", "params": {"item": {"type": "mcpToolCall", "id": "i4", "server": "roblox", "tool": "execute_luau", "arguments": {"studio_id": "s1"}}}}));
        assert_eq!(mcp.lines[0]["message"]["content"][0]["name"], "mcp__roblox__execute_luau");
        assert_eq!(mcp.lines[0]["message"]["content"][0]["input"], json!({"studio_id": "s1"}));
        let text = s.handle(&json!({"method": "item/completed", "params": {"item": {"type": "agentMessage", "id": "i5", "text": "Feito."}}}));
        assert_eq!(text.lines[0]["message"]["content"][0], json!({"type": "text", "text": "Feito."}));
        let plan = s.handle(&json!({"method": "item/completed", "params": {"item": {"type": "plan", "id": "i6", "text": "1. A"}}}));
        assert_eq!(plan.lines[0]["message"]["content"][0]["text"], "**Plan**\n\n1. A");
        let end = s.handle(&json!({"method": "turn/completed", "params": {"turn": {"id": "u1", "status": "failed", "error": {"message": "cota"}}}}));
        assert_eq!(end.lines[0]["type"], "result");
        assert_eq!(end.lines[0]["is_error"], true);
        assert_eq!(end.lines[0]["result"], "cota");
        let ok = s.handle(&json!({"method": "turn/completed", "params": {"turn": {"id": "u2", "status": "completed", "error": null}}}));
        assert_eq!(ok.lines[0]["is_error"], false);
    }

    #[test]
    fn token_usage_becomes_a_usage_line() {
        let mut s = Session::default();
        let h = s.handle(&json!({"method": "thread/tokenUsage/updated", "params": {"tokenUsage": {
            "total": {"totalTokens": 1500}, "last": {"totalTokens": 900}, "modelContextWindow": 272000
        }}}));
        assert_eq!(h.lines, vec![json!({"type": "fluw_usage", "contextTokens": 900, "contextWindow": 272_000})]);
        let again = s.handle(&json!({"method": "thread/tokenUsage/updated", "params": {"tokenUsage": {"last": {"totalTokens": 1000}}}}));
        assert_eq!(again.lines[0]["contextWindow"], 272_000);
    }

    #[test]
    fn interrupt_waits_for_the_turn_id() {
        let mut s = Session::default();
        with_thread(&mut s);
        let ask = s.say("a", &[]).remove(0);
        assert_eq!(s.interrupt(), None);
        let h = s.handle(&json!({"id": ask["id"], "result": {"turn": {"id": "u1"}}}));
        assert_eq!(h.send[0]["method"], "turn/interrupt");
        assert_eq!(h.send[0]["params"], json!({"threadId": "th1", "turnId": "u1"}));

        let mut s = Session::default();
        with_thread(&mut s);
        s.say("a", &[]);
        s.handle(&json!({"method": "turn/started", "params": {"turn": {"id": "u2"}}}));
        assert_eq!(s.interrupt().unwrap()["params"]["turnId"], "u2");
        s.handle(&json!({"method": "turn/completed", "params": {"turn": {"id": "u2", "status": "interrupted"}}}));
        assert_eq!(s.interrupt(), None);
    }

    #[test]
    fn rate_limits_ride_on_the_open_session() {
        let mut s = Session::default();
        let init = s.start(Path::new("C:/w"), None);
        s.handle(&json!({"id": init["id"], "result": {}}));
        let read = s.read_limits();
        assert_eq!(read["method"], "account/rateLimits/read");
        let answer = json!({"id": read["id"], "result": {"rateLimits": {"planType": "plus"}}});
        let h = s.handle(&answer);
        assert_eq!(h.limits, Some(answer));
        assert!(h.lines.is_empty() && h.send.is_empty());
        let update = json!({"method": "account/rateLimits/updated", "params": {"rateLimits": {"limitId": "codex", "primary": {"usedPercent": 30}}}});
        assert_eq!(s.handle(&update).limits, Some(update));
    }

    #[test]
    fn files_become_local_image_and_mention_items() {
        let mut s = Session::default();
        with_thread(&mut s);
        let files = [message("print.png"), message("notas.txt")];
        assert_eq!(
            s.say("", &files)[0]["params"]["input"],
            json!([
                {"type": "localImage", "path": "C:/a/print.png"},
                {"type": "mention", "name": "notas.txt", "path": "C:/a/notas.txt"}
            ])
        );
        assert_eq!(s.say("veja", &files[..1])[0]["params"]["input"][0], json!({"type": "text", "text": "veja", "text_elements": []}));
    }

    #[test]
    fn model_list_orders_default_first_and_hides_hidden() {
        let result = json!({"data": [
            {"id": "b", "model": "b", "displayName": "B", "hidden": false, "supportedReasoningEfforts": [{"reasoningEffort": "low"}, {"reasoningEffort": "high"}]},
            {"id": "h", "model": "h", "hidden": true},
            {"id": "a", "model": "a", "displayName": "", "isDefault": true, "supportedReasoningEfforts": []}
        ], "nextCursor": null});
        assert_eq!(
            models_of(&result),
            vec![
                CodexModel { id: "a".into(), label: "a".into(), efforts: vec![] },
                CodexModel { id: "b".into(), label: "B".into(), efforts: vec!["low".into(), "high".into()] },
            ]
        );
    }

    #[test]
    fn find_prefers_env_then_path() {
        let dir = tempfile::tempdir().unwrap();
        let env = dir.path().join("env-codex");
        std::fs::write(&env, "x").unwrap();
        let bin = dir.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let name = if cfg!(windows) { "codex.cmd" } else { "codex" };
        std::fs::write(bin.join(name), "x").unwrap();
        let path_var = std::env::join_paths([&bin]).unwrap();
        assert_eq!(find(Some(env.clone()), Some(&path_var)), Some(env));
        assert_eq!(find(Some(dir.path().join("none")), Some(&path_var)), Some(bin.join(name)));
        assert_eq!(find(None, None), None);
    }

    #[test]
    fn approval_policy_per_mode() {
        assert_eq!(approval_for("default"), "untrusted");
        assert_eq!(["acceptEdits", "plan", "auto"].map(approval_for), ["on-request"; 3]);
    }
}
