//! Product-pinned official node trust. Not a general CA installer.
//! No background registration, trust-on-first-use, or TLS bypass.
use crate::{Endpoint,Result,tls_roots};
use remote_ex_security::Fingerprint;
use remote_ex_signaling::{decode_hex,hex};
use sha2::{Digest,Sha256};
use serde::Deserialize;
use std::sync::OnceLock;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Service{
    schema:u8,name:String,url:String,server_id:String,stun:String,turn:String,
    admission:String,ca_sha256:String,
}
const CA:&[u8]=include_bytes!("../official-service-ca.pem");
static PROFILE:OnceLock<Result<Service>>=OnceLock::new();
fn service()->Result<&'static Service>{
    PROFILE.get_or_init(||{
        let s:Service=serde_json::from_str(include_str!("../official-service.json"))
            .map_err(|_|"Invalid built-in official server profile")?;
        if s.schema!=1||s.name.is_empty()||s.admission!="accountless-password"||s.ca_sha256.len()!=64{
            return Err("Invalid built-in official server profile".into());
        }
        Endpoint::secure(&s.url,decode_hex::<32>(&s.server_id).map_err(|_|"Invalid official server ID")?)?;
        remote_ex_rendezvous_protocol::ice_url(&s.stun,&["stun"]).map_err(|_|"Invalid official STUN")?;
        remote_ex_rendezvous_protocol::ice_url(&s.turn,&["turn","turns"]).map_err(|_|"Invalid official TURN")?;
        Ok(s)
    }).as_ref().map_err(Clone::clone)
}
/// Match both the canonical WSS URL and the independently pinned application
/// ID. Do not share this CA with a different endpoint or custom profile.
pub fn matches(url:&str,pin:Fingerprint)->Result<bool>{
    let s=service()?;Ok(s.url==url&&s.server_id==hex(&pin))
}
pub fn password_roots(url:&str,pin:Fingerprint,custom:Option<rustls::RootCertStore>)->Result<rustls::RootCertStore>{
    if let Some(roots)=custom{return Ok(roots);}
    if !matches(url,pin)?{return Ok(tls_roots::public());}
    let mut reader=std::io::BufReader::new(CA);
    let mut certs=rustls_pemfile::certs(&mut reader);
    let cert=certs.next().ok_or("Missing official CA")?.map_err(|_|"Invalid official CA")?;
    if certs.next().is_some()||hex(&Sha256::digest(cert.as_ref()))!=service()?.ca_sha256{
        return Err("Official CA fingerprint mismatch".into());
    }
    tls_roots::from_pem(CA)
}
pub fn check_ice(url:&str,pin:Fingerprint,ice:&remote_ex_rendezvous_protocol::IceConfig)->Result<()>{
    if !matches(url,pin)?{return Ok(());}
    check_official_ice(ice)
}
pub(crate) fn check_official_ice(ice:&remote_ex_rendezvous_protocol::IceConfig)->Result<()>{
    let s=service()?;
    if ice.stun.as_deref()!=Some(s.stun.as_str())||ice.turn.as_ref().is_none_or(|t|t.url!=s.turn){
        return Err("Official node returned unexpected ICE configuration".into());
    }
    Ok(())
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn trust_is_scoped_and_fingerprint_checked(){
        let s=service().unwrap();let pin=decode_hex::<32>(&s.server_id).unwrap();
        assert!(matches(&s.url,pin).unwrap());
        assert_eq!(password_roots(&s.url,pin,None).unwrap().len(),1);
        assert_eq!(password_roots(&s.url,[1;32],None).unwrap().len(),tls_roots::public().len());
        assert_eq!(password_roots("wss://other.invalid:47822/v1/ws",pin,None).unwrap().len(),tls_roots::public().len());
        assert_eq!(password_roots(&s.url,pin,Some(rustls::RootCertStore::empty())).unwrap().len(),0);
        assert!(check_ice(&s.url,pin,&remote_ex_rendezvous_protocol::IceConfig::default()).is_err());
    }
}
