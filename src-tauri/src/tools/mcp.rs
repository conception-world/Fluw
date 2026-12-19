use super::{defs, relay, Endpoint, MCP_FILE};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];
pub const OFFLINE: &str = "Fluw isn't open.";
const CONNECT_WAIT: Duration = Duration::from_secs(3);
// AVISO: must stay at or below TOOL_TIMEOUT_MS in agent/launch.rs, or the agent gives up while this process still waits
const CALL_WAIT: Duration = Duration::from_secs(super::ASK_WAIT.as_secs() + 60);

pub type Call = Arc<dyn Fn(&str, &Value) -> Result<String, String> + Send + Sync>;

fn reply(id: Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

pub fn call_result(outcome: Result<String, String>) -> Value {
    let (text, error) = match outcome {
        Ok(text) => (text, false),
        Err(text) => (text, true),
    };
    json!({"content": [{"type": "text", "text": text}], "isError": error})
}

pub fn handle(msg: &Value) -> Option<Value> {
    let id = msg.get("id")?.clone();
    Some(match msg["method"].as_str().unwrap_or_default() {
        "initialize" => {
            let asked = msg["params"]["protocolVersion"].as_str().unwrap_or_default();
            let version = VERSIONS.iter().copied().find(|v| *v == asked).unwrap_or(VERSIONS[0]);
            reply(
                id,
                json!({
                    "protocolVersion": version,
                    "capabilities": {"tools": {}},
                    "serverInfo": {"name": super::NAME, "version": env!("CARGO_PKG_VERSION")},
                    "instructions": defs::INSTRUCTIONS
                }),
            )
        }
        "ping" => reply(id, json!({})),
        "tools/list" => reply(id, json!({"tools": defs::tools()})),
        _ => json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": "Unknown method."}}),
    })
}

fn send(output: &Mutex<impl Write>, value: &Value) {
    let mut out = output.lock().unwrap_or_else(|e| e.into_inner());
    let _ = writeln!(out, "{value}");
    let _ = out.flush();
}

pub fn serve<W: Write + Send + 'static>(input: impl BufRead, output: W, call: Call) {
    let output = Arc::new(Mutex::new(output));
    let mut calls = Vec::new();
    for line in input.lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let Ok(msg) = serde_json::from_str::<Value>(&line) else {
            send(&output, &json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": "Invalid JSON."}}));
            continue;
        };
        if msg["method"] == "tools/call" {
            let Some(id) = msg.get("id").cloned() else { continue };
            let (output, call) = (output.clone(), call.clone());
            calls.push(std::thread::spawn(move || {
                let name = msg["params"]["name"].as_str().unwrap_or_default();
                let args = msg["params"].get("arguments").cloned().unwrap_or_else(|| json!({}));
                send(&output, &reply(id, call_result(call(name, &args))));
            }));
            continue;
        }
        if let Some(answer) = handle(&msg) {
            send(&output, &answer);
        }
    }
    for call in calls {
        let _ = call.join();
    }
}

pub fn read_endpoint(dir: &Path) -> Option<Endpoint> {
    let text = std::fs::read_to_string(dir.join(MCP_FILE)).ok()?;
    let value: Value = serde_json::from_str(&text).ok()?;
    Some(Endpoint { port: u16::try_from(value["port"].as_u64()?).ok()?, token: value["token"].as_str()?.to_string() })
}

pub fn forward(dir: &Path, tool: &str, args: &Value) -> Result<String, String> {
    let endpoint = read_endpoint(dir).ok_or(OFFLINE)?;
    let offline = |_| OFFLINE.to_string();
    let mut stream = TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], endpoint.port)), CONNECT_WAIT).map_err(offline)?;
    stream.set_read_timeout(Some(CALL_WAIT)).map_err(offline)?;
    let request = json!({"token": endpoint.token, "chat": dir.to_string_lossy(), "tool": tool, "args": args});
    writeln!(stream, "{request}").map_err(offline)?;
    let mut line = String::new();
    BufReader::new(stream).take(relay::LIMIT).read_line(&mut line).map_err(offline)?;
    let answer: Value = serde_json::from_str(line.trim()).map_err(|_| OFFLINE.to_string())?;
    let text = answer["text"].as_str().unwrap_or_default().to_string();
    if answer["ok"].as_bool() == Some(true) { Ok(text) } else { Err(text) }
}

pub fn run(dir: &str) -> i32 {
    let dir = std::path::PathBuf::from(dir);
    let call: Call = Arc::new(move |tool, args| forward(&dir, tool, args));
    serve(std::io::stdin().lock(), std::io::stdout(), call);
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> Vec<String> {
        defs::tools().as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect()
    }

    #[test]
    fn initialize_lists_and_pings() {
        for asked in VERSIONS {
            let init = handle(&json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": asked}})).unwrap();
            assert_eq!(init["result"]["protocolVersion"], asked);
        }
        let init = handle(&json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2099-01-01"}})).unwrap();
        assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(init["result"]["serverInfo"]["name"], "fluw");
        assert_eq!(init["result"]["capabilities"], json!({"tools": {}}));
        assert_eq!(
            init["result"]["instructions"],
            "These tools reach the project's Workspace in Fluw: Vault and Notes (markdown), Kanban boards and Canvas boards. Read what the author points you to before you write. Every change you make shows in the chat and can be undone. To show generated images or 3D models for review, use present_images or present_model and wait for the answer."
        );
        let list = handle(&json!({"jsonrpc": "2.0", "id": "a", "method": "tools/list"})).unwrap();
        assert_eq!(list["id"], "a");
        assert_eq!(list["result"]["tools"], defs::tools());
        assert_eq!(
            names(),
            [
                "open_file", "workspace_list", "note_read", "note_write", "board_read", "board_add_card", "board_move_card", "board_update_card",
                "canvas_read", "canvas_add_node", "canvas_link", "present_images", "present_model",
            ]
        );
        let reads: Vec<String> = defs::tools().as_array().unwrap().iter().filter(|t| t["annotations"]["readOnlyHint"] == true).map(|t| t["name"].as_str().unwrap().to_string()).collect();
        assert_eq!(reads, ["workspace_list", "note_read", "board_read", "canvas_read"]);
        assert_eq!(handle(&json!({"jsonrpc": "2.0", "id": 3, "method": "ping"})).unwrap()["result"], json!({}));
        assert_eq!(handle(&json!({"jsonrpc": "2.0", "id": 4, "method": "resources/list"})).unwrap()["error"]["code"], -32601);
        assert_eq!(handle(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"})), None);
    }

    struct Shared(Arc<Mutex<Vec<u8>>>);

    impl Write for Shared {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn run_lines(input: &str, call: Call) -> Vec<Value> {
        let out = Arc::new(Mutex::new(Vec::new()));
        serve(input.as_bytes(), Shared(out.clone()), call);
        let text = String::from_utf8(out.lock().unwrap().clone()).unwrap();
        text.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }

    #[test]
    fn serves_stdio_with_calls_in_parallel() {
        let call: Call = Arc::new(|name, args| match name {
            "slow" => {
                std::thread::sleep(Duration::from_millis(300));
                Ok("slow done".into())
            }
            "note_read" => Ok(format!("read {}", args["path"].as_str().unwrap())),
            _ => Err("nope".into()),
        });
        let input = [
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2024-11-05"}}).to_string(),
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}).to_string(),
            String::new(),
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "slow"}}).to_string(),
            json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "note_read", "arguments": {"path": "Notes/a.md"}}}).to_string(),
            json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "bad"}}).to_string(),
            "{broken".to_string(),
        ]
        .join("\n");
        let lines = run_lines(&input, call);
        assert_eq!(lines.len(), 5);
        assert_eq!(lines[0]["result"]["protocolVersion"], "2024-11-05");
        assert_eq!(lines.last().unwrap()["result"]["content"][0]["text"], "slow done");
        let by = |id: i64| lines.iter().find(|l| l["id"] == id).unwrap()["result"].clone();
        assert_eq!(by(3), json!({"content": [{"type": "text", "text": "read Notes/a.md"}], "isError": false}));
        assert_eq!(by(4)["isError"], true);
        assert!(lines.iter().any(|l| l["error"]["code"] == -32700));
    }

    #[test]
    fn the_call_outlasts_the_answer_but_not_the_agent() {
        assert!(CALL_WAIT > super::super::ASK_WAIT);
        let agent = Duration::from_millis(crate::agent::launch::TOOL_TIMEOUT_MS.parse().unwrap());
        assert!(CALL_WAIT <= agent);
    }

    #[test]
    fn without_the_app_every_call_says_fluw_isnt_open() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(forward(dir.path(), "note_read", &json!({})), Err(OFFLINE.into()));
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        std::fs::write(dir.path().join(MCP_FILE), json!({"port": port, "token": "t"}).to_string()).unwrap();
        assert_eq!(forward(dir.path(), "note_read", &json!({})), Err(OFFLINE.into()));
        let dir_path = dir.path().to_path_buf();
        let call: Call = Arc::new(move |tool, args| forward(&dir_path, tool, args));
        let lines = run_lines(&json!({"jsonrpc": "2.0", "id": 9, "method": "tools/call", "params": {"name": "note_read"}}).to_string(), call);
        assert_eq!(lines[0]["result"], json!({"content": [{"type": "text", "text": "Fluw isn't open."}], "isError": true}));
    }

    #[test]
    fn forwards_one_line_with_the_token_and_the_chat() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut line = String::new();
            BufReader::new(stream.try_clone().unwrap()).read_line(&mut line).unwrap();
            writeln!(stream, "{}", json!({"ok": true, "text": "Added card"})).unwrap();
            let mut rest = Vec::new();
            let _ = stream.read_to_end(&mut rest);
            serde_json::from_str::<Value>(&line).unwrap()
        });
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(MCP_FILE), json!({"port": port, "token": "secret"}).to_string()).unwrap();
        assert_eq!(forward(dir.path(), "board_add_card", &json!({"text": "x"})), Ok("Added card".into()));
        let got = server.join().unwrap();
        assert_eq!(got["token"], "secret");
        assert!(got.to_string().starts_with("{\"token\":\"secret\""));
        assert_eq!(got["chat"], dir.path().to_string_lossy().as_ref());
        assert_eq!(got["tool"], "board_add_card");
        assert_eq!(got["args"], json!({"text": "x"}));
    }
}
