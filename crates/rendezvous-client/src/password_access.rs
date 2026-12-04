//! Native accountless password route owner. These functions are called
//! only after explicit local host arming/controller review. The returned
//! route is password authenticated, not DTLS verified or OS-authorized.
use crate::{Connection,Result,secure_route::RouteCipher};
use remote_ex_password_auth::{AttemptBudget,HostPassword};
use remote_ex_rendezvous_protocol::{Client,Server};
use remote_ex_security::{DeviceIdentity,Role,fingerprint,valid_public_key,pairing::{ApprovedPairing,OutgoingPairing,PendingPairing},route_binding::RouteBinding};
use remote_ex_signaling::{decode_hex,hex};
use std::time::{Duration,Instant};

pub use remote_ex_password_auth::{HostPassword as LocalPassword,AttemptBudget as LocalAttemptBudget};
pub struct AuthenticatedPasswordRoute{
    pub binding:RouteBinding,
    pub cipher:RouteCipher,
    pub approved:ApprovedPairing,
}
pub fn device_code(id:&DeviceIdentity)->String{hex(&id.fingerprint())[..20].to_owned()}
pub fn normalize_code(code:&str)->Result<String>{
    let canonical=code.trim().replace([' ','-'],"").to_ascii_lowercase();
    if !remote_ex_rendezvous_protocol::device_code_valid(&canonical){return Err("Use the complete 20-character device code".into());}Ok(canonical)
}
fn scope(profile:u8)->Result<u8>{
    if !matches!(profile,1|2|22|23){return Err("Password mode is limited to desktop view/control".into());}
    Ok(remote_ex_security::profiles::get(profile).ok_or("Unknown password profile")?.grant)
}
pub async fn accept_host(conn:&mut Connection,id:&DeviceIdentity,server:[u8;32],profile:u8,relay_only:bool,password:&HostPassword,budget:&mut AttemptBudget,wait:Duration,canceled:impl Fn()->bool)->Result<AuthenticatedPasswordRoute>{
    let grant=scope(profile)?;
    if canceled(){return Err("Password access disabled".into());}
    let event=conn.wait_armed_incoming(wait,&canceled).await?;
    let Server::Incoming{session,controller,controller_key,requested,controller_nonce}=event else{return Err("Expected password connection request".into());};
    let peer=decode_hex::<32>(&controller_key).map_err(|_|"Invalid controller identity")?;
    if peer==id.public_key()||!valid_public_key(&peer)||hex(&fingerprint(&peer))!=controller||requested!=grant||budget.charge(Instant::now()).is_err(){
        conn.send(Client::Decision{session,grant:None,host_nonce:None}).await?;
        return Err("Password connection not available".into());
    }
    let sid=decode_hex::<16>(&session).map_err(|_|"Invalid route ID")?;
    let pending=PendingPairing::new(Role::Host,sid,id,peer,grant).map_err(|_|"Invalid password pairing")?;
    let hn=pending.nonce();
    let cn=decode_hex::<32>(&controller_nonce).map_err(|_|"Invalid controller nonce")?;
    let binding=RouteBinding{session:sid,controller:peer,host:id.public_key(),controller_nonce:cn,host_nonce:hn,requested:grant,granted:grant,profile,relay_only};
    // This is a provisional signaling grant, not local media authority.
    conn.send(Client::Decision{session:session.clone(),grant:Some(grant),host_nonce:Some(hex(&hn))}).await?;
    let cipher=RouteCipher::establish_password_host(conn,&binding,id,server,password).await?;
    if canceled(){return Err("Password access disabled".into());}
    let approved=pending.approve_local(grant).map_err(|_|"Password pairing expired")?;
    Ok(AuthenticatedPasswordRoute{binding,cipher,approved})
}
pub async fn connect_controller(conn:&mut Connection,id:&DeviceIdentity,server:[u8;32],profile:u8,relay_only:bool,code:&str,password:&[u8])->Result<AuthenticatedPasswordRoute>{
    let grant=scope(profile)?;
    let code=normalize_code(code)?;
    let peer=conn.resolve_password_device(&code).await?;
    let target=hex(&fingerprint(&peer));
    let request=OutgoingPairing::new(id,peer,grant).map_err(|_|"Invalid password pairing")?;
    let cn=request.nonce();
    conn.send(Client::Request{target:target.clone(),requested:grant,controller_nonce:hex(&cn)}).await?;
    let Server::Requested{session,target:returned}=conn.receive(Duration::from_secs(10)).await? else{return Err("Password connection unavailable".into());};
    if returned!=target{return Err("Target substitution refused".into());}
    let sid=decode_hex::<16>(&session).map_err(|_|"Invalid route ID")?;
    let pending=request.bind_session(sid).map_err(|_|"Password pairing expired")?;
    let Server::Decision{session:decision,grant:Some(granted),host_key,host_nonce:Some(nonce)}=conn.receive(Duration::from_secs(25)).await? else{return Err("Password connection refused".into());};
    if decision!=session||granted!=grant||decode_hex::<32>(&host_key).ok()!=Some(peer){return Err("Mismatched password host or scope".into());}
    let binding=RouteBinding{session:sid,controller:id.public_key(),host:peer,controller_nonce:cn,host_nonce:decode_hex::<32>(&nonce).map_err(|_|"Invalid host nonce")?,requested:grant,granted,profile,relay_only};
    let cipher=RouteCipher::establish_password_controller(conn,&binding,id,server,password).await?;
    let approved=pending.approve_local(grant).map_err(|_|"Password pairing expired")?;
    Ok(AuthenticatedPasswordRoute{binding,cipher,approved})
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn code_is_stable_and_exact(){
        let id=DeviceIdentity::generate();let code=device_code(&id);
        assert_eq!(code.len(),20);assert_eq!(normalize_code(&format!("{}-{}",&code[..8],&code[8..])).unwrap(),code);
        assert!(normalize_code("123456789").is_err());assert!(normalize_code(&hex(&id.fingerprint())).is_err());
    }
}
