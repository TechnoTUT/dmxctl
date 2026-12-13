//! Art-Net の受信。ArtDMX のパケットを読み、ユニバースごとの最新の512スロットを持つ。
//! 値の加工はしない。受け取ったものをそのまま、画面なしのクライアントの USB-DMX 出力へ渡す。
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Art-Net の UDP ポート
pub const ARTNET_PORT: u16 = 6454;

/// ArtDMX のパケットから、ユニバース(Net・SubUni の15ビット)と512スロットを取り出す。
/// ArtDMX 以外・版が古い・短いパケットは None。スロットが512より短いときは残りを0にする
pub fn parse_artdmx(pkt: &[u8]) -> Option<(u16, [u8; 512])> {
    if pkt.len() < 18 || &pkt[..8] != b"Art-Net\0" || pkt[8..10] != [0x00, 0x50] {
        return None;
    }
    if pkt[10] != 0 || pkt[11] < 14 {
        return None;
    }
    let universe = u16::from(pkt[14]) | (u16::from(pkt[15] & 0x7F) << 8);
    let declared = (usize::from(pkt[16]) << 8) | usize::from(pkt[17]);
    let n = declared.min(pkt.len() - 18).min(512);
    let mut data = [0u8; 512];
    data[..n].copy_from_slice(&pkt[18..18 + n]);
    Some((universe, data))
}

type Frames = Arc<Mutex<HashMap<u16, (Instant, [u8; 512])>>>;

pub struct ArtNetIn {
    frames: Frames,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
    pub address: SocketAddr,
}

impl ArtNetIn {
    /// `allowed` の送信元からだけ受け取る。None なら誰からでも受け取る
    pub fn start(allowed: Option<Vec<IpAddr>>) -> Result<Self, String> {
        Self::start_on(SocketAddr::from(([0, 0, 0, 0], ARTNET_PORT)), allowed)
    }

    pub fn start_on(bind: SocketAddr, allowed: Option<Vec<IpAddr>>) -> Result<Self, String> {
        let sock = UdpSocket::bind(bind).map_err(|e| format!("Art-Net の受信を開始できません({bind}): {e}"))?;
        sock.set_read_timeout(Some(Duration::from_millis(100))).map_err(|e| e.to_string())?;
        let address = sock.local_addr().map_err(|e| e.to_string())?;
        let frames: Frames = Arc::default();
        let stop = Arc::new(AtomicBool::new(false));
        let (f, s) = (frames.clone(), stop.clone());
        let handle = std::thread::Builder::new()
            .name("artnet-in".into())
            .spawn(move || {
                let mut buf = [0u8; 1024];
                while !s.load(Ordering::SeqCst) {
                    let Ok((n, from)) = sock.recv_from(&mut buf) else { continue };
                    if allowed.as_ref().is_some_and(|a| !a.contains(&from.ip())) {
                        continue;
                    }
                    if let Some((universe, data)) = parse_artdmx(&buf[..n]) {
                        f.lock().unwrap_or_else(|e| e.into_inner()).insert(universe, (Instant::now(), data));
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(ArtNetIn { frames, stop, handle: Some(handle), address })
    }

    /// 最後に受け取ったフレーム。`max_age` より古い・まだ届いていないときは None
    pub fn latest(&self, universe: u16, max_age: Duration) -> Option<[u8; 512]> {
        let frames = self.frames.lock().unwrap_or_else(|e| e.into_inner());
        frames.get(&universe).filter(|(t, _)| t.elapsed() <= max_age).map(|(_, d)| *d)
    }
}

impl Drop for ArtNetIn {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::output::artdmx_packet;

    #[test]
    fn parses_what_we_send() {
        let mut data = [0u8; 512];
        data[0] = 7;
        data[511] = 9;
        let (u, d) = parse_artdmx(&artdmx_packet(3, 0x0102, &data)).unwrap();
        assert_eq!(u, 0x0102);
        assert_eq!(d, data);
    }

    #[test]
    fn short_data_is_zero_padded_and_junk_is_rejected() {
        let (_, d) = parse_artdmx(&artdmx_packet(1, 0, &[5, 6])).unwrap();
        assert_eq!(&d[..3], &[5, 6, 0]);
        assert!(parse_artdmx(b"Art-Net\0").is_none());
        let mut poll = artdmx_packet(1, 0, &[0, 0]);
        poll[9] = 0x20;
        assert!(parse_artdmx(&poll).is_none());
        let mut old = artdmx_packet(1, 0, &[0, 0]);
        old[11] = 13;
        assert!(parse_artdmx(&old).is_none());
    }

    #[test]
    fn only_allowed_sources_and_stale_frames_are_dropped() {
        let loopback = IpAddr::from([127, 0, 0, 1]);
        let blocked = ArtNetIn::start_on("127.0.0.1:0".parse().unwrap(), Some(vec![IpAddr::from([10, 9, 9, 9])])).unwrap();
        let open = ArtNetIn::start_on("127.0.0.1:0".parse().unwrap(), Some(vec![loopback])).unwrap();
        let tx = UdpSocket::bind("127.0.0.1:0").unwrap();
        let pkt = artdmx_packet(1, 4, &[200, 100]);
        tx.send_to(&pkt, blocked.address).unwrap();
        tx.send_to(&pkt, open.address).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert!(blocked.latest(4, Duration::from_secs(5)).is_none());
        assert_eq!(open.latest(4, Duration::from_secs(5)).unwrap()[..2], [200, 100]);
        assert!(open.latest(5, Duration::from_secs(5)).is_none());
        assert!(open.latest(4, Duration::from_millis(1)).is_none());
    }
}
