#![forbid(unsafe_code)]
//! Authenticated registration client. WSS requires verified CA/hostname
//! and a separately configured application server ID. The only plaintext
//! option is explicitly selected numeric IPv4 loopback development.
pub mod secure_route;
pub mod password_access;
pub mod mobile_controller;
pub mod mobile_media;
pub mod tls_roots;
pub mod official_service;
use futures_util::{SinkExt,StreamExt};
use remote_ex_rendezvous_protocol::{Client,ClientFrame,Server,ServerFrame,VERSION,MAX_MESSAGE};
use remote_ex_security::{DeviceIdentity,Fingerprint};
use remote_ex_signaling::{decode_hex,hex};
use std::{collections::VecDeque,sync::Arc,time::{Duration,Instant}};
use tokio::{net::TcpStream,time::timeout};
use tokio_tungstenite::{connect_async_tls_with_config,Connector,MaybeTlsStream,WebSocketStream,tungstenite::{Message,protocol::WebSocketConfig}};
use url::{Url,Host};

pub type Result<T> = std::result::Result<T,String>;
const CONNECT_LIMIT: Duration = Duration::from_secs(10);
const IO_LIMIT: Duration = Duration::from_secs(5);

#[derive(Clone)]
pub struct Endpoint { url: Url, expected: Option<Fingerprint> }
impl Endpoint {
    fn parse(value:&str)->Result<Url>{
        let u=Url::parse(value).map_err(|_|"Invalid signaling URL")?;
        if !u.username().is_empty()||u.password().is_some()||u.query().is_some()||u.fragment().is_some()||u.path()!="/v1/ws"||u.host().is_none(){
            return Err("Use a server URL with /v1/ws, no credentials, query or fragment".into());
        }
        Ok(u)
    }
    pub fn secure(value:&str,expected:Fingerprint)->Result<Self>{
        let url=Self::parse(value)?;
        if url.scheme()!="wss"||expected==[0;32]{return Err("WSS and a configured nonzero server identity are required".into());}
        Ok(Self{url,expected:Some(expected)})
    }
    pub fn development(value:&str)->Result<Self>{
        let url=Self::parse(value)?;
        if url.scheme()!="ws"||!matches!(url.host(),Some(Host::Ipv4(ip)) if ip.is_loopback()){
            return Err("Plain WebSocket is restricted to explicit numeric IPv4 loopback development".into());
        }
        Ok(Self{url,expected:None})
    }
}
/// Closed, non-sensitive outcome codes for the explicit local preflight.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct PreflightEvidence {
    pub code: &'static str,
    /// DNS/TCP/TLS and WebSocket upgrade measured together, not network RTT.
    pub wss_ms: Option<u64>,
    pub challenge_ms: Option<u64>,
}
struct ChallengeFailure {
    evidence: PreflightEvidence,
    message: String,
}
fn millis(start:Instant)->u64{start.elapsed().as_millis().min(u64::MAX as u128) as u64}
fn challenge_failure(code:&'static str,message:impl Into<String>,wss_ms:Option<u64>,challenge_ms:Option<u64>)->ChallengeFailure{
    ChallengeFailure{evidence:PreflightEvidence{code,wss_ms,challenge_ms},message:message.into()}
}
pub struct Connection {
    ws: WebSocketStream<MaybeTlsStream<TcpStream>>,
    device_id: String,
    failed: bool,
    pending:VecDeque<Server>,
    last_ping:Instant,
    ping_pending:Option<Instant>,
    official_ice:bool,
}
impl Connection {
    pub async fn register(endpoint: Endpoint, identity:&DeviceIdentity)->Result<Self>{
        let roots=rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        Self::register_with_roots(endpoint,identity,roots).await
    }
    /// Explicit CA trust configuration (e.g. a private organization's CA).
    /// Hostname, validity, chain and signature verification remain enabled.
    pub async fn register_with_roots(endpoint:Endpoint,identity:&DeviceIdentity,roots:rustls::RootCertStore)->Result<Self>{
        Self::register_scoped(endpoint,identity,roots,false,false).await
    }
    pub async fn register_controller(endpoint:Endpoint,identity:&DeviceIdentity)->Result<Self>{
        let roots=rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        Self::register_controller_with_roots(endpoint,identity,roots).await
    }
    pub async fn register_controller_with_roots(endpoint:Endpoint,identity:&DeviceIdentity,roots:rustls::RootCertStore)->Result<Self>{
        if endpoint.url.scheme()!="wss"||endpoint.expected.is_none(){return Err("Shared controller registration requires verified WSS".into());}
        Self::register_scoped(endpoint,identity,roots,true,false).await
    }
    pub async fn register_password(endpoint:Endpoint,identity:&DeviceIdentity,roots:rustls::RootCertStore,controller_only:bool)->Result<Self>{
        if endpoint.url.scheme()!="wss"||endpoint.expected.is_none(){return Err("Password registration requires pinned WSS".into());}
        Self::register_scoped(endpoint,identity,roots,controller_only,true).await
    }
    pub async fn resolve_password_device(&mut self,code:&str)->Result<[u8;32]>{
        if !remote_ex_rendezvous_protocol::device_code_valid(code){return Err("Invalid device code".into());}
        self.send(Client::ResolveDevice{code:code.into()}).await?;
        let Server::ResolvedDevice{code:returned,device_id,public_key}=self.receive(IO_LIMIT).await? else{return Err("Device unavailable".into());};
        let key=decode_hex::<32>(&public_key).map_err(|_|"Invalid device identity")?;
        if returned!=code||!device_id.starts_with(code)||device_id!=hex(&remote_ex_security::fingerprint(&key))||!remote_ex_security::valid_public_key(&key)||device_id==self.device_id{
            return Err("Device identity mismatch".into());
        }
        Ok(key)
    }
    pub(crate) async fn password_ready(&mut self,session:&str)->Result<()>{
        self.send(Client::PasswordReady{session:session.into()}).await?;
        match self.receive(Duration::from_secs(15)).await?{
            Server::PasswordReady{session:id} if id==session=>Ok(()),
            _=>Err("Password route not ready".into()),
        }
    }
    async fn register_scoped(endpoint:Endpoint,identity:&DeviceIdentity,roots:rustls::RootCertStore,controller_only:bool,password_mode:bool)->Result<Self>{
        let official_ice=if password_mode{official_service::matches(endpoint.url.as_str(),endpoint.expected.ok_or("Missing server pin")?)?}else{false};
        let(mut conn,server,nonce)=Self::open_challenge(endpoint,roots).await?;
        conn.official_ice=official_ice;
        conn.device_id=hex(&identity.fingerprint());
        let public_key=hex(&identity.public_key());
        let registration=if password_mode{Client::RegisterPassword{public_key,signature:hex(&identity.sign_password_registration(&server,&nonce,controller_only)),controller_only}}else if controller_only{Client::RegisterController{public_key,signature:hex(&identity.sign_controller_registration(&server,&nonce))}}
            else{Client::Register{public_key,signature:hex(&identity.sign_registration(&server,&nonce))}};
        conn.send_inner(registration).await?;
        match conn.receive(IO_LIMIT).await?{
            Server::Registered{device_id} if device_id==conn.device_id=>Ok(conn),
            _=>Err("Server rejected registration or changed the device identity".into()),
        }
    }
    async fn open_challenge(endpoint:Endpoint,roots:rustls::RootCertStore)->Result<(Self,[u8;32],[u8;32])>{
        Self::open_challenge_detailed(endpoint,roots).await.map(|(conn,server,nonce,_)|(conn,server,nonce)).map_err(|e|e.message)
    }
    async fn open_challenge_detailed(endpoint:Endpoint,roots:rustls::RootCertStore)->std::result::Result<(Self,[u8;32],[u8;32],PreflightEvidence),ChallengeFailure>{
        let tls=rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_safe_default_protocol_versions().map_err(|_|challenge_failure("tls_configuration","Invalid TLS configuration",None,None))?
            .with_root_certificates(roots).with_no_client_auth();
        let cfg=WebSocketConfig::default().max_message_size(Some(MAX_MESSAGE)).max_frame_size(Some(MAX_MESSAGE)).max_write_buffer_size(2*MAX_MESSAGE);
        let started=Instant::now();
        let (ws,_)=timeout(CONNECT_LIMIT,connect_async_tls_with_config(endpoint.url.as_str(),Some(cfg),true,Some(Connector::Rustls(Arc::new(tls)))))
            .await.map_err(|_|challenge_failure("connect_timeout","Signaling connection timed out",None,None))?
            .map_err(|e|{
                // I/O failures may also be TLS failures. Do not claim a
                // specific certificate or network cause without evidence.
                use tokio_tungstenite::tungstenite::Error;
                let code=match e{Error::Http(_)|Error::HttpFormat(_)|Error::Protocol(_)=>"websocket_rejected",_=>"transport_or_tls"};
                challenge_failure(code,"Signaling connection or TLS verification failed",None,None)
            })?;
        let wss_ms=Some(millis(started));
        let mut conn=Self{ws,device_id:String::new(),failed:false,pending:VecDeque::new(),last_ping:Instant::now(),ping_pending:None,official_ice:false};
        let challenge_start=Instant::now();
        let failure=|code,message:String|challenge_failure(code,message,wss_ms,Some(millis(challenge_start)));
        let received=conn.receive(IO_LIMIT).await.map_err(|e|failure(if e=="Signaling receive timed out"{"challenge_timeout"}else{"challenge_invalid"},e))?;
        let Server::Challenge{server,nonce}=received else{return Err(failure("challenge_invalid","Expected registration challenge".into()));};
        let server=decode_hex::<32>(&server).map_err(|_|failure("challenge_invalid","Invalid server identity".into()))?;
        let nonce=decode_hex::<32>(&nonce).map_err(|_|failure("challenge_invalid","Invalid registration nonce".into()))?;
        if endpoint.expected.is_some_and(|expected|expected!=server){return Err(failure("server_mismatch","Configured server identity mismatch".into()));}
        if server==[0;32]||nonce==[0;32]{return Err(failure("challenge_invalid","Invalid zero server challenge".into()));}
        Ok((conn,server,nonce,PreflightEvidence{code:"verified",wss_ms,challenge_ms:Some(millis(challenge_start))}))
    }
    /// Verify the exact WSS endpoint, certificate chain/hostname and expected
    /// server challenge ID without generating or sending a device identity.
    /// No registration, enrollment check, ICE or media is performed.
    pub async fn preflight(endpoint:Endpoint)->Result<()>{
        let roots=rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        Self::preflight_with_roots(endpoint,roots).await
    }
    pub async fn preflight_with_roots(endpoint:Endpoint,roots:rustls::RootCertStore)->Result<()>{
        if endpoint.url.scheme()!="wss"||endpoint.expected.is_none(){return Err("Preflight requires a pinned WSS endpoint".into());}
        let(mut conn,_,_)=Self::open_challenge(endpoint,roots).await?;
        // Drop the socket immediately; never send a registration proof.
        conn.failed=true;drop(conn);Ok(())
    }
    /// Same handshake and challenge path as registration, but never sends
    /// a device key, registration proof, session request or ICE message.
    pub async fn preflight_evidence(endpoint:Endpoint,roots:rustls::RootCertStore)->PreflightEvidence{
        if endpoint.url.scheme()!="wss"||endpoint.expected.is_none(){return PreflightEvidence{code:"endpoint_invalid",wss_ms:None,challenge_ms:None};}
        match Self::open_challenge_detailed(endpoint,roots).await{
            Ok((mut conn,_,_,evidence))=>{conn.failed=true;drop(conn);evidence},
            Err(e)=>e.evidence,
        }
    }
    pub fn device_id(&self)->&str{&self.device_id}
    async fn send_inner(&mut self,message:Client)->Result<()>{
        if self.failed{return Err("Signaling closed".into());}
        message.validate().map_err(str::to_owned)?;
        let data=serde_json::to_string(&ClientFrame{version:VERSION,message}).map_err(|_|"Cannot encode signaling message")?;
        if data.len()>MAX_MESSAGE{return Err("Signaling message exceeds limit".into());}
        let result=timeout(IO_LIMIT,self.ws.send(Message::Text(data.into()))).await;
        if !matches!(result,Ok(Ok(()))){self.failed=true;return Err("Signaling write failed".into());}
        Ok(())
    }
    pub async fn send(&mut self,message:Client)->Result<()>{
        if matches!(message,Client::Register{..}|Client::RegisterController{..}|Client::RegisterPassword{..}){return Err("Already registered".into());}
        self.send_inner(message).await
    }
    pub async fn receive(&mut self,limit:Duration)->Result<Server>{
        if self.failed{return Err("Signaling closed".into());}
        if let Some(event)=self.pending.pop_front(){return Ok(event);}
        self.receive_network(limit).await
    }
    async fn receive_network(&mut self,limit:Duration)->Result<Server>{
        if self.failed{return Err("Signaling closed".into());}
        let limit=limit.min(Duration::from_secs(60));
        let result=timeout(limit,async{
            loop{
                match self.ws.next().await{
                    Some(Ok(Message::Text(data)))=>{
                        if data.len()>MAX_MESSAGE{return Err("Signaling message exceeds limit".to_string());}
                        let frame:ServerFrame=serde_json::from_str(data.as_str()).map_err(|_|"Invalid signaling response")?;
                        if frame.version!=VERSION{return Err("Signaling version mismatch".into());}
                        frame.message.validate().map_err(str::to_owned)?;
                        return Ok(frame.message);
                    }
                    Some(Ok(Message::Ping(_)))=>{self.ws.flush().await.map_err(|_|"WebSocket pong failed")?;}
                    Some(Ok(Message::Pong(_)))=>{},
                    Some(Ok(Message::Close(_)))|None|Some(Err(_))=>return Err("Signaling transport closed".into()),
                    _=>return Err("Invalid signaling frame".into()),
                }
            }
        }).await;
        match result {
            Ok(Ok(message))=>Ok(message),
            Ok(Err(e))=>{self.failed=true;Err(e)},
            Err(_)=>{self.failed=true;Err("Signaling receive timed out".into())}
        }
    }
    /// Wait for one incoming route with a bounded local arming window.
    /// No authorization is granted here. The caller verifies the exact
    /// pinned controller, grant and authenticated media before sharing.
    pub async fn wait_armed_incoming(&mut self,limit:Duration,canceled:impl Fn()->bool)->Result<Server>{
        let limit=limit.min(Duration::from_secs(900));
        if limit.is_zero()||!self.pending.is_empty(){return Err("Invalid armed wait state".into());}
        let start=Instant::now();let mut incoming=None;
        // No pending pong is allowed to escape into subsequent handshake.
        loop{
            if canceled(){return Err("Armed host canceled".into());}
            if start.elapsed()>=limit{return Err("Armed host window expired".into());}
            if incoming.is_some()&&self.ping_pending.is_none(){return incoming.take().ok_or_else(||"Incoming request missing".into());}
            if self.ping_pending.is_some_and(|at|at.elapsed()>=IO_LIMIT){return Err("Armed host heartbeat timed out".into());}
            if incoming.is_none()&&self.ping_pending.is_none()&&self.last_ping.elapsed()>=Duration::from_secs(10){
                self.send(Client::Ping).await?;let now=Instant::now();self.last_ping=now;self.ping_pending=Some(now);
            }
            tokio::select!{
                biased;
                event=self.receive(IO_LIMIT)=>match event?{
                    Server::Pong if self.ping_pending.take().is_some()=>{},
                    event @ Server::Incoming{..} if incoming.is_none()=>incoming=Some(event),
                    _=>return Err("Unexpected armed host signaling response".into()),
                },
                _=tokio::time::sleep(Duration::from_millis(50))=>{},
            }
        }
    }
    /// Both route members opt into the one-time bounded lease before ICE.
    pub async fn request_extended_lease(&mut self,session:&str)->Result<()>{
        if !self.pending.is_empty(){return Err("Unexpected pending records before lease".into());}
        self.send(Client::ExtendLease{session:session.into()}).await?;
        match self.receive(Duration::from_secs(10)).await?{
            Server::LeaseGranted{session:id,seconds} if id==session&&seconds==remote_ex_rendezvous_protocol::EXTENDED_ROUTE_SECONDS=>Ok(()),
            _=>Err("Extended route lease not granted".into()),
        }
    }
    /// Application heartbeats; unexpected records or missing pong stop the
    /// session. No implicit reconnect.
    pub async fn route_tick(&mut self)->Result<()>{
        if self.ping_pending.is_some_and(|at|at.elapsed()>=IO_LIMIT){return Err("Signaling heartbeat timed out".into());}
        if self.ping_pending.is_none()&&self.last_ping.elapsed()>=Duration::from_secs(10){
            self.send(Client::Ping).await?;
            let now=Instant::now();self.last_ping=now;self.ping_pending=Some(now);
        }
        tokio::select!{
            biased;
            event=self.receive(IO_LIMIT)=>{
                match event?{
                    Server::Pong if self.ping_pending.take().is_some()=>Ok(()),
                    _=>Err("Routed session interrupted".into()),
                }
            }
            _=tokio::time::sleep(Duration::from_millis(10))=>Ok(()),
        }
    }
    pub async fn finish_route(&mut self,session:&str)->Result<()>{
        for _ in 0..2{
            match self.receive(IO_LIMIT).await?{
                Server::Pong if self.ping_pending.take().is_some()=>continue,
                Server::Closed{session:id,reason} if id==session&&reason=="closed"=>return Ok(()),
                _=>return Err("Expected explicit route closure".into()),
            }
        }
        Err("Expected explicit route closure".into())
    }
    /// Request operator-configured ICE credentials once after the encrypted
    /// handshake. Preserve up to four racing ciphertext records in order.
    pub async fn request_ice(&mut self,session:&str)->Result<remote_ex_rendezvous_protocol::IceConfig>{
        if !self.pending.is_empty(){return Err("Unexpected pending records before ICE configuration".into());}
        self.send(Client::IceConfig{session:session.into()}).await?;
        for _ in 0..5{
            match self.receive_network(IO_LIMIT).await?{
                Server::IceConfig{session:id,config} if id==session=>{
                    if self.official_ice{if let Err(e)=official_service::check_official_ice(&config){self.failed=true;return Err(e);}}
                    return Ok(config);
                },
                event @ Server::Signal{session:_,payload:remote_ex_rendezvous_protocol::Signal::Sealed{..}}=>{
                    if !matches!(&event,Server::Signal{session:id,..} if id==session){self.failed=true;return Err("Wrong ICE session".into());}
                    self.pending.push_back(event);
                },
                _=>{self.failed=true;return Err("Unexpected ICE configuration response".into());}
            }
        }
        self.failed=true;Err("ICE configuration record limit exceeded".into())
    }
    pub async fn close(mut self)->Result<()>{
        timeout(IO_LIMIT,self.ws.close(None)).await.map_err(|_|"Signaling close timed out")?.map_err(|_|"Signaling close failed".into())
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[tokio::test]
    async fn challenge_evidence_does_not_register(){
        use tokio::net::TcpListener;
        use tokio_tungstenite::accept_async;
        for (pin,expected_code) in [([1;32],"verified"),([2;32],"server_mismatch")]{
            let listener=TcpListener::bind("127.0.0.1:0").await.unwrap();
            let endpoint=Endpoint{url:Url::parse(&format!("ws://{}/v1/ws",listener.local_addr().unwrap())).unwrap(),expected:Some(pin)};
            let host=tokio::spawn(async move{
                let (tcp,_)=listener.accept().await.unwrap();
                let mut ws=accept_async(tcp).await.unwrap();
                let data=serde_json::to_string(&ServerFrame{version:VERSION,message:Server::Challenge{server:hex(&[1;32]),nonce:hex(&[3;32])}}).unwrap();
                ws.send(Message::Text(data.into())).await.unwrap();
                // Dropping the challenge-only connection must not send a
                // registration proof or any other application data.
                match timeout(Duration::from_secs(2),ws.next()).await{
                    Ok(None)|Ok(Some(Err(_)))|Ok(Some(Ok(Message::Close(_))))=>{},
                    other=>panic!("unexpected client record: {other:?}"),
                }
            });
            let result=Connection::open_challenge_detailed(endpoint,tls_roots::public()).await;
            let evidence=match result{Ok((mut conn,_,_,e))=>{conn.failed=true;drop(conn);e},Err(e)=>e.evidence};
            assert_eq!(evidence.code,expected_code);assert!(evidence.wss_ms.is_some()&&evidence.challenge_ms.is_some());
            host.await.unwrap();
        }
    }
    #[tokio::test]
    async fn preflight_rejects_unpinned_development_and_reports_closed_transport(){
        let endpoint=Endpoint::development("ws://127.0.0.1:1/v1/ws").unwrap();
        assert_eq!(Connection::preflight_evidence(endpoint,tls_roots::public()).await.code,"endpoint_invalid");
        let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint=Endpoint::secure(&format!("wss://{}/v1/ws",listener.local_addr().unwrap()),[1;32]).unwrap();
        let host=tokio::spawn(async move{let (tcp,_)=listener.accept().await.unwrap();drop(tcp);});
        let report=Connection::preflight_evidence(endpoint,tls_roots::public()).await;
        assert_eq!(report.code,"transport_or_tls");assert_eq!(report.wss_ms,None);assert_eq!(report.challenge_ms,None);
        host.await.unwrap();
    }
    #[test]
    fn endpoints_fail_closed(){
        assert!(Endpoint::development("ws://127.0.0.1:47822/v1/ws").is_ok());
        assert!(Endpoint::development("ws://192.168.1.2:47822/v1/ws").is_err());
        assert!(Endpoint::development("ws://localhost:47822/v1/ws").is_err());
        assert!(Endpoint::secure("ws://127.0.0.1/v1/ws",[1;32]).is_err());
        assert!(Endpoint::secure("wss://example.com/v1/ws",[0;32]).is_err());
        assert!(Endpoint::secure("wss://user@example.com/v1/ws",[1;32]).is_err());
        assert!(Endpoint::secure("wss://example.com/v1/ws",[1;32]).is_ok());
    }
}

#[derive(Clone,Debug,PartialEq,Eq)]
pub enum PresenceEvent { Heartbeat, RequestDeclined, Devices(Vec<remote_ex_rendezvous_protocol::DeviceStatus>) }

/// Explicit presence only. No acceptance of routed sessions, no capture,
/// no input or auto-reconnect. A single outstanding Ping must receive a Pong
/// within five seconds; unrelated frames cannot extend this deadline.
pub async fn presence(
    conn:&mut Connection,stop:tokio::sync::watch::Receiver<bool>,duration:Duration,event:impl FnMut(PresenceEvent),
)->Result<()>{presence_queries(conn,stop,duration,None,event).await}
async fn presence_queries(
    conn:&mut Connection,mut stop:tokio::sync::watch::Receiver<bool>,duration:Duration,
    mut queries:Option<&mut tokio::sync::mpsc::Receiver<Vec<String>>>,mut event:impl FnMut(PresenceEvent),
)->Result<()>{
    use tokio::time::{Instant, interval, MissedTickBehavior};
    let deadline=Instant::now()+duration.min(Duration::from_secs(300));
    let mut tick=interval(Duration::from_millis(250));
    tick.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut next_ping=Instant::now();
    let mut awaiting:Option<Instant>=None;
    let mut lookup:Option<(Instant,Vec<String>)>=None;
    let mut next_lookup=Instant::now();
    loop{
        if *stop.borrow()||Instant::now()>=deadline{return Ok(());}
        tokio::select!{
            biased;
            changed=stop.changed()=>{
                if changed.is_err()||*stop.borrow(){return Ok(());}
            },
            _=tick.tick()=>{
                let now=Instant::now();
                if now>=deadline{return Ok(());}
                if awaiting.is_some_and(|due|now>=due){return Err("Presence heartbeat timed out".into());}
                if lookup.as_ref().is_some_and(|(due,_)|now>=*due){return Err("Presence lookup timed out".into());}
                if awaiting.is_none()&&now>=next_ping{
                    conn.send(Client::Ping).await?;
                    awaiting=Some(Instant::now()+Duration::from_secs(5));
                    next_ping=Instant::now()+Duration::from_secs(10);
                }
            },
            query=async{match queries.as_deref_mut(){Some(q)=>q.recv().await,None=>std::future::pending().await}},
                if lookup.is_none()&&Instant::now()>=next_lookup=>{
                if let Some(targets)=query{
                    conn.send(Client::Lookup{targets:targets.clone()}).await?;
                    lookup=Some((Instant::now()+Duration::from_secs(5),targets));
                    next_lookup=Instant::now()+Duration::from_secs(2);
                }else{queries=None;}
            },
            response=conn.receive(Duration::from_secs(30))=>{
                match response?{
                    Server::Pong if awaiting.take().is_some()=>event(PresenceEvent::Heartbeat),
                    Server::Presence{items}=>{
                        let Some((_,targets))=lookup.take()else{return Err("Unexpected presence lookup result".into());};
                        if !items.iter().map(|d|d.device_id.as_str()).eq(targets.iter().map(String::as_str)){return Err("Mismatched presence lookup".into());}
                        event(PresenceEvent::Devices(items));
                    },
                    Server::Incoming{session,..}=>{
                        conn.send(Client::Decision{session,grant:None,host_nonce:None}).await?;
                        event(PresenceEvent::RequestDeclined);
                    }
                    Server::Closed{..}=>{},
                    _=>return Err("Unexpected presence response".into()),
                }
            }
        }
    }
}

#[derive(Clone,Debug,PartialEq,Eq)]
pub enum PresenceLifecycle { Online(String), Heartbeat, RequestDeclined, Reconnecting(u8), Devices(Vec<remote_ex_rendezvous_protocol::DeviceStatus>) }

/// Retry presence only after an established connection fails. Authentication,
/// TLS, protocol or pin mismatches are terminal. Re-registration uses the same
/// locally owned identity but never resumes a session or prior input grant.
pub async fn online_with_retry(
    endpoint:Endpoint,identity:&DeviceIdentity,stop:tokio::sync::watch::Receiver<bool>,duration:Duration,retry:bool,event:impl FnMut(PresenceLifecycle),
)->Result<()>{online_with_queries(endpoint,identity,stop,duration,retry,None,event).await}
pub async fn online_with_queries(
    endpoint:Endpoint,identity:&DeviceIdentity,mut stop:tokio::sync::watch::Receiver<bool>,
    duration:Duration,retry:bool,mut queries:Option<&mut tokio::sync::mpsc::Receiver<Vec<String>>>,mut event:impl FnMut(PresenceLifecycle),
)->Result<()>{
    online_with_queries_and_roots(endpoint,identity,stop,duration,retry,queries,tls_roots::public(),event).await
}
pub async fn online_with_queries_and_roots(
    endpoint:Endpoint,identity:&DeviceIdentity,mut stop:tokio::sync::watch::Receiver<bool>,
    duration:Duration,retry:bool,mut queries:Option<&mut tokio::sync::mpsc::Receiver<Vec<String>>>,
    roots:rustls::RootCertStore,mut event:impl FnMut(PresenceLifecycle),
)->Result<()>{
    use tokio::time::Instant;
    let deadline=Instant::now()+duration.min(Duration::from_secs(300));
    let mut attempts=0u8;
    loop{
        if *stop.borrow()||Instant::now()>=deadline{return Ok(());}
        let mut conn=tokio::select!{
            biased;
            _=stop.changed()=>return Ok(()),
            _=tokio::time::sleep_until(deadline)=>return Ok(()),
            result=Connection::register_with_roots(endpoint.clone(),identity,roots.clone())=>result?,
        };
        event(PresenceLifecycle::Online(conn.device_id().to_owned()));
        let remaining=deadline.saturating_duration_since(Instant::now());
        let result=presence_queries(&mut conn,stop.clone(),remaining,queries.as_deref_mut(),|e|event(match e{
            PresenceEvent::Heartbeat=>PresenceLifecycle::Heartbeat,
            PresenceEvent::RequestDeclined=>PresenceLifecycle::RequestDeclined,
            PresenceEvent::Devices(items)=>PresenceLifecycle::Devices(items),
        })).await;
        let close=conn.close().await;
        match result{
            Ok(())=>return if *stop.borrow(){Ok(())}else{close},
            Err(e)=>{
                if !retry||attempts>=3||!matches!(e.as_str(),"Signaling transport closed"|"Signaling write failed"|"Presence heartbeat timed out"|"Signaling receive timed out"){return Err(e);}
                attempts+=1;
                event(PresenceLifecycle::Reconnecting(attempts));
                tokio::select!{
                    biased;
                    _=stop.changed()=>return Ok(()),
                    _=tokio::time::sleep_until(deadline)=>return Ok(()),
                    _=tokio::time::sleep(Duration::from_secs(1u64<<attempts))=>{},
                }
            }
        }
    }
}
