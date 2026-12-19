use super::daemon::VERSION;
use serde_json::{json, Value};
use std::io::ErrorKind;
use std::net::{SocketAddr, TcpStream};
use std::sync::mpsc::Receiver;
use std::thread;
use std::time::{Duration, Instant};
use tungstenite::{Message, WebSocket};

const READ_TICK: Duration = Duration::from_millis(200);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
const FIRST_WAIT: Duration = Duration::from_secs(1);
const MAX_WAIT: Duration = Duration::from_secs(8);
const PROBE_TIMEOUT: Duration = Duration::from_millis(1500);
const PROBE_CONNECT: Duration = Duration::from_millis(500);
const AUTH_WAIT: Duration = Duration::from_millis(600);

pub trait Host {
    fn alive(&self) -> bool;
    fn connected(&self, up: bool);
    fn authed(&self);
    fn pick_folder(&self, prompt: &str) -> Option<String>;
    fn open_project(&self, path: &str);
}

enum Step {
    Stop,
    Lost,
    Rejected(String),
}

pub fn hello(token: &str) -> String {
    json!({"type": "hello", "version": VERSION, "role": "extension", "studio_snapshot": [], "auth_token": token}).to_string()
}

fn connect(port: u16, token: &str) -> Result<WebSocket<TcpStream>, String> {
    let stream = TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], port)), CONNECT_TIMEOUT)
        .map_err(|e| e.to_string())?;
    stream.set_read_timeout(Some(CONNECT_TIMEOUT)).map_err(|e| e.to_string())?;
    let (mut ws, _) = tungstenite::client(format!("ws://127.0.0.1:{port}/"), stream).map_err(|e| e.to_string())?;
    ws.get_ref().set_read_timeout(Some(READ_TICK)).map_err(|e| e.to_string())?;
    ws.send(Message::text(hello(token))).map_err(|e| e.to_string())?;
    Ok(ws)
}

fn handle(ws: &mut WebSocket<TcpStream>, text: &str, host: &impl Host) -> Option<Step> {
    let msg: Value = serde_json::from_str(text).ok()?;
    match msg["type"].as_str()? {
        "auth_rejected" => Some(Step::Rejected(msg["reason"].as_str().unwrap_or("token rejected").to_string())),
        "pick_folder_request" => {
            let path = host.pick_folder(msg["prompt"].as_str().unwrap_or_default());
            let reply = json!({"type": "pick_folder_response", "request_id": msg["request_id"], "path": path});
            ws.send(Message::text(reply.to_string())).err().map(|_| Step::Lost)
        }
        "open_project_request" => {
            if let Some(path) = msg["path"].as_str() {
                host.open_project(path);
            }
            None
        }
        _ => None,
    }
}

fn serve(ws: &mut WebSocket<TcpStream>, outbox: &Receiver<String>, host: &impl Host) -> Step {
    let mut authed = false;
    loop {
        if !host.alive() {
            let _ = ws.close(None);
            return Step::Stop;
        }
        while let Ok(text) = outbox.try_recv() {
            if ws.send(Message::text(text)).is_err() {
                return Step::Lost;
            }
        }
        match ws.read() {
            Ok(msg) if msg.is_text() => match msg.to_text().ok().and_then(|text| handle(ws, text, host)) {
                Some(step) => return step,
                None if !authed => {
                    authed = true;
                    host.authed();
                }
                None => {}
            },
            Ok(Message::Close(_)) => return Step::Lost,
            Ok(_) => {}
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(_) => return Step::Lost,
        }
    }
}

pub fn shutdown(port: u16, token: &str) -> bool {
    let Ok(mut ws) = connect(port, token) else { return false };
    let deadline = Instant::now() + AUTH_WAIT;
    while Instant::now() < deadline {
        match ws.read() {
            Ok(msg) if msg.to_text().is_ok_and(|t| t.contains("\"auth_rejected\"")) => return false,
            Ok(msg) if msg.to_text().is_ok_and(|t| t.contains("\"auth_ok\"")) => break,
            Ok(Message::Close(_)) => return false,
            Ok(_) => {}
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => break,
            Err(_) => return false,
        }
    }
    let sent = ws.send(Message::text(json!({"type": "shutdown"}).to_string())).is_ok();
    let _ = ws.close(None);
    let _ = ws.flush();
    sent
}

pub struct Daemon {
    pub project_root: String,
    pub plugin_connected: bool,
}

pub fn plugin_connected(port: u16) -> bool {
    discover(port).is_some_and(|d| d.plugin_connected)
}

pub fn discover(port: u16) -> Option<Daemon> {
    let stream = TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], port)), PROBE_CONNECT).ok()?;
    stream.set_write_timeout(Some(PROBE_TIMEOUT)).ok()?;
    stream.set_read_timeout(Some(PROBE_TIMEOUT)).ok()?;
    let (mut ws, _) = tungstenite::client(format!("ws://127.0.0.1:{port}/"), stream).ok()?;
    let hello = json!({"type": "hello", "version": VERSION, "role": "discover"});
    ws.send(Message::text(hello.to_string())).ok()?;
    let deadline = Instant::now() + PROBE_TIMEOUT;
    loop {
        let left = deadline.checked_duration_since(Instant::now()).filter(|d| !d.is_zero())?;
        ws.get_ref().set_read_timeout(Some(left)).ok()?;
        let msg = ws.read().ok()?;
        if !msg.is_text() {
            continue;
        }
        let value: Value = serde_json::from_str(msg.to_text().ok()?).ok()?;
        let _ = ws.close(None);
        return (value["type"] == "daemon_info").then(|| Daemon {
            project_root: value["project_root"].as_str().unwrap_or_default().to_string(),
            plugin_connected: value["plugin_connected"].as_bool().unwrap_or(false),
        });
    }
}

fn pause(host: &impl Host, wait: Duration) {
    let end = Instant::now() + wait;
    while host.alive() && Instant::now() < end {
        thread::sleep(Duration::from_millis(100));
    }
}

pub fn run(port: u16, token: &str, outbox: &Receiver<String>, host: &impl Host) -> Option<String> {
    let mut wait = FIRST_WAIT;
    while host.alive() {
        match connect(port, token) {
            Ok(mut ws) => {
                wait = FIRST_WAIT;
                host.connected(true);
                let step = serve(&mut ws, outbox, host);
                host.connected(false);
                match step {
                    Step::Stop => return None,
                    Step::Rejected(reason) => return Some(reason),
                    Step::Lost => {}
                }
            }
            Err(_) => {}
        }
        pause(host, wait);
        wait = (wait * 2).min(MAX_WAIT);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{mpsc, Arc, Mutex};
    use std::thread;

    #[derive(Default)]
    struct TestHost {
        alive: AtomicBool,
        ups: Mutex<Vec<bool>>,
        opened: Mutex<Vec<String>>,
        answer: Option<String>,
        authed: std::sync::atomic::AtomicUsize,
    }

    impl Host for TestHost {
        fn alive(&self) -> bool {
            self.alive.load(Ordering::SeqCst)
        }
        fn connected(&self, up: bool) {
            self.ups.lock().unwrap().push(up);
        }
        fn authed(&self) {
            self.authed.fetch_add(1, Ordering::SeqCst);
        }
        fn pick_folder(&self, _prompt: &str) -> Option<String> {
            self.answer.clone()
        }
        fn open_project(&self, path: &str) {
            self.opened.lock().unwrap().push(path.to_string());
        }
    }

    fn host(answer: Option<&str>) -> Arc<TestHost> {
        let host = TestHost { answer: answer.map(str::to_string), ..Default::default() };
        host.alive.store(true, Ordering::SeqCst);
        Arc::new(host)
    }

    fn server(script: impl FnOnce(&mut tungstenite::WebSocket<std::net::TcpStream>) + Send + 'static) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut ws = tungstenite::accept(stream).unwrap();
            script(&mut ws);
        });
        port
    }

    fn next(ws: &mut tungstenite::WebSocket<std::net::TcpStream>) -> Value {
        loop {
            let msg = ws.read().unwrap();
            if msg.is_text() {
                return serde_json::from_str(msg.to_text().unwrap()).unwrap();
            }
        }
    }

    #[test]
    fn hello_carries_role_version_and_token() {
        let hello: Value = serde_json::from_str(&hello("abc")).unwrap();
        assert_eq!(
            hello,
            json!({"type": "hello", "version": crate::yeet::daemon::VERSION, "role": "extension", "studio_snapshot": [], "auth_token": "abc"})
        );
    }

    #[test]
    fn sends_hello_then_outbox_and_stops_when_not_alive() {
        let (seen_tx, seen_rx) = mpsc::channel();
        let port = server(move |ws| {
            seen_tx.send(next(ws)).unwrap();
            seen_tx.send(next(ws)).unwrap();
            let _ = ws.read();
        });
        let (out_tx, out_rx) = mpsc::channel();
        out_tx.send(json!({"type": "bulk_sync_from_ide_request"}).to_string()).unwrap();
        let h = host(None);
        let runner = {
            let h = h.clone();
            thread::spawn(move || run(port, "tok", &out_rx, &*h))
        };
        assert_eq!(seen_rx.recv().unwrap()["auth_token"], "tok");
        assert_eq!(seen_rx.recv().unwrap()["type"], "bulk_sync_from_ide_request");
        h.alive.store(false, Ordering::SeqCst);
        assert_eq!(runner.join().unwrap(), None);
        assert_eq!(h.ups.lock().unwrap().first(), Some(&true));
        assert_eq!(h.ups.lock().unwrap().last(), Some(&false));
    }

    #[test]
    fn answers_pick_folder_and_forwards_open_project() {
        let (seen_tx, seen_rx) = mpsc::channel();
        let port = server(move |ws| {
            next(ws);
            ws.send(tungstenite::Message::text(json!({"type": "pick_folder_request", "request_id": "r1", "prompt": "Pasta"}).to_string())).unwrap();
            seen_tx.send(next(ws)).unwrap();
            ws.send(tungstenite::Message::text(json!({"type": "open_project_request", "path": "C:/outro"}).to_string())).unwrap();
            let _ = ws.read();
        });
        let (_out_tx, out_rx) = mpsc::channel::<String>();
        let h = host(Some("C:/escolhida"));
        let runner = {
            let h = h.clone();
            thread::spawn(move || run(port, "tok", &out_rx, &*h))
        };
        assert_eq!(
            seen_rx.recv().unwrap(),
            json!({"type": "pick_folder_response", "request_id": "r1", "path": "C:/escolhida"})
        );
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while h.opened.lock().unwrap().is_empty() && std::time::Instant::now() < deadline {
            thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(*h.opened.lock().unwrap(), ["C:/outro"]);
        h.alive.store(false, Ordering::SeqCst);
        runner.join().unwrap();
    }

    #[test]
    fn cancelled_pick_folder_still_answers_with_null() {
        let (seen_tx, seen_rx) = mpsc::channel();
        let port = server(move |ws| {
            next(ws);
            ws.send(tungstenite::Message::text(json!({"type": "pick_folder_request", "request_id": "r2", "prompt": ""}).to_string())).unwrap();
            seen_tx.send(next(ws)).unwrap();
            let _ = ws.read();
        });
        let (_out_tx, out_rx) = mpsc::channel::<String>();
        let h = host(None);
        let runner = {
            let h = h.clone();
            thread::spawn(move || run(port, "tok", &out_rx, &*h))
        };
        assert_eq!(seen_rx.recv().unwrap(), json!({"type": "pick_folder_response", "request_id": "r2", "path": null}));
        h.alive.store(false, Ordering::SeqCst);
        runner.join().unwrap();
    }

    #[test]
    fn auth_rejected_ends_the_session_with_the_reason() {
        let port = server(|ws| {
            next(ws);
            ws.send(tungstenite::Message::text(json!({"type": "auth_rejected", "reason": "auth token mismatch"}).to_string())).unwrap();
            let _ = ws.read();
        });
        let (_out_tx, out_rx) = mpsc::channel::<String>();
        let h = host(None);
        assert_eq!(run(port, "errado", &out_rx, &*h), Some("auth token mismatch".into()));
        assert_eq!(h.authed.load(Ordering::SeqCst), 0);
    }

    fn authed_after(frames: Vec<Value>, hold: Duration) -> Arc<TestHost> {
        let port = server(move |ws| {
            next(ws);
            for frame in frames {
                ws.send(tungstenite::Message::text(frame.to_string())).unwrap();
            }
            thread::sleep(hold);
            let _ = ws.read();
        });
        let (_out_tx, out_rx) = mpsc::channel::<String>();
        let h = host(None);
        let runner = {
            let h = h.clone();
            thread::spawn(move || run(port, "tok", &out_rx, &*h))
        };
        thread::sleep(Duration::from_millis(600));
        h.alive.store(false, Ordering::SeqCst);
        runner.join().unwrap();
        h
    }

    #[test]
    fn auth_ok_marks_the_channel_authed_once() {
        let h = authed_after(vec![json!({"type": "auth_ok"}), json!({"type": "log"})], Duration::ZERO);
        assert_eq!(h.authed.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn an_old_daemon_counts_as_authed_on_its_first_frame_not_on_the_open_socket() {
        assert_eq!(authed_after(vec![], Duration::from_millis(800)).authed.load(Ordering::SeqCst), 0);
        assert_eq!(authed_after(vec![json!({"type": "log"})], Duration::ZERO).authed.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn plugin_probe_reads_daemon_info() {
        for (reply, expected) in [
            (json!({"type": "daemon_info", "plugin_connected": true}), true),
            (json!({"type": "daemon_info", "plugin_connected": false}), false),
            (json!({"type": "other"}), false),
        ] {
            let port = server(move |ws| {
                assert_eq!(next(ws)["role"], "discover");
                ws.send(tungstenite::Message::text(reply.to_string())).unwrap();
                let _ = ws.read();
            });
            assert_eq!(plugin_connected(port), expected);
        }
        let closed = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        assert!(!plugin_connected(closed));
    }

    #[test]
    fn a_daemon_that_never_answers_the_handshake_times_out() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (hold_tx, hold_rx) = mpsc::channel::<()>();
        thread::spawn(move || {
            let held: Vec<_> = listener.incoming().take(2).flatten().collect();
            let _ = hold_rx.recv();
            drop(held);
        });
        let start = Instant::now();
        assert!(discover(port).is_none());
        assert!(start.elapsed() < Duration::from_secs(4));
        let start = Instant::now();
        assert!(connect(port, "tok").is_err());
        assert!(start.elapsed() < Duration::from_secs(5));
        drop(hold_tx);
    }

    #[test]
    fn reconnects_after_the_socket_drops() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (seen_tx, seen_rx) = mpsc::channel();
        thread::spawn(move || {
            for _ in 0..2 {
                let (stream, _) = listener.accept().unwrap();
                let mut ws = tungstenite::accept(stream).unwrap();
                seen_tx.send(next(&mut ws)["type"].clone()).unwrap();
            }
        });
        let (_out_tx, out_rx) = mpsc::channel::<String>();
        let h = host(None);
        let runner = {
            let h = h.clone();
            thread::spawn(move || run(port, "tok", &out_rx, &*h))
        };
        let wait = std::time::Duration::from_secs(10);
        assert_eq!(seen_rx.recv_timeout(wait).unwrap(), "hello");
        assert_eq!(seen_rx.recv_timeout(wait).unwrap(), "hello");
        h.alive.store(false, Ordering::SeqCst);
        assert_eq!(runner.join().unwrap(), None);
    }
}
