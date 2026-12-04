//! Bounded one-attempt native Android owner. No raw signing, JS bridge,
//! automatic enrollment, host role, background session or reconnect.
use std::{sync::{Mutex,Arc,atomic::{AtomicBool,AtomicI64,Ordering}},time::Duration};
use serde::{Deserialize,Serialize};
use remote_ex_security::{DeviceIdentity,identity_store::decode_seed};
use remote_ex_signaling::decode_hex;
use remote_ex_rendezvous_client::{mobile_controller::{ReviewedController,ReviewedPasswordController,MobileProfile},mobile_media::{OfferState,IceReview},tls_roots};
use remote_ex_rendezvous_protocol::IceItem;
use tokio::sync::mpsc;
use zeroize::Zeroizing;
type Result<T>=std::result::Result<T,String>;
const MAX:usize=64*1024;
const MAX_REVIEW:usize=24*1024;
const MAX_CA:usize=16*1024;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Review{url:String,server:String,host:String,control:bool,ice:IceReview,confirmed:bool,
    #[serde(default)] ca_pem:Option<String>,
    #[serde(default)] password:Option<String>}
enum ReviewedRoute{Pinned(ReviewedController),Password(ReviewedPasswordController)}
fn reviewed_roots(pem:Option<&str>)->Result<rustls::RootCertStore>{
    match pem{
        None=>Ok(tls_roots::public()),
        Some(text) if !text.is_empty()&&text.len()<=MAX_CA=>tls_roots::from_pem(text.as_bytes()),
        _=>Err("Invalid reviewed CA bundle size".into()),
    }
}
#[derive(Deserialize)]
#[serde(tag="type",rename_all="snake_case",deny_unknown_fields)]
enum Command{Answer{sdp:String},Ice{items:Vec<IceItem>},Connected{local:String,remote:String,relay_both:bool},Close}
#[derive(Serialize)]
#[serde(tag="type",rename_all="snake_case")]
enum Event<'a>{
    Offer{session:&'a str,sdp:&'a str,config:&'a remote_ex_rendezvous_protocol::IceConfig},
    Signed{local:&'a str,remote:&'a str},Ice{items:&'a [IceItem]},
    Ready{geometry:&'a remote_ex_rendezvous_client::mobile_media::Geometry},
    Ended,Failed{stage:&'static str,reason:&'static str}
}
struct Session{
    id:i64,commands:mpsc::Sender<Command>,events:mpsc::Receiver<Vec<u8>>,
    cancel:Arc<AtomicBool>,finished:Arc<AtomicBool>,pending:Option<Vec<u8>>,
}
static SESSION:Mutex<Option<Session>>=Mutex::new(None);
static NEXT:AtomicI64=AtomicI64::new(1);
fn emit(tx:&mpsc::Sender<Vec<u8>>,event:Event<'_>)->Result<()>{
    let bytes=serde_json::to_vec(&event).map_err(|_|"Invalid native media event")?;
    if bytes.len()>MAX{return Err("Native media event exceeds bound".into());}
    tx.try_send(bytes).map_err(|_|"Native media owner unavailable".into())
}
async fn command(rx:&mut mpsc::Receiver<Command>,seconds:u64)->Result<Command>{
    tokio::time::timeout(Duration::from_secs(seconds),rx.recv()).await.map_err(|_|"Native media step timed out")?.ok_or_else(||"Native owner closed".into())
}
// Only closed diagnostic categories reach Java. Never return raw protocol,
// provider, certificate, address, credential or other peer-supplied text.
fn failure_code(error:&str)->&'static str{
    match error{
        "Invalid SDP version, size or premature ICE" => "sdp_bounds",
        "Expected exact VP8 video and data-only SDP" => "sdp_profile",
        "Inactive or invalid video port"|"Invalid data-channel port"|"Rejected or unbundled data channel"|
        "Invalid BUNDLE video mid"|"Invalid BUNDLE data mid"|"Data channel is not in the exact video BUNDLE group"|
        "Unexpected nonzero bundle-only data channel" => "sdp_bundle",
        "Invalid SDP fingerprint"|"Invalid SHA-256 SDP fingerprint"|"Conflicting SDP fingerprints"|
        "Missing SDP fingerprint"|"DTLS identity collision"|"Connected DTLS or relay mismatch" => "dtls_identity",
        "Controller SDP must be receive-only" => "sdp_direction",
        "Invalid local SDP proof"|"Host SDP signature mismatch"|"Missing host SDP proof" => "sdp_proof",
        "Unreviewed STUN server"|"Unreviewed or expired TURN configuration"|"Reviewed relay unavailable"|
        "Invalid or unapproved ICE candidate"|"Unexpected media line" => "ice_policy",
        "Native media step timed out"|"Native controller authentication timed out"|"Native attempt exceeded limit"|
        "Signaling receive timed out"|"Native route limit" => "timeout",
        "Signaling connection or TLS verification failed"|"Configured server identity mismatch" => "tls_or_pin",
        "Unexpected routed record or closed session"|"Signaling transport closed"|"Routed session interrupted" => "peer_closed",
        _=>"rejected",
    }
}
async fn run(review:ReviewedRoute,identity:DeviceIdentity,ice:IceReview,roots:rustls::RootCertStore,rx:&mut mpsc::Receiver<Command>,tx:&mpsc::Sender<Vec<u8>>,stage:&mut &'static str)->Result<()>{
    *stage="authenticate";
    let route=match review{ReviewedRoute::Pinned(r)=>r.connect_with_roots(&identity,roots).await?,ReviewedRoute::Password(r)=>r.connect_with_roots(&identity,roots).await?};
    *stage="host_offer";
    let (offer,cfg)=OfferState::open(route,&ice).await?;
    emit(tx,Event::Offer{session:&offer.session(),sdp:offer.offer(),config:&cfg})?;
    drop(cfg);
    *stage="local_answer";
    let Command::Answer{sdp}=command(rx,15).await? else{return Err("Unexpected native answer state".into());};
    *stage="signed_sdp";
    let signed=offer.sign_answer(&identity,sdp).await?;
    drop(identity);
    let (local,remote)=signed.fingerprints();
    emit(tx,Event::Signed{local,remote})?;
    *stage="local_ice";
    let Command::Ice{items}=command(rx,20).await? else{return Err("Unexpected native ICE state".into());};
    *stage="encrypted_ice";
    let (transport,items)=signed.exchange(items).await?;
    emit(tx,Event::Ice{items:&items})?;
    *stage="dtls_transport";
    let Command::Connected{local,remote,relay_both}=command(rx,22).await? else{return Err("Unexpected native transport state".into());};
    *stage="host_geometry";
    let (mut live,geometry)=transport.ready(&local,&remote,relay_both).await?;
    emit(tx,Event::Ready{geometry:&geometry})?;
    // All setup operations have their own deadlines. A verified live
    // session ends on explicit close, foreground cancellation or lost
    // signaling/media liveness, not elapsed wall-clock time.
    *stage="live";
    loop{
        tokio::select!{
            biased;
            msg=rx.recv()=>match msg{Some(Command::Close)=>{*stage="close";return live.close().await},_=>return Err("Unexpected live command".into())},
            result=live.tick()=>result?,
        }
    }
}
fn start(seed:&[u8],data:&[u8])->Result<i64>{
    if data.is_empty()||data.len()>MAX_REVIEW{return Err("Invalid native review size".into());}
    let identity=decode_seed(seed)?;
    let mut spec:Review=serde_json::from_slice(data).map_err(|_|"Invalid native review")?;
    let password=spec.password.take().map(Zeroizing::new);
    spec.ice.validate()?;
    let server=decode_hex::<32>(&spec.server).map_err(|_|"Invalid server pin")?;
    let roots=if password.is_some(){
        let custom=spec.ca_pem.as_deref().map(|pem|reviewed_roots(Some(pem))).transpose()?;
        remote_ex_rendezvous_client::official_service::password_roots(&spec.url,server,custom)?
    }else{reviewed_roots(spec.ca_pem.as_deref())?};
    let profile=if spec.control{MobileProfile::Control}else{MobileProfile::View};
    let review=if let Some(password)=password{
        ReviewedRoute::Password(ReviewedPasswordController::new(&spec.url,server,&identity,&spec.host,password,profile,spec.ice.relay_only,spec.confirmed)?)
    }else{
        let host=decode_hex::<32>(&spec.host).map_err(|_|"Invalid host pin")?;
        ReviewedRoute::Pinned(ReviewedController::new(&spec.url,server,&identity,host,profile,spec.ice.relay_only,spec.confirmed)?)
    };
    let mut slot=SESSION.lock().map_err(|_|"Native owner unavailable")?;
    if slot.as_ref().is_some_and(|s|!s.finished.load(Ordering::Acquire)){return Err("Another native controller is running".into());}
    let id=NEXT.fetch_add(1,Ordering::Relaxed);
    if id<=0{return Err("Native controller generation exhausted".into());}
    let (cmd_tx,mut cmd_rx)=mpsc::channel(4);
    let (event_tx,event_rx)=mpsc::channel(8);
    let cancel=Arc::new(AtomicBool::new(false));let finished=Arc::new(AtomicBool::new(false));
    let c=cancel.clone();let f=finished.clone();
    std::thread::Builder::new().name("rex-native-route".into()).spawn(move||{
        let mut stage="runtime";
        let result=tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|_|"Native runtime unavailable".to_owned()).and_then(|rt|rt.block_on(async{
            tokio::select!{
                biased;
                _=async{while !c.load(Ordering::Acquire){tokio::time::sleep(Duration::from_millis(25)).await;}}=>Ok(()),
                result=run(review,identity,spec.ice,roots,&mut cmd_rx,&event_tx,&mut stage)=>result,
            }
        }));
        let event=match result{Ok(())=>Event::Ended,Err(error)=>Event::Failed{stage,reason:failure_code(&error)}};
        let _=emit(&event_tx,event);
        f.store(true,Ordering::Release);
    }).map_err(|_|"Cannot start native route worker")?;
    *slot=Some(Session{id,commands:cmd_tx,events:event_rx,cancel,finished,pending:None});
    Ok(id)
}
fn send(id:i64,bytes:&[u8])->Result<()>{
    if bytes.is_empty()||bytes.len()>MAX{return Err("Invalid native command size".into());}
    let command:Command=serde_json::from_slice(bytes).map_err(|_|"Invalid native command")?;
    let slot=SESSION.lock().map_err(|_|"Native owner unavailable")?;
    let s=slot.as_ref().filter(|s|s.id==id&&!s.cancel.load(Ordering::Acquire)).ok_or("Native attempt not current")?;
    s.commands.try_send(command).map_err(|_|"Native command queue unavailable".into())
}
fn poll(id:i64,out:&mut [u8])->i32{
    let Ok(mut slot)=SESSION.lock()else{return -1};
    let Some(s)=slot.as_mut().filter(|s|s.id==id)else{return -1};
    let data=s.pending.take().or_else(||s.events.try_recv().ok());
    if let Some(bytes)=data{
        if bytes.len()>out.len(){s.pending=Some(bytes);return -1;}
        out[..bytes.len()].copy_from_slice(&bytes);return bytes.len() as i32;
    }
    if s.finished.load(Ordering::Acquire){return -1;}
    0
}
fn stop(id:i64){
    if let Ok(slot)=SESSION.lock(){if let Some(s)=slot.as_ref().filter(|s|s.id==id){s.cancel.store(true,Ordering::Release);}}
}
// Fixed JNI wrapper provides validated local buffers. Every secret copy is
// bounded and zeroized; commands never contain credentials or arbitrary data.
#[no_mangle]
pub unsafe extern "C" fn rex_android_session_start(seed:*const u8,seed_len:usize,data:*const u8,len:usize)->i64{
    if seed.is_null()||data.is_null()||seed_len!=32||len==0||len>MAX_REVIEW{return 0;}
    let mut key=Zeroizing::new([0u8;32]);
    unsafe{std::ptr::copy_nonoverlapping(seed,key.as_mut_ptr(),32);}
    start(key.as_ref(),unsafe{std::slice::from_raw_parts(data,len)}).unwrap_or(0)
}
#[no_mangle]
pub unsafe extern "C" fn rex_android_session_send(id:i64,data:*const u8,len:usize)->i32{
    if data.is_null()||len==0||len>MAX{return 0;}
    if send(id,unsafe{std::slice::from_raw_parts(data,len)}).is_ok(){1}else{0}
}
#[no_mangle]
pub unsafe extern "C" fn rex_android_session_poll(id:i64,out:*mut u8,len:usize)->i32{
    if out.is_null()||len!=MAX{return -1;}
    poll(id,unsafe{std::slice::from_raw_parts_mut(out,len)})
}
#[no_mangle]
pub extern "C" fn rex_android_session_stop(id:i64){stop(id)}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn diagnostic_codes_never_echo_untrusted_errors(){
        assert_eq!(failure_code("Rejected or unbundled data channel"),"sdp_bundle");
        assert_eq!(failure_code("Host SDP signature mismatch"),"sdp_proof");
        assert_eq!(failure_code("https://user:secret@example.invalid/"),"rejected");
        let json=serde_json::to_value(Event::Failed{stage:"host_offer",reason:failure_code("secret")}).unwrap();
        assert_eq!(json,serde_json::json!({"type":"failed","stage":"host_offer","reason":"rejected"}));
    }
    #[test]fn explicit_ca_never_falls_back(){
        assert!(!reviewed_roots(None).unwrap().is_empty());
        assert!(reviewed_roots(Some("")).is_err());
        assert!(reviewed_roots(Some("-----BEGIN PRIVATE KEY-----\nAAAA\n-----END PRIVATE KEY-----")).is_err());
        assert!(reviewed_roots(Some(&"A".repeat(MAX_CA+1))).is_err());
        assert!(reviewed_roots(Some("-----BEGIN CERTIFICATE-----\nAAAA\n-----END CERTIFICATE-----")).is_err());
    }
    #[test]fn invalid_review_and_stale_handle_fail_closed(){
        let seed=[1;32];assert!(start(&seed,b"{}").is_err());
        let request=serde_json::json!({"url":"wss://localhost/v1/ws","server":"01".repeat(32),"host":"00".repeat(32),"control":false,"confirmed":true,"ice":{"stun":null,"turn":null,"relay_only":false}});
        assert!(start(&seed,&serde_json::to_vec(&request).unwrap()).is_err());
        assert!(send(999,b"{\"type\":\"close\"}").is_err());
        assert_eq!(poll(999,&mut[0;8]),-1);
        stop(999);
    }
}
