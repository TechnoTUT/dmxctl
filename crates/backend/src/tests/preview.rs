//! 3D プレビューのサーバーのテスト。dmxsim の画面を配信し、安全処理後の値のみを、画面を開いている間のみ送ることを確認する

use crate::preview::{PreviewServer, PREVIEW_BUILT};
use dmxctl_core::engine::*;
use dmxctl_core::fixture::Library;
use dmxctl_core::project::*;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn shared() -> Shared {
    let (lib, _) = Library::load(Path::new("none"));
    let lib = Arc::new(lib);
    Arc::new(std::sync::Mutex::new(Core::new(Project::starter(&lib), lib)))
}

fn request(port: u16, path: &str, host: &str) -> TcpStream {
    let mut s = TcpStream::connect(("127.0.0.1", port)).expect("接続できない");
    s.set_read_timeout(Some(Duration::from_millis(200))).unwrap();
    write!(s, "GET {path} HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
    s
}

fn get(port: u16, path: &str) -> String {
    let mut s = request(port, path, &format!("127.0.0.1:{port}"));
    let mut got = String::new();
    read_until(&mut s, &mut got, "\u{0}");
    got
}

fn read_until(s: &mut TcpStream, got: &mut String, needle: &str) -> bool {
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut buf = [0u8; 8192];
    while Instant::now() < deadline {
        if got.contains(needle) {
            return true;
        }
        match s.read(&mut buf) {
            Ok(0) => return got.contains(needle),
            Ok(n) => got.push_str(&String::from_utf8_lossy(&buf[..n])),
            Err(_) => {}
        }
    }
    got.contains(needle)
}

/// SSE で届いた最新のユニバース0の値
fn last_universe0(got: &str) -> Vec<u8> {
    let b64 = got.rsplit("event: dmx\ndata: 0 ").next().unwrap().split('\n').next().unwrap();
    decode(b64)
}

fn decode(s: &str) -> Vec<u8> {
    let val = |c: u8| match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        _ => 63,
    };
    let mut out = Vec::new();
    for chunk in s.as_bytes().chunks(4) {
        let n = chunk.iter().take_while(|&&c| c != b'=').fold((0u32, 0), |(n, k), &c| (n | (val(c) as u32) << (18 - 6 * k), k + 1));
        let bytes = n.0.to_be_bytes();
        out.extend_from_slice(&bytes[1..n.1 as usize]);
    }
    out
}

/// 次の値が届くまで読む
fn next_frame(s: &mut TcpStream) -> Vec<u8> {
    let mut got = String::new();
    assert!(read_until(s, &mut got, "event: dmx\ndata: 0 "), "値が届かない: {got}");
    read_until(s, &mut got, "\n\n");
    last_universe0(&got)
}

#[test]
fn serves_dmxsim_files() {
    let server = PreviewServer::start(shared()).unwrap();
    let page = get(server.port, "/");
    assert!(page.starts_with("HTTP/1.1 200 OK"), "{page}");
    assert!(page.contains("text/html"));
    assert!(get(server.port, "/nothing").starts_with("HTTP/1.1 404"));
    if !PREVIEW_BUILT {
        return;
    }
    for path in ["/main.js", "/config/patch.json", "/config/profiles.json", "/assets/commons.svg", "/vendor/three/build/three.module.js"] {
        assert!(get(server.port, path).starts_with("HTTP/1.1 200 OK"), "{path} が返らない");
    }
}

#[test]
fn rejects_other_hosts() {
    let server = PreviewServer::start(shared()).unwrap();
    let mut s = request(server.port, "/", "evil.example");
    let mut got = String::new();
    read_until(&mut s, &mut got, "\r\n");
    assert!(got.starts_with("HTTP/1.1 403"), "{got}");
}

#[test]
fn streams_guarded_frames_only_while_open() {
    let core = shared();
    let server = PreviewServer::start(core.clone()).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(server.reads(), 0, "画面を開いていない間に Core を借りている");

    // 動いてよい範囲を超える値は、範囲に収めた値で届く
    let (sel, pan) = {
        let mut c = lock(&core);
        let i = c.project.fixtures.iter().position(|f| f.profile == "stage-evolution/minispot30").unwrap();
        let fx = &mut c.project.fixtures[i];
        fx.limits.insert("pan".into(), [20, 90]);
        let pan = fx.address as usize - 1;
        let sel = Selector::Fixture(fx.id);
        c.set_attr(&sel, "pan", 200.0);
        c.render();
        (sel, pan)
    };
    let mut s = request(server.port, "/events", &format!("localhost:{}", server.port));
    let frame = next_frame(&mut s);
    assert_eq!(frame.len(), 512);
    assert_eq!(frame[pan], 90);
    assert_eq!(frame[..], lock(&core).rt.frames[0][..], "出力と同じ値ではない");
    assert_eq!(server.clients(), 1);

    // 値が変わると、次のフレームで届く
    {
        let mut c = lock(&core);
        c.set_attr(&sel, "pan", 50.0);
        c.render();
    }
    assert_eq!(next_frame(&mut s)[pan], 50);

    // ブラックアウトでは、出力と同じ明るさ0の値が届く
    let expected = {
        let mut c = lock(&core);
        c.rt.blackout = true;
        // 前のフレームと同じだと送られないため、位置も変える
        c.set_attr(&sel, "pan", 60.0);
        c.render();
        c.rt.frames[0]
    };
    assert_eq!(next_frame(&mut s)[..], expected[..]);

    // 閉じると、Core を借りなくなる
    drop(s);
    let deadline = Instant::now() + Duration::from_secs(5);
    while server.clients() > 0 && Instant::now() < deadline {
        lock(&core).render();
        std::thread::sleep(Duration::from_millis(30));
    }
    assert_eq!(server.clients(), 0, "閉じた接続が残っている");
    let reads = server.reads();
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(server.reads(), reads, "閉じた後も Core を借りている");
}
