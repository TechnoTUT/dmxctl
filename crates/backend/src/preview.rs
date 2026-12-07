//! コモンズ1 の会場を想定した 3D プレビュー。dmxsim (サブモジュール dmxsim/) の画面を配信し、安全処理後の DMX 値を SSE で送る。
//!
//! dmxsim の Node サーバー server.mjs と同じ URL で応答するため、dmxsim の画面に手を加えずに利用できる。
//! Node.js も Art-Net も使わない。画面を開いていない間は `Core` に触れず、値の作成も送信もしない。
//! `127.0.0.1` のみで待ち受け、LAN には公開しない。

use dmxctl_core::engine::{Core, Shared};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

include!(concat!(env!("OUT_DIR"), "/preview_assets.rs"));

/// 値を確認する間隔。出力スレッドの 40Hz と同じ
const PUSH_INTERVAL: Duration = Duration::from_millis(25);
/// 受信状況を送る間隔。dmxsim の server.mjs と同じ
const STATUS_INTERVAL: Duration = Duration::from_secs(1);

pub struct PreviewServer {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
    shared: Arc<Counters>,
    pub port: u16,
}

#[derive(Default)]
struct Counters {
    /// 開いている `/events` の数
    clients: AtomicUsize,
    /// `Core` を借りた回数。画面を開いていない間に増えないことをテストで確認する
    reads: AtomicU64,
}

impl PreviewServer {
    pub fn start(core: Shared) -> Result<PreviewServer, String> {
        let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| format!("3D プレビューのポートを開けません: {e}"))?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let stop = Arc::new(AtomicBool::new(false));
        let shared = Arc::new(Counters::default());
        let (s2, c2) = (stop.clone(), shared.clone());
        let handle = std::thread::Builder::new()
            .name("preview".into())
            .spawn(move || {
                while !s2.load(Ordering::SeqCst) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let (core, stop, counters) = (core.clone(), s2.clone(), c2.clone());
                            let _ = std::thread::Builder::new().name("preview-conn".into()).spawn(move || serve(stream, &core, &stop, &counters, port));
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(50)),
                        Err(_) => std::thread::sleep(Duration::from_millis(200)),
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(PreviewServer { stop, handle: Some(handle), shared, port })
    }

    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}/", self.port)
    }

    /// 画面を開いている数
    pub fn clients(&self) -> usize {
        self.shared.clients.load(Ordering::SeqCst)
    }

    #[cfg(test)]
    pub(crate) fn reads(&self) -> u64 {
        self.shared.reads.load(Ordering::SeqCst)
    }
}

impl Drop for PreviewServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn serve(mut stream: TcpStream, core: &Shared, stop: &AtomicBool, counters: &Counters, port: u16) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let Some((path, host)) = read_head(&mut stream) else { return };
    // DNS rebinding で別のサイトから読まれないよう、このPC宛ての名前以外は断る
    if !host_allowed(&host, port) {
        respond(&mut stream, "403 Forbidden", "text/plain", b"forbidden");
        return;
    }
    if path == "/events" {
        counters.clients.fetch_add(1, Ordering::SeqCst);
        stream_events(&mut stream, core, stop, counters, port);
        counters.clients.fetch_sub(1, Ordering::SeqCst);
        return;
    }
    let path = if path == "/" { "/index.html" } else { path.as_str() };
    match asset(path) {
        Some(body) => respond(&mut stream, "200 OK", content_type(path), body),
        None => respond(&mut stream, "404 Not Found", "text/plain", b"not found"),
    }
}

/// 埋め込んだファイル
pub fn asset(path: &str) -> Option<&'static [u8]> {
    PREVIEW_ASSETS.iter().find(|(url, _)| *url == path).map(|(_, body)| *body)
}

fn content_type(path: &str) -> &'static str {
    match path.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json") => "application/json",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        _ => "application/octet-stream",
    }
}

fn host_allowed(host: &str, port: u16) -> bool {
    let name = host.strip_suffix(&format!(":{port}")).unwrap_or(host);
    matches!(name, "127.0.0.1" | "localhost" | "[::1]")
}

/// 要求の行と Host を読む。GET 以外と、読めない要求は None
fn read_head(stream: &mut TcpStream) -> Option<(String, String)> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 2048];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 || buf.len() > 16 * 1024 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    let head = String::from_utf8_lossy(&buf);
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split_whitespace();
    if first.next()? != "GET" {
        respond(stream, "405 Method Not Allowed", "text/plain", b"method not allowed");
        return None;
    }
    let path = first.next()?.split('?').next()?.to_string();
    let host = lines
        .filter_map(|l| l.split_once(':'))
        .find(|(k, _)| k.trim().eq_ignore_ascii_case("host"))
        .map(|(_, v)| v.trim().to_string())
        .unwrap_or_default();
    Some((path, host))
}

fn respond(stream: &mut TcpStream, status: &str, ctype: &str, body: &[u8]) {
    let head = format!("HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n", body.len());
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
}

/// `Core` を待たずに借り、前回から進んでいれば最新のフレームを複製する。
/// 出力スレッドを待たせないよう、借りられないときはその回を飛ばす
fn latest_frames(core: &Shared, counters: &Counters, seen: u64) -> Option<(u64, Vec<[u8; 512]>)> {
    let c: std::sync::MutexGuard<'_, Core> = match core.try_lock() {
        Ok(c) => c,
        Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => return None,
    };
    counters.reads.fetch_add(1, Ordering::SeqCst);
    if c.rt.frame_id == seen {
        return None;
    }
    // 機材の無いユニバースは送らない。ユニバース0は、機材が無くても dmxsim の配置が使うため送る
    let used = c.project.fixtures.iter().map(|f| f.universe + 1).max().unwrap_or(1);
    Some((c.rt.frame_id, c.rt.frames.iter().take(used).copied().collect()))
}

/// dmxsim の server.mjs と同じ形式で送る。`event: dmx` は「ユニバース番号 base64」、`event: status` は受信状況の JSON
fn stream_events(stream: &mut TcpStream, core: &Shared, stop: &AtomicBool, counters: &Counters, port: u16) {
    let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: keep-alive\r\nX-Accel-Buffering: no\r\n\r\nretry: 1000\n\n";
    if stream.write_all(head.as_bytes()).is_err() {
        return;
    }
    let mut sent: Vec<[u8; 512]> = Vec::new();
    let mut seen = u64::MAX;
    let mut packets = 0u64;
    let mut last_frame: Option<Instant> = None;
    let mut next_status = Instant::now();
    while !stop.load(Ordering::SeqCst) {
        if let Some((id, frames)) = latest_frames(core, counters, seen) {
            seen = id;
            last_frame = Some(Instant::now());
            let mut msg = String::new();
            packets += 1;
            for (u, frame) in frames.iter().enumerate() {
                if sent.get(u) != Some(frame) {
                    msg.push_str(&format!("event: dmx\ndata: {u} {}\n\n", base64(frame)));
                }
            }
            sent = frames;
            if !msg.is_empty() && stream.write_all(msg.as_bytes()).is_err() {
                return;
            }
        }
        if Instant::now() >= next_status {
            next_status += STATUS_INTERVAL;
            let status = status_json(port, packets, sent.len(), last_frame);
            if stream.write_all(format!("event: status\ndata: {status}\n\n").as_bytes()).is_err() {
                return;
            }
        }
        std::thread::sleep(PUSH_INTERVAL);
    }
}

/// dmxsim の画面が受信状況の表示に使う項目
fn status_json(port: u16, packets: u64, universes: usize, last_frame: Option<Instant>) -> String {
    let age = last_frame.map(|t| t.elapsed().as_millis() as u64);
    let universes: Vec<_> = (0..universes)
        .map(|u| serde_json::json!({"universe": u, "from": "dmxctl", "ageMs": age, "count": packets}))
        .collect();
    serde_json::json!({
        "http": port, "artnet": 0, "addresses": ["127.0.0.1"],
        "packets": packets, "polls": 0, "lastFrom": "dmxctl", "universes": universes,
    })
    .to_string()
}

fn base64(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(TABLE[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod unit {
    use super::*;

    #[test]
    fn base64_matches_standard() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(&[0, 255, 128, 1]), "AP+AAQ==");
    }

    #[test]
    fn only_local_hosts_are_allowed() {
        assert!(host_allowed("127.0.0.1:8123", 8123));
        assert!(host_allowed("localhost:8123", 8123));
        assert!(!host_allowed("evil.example:8123", 8123));
        assert!(!host_allowed("127.0.0.1:9999", 8123));
    }
}
