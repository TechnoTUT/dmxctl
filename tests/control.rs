use dmxctl_backend::control;
use dmxctl::core::{fixture::Library, project::{Project, OutputCfg, OutputKind}};
use serde_json::{Value, json};
use std::{io::{BufRead, BufReader}, net::SocketAddr, path::PathBuf, process::{Child, Command, Stdio},
    sync::{atomic::{AtomicU64, Ordering}, mpsc}, time::{Duration, Instant}};

static NEXT: AtomicU64 = AtomicU64::new(0);
struct Running { child: Child, dir: PathBuf, address: SocketAddr }
impl Running {
    fn start() -> Self { Self::start_with(|_| {}) }
    fn start_with(configure: impl FnOnce(&mut Project)) -> Self {
        let dir = std::env::temp_dir().join(format!("dmxctl-control-{}-{}",std::process::id(),NEXT.fetch_add(1,Ordering::Relaxed)));
        std::fs::create_dir_all(&dir).unwrap();
        let (lib,_) = Library::load(&dir.join("fixtures"));
        let mut project=Project::starter(&lib);
        project.fixtures[1].limits.insert("pan".into(),[20,90]);
        project.outputs.push(OutputCfg {enabled:true,universe:0,kind:OutputKind::ArtNet{ip:"127.0.0.1".into(),art_universe:0}});
        project.midi_input="preserve this device".into();
        configure(&mut project);
        project.save(&dir.join("project.json")).unwrap();
        let mut child=Command::new(env!("CARGO_BIN_EXE_dmxctl"))
            .args(["serve","--project","project.json","--listen","127.0.0.1:0","--inputs","none"])
            .current_dir(&dir).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let stdout=child.stdout.take().unwrap();
        let (tx,rx)=mpsc::channel();
        std::thread::spawn(move || {
            let mut line=String::new();
            let result=BufReader::new(stdout).read_line(&mut line).map(|_|line);
            let _=tx.send(result);
        });
        let line=rx.recv_timeout(Duration::from_secs(20));
        let ready:Value=match line {
            Ok(Ok(line)) => serde_json::from_str(&line).unwrap_or_else(|error| {let _=child.kill(); panic!("bad ready message {line}: {error}")}),
            error => {let _=child.kill(); panic!("host did not start: {error:?}")},
        };
        assert_eq!(ready["ready"],true);
        assert_eq!(ready["output_enabled"],false);
        assert_eq!(ready["autosave"],false);
        let address=ready["listen"].as_str().unwrap().parse().unwrap();
        Self {child,dir,address}
    }
    fn request(&self,value:Value) -> Value { control::request(self.address,&value).unwrap() }
    fn cli(&self,args:&[&str]) -> std::process::Output {
        Command::new(env!("CARGO_BIN_EXE_dmxctl")).args(["ctl","--connect",&self.address.to_string()])
            .args(args).current_dir(&self.dir).output().unwrap()
    }
    fn stop(&mut self) {
        self.request(json!({"op":"stop"}));
        let deadline=Instant::now()+Duration::from_secs(3);
        loop {
            if let Some(status)=self.child.try_wait().unwrap() {assert!(status.success());break;}
            assert!(Instant::now()<deadline,"host did not shut down");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}
impl Drop for Running {
    fn drop(&mut self) {let _=self.child.kill();let _=self.child.wait();let _=std::fs::remove_dir_all(&self.dir);}
}

#[test]
fn concurrent_readers_reconnect_while_commands_keep_rendering() {
    let mut host=Running::start();
    let start=host.request(json!({"op":"clock"}))["frame"].as_u64().unwrap();
    let readers:Vec<_>=(0..4).map(|_|{
        let address=host.address;
        std::thread::spawn(move || {for _ in 0..15 {
            assert!(control::request(address,&json!({"op":"output","fixture":1})).unwrap()["frame"].as_u64().is_some());
        }})
    }).collect();
    for n in 0..12 {host.request(json!({"op":"command","command":{"cmd":"set","fixture":1,"attr":"pan","value":n}}));}
    for reader in readers {reader.join().unwrap();}
    assert!(host.request(json!({"op":"clock"}))["frame"].as_u64().unwrap()>start);
    host.request(json!({"op":"save"}));
    host.request(json!({"op":"reload"}));
    assert_eq!(host.request(json!({"op":"inspect"}))["project"]["fixtures"][0]["values"][0],11);
    host.stop();
}

#[test]
fn persistent_host_changes_the_live_core_and_saves_only_on_request() {
    let mut host=Running::start();
    let original=std::fs::read(host.dir.join("project.json")).unwrap();
    let before=host.request(json!({"op":"status"}));
    assert_eq!(before["inputs_enabled"],false);
    let result=host.request(json!({"op":"command","command":{"cmd":"set","fixture":1,"attr":"pan","value":77}}));
    assert!(result["takes_effect_from_frame"].as_u64().unwrap()>0);
    std::thread::sleep(Duration::from_millis(80));
    let snapshot=host.request(json!({"op":"output","fixture":1,"attrs":["pan"]}));
    assert_eq!(snapshot["channels"][0]["value"],77);
    assert!(snapshot["frame"].as_u64().unwrap()>before["frame"].as_u64().unwrap());
    assert_eq!(std::fs::read(host.dir.join("project.json")).unwrap(),original);
    host.request(json!({"op":"save"}));
    let saved=Project::load(&host.dir.join("project.json")).unwrap();
    assert_eq!(saved.fixtures[0].values[0],77);
    assert!(saved.outputs[0].enabled,"output none must not rewrite saved output settings");
    assert_eq!(saved.midi_input,"preserve this device");
    host.stop();
    assert_eq!(Project::load(&host.dir.join("project.json")).unwrap().midi_input,"preserve this device");
}

#[test]
fn recording_observes_live_commands_and_safety_and_closes_on_shutdown() {
    let mut host=Running::start();
    let path=host.dir.join("live.jsonl");
    host.request(json!({"op":"record_start","file":path}));
    host.request(json!({"op":"command","command":{"cmd":"set","fixture":1,"attr":"dimmer","value":180}}));
    host.request(json!({"op":"command","command":{"cmd":"set","fixture":2,"attr":"pan","value":200}}));
    std::thread::sleep(Duration::from_millis(100));
    assert!(control::request(host.address,&json!({"op":"command","command":{"cmd":"arm","fixture":2,"on":true}})).is_err());
    let snapshot=host.request(json!({"op":"output","fixture":2,"attrs":["pan","mode"]}));
    assert!(snapshot["channels"].as_array().unwrap().iter().any(|v|v["attr"]=="pan" && v["value"]==90));
    assert!(snapshot["channels"].as_array().unwrap().iter().any(|v|v["attr"]=="mode" && v["value"]==0));
    host.stop();
    let events:Vec<Value>=std::fs::read_to_string(&path).unwrap().lines().map(|l|serde_json::from_str(l).unwrap()).collect();
    assert_eq!(events.last().unwrap()["type"],"end");
    assert_eq!(events.last().unwrap()["dropped"],0);
    assert!(events.iter().any(|v|v["type"]=="command"));
    assert!(events.iter().any(|v|v["type"]=="command_error"));
    assert!(events.iter().any(|v|v["type"]=="frame" && v["safety"].as_array().unwrap().iter().any(|s|s["reason"]=="limits" && s["applied"]==90)));
    let dimmers:Vec<_>=events.iter().filter(|v|v["type"]=="frame")
        .flat_map(|v|v["changes"].as_array().unwrap()).filter(|v|v["address"]==6).map(|v|v["value"].as_u64().unwrap()).collect();
    assert!(dimmers.contains(&180));
    assert_eq!(dimmers.last(),Some(&0),"safe shutdown must be recorded");
}

#[test]
fn client_commands_and_watch_attach_to_the_same_host() {
    let mut host=Running::start();
    for args in [&["status"][..],&["inspect"][..],&["fixture","list"][..],&["fixture","set","1","--attr","pan","--value","81"][..]] {
        let result=host.cli(args);
        assert!(result.status.success(),"{}",String::from_utf8_lossy(&result.stderr));
        serde_json::from_slice::<Value>(&result.stdout).unwrap();
    }
    let result=host.cli(&["watch","--fixture","1","--attrs","pan","--duration","0.16","--interval-ms","50"]);
    assert!(result.status.success(),"{}",String::from_utf8_lossy(&result.stderr));
    let samples:Vec<Value>=String::from_utf8_lossy(&result.stdout).lines().map(|l|serde_json::from_str(l).unwrap()).collect();
    assert!(samples.len()>=2);
    assert!(samples.iter().all(|s|s["channels"][0]["value"]==81));
    assert!(samples.last().unwrap()["frame"].as_u64().unwrap()>samples[0]["frame"].as_u64().unwrap());
    assert!(!host.cli(&["status","--duration","2"]).status.success());
    host.stop();
}

#[test]
fn momentary_flash_expires_even_when_the_client_disconnects() {
    let mut host=Running::start();
    // 決まった時間だけ待つと、PCが混んでいるとき(テストを並べて動かすときなど)に間に合わないので、
    // 光るまで・戻るまでを、それぞれ待つ。押している時間は、混んでいても光ったのを見られる長さにする
    let started=std::time::Instant::now();
    host.request(json!({"op":"command","command":{"cmd":"flash","on":true,"hold_ms":1000}}));
    let until_bright=|bright:bool|{
        let deadline=std::time::Instant::now()+Duration::from_secs(5);
        while std::time::Instant::now()<deadline {
            let output=host.request(json!({"op":"output","fixture":1,"attrs":["dimmer"]}));
            let value=output["channels"][0]["value"].as_u64().expect("missing dimmer output");
            if (value==255)==bright {return true;}
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    };
    assert!(until_bright(true),"the flash did not light up");
    assert!(started.elapsed()<Duration::from_millis(1000),"the flash was seen too late to check that it expires");
    assert!(until_bright(false),"the flash did not expire");
    host.stop();
}

#[test]
fn non_local_addresses_are_rejected() {
    assert!(control::Launch::parse(&["--listen".into(),"0.0.0.0:9190".into()],false).is_err());
    assert!(control::client(&["--connect".into(),"192.0.2.1:9190".into(),"status".into()]).is_err());
}

#[test]
fn diagnostics_clients_wait_for_render_assert_and_explain_actual_output() {
    let mut host=Running::start();
    let result=host.cli(&["fixture","set","1","--attr","pan","--value","77","--wait","--timeout-ms","1000"]);
    assert!(result.status.success(),"{}",String::from_utf8_lossy(&result.stderr));
    let result:Value=serde_json::from_slice(&result.stdout).unwrap();assert_eq!(result["observed"]["matched"],true);
    assert!(host.cli(&["assert","--fixture","1","--attr","pan","--equals","77"]).status.success());
    let failed=host.cli(&["assert","--fixture","1","--attr","pan","--equals","78"]);
    assert!(!failed.status.success());assert_eq!(serde_json::from_slice::<Value>(&failed.stdout).unwrap()["passed"],false);
    assert!(host.cli(&["wait","--frames","2","--timeout-ms","1000"]).status.success());
    assert!(host.cli(&["wait","--fixture","1","--attr","pan","--equals","77","--timeout-ms","1000"]).status.success());
    assert!(!host.cli(&["wait","--fixture","1","--attr","pan","--equals","78","--timeout-ms","80"]).status.success());
    let explained=host.cli(&["explain","--fixture","1","--attr","pan","--timeout-ms","1000"]);
    assert!(explained.status.success(),"{}",String::from_utf8_lossy(&explained.stderr));
    let explained:Value=serde_json::from_slice(&explained.stdout).unwrap();
    assert_eq!(explained["stages"].as_array().unwrap().last().unwrap()["channels"][0]["value"],77.0);
    assert!(!host.cli(&["fixture","set","1","--attr","pan","--value","99","--wait","--timeout-ms","0"]).status.success());
    assert_eq!(host.request(json!({"op":"output","fixture":1,"attrs":["pan"]}))["channels"][0]["value"],77);
    host.stop();
}

#[test]
fn schema_and_version_guard_clients_prevent_stale_edits() {
    let mut host=Running::start();
    let schema=host.cli(&["schema","motion"]);assert!(schema.status.success());
    let schema:Value=serde_json::from_slice(&schema.stdout).unwrap();assert_eq!(schema["entity"],"motion");
    let revision=schema["version"]["revision"].as_u64().unwrap().to_string();
    let session=schema["version"]["session"].as_str().unwrap();
    let first=host.cli(&["group","create","--json",r#"{"name":"First"}"#,"--expected-revision",&revision,"--expected-session",session]);
    assert!(first.status.success(),"{}",String::from_utf8_lossy(&first.stderr));
    assert!(!host.cli(&["group","create","--json",r#"{"name":"Stale"}"#,"--expected-revision",&revision]).status.success());
    let groups=host.request(json!({"op":"entity_list","entity":"group"}));assert_eq!(groups.as_array().unwrap().len(),1);
    host.stop();
}

#[test]
fn button_and_input_clients_use_persistent_controls() {
    let mut host=Running::start();
    let output=host.cli(&["button","list"]);assert!(output.status.success());
    let controls:Value=serde_json::from_slice(&output.stdout).unwrap();
    let master=controls.as_array().unwrap().iter().find(|v|v["kind"]=="slider").unwrap();
    let id=master["id"].as_str().unwrap();
    assert!(host.cli(&["button","set",id,"--value","0.3"]).status.success());
    assert!((host.request(json!({"op":"status"}))["master"].as_f64().unwrap()-0.3).abs()<0.001);
    for value in ["100","20"] {
        let output=host.cli(&["input","midi","--kind","Cc","--channel","0","--number","56","--value",value]);
        assert!(output.status.success(),"{}",String::from_utf8_lossy(&output.stderr));
    }
    assert!((host.request(json!({"op":"status"}))["master"].as_f64().unwrap()-20.0/127.0).abs()<0.001);
    host.stop();
}

#[test]
fn editing_clients_commit_atomically_and_reload_backs_up_unsaved_work() {
    let mut host=Running::start();
    let dry=host.cli(&["group","create","--json",r#"{"name":"Spots","fixtures":[1]}"#,"--dry-run"]);
    assert!(dry.status.success(),"{}",String::from_utf8_lossy(&dry.stderr));
    assert_eq!(host.request(json!({"op":"entity_list","entity":"group"})),json!([]));
    assert!(control::request(host.address,&json!({"op":"edit","dry_run":"true","operations":[{"entity":"group","op":"create","data":{"name":"Must not apply"}}]})).is_err());
    assert_eq!(host.request(json!({"op":"entity_list","entity":"group"})),json!([]));
    assert!(host.cli(&["group","create","--json",r#"{"name":"Spots","fixtures":[1]}"#]).status.success());
    let invalid=host.request(json!({"op":"inspect"}));
    assert!(control::request(host.address,&json!({"op":"edit","operations":[
        {"entity":"settings","op":"update","data":{"bpm":150}},
        {"entity":"fixture","op":"delete","key":1}
    ]})).is_err());
    assert_eq!(host.request(json!({"op":"inspect"}))["project"],invalid["project"]);
    assert!(host.cli(&["settings","update","--json",r#"{"bpm":128}"#]).status.success());
    let diff=host.cli(&["project","diff"]);assert!(diff.status.success());
    let diff:Value=serde_json::from_slice(&diff.stdout).unwrap();
    assert!(diff["changes"].as_array().unwrap().iter().any(|v|v["path"]=="/bpm"));
    let restored=host.request(json!({"op":"reload"}));
    assert_eq!(host.request(json!({"op":"status"}))["bpm"],120.0);
    let backup=Project::load(std::path::Path::new(restored["backup"].as_str().unwrap())).unwrap();
    assert_eq!(backup.bpm,128.0);assert_eq!(backup.groups[0].name,"Spots");
    assert!(host.cli(&["scene","capture","Intro","--json",r#"{"fixtures":[1],"fade":1}"#]).status.success());
    assert_eq!(host.request(json!({"op":"entity_list","entity":"scene"}))[0]["data"]["name"],"Intro");
    let before=host.request(json!({"op":"inspect"}))["project"].clone();
    std::fs::write(host.dir.join("broken.json"),"{broken").unwrap();
    assert!(!host.cli(&["project","restore","--file","broken.json"]).status.success());
    assert_eq!(host.request(json!({"op":"inspect"}))["project"],before);
    host.stop();
}

#[test]
fn profiles_are_saved_validated_and_cannot_weaken_laser_guards() {
    use dmxctl::core::fixture::{Profile,Mode,ChannelDef};
    let mut host=Running::start();
    let profile=Profile{id:"user/test".into(),name:"Test".into(),manufacturer:"Test".into(),needs_arm:false,
        modes:vec![Mode{name:"1ch".into(),channels:vec![ChannelDef::blank("Dimmer","dimmer","光量")]}]};
    let text=serde_json::to_string(&profile).unwrap();
    let result=host.cli(&["profile","save","--json",&text,"--dry-run"]);assert!(result.status.success(),"{}",String::from_utf8_lossy(&result.stderr));
    assert!(!host.dir.join("fixtures/user_test.json").exists());
    let result=host.cli(&["profile","save","--json",&text]);assert!(result.status.success(),"{}",String::from_utf8_lossy(&result.stderr));
    assert!(host.dir.join("fixtures/user_test.json").exists());
    let result=host.cli(&["fixture","create","--json",r#"{"profile":"user/test"}"#]);assert!(result.status.success(),"{}",String::from_utf8_lossy(&result.stderr));
    let mut changed=profile.clone();
    changed.modes[0].channels.push(ChannelDef::blank("Red","red","色"));
    assert!(control::request(host.address,&json!({"op":"profile_save","data":changed})).is_err(),"in-use channel layout must remain consistent with saved values");
    host.request(json!({"op":"save"}));
    assert!(!host.cli(&["profile","delete","user/test"]).status.success(),"in-use profile must not disappear");
    assert!(host.cli(&["fixture","delete","3"]).status.success());
    assert!(!host.cli(&["profile","delete","user/test"]).status.success(),"saved project still references this profile");
    host.request(json!({"op":"save"}));
    assert!(host.cli(&["profile","delete","user/test"]).status.success());
    assert!(!host.dir.join("fixtures/user_test.json").exists());
    let profiles=host.request(json!({"op":"profile_list"}));
    let mut laser=profiles.as_array().unwrap().iter().find(|p|p["id"]=="stage-evolution/laserscan300").unwrap().clone();
    laser["needs_arm"]=json!(false);
    assert!(control::request(host.address,&json!({"op":"profile_save","data":laser})).is_err());
    assert!(!host.dir.join("fixtures/stage_evolution_laserscan300.json").exists());
    host.stop();
}

#[test]
fn disabled_output_keeps_rendering_without_sending_artnet() {
    let receiver=std::net::UdpSocket::bind("127.0.0.1:6454").unwrap();
    receiver.set_read_timeout(Some(Duration::from_millis(200))).unwrap();
    let mut host=Running::start();
    let first=host.request(json!({"op":"status"}));
    host.request(json!({"op":"command","command":{"cmd":"set","fixture":1,"attr":"dimmer","value":200}}));
    let mut buffer=[0u8;600];
    let error=receiver.recv_from(&mut buffer).unwrap_err();
    assert!([std::io::ErrorKind::WouldBlock,std::io::ErrorKind::TimedOut].contains(&error.kind()));
    let later=host.request(json!({"op":"status"}));
    assert!(later["frame"].as_u64().unwrap()>first["frame"].as_u64().unwrap());
    host.stop();
}

#[test]
fn gui_frame_processes_commands_against_its_own_core() {
    let dir=std::env::temp_dir().join(format!("dmxctl-gui-control-{}",std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (lib,_)=Library::load(&dir.join("fixtures"));
    Project::starter(&lib).save(&dir.join("project.json")).unwrap();
    let reservation=std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address=reservation.local_addr().unwrap();
    drop(reservation);
    let ctx=eframe::egui::Context::default();
    let mut app=dmxctl_ui::app::App::with_options(&ctx,false,control::Launch {
        project:Some(dir.join("project.json")),listen:Some(address),output:false,inputs:false,autosave:false,..Default::default()
    }).unwrap();
    for command in [json!({"cmd":"set","fixture":1,"attr":"pan","value":83}),
        json!({"cmd":"edit","operations":[{"entity":"group","op":"create","data":{"name":"GUI shared edit","fixtures":[1]}}]}),
        json!({"cmd":"flash","on":true,"hold_ms":100})] {
        let (tx,rx)=mpsc::channel();
        let client=std::thread::spawn(move || {let _=tx.send(control::request(address,&json!({
            "op":"command","command":command
        })));});
        let deadline=Instant::now()+Duration::from_secs(3);
        loop {
            let mut frame=ctx.run_ui(Default::default(),|ui|app.frame(ui,None));
            // This test exercises GUI state without a GPU backend.
            frame.textures_delta.clear();
            if let Ok(response)=rx.try_recv() {response.unwrap(); break;}
            assert!(Instant::now()<deadline,"GUI frame did not process control request");
            std::thread::sleep(Duration::from_millis(10));
        }
        client.join().unwrap();
    }
    assert_eq!(dmxctl::core::engine::lock(&app.host.core).project.fixtures[0].values[0],83);
    assert_eq!(dmxctl::core::engine::lock(&app.host.core).project.groups[0].name,"GUI shared edit");
    // No GUI frames or control polling: the engine must enforce the lease itself.
    std::thread::sleep(Duration::from_millis(200));
    assert!(dmxctl::core::engine::lock(&app.host.core).rt.flash.is_none());
    app.shutdown();
    drop(app);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn output_snapshot_accepts_pixel_group_names() {
    let mut host=Running::start();
    // 見本の設定に LED バーを足す(red.1〜 のピクセル)
    let profiles=host.request(json!({"op":"profile_list"}));
    let bar=profiles.as_array().unwrap().iter()
        .find(|p|p["modes"][0]["channels"].as_array().unwrap().iter().any(|c|c["attr"]=="red.1")).expect("内蔵の LED バーの定義");
    let profile=bar["id"].as_str().unwrap().to_string();
    let reds=bar["modes"][0]["channels"].as_array().unwrap().iter().filter(|c|c["attr"].as_str().unwrap().starts_with("red.")).count();
    host.request(json!({"op":"edit","operations":[{"entity":"fixture","op":"create","data":{"name":"Bar","profile":profile,"universe":1,"address":1}}]}));
    let id=host.request(json!({"op":"fixtures"})).as_array().unwrap().iter().find(|f|f["name"]=="Bar").unwrap()["id"].as_u64().unwrap();
    let all=host.request(json!({"op":"output","fixture":id,"attrs":["red"]}));
    let channels=all["channels"].as_array().unwrap();
    assert_eq!(channels.len(),reds,"まとめた名前で、全ピクセルの red が返る: {all}");
    assert!(channels.iter().all(|c|c["attr"].as_str().unwrap().starts_with("red.")));
    let one=host.request(json!({"op":"output","fixture":id,"attrs":["red.1"]}));
    assert_eq!(one["channels"].as_array().unwrap().len(),1);
    host.stop();
}

/// 決まった答えを返す偽のサーバー。`keep_alive` なら1つの接続で答え続け、そうでなければ以前の本体と同じく1回で閉じる。
/// 受け付けた接続の数を返す
fn fake_server(keep_alive:bool) -> (SocketAddr, std::sync::Arc<AtomicU64>) {
    use std::io::Write;
    let listener=std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address=listener.local_addr().unwrap();
    let accepted=std::sync::Arc::new(AtomicU64::new(0));
    let count=accepted.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream)=stream else { break };
            count.fetch_add(1,Ordering::Relaxed);
            std::thread::spawn(move || {
                let mut reader=BufReader::new(stream.try_clone().unwrap());
                loop {
                    let mut line=String::new();
                    if reader.read_line(&mut line).unwrap_or(0)==0 { break; }
                    if writeln!(stream,"{}",json!({"ok":true,"result":{"frame":1}})).is_err() || !keep_alive { break; }
                }
            });
        }
    });
    (address,accepted)
}

#[test]
fn successive_requests_reuse_one_connection() {
    // 25ms ごとの待機の問い合わせで接続を張り直し続けると、Windows では TIME_WAIT が溜まって一時ポートが尽きる
    let (address,accepted)=fake_server(true);
    for _ in 0..200 {
        control::request(address,&json!({"op":"clock"})).unwrap();
    }
    assert_eq!(accepted.load(Ordering::Relaxed),1,"同じスレッドからの続けての要求は、1つの接続で送る");
    // 別のスレッドは、別の接続を使う。MCP の待機が並んでも、互いの要求が混ざらない
    std::thread::spawn(move || control::request(address,&json!({"op":"clock"})).unwrap()).join().unwrap();
    assert_eq!(accepted.load(Ordering::Relaxed),2);
}

#[test]
fn requests_to_a_server_that_closes_after_each_reply_are_resent_on_a_new_connection() {
    // 以前の版の本体は、答えるたびに接続を閉じる。閉じられた接続に送ってしまったときは、新しい接続で送り直す
    let (address,accepted)=fake_server(false);
    for _ in 0..50 {
        control::request(address,&json!({"op":"clock"})).unwrap();
    }
    assert_eq!(accepted.load(Ordering::Relaxed),50);
}

#[test]
fn the_control_server_answers_several_requests_on_one_connection_and_closes_when_idle() {
    use std::io::{Read, Write};
    let host=Running::start();
    let mut stream=std::net::TcpStream::connect(host.address).unwrap();
    let mut reader=BufReader::new(stream.try_clone().unwrap());
    for _ in 0..3 {
        writeln!(stream,"{}",json!({"op":"clock"})).unwrap();
        let mut line=String::new();
        reader.read_line(&mut line).unwrap();
        let reply:Value=serde_json::from_str(&line).unwrap();
        assert_eq!(reply["ok"],true,"{line}");
    }
    // 壊れた要求には答えたうえで、同じ接続で続けられる
    writeln!(stream,"not json").unwrap();
    let mut line=String::new();
    reader.read_line(&mut line).unwrap();
    assert_eq!(serde_json::from_str::<Value>(&line).unwrap()["ok"],false);
    writeln!(stream,"{}",json!({"op":"clock"})).unwrap();
    line.clear();
    reader.read_line(&mut line).unwrap();
    assert_eq!(serde_json::from_str::<Value>(&line).unwrap()["ok"],true);
    // 要求が無いまま時間が経つと、サーバーが閉じる
    stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let started=Instant::now();
    let mut rest=Vec::new();
    let _=reader.read_to_end(&mut rest);
    assert!(rest.is_empty() && started.elapsed()<Duration::from_secs(4),"idle connection must be closed");
    // 使い回しの間隔を空けた要求も、続けての要求も通る
    for _ in 0..300 {
        assert!(control::request(host.address,&json!({"op":"clock"})).is_ok());
    }
    std::thread::sleep(Duration::from_millis(1200));
    assert!(control::request(host.address,&json!({"op":"status"})).is_ok());
}

/// 状態を変える操作は、使い回しの接続に載せず、新しい接続で1回だけ送る。答えが無いまま切れても送り直さない。
/// 本体が実行した後に答えが届かなかったのか、受け取らなかったのかを区別できず、送り直すと二重に実行されるため
#[test]
fn state_changing_requests_are_sent_once_on_a_new_connection() {
    use std::io::Write;
    let listener=std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address=listener.local_addr().unwrap();
    let accepted=std::sync::Arc::new(AtomicU64::new(0));
    let commands=std::sync::Arc::new(AtomicU64::new(0));
    {
        let (accepted,commands)=(accepted.clone(),commands.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream)=stream else { break };
                accepted.fetch_add(1,Ordering::Relaxed);
                let commands=commands.clone();
                std::thread::spawn(move || {
                    let mut reader=BufReader::new(stream.try_clone().unwrap());
                    loop {
                        let mut line=String::new();
                        if reader.read_line(&mut line).unwrap_or(0)==0 { break; }
                        let request:Value=serde_json::from_str(&line).unwrap();
                        if request["op"]=="command" {
                            // 実行したが、答えを書く前に切れた
                            commands.fetch_add(1,Ordering::Relaxed);
                            break;
                        }
                        if writeln!(stream,"{}",json!({"ok":true,"result":{"frame":1}})).is_err() { break; }
                    }
                });
            }
        });
    }
    // 読み取りの問い合わせで、使い回せる接続ができる
    control::request(address,&json!({"op":"clock"})).unwrap();
    assert_eq!(accepted.load(Ordering::Relaxed),1);
    // 操作は新しい接続で送る。答えが無いまま切れたら失敗にし、送り直さない
    let error=control::request(address,&json!({"op":"command","command":{"cmd":"tap"}})).unwrap_err();
    assert!(error.to_string().contains("without answering"),"{error}");
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(commands.load(Ordering::Relaxed),1,"tap は1回だけ届く");
    assert_eq!(accepted.load(Ordering::Relaxed),2,"操作は使い回しの接続に載せない");
    // 読み取りの問い合わせは、続けて使い回せる
    control::request(address,&json!({"op":"clock"})).unwrap();
    control::request(address,&json!({"op":"clock"})).unwrap();
    assert_eq!(accepted.load(Ordering::Relaxed),2,"最初の接続を使い回す");
}

/// 状態を変える操作で開いた接続は、成功しても使い回さない。読み取りは、読み取りで開いた接続を使い続ける
#[test]
fn connections_opened_for_state_changing_requests_are_not_reused() {
    use std::io::Write;
    let listener=std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address=listener.local_addr().unwrap();
    std::thread::spawn(move || {
        // 接続ごとに番号を付け、答えにその番号を入れる
        for (n,stream) in listener.incoming().enumerate() {
            let Ok(mut stream)=stream else { break };
            std::thread::spawn(move || {
                let mut reader=BufReader::new(stream.try_clone().unwrap());
                loop {
                    let mut line=String::new();
                    if reader.read_line(&mut line).unwrap_or(0)==0 { break; }
                    if writeln!(stream,"{}",json!({"ok":true,"result":{"connection":n}})).is_err() { break; }
                }
            });
        }
    });
    assert_eq!(control::request(address,&json!({"op":"clock"})).unwrap()["connection"],0);
    // 操作は新しい接続で送る
    assert_eq!(control::request(address,&json!({"op":"save"})).unwrap()["connection"],1);
    // 次の読み取りは、操作の接続ではなく、最初の読み取りの接続を使い回す
    assert_eq!(control::request(address,&json!({"op":"clock"})).unwrap()["connection"],0);
}

#[test]
fn get_returns_one_item_by_key_or_index() {
    let mut host=Running::start();
    let out=host.cli(&["fixture","get","1"]);
    assert!(out.status.success(),"{}",String::from_utf8_lossy(&out.stdout));
    let one:Value=serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(one["data"]["id"],1,"{one}");
    let out=host.cli(&["fixture","get","--index","0"]);
    let first:Value=serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(first["index"],0);
    assert!(first["data"].is_object());
    // 引数が無ければ一覧
    let out=host.cli(&["fixture","get"]);
    assert!(serde_json::from_slice::<Value>(&out.stdout).unwrap().is_array());
    // 無い ID は失敗
    let out=host.cli(&["fixture","get","999"]);
    assert!(!out.status.success());
    host.stop();
}

#[test]
fn fixture_get_accepts_a_name() {
    let host = Running::start_with(|project| {
        project.fixtures[0].name = "客席照明".into();
        project.fixtures[1].name = "binding:1".into();
    });
    for (name, id) in [("客席照明", 1), ("binding:1", 2)] {
        let out = host.cli(&["fixture", "get", name]);
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let one: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(one["data"]["id"], id);
    }
    let ambiguous = host.cli(&["fixture", "get", "1", "--index", "1"]);
    assert!(!ambiguous.status.success());
}

#[test]
fn fixture_get_does_not_transfer_unselected_items() {
    let host = Running::start_with(|project| {
        project.fixtures[1].name = "x".repeat(4 * 1024 * 1024);
    });
    let all = host.cli(&["fixture", "get"]);
    assert!(!all.status.success());
    assert!(String::from_utf8_lossy(&all.stderr).contains("response is too large"));
    let one = host.cli(&["fixture", "get", "1"]);
    assert!(one.status.success(), "{}", String::from_utf8_lossy(&one.stderr));
    let result: Value = serde_json::from_slice(&one.stdout).unwrap();
    assert_eq!(result["data"]["id"], 1);
}

/// #108・#114・#116: 空行の読み飛ばし、接続数の上限で断る答え、記録の t_ms
#[test]
fn blank_lines_busy_replies_and_recording_time() {
    use std::io::Write;
    let mut host=Running::start();
    // 空行は答えずに読み飛ばし、次の要求に答える
    let mut stream=std::net::TcpStream::connect(host.address).unwrap();
    let mut reader=BufReader::new(stream.try_clone().unwrap());
    write!(stream,"\n\n{}\n",json!({"op":"clock"})).unwrap();
    let mut line=String::new();
    reader.read_line(&mut line).unwrap();
    assert_eq!(serde_json::from_str::<Value>(&line).unwrap()["ok"],true,"{line}");
    drop((stream,reader));

    // 上限まで接続を開いたままにすると、次の要求は「実行していない」と分かる答えで断られる
    let held:Vec<_>=(0..32).map(|_|std::net::TcpStream::connect(host.address).unwrap()).collect();
    std::thread::sleep(Duration::from_millis(200));
    let error=control::request(host.address,&json!({"op":"command","command":{"cmd":"tap"}})).unwrap_err().to_string();
    assert!(error.contains("too many control connections") && error.contains("not run"),"{error}");
    drop(held);
    std::thread::sleep(Duration::from_millis(300));

    // ctl record の t_ms は記録の開始から数え、本体の時間は engine_t_ms に入る
    std::thread::sleep(Duration::from_millis(300));
    let path=host.dir.join("rec.jsonl");
    host.request(json!({"op":"record_start","file":path}));
    std::thread::sleep(Duration::from_millis(100));
    host.request(json!({"op":"record_stop"}));
    let events:Vec<Value>=std::fs::read_to_string(&path).unwrap().lines().map(|l|serde_json::from_str(l).unwrap()).collect();
    assert_eq!(events[0]["t_ms"],0);
    assert!(events[0]["engine_t_ms"].as_u64().unwrap()>=300);
    let first_frame=events.iter().find(|e|e["type"]=="frame").unwrap();
    assert!(first_frame["t_ms"].as_u64().unwrap()<1000,"{first_frame}");
    host.stop();
}

#[test]
fn preview_clients_start_stream_and_stop_the_preview_server() {
    let mut host=Running::start();
    let cli=|args:&[&str]| -> Value {
        let out=host.cli(args);
        assert!(out.status.success(),"{}",String::from_utf8_lossy(&out.stderr));
        serde_json::from_slice::<Value>(&out.stdout).unwrap()
    };
    let status=cli(&["preview","status"]);
    assert_eq!((status["available"].clone(),status["running"].clone(),status["clients"].clone()),(json!(true),json!(false),json!(0)));
    let started=cli(&["preview","start"]);
    assert_eq!(started["running"],true);
    let url=started["url"].as_str().unwrap().to_string();
    assert!(url.starts_with("http://127.0.0.1:"),"{url}");
    assert_eq!(cli(&["preview","start"])["url"],url.as_str(),"2回目の start で別のサーバーを起動した");

    // 画面を開くと、安全処理後の値が SSE で届く
    let address=url.trim_start_matches("http://").trim_end_matches('/').to_string();
    let mut stream=std::net::TcpStream::connect(&address).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    std::io::Write::write_all(&mut stream,format!("GET /events HTTP/1.1\r\nHost: {address}\r\n\r\n").as_bytes()).unwrap();
    let mut got=String::new();
    let mut buf=[0u8;4096];
    while !got.contains("event: dmx\ndata: 0 ") {
        let n=std::io::Read::read(&mut stream,&mut buf).unwrap();
        assert!(n>0,"値が届かない: {got}");
        got.push_str(&String::from_utf8_lossy(&buf[..n]));
    }
    assert_eq!(cli(&["preview","status"])["clients"],1);

    assert_eq!(cli(&["preview","stop"])["stopped"],true);
    assert_eq!(cli(&["preview","status"])["running"],false);
    assert_eq!(cli(&["preview","stop"])["stopped"],false);
    let bad=host.cli(&["preview","close"]);
    assert!(!bad.status.success());
    host.stop();
}
