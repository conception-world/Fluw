use crate::process;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(10);
const PROTOCOL: &str = "2025-06-18";
const GONE: &str = "The Studio MCP closed.";
const SLOW: &str = "The Studio MCP didn't respond in 10 s.";

pub struct Mcp {
    child: Child,
    stdin: ChildStdin,
    lines: Receiver<String>,
    next: u64,
}

impl Mcp {
    pub fn start(mut cmd: Command) -> Result<Self, String> {
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Couldn't start the Studio MCP: {e}"))?;
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            process::kill_tree(child.id());
            let _ = child.kill();
            let _ = child.wait();
            return Err(GONE.into());
        };
        let (tx, lines) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        let mut mcp = Self { child, stdin, lines, next: 0 };
        mcp.request(
            "initialize",
            json!({"protocolVersion": PROTOCOL, "capabilities": {}, "clientInfo": {"name": "fluw", "version": env!("CARGO_PKG_VERSION")}}),
        )?;
        mcp.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))?;
        Ok(mcp)
    }

    fn send(&mut self, msg: &Value) -> Result<(), String> {
        writeln!(self.stdin, "{msg}").and_then(|_| self.stdin.flush()).map_err(|_| GONE.to_string())
    }

    fn request(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.next += 1;
        let id = json!(self.next);
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))?;
        let end = Instant::now() + WAIT;
        loop {
            let line = self.lines.recv_timeout(end.saturating_duration_since(Instant::now())).map_err(|e| match e {
                RecvTimeoutError::Timeout => SLOW.to_string(),
                RecvTimeoutError::Disconnected => GONE.to_string(),
            })?;
            let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
            if msg["id"] != id {
                continue;
            }
            if let Some(error) = msg.get("error") {
                return Err(error["message"].as_str().unwrap_or("error with no message").to_string());
            }
            return Ok(msg["result"].clone());
        }
    }

    pub fn call(&mut self, tool: &str, args: Value) -> Result<Value, String> {
        self.request("tools/call", json!({"name": tool, "arguments": args}))
    }
}

impl Drop for Mcp {
    fn drop(&mut self) {
        process::kill_tree(self.child.id());
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
