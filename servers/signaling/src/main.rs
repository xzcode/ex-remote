//! Same validated configuration is used by preflight and actual startup.
//! A check never binds a socket, issues credentials or prints secrets.
use std::{collections::HashSet,net::{IpAddr,SocketAddr},time::Duration,path::{Path,PathBuf},io::Write};
use axum_server::tls_rustls::RustlsConfig;
use remote_ex_signaling::decode_hex;
use remote_ex_rendezvous::turn::IceIssuer;
type Error=Box<dyn std::error::Error>;
struct Settings{
    address:SocketAddr,public:bool,allowed:Option<HashSet<String>>,accountless:bool,
    tls:Option<(axum::Router,RustlsConfig,remote_ex_rendezvous::Telemetry)>,metrics:Option<PathBuf>,stun:bool,turn:bool,relay_count:usize,eligible_relay_count:usize,web_origin_configured:bool,web_origin_count:usize,
}
fn optional(name:&str)->Result<Option<String>,Error>{
    match std::env::var(name){
        Ok(s) if !s.is_empty()=>Ok(Some(s)),
        Ok(_)=>Err(format!("{name} must not be empty").into()),
        Err(std::env::VarError::NotPresent)=>Ok(None),
        Err(_)=>Err(format!("{name} must be valid UTF-8").into()),
    }
}
fn allowlist(path:&str)->Result<HashSet<String>,Error>{Ok(remote_ex_rendezvous::admin::Allowlist::read(std::path::Path::new(path))?.into_set())}
// Snapshot location is operator-selected, private, and outside the HTTP router.
fn metrics_path()->Result<Option<PathBuf>,Error>{
    let Some(p)=optional("REMOTE_EX_METRICS_FILE")? else{return Ok(None)};
    let path=PathBuf::from(p);
    if !path.is_absolute()||path.file_name().and_then(|x|x.to_str())!=Some("signaling-metrics.json") {
        return Err("Metrics path must be absolute and end in signaling-metrics.json".into());
    }
    let meta=std::fs::symlink_metadata(path.parent().ok_or("Metrics directory missing")?)?;
    if !meta.is_dir()||meta.file_type().is_symlink(){return Err("Invalid metrics directory".into());}
    match std::fs::symlink_metadata(&path) {
        Ok(meta) if !meta.is_file()||meta.file_type().is_symlink()=>return Err("Invalid metrics file".into()),
        Ok(_)=>{},
        Err(e) if e.kind()==std::io::ErrorKind::NotFound=>{},
        Err(e)=>return Err(e.into()),
    }
    Ok(Some(path))
}
fn write_metrics(path:&Path,t:&remote_ex_rendezvous::Telemetry)->Result<(),Error>{
    let mut tmp=tempfile::NamedTempFile::new_in(path.parent().ok_or("Metrics directory missing")?)?;
    serde_json::to_writer(tmp.as_file_mut(),&t.snapshot())?;
    tmp.write_all(b"\n")?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    Ok(())
}
fn start_metrics(path:Option<PathBuf>,t:remote_ex_rendezvous::Telemetry)->Result<Option<tokio::task::JoinHandle<()>>,Error>{
    let Some(path)=path else{return Ok(None)};
    write_metrics(&path,&t)?;
    Ok(Some(tokio::spawn(async move{
        let mut interval=tokio::time::interval(Duration::from_secs(5));
        interval.tick().await;
        loop {
            interval.tick().await;
            let p=path.clone();let t=t.clone();
            if !matches!(tokio::task::spawn_blocking(move||write_metrics(&p,&t).is_ok()).await,Ok(true)){
                eprintln!("EX Remote metrics snapshot unavailable");
            }
        }
    })))
}
async fn settings()->Result<Settings,Error>{
    let address:SocketAddr=optional("REMOTE_EX_SIGNAL_BIND")?.unwrap_or_else(||"127.0.0.1:47822".into()).parse().map_err(|_|"Invalid signaling bind address")?;
    let local=matches!(address.ip(),IpAddr::V4(ip) if ip.is_loopback());
    let public=match optional("REMOTE_EX_PUBLIC_BIND")?.as_deref(){None|Some("0")=>false,Some("1")=>true,_=>return Err("REMOTE_EX_PUBLIC_BIND must be 0 or 1".into())};
    if !local&&!public{return Err("Non-loopback bind requires explicit REMOTE_EX_PUBLIC_BIND=1".into());}
    if public&&address.port()==0{return Err("Public deployment requires a fixed nonzero port".into());}
    let allowed=optional("REMOTE_EX_ALLOWED_DEVICES_FILE")?.map(|p|allowlist(&p)).transpose()?;
    let accountless=match optional("REMOTE_EX_ADMISSION")?.as_deref(){None|Some("enrolled")=>false,Some("accountless-password")=>true,_=>return Err("Invalid signaling admission mode".into())};
    if accountless&&(!public||allowed.is_some()){return Err("Accountless password mode requires explicit public TLS opt-in and no allowlist".into());}
    if public&&allowed.is_none()&&!accountless{return Err("Public signaling requires an explicit admission policy".into());}
    use remote_ex_rendezvous::web_origin::WebOrigin;
    let single=optional("REMOTE_EX_WEB_ORIGIN")?;
    let multiple=optional("REMOTE_EX_WEB_ORIGINS")?;
    let web=match (single.as_deref(),multiple.as_deref()){
        (Some(_),Some(_))=>return Err("Choose either REMOTE_EX_WEB_ORIGIN or REMOTE_EX_WEB_ORIGINS, not both".into()),
        (Some(v),None)=>Some(WebOrigin::parse(v,local&&!public)?),
        (None,Some(v))=>Some(WebOrigin::parse_list(v,local&&!public)?),
        (None,None)=>None,
    };
    let web_origin_count=web.as_ref().map_or(0,WebOrigin::count);
    let web_origin_configured=web_origin_count!=0;
    if accountless&&web_origin_configured{return Err("Accountless password mode is native-only".into());}
    if web_origin_configured&&allowed.is_none(){return Err("Web origin requires explicit device enrollment".into());}
    let cert=optional("REMOTE_EX_TLS_CERT")?;let key=optional("REMOTE_EX_TLS_KEY")?;let identity=optional("REMOTE_EX_SERVER_ID")?;
    let stun=optional("REMOTE_EX_STUN_URL")?.is_some();
    let single_turn=optional("REMOTE_EX_TURN_URL")?.is_some();
    let secret=optional("REMOTE_EX_TURN_SECRET_FILE")?.is_some();
    let pool=optional("REMOTE_EX_RELAY_POOL_FILE")?.is_some();
    let region=optional("REMOTE_EX_RELAY_REGION")?.is_some();
    let turn=single_turn||pool;
    let mut relay_count=0;let mut eligible_relay_count=0;
    let metrics=metrics_path()?;
    let tls=match(cert,key,identity){
        (None,None,None)=>{
            if public||!local||allowed.is_some()||web_origin_configured{return Err("Enrollment, browser origin and non-loopback signaling require TLS".into());}
            if stun||turn||secret||region{return Err("ICE configuration requires WSS".into());}None
        }
        (Some(cert),Some(key),Some(identity))=>{
            if !remote_ex_rendezvous::valid_device_id(&identity){return Err("Server identity must be a nonzero lowercase 64-hex ID".into());}
            let pin=decode_hex::<32>(&identity)?;
            let issuer=IceIssuer::from_env().map_err(|_|"Invalid STUN/TURN configuration or unreadable secret file")?;
            relay_count=issuer.relay_count();eligible_relay_count=issuer.eligible_relay_count();
            let (app,telemetry)=if accountless{remote_ex_rendezvous::router_accountless(pin,Some(issuer))?}else{remote_ex_rendezvous::router_configured_with_web_telemetry(pin,Some(issuer),allowed.clone(),web)?};
            rustls::crypto::ring::default_provider().install_default().map_err(|_|"TLS provider already installed")?;
            let config=RustlsConfig::from_pem_file(cert,key).await.map_err(|_|"TLS certificate/private key cannot be loaded or matched")?;
            Some((app,config,telemetry))
        }
        _=>return Err("Set all of REMOTE_EX_TLS_CERT, REMOTE_EX_TLS_KEY, and REMOTE_EX_SERVER_ID or none for local-only plaintext development".into()),
    };
    Ok(Settings{address,public,allowed,accountless,tls,metrics,stun,turn,relay_count,eligible_relay_count,web_origin_configured,web_origin_count})
}
async fn shutdown_signal(){
    #[cfg(unix)]
    {
        if let Ok(mut term)=tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()){
            tokio::select!{_=tokio::signal::ctrl_c()=>{},_=term.recv()=>{}}
            return;
        }
    }
    let _=tokio::signal::ctrl_c().await;
}
#[tokio::main]
async fn main()->Result<(),Error>{
    let args:Vec<String>=std::env::args_os().skip(1).map(|s|s.into_string().map_err(|_|"Arguments must be valid UTF-8")).collect::<std::result::Result<_,_>>()?;
    if let Some(report)=remote_ex_rendezvous::admin::command(&args)?{println!("{report}");return Ok(());}
    let check=match args.as_slice(){
        []=>false,
        [arg] if arg=="--check-config"=>true,
        _=>return Err("Usage: remote-ex-rendezvous [--check-config | --protocol-info | --allowlist-info FILE | --allowlist-diff SOURCE STAGED | --new-allowlist OUTPUT ID KEY | --enroll-plan SOURCE OUTPUT ID KEY | --revoke-plan SOURCE OUTPUT ID]".into()),
    };
    let settings=settings().await?;
    if check{
        println!("{}",serde_json::json!({"schema":1,"valid":true,"mode":if settings.tls.is_some(){"wss"}else{"loopback_ws"},"public_opt_in":settings.public,"admission":if settings.accountless{"accountless-password"}else{"enrolled"},"enrollment_required":settings.allowed.is_some(),"enrolled_count":settings.allowed.as_ref().map_or(0,HashSet::len),"stun_configured":settings.stun,"turn_configured":settings.turn,"relay_count":settings.relay_count,"eligible_relay_count":settings.eligible_relay_count,"web_origin_configured":settings.web_origin_configured,"web_origin_count":settings.web_origin_count,"metrics_configured":settings.metrics.is_some(),"network_started":false}));
        return Ok(());
    }
    match settings.tls{
        None=>{
            let listener=tokio::net::TcpListener::bind(settings.address).await?;
            println!("EX Remote loopback plaintext development signaling: {}",listener.local_addr()?);
            let (app,telemetry)=remote_ex_rendezvous::router_with_telemetry();
            let metrics=start_metrics(settings.metrics,telemetry)?;
            let result=axum::serve(listener,app).with_graceful_shutdown(shutdown_signal()).await;
            if let Some(task)=metrics{task.abort();}
            result?;
        },
        Some((app,config,telemetry))=>{
            let listener=std::net::TcpListener::bind(settings.address)?;
            listener.set_nonblocking(true)?;
            let handle=axum_server::Handle::new();let shutdown=handle.clone();
            tokio::spawn(async move{shutdown_signal().await;shutdown.graceful_shutdown(Some(Duration::from_secs(5)));});
            if settings.accountless{println!("EX Remote native password WSS signaling: {}",listener.local_addr()?);}
            else if settings.public{println!("EX Remote enrolled WSS signaling: {}",listener.local_addr()?);}
            else{println!("EX Remote loopback WSS development signaling: {}",listener.local_addr()?);}
            let metrics=start_metrics(settings.metrics,telemetry)?;
            let result=axum_server::from_tcp_rustls(listener,config)?.handle(handle).serve(app.into_make_service_with_connect_info::<SocketAddr>()).await;
            if let Some(task)=metrics{task.abort();}
            result?;
        },
    }Ok(())
}
