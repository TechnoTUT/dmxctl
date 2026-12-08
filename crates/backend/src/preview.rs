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
    pub fn start(core: Shared) -> std::io::Result<PreviewServer> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let port = listener.local_addr()?.port();
        listener.set_nonblocking(true)?;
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
            })?;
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

/// 3D プレビューを開けなかった理由。画面には日本語で、CLI には英語で返す
#[derive(Debug)]
pub enum PreviewError {
    /// サーバーに接続したクライアント。照明の値はサーバー側で作成される
    Client,
    /// 待ち受けを開始できない
    Start(std::io::Error),
}

impl PreviewError {
    pub fn message(&self) -> String {
        match self {
            PreviewError::Client => "サーバーに接続している間は、3D プレビューを利用できません".into(),
            PreviewError::Start(e) => format!("3D プレビューのポートを開けません: {e}"),
        }
    }
}

impl std::fmt::Display for PreviewError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PreviewError::Client => write!(f, "the 3D preview is not available while connected to a server"),
            PreviewError::Start(e) => write!(f, "cannot start the 3D preview server: {e}"),
        }
    }
}

impl std::error::Error for PreviewError {}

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

/// dmxsim の機種名と dmxctl の機材定義の名前の対応。dmxsim 独自の名前を付けた機種のみ
const PROFILE_NAMES: &[(&str, &str)] = &[("user/glp-185l", "glint/glp-185l"), ("user/twinkle-ball", "stage-evolution/twinkle-ball-dmx")];

/// dmxsim の機種名を dmxctl の機材定義の名前にする
fn dmxctl_profile(sim: &str) -> &str {
    PROFILE_NAMES.iter().find(|(s, _)| *s == sim).map_or(sim, |(_, d)| *d)
}

/// dmxsim の配置 config/patch.json の機材
struct SimFixture {
    name: String,
    profile: String,
    universe: usize,
    address: u16,
    channels: usize,
}

/// 埋め込んだファイルは変わらないため、読むのは最初の1回のみ
fn sim_fixtures() -> &'static [SimFixture] {
    static CACHE: std::sync::OnceLock<Vec<SimFixture>> = std::sync::OnceLock::new();
    CACHE.get_or_init(read_sim_fixtures)
}

fn read_sim_fixtures() -> Vec<SimFixture> {
    let parse = |path| asset(path).and_then(|b| serde_json::from_slice::<serde_json::Value>(b).ok());
    let (Some(patch), Some(profiles)) = (parse("/config/patch.json"), parse("/config/profiles.json")) else { return Vec::new() };
    let Some(list) = patch["fixtures"].as_array() else { return Vec::new() };
    list.iter()
        .filter_map(|f| {
            let profile = f["profile"].as_str()?;
            Some(SimFixture {
                name: f["name"].as_str().unwrap_or("").to_string(),
                profile: dmxctl_profile(profile).to_string(),
                universe: f["universe"].as_u64().unwrap_or(0) as usize,
                address: f["address"].as_u64()? as u16,
                channels: profiles[profile]["channels"].as_array().map_or(0, |c| c.len()),
            })
        })
        .collect()
}

/// dmxctl のパッチと dmxsim の配置が一致しない点を、画面に表示する文で返す。
/// 3D プレビューは dmxsim の配置どおりに表示するため、一致しない機材は表示されないか、異なる値で表示される
pub fn patch_mismatches(project: &dmxctl_core::project::Project, lib: &dmxctl_core::fixture::Library) -> Vec<String> {
    if !PREVIEW_BUILT {
        return Vec::new();
    }
    let sims = sim_fixtures();
    let mut used = vec![false; sims.len()];
    let mut found = Vec::new();
    for fx in &project.fixtures {
        let at = format!("U{} @{}", fx.universe + 1, fx.address);
        if !sims.iter().any(|s| s.profile == fx.profile) {
            found.push(format!("「{}」は 3D プレビューが対応していない機種のため、表示されません", fx.name));
            continue;
        }
        let Some(i) = sims.iter().position(|s| s.profile == fx.profile && s.universe == fx.universe && s.address == fx.address) else {
            found.push(format!("「{}」{at} は 3D プレビューの配置にないため、表示されません", fx.name));
            continue;
        };
        used[i] = true;
        let channels = lib.mode(&fx.profile, fx.mode).map_or(0, |m| m.channels.len());
        if channels != sims[i].channels {
            found.push(format!("「{}」{at} のモードは {channels}ch ですが、3D プレビューは {}ch として表示します", fx.name, sims[i].channels));
        }
    }
    for (s, _) in sims.iter().zip(&used).filter(|(_, used)| !**used) {
        found.push(format!("3D プレビューの「{}」U{} @{} に対応する機材がパッチにありません", s.name, s.universe + 1, s.address));
    }
    found
}

/// Chrome 系のブラウザで、アドレスバーの無い独立したウィンドウとして開く。見つからなければ既定のブラウザで開く
pub fn open_window(url: &str) -> std::io::Result<()> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    if let Some(browser) = chrome_candidates(&path).into_iter().find(|p| p.is_file()) {
        let mut cmd = std::process::Command::new(browser);
        cmd.arg(format!("--app={url}")).arg("--new-window");
        return spawn_detached(cmd);
    }
    let mut cmd = if cfg!(target_os = "macos") {
        std::process::Command::new("open")
    } else if cfg!(windows) {
        let mut c = std::process::Command::new("cmd");
        c.args(["/C", "start", ""]);
        c
    } else {
        std::process::Command::new("xdg-open")
    };
    cmd.arg(url);
    spawn_detached(cmd)
}

/// 起動したブラウザは待たない。終了の回収のみを別のスレッドで行い、ゾンビのプロセスを残さない
fn spawn_detached(mut cmd: std::process::Command) -> std::io::Result<()> {
    use std::process::Stdio;
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
    let _ = std::thread::Builder::new().name("preview-browser".into()).spawn(move || child.wait());
    Ok(())
}

/// Chrome・Edge・Chromium の実行ファイルの候補。Linux は PATH から、macOS と Windows は既定のインストール先から探す
fn chrome_candidates(path: &std::ffi::OsStr) -> Vec<std::path::PathBuf> {
    use std::path::PathBuf;
    if cfg!(target_os = "macos") {
        return ["Google Chrome", "Microsoft Edge", "Chromium"]
            .iter()
            .map(|app| PathBuf::from(format!("/Applications/{app}.app/Contents/MacOS/{app}")))
            .collect();
    }
    if cfg!(windows) {
        let mut found = Vec::new();
        for var in ["ProgramFiles", "ProgramFiles(x86)", "LocalAppData"] {
            if let Some(base) = std::env::var_os(var).map(PathBuf::from) {
                found.push(base.join(r"Google\Chrome\Application\chrome.exe"));
                found.push(base.join(r"Microsoft\Edge\Application\msedge.exe"));
            }
        }
        return found;
    }
    let names = ["google-chrome", "google-chrome-stable", "chromium", "chromium-browser", "microsoft-edge", "microsoft-edge-stable"];
    names.iter().flat_map(|name| std::env::split_paths(path).map(move |dir| dir.join(name))).collect()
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

    #[cfg(target_os = "linux")]
    #[test]
    fn finds_chrome_in_path() {
        let dirs = std::env::join_paths(["/opt/a", "/usr/bin"]).unwrap();
        let found = chrome_candidates(&dirs);
        assert_eq!(found[0], std::path::Path::new("/opt/a/google-chrome"));
        assert!(found.contains(&std::path::PathBuf::from("/usr/bin/chromium")));
    }

    #[test]
    fn only_local_hosts_are_allowed() {
        assert!(host_allowed("127.0.0.1:8123", 8123));
        assert!(host_allowed("localhost:8123", 8123));
        assert!(!host_allowed("evil.example:8123", 8123));
        assert!(!host_allowed("127.0.0.1:9999", 8123));
    }
}
