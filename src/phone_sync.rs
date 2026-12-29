//! Lightweight zero-Tokio LAN HTTP server for phone-to-PC text/link sync over Wi-Fi.
//! Uses ~200 KB of memory on a single background thread when enabled.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct SyncMessage {
    pub id: String,
    pub from_phone: bool,
    pub text: String,
    pub time: String,
}

pub struct PhoneSyncServer {
    running: Arc<AtomicBool>,
    pub port: u16,
    pub token: String,
    pub messages: Arc<Mutex<Vec<SyncMessage>>>,
}

impl PhoneSyncServer {
    pub fn start(port: u16, token: String) -> Result<Self, String> {
        let listener =
            TcpListener::bind(("0.0.0.0", port)).map_err(|e| format!("پورت {port} باز نشد: {e}"))?;
        listener
            .set_nonblocking(true)
            .map_err(|e| e.to_string())?;

        let running = Arc::new(AtomicBool::new(true));
        let messages: Arc<Mutex<Vec<SyncMessage>>> = Arc::new(Mutex::new(Vec::new()));

        let run_flag = Arc::clone(&running);
        let msg_store = Arc::clone(&messages);
        let auth_token = token.clone();

        thread::Builder::new()
            .name("mizkar-phone-sync".into())
            .spawn(move || {
                while run_flag.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let _ = handle_client(stream, &auth_token, &msg_store);
                        }
                        Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(80));
                        }
                        Err(_) => {
                            thread::sleep(Duration::from_millis(120));
                        }
                    }
                }
            })
            .map_err(|e| e.to_string())?;

        Ok(Self {
            running,
            port,
            token,
            messages,
        })
    }

    pub fn push_from_pc(&self, text: String) {
        if let Ok(mut list) = self.messages.lock() {
            list.insert(
                0,
                SyncMessage {
                    id: format!("{}", chrono::Local::now().timestamp_millis()),
                    from_phone: false,
                    text,
                    time: chrono::Local::now().format("%H:%M").to_string(),
                },
            );
            list.truncate(40);
        }
    }

    pub fn stop(&self) {
        self.running.store(false, Ordering::SeqCst);
    }
}

impl Drop for PhoneSyncServer {
    fn drop(&mut self) {
        self.stop();
    }
}

fn handle_client(
    mut stream: TcpStream,
    token: &str,
    store: &Arc<Mutex<Vec<SyncMessage>>>,
) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    let mut buf = [0u8; 8192];
    let n = stream.read(&mut buf)?;
    if n == 0 {
        return Ok(());
    }
    let req = String::from_utf8_lossy(&buf[..n]);
    let mut lines = req.lines();
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("GET");
    let target = parts.next().unwrap_or("/");

    if !target.contains(&format!("token={token}")) {
        return send_response(
            &mut stream,
            "403 Forbidden",
            "text/plain; charset=utf-8",
            "توکن نامعتبر است.",
        );
    }

    if method == "POST" && target.starts_with("/api/send") {
        let body = req.split("\r\n\r\n").nth(1).unwrap_or("").trim();
        let text = if let Ok(v) = serde_json::from_str::<serde_json::Value>(body) {
            v.get("text")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .trim()
                .to_string()
        } else {
            body.to_string()
        };
        if !text.is_empty() {
            if let Ok(mut list) = store.lock() {
                list.insert(
                    0,
                    SyncMessage {
                        id: format!("{}", chrono::Local::now().timestamp_millis()),
                        from_phone: true,
                        text,
                        time: chrono::Local::now().format("%H:%M").to_string(),
                    },
                );
                list.truncate(40);
            }
        }
        return send_response(
            &mut stream,
            "200 OK",
            "application/json; charset=utf-8",
            r#"{"ok":true}"#,
        );
    }

    if method == "GET" && target.starts_with("/api/items") {
        let json = if let Ok(list) = store.lock() {
            let arr: Vec<serde_json::Value> = list
                .iter()
                .map(|m| {
                    serde_json::json!({
                        "id": m.id,
                        "fromPhone": m.from_phone,
                        "text": m.text,
                        "time": m.time,
                    })
                })
                .collect();
            serde_json::to_string(&arr).unwrap_or_else(|_| "[]".to_string())
        } else {
            "[]".to_string()
        };
        return send_response(&mut stream, "200 OK", "application/json; charset=utf-8", &json);
    }

    let html = format!(
        r#"<!doctype html><html lang="fa" dir="rtl"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>میزکار — همگام‌سازی گوشی</title><style>body{{margin:0;padding:18px;font-family:Tahoma,sans-serif;background:#0b1018;color:#f8fafc}}.card{{background:#121b2b;border:1px solid #243249;border-radius:16px;padding:16px;margin-bottom:14px}}textarea{{width:100%;min-height:84px;background:#0b121e;color:#fff;border:1px solid #334155;border-radius:12px;padding:10px;box-sizing:border-box}}button{{margin-top:10px;width:100%;padding:12px;border:0;border-radius:999px;background:linear-gradient(135deg,#fb923c,#ea580c);color:#fff;font-weight:bold;font-size:15px}}.item{{padding:10px;border-bottom:1px solid #1e293b;font-size:14px}}</style></head><body><div class="card"><h3>ارسال سریع به رایانه</h3><textarea id="t" placeholder="متن یا لینک..."></textarea><button onclick="sendMsg()">ارسال به میزکار</button></div><div class="card" id="list">در حال دریافت...</div><script>const tok={:?};async function load(){{const r=await fetch('/api/items?token='+tok);const items=await r.json();document.getElementById('list').innerHTML=items.map(i=>`<div class="item"><b>${{i.fromPhone?'گوشی':'رایانه'}} (${{i.time}}):</b> ${{i.text.replace(/</g,'&lt;')}}</div>`).join('')||'موردی ثبت نشده است.';}}async function sendMsg(){{const t=document.getElementById('t');if(!t.value.trim())return;await fetch('/api/send?token='+tok,{{method:'POST',headers:{{'Content-Type':'application/json'}},body:JSON.stringify({{text:t.value}})}});t.value='';load();}}load();setInterval(load,2500);</script></body></html>"#,
        token
    );
    send_response(&mut stream, "200 OK", "text/html; charset=utf-8", &html)
}

fn send_response(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &str,
) -> std::io::Result<()> {
    let bytes = body.as_bytes();
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        bytes.len()
    );
    stream.write_all(header.as_bytes())?;
    stream.write_all(bytes)?;
    stream.flush()
}
