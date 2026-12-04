//! Native outgoing controller setup for Android compatibility work.
//! No browser engine, JNI, device credential storage, media or input here.
//! A trusted native UI must independently review server/peer pins and scope.
//! The returned route is authenticated, NOT a verified DTLS/media session.
use crate::{tls_roots,secure_route::RouteCipher,Connection,Endpoint,Result};
use remote_ex_rendezvous_protocol::{Client,Server};
use remote_ex_security::{DeviceIdentity,Fingerprint,PublicKey,Role,fingerprint,valid_public_key,
    pairing::{OutgoingPairing,ApprovedPairing},route_binding::RouteBinding,session::{VIEW,INPUT}};
use remote_ex_signaling::{decode_hex,hex};
use std::time::{Duration,Instant};

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum MobileProfile{View,Control,ExtendedView,ExtendedControl}
impl MobileProfile{
    pub fn code(self)->u8{match self{Self::View=>1,Self::Control=>2,Self::ExtendedView=>22,Self::ExtendedControl=>23}}
    pub fn grant(self)->u8{match self{Self::View|Self::ExtendedView=>VIEW,Self::Control|Self::ExtendedControl=>VIEW|INPUT}}
}
/// Consumed by one attempt. No clone, retry, implicit reconnect or host role.
pub struct ReviewedController{
    endpoint:Endpoint,local:PublicKey,host:PublicKey,profile:MobileProfile,
    relay_only:bool,request:OutgoingPairing,reviewed:Instant,
}
impl ReviewedController{
    pub fn new(url:&str,server:Fingerprint,identity:&DeviceIdentity,host:PublicKey,
        profile:MobileProfile,relay_only:bool,confirmed:bool)->Result<Self>{
        if !confirmed{return Err("Explicit native controller review required".into());}
        if url.len()>512||!valid_public_key(&host)||host==identity.public_key(){
            return Err("Invalid reviewed controller endpoint or host".into());
        }
        let endpoint=Endpoint::secure(url,server)?;
        if endpoint.url.as_str()!=url{return Err("Use exact canonical WSS endpoint".into());}
        let request=OutgoingPairing::new(identity,host,profile.grant()).map_err(|_|"Invalid outgoing pairing")?;
        Ok(Self{endpoint,local:identity.public_key(),host,profile,relay_only,request,reviewed:Instant::now()})
    }
    pub async fn connect(self,identity:&DeviceIdentity)->Result<AuthenticatedControllerRoute>{
        self.connect_with_roots(identity,tls_roots::public()).await
    }
    /// The native owner can use independently selected certificate-only roots.
    /// This never disables normal chain/hostname verification or the server pin.
    pub async fn connect_with_roots(self,identity:&DeviceIdentity,roots:rustls::RootCertStore)->Result<AuthenticatedControllerRoute>{
        if identity.public_key()!=self.local||self.reviewed.elapsed()>=Duration::from_secs(120){
            return Err("Controller identity or review changed; review again".into());
        }
        let limit=Duration::from_secs(100).min(Duration::from_secs(120).saturating_sub(self.reviewed.elapsed()));
        tokio::time::timeout(limit,self.establish(identity,roots)).await.map_err(|_|"Native controller authentication timed out".to_owned())?
    }
    async fn establish(self,identity:&DeviceIdentity,roots:rustls::RootCertStore)->Result<AuthenticatedControllerRoute>{
        let mut conn=Connection::register_controller_with_roots(self.endpoint,identity,roots).await?;
        let grant=self.profile.grant();let target=hex(&fingerprint(&self.host));let cn=self.request.nonce();
        conn.send(Client::Request{target:target.clone(),requested:grant,controller_nonce:hex(&cn)}).await?;
        let Server::Requested{session,target:returned}=conn.receive(Duration::from_secs(10)).await? else{return Err("Native controller request refused".into());};
        if returned!=target{return Err("Target substitution refused".into());}
        let sid=decode_hex::<16>(&session).map_err(|_|"Invalid assigned route")?;
        let pending=self.request.bind_session(sid).map_err(|_|"Outgoing review expired or invalid")?;
        let Server::Decision{session:decision,grant:Some(granted),host_key,host_nonce:Some(nonce)}=conn.receive(Duration::from_secs(25)).await?
            else{return Err("Host declined exact controller request".into());};
        if decision!=session||granted!=grant||decode_hex::<32>(&host_key).ok()!=Some(self.host){
            return Err("Host identity or exact grant differs from review".into());
        }
        let approved=pending.approve_local(granted).map_err(|_|"Local review no longer valid")?;
        let binding=RouteBinding{session:sid,controller:self.local,host:self.host,controller_nonce:cn,
            host_nonce:decode_hex::<32>(&nonce).map_err(|_|"Invalid host nonce")?,requested:grant,
            granted,profile:self.profile.code(),relay_only:self.relay_only};
        let cipher=RouteCipher::establish(&mut conn,&binding,identity,Role::Controller).await?;
        Ok(AuthenticatedControllerRoute{conn,cipher,approved,binding})
    }
}
/// Separate one-shot password review. The native owner provides only the
/// selected code/password and exact local scope; no peer pin is silently
/// trusted. A successful password-authenticated route is required.
pub struct ReviewedPasswordController{
    endpoint:Endpoint,server:Fingerprint,local:PublicKey,code:String,
    password:zeroize::Zeroizing<String>,profile:MobileProfile,relay_only:bool,reviewed:Instant,
}
impl ReviewedPasswordController{
    pub fn new(url:&str,server:Fingerprint,identity:&DeviceIdentity,code:&str,password:zeroize::Zeroizing<String>,profile:MobileProfile,relay_only:bool,confirmed:bool)->Result<Self>{
        if !confirmed||url.len()>512||!(12..=256).contains(&password.len())||password.chars().any(char::is_control)||!matches!(profile,MobileProfile::View|MobileProfile::Control){
            return Err("Invalid native password review".into());
        }
        let endpoint=Endpoint::secure(url,server)?;
        if endpoint.url.as_str()!=url{return Err("Use exact canonical WSS endpoint".into());}
        let code=crate::password_access::normalize_code(code)?;
        if code==crate::password_access::device_code(identity){return Err("Cannot connect to the local device".into());}
        Ok(Self{endpoint,server,local:identity.public_key(),code,password,profile,relay_only,reviewed:Instant::now()})
    }
    pub async fn connect_with_roots(self,identity:&DeviceIdentity,roots:rustls::RootCertStore)->Result<AuthenticatedControllerRoute>{
        if identity.public_key()!=self.local||self.reviewed.elapsed()>=Duration::from_secs(120){return Err("Controller identity or review changed; review again".into());}
        let limit=Duration::from_secs(100).min(Duration::from_secs(120).saturating_sub(self.reviewed.elapsed()));
        tokio::time::timeout(limit,async{
            let mut conn=Connection::register_password(self.endpoint,identity,roots,true).await?;
            let route=crate::password_access::connect_controller(&mut conn,identity,self.server,self.profile.code(),self.relay_only,&self.code,self.password.as_bytes()).await?;
            Ok(AuthenticatedControllerRoute{conn,cipher:route.cipher,approved:route.approved,binding:route.binding})
        }).await.map_err(|_|"Native controller authentication timed out".to_owned())?
    }
}
/// Carries one mutually authenticated route to the future native media owner.
/// No screen/input permission is derived merely from this type.
pub struct AuthenticatedControllerRoute{
    conn:Connection,cipher:RouteCipher,approved:ApprovedPairing,binding:RouteBinding,
}
impl AuthenticatedControllerRoute{
    pub fn binding(&self)->&RouteBinding{&self.binding}
    pub async fn close(mut self)->Result<()>{
        let session=hex(&self.binding.session);
        self.conn.send(Client::Close{session:session.clone()}).await?;
        self.conn.finish_route(&session).await?;
        self.conn.close().await
    }
    /// Trusted Rust media owner only. Next steps must separately enforce
    /// signed exact SDP, DTLS identity, ICE policy, local foreground/consent,
    /// session lifetime and input gates; no generic JNI/WebView exposure.
    pub fn into_media_parts(self)->(Connection,RouteCipher,ApprovedPairing,RouteBinding){
        (self.conn,self.cipher,self.approved,self.binding)
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[tokio::test]
    async fn unreviewed_or_changed_identity_cannot_start(){
        let id=DeviceIdentity::generate();let host=DeviceIdentity::generate();let other=DeviceIdentity::generate();
        let url="wss://example.invalid/v1/ws";
        let prepare=|url,pin,peer,confirmed|ReviewedController::new(url,pin,&id,peer,MobileProfile::View,false,confirmed);
        assert!(prepare(url,[1;32],host.public_key(),false).is_err());
        assert!(prepare(url,[0;32],host.public_key(),true).is_err());
        assert!(prepare(url,[1;32],[0;32],true).is_err());
        assert!(prepare(url,[1;32],id.public_key(),true).is_err());
        assert!(prepare("ws://127.0.0.1/v1/ws",[1;32],host.public_key(),true).is_err());
        assert!(prepare("wss://EXAMPLE.invalid/v1/ws",[1;32],host.public_key(),true).is_err());
        assert!(prepare(url,[1;32],host.public_key(),true).unwrap().connect(&other).await.is_err());
    }
}
