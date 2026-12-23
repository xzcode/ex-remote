//! Supervise the trusted, locally installed diagnostic executable.
//! This interface does not accept arbitrary executable paths, commands,
//! environment variables, file transfers, capture requests or system input.
use serde::Serialize;
use remote_ex_desktop_features::power::{PowerAction,PowerReview};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{IpAddr, SocketAddr},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender, TryRecvError},
        Arc, Mutex, MutexGuard,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use tauri::{Manager, State, WebviewWindow};

const SESSION_LIMIT: Duration = Duration::from_secs(180);
const MAX_LINE: u64 = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Stage { Idle, Starting, AwaitingApproval, Connecting, Listening, Connected, Stopping, Passed, Failed, Canceled }
impl Stage {
    fn active(self) -> bool {
        matches!(self, Self::Starting | Self::AwaitingApproval | Self::Connecting | Self::Listening | Self::Connected | Self::Stopping)
    }
}

#[derive(Clone, Serialize)]
pub struct Snapshot {
    stage: Stage,
    active: bool,
    local_key: Option<String>,
    detail: Option<String>,
    profile: Profile,
    input_released: bool,
    device_id: Option<String>,
    peer_id: Option<String>,
    decoded_fps: Option<f64>,
    decoded_bps: Option<u64>,
    transfer_done: Option<u64>,
    transfer_total: Option<u64>,
    transfer_verified: bool,
    transfer_paused: bool,
    checkpoint_saved: Option<u64>,
    directory_entries: Option<u32>,
    clipboard_sent: Option<u32>,
    clipboard_received: Option<u32>,
    catalog:Vec<remote_ex_desktop_features::directory::Entry>,
    catalog_ready:bool,
    catalog_selected:Option<usize>,
    manage_review:Option<remote_ex_desktop_features::directory::managed::Review>,
    manage_token:Option<String>,
    manage_submitted:bool,
    manage_approved:bool,
    manage_applied:Option<usize>,
    power_review:Option<PowerReview>,
    power_approved:bool,
    power_receipt:Option<PowerReview>,
    power_accepted:Option<PowerAction>,
    power_os_submitted:bool,
    privacy_available:bool,
    privacy_paused:bool,
    privacy_pending:Option<bool>,
    secondary_control:bool,
    armed:bool,
    password_access:bool,
    password_authenticated:bool,
    password_retry:u8,
    armed_wait:u64,
    saved_policy:bool,
    service_running:bool,
    service_limit:u8,
    service_completed:u8,
    service_expires_at:Option<u64>,
    server_scope:Option<String>,
    extended:bool,
    stream_quality:Option<String>,
    stream_decoded:Option<String>,
    resume_offset: Option<u64>,
    audio_volume: Option<u8>,
    network_bps: Option<u64>,
    rtt_ms: Option<u32>,
    loss_pct: Option<f64>,
    route_type: Option<String>,
    #[serde(skip)] net_at:Option<Instant>,
    #[serde(skip)] view_at:Option<Instant>,
}
impl Snapshot {
    fn expire_metrics(&mut self,now:Instant){
        let connected=self.active&&self.stage==Stage::Connected;
        let fresh=|at:Option<Instant>|at.is_some_and(|t|now.saturating_duration_since(t)<Duration::from_secs(4));
        if !connected||!fresh(self.net_at){self.network_bps=None;self.rtt_ms=None;self.loss_pct=None;self.route_type=None;}
        if !connected||!fresh(self.view_at){self.decoded_fps=None;self.decoded_bps=None;}
    }
}
impl Default for Snapshot {
    fn default() -> Self {
        Self { stage: Stage::Idle, active: false, local_key: None, detail: None, profile: Profile::Diagnostic, input_released: false, device_id: None, peer_id: None, decoded_fps: None, decoded_bps: None, transfer_done:None, transfer_total:None, transfer_verified:false, transfer_paused:false, checkpoint_saved:None, directory_entries:None, clipboard_sent:None, clipboard_received:None, catalog:Vec::new(), catalog_ready:false,catalog_selected:None,manage_review:None,manage_token:None,manage_submitted:false,manage_approved:false,manage_applied:None,power_review:None,power_approved:false,power_receipt:None,power_accepted:None,power_os_submitted:false,privacy_available:false,privacy_paused:false,privacy_pending:None,secondary_control:false,armed:false,password_access:false,password_authenticated:false,password_retry:0,armed_wait:300,saved_policy:false,service_running:false,service_limit:0,service_completed:0,service_expires_at:None,server_scope:None,extended:false,stream_quality:None,stream_decoded:None,resume_offset:None, audio_volume:None, network_bps:None, rtt_ms:None, loss_pct:None, route_type:None, net_at:None, view_at:None }
    }
}

/// Local support evidence is an explicit allowlist, never a serialized
/// Snapshot. The latter contains keys, paths, catalog and peer details.
#[derive(Debug,Serialize)]
struct SessionEvidence{
    slot:Option<u8>,stage:Stage,profile:Profile,active:bool,worker_running:bool,
    input_release_observed:bool,extended:bool,privacy_paused:bool,service_running:bool,
    route:Option<&'static str>,decoded_fps:Option<f64>,decoded_bps:Option<u64>,
    network_bps:Option<u64>,rtt_ms:Option<u32>,loss_pct:Option<f64>,
    transfer_done:Option<u64>,transfer_total:Option<u64>,transfer_verified:bool,
    transfer_paused:bool,checkpoint_saved:Option<u64>,resume_offset:Option<u64>,
}
impl SessionEvidence{
    fn from_snapshot(s:&Snapshot,slot:Option<u8>,worker_running:bool)->Self{
        // No current-throughput claim: these are last reported measurements.
        // Inactive snapshots retain transfer receipts, not live network data.
        let connected=s.stage==Stage::Connected&&s.active;
        let (done,total)=match(s.transfer_done,s.transfer_total){
            (Some(d),Some(t)) if d<=t&&t<=remote_ex_desktop_features::exchange::MAX_FILE=>(Some(d),Some(t)),
            _=>(None,None),
        };
        Self{slot,stage:s.stage,profile:s.profile,active:s.active,worker_running,
            input_release_observed:s.input_released,extended:s.extended,privacy_paused:s.privacy_paused,service_running:s.service_running,
            route:if connected{match s.route_type.as_deref(){Some("direct")=>Some("direct"),Some("relay")=>Some("relay"),_=>None}}else{None},
            decoded_fps:s.decoded_fps.filter(|v|connected&&v.is_finite()&&(0.0..=120.0).contains(v)),
            decoded_bps:s.decoded_bps.filter(|v|connected&&*v<=20_000_000_000),
            network_bps:s.network_bps.filter(|v|connected&&*v<=100_000_000_000),
            rtt_ms:s.rtt_ms.filter(|v|connected&&*v<=120_000),
            loss_pct:s.loss_pct.filter(|v|connected&&v.is_finite()&&(0.0..=100.0).contains(v)),
            transfer_done:done,transfer_total:total,transfer_verified:s.transfer_verified,
            transfer_paused:s.active&&s.transfer_paused,
            checkpoint_saved:s.checkpoint_saved.filter(|v|*v>0&&*v<=remote_ex_desktop_features::exchange::MAX_FILE),
            resume_offset:s.resume_offset.filter(|v|*v>0&&*v<=remote_ex_desktop_features::exchange::MAX_FILE)}
    }
}
#[derive(Serialize)]
pub struct SupportReport{
    schema:u32,app_version:&'static str,platform:&'static str,architecture:&'static str,
    build_commit:Option<&'static str>,lan:SessionEvidence,routed:[SessionEvidence;3],
    registration:crate::presence::SupportEvidence,
}
fn support_report(manager:&SessionManager,managers:&RoutedManagers,presence:&crate::presence::PresenceManager)->SupportReport{
    let slots=locked(&managers.slots);
    let routed=std::array::from_fn(|i|SessionEvidence::from_snapshot(&slots.sessions[i].snapshot(),Some(i as u8),slots.sessions[i].busy()));
    SupportReport{schema:1,app_version:env!("CARGO_PKG_VERSION"),platform:std::env::consts::OS,architecture:std::env::consts::ARCH,
        build_commit:option_env!("REMOTE_EX_BUILD_COMMIT").filter(|s|s.len()==40&&s.bytes().all(|b|b.is_ascii_hexdigit())),
        lan:SessionEvidence::from_snapshot(&manager.snapshot(),None,manager.busy()),routed,registration:presence.support_evidence()}
}
#[tauri::command]
pub fn session_support_report(window:WebviewWindow,manager:State<'_,SessionManager>,managers:State<'_,RoutedManagers>,presence:State<'_,crate::presence::PresenceManager>,confirmed:bool)->Result<SupportReport,String>{
    require_main(&window)?;
    if !confirmed{return Err("Explicit local diagnostic report request required".into());}
    // Read-only, safe during a session; no new network or media activity.
    Ok(support_report(&manager,&managers,&presence))
}

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}
fn stage(shared: &Mutex<Snapshot>, next: Stage, detail: Option<String>) {
    let mut state = locked(shared);
    state.stage = next;
    state.active = next.active();
    state.detail = detail;
    if !state.active { state.local_key = None; }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Profile { Diagnostic, SecureTest, Screen, Control, RoutedTest, RoutedView, RoutedControl, RoutedFileHost, RoutedFileController, RoutedTextHost, RoutedTextController, RoutedPngHost, RoutedPngController, RoutedAudio, RoutedDirectoryHost, RoutedDirectoryController, RoutedClipboardSync, RoutedCatalog, RoutedAvView, RoutedAvControl, RoutedManage, RoutedCatalogBatch, RoutedPower }
impl Profile {
    fn parse(value: &str) -> Result<Self, String> {
        match value {
            "diagnostic" => Ok(Self::Diagnostic),
            "secure_test" => Ok(Self::SecureTest),
            "screen" => Ok(Self::Screen),
            "control" => Ok(Self::Control),
            _ => Err("Unknown session profile".into()),
        }
    }
    fn routed(self)->bool{matches!(self,Self::RoutedTest|Self::RoutedView|Self::RoutedControl|Self::RoutedAvView|Self::RoutedAvControl)||self.exchange().is_some()||matches!(self,Self::RoutedAudio|Self::RoutedClipboardSync|Self::RoutedCatalog|Self::RoutedCatalogBatch|Self::RoutedManage|Self::RoutedPower)}
    fn transfer_receipt(self,host:bool)->Option<(&'static str,&'static str)>{
        let(kind,sends)=match self{
            Self::RoutedCatalog=>("catalog",host),
            Self::RoutedCatalogBatch=>("catalog_batch",host),
            p=>{let (kind,host_sends)=p.exchange()?;if !matches!(kind,"file"|"directory"){return None;} (kind,host_sends==host)}
        };
        Some((kind,if sends{"send"}else{"receive"}))
    }
    fn exchange(self)->Option<(&'static str,bool)>{match self{Self::RoutedFileHost=>Some(("file",true)),Self::RoutedFileController=>Some(("file",false)),Self::RoutedTextHost=>Some(("text",true)),Self::RoutedTextController=>Some(("text",false)),Self::RoutedPngHost=>Some(("png",true)),Self::RoutedPngController=>Some(("png",false)),Self::RoutedDirectoryHost=>Some(("directory",true)),Self::RoutedDirectoryController=>Some(("directory",false)),_=>None}}
    fn graceful(self)->bool{self.requires_release()||self.exchange().is_some()||matches!(self,Self::RoutedAudio|Self::RoutedClipboardSync|Self::RoutedCatalog|Self::RoutedCatalogBatch|Self::RoutedManage|Self::RoutedPower)}
    fn av(self)->bool{matches!(self,Self::RoutedAvView|Self::RoutedAvControl)}
    fn view(self)->bool{matches!(self,Self::RoutedView|Self::RoutedAvView)}
    fn audio(self)->bool{self==Self::RoutedAudio||self.av()}
    fn requires_release(self)->bool{matches!(self,Self::Control|Self::RoutedControl|Self::RoutedView|Self::RoutedAvView|Self::RoutedAvControl)}
    fn key_len(self) -> usize { if self == Self::Diagnostic || self.routed() { 64 } else { 128 } }
    fn consent(self, host: bool) -> &'static str {
        match self {
            Self::Diagnostic => "ALLOW DIAGNOSTIC",
            Self::SecureTest => "ALLOW TEST VIEW",
            Self::Screen if host => "SHARE SCREEN",
            Self::Screen => "ALLOW SCREEN VIEW",
            Self::Control if host => "ALLOW SCREEN AND INPUT",
            Self::Control => "ALLOW REMOTE INPUT",
            Self::RoutedTest => "ALLOW ROUTED TEST",
            Self::RoutedView if host=>"ALLOW ROUTED SCREEN",
            Self::RoutedView=>"ALLOW ROUTED VIEW",
            Self::RoutedControl if host=>"ALLOW ROUTED SCREEN AND INPUT",
            Self::RoutedControl=>"ALLOW ROUTED INPUT",
            Self::RoutedAvView if host=>"ALLOW ROUTED SCREEN AND AUDIO",
            Self::RoutedAvView=>"ALLOW ROUTED VIEW AND PLAY AUDIO",
            Self::RoutedAvControl if host=>"ALLOW ROUTED SCREEN AUDIO AND INPUT",
            Self::RoutedAvControl=>"ALLOW ROUTED INPUT AND PLAY AUDIO",
            Self::RoutedFileHost|Self::RoutedFileController=>if self.exchange().unwrap().1==host{"ALLOW SEND FILE"}else{"ALLOW RECEIVE FILE"},
            Self::RoutedTextHost|Self::RoutedTextController=>if self.exchange().unwrap().1==host{"ALLOW SEND CLIPBOARD TEXT"}else{"ALLOW RECEIVE CLIPBOARD TEXT"},
            Self::RoutedPngHost|Self::RoutedPngController=>if self.exchange().unwrap().1==host{"ALLOW SEND CLIPBOARD IMAGE"}else{"ALLOW RECEIVE CLIPBOARD IMAGE"},
            Self::RoutedAudio=>if host{"ALLOW SEND SYSTEM AUDIO"}else{"ALLOW PLAY SYSTEM AUDIO"},
            Self::RoutedClipboardSync=>"ALLOW LIVE CLIPBOARD TEXT SYNC",
            Self::RoutedCatalog=>if host{"ALLOW LIST AND DOWNLOAD SELECTED ROOT"}else{"ALLOW BROWSE AND RECEIVE ONE FILE"},
            Self::RoutedCatalogBatch=>if host{"ALLOW LIST AND DOWNLOAD FOUR FILES"}else{"ALLOW BROWSE AND RECEIVE FILE BATCH"},
            Self::RoutedManage=>if host{"ALLOW REVIEW FILE CHANGES"}else{"ALLOW PROPOSE FILE CHANGES"},
            Self::RoutedPower=>if host{"ALLOW REVIEW ONE POWER REQUEST"}else{"ALLOW PROPOSE ONE POWER REQUEST"},
            Self::RoutedDirectoryHost|Self::RoutedDirectoryController=>if self.exchange().unwrap().1==host{"ALLOW SEND DIRECTORY"}else{"ALLOW RECEIVE DIRECTORY"},
        }
    }
}
fn key_valid(value: &str, profile: Profile) -> bool {
    value.len() == profile.key_len() && value.bytes().all(|b| b.is_ascii_hexdigit())
        && value.as_bytes().chunks_exact(64).all(|key| key.iter().any(|b| *b != b'0'))
}
fn local_endpoint(value: &str) -> Result<SocketAddr, String> {
    let addr: SocketAddr = value.trim().parse().map_err(|_| "Enter an IP address and port".to_string())?;
    let allowed = match addr.ip() {
        IpAddr::V4(ip) => ip.is_loopback() || ip.is_private(),
        IpAddr::V6(ip) => ip.is_loopback(),
    };
    if !allowed || addr.port() == 0 {
        return Err("Use a specific private or loopback address and a nonzero port".into());
    }
    Ok(addr)
}

fn sidecar_path(profile: Profile) -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let parent = exe.parent().ok_or("Cannot find application directory")?;
    let name = match (profile, cfg!(windows)) {
        (Profile::Diagnostic, true) => "lan_diagnostic.exe",
        (Profile::Diagnostic, false) => "lan_diagnostic",
        (Profile::Control, true) => "lan_control.exe",
        (Profile::Control, false) => "lan_control",
        (Profile::RoutedTest,true)=>"routed_diagnostic.exe",
        (Profile::RoutedTest,false)=>"routed_diagnostic",
        (Profile::RoutedView|Profile::RoutedControl|Profile::RoutedPower,false) if cfg!(target_os="linux")=>"routed_x11_view",
        (p,true) if p.exchange().is_some()=>"routed_control.exe",
        (p,false) if p.exchange().is_some()=>"routed_control",
        (Profile::RoutedView|Profile::RoutedControl|Profile::RoutedAvView|Profile::RoutedAvControl|Profile::RoutedAudio|Profile::RoutedClipboardSync|Profile::RoutedCatalog|Profile::RoutedCatalogBatch|Profile::RoutedManage|Profile::RoutedPower,true)=>"routed_control.exe",
        (Profile::RoutedView|Profile::RoutedControl|Profile::RoutedAvView|Profile::RoutedAvControl|Profile::RoutedAudio|Profile::RoutedClipboardSync|Profile::RoutedCatalog|Profile::RoutedCatalogBatch|Profile::RoutedManage|Profile::RoutedPower,false)=>"routed_control",
        (_, true) => "lan_view.exe",
        (_, false) => "lan_view",
    };
    let path = parent.join(name);
    // Deliberately no PATH lookup, user-selected binary or shell.
    if !path.is_file() {
        return Err("Native media diagnostic is not installed next to the application executable. See the development setup instructions.".into());
    }
    crate::runtime_check::verify_component(parent,name)?;
    if profile.av()||profile==Profile::RoutedAudio{
        #[cfg(target_os="macos")]
        crate::runtime_check::verify_component(parent,"remote-ex-mac-audio")?;
    }
    Ok(path)
}

enum WorkerCommand { Approve(String), Pause(bool), Volume(u8), CatalogSelect(usize), CatalogBatch(Vec<usize>), ManagePlan(String), ManageApprove(String), PowerApprove(PowerReview), Privacy(bool) }
enum Output { Stdout(String), Stderr(String), Invalid }
struct Worker { tx: SyncSender<WorkerCommand>, stop: Arc<AtomicBool>, join: JoinHandle<()> }
struct ChildGuard(Child);
impl Drop for ChildGuard {
    fn drop(&mut self) {
        // A direct child only, never a system-wide process kill.
        if !matches!(self.0.try_wait(), Ok(Some(_))) { let _ = self.0.kill(); }
        let _ = self.0.wait();
    }
}

fn reader<R: Read + Send + 'static>(
    input: R, sender: SyncSender<Output>, overflow: Arc<AtomicBool>, stderr: bool,
) {
    thread::spawn(move || {
        let mut reader = BufReader::new(input);
        loop {
            let mut line = Vec::new();
            let n = match reader.by_ref().take(MAX_LINE).read_until(b'\n', &mut line) {
                Ok(n) => n,
                Err(_) => { let _ = sender.try_send(Output::Invalid); return; }
            };
            if n == 0 { return; }
            if n as u64 == MAX_LINE && line.last() != Some(&b'\n') {
                overflow.store(true, Ordering::Release);
                return;
            }
            let line = String::from_utf8_lossy(&line).trim_end().to_owned();
            let message = if stderr { Output::Stderr(line) } else { Output::Stdout(line) };
            if sender.try_send(message).is_err() {
                overflow.store(true, Ordering::Release);
                return;
            }
        }
    });
}

fn handle_output(shared: &Mutex<Snapshot>, output: Output, pass: &mut bool, failure: &mut Option<String>) {
    match output {
        Output::Invalid => *failure = Some("Invalid diagnostic process output".into()),
        Output::Stderr(text) => {
            if let Some(reason) = text.strip_prefix("FAIL: ") {
                // Bound the error detail; Vue renders it as text, not HTML.
                *failure = Some(reason.chars().take(350).collect());
            }
        }
        Output::Stdout(text) => {
            if let Some(key) = text.strip_prefix("KEY ") {
                let mut snapshot = locked(shared);
                if snapshot.stage == Stage::Starting && key_valid(key, snapshot.profile) {
                    snapshot.local_key = Some(key.to_ascii_lowercase());
                    snapshot.stage = Stage::AwaitingApproval;
                } else {
                    *failure = Some("Unexpected diagnostic identity".into());
                }
            } else if let Some(id)=text.strip_prefix("ONLINE ") {
                let mut snapshot=locked(shared);
                let expected=snapshot.local_key.as_ref().and_then(|k|remote_ex_signaling::decode_hex::<32>(k).ok()).map(|k|remote_ex_signaling::hex(&remote_ex_security::fingerprint(&k)));
                if snapshot.profile.routed()&&expected.as_deref()==Some(id){snapshot.device_id=Some(id.into());if snapshot.password_access&&snapshot.stage==Stage::AwaitingApproval{snapshot.stage=Stage::Connecting;}}
                else{*failure=Some("Unexpected routed registration identity".into());}
            } else if text=="PASSWORD_AUTHENTICATED" {
                let mut s=locked(shared);
                if s.password_access&&!s.password_authenticated&&s.password_retry==0&&matches!(s.stage,Stage::Connecting|Stage::Listening){
                    s.password_authenticated=true;
                }else{*failure=Some("Unexpected password authentication marker".into());}
            } else if matches!(text.as_str(),"PASSWORD_WAIT_REFRESH"|"PASSWORD_WAIT_REJECTED") {
                let mut s=locked(shared);
                if s.password_access&&s.armed&&!s.password_authenticated&&s.password_retry==0&&s.stage==Stage::Listening{
                    s.password_retry=if text=="PASSWORD_WAIT_REFRESH"{2}else{1};
                }else{*failure=Some("Unexpected password wait marker".into());}
            } else if text.starts_with("LISTENING ") {
                let current = locked(shared).stage;
                if current == Stage::Connecting { stage(shared, Stage::Listening, None); }
            } else if matches!(text.as_str(), "CONNECTED" | "CONNECTED TEST VIEW")
                || text.starts_with("CONNECTED SCREEN VIEW") || text.starts_with("CONNECTED CONTROL") || text.starts_with("CONNECTED ROUTED ") {
                let current = locked(shared).stage;
                if matches!(current, Stage::Connecting | Stage::Listening) {
                    stage(shared, Stage::Connected, None);
                }
            } else if let Some(metrics)=text.strip_prefix("STREAM_QUALITY "){
                let fields=metrics.split_ascii_whitespace().map(str::parse::<u32>).collect::<Result<Vec<_>,_>>();
                if let Ok(v)=fields{if v.len()==6&&v[0]<=3&&(1..=3).contains(&v[1])&&(16..=3840).contains(&v[2])&&(16..=2160).contains(&v[3])&&(1..=60).contains(&v[4])&&(100_000..=20_000_000).contains(&v[5]){
                    let mut s=locked(shared);if s.extended{s.stream_quality=Some(format!("{} x {} / {} fps / {} kbps",v[2],v[3],v[4],v[5]/1000));}
                }}
            } else if let Some(metrics)=text.strip_prefix("STREAM_DECODED "){
                let fields=metrics.split_ascii_whitespace().map(str::parse::<u32>).collect::<Result<Vec<_>,_>>();
                if let Ok(v)=fields{if v.len()==2&&(16..=3840).contains(&v[0])&&(16..=2160).contains(&v[1]){
                    let mut s=locked(shared);if s.extended{s.stream_decoded=Some(format!("{} x {}",v[0],v[1]));}
                }}
            } else if let Some(metrics)=text.strip_prefix("VIEW_STATS ") {
                let mut fields=metrics.split_ascii_whitespace();
                if let (Some(fps),Some(bps),None)=(fields.next().and_then(|s|s.parse::<f64>().ok()),fields.next().and_then(|s|s.parse::<u64>().ok()),fields.next()) {
                    if fps.is_finite()&&(0.0..=120.0).contains(&fps)&&bps<=20_000_000_000 {let mut snap=locked(shared);snap.decoded_fps=Some(fps);snap.decoded_bps=Some(bps);snap.view_at=Some(Instant::now());}
                }
            } else if let Some(metrics)=text.strip_prefix("NET_STATS ") {
                let fields:Vec<_>=metrics.split_ascii_whitespace().collect();
                if fields.len()==4{
                    let mut snap=locked(shared);
                    snap.network_bps=fields[0].parse::<u64>().ok().filter(|v|*v<=100_000_000_000);
                    snap.rtt_ms=fields[1].parse::<u32>().ok().filter(|v|*v<=120_000);
                    snap.loss_pct=fields[2].parse::<f64>().ok().filter(|v|v.is_finite()&&(0.0..=100.0).contains(v));
                    snap.route_type=match fields[3]{"direct"|"relay"=>Some(fields[3].into()),_=>None};
                    snap.net_at=Some(Instant::now());
                }
            } else if let Some(progress)=text.strip_prefix("TRANSFER_PROGRESS ") {
                let mut fields=progress.split_ascii_whitespace();
                if let (Some(done),Some(total),None)=(fields.next().and_then(|s|s.parse::<u64>().ok()),fields.next().and_then(|s|s.parse::<u64>().ok()),fields.next()){
                    let mut snap=locked(shared);if (snap.profile.exchange().is_some()||matches!(snap.profile,Profile::RoutedCatalog|Profile::RoutedCatalogBatch)&&snap.catalog_selected.is_some())&&done<=total&&total<=64*1024*1024{snap.transfer_done=Some(done);snap.transfer_total=Some(total);}
                }
            } else if let Some(v)=text.strip_prefix("AUDIO_VOLUME "){
                let mut snap=locked(shared);if snap.profile.audio(){snap.audio_volume=v.parse::<u8>().ok().filter(|v|*v<=100);}
            } else if matches!(text.as_str(),"SHARING_PAUSED"|"SHARING_RESUMED"){
                let mut s=locked(shared);let paused=text=="SHARING_PAUSED";
                if s.privacy_available&&s.stage==Stage::Connected&&s.privacy_pending==Some(paused){
                    s.privacy_paused=paused;s.privacy_pending=None;
                }else{*failure=Some("Unexpected local sharing-pause confirmation".into());}
            } else if let Some(line)=text.strip_prefix("POWER_REVIEW "){
                let mut s=locked(shared);
                let parsed=line.split_once(' ').and_then(|(token,action)|Some(PowerReview{action:PowerAction::parse(action).ok()?,token:token.to_owned()})).filter(|v|v.validate().is_ok());
                if s.profile==Profile::RoutedPower&&s.stage==Stage::Connected&&s.power_review.is_none()&&parsed.is_some(){s.power_review=parsed;}
                else{*failure=Some("Invalid local power review".into());}
            } else if let Some(line)=text.strip_prefix("POWER_AUTHORIZED "){
                let mut s=locked(shared);
                let parsed=line.split_once(' ').and_then(|(token,action)|Some(PowerReview{action:PowerAction::parse(action).ok()?,token:token.to_owned()})).filter(|v|v.validate().is_ok());
                if s.profile==Profile::RoutedPower&&s.power_approved&&s.power_review.is_some()&&s.power_review==parsed&&s.power_receipt.is_none(){s.power_receipt=parsed;}
                else{*failure=Some("Power receipt does not match local approval".into());}
            } else if let Some(action)=text.strip_prefix("POWER_ACCEPTED "){
                let mut s=locked(shared);
                if s.profile==Profile::RoutedPower&&s.power_accepted.is_none(){match PowerAction::parse(action){Ok(a)=>s.power_accepted=Some(a),Err(e)=>*failure=Some(e)}}
                else{*failure=Some("Unexpected power approval receipt".into());}
            } else if let Some(line)=text.strip_prefix("MANAGE_REVIEW "){
                let mut snap=locked(shared);
                if snap.profile==Profile::RoutedManage&&snap.stage==Stage::Connected&&snap.manage_review.is_none(){
                    let review=line.split_once(' ').and_then(|(token,json)|{
                        if token.len()!=64||!token.bytes().all(|b|b.is_ascii_hexdigit())||json.len()>remote_ex_desktop_features::directory::managed::MAX_REVIEW_BYTES{return None;}
                        let r:remote_ex_desktop_features::directory::managed::Review=serde_json::from_str(json).ok()?;
                        if r.items.is_empty()||r.items.len()>4{return None;}
                        Some((token.to_owned(),r))
                    });
                    if let Some((token,review))=review{snap.manage_token=Some(token);snap.manage_review=Some(review);}else{*failure=Some("Invalid local file review".into());}
                }
            } else if let Some(n)=text.strip_prefix("MANAGE_APPLIED "){
                let mut snap=locked(shared);
                if snap.profile==Profile::RoutedManage{
                    snap.manage_applied=n.parse::<usize>().ok().filter(|v|(1..=4).contains(v));
                    if snap.manage_applied.is_none(){*failure=Some("Invalid file change receipt".into());}
                }
            } else if let Some(line)=text.strip_prefix("CATALOG_ENTRY "){
                let mut snap=locked(shared);
                if matches!(snap.profile,Profile::RoutedCatalog|Profile::RoutedCatalogBatch|Profile::RoutedManage)&&snap.stage==Stage::Connected&&!snap.catalog_ready{
                    let valid=line.split_once(' ').and_then(|(i,json)|{
                        if i.parse::<usize>().ok()!=Some(snap.catalog.len())||snap.catalog.len()>=256{return None;}
                        serde_json::from_str::<remote_ex_desktop_features::directory::Entry>(json).ok()
                    });
                    if let Some(entry)=valid{snap.catalog.push(entry);}else{*failure=Some("Invalid catalog entry output".into());}
                }
            } else if let Some(n)=text.strip_prefix("CATALOG_READY "){
                let mut snap=locked(shared);
                if matches!(snap.profile,Profile::RoutedCatalog|Profile::RoutedCatalogBatch|Profile::RoutedManage)&&snap.stage==Stage::Connected&&!snap.catalog_ready{
                    let valid=n.parse::<usize>().ok()==Some(snap.catalog.len())
                        &&serde_json::to_vec(&snap.catalog).ok().and_then(|b|remote_ex_desktop_features::directory::decode_catalog(&b).ok()).is_some();
                    if valid{snap.catalog_ready=true;}else{*failure=Some("Invalid catalog manifest output".into());}
                }
            } else if let Some(n)=text.strip_prefix("CLIPBOARD_SYNC_COUNTS "){
                let mut s=locked(shared);if s.profile==Profile::RoutedClipboardSync{
                    let vals:Vec<_>=n.split_ascii_whitespace().filter_map(|v|v.parse::<u32>().ok()).collect();
                    if vals.len()==2&&vals.iter().all(|v|*v<=60){s.clipboard_sent=Some(vals[0]);s.clipboard_received=Some(vals[1]);}
                }
            } else if let Some(n)=text.strip_prefix("DIRECTORY_CONTENT "){
                let mut snap=locked(shared);if snap.profile.exchange().is_some_and(|(k,_)|k=="directory"){
                    snap.directory_entries=n.split_ascii_whitespace().next().and_then(|v|v.parse::<u32>().ok()).filter(|v|*v<=256);
                }
            } else if let Some(n)=text.strip_prefix("CHECKPOINT_SAVED "){
                let mut s=locked(shared);if s.profile.exchange().is_some_and(|(k,_)|k=="file"){s.checkpoint_saved=n.parse::<u64>().ok().filter(|v|*v>0&&*v<=64*1024*1024);}
            } else if let Some(n)=text.strip_prefix("TRANSFER_RESUME_OFFSET "){
                let mut s=locked(shared);if s.profile.exchange().is_some_and(|(k,_)|k=="file"){
                    let vals:Vec<_>=n.split_ascii_whitespace().filter_map(|v|v.parse::<u64>().ok()).collect();
                    if vals.len()==2&&vals[0]>0&&vals[0]<=vals[1]&&vals[1]<=64*1024*1024{s.resume_offset=Some(vals[0]);s.transfer_done=Some(vals[0]);s.transfer_total=Some(vals[1]);}
                }
            } else if text=="TRANSFER_PAUSED"||text=="TRANSFER_RESUMED"{
                let mut snap=locked(shared);if snap.profile.exchange().is_some_and(|(kind,_)|kind=="file"){snap.transfer_paused=text=="TRANSFER_PAUSED";}
            } else if text=="TRANSFER_VERIFIED" {
                let mut snap=locked(shared);if snap.profile.exchange().is_some()||matches!(snap.profile,Profile::RoutedCatalog|Profile::RoutedCatalogBatch){snap.transfer_verified=true;snap.transfer_paused=false;}
            } else if text == "INPUT_RELEASED" {
                let mut snapshot = locked(shared);
                if snapshot.profile.requires_release() { snapshot.input_released = true; }
            } else if text.starts_with("PASS HOST:") || text.starts_with("PASS CONTROLLER:")
                || text.starts_with("PASS HOST VIEW:") || text.starts_with("PASS CONTROLLER VIEW:")
                || text.starts_with("PASS HOST CONTROL:") || text.starts_with("PASS CONTROLLER CONTROL:") || text.starts_with("PASS ROUTED HOST:") || text.starts_with("PASS ROUTED CONTROLLER:") {
                *pass = true;
            }
        }
    }
}
#[derive(Clone)]
struct AutoApproval{peer_key:String,local_key:String,expires_at:u64,display_width:u32,display_height:u32,display_name:String,policy_path:PathBuf,policy:crate::policy::Policy,limit:u8,wait_seconds:u64,deadline:Instant,wall_deadline:u64}
impl AutoApproval{
    fn valid(&self)->bool{
        Instant::now()<self.deadline&&crate::policy::now().is_ok_and(|n|n<self.wall_deadline)
            &&crate::policy::get(&self.policy_path,&self.policy.server_id,&self.policy.device_id).is_ok_and(|p|p==self.policy)
    }
}
fn may_rearm(limit:u8,completed:u8,passed:bool,released:bool,stopped:bool,valid:bool)->bool{
    limit>1&&completed<limit&&passed&&released&&!stopped&&valid
}
#[derive(Clone)]
struct PasswordLaunch{code:String,secret:zeroize::Zeroizing<String>,repeat:bool}
fn may_rearm_password(s:&Snapshot,stopped:bool)->bool{
    !stopped&&s.password_access&&s.armed&&
        (s.stage==Stage::Passed&&s.password_authenticated&&s.input_released||
         s.stage==Stage::Failed&&!s.password_authenticated&&matches!(s.password_retry,1|2))
}
fn supervise(
    mut child: ChildGuard, commands: &Receiver<WorkerCommand>, shared: Arc<Mutex<Snapshot>>,
    profile: Profile, host: bool, stop: Arc<AtomicBool>, automatic:Option<AutoApproval>, password:Option<PasswordLaunch>,
) {
    let (tx, output) = mpsc::sync_channel(64);
    let overflow = Arc::new(AtomicBool::new(false));
    let mut stdin = child.0.stdin.take();
    let mut approved = false;
    if let Some(password)=password{
        // Secret goes only to the new child's retained private pipe.
        let delivered=stdin.as_mut().is_some_and(|pipe|writeln!(pipe,"{}\n{}",password.code,password.secret.as_str()).and_then(|_|pipe.flush()).is_ok());
        if !delivered{stage(&shared,Stage::Failed,Some("Cannot deliver local password setup".into()));return;}
        approved=true;
    }
    let mut power_delivered:Option<PowerReview>=None;
    let Some(stdout) = child.0.stdout.take() else {
        stage(&shared, Stage::Failed, Some("Missing process stdout".into())); return;
    };
    let Some(stderr) = child.0.stderr.take() else {
        stage(&shared, Stage::Failed, Some("Missing process stderr".into())); return;
    };
    reader(stdout, tx.clone(), overflow.clone(), false);
    reader(stderr, tx, overflow.clone(), true);
    let started = Instant::now();
    let mut pass = false;
    let mut failure = None;
    let mut stopping: Option<Instant> = None;
    let mut stop_error: Option<String> = None;
    let policy_watch=automatic.clone();
    let mut automatic=automatic;
    let mut clock=remote_ex_desktop_features::platform::LifecycleWatch::default();
    let mut next_policy_check=Instant::now();
    let mut privacy_sent:Option<(bool,Instant)>=None;
    let expires=automatic.as_ref().map(|a|a.expires_at.min(a.wall_deadline));
    let run_deadline=automatic.as_ref().map(|a|a.deadline);
    let remaining=expires.map(|e|Duration::from_secs(e.saturating_sub(crate::policy::now().unwrap_or(u64::MAX))));
    loop {
        for message in output.try_iter().take(64) {
            handle_output(&shared, message, &mut pass, &mut failure);
        }
        let expired=run_deadline.is_some_and(|d|Instant::now()>=d)||expires.is_some_and(|e|crate::policy::now().map_or(true,|now|now>=e))||remaining.is_some_and(|d|started.elapsed()>=d);
        let policy_changed=if Instant::now()>=next_policy_check{next_policy_check=Instant::now()+Duration::from_secs(1);policy_watch.as_ref().is_some_and(|a|!a.valid())}else{false};
        let clock_error=clock.check().err();
        if privacy_sent.is_some_and(|(value,_)|{let s=locked(&shared);s.privacy_pending.is_none()&&s.privacy_paused==value}){privacy_sent=None;}
        let reason = if let Some(e)=clock_error{Some(e)}
            else if privacy_sent.is_some_and(|(_,at)|at.elapsed()>Duration::from_secs(4)){Some("Local privacy change was not confirmed".into())}
            else if expired||policy_changed {Some("Saved host policy expired, changed or revoked".into())}
            else if overflow.load(Ordering::Acquire) { Some("Media process output limit exceeded".into()) }
            else if {
                let s=locked(&shared);
                // Once the native routed viewer is live, its own media,
                // permission and heartbeat watchdogs own the lifetime.
                let live_screen=matches!(profile,Profile::Screen|Profile::Control|Profile::RoutedView|Profile::RoutedControl|Profile::RoutedAvView|Profile::RoutedAvControl)&&s.stage==Stage::Connected;
                !live_screen&&started.elapsed()>=if s.armed{Duration::from_secs(s.armed_wait+480)}else if s.extended{Duration::from_secs(480)}else{SESSION_LIMIT}
            } { Some("Connection setup or bounded operation timed out".into()) }
            else { failure.clone() };
        if stopping.is_none() && (stop.load(Ordering::Acquire) || reason.is_some()) {
            if !profile.graceful() {
                stage(&shared, if reason.is_some() { Stage::Failed } else { Stage::Canceled }, reason);
                return;
            }
            stop_error = reason;
            // Closing the retained consent pipe revokes the local input grant.
            // Keep polling for the child's explicit cleanup marker and exit.
            stdin.take();
            stopping = Some(Instant::now());
            stage(&shared, Stage::Stopping, None);
        }
        if stopping.is_some_and(|since| since.elapsed() >= Duration::from_secs(8)) {
            locked(&shared).password_retry=0;
            stage(&shared, Stage::Failed, Some(if profile.requires_release(){"Control process did not stop in time; input release is not confirmed.".into()}else{"Transfer process did not stop in time; temporary-file cleanup is not confirmed.".into()}));
            return;
        }
        if stopping.is_none() {
            let next=if let Some(a)=automatic.as_ref(){
                let s=locked(&shared).clone();
                if s.stage==Stage::AwaitingApproval&&s.device_id.is_some(){
                    if s.local_key.as_deref()!=Some(a.local_key.as_str())||!s.armed||!host||!a.valid(){
                        failure=Some("Saved host identity or authorization changed".into());Err(TryRecvError::Empty)
                    }else{
                        let a=automatic.take().expect("saved policy present");
                        Ok(WorkerCommand::Approve(a.peer_key))
                    }
                }else{commands.try_recv()}
            }else{commands.try_recv()};
            match next {
            Err(TryRecvError::Disconnected) => { stop.store(true, Ordering::Release); continue; }
            Ok(WorkerCommand::Approve(peer)) => {
                let snapshot = locked(&shared).clone();
                if approved || snapshot.stage != Stage::AwaitingApproval || !key_valid(&peer, profile)
                    || snapshot.local_key.as_deref() == Some(peer.as_str())
                {
                    failure = Some("Invalid local approval state".into());
                    continue;
                }
                let Some(pipe) = stdin.as_mut() else {
                    failure = Some("Missing approval channel".into()); continue;
                };
                // Only fixed-size validated public key and a fixed consent line.
                // No arbitrary text, path, password or command is forwarded.
                let consent=if snapshot.secondary_control&&host{if profile.av(){"ALLOW SELECTED DISPLAY AUDIO AND INPUT"}else{"ALLOW SELECTED DISPLAY AND INPUT"}}else{profile.consent(host)};
                let consent=if snapshot.extended{format!("{consent} FOR UP TO 300 SECONDS")}else{consent.to_owned()};
                let consent=if snapshot.armed{format!("{consent} ARMED FOR UP TO {} SECONDS",snapshot.armed_wait)}else{consent};
                if writeln!(pipe, "{peer}\n{consent}").and_then(|_| pipe.flush()).is_err() {
                    failure = Some("Could not deliver local approval".into());
                    continue;
                }
                approved = true;
                if profile.routed(){
                    if let Ok(key)=remote_ex_signaling::decode_hex::<32>(&peer){locked(&shared).peer_id=Some(remote_ex_signaling::hex(&remote_ex_security::fingerprint(&key)));}
                }
                // Secure view child monitors the pipe for parent loss. Keep
                // it open until the supervisor exits; the diagnostic does not.
                if profile == Profile::Diagnostic { stdin.take(); }
                stage(&shared, Stage::Connecting, None);
            }
            Ok(WorkerCommand::Pause(paused)) => {
                if approved&&profile.exchange().is_some_and(|(kind,host_sends)|kind=="file"&&host_sends==host)&&locked(&shared).stage==Stage::Connected {
                    if let Some(pipe)=stdin.as_mut(){
                        if pipe.write_all(if paused{b"PAUSE\n".as_slice()}else{b"RESUME\n".as_slice()}).and_then(|_|pipe.flush()).is_err(){failure=Some("Could not deliver transfer control".into());}
                    }
                }
            }
            Ok(WorkerCommand::Volume(volume))=>{
                if approved&&profile.audio()&&!host&&volume<=100&&locked(&shared).stage==Stage::Connected{
                    if let Some(pipe)=stdin.as_mut(){if writeln!(pipe,"VOLUME {volume}").and_then(|_|pipe.flush()).is_err(){failure=Some("Could not deliver local audio volume".into());}}
                }
            }
            Ok(WorkerCommand::CatalogSelect(index))=>{
                let valid={let s=locked(&shared);s.stage==Stage::Connected&&s.catalog_ready&&s.catalog_selected==Some(index)&&s.catalog.get(index).is_some_and(|e|!e.directory)};
                if approved&&profile==Profile::RoutedCatalog&&!host&&valid{
                    if let Some(pipe)=stdin.as_mut(){if writeln!(pipe,"SELECT {index}").and_then(|_|pipe.flush()).is_err(){failure=Some("Could not deliver local file selection".into());}}
                }
            }
            Ok(WorkerCommand::CatalogBatch(indexes))=>{
                let valid={let s=locked(&shared);s.stage==Stage::Connected&&s.catalog_ready&&s.catalog_selected==indexes.first().copied()&&remote_ex_desktop_features::directory::selected_entries(&s.catalog,&indexes).is_ok()};
                if approved&&profile==Profile::RoutedCatalogBatch&&!host&&valid{
                    let value=indexes.iter().map(|n|n.to_string()).collect::<Vec<_>>().join(",");
                    if let Some(pipe)=stdin.as_mut(){if writeln!(pipe,"BATCH {value}").and_then(|_|pipe.flush()).is_err(){failure=Some("Could not deliver batch selection".into());}}
                }
            }
            Ok(WorkerCommand::ManagePlan(plan))=>{
                if approved&&profile==Profile::RoutedManage&&!host&&locked(&shared).stage==Stage::Connected{
                    if let Some(pipe)=stdin.as_mut(){if writeln!(pipe,"PLAN {plan}").and_then(|_|pipe.flush()).is_err(){failure=Some("Could not deliver local change request".into());}}
                }
            }
            Ok(WorkerCommand::ManageApprove(token))=>{
                let valid={let s=locked(&shared);s.stage==Stage::Connected&&s.manage_approved&&s.manage_token.as_deref()==Some(token.as_str())};
                if approved&&profile==Profile::RoutedManage&&host&&valid{
                    if let Some(pipe)=stdin.as_mut(){if writeln!(pipe,"APPROVE {token}").and_then(|_|pipe.flush()).is_err(){failure=Some("Could not deliver exact local review approval".into());}}
                }
            }
            Ok(WorkerCommand::Privacy(paused))=>{
                let valid={let s=locked(&shared);s.stage==Stage::Connected&&s.privacy_available&&s.privacy_pending==Some(paused)&&s.privacy_paused!=paused};
                if approved&&host&&profile==Profile::RoutedView&&valid&&privacy_sent.is_none(){
                    if let Some(pipe)=stdin.as_mut(){
                        if pipe.write_all(if paused{b"SHARE_PAUSE\n".as_slice()}else{b"SHARE_RESUME\n".as_slice()}).and_then(|_|pipe.flush()).is_ok(){privacy_sent=Some((paused,Instant::now()));}
                        else{failure=Some("Could not deliver local privacy change".into());}
                    }
                }else{failure=Some("Invalid local privacy state".into());}
            }
            Ok(WorkerCommand::PowerApprove(review))=>{
                let valid={let s=locked(&shared);s.stage==Stage::Connected&&s.power_approved&&s.power_review.as_ref()==Some(&review)};
                if approved&&profile==Profile::RoutedPower&&host&&valid&&power_delivered.is_none(){
                    if let Some(pipe)=stdin.as_mut(){
                        if writeln!(pipe,"POWER_APPROVE {}",review.token).and_then(|_|pipe.flush()).is_ok(){power_delivered=Some(review);}
                        else{failure=Some("Could not deliver exact power review".into());}
                    }
                }else{failure=Some("Invalid power approval state".into());}
            }
            Err(TryRecvError::Empty) => {}
        }}
        match child.0.try_wait() {
            Ok(Some(status)) => {
                // The child is reaped. Drain its final bounded stdout/stderr.
                let until = Instant::now() + Duration::from_millis(200);
                while Instant::now() < until {
                    match output.recv_timeout(Duration::from_millis(15)) {
                        Ok(message) => handle_output(&shared, message, &mut pass, &mut failure),
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                    }
                }
                let (released,password_access,password_authenticated,password_retry)={
                    let s=locked(&shared);(s.input_released,s.password_access,s.password_authenticated,s.password_retry)
                };
                // Retry markers are useful only if the exact child exited
                // cleanly before authentication with no local failure/stop.
                if !(status.success()&&!pass&&failure.is_none()&&stopping.is_none()&&!overflow.load(Ordering::Acquire)&&!stop.load(Ordering::Acquire)&&!password_authenticated){
                    locked(&shared).password_retry=0;
                }
                let unconfirmed = profile.requires_release() && approved && (!password_access||password_authenticated) && !released;
                if unconfirmed {
                    let reason = failure.or(stop_error).unwrap_or_else(|| "Control session ended".into());
                    stage(&shared, Stage::Failed, Some(format!("{reason}; input release not confirmed.")));
                } else if stopping.is_some() {
                    stage(&shared, if stop_error.is_some() { Stage::Failed } else { Stage::Canceled }, stop_error);
                } else if status.success()&&password_retry!=0&&locked(&shared).password_retry!=0 {
                    stage(&shared,Stage::Failed,Some("Password connection was refused or the waiting window expired".into()));
                } else if status.success() && pass && failure.is_none() && !overflow.load(Ordering::Acquire) {
                    if profile==Profile::RoutedPower&&host{
                        let reviewed={let s=locked(&shared);if s.power_approved&&s.power_receipt.is_some()&&s.power_receipt==power_delivered&&s.power_review==power_delivered{s.power_receipt.clone()}else{None}};
                        if stop.load(Ordering::Acquire)||!approved||reviewed.is_none(){stage(&shared,Stage::Failed,Some("Power action canceled or exact local receipt missing".into()));}
                        else{
                            let action=reviewed.expect("matched local review").action;
                            match crate::power_local::submit(action,&stop){
                                Ok(())=>{locked(&shared).power_os_submitted=true;stage(&shared,Stage::Passed,Some("OS accepted the local power request; actual completion unknown".into()));},
                                Err(e)=>stage(&shared,Stage::Failed,Some(e)),
                            }
                        }
                    }else{stage(&shared, Stage::Passed, None);}
                } else {
                    stage(&shared, Stage::Failed, failure.or_else(|| Some("Native session exited unsuccessfully".into())));
                }
                return;
            }
            Ok(None) => {}
            Err(e) => {
                locked(&shared).password_retry=0;
                let reason = if profile.requires_release() {
                    format!("Process status unavailable: {e}; input release not confirmed.")
                } else { e.to_string() };
                stage(&shared, Stage::Failed, Some(reason));
                return;
            }
        }
        thread::sleep(Duration::from_millis(40));
    }
}

#[derive(Default)]
pub struct SessionManager {
    worker: Mutex<Option<Worker>>,
    shared: Arc<Mutex<Snapshot>>,
}
impl SessionManager {
    fn snapshot(&self) -> Snapshot { let mut s=locked(&self.shared).clone();s.expire_metrics(Instant::now());s }
    /// Dismiss a completed local result only after the native worker exits.
    /// This never starts a process, restores input or grants a new session.
    fn clear_finished(&self)->Result<Snapshot,String>{
        let mut worker=locked(&self.worker);
        if worker.as_ref().is_some_and(|w|!w.join.is_finished())||self.snapshot().active{
            return Err("Finish this native session before clearing its result".into());
        }
        if let Some(w)=worker.take(){let _=w.join.join();}
        *locked(&self.shared)=Snapshot::default();
        Ok(self.snapshot())
    }
    pub(crate) fn busy(&self)->bool{locked(&self.worker).as_ref().is_some_and(|w|!w.join.is_finished())}
    fn prepare(&self, role: &str, address: &str, preview: bool, profile: Profile, display_id: Option<u32>) -> Result<Snapshot, String> {
        #[cfg(target_os="linux")]
        if !matches!(profile,Profile::Diagnostic|Profile::SecureTest){return Err("Linux real viewing uses the separately gated routed X11 viewer".into());}
        let addr = local_endpoint(address)?;
        let flag = match role { "host" => "--listen", "controller" => "--connect", _ => return Err("Unknown diagnostic role".into()) };
        let host = role == "host";
        let mut command = crate::runtime_check::media_command(&sidecar_path(profile)?);
        command.arg(flag).arg(addr.to_string());
        match profile {
            Profile::Diagnostic => {
                if preview && !host { command.arg("--preview"); }
            }
            Profile::SecureTest => { command.arg("--test").arg("--desktop-session"); }
            Profile::Control => {
                command.arg("--control");
                if host { command.arg(display_id.ok_or("Choose the primary display to control")?.to_string()); }
                command.arg("--desktop-session");
            }
            p if p.routed()=>return Err("Use the routed connection entry point".into()),
            Profile::RoutedTest|Profile::RoutedView|Profile::RoutedControl|Profile::RoutedFileHost|Profile::RoutedFileController|Profile::RoutedTextHost|Profile::RoutedTextController|Profile::RoutedPngHost|Profile::RoutedPngController|Profile::RoutedAudio|Profile::RoutedDirectoryHost|Profile::RoutedDirectoryController|Profile::RoutedClipboardSync|Profile::RoutedCatalog|Profile::RoutedCatalogBatch|Profile::RoutedAvView|Profile::RoutedAvControl|Profile::RoutedManage|Profile::RoutedPower=>return Err("Use the routed connection entry point".into()),
            Profile::Screen => {
                if host {
                    let display = display_id.ok_or("Choose the specific display to share")?;
                    command.arg("--screen").arg(display.to_string());
                } else { command.arg("--view"); }
                command.arg("--desktop-session");
            }
        }
        self.spawn(command,profile,host,None,false,false,false,None,None,false,None)
    }
    fn prepare_routed(&self,role:&str,url:&str,server_id:&str,profile:Profile,display_id:Option<u32>,relay_only:bool,persistent:bool,storage_consent:bool,ca_path:Option<String>,history_path:Option<PathBuf>,quality:&str,transfer_path:Option<String>,volume:u8,extra_displays:Vec<u32>,identity_slot:u8,resume_from:Option<String>,checkpoint_path:Option<String>,shared_identity:bool,secondary:bool,extended:bool,armed:bool,automatic:Option<AutoApproval>,portal_source:Option<String>,power_action:Option<String>,password:Option<PasswordLaunch>)->Result<Snapshot,String>{
        if !profile.routed()||url.len()>512{return Err("Invalid routed session configuration".into());}
        if persistent&&!storage_consent{return Err("Persistent routed identity requires explicit native storage consent".into());}
        if shared_identity&&(!persistent||role!="controller"||!matches!(profile,Profile::RoutedTest|Profile::RoutedView|Profile::RoutedControl|Profile::RoutedAvView|Profile::RoutedAvControl)){return Err("Shared identity requires an explicitly selected persistent outgoing desktop session".into());}
        let pin=remote_ex_signaling::decode_hex::<32>(server_id).map_err(|_|"Invalid expected server ID")?;
        let _=remote_ex_rendezvous_client::Endpoint::secure(url,pin)?;
        let host=match role{"host"=>true,"controller"=>false,_=>return Err("Unknown routed role".into())};
        if password.is_some()&&(!matches!(profile,Profile::RoutedView|Profile::RoutedControl)||armed||automatic.is_some()||secondary||shared_identity||portal_source.is_some()||!extra_displays.is_empty()||host&&!persistent){
            return Err("Password access requires a visible single-display session and explicitly stored host identity".into());
        }
        if armed&&(!host||!persistent||!matches!(profile,Profile::RoutedView|Profile::RoutedControl)){return Err("Armed host requires persistent identity and screen-only host mode".into());}
        if profile==Profile::RoutedPower{
            if armed||extended||secondary||shared_identity||automatic.is_some()||display_id.is_some()||!extra_displays.is_empty()||portal_source.is_some()||host==power_action.is_some(){return Err("Power requires an independent manual one-action session".into());}
            if let Some(action)=&power_action{PowerAction::parse(action)?;}
        }else if power_action.is_some(){return Err("Power action is only valid in its separate profile".into());}
        let portal_source=portal_source.as_deref().map(remote_ex_desktop_features::platform::PortalSource::parse).transpose()?;
        if portal_source.is_some()&&(!cfg!(target_os="linux")||!host||!matches!(profile,Profile::RoutedView|Profile::RoutedControl)||persistent||armed||secondary||display_id.is_some()||!extra_displays.is_empty()||profile==Profile::RoutedControl&&portal_source!=Some(remote_ex_desktop_features::platform::PortalSource::Monitor)){return Err("Portal sharing requires one locally selected source; control requires a monitor".into());}
        #[cfg(target_os="linux")]
        {
            use remote_ex_desktop_features::platform::{LinuxSession,linux_session};
            if !matches!(profile,Profile::RoutedTest|Profile::RoutedView|Profile::RoutedControl|Profile::RoutedPower)||persistent&&password.is_none()||armed||secondary{return Err("Linux requires a supervised screen session; persistent identity is available for password access".into());}
            if profile!=Profile::RoutedTest{
                match linux_session(){
                    LinuxSession::X11 if portal_source.is_none()=>{},
                    LinuxSession::Wayland if matches!(profile,Profile::RoutedView|Profile::RoutedControl)&&(!host||portal_source.is_some())=>{},
                    LinuxSession::Wayland if profile==Profile::RoutedPower=>{},
                    _=>return Err("Wayland requires an explicitly authorized portal mode, not XWayland capture".into()),
                }
            }
        }
        if extended&&!matches!(profile,Profile::RoutedView|Profile::RoutedControl|Profile::RoutedAvView|Profile::RoutedAvControl){return Err("Extended lease is restricted to native display sessions".into());}
        if secondary&&(!cfg!(any(target_os="windows",target_os="macos"))||!host||!matches!(profile,Profile::RoutedControl|Profile::RoutedAvControl)){return Err("Experimental secondary display control requires Windows or macOS host control".into());}
        if (resume_from.is_some()||checkpoint_path.is_some())&&!profile.exchange().is_some_and(|(kind,sender)|kind=="file"&&sender!=host){return Err("Checkpoint options require the local file receiver".into());}
        let mut command=crate::runtime_check::media_command(&sidecar_path(profile)?);
        command.arg(if host{"--host"}else{"--controller"}).arg(url).arg(remote_ex_signaling::hex(&pin));
        match profile{
            Profile::RoutedTest=>{},
            Profile::RoutedView|Profile::RoutedControl|Profile::RoutedAvView|Profile::RoutedAvControl=>{
                command.arg(match profile{Profile::RoutedView=>"--view",Profile::RoutedControl=>"--control",Profile::RoutedAvView=>"--av-view",_=>"--av-control"});
                if host{
                    let main=if portal_source.is_some(){0}else{display_id.ok_or("Choose a display")?};
                    command.arg(main.to_string());
                    if !profile.view()&&!extra_displays.is_empty(){return Err("Control requires only the primary display".into());}
                    if extra_displays.len()>3||extra_displays.iter().enumerate().any(|(i,d)|*d==main||extra_displays[..i].contains(d)){return Err("Select up to four distinct displays".into());}
                    for d in extra_displays{command.arg("--view-extra").arg(d.to_string());}
                }else if !extra_displays.is_empty(){return Err("Only the host can authorize additional displays".into());}
                if profile.av(){if volume>100{return Err("Invalid audio volume".into());}command.arg("--volume").arg(volume.to_string());}
            },
            Profile::RoutedPower=>{command.arg("--power");if let Some(action)=power_action{command.arg(PowerAction::parse(&action)?.name());}},
            Profile::RoutedManage=>{
                command.arg("--manage");
                if host{
                    let root=PathBuf::from(transfer_path.ok_or("Choose local directory for reviewed changes")?);
                    if !root.is_absolute()||!std::fs::symlink_metadata(&root).is_ok_and(|m|m.file_type().is_dir()){return Err("Select an ordinary absolute local directory".into());}
                    command.arg(root);
                }
            },
            Profile::RoutedCatalog|Profile::RoutedCatalogBatch=>{
                let path=PathBuf::from(transfer_path.ok_or("Choose local catalog root or destination")?);
                if !path.is_absolute()||path.file_name().is_none(){return Err("Choose an absolute local path".into());}
                if host{
                    let m=std::fs::symlink_metadata(&path).map_err(|_|"Selected directory unavailable")?;
                    if !m.file_type().is_dir(){return Err("Select an ordinary local directory".into());}
                }else if path.exists()||!path.parent().is_some_and(|p|p.is_dir()){return Err("Choose a new file destination".into());}
                command.arg(if profile==Profile::RoutedCatalogBatch{"--catalog-batch"}else{"--catalog"}).arg(path);
            },
            Profile::RoutedClipboardSync=>{command.arg("--clipboard-sync");},
            Profile::RoutedAudio=>{
                if host&&!cfg!(any(target_os="windows",target_os="macos")){return Err("System audio source requires Windows or macOS".into());}
                if volume>100{return Err("Volume out of range".into());}
                command.arg("--audio").arg("--volume").arg(volume.to_string());
            },
            p if p.exchange().is_some()=>{
                let(kind,host_sends)=p.exchange().unwrap();
                command.arg("--exchange").arg(kind).arg(if host_sends{"host"}else{"controller"});
                if matches!(kind,"file"|"directory"){
                    let path=PathBuf::from(transfer_path.ok_or("Choose local source or destination path")?);
                    if !path.is_absolute()||path.file_name().is_none(){return Err("Choose an absolute local file path".into());}
                    if host_sends==host{
                        let meta=std::fs::symlink_metadata(&path).map_err(|_|"Source file unavailable")?;
                        if kind=="file"&&(!meta.file_type().is_file()||meta.len()>64*1024*1024){return Err("Select a regular file up to 64 MiB".into());}
                        if kind=="directory"&&!meta.file_type().is_dir(){return Err("Select an ordinary directory".into());}
                    }else if path.exists()||!path.parent().is_some_and(|p|p.is_dir()){return Err("Choose an unused destination in an existing local directory".into());}
                    command.arg(&path);
                    if let Some(from)=&resume_from{
                        let p=PathBuf::from(from);if !p.is_absolute()||p==path||!p.is_file(){return Err("Choose a separate existing checkpoint".into());}
                        command.arg("--resume-from").arg(p);
                    }
                    if let Some(save)=&checkpoint_path{
                        let p=PathBuf::from(save);if !p.is_absolute()||p==path||p.exists()||!p.parent().is_some_and(|d|d.is_dir())||resume_from.as_deref()==Some(save.as_str()){return Err("Choose a separate unused checkpoint path".into());}
                        command.arg("--save-checkpoint").arg(p);
                    }
                }
            },
            _=>return Err("Invalid routed session profile".into()),
        }
        remote_ex_desktop_features::quality::preset(quality)?;
        command.arg("--quality").arg(quality);
        if relay_only{command.arg("--relay-only");}
        if persistent{remote_ex_security::identity_store::credential_name(identity_slot)?;command.arg("--persistent").arg("--identity-slot").arg(identity_slot.to_string());}
        if shared_identity{command.arg("--shared-controller");}
        if secondary{command.arg("--secondary-control");}
        if extended{command.arg("--extended");}
        if let Some(ca)=ca_path.filter(|s|!s.is_empty()){
            let path=std::path::Path::new(&ca);
            if ca.len()>1024||!path.is_absolute()||!path.is_file(){return Err("Choose a valid absolute local CA certificate path".into());}
            command.arg("--ca").arg(path);
        }
        command.arg("--desktop-session");
        let history=history_path.map(|path|(path,remote_ex_signaling::hex(&pin)));
        if armed{command.arg("--armed-host");}
        if password.is_some(){
            command.arg("--password-session");
            if password.as_ref().is_some_and(|p|p.repeat){if !host{return Err("Only the local host can enable repeated password access".into());}command.arg("--armed-wait").arg("900");}
            if host{
                let d=crate::capture::enumerate()?.into_iter().find(|d|Some(d.id)==display_id).ok_or("Selected display unavailable")?;
                if profile==Profile::RoutedControl&&!d.primary{return Err("Password control requires the primary display".into());}
                command.arg("--policy-display").arg(d.width.to_string()).arg(d.height.to_string()).arg(d.name);
            }
        }
        let privacy_available=host&&profile==Profile::RoutedView&&portal_source.is_none();
        if let Some(source)=portal_source{command.arg("--portal-source").arg(source.as_str());}
        if let Some(a)=&automatic{command.arg("--policy-display").arg(a.display_width.to_string()).arg(a.display_height.to_string()).arg(&a.display_name);if a.wait_seconds==900{command.arg("--armed-wait").arg("900");}}
        self.spawn(command,profile,host,history,secondary,extended,armed||host&&password.is_some(),Some(remote_ex_signaling::hex(&pin)),automatic,privacy_available,password)
    }
    fn spawn(&self,mut command:Command,profile:Profile,host:bool,history:Option<(PathBuf,String)>,secondary:bool,extended:bool,armed:bool,server_scope:Option<String>,automatic:Option<AutoApproval>,privacy_available:bool,password:Option<PasswordLaunch>)->Result<Snapshot,String>{
        let mut worker=locked(&self.worker);
        if worker.as_ref().is_some_and(|w|!w.join.is_finished()){return Err("A remote session is already running".into());}
        if let Some(old)=worker.take(){let _=old.join.join();}
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000); // CREATE_NO_WINDOW; status remains visible in main UI.
        }
        let child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped())
            .spawn().map_err(|e| format!("Cannot start native media diagnostic: {e}"))?;
        *locked(&self.shared) = Snapshot { stage: Stage::Starting, active: true, local_key: None, detail: None, profile, input_released: false, device_id: None, peer_id: None, decoded_fps: None, decoded_bps: None, transfer_done:None, transfer_total:None, transfer_verified:false, transfer_paused:false, checkpoint_saved:None, directory_entries:None, clipboard_sent:None, clipboard_received:None, catalog:Vec::new(), catalog_ready:false,catalog_selected:None,manage_review:None,manage_token:None,manage_submitted:false,manage_approved:false,manage_applied:None,power_review:None,power_approved:false,power_receipt:None,power_accepted:None,power_os_submitted:false,privacy_available,privacy_paused:false,privacy_pending:None,secondary_control:secondary,armed,password_access:password.is_some(),password_authenticated:false,password_retry:0,armed_wait:if password.as_ref().is_some_and(|p|p.repeat){900}else{automatic.as_ref().map_or(300,|a|a.wait_seconds)},saved_policy:automatic.is_some(),service_running:automatic.as_ref().is_some_and(|a|a.limit>1)||password.as_ref().is_some_and(|p|p.repeat),service_limit:automatic.as_ref().map_or(0,|a|a.limit),service_completed:0,service_expires_at:automatic.as_ref().filter(|a|a.limit>1).map(|a|a.wall_deadline),server_scope,extended,stream_quality:None,stream_decoded:None,resume_offset:None, audio_volume:None, network_bps:None, rtt_ms:None, loss_pct:None, route_type:None, net_at:None, view_at:None };
        let (tx, rx) = mpsc::sync_channel(4);
        let shared = self.shared.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = stop.clone();
        let initial=locked(&shared).clone();
        let join = thread::spawn(move || {
            let mut child=child;
            let mut completed=0u8;
            let mut password=password;
            let repeat_password=password.as_ref().is_some_and(|p|p.repeat);
            loop{
                let started=Instant::now();
                let attempt=if repeat_password{password.clone()}else{password.take()};
                supervise(ChildGuard(child), &rx, shared.clone(), profile, host, worker_stop.clone(),automatic.clone(),attempt);
                let snap=locked(&shared).clone();
                if let Some((path,server))=&history{
                    let mode=match profile{Profile::RoutedTest=>Some("test"),Profile::RoutedView|Profile::RoutedAvView=>Some("view"),Profile::RoutedControl|Profile::RoutedAvControl=>Some("control"),_=>None};
                    let outcome=match snap.stage{Stage::Passed=>Some("passed"),Stage::Failed=>Some("failed"),Stage::Canceled=>Some("canceled"),_=>None};
                    if let (Some(mode),Some(outcome),Some(id))=(mode,outcome,snap.peer_id.as_ref()){
                        if crate::trust::record_history(path,server,id,mode,outcome,started.elapsed().as_secs()).is_err(){
                            let mut s=locked(&shared);if s.detail.is_none(){s.detail=Some("Local connection history could not be saved".into());}
                        }
                    }
                    if let (Some((kind,direction)),Some(outcome),Some(id))=(profile.transfer_receipt(host),outcome,snap.peer_id.as_ref()){
                        // A receipt requires actual transfer evidence, not a
                        // merely opened catalog or unsuccessful preparation.
                        if snap.transfer_done.is_some()||snap.transfer_verified||snap.checkpoint_saved.is_some(){
                            let (done,total)=match (snap.transfer_done,snap.transfer_total){(Some(d),Some(t)) if d<=t=>(Some(d),Some(t)),_=>(None,None)};
                            let receipt=crate::trust::TransferReceipt{device_id:id.clone(),mode:kind.into(),direction:direction.into(),ended_at:0,
                                outcome:outcome.into(),duration_sec:started.elapsed().as_secs().min(3600)as i64,done,total,verified:snap.transfer_verified,checkpoint:snap.checkpoint_saved};
                            if crate::trust::record_transfer(path,server,receipt).is_err(){
                                let mut s=locked(&shared);if s.detail.is_none(){s.detail=Some("Local transfer history could not be saved".into());}
                            }
                        }
                    }
                }
                if snap.stage==Stage::Passed{completed=completed.saturating_add(1);}
                locked(&shared).service_completed=completed;
                if repeat_password{
                    if !may_rearm_password(&snap,worker_stop.load(Ordering::Acquire)){break;}
                    let mut next=initial.clone();next.service_completed=completed;*locked(&shared)=next;
                    // A single retained, locally scoped verifier. Failed
                    // attempts must not reset the guessing budget by using a
                    // different controller identity or reconnecting.
                    let rounds=if snap.password_retry==1{240}else{20};
                    let mut gap=remote_ex_desktop_features::platform::LifecycleWatch::default();
                    for _ in 0..rounds{
                        if worker_stop.load(Ordering::Acquire){break;}
                        thread::sleep(Duration::from_millis(50));
                        if let Err(e)=gap.check(){worker_stop.store(true,Ordering::Release);stage(&shared,Stage::Failed,Some(e));break;}
                    }
                    if worker_stop.load(Ordering::Acquire){
                        if locked(&shared).stage!=Stage::Failed{stage(&shared,Stage::Canceled,None);}
                        break;
                    }
                    if let Err(e)=sidecar_path(profile){stage(&shared,Stage::Failed,Some(e));break;}
                    match command.spawn(){Ok(c)=>{child=c;continue;},Err(e)=>{stage(&shared,Stage::Failed,Some(format!("Cannot resume visible password access: {e}")));break;}}
                }
                let Some(policy)=automatic.as_ref()else{break;};
                if !may_rearm(policy.limit,completed,snap.stage==Stage::Passed,snap.input_released,worker_stop.load(Ordering::Acquire),policy.valid()){break;}
                // Never retry a failure, cancellation or an unconfirmed input
                // release. The local operator selected this bounded service.
                let mut gap=remote_ex_desktop_features::platform::LifecycleWatch::default();
                for _ in 0..20{if worker_stop.load(Ordering::Acquire){break;}thread::sleep(Duration::from_millis(50));if gap.check().is_err(){worker_stop.store(true,Ordering::Release);break;}}
                if worker_stop.load(Ordering::Acquire)||!policy.valid(){break;}
                if let Err(e)=crate::policy::verify_display(&policy.policy){stage(&shared,Stage::Failed,Some(e));break;}
                if worker_stop.load(Ordering::Acquire)||!policy.valid(){break;}
                let mut next=initial.clone();next.service_completed=completed;*locked(&shared)=next;
                if let Err(e)=sidecar_path(profile){
                    stage(&shared,Stage::Failed,Some(e));
                    break;
                }
                match command.spawn(){
                    Ok(c)=>child=c,
                    Err(e)=>{stage(&shared,Stage::Failed,Some(format!("Cannot rearm visible host service: {e}")));break;}
                }
            }
            locked(&shared).service_running=false;
        });
        *worker = Some(Worker { tx, stop, join });
        Ok(self.snapshot())
    }
    fn confirm(&self, peer_key: &str, approved: bool) -> Result<Snapshot, String> {
        let peer = peer_key.trim().to_ascii_lowercase();
        let snapshot = self.snapshot();
        if snapshot.password_access || !approved || snapshot.stage != Stage::AwaitingApproval || !key_valid(&peer, snapshot.profile)
            || (snapshot.profile.routed()&&snapshot.device_id.is_none())
            || snapshot.local_key.as_deref() == Some(peer.as_str()) {
            return Err("Verify the other device's full public key and explicitly approve this diagnostic".into());
        }
        let worker = locked(&self.worker);
        let w = worker.as_ref().ok_or("No diagnostic process")?;
        w.tx.try_send(WorkerCommand::Approve(peer)).map_err(|_| "Diagnostic approval channel unavailable".to_string())?;
        Ok(snapshot)
    }
    pub fn request_stop(&self) {
        if let Some(w) = locked(&self.worker).as_ref() {
            w.stop.store(true, Ordering::Release);
        }
    }
    pub fn shutdown(&self) {
        let mut worker = locked(&self.worker);
        if let Some(w) = worker.take() {
            w.stop.store(true, Ordering::Release);
            drop(w.tx);
            let _ = w.join.join();
        }
    }
}
impl Drop for SessionManager {
    fn drop(&mut self) { self.shutdown(); }
}
fn require_main(window: &WebviewWindow) -> Result<(), String> {
    if window.label() == "main" { Ok(()) } else { Err("Local main window required".into()) }
}
#[tauri::command]
pub fn lan_status(window: WebviewWindow, manager: State<'_, SessionManager>) -> Result<Snapshot, String> {
    require_main(&window)?; Ok(manager.snapshot())
}
#[tauri::command]
pub fn lan_clear_finished(window:WebviewWindow,manager:State<'_,SessionManager>,confirmed:bool)->Result<Snapshot,String>{
    require_main(&window)?;
    if !confirmed{return Err("Explicit local result dismissal required".into());}
    manager.clear_finished()
}
#[tauri::command]
pub fn lan_prepare(window: WebviewWindow, manager: State<'_, SessionManager>, managers:State<'_,RoutedManagers>, role: String, address: String, preview: bool, profile: String, display_id: Option<u32>) -> Result<Snapshot, String> {
    require_main(&window)?;
    // Hold the routed registry lock across the LAN start to prevent races.
    let slots=locked(&managers.slots);
    if slots.sessions.iter().any(SessionManager::busy){return Err("Finish routed sessions first".into());}
    manager.prepare(&role, &address, preview, Profile::parse(&profile)?, display_id)
}
// Independent bounded controller slots. Host/capture, clipboard, file and
// audio sessions are exclusive; separate identities remain separate devices.
// The signaling server still refuses duplicate registrations of one key.
#[derive(Default)]
struct Slots{sessions:[SessionManager;3],exclusive:[bool;3],identity_slot:[Option<u8>;3],shared:[bool;3]}
#[derive(Default)]
pub struct RoutedManagers{slots:Mutex<Slots>}
fn slot_index(slot:Option<u8>)->Result<usize,String>{
    let i=usize::from(slot.unwrap_or(0));if i>=3{return Err("Invalid session slot".into());}Ok(i)
}
impl RoutedManagers{
    pub fn any_busy(&self)->bool{locked(&self.slots).sessions.iter().any(SessionManager::busy)}
    pub(crate) fn stop_all(&self){for s in &locked(&self.slots).sessions{s.request_stop();}}
    pub(crate) fn revoke_pin(&self,server:&str,device:&str){
        let slots=locked(&self.slots);
        for session in &slots.sessions{let s=session.snapshot();if (s.active||s.service_running)&&s.server_scope.as_deref()==Some(server)&&(s.armed||s.peer_id.as_deref()==Some(device)){session.request_stop();}}
    }
    pub fn shutdown(&self){
        let slots=locked(&self.slots);
        for manager in &slots.sessions{manager.request_stop();}
        for manager in &slots.sessions{manager.shutdown();}
    }
}
impl Drop for RoutedManagers{fn drop(&mut self){self.shutdown();}}
#[derive(Serialize)]
pub struct SlotIdentityInfo{device_id:String,public_key:String}
#[tauri::command]
pub async fn routed_identity_info(window:WebviewWindow,managers:State<'_,RoutedManagers>,slot:Option<u8>,confirmed:bool,shared_identity:Option<bool>)->Result<SlotIdentityInfo,String>{
    require_main(&window)?;
    if !confirmed{return Err("Explicit system credential storage consent is required".into());}
    let i=slot_index(slot)?;
    let identity=if shared_identity.unwrap_or(false){0}else{i as u8};
    {if locked(&managers.slots).sessions[i].busy(){return Err("Finish this session before preparing its identity".into());}}
    #[cfg(any(target_os="windows",target_os="macos",target_os="linux"))]
    {
        tauri::async_runtime::spawn_blocking(move||{
            let id=remote_ex_security::identity_store::native::open_slot(identity)?;
            Ok(SlotIdentityInfo{device_id:remote_ex_signaling::hex(&id.fingerprint()),public_key:remote_ex_signaling::hex(&id.public_key())})
        }).await.map_err(|_|"Identity task failed")?
    }
    #[cfg(not(any(target_os="windows",target_os="macos",target_os="linux")))]
    {let _=i;Err("Native identity storage unavailable".into())}
}
#[tauri::command]
pub fn routed_status(window:WebviewWindow,managers:State<'_,RoutedManagers>,slot:Option<u8>)->Result<Snapshot,String>{
    require_main(&window)?;Ok(locked(&managers.slots).sessions[slot_index(slot)?].snapshot())
}
#[tauri::command]
pub fn routed_clear_finished(window:WebviewWindow,managers:State<'_,RoutedManagers>,slot:Option<u8>,confirmed:bool)->Result<Snapshot,String>{
    require_main(&window)?;
    if !confirmed{return Err("Explicit local result dismissal required".into());}
    let mut slots=locked(&managers.slots);let i=slot_index(slot)?;
    let snapshot=slots.sessions[i].clear_finished()?;
    slots.exclusive[i]=false;slots.identity_slot[i]=None;slots.shared[i]=false;
    Ok(snapshot)
}
#[tauri::command]
pub fn routed_disconnect(window:WebviewWindow,managers:State<'_,RoutedManagers>,slot:Option<u8>)->Result<Snapshot,String>{
    require_main(&window)?;let slots=locked(&managers.slots);let manager=&slots.sessions[slot_index(slot)?];manager.request_stop();Ok(manager.snapshot())
}
#[tauri::command]
pub fn routed_transfer_pause(window:WebviewWindow,managers:State<'_,RoutedManagers>,slot:Option<u8>,paused:bool)->Result<Snapshot,String>{
    require_main(&window)?;
    let slots=locked(&managers.slots);let manager=&slots.sessions[slot_index(slot)?];
    let snap=manager.snapshot();
    if snap.stage!=Stage::Connected||!snap.profile.exchange().is_some_and(|(kind,_)|kind=="file")||snap.transfer_verified{return Err("No active file transfer".into());}
    let worker=locked(&manager.worker);
    worker.as_ref().ok_or("No active transfer")?.tx.try_send(WorkerCommand::Pause(paused)).map_err(|_|"Transfer control unavailable".to_owned())?;
    Ok(snap)
}

#[tauri::command]
pub fn routed_manage_submit(window:WebviewWindow,managers:State<'_,RoutedManagers>,slot:Option<u8>,plan:remote_ex_desktop_features::directory::managed::Plan,confirmed:bool)->Result<Snapshot,String>{
    require_main(&window)?;
    if !confirmed{return Err("Confirm sending the proposed changes for host review".into());}
    let slots=locked(&managers.slots);let manager=&slots.sessions[slot_index(slot)?];
    let mut snap=locked(&manager.shared);
    if snap.stage!=Stage::Connected||snap.profile!=Profile::RoutedManage||!snap.catalog_ready||snap.manage_submitted{return Err("No unsubmitted file change session".into());}
    // Session-bound review is computed by the authenticated child; this
    // parent only validates the same typed, bounded proposal and indices.
    plan.review(&snap.catalog,[1;16])?;
    let encoded=String::from_utf8(plan.encode()?).map_err(|_|"Invalid file plan encoding")?;
    let worker=locked(&manager.worker);
    worker.as_ref().ok_or("No active file-management process")?.tx.try_send(WorkerCommand::ManagePlan(encoded)).map_err(|_|"File change request unavailable".to_owned())?;
    snap.manage_submitted=true;Ok(snap.clone())
}
#[tauri::command]
pub fn routed_manage_approve(window:WebviewWindow,managers:State<'_,RoutedManagers>,slot:Option<u8>,token:String,confirmed:bool)->Result<Snapshot,String>{
    require_main(&window)?;
    if !confirmed{return Err("Explicitly confirm the exact local review".into());}
    let slots=locked(&managers.slots);let manager=&slots.sessions[slot_index(slot)?];let mut snap=locked(&manager.shared);
    if snap.stage!=Stage::Connected||snap.profile!=Profile::RoutedManage||snap.manage_review.is_none()||snap.manage_approved||snap.manage_token.as_deref()!=Some(token.as_str()){
        return Err("No matching pending local file review".into());
    }
    let worker=locked(&manager.worker);
    worker.as_ref().ok_or("No active file-management process")?.tx.try_send(WorkerCommand::ManageApprove(token)).map_err(|_|"Local review approval unavailable".to_owned())?;
    snap.manage_approved=true;Ok(snap.clone())
}
#[tauri::command]
pub fn routed_privacy_change(window:WebviewWindow,managers:State<'_,RoutedManagers>,slot:Option<u8>,paused:bool,confirmed:bool)->Result<Snapshot,String>{
    require_main(&window)?;
    if !confirmed{return Err("Confirm local sharing pause or resume".into());}
    let slots=locked(&managers.slots);let manager=&slots.sessions[slot_index(slot)?];
    let mut s=locked(&manager.shared);
    if s.stage!=Stage::Connected||!s.privacy_available||s.profile!=Profile::RoutedView||s.privacy_paused==paused||s.privacy_pending.is_some(){return Err("No matching native view-only sharing state".into());}
    let worker=locked(&manager.worker);
    worker.as_ref().ok_or("No native view process")?.tx.try_send(WorkerCommand::Privacy(paused)).map_err(|_|"Local sharing change unavailable".to_owned())?;
    s.privacy_pending=Some(paused);Ok(s.clone())
}
#[tauri::command]
pub fn routed_power_approve(window:WebviewWindow,managers:State<'_,RoutedManagers>,slot:Option<u8>,token:String,action:PowerAction,confirmed:bool)->Result<Snapshot,String>{
    require_main(&window)?;
    if !confirmed{return Err("Explicitly confirm the exact local power request".into());}
    let review=PowerReview{action,token};review.validate()?;
    let slots=locked(&managers.slots);let manager=&slots.sessions[slot_index(slot)?];
    let mut s=locked(&manager.shared);
    if s.profile!=Profile::RoutedPower||s.stage!=Stage::Connected||s.power_approved||s.power_review.as_ref()!=Some(&review){return Err("No matching unapproved power review".into());}
    let worker=locked(&manager.worker);
    worker.as_ref().ok_or("No local power review process")?.tx.try_send(WorkerCommand::PowerApprove(review)).map_err(|_|"Local power approval unavailable".to_owned())?;
    s.power_approved=true;Ok(s.clone())
}
#[tauri::command]
pub fn routed_catalog_select(window:WebviewWindow,managers:State<'_,RoutedManagers>,slot:Option<u8>,index:usize,confirmed:bool)->Result<Snapshot,String>{
    require_main(&window)?;
    if !confirmed{return Err("Confirm the selected download".into());}
    let slots=locked(&managers.slots);let manager=&slots.sessions[slot_index(slot)?];
    let mut snap=locked(&manager.shared);
    if snap.stage!=Stage::Connected||snap.profile!=Profile::RoutedCatalog||!snap.catalog_ready||snap.catalog_selected.is_some()
        ||!snap.catalog.get(index).is_some_and(|e|!e.directory){return Err("Select one file in the current approved catalog".into());}
    let worker=locked(&manager.worker);
    worker.as_ref().ok_or("No active catalog process")?.tx.try_send(WorkerCommand::CatalogSelect(index)).map_err(|_|"File selection unavailable".to_owned())?;
    snap.catalog_selected=Some(index);
    Ok(snap.clone())
}
#[tauri::command]
pub fn routed_catalog_batch_select(window:WebviewWindow,managers:State<'_,RoutedManagers>,slot:Option<u8>,indexes:Vec<usize>,confirmed:bool)->Result<Snapshot,String>{
    require_main(&window)?;
    if !confirmed{return Err("Confirm the selected batch download".into());}
    let slots=locked(&managers.slots);let manager=&slots.sessions[slot_index(slot)?];
    let mut snap=locked(&manager.shared);
    if snap.stage!=Stage::Connected||snap.profile!=Profile::RoutedCatalogBatch||!snap.catalog_ready||snap.catalog_selected.is_some(){return Err("No active batch download".into());}
    remote_ex_desktop_features::directory::selected_entries(&snap.catalog,&indexes)?;
    let marker=indexes.first().copied();
    let worker=locked(&manager.worker);
    worker.as_ref().ok_or("No active catalog process")?.tx.try_send(WorkerCommand::CatalogBatch(indexes)).map_err(|_|"Batch selection unavailable".to_owned())?;
    snap.catalog_selected=marker;Ok(snap.clone())
}
#[tauri::command]
pub fn routed_audio_volume(window:WebviewWindow,managers:State<'_,RoutedManagers>,slot:Option<u8>,volume:u8)->Result<Snapshot,String>{
    require_main(&window)?;
    let slots=locked(&managers.slots);let manager=&slots.sessions[slot_index(slot)?];let snap=manager.snapshot();
    if snap.stage!=Stage::Connected||!snap.profile.audio()||volume>100{return Err("No active audio playback".into());}
    let worker=locked(&manager.worker);worker.as_ref().ok_or("No active audio process")?.tx.try_send(WorkerCommand::Volume(volume)).map_err(|_|"Audio control unavailable".to_owned())?;Ok(snap)
}
#[tauri::command]
pub async fn inspect_transfer_checkpoint(window:WebviewWindow,path:String,confirmed:bool)->Result<remote_ex_desktop_features::checkpoint::Inspection,String>{
    require_main(&window)?;
    if !confirmed||path.is_empty()||path.len()>2048{return Err("Explicit local checkpoint inspection required".into());}
    if window.state::<SessionManager>().busy()||window.state::<RoutedManagers>().any_busy()||window.state::<crate::presence::PresenceManager>().busy(){return Err("Finish active sessions before inspecting a checkpoint".into());}
    tauri::async_runtime::spawn_blocking(move||remote_ex_desktop_features::checkpoint::inspect_path(&PathBuf::from(path)))
        .await.map_err(|_|"Checkpoint inspection interrupted")?
}
#[tauri::command]
pub async fn select_transfer_file(window:WebviewWindow,receive:bool,directory:Option<bool>)->Result<Option<String>,String>{
    require_main(&window)?;
    #[cfg(any(target_os="windows",target_os="macos",target_os="linux"))]
    {
        let dialog=rfd::AsyncFileDialog::new();
        let file=if directory.unwrap_or(false){dialog.pick_folder().await}else if receive{dialog.save_file().await}else{dialog.pick_file().await};
        file.map(|f|f.path().to_str().map(str::to_owned).ok_or("Unsupported local path".to_owned())).transpose()
    }
    #[cfg(not(any(target_os="windows",target_os="macos",target_os="linux")))]
    {let _=(receive,directory);Err("Native file selection unavailable".into())}
}
#[tauri::command]
pub fn routed_prepare(window:WebviewWindow,manager:State<'_,SessionManager>,managers:State<'_,RoutedManagers>,slot:Option<u8>,role:String,url:String,server_id:String,mode:String,display_id:Option<u32>,relay_only:bool,persistent:bool,storage_consent:bool,ca_path:Option<String>,save_history:Option<bool>,quality:Option<String>,sender:Option<String>,transfer_path:Option<String>,volume:Option<u8>,extra_displays:Option<Vec<u32>>,resume_from:Option<String>,checkpoint_path:Option<String>,shared_identity:Option<bool>,secondary_control:Option<bool>,extended:Option<bool>,armed:Option<bool>,portal_source:Option<String>,power_action:Option<String>)->Result<Snapshot,String>{
    require_main(&window)?;
    let profile=match (mode.as_str(),sender.as_deref()){
        ("test",_)=>Profile::RoutedTest,("view",_)=>Profile::RoutedView,("control",_)=>Profile::RoutedControl,("av_view",_)=>Profile::RoutedAvView,("av_control",_)=>Profile::RoutedAvControl,("audio",_)=>Profile::RoutedAudio,("clipboard_sync",_)=>Profile::RoutedClipboardSync,("catalog",_)=>Profile::RoutedCatalog,("catalog_batch",_)=>Profile::RoutedCatalogBatch,("manage",_)=>Profile::RoutedManage,("power",_)=>Profile::RoutedPower,
        ("file",Some("host"))=>Profile::RoutedFileHost,("file",Some("controller"))=>Profile::RoutedFileController,
        ("text",Some("host"))=>Profile::RoutedTextHost,("text",Some("controller"))=>Profile::RoutedTextController,
        ("png",Some("host"))=>Profile::RoutedPngHost,("png",Some("controller"))=>Profile::RoutedPngController,
        ("directory",Some("host"))=>Profile::RoutedDirectoryHost,("directory",Some("controller"))=>Profile::RoutedDirectoryController,
        _=>return Err("Invalid routed mode or direction".into()),
    };
    let history=if save_history.unwrap_or(false){Some(crate::trust::database_path(&window)?)}else{None};
    let i=slot_index(slot)?;
    let mut slots=locked(&managers.slots);
    if manager.busy(){return Err("Finish the LAN session first".into());}
    let exclusive=role=="host"||profile.exchange().is_some()||matches!(profile,Profile::RoutedAudio|Profile::RoutedClipboardSync|Profile::RoutedCatalog|Profile::RoutedCatalogBatch|Profile::RoutedManage|Profile::RoutedPower);
    let shared=shared_identity.unwrap_or(false);
    if shared&&(!persistent||exclusive){return Err("Shared identity is only for persistent outgoing test/view/control sessions".into());}
    let identity=if shared{0}else{i as u8};
    for (n,other) in slots.sessions.iter().enumerate(){
        if n==i||!other.busy(){continue;}
        if exclusive||slots.exclusive[n]{return Err("Host and content-sharing sessions require exclusive access".into());}
        if persistent&&slots.identity_slot[n]==Some(identity)&&!(shared&&slots.shared[n]){return Err("Choose shared identity in all slots using the same device ID".into());}
    }
    let result=slots.sessions[i].prepare_routed(&role,url.trim(),server_id.trim(),profile,display_id,relay_only,persistent,storage_consent,ca_path,history,quality.as_deref().unwrap_or("compat"),transfer_path,volume.unwrap_or(75),extra_displays.unwrap_or_default(),identity,resume_from,checkpoint_path,shared,secondary_control.unwrap_or(false),extended.unwrap_or(false),armed.unwrap_or(false),None,portal_source,power_action,None)?;
    slots.exclusive[i]=exclusive;slots.identity_slot[i]=persistent.then_some(identity);slots.shared[i]=shared;Ok(result)
}
/// Explicit local password access. Only screen view/control, no saved grants
/// or implicit arming. The supervisor transfers the secret on its own pipe.
#[tauri::command]
pub fn routed_password_prepare(window:WebviewWindow,manager:State<'_,SessionManager>,managers:State<'_,RoutedManagers>,slot:Option<u8>,role:String,url:String,server_id:String,mode:String,display_id:Option<u32>,relay_only:bool,persistent:bool,storage_consent:bool,ca_path:Option<String>,quality:Option<String>,extended:Option<bool>,device_code:Option<String>,password:String,confirmed:bool,credential_action:Option<String>,repeat:Option<bool>)->Result<Snapshot,String>{
    require_main(&window)?;
    let password=zeroize::Zeroizing::new(password);
    if !confirmed{return Err("Explicit password access approval is required".into());}
    let profile=match mode.as_str(){"view"=>Profile::RoutedView,"control"=>Profile::RoutedControl,_=>return Err("Password access supports screen view/control only".into())};
    let host=match role.as_str(){"host"=>true,"controller"=>false,_=>return Err("Unknown password role".into())};
    let repeat=repeat.unwrap_or(false);
    if repeat&&!host{return Err("Only the local host can enable repeated password access".into());}
    let action=credential_action.as_deref().unwrap_or("temporary");
    if !matches!(action,"temporary"|"save"|"reuse")||!host&&action!="temporary"{return Err("Invalid local password storage action".into());}
    if action=="reuse"{
        if !password.is_empty(){return Err("Saved password activation must not include a password".into());}
    }else if !(12..=256).contains(&password.len())||password.chars().any(char::is_control){return Err("Use a 12–256 byte connection password".into());}
    let i=slot_index(slot)?;
    let mut slots=locked(&managers.slots);
    if manager.busy()||slots.sessions.iter().any(SessionManager::busy){return Err("Finish other sessions before password access".into());}
    if persistent&&!storage_consent||host&&(!persistent||i!=0||device_code.is_some()){return Err("Use primary device slot and explicitly approve stable local identity storage".into());}
    let pin=remote_ex_signaling::decode_hex::<32>(server_id.trim()).map_err(|_|"Invalid server identity")?;
    let _=remote_ex_rendezvous_client::Endpoint::secure(url.trim(),pin)?;
    let launch=if host{
        #[cfg(any(target_os="windows",target_os="macos",target_os="linux"))]
        {
            use remote_ex_security::identity_store::native as vault;
            use remote_ex_rendezvous_client::password_access::LocalPassword;
            let id=vault::open_slot(0)?;
            let record=if action=="reuse"{
                let saved=vault::load_password_record(0)?.ok_or("No saved connection password; set one first")?;
                LocalPassword::decode_local(id.fingerprint(),pin,&saved)?.encode_local(pin)?
            }else{
                LocalPassword::create_local(id.fingerprint(),password.as_bytes())?.encode_local(pin)?
            };
            if action=="save"{vault::save_password_record(0,&record)?;}
            PasswordLaunch{code:"-record".into(),secret:zeroize::Zeroizing::new(remote_ex_signaling::hex(&record)),repeat}
        }
        #[cfg(not(any(target_os="windows",target_os="macos",target_os="linux")))]
        {return Err("Local password record storage unavailable".into());}
    }else{
        PasswordLaunch{code:remote_ex_rendezvous_client::password_access::normalize_code(device_code.as_deref().ok_or("Enter device code")?)?,secret:password,repeat:false}
    };
    let result=slots.sessions[i].prepare_routed(&role,url.trim(),server_id.trim(),profile,display_id,relay_only,persistent,storage_consent,ca_path,None,quality.as_deref().unwrap_or("compat"),None,75,Vec::new(),i as u8,None,None,false,false,extended.unwrap_or(false),false,None,None,None,Some(launch))?;
    slots.exclusive[i]=true;slots.identity_slot[i]=persistent.then_some(i as u8);slots.shared[i]=false;Ok(result)
}
#[tauri::command]
pub fn routed_password_forget(window:WebviewWindow,manager:State<'_,SessionManager>,managers:State<'_,RoutedManagers>,confirmed:bool)->Result<(),String>{
    require_main(&window)?;
    if !confirmed{return Err("Confirm deleting the saved local password record".into());}
    let slots=locked(&managers.slots);
    if manager.busy()||slots.sessions.iter().any(SessionManager::busy){return Err("Disable password access and finish sessions before removing the saved password".into());}
    #[cfg(any(target_os="windows",target_os="macos",target_os="linux"))]
    {remote_ex_security::identity_store::native::delete_password_record(0)}
    #[cfg(not(any(target_os="windows",target_os="macos",target_os="linux")))]
    {Err("Local credential storage unavailable".into())}
}
/// Locally activating a persisted, independently scoped policy arms exactly
/// one visible session or a bounded visible service in slot zero. No automatic login activation.
#[tauri::command]
pub async fn host_policy_activate(window:WebviewWindow,manager:State<'_,SessionManager>,managers:State<'_,RoutedManagers>,server_id:String,device_id:String,confirmed:bool,sessions:Option<u8>)->Result<Snapshot,String>{
    require_main(&window)?;
    let limit=sessions.unwrap_or(1);if !matches!(limit,1|3|12){return Err("Choose one, three or twelve supervised sessions".into());}
    let (run_seconds,wait_seconds)=if limit==12{(7200u64,900u64)}else{(1800,300)};
    if !confirmed||!cfg!(any(target_os="windows",target_os="macos")){return Err("Explicit saved host policy activation is required on Windows/macOS".into());}
    let path=crate::trust::database_path(&window)?;
    let policy=crate::policy::get(&path,&server_id,&device_id)?;
    let check=policy.clone();
    tauri::async_runtime::spawn_blocking(move||crate::policy::verify_display(&check)).await.map_err(|_|"Display verification task failed")??;
    let mut slots=locked(&managers.slots);
    if manager.busy()||slots.sessions.iter().any(SessionManager::busy){return Err("Finish all other sessions first".into());}
    // Re-read the exact policy under the registry lock. A concurrent revoke
    // either prevents this start or subsequently stops the newly armed child.
    if crate::policy::get(&path,&server_id,&device_id)?!=policy{return Err("Saved host policy changed".into());}
    let profile=match policy.mode.as_str(){"view"=>Profile::RoutedView,"control"=>Profile::RoutedControl,_=>return Err("Invalid policy mode".into())};
    let wall_deadline=crate::policy::now()?.checked_add(run_seconds).ok_or("Host service clock overflow")?.min(policy.expires_at);
    let auto=AutoApproval{peer_key:policy.peer_key.clone(),local_key:policy.host_key.clone(),expires_at:policy.expires_at,display_width:policy.display_width,display_height:policy.display_height,display_name:policy.display_name.clone(),policy_path:path.clone(),policy:policy.clone(),limit,wait_seconds,deadline:Instant::now()+Duration::from_secs(run_seconds),wall_deadline};
    let result=slots.sessions[0].prepare_routed("host",&policy.url,&policy.server_id,profile,Some(policy.display_id),policy.relay_only,true,true,None,Some(path),&policy.quality,None,75,Vec::new(),0,None,None,false,false,policy.extended,true,Some(auto),None,None,None)?;
    slots.exclusive[0]=true;slots.identity_slot[0]=Some(0);slots.shared[0]=false;Ok(result)
}
#[tauri::command]
pub fn lan_confirm(window: WebviewWindow, manager: State<'_, SessionManager>, peer_key: String, approved: bool) -> Result<Snapshot, String> {
    require_main(&window)?;
    if manager.snapshot().profile.routed(){return Err("Use device-ID confirmation for a routed session".into());}
    manager.confirm(&peer_key, approved)
}
#[tauri::command]
pub fn routed_confirm(window:WebviewWindow,managers:State<'_,RoutedManagers>,slot:Option<u8>,device_id:String,peer_key:String,approved:bool)->Result<Snapshot,String>{
    require_main(&window)?;
    let slots=locked(&managers.slots);let manager=&slots.sessions[slot_index(slot)?];
    if !manager.snapshot().profile.routed(){return Err("No routed session to confirm".into());}
    let key=remote_ex_signaling::decode_hex::<32>(peer_key.trim()).map_err(|_|"Invalid peer key")?;
    let expected=remote_ex_signaling::hex(&remote_ex_security::fingerprint(&key));
    if expected!=device_id.trim().to_ascii_lowercase(){return Err("Device ID does not match the verified public key".into());}
    let snapshot=manager.snapshot();
    if snapshot.saved_policy{return Err("Saved policy session has a fixed peer and cannot be manually changed".into());}
    if snapshot.armed{
        let server=snapshot.server_scope.ok_or("Missing armed host server scope")?;
        let trusted=crate::trust::trusted_list(window,server)?;
        if !trusted.iter().any(|d|d.device_id==expected&&d.public_key==remote_ex_signaling::hex(&key)){return Err("Armed host requires an existing verified peer pin for this server".into());}
    }
    manager.confirm(&peer_key,approved)
}
#[tauri::command]
pub fn lan_disconnect(window: WebviewWindow, manager: State<'_, SessionManager>) -> Result<Snapshot, String> {
    require_main(&window)?; manager.request_stop(); Ok(manager.snapshot())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn support_evidence_is_bounded_and_excludes_sensitive_snapshot_fields(){
        let mut s=Snapshot{stage:Stage::Connected,active:true,profile:Profile::RoutedControl,
            local_key:Some("SECRET_LOCAL_KEY".into()),detail:Some("SECRET_ERROR_PATH".into()),
            device_id:Some("SECRET_DEVICE".into()),peer_id:Some("SECRET_PEER".into()),
            server_scope:Some("SECRET_SERVER".into()),manage_token:Some("SECRET_TOKEN".into()),
            catalog:vec![remote_ex_desktop_features::directory::Entry{parts:vec!["SECRET_FILENAME".into()],directory:false,size:42}],
            stream_quality:Some("SECRET_FORMAT".into()),route_type:Some("SECRET_ROUTE".into()),
            decoded_fps:Some(f64::NAN),network_bps:Some(u64::MAX),loss_pct:Some(101.0),
            transfer_done:Some(9),transfer_total:Some(3),checkpoint_saved:Some(u64::MAX),
            ..Snapshot::default()};
        let report=SessionEvidence::from_snapshot(&s,Some(1),true);
        let json=serde_json::to_string(&report).unwrap();
        assert!(!json.contains("SECRET"));assert!(report.route.is_none());
        assert!(report.decoded_fps.is_none()&&report.network_bps.is_none()&&report.loss_pct.is_none());
        assert!(report.transfer_done.is_none()&&report.transfer_total.is_none()&&report.checkpoint_saved.is_none());
        s.route_type=Some("relay".into());s.rtt_ms=Some(24);s.decoded_fps=Some(29.5);
        let report=SessionEvidence::from_snapshot(&s,Some(1),true);
        assert_eq!(report.route,Some("relay"));assert_eq!(report.rtt_ms,Some(24));assert_eq!(report.decoded_fps,Some(29.5));
        s.stage=Stage::Failed;s.active=false;
        let ended=SessionEvidence::from_snapshot(&s,Some(1),false);
        assert!(ended.route.is_none()&&ended.rtt_ms.is_none()&&ended.decoded_fps.is_none());
        let all=support_report(&SessionManager::default(),&RoutedManagers::default(),&crate::presence::PresenceManager::default());
        let json=serde_json::to_value(all).unwrap();assert_eq!(json["routed"].as_array().unwrap().len(),3);assert_eq!(json["schema"],1);
    }
    #[test]
    fn clear_finished_preserves_active_and_drops_terminal_results(){
        let manager=SessionManager::default();
        {let mut snap=locked(&manager.shared);snap.stage=Stage::Connected;snap.active=true;}
        assert!(manager.clear_finished().is_err());
        {let mut snap=locked(&manager.shared);snap.stage=Stage::Failed;snap.active=false;snap.detail=Some("old result".into());snap.transfer_done=Some(100);}
        let reset=manager.clear_finished().unwrap();
        assert_eq!(reset.stage,Stage::Idle);assert!(!reset.active);assert!(reset.detail.is_none());assert!(reset.transfer_done.is_none());
    }
    #[test]
    fn privacy_confirmation_must_match_local_pending_state(){
        let shared=Mutex::new(Snapshot{stage:Stage::Connected,active:true,profile:Profile::RoutedView,privacy_available:true,privacy_pending:Some(true),..Snapshot::default()});
        let mut pass=false;let mut failure=None;
        handle_output(&shared,Output::Stdout("SHARING_PAUSED".into()),&mut pass,&mut failure);
        assert!(failure.is_none());assert!(locked(&shared).privacy_paused);assert!(locked(&shared).privacy_pending.is_none());
        handle_output(&shared,Output::Stdout("SHARING_RESUMED".into()),&mut pass,&mut failure);
        assert!(failure.is_some());assert!(locked(&shared).privacy_paused);
    }
    #[test]
    fn service_never_rearms_a_failed_or_revoked_session(){
        assert!(may_rearm(3,1,true,true,false,true));
        assert!(!may_rearm(1,1,true,true,false,true));
        assert!(!may_rearm(3,3,true,true,false,true));
        assert!(!may_rearm(3,1,false,true,false,true));
        assert!(!may_rearm(3,1,true,false,false,true));
        assert!(!may_rearm(3,1,true,true,true,true));
        assert!(!may_rearm(3,1,true,true,false,false));
        assert!(may_rearm(12,11,true,true,false,true));assert!(!may_rearm(12,12,true,true,false,true));
    }
    #[test]
    fn only_specific_private_endpoints_and_valid_keys() {
        assert!(local_endpoint("127.0.0.1:47821").is_ok());
        assert!(local_endpoint("192.168.1.8:47821").is_ok());
        assert!(local_endpoint("[::1]:47821").is_ok());
        assert!(local_endpoint("0.0.0.0:47821").is_err());
        assert!(local_endpoint("8.8.8.8:47821").is_err());
        assert!(local_endpoint("127.0.0.1:0").is_err());
        assert!(key_valid(&"ab".repeat(32), Profile::Diagnostic));
        assert!(!key_valid(&"00".repeat(32), Profile::Diagnostic));
        assert!(!key_valid("x\nALLOW DIAGNOSTIC", Profile::Diagnostic));
        assert!(key_valid(&"ab".repeat(64), Profile::Screen));
        assert!(!key_valid(&"ab".repeat(32), Profile::Screen));
        assert!(!key_valid(&("ab".repeat(32) + &"00".repeat(32)), Profile::Screen));
    }
    #[test]
    fn control_requires_distinct_consent_and_release_marker() {
        assert_eq!(Profile::Control.consent(true), "ALLOW SCREEN AND INPUT");
        assert_eq!(Profile::Control.consent(false), "ALLOW REMOTE INPUT");
        let shared = Mutex::new(Snapshot { stage: Stage::Connected, active: true, local_key: None, detail: None, profile: Profile::Control, input_released: false, device_id: None, peer_id: None, decoded_fps: None, decoded_bps: None, transfer_done:None, transfer_total:None, transfer_verified:false, transfer_paused:false, checkpoint_saved:None, directory_entries:None, clipboard_sent:None, clipboard_received:None, catalog:Vec::new(), catalog_ready:false,catalog_selected:None,manage_review:None,manage_token:None,manage_submitted:false,manage_approved:false,manage_applied:None,power_review:None,power_approved:false,power_receipt:None,power_accepted:None,power_os_submitted:false,privacy_available:false,privacy_paused:false,privacy_pending:None,secondary_control:false,armed:false,password_access:false,password_authenticated:false,password_retry:0,armed_wait:300,saved_policy:false,service_running:false,service_limit:0,service_completed:0,service_expires_at:None,server_scope:None,extended:false,stream_quality:None,stream_decoded:None,resume_offset:None, audio_volume:None, network_bps:None, rtt_ms:None, loss_pct:None, route_type:None, net_at:None, view_at:None });
        let (mut pass, mut failure) = (false, None);
        stage(&shared, Stage::Stopping, None);
        assert!(locked(&shared).active);
        handle_output(&shared, Output::Stdout("INPUT_RELEASED".into()), &mut pass, &mut failure);
        assert!(locked(&shared).input_released);
        assert!(!pass);
    }
    #[test]
    fn live_metrics_expire_independently_and_never_survive_end(){
        let now=Instant::now();
        let mut s=Snapshot{stage:Stage::Connected,active:true,network_bps:Some(1000),rtt_ms:Some(30),loss_pct:Some(1.0),route_type:Some("relay".into()),decoded_fps:Some(30.0),decoded_bps:Some(10000),net_at:Some(now),view_at:Some(now),..Snapshot::default()};
        s.expire_metrics(now);assert_eq!(s.rtt_ms,Some(30));assert_eq!(s.decoded_fps,Some(30.0));
        s.expire_metrics(now+Duration::from_secs(4));assert!(s.rtt_ms.is_none()&&s.route_type.is_none()&&s.decoded_fps.is_none());
        s.net_at=Some(now);s.view_at=Some(now);s.rtt_ms=Some(30);s.decoded_fps=Some(30.0);s.stage=Stage::Passed;s.active=false;
        s.expire_metrics(now);assert!(s.rtt_ms.is_none()&&s.decoded_fps.is_none());
    }
    #[test]
    fn status_requires_valid_local_key_and_terminal_state() {
        let shared = Mutex::new(Snapshot { stage: Stage::Starting, active: true, local_key: None, detail: None, profile: Profile::Diagnostic, input_released: false, device_id: None, peer_id: None, decoded_fps: None, decoded_bps: None, transfer_done:None, transfer_total:None, transfer_verified:false, transfer_paused:false, checkpoint_saved:None, directory_entries:None, clipboard_sent:None, clipboard_received:None, catalog:Vec::new(), catalog_ready:false,catalog_selected:None,manage_review:None,manage_token:None,manage_submitted:false,manage_approved:false,manage_applied:None,power_review:None,power_approved:false,power_receipt:None,power_accepted:None,power_os_submitted:false,privacy_available:false,privacy_paused:false,privacy_pending:None,secondary_control:false,armed:false,password_access:false,password_authenticated:false,password_retry:0,armed_wait:300,saved_policy:false,service_running:false,service_limit:0,service_completed:0,service_expires_at:None,server_scope:None,extended:false,stream_quality:None,stream_decoded:None,resume_offset:None, audio_volume:None, network_bps:None, rtt_ms:None, loss_pct:None, route_type:None, net_at:None, view_at:None });
        let (mut pass, mut fail) = (false, None);
        handle_output(&shared, Output::Stdout(format!("KEY {}", "ab".repeat(32))), &mut pass, &mut fail);
        assert_eq!(locked(&shared).stage, Stage::AwaitingApproval);
        stage(&shared, Stage::Canceled, None);
        assert!(!locked(&shared).active);
        assert!(locked(&shared).local_key.is_none());
    }
}

#[cfg(test)]
mod password_rearm_tests{
    use super::*;
    #[test]
    fn repeated_password_access_requires_verified_release_or_clean_pre_auth_exit(){
        let mut s=Snapshot{password_access:true,armed:true,stage:Stage::Passed,password_authenticated:true,input_released:true,..Snapshot::default()};
        assert!(may_rearm_password(&s,false));assert!(!may_rearm_password(&s,true));
        s.input_released=false;assert!(!may_rearm_password(&s,false));
        s.stage=Stage::Failed;s.password_retry=1;assert!(!may_rearm_password(&s,false));
        s.password_authenticated=false;assert!(may_rearm_password(&s,false));
        s.password_retry=2;assert!(may_rearm_password(&s,false));
        s.password_retry=0;assert!(!may_rearm_password(&s,false));
        s.password_retry=1;s.stage=Stage::Canceled;assert!(!may_rearm_password(&s,false));
    }
}
