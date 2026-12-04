//! Real local TLS, no device allowlist, actual OPAQUE and encrypted media
//! negotiation records. No screen capture, input or TURN network usage.
use axum_server::tls_rustls::RustlsConfig;
use remote_ex_rendezvous_client::{Connection,Endpoint,password_access};
use remote_ex_rendezvous::protocol::{Client,Server,Signal};
use remote_ex_security::DeviceIdentity;
use remote_ex_signaling::hex;
use std::{net::SocketAddr,time::Duration};
const SERVER:[u8;32]=[7;32];
const PASSWORD:&[u8]=b"test-only-unique-password";
#[tokio::test]
async fn accountless_wss_password_route_and_refusal(){
    let _=rustls::crypto::ring::default_provider().install_default();
    let rcgen::CertifiedKey{cert,key_pair}=rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
    let config=RustlsConfig::from_pem(cert.pem().into_bytes(),key_pair.serialize_pem().into_bytes()).await.unwrap();
    let mut roots=rustls::RootCertStore::empty();roots.add(cert.der().clone()).unwrap();
    let listener=std::net::TcpListener::bind("127.0.0.1:0").unwrap();listener.set_nonblocking(true).unwrap();
    let url=format!("wss://localhost:{}/v1/ws",listener.local_addr().unwrap().port());
    let issuer=remote_ex_rendezvous::turn::IceIssuer::new(Some("stun://127.0.0.1:3478".into()),None).unwrap();
    let (app,telemetry)=remote_ex_rendezvous::router_accountless(SERVER,Some(issuer)).unwrap();
    let handle=axum_server::Handle::new();
    let server=axum_server::from_tcp_rustls(listener,config).unwrap().handle(handle.clone());
    let task=tokio::spawn(async move{server.serve(app.into_make_service_with_connect_info::<SocketAddr>()).await.unwrap();});
    tokio::time::timeout(Duration::from_secs(3),handle.listening()).await.unwrap().unwrap();
    let endpoint=||Endpoint::secure(&url,SERVER).unwrap();
    let old=DeviceIdentity::generate();
    assert!(Connection::register_with_roots(endpoint(),&old,roots.clone()).await.is_err());
    for correct in [true,false]{
        let host_id=DeviceIdentity::generate();let controller_id=DeviceIdentity::generate();
        let code=password_access::device_code(&host_id);
        let created=password_access::LocalPassword::create_local(host_id.fingerprint(),PASSWORD).unwrap();
        let saved=created.encode_local(SERVER).unwrap();
        let password=password_access::LocalPassword::decode_local(host_id.fingerprint(),SERVER,&saved).unwrap();
        let mut host=Connection::register_password(endpoint(),&host_id,roots.clone(),false).await.unwrap();
        let mut controller=Connection::register_password(endpoint(),&controller_id,roots.clone(),true).await.unwrap();
        let mut budget=password_access::LocalAttemptBudget::default();
        let (h,c)=tokio::join!(
            password_access::accept_host(&mut host,&host_id,SERVER,2,false,&password,&mut budget,Duration::from_secs(30),||false),
            password_access::connect_controller(&mut controller,&controller_id,SERVER,2,false,&code,if correct{PASSWORD}else{b"wrong-test-password"}),
        );
        if !correct{
            assert!(h.is_err()&&c.is_err());drop(host);drop(controller);continue;
        }
        let mut h=h.unwrap();let mut c=c.unwrap();
        assert_eq!(h.binding.session,c.binding.session);
        assert_eq!(h.binding.host,host_id.public_key());
        let session=hex(&h.binding.session);
        h.cipher.send(&mut host,Signal::Quality{preset:"compat".into()}).await.unwrap();
        assert!(matches!(c.cipher.receive(&mut controller).await.unwrap(),Signal::Quality{preset} if preset=="compat"));
        c.cipher.send(&mut controller,Signal::Quality{preset:"compat".into()}).await.unwrap();
        assert!(matches!(h.cipher.receive(&mut host).await.unwrap(),Signal::Quality{..}));
        let (a,b)=tokio::join!(host.request_ice(&session),controller.request_ice(&session));
        assert!(a.unwrap().stun.is_some()&&b.unwrap().stun.is_some());
        controller.send(Client::Close{session:session.clone()}).await.unwrap();
        assert!(matches!(host.receive(Duration::from_secs(3)).await.unwrap(),Server::Closed{..}));
        assert!(matches!(controller.receive(Duration::from_secs(3)).await.unwrap(),Server::Closed{..}));
        host.close().await.unwrap();controller.close().await.unwrap();
    }
    tokio::time::timeout(Duration::from_secs(5),async{
        while telemetry.snapshot()["registered_connections"]!=0{tokio::time::sleep(Duration::from_millis(50)).await;}
    }).await.unwrap();
    handle.graceful_shutdown(Some(Duration::from_secs(1)));
    tokio::time::timeout(Duration::from_secs(3),task).await.unwrap().unwrap();
}
