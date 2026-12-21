//! Art-Net ノードの確認と設定。ArtPoll で現在の値と状態を読み、ArtAddress でユニバースと名前を書き込む。
//!
//! 応答を待つため、描画やDMX出力のスレッドからは呼ばない。

use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

const PORT: u16 = 6454;
const TIMEOUT: Duration = Duration::from_secs(3);
/// 短い名前の最大バイト数。パケットでは終端の NUL を含めて18バイト
const NAME_MAX: usize = 17;

/// NodeReport が示す、ノードの状態
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Health {
    /// コード 0x0001(RcPowerOk)
    Ok,
    /// 0x0001 と 0x0000(デバッグ)以外のコード。ハードウェアの異常や受信エラーなど
    Fault,
    /// `#コード` で始まらない、読み取れない報告
    Unknown,
}

impl Health {
    pub fn label(self) -> &'static str {
        match self {
            Health::Ok => "ok",
            Health::Fault => "fault",
            Health::Unknown => "unknown",
        }
    }
}

/// ノードが ArtPollReply で返した、最初の出力ポートの状態
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeInfo {
    pub universe: u16,
    pub name: String,
    /// NodeReport の文字列。`#0001 [0042] OK` の形で、`[ ]` は受け取ったパケット数
    pub report: String,
    pub health: Health,
}

/// 現在の値を読む
pub fn query(ip: &str) -> Result<NodeInfo, String> {
    let mut packet = b"Art-Net\0".to_vec();
    packet.extend_from_slice(&[0x00, 0x20, 0, 14, 0, 0]); // OpPoll
    send(ip, &packet)
}

/// ユニバースと短い名前を書き込み、書き込んだ後の値を返す。`None` の項目は変更しない
pub fn configure(ip: &str, universe: Option<u16>, name: Option<&str>) -> Result<NodeInfo, String> {
    if universe.is_some_and(|u| u > 0x7FFF) {
        return Err("ユニバースは 0〜32767 です".into());
    }
    let info = send(ip, &address_packet(universe, name))?;
    if universe.is_some_and(|u| u != info.universe) {
        return Err(format!("ノードのユニバースが {} のままです。ArtAddress に対応していない可能性があります", info.universe));
    }
    Ok(info)
}

fn send(ip: &str, packet: &[u8]) -> Result<NodeInfo, String> {
    let ip: Ipv4Addr = ip.trim().parse().map_err(|_| format!("IPアドレスが不正です: {ip}"))?;
    // ArtAddress はブロードキャストが禁止されている。全ノードの書き換えも防ぐ
    if ip.is_broadcast() || ip.is_multicast() || ip.is_unspecified() {
        return Err("ノードの IPアドレスを指定してください。ブロードキャストは指定できません".into());
    }
    // ノードは 6454 番ポートへ応答する
    let sock = UdpSocket::bind(("0.0.0.0", PORT)).map_err(|e| format!("UDP {PORT} を開けません。他の Art-Net ソフトが使用していないか確認してください: {e}"))?;
    exchange(&sock, SocketAddr::from((ip, PORT)), packet, TIMEOUT)
}

fn exchange(sock: &UdpSocket, dest: SocketAddr, packet: &[u8], timeout: Duration) -> Result<NodeInfo, String> {
    sock.send_to(packet, dest).map_err(|e| format!("送信エラー: {e}"))?;
    let deadline = Instant::now() + timeout;
    let mut buffer = [0; 1024];
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(format!("{} から応答がありません", dest.ip()));
        }
        sock.set_read_timeout(Some(left)).map_err(|e| e.to_string())?;
        match sock.recv_from(&mut buffer) {
            // 他のノードの応答は読み飛ばす
            Ok((n, from)) if from.ip() == dest.ip() => {
                if let Some(info) = parse_poll_reply(&buffer[..n]) {
                    return Ok(info);
                }
            }
            Ok(_) => {}
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
            Err(e) => return Err(format!("受信エラー: {e}")),
        }
    }
}

/// ArtAddress パケット。ビット7を立てた値だけが書き込まれ、0x7F は変更なし。空の名前も変更なし
fn address_packet(universe: Option<u16>, name: Option<&str>) -> Vec<u8> {
    let (net, sub, out) = match universe {
        Some(u) => (0x80 | (u >> 8) as u8, 0x80 | ((u >> 4) & 0x0F) as u8, 0x80 | (u & 0x0F) as u8),
        None => (0x7F, 0x7F, 0x7F),
    };
    let mut p = b"Art-Net\0".to_vec();
    p.extend_from_slice(&[0x00, 0x60, 0, 14, net, 1]); // OpAddress, BindIndex は本体の 1
    let mut short = [0u8; NAME_MAX + 1];
    let name = name.unwrap_or("");
    let mut len = name.len().min(NAME_MAX);
    while !name.is_char_boundary(len) {
        len -= 1;
    }
    short[..len].copy_from_slice(&name.as_bytes()[..len]);
    p.extend_from_slice(&short);
    p.extend_from_slice(&[0; 64]); // 長い名前は変更しない
    p.extend_from_slice(&[0x7F; 4]); // SwIn
    p.extend_from_slice(&[out, 0x7F, 0x7F, 0x7F]); // SwOut
    p.extend_from_slice(&[sub, 255, 0]); // SubSwitch, 優先度は変更なし, 命令なし
    p
}

fn parse_poll_reply(p: &[u8]) -> Option<NodeInfo> {
    if p.len() <= 190 || &p[..8] != b"Art-Net\0" || p[8..10] != [0x00, 0x21] {
        return None;
    }
    let universe = u16::from(p[18] & 0x7F) << 8 | u16::from(p[19] & 0x0F) << 4 | u16::from(p[190] & 0x0F);
    let text = |field: &[u8]| {
        let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
        String::from_utf8_lossy(&field[..end]).into_owned()
    };
    let report = text(p.get(108..172).unwrap_or(&[]));
    Some(NodeInfo { universe, name: text(&p[26..44]), health: health(&report), report })
}

/// `#xxxx [nnnn] 文章` の `xxxx`(16進)から判断する
fn health(report: &str) -> Health {
    let code = report.strip_prefix('#').and_then(|r| r.get(..4)).and_then(|c| u16::from_str_radix(c, 16).ok());
    match code {
        Some(1) => Health::Ok,
        Some(0) | None => Health::Unknown,
        Some(_) => Health::Fault,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(universe: u16, name: &[u8]) -> Vec<u8> {
        let mut p = vec![0; 239];
        p[..10].copy_from_slice(b"Art-Net\0\x00\x21");
        p[18] = (universe >> 8) as u8;
        p[19] = ((universe >> 4) & 0x0F) as u8;
        p[190] = (universe & 0x0F) as u8;
        p[26..26 + name.len()].copy_from_slice(name);
        p
    }

    #[test]
    fn address_packet_programs_only_the_given_fields() {
        let p = address_packet(Some(0x1234), Some("stage"));
        assert_eq!(p.len(), 107);
        assert_eq!((p[12], p[104], p[100]), (0x92, 0x83, 0x84));
        assert_eq!(&p[14..20], b"stage\0");
        let p = address_packet(None, None);
        assert_eq!((p[12], p[104], p[100], p[14]), (0x7F, 0x7F, 0x7F, 0));
    }

    #[test]
    fn long_names_are_cut_at_a_character_boundary() {
        let p = address_packet(None, Some("あいうえおか"));
        assert_eq!(&p[14..29], "あいうえお".as_bytes());
        assert_eq!(&p[29..32], &[0, 0, 0]);
    }

    #[test]
    fn poll_reply_gives_universe_and_name() {
        let info = parse_poll_reply(&reply(0x7ABC, b"Iris")).unwrap();
        assert_eq!((info.universe, info.name.as_str()), (0x7ABC, "Iris"));
        assert_eq!(parse_poll_reply(&reply(0, b"")[..190]), None);
    }

    #[test]
    fn node_report_gives_the_health() {
        let with = |text: &[u8]| {
            let mut p = reply(0, b"Iris");
            p[108..108 + text.len()].copy_from_slice(text);
            parse_poll_reply(&p).unwrap()
        };
        let ok = with(b"#0001 [0042] OK");
        assert_eq!((ok.health, ok.report.as_str()), (Health::Ok, "#0001 [0042] OK"));
        assert_eq!(with(b"#0001 [0000] OK, no ArtDmx").health, Health::Ok);
        let fault = with(b"#0002 [0007] small core not sending");
        assert_eq!((fault.health, fault.report.as_str()), (Health::Fault, "#0002 [0007] small core not sending"));
        assert_eq!(with(b"#000d [0001] short").health, Health::Fault);
        assert_eq!(with(b"#0000 debug").health, Health::Unknown);
        for text in [&b""[..], b"booted", b"#zz", b"#1"] {
            assert_eq!(with(text).health, Health::Unknown, "{text:?}");
        }
    }

    #[test]
    fn exchange_returns_the_reply_of_the_node() {
        let node = UdpSocket::bind("127.0.0.1:0").unwrap();
        let sock = UdpSocket::bind("127.0.0.1:0").unwrap();
        let dest = node.local_addr().unwrap();
        let fake = std::thread::spawn(move || {
            let mut b = [0; 1024];
            let (n, from) = node.recv_from(&mut b).unwrap();
            node.send_to(&reply(5, b"Iris"), from).unwrap();
            n
        });
        let info = exchange(&sock, dest, &address_packet(Some(5), None), Duration::from_secs(2)).unwrap();
        assert_eq!(info.universe, 5);
        assert_eq!(fake.join().unwrap(), 107);
    }

    #[test]
    fn broadcast_and_bad_addresses_are_refused() {
        for ip in ["255.255.255.255", "224.0.0.1", "0.0.0.0", "node"] {
            assert!(query(ip).is_err(), "{ip}");
        }
    }
}
