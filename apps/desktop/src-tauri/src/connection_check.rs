//! Explicit connection diagnosis without device registration or authorization.
use std::{sync::Mutex,time::{Duration,Instant}};
use tauri::{Manager,WebviewWindow};
use remote_ex_rendezvous_client::{Connection,Endpoint};
use serde::Serialize;
static LAST:Mutex<Option<Instant>>=Mutex::new(None);
#[derive(Serialize)]
pub struct Report{verified:bool,code:&'static str,elapsed_ms:u64,custom_ca:bool,wss_ms:Option<u64>,challenge_ms:Option<u64>}
impl Report{
    fn failure(code:&'static str,start:Instant,custom_ca:bool)->Self{
        Self{verified:false,code,elapsed_ms:elapsed(start),custom_ca,wss_ms:None,challenge_ms:None}
    }
}
fn elapsed(start:Instant)->u64{start.elapsed().as_millis().min(u64::MAX as u128)as u64}
#[tauri::command]
pub async fn server_preflight(window:WebviewWindow,url:String,server_id:String,ca_path:Option<String>,confirmed:bool)->Result<Report,String>{
    if window.label()!="main"||!confirmed{return Err("Explicit local server preflight required".into());}
    if window.state::<crate::lan::SessionManager>().busy()||window.state::<crate::lan::RoutedManagers>().any_busy()||window.state::<crate::presence::PresenceManager>().busy(){return Err("Finish active sessions and registration before checking the server".into());}
    let start=Instant::now();
    let ca=ca_path.filter(|s|!s.is_empty());
    let custom=ca.is_some()||remote_ex_signaling::decode_hex::<32>(&server_id).ok().is_some_and(|pin|remote_ex_rendezvous_client::official_service::matches(&url,pin).unwrap_or(false));
    if url.len()>512||url.chars().any(|c|c.is_whitespace()||c.is_control()){return Ok(Report::failure("endpoint_invalid",start,custom));}
    let Ok(pin)=remote_ex_signaling::decode_hex::<32>(&server_id)else{return Ok(Report::failure("endpoint_invalid",start,custom));};
    let Ok(endpoint)=Endpoint::secure(&url,pin)else{return Ok(Report::failure("endpoint_invalid",start,custom));};
    {
        let mut last=LAST.lock().map_err(|_|"Server check unavailable")?;
        if last.is_some_and(|x|x.elapsed()<Duration::from_secs(3)){return Err("Wait before checking the server again".into());}
        *last=Some(Instant::now());
    }
    let roots=match tauri::async_runtime::spawn_blocking(move||remote_ex_rendezvous_client::official_service::password_roots(&url,pin,ca.as_deref().map(remote_ex_rendezvous_client::tls_roots::private).transpose()?)).await{
        Ok(Ok(roots))=>roots,
        Ok(Err(_))=>return Ok(Report::failure("ca_invalid",start,custom)),
        Err(_)=>return Err("CA check interrupted".into()),
    };
    let evidence=Connection::preflight_evidence(endpoint,roots).await;
    Ok(Report{verified:evidence.code=="verified",code:evidence.code,elapsed_ms:elapsed(start),custom_ca:custom,wss_ms:evidence.wss_ms,challenge_ms:evidence.challenge_ms})
}
