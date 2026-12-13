//! 画面なしのクライアントが、Art-Net で受け取った値を手元の USB-DMX へ流す(`--artnet-in`)。
//!
//! サーバーは出力を Art-Net にして、このクライアントへ送る。サーバーが `guard_values` を通した後の値なので、
//! ここでは加工せず、そのまま USB-DMX へ書く。安全のため次の場合は、手元の `Core::safe_frames`(レーザーOFF・明るさ0)を書く。
//! - まだ届いていない、または一定時間途絶えた(切断・サーバーの停止・ネットワーク断)
//! - 終了のシグナル・異常で `EMERGENCY` が立った
use anyhow::{bail, ensure, Context as _};
use dmxctl_core::engine::{lock, Shared, EMERGENCY};
use dmxctl_core::io::artnet_in::ArtNetIn;
use dmxctl_core::io::opendmx::{LinkKind, OpenDmx};
use dmxctl_core::io::output::Output;
use dmxctl_core::project::OutputKind;
use std::net::{IpAddr, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

/// フレームを書く間隔(40Hz)
const TICK: Duration = Duration::from_millis(25);
/// この時間 Art-Net が届かなければ、安全なフレームにする
pub const STALE: Duration = Duration::from_millis(500);

/// `--artnet-in` の1つ分。Art-Net のユニバースと、書き込む USB-DMX
#[derive(Clone, Debug, PartialEq)]
pub struct Mapping {
    pub artnet_universe: u16,
    pub link: LinkKind,
}

/// `0=serial:/dev/ttyUSB0` / `1=d2xx:0`
pub fn parse_mapping(value: &str) -> anyhow::Result<Mapping> {
    let (universe, link) = value.split_once('=').context("--artnet-in は UNIVERSE=serial:PORT か UNIVERSE=d2xx:INDEX の形で指定します")?;
    let artnet_universe: u16 = universe.trim().parse().ok().filter(|u| *u < 0x8000).context("Art-Net のユニバースは 0〜32767 の数で指定します")?;
    let link = match link.split_once(':') {
        Some(("serial", port)) if !port.is_empty() => LinkKind::Serial(port.to_string()),
        Some(("d2xx", index)) => LinkKind::D2xx(index.parse().context("d2xx の番号が不正です")?),
        _ => bail!("--artnet-in の出力先は serial:PORT か d2xx:INDEX で指定します"),
    };
    Ok(Mapping { artnet_universe, link })
}

/// 接続先のサーバーの IP アドレス。`--artnet-from` が無いとき、Art-Net を受け取る送信元の既定
pub fn server_addresses(target: &str) -> anyhow::Result<Vec<IpAddr>> {
    let resolved = if target.contains(':') { target.to_socket_addrs() } else { (target, crate::remote::DEFAULT_PORT).to_socket_addrs() };
    let ips: Vec<IpAddr> = resolved.with_context(|| format!("サーバーのアドレスを解決できません: {target}"))?.map(|a| a.ip()).collect();
    ensure!(!ips.is_empty(), "サーバーのアドレスを解決できません: {target}");
    Ok(ips)
}

/// 1回に書くフレームを選ぶ。異常時と途絶えたときは安全なフレーム
pub fn choose(received: Option<[u8; 512]>, emergency: bool, safe: impl FnOnce() -> [u8; 512]) -> ([u8; 512], bool) {
    match received {
        Some(frame) if !emergency => (frame, true),
        _ => (safe(), false),
    }
}

/// 手元のプロジェクトで、この Art-Net のユニバースへ出している内部のユニバース。安全なフレームを選ぶのに使う
fn app_universe(core: &Shared, artnet_universe: u16) -> Option<usize> {
    let c = lock(core);
    c.project.outputs.iter().find_map(|o| match o.kind {
        OutputKind::ArtNet { art_universe, .. } if art_universe == artnet_universe => Some(o.universe),
        _ => None,
    })
}

pub struct Relay {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl Relay {
    pub fn start(core: Shared, input: ArtNetIn, outputs: Vec<(u16, Box<dyn Output>)>) -> anyhow::Result<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let s = stop.clone();
        let handle = std::thread::Builder::new().name("artnet-relay".into()).spawn(move || run(core, input, outputs, s))?;
        Ok(Relay { stop, handle: Some(handle) })
    }

    /// Mapping どおりに USB-DMX を開いて始める
    pub fn start_mappings(core: Shared, input: ArtNetIn, mappings: &[Mapping]) -> anyhow::Result<Self> {
        let outputs = mappings.iter().map(|m| (m.artnet_universe, Box::new(OpenDmx::new(m.link.clone())) as Box<dyn Output>)).collect();
        Self::start(core, input, outputs)
    }
}

impl Drop for Relay {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn run(core: Shared, input: ArtNetIn, mut outputs: Vec<(u16, Box<dyn Output>)>, stop: Arc<AtomicBool>) {
    let mut live = vec![false; outputs.len()];
    while !stop.load(Ordering::SeqCst) {
        let emergency = EMERGENCY.load(Ordering::SeqCst);
        for (i, (universe, output)) in outputs.iter_mut().enumerate() {
            let received = input.latest(*universe, STALE);
            let (frame, fresh) = choose(received, emergency, || {
                let safe = app_universe(&core, *universe).and_then(|u| lock(&core).safe_frames().get(u).copied());
                safe.unwrap_or([0u8; 512])
            });
            output.send(&frame, 512);
            if live[i] != fresh {
                live[i] = fresh;
                println!("Art-Net ユニバース{universe}: {}", if fresh { "受信中" } else { "途絶えたため、安全な値を出力しています" });
            }
        }
        std::thread::sleep(TICK);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_mappings() {
        assert_eq!(parse_mapping("0=serial:/dev/ttyUSB0").unwrap(), Mapping { artnet_universe: 0, link: LinkKind::Serial("/dev/ttyUSB0".into()) });
        assert_eq!(parse_mapping("5=d2xx:1").unwrap().link, LinkKind::D2xx(1));
        for bad in ["serial:/dev/ttyUSB0", "x=serial:a", "0=usb:1", "0=serial:", "40000=d2xx:0", "0=d2xx:a"] {
            assert!(parse_mapping(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn stale_or_emergency_gives_safe_frame() {
        let (live, fresh) = choose(Some([9; 512]), false, || [0; 512]);
        assert!(fresh && live[0] == 9);
        assert_eq!(choose(None, false, || [1; 512]), ([1; 512], false));
        assert_eq!(choose(Some([9; 512]), true, || [2; 512]), ([2; 512], false));
    }

    #[test]
    fn resolves_server_with_and_without_port() {
        assert_eq!(server_addresses("127.0.0.1").unwrap(), vec![IpAddr::from([127, 0, 0, 1])]);
        assert_eq!(server_addresses("127.0.0.1:9400").unwrap(), vec![IpAddr::from([127, 0, 0, 1])]);
    }

    struct Recorder(Arc<std::sync::Mutex<[u8; 512]>>);
    impl Output for Recorder {
        fn send(&mut self, frame: &[u8; 512], _: usize) {
            *self.0.lock().unwrap() = *frame;
        }
        fn status(&self) -> String {
            String::new()
        }
    }

    #[test]
    fn relays_received_frames_and_falls_back_to_safe_when_they_stop() {
        use dmxctl_core::engine::Core;
        use dmxctl_core::fixture::Library;
        use dmxctl_core::project::Project;
        use std::sync::Mutex;
        let core: Shared = Arc::new(Mutex::new(Core::new(Project::default(), Arc::new(Library::default()))));
        let input = ArtNetIn::start_on("127.0.0.1:0".parse().unwrap(), None).unwrap();
        let address = input.address;
        let written = Arc::new(Mutex::new([0u8; 512]));
        let _relay = Relay::start(core, input, vec![(2, Box::new(Recorder(written.clone())))]).unwrap();
        let tx = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        for _ in 0..4 {
            tx.send_to(&dmxctl_core::io::output::artdmx_packet(1, 2, &[11; 512]), address).unwrap();
            std::thread::sleep(Duration::from_millis(30));
        }
        assert_eq!(written.lock().unwrap()[0], 11);
        std::thread::sleep(STALE + Duration::from_millis(200));
        assert_eq!(written.lock().unwrap()[0], 0, "途絶えたら安全なフレームになる");
    }
}
