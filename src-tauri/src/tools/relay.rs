use super::Endpoint;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

pub const LIMIT: u64 = 8 * 1024 * 1024;
const REQUEST_WAIT: Duration = Duration::from_secs(10);
const AUTH_WAIT: Duration = Duration::from_secs(5);
const MAX_OPEN: usize = 64;

pub type Handler = Arc<dyn Fn(&str, &str, &Value) -> Result<String, String> + Send + Sync>;

static CURRENT: OnceLock<Endpoint> = OnceLock::new();

pub fn current() -> Option<Endpoint> {
    CURRENT.get().cloned()
}

pub fn publish(endpoint: Endpoint) {
    let _ = CURRENT.set(endpoint);
}

fn token() -> String {
    crate::formats::random_bytes::<32>().iter().map(|b| format!("{b:02x}")).collect()
}

pub fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

pub fn start(handler: Handler) -> std::io::Result<Endpoint> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let endpoint = Endpoint { port: listener.local_addr()?.port(), token: token() };
    let secret = endpoint.token.clone();
    let open = Arc::new(AtomicUsize::new(0));
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            if open.fetch_add(1, Ordering::SeqCst) >= MAX_OPEN {
                open.fetch_sub(1, Ordering::SeqCst);
                continue;
            }
            let (secret, handler, open) = (secret.clone(), handler.clone(), open.clone());
            std::thread::spawn(move || {
                serve(stream, &secret, handler.as_ref());
                open.fetch_sub(1, Ordering::SeqCst);
            });
        }
    });
    Ok(endpoint)
}

fn prefix(secret: &str) -> String {
    format!("{{\"token\":\"{secret}\"")
}

fn read_by(stream: &mut TcpStream, buf: &mut [u8], deadline: Instant) -> bool {
    let mut got = 0;
    while got < buf.len() {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() || stream.set_read_timeout(Some(left)).is_err() {
            return false;
        }
        match stream.read(&mut buf[got..]) {
            Ok(0) | Err(_) => return false,
            Ok(n) => got += n,
        }
    }
    true
}

fn serve(mut stream: TcpStream, secret: &str, handler: &(dyn Fn(&str, &str, &Value) -> Result<String, String> + Send + Sync)) {
    let expected = prefix(secret);
    let mut head = vec![0u8; expected.len()];
    if !read_by(&mut stream, &mut head, Instant::now() + AUTH_WAIT) || !same(&String::from_utf8_lossy(&head), &expected) {
        return;
    }
    if stream.set_read_timeout(Some(REQUEST_WAIT)).is_err() {
        return;
    }
    let Ok(reader) = stream.try_clone() else { return };
    let mut line = expected;
    if BufReader::new(reader).take(LIMIT).read_line(&mut line).is_err() {
        return;
    }
    let Ok(request) = serde_json::from_str::<Value>(line.trim()) else { return };
    if !same(request["token"].as_str().unwrap_or_default(), secret) {
        return;
    }
    let chat = request["chat"].as_str().unwrap_or_default();
    let tool = request["tool"].as_str().unwrap_or_default();
    let args = request.get("args").cloned().unwrap_or_else(|| json!({}));
    let (ok, text) = match handler(chat, tool, &args) {
        Ok(text) => (true, text),
        Err(text) => (false, text),
    };
    let _ = writeln!(stream, "{}", json!({"ok": ok, "text": text}));
    let _ = stream.flush();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::{mcp, MCP_FILE};

    fn echo() -> Handler {
        Arc::new(|chat, tool, args| if tool == "fail" { Err("it failed".into()) } else { Ok(format!("{chat}|{tool}|{args}")) })
    }

    #[test]
    fn the_token_is_checked_before_the_body_is_read_and_slow_clients_are_dropped() {
        let endpoint = start(echo()).unwrap();
        let mut slow = TcpStream::connect(("127.0.0.1", endpoint.port)).unwrap();
        slow.write_all(b"{\"tok").unwrap();
        let started = Instant::now();
        let mut answer = String::new();
        slow.read_to_string(&mut answer).unwrap();
        assert_eq!(answer, "");
        assert!(started.elapsed() < Duration::from_secs(8));
        let mut wrong = TcpStream::connect(("127.0.0.1", endpoint.port)).unwrap();
        let fake = format!("{{\"token\":\"{}\"", "f".repeat(64));
        wrong.write_all(fake.as_bytes()).unwrap();
        let _ = wrong.write_all(&vec![b' '; 1024 * 1024]);
        let mut answer = String::new();
        let _ = wrong.read_to_string(&mut answer);
        assert_eq!(answer, "");
    }

    #[test]
    fn tokens_are_random_and_compared_whole() {
        assert_ne!(token(), token());
        assert_eq!(token().len(), 64);
        assert!(same("abc", "abc"));
        assert!(!same("abc", "abd") && !same("abc", "ab") && !same("", "a"));
    }

    #[test]
    fn the_mcp_side_reaches_the_relay_with_the_file_token() {
        let endpoint = start(echo()).unwrap();
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(MCP_FILE), json!({"port": endpoint.port, "token": endpoint.token}).to_string()).unwrap();
        let got = mcp::forward(dir.path(), "note_read", &json!({"path": "Notes/a.md"})).unwrap();
        assert_eq!(got, format!("{}|note_read|{{\"path\":\"Notes/a.md\"}}", dir.path().to_string_lossy()));
        assert_eq!(mcp::forward(dir.path(), "fail", &json!({})), Err("it failed".into()));
    }

    #[test]
    fn a_wrong_token_is_closed_without_an_answer() {
        let endpoint = start(echo()).unwrap();
        for bad in [json!({"token": "wrong", "chat": "c", "tool": "t", "args": {}}), json!({"chat": "c", "tool": "t"}), json!("x")] {
            let mut stream = TcpStream::connect(("127.0.0.1", endpoint.port)).unwrap();
            writeln!(stream, "{bad}").unwrap();
            let mut answer = String::new();
            stream.read_to_string(&mut answer).unwrap();
            assert_eq!(answer, "", "{bad}");
        }
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(MCP_FILE), json!({"port": endpoint.port, "token": "0".repeat(64)}).to_string()).unwrap();
        assert_eq!(mcp::forward(dir.path(), "note_read", &json!({})), Err(mcp::OFFLINE.into()));
    }
}
