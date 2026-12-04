#![forbid(unsafe_code)]
//! M15 offline password authentication candidate. The controlled device is
//! the OPAQUE server, never the rendezvous service. No network/media/input
//! entry points, no exported password verifier, no automatic consent.
//! The caller must separately enforce local policy, rate limits, verified
//! channel binding, cancellation and OS permissions before media starts.
use opaque_ke::{
    CipherSuite, ClientLogin, ClientLoginFinishParameters, ClientRegistration,
    ClientRegistrationFinishParameters, CredentialFinalization, CredentialRequest,
    CredentialResponse, Identifiers, ServerLogin, ServerLoginParameters,
    ServerRegistration, ServerSetup,
};
use remote_ex_security::{fingerprint, route_binding::RouteBinding};
use rand_core::OsRng;
use sha2::{Sha256, Sha512, Digest};
use zeroize::Zeroizing;
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use std::time::{Duration, Instant};

type Result<T> = std::result::Result<T, &'static str>;
const DOMAIN: &[u8] = b"EX Remote/device-password/v1\0";
const CLIENT_ID: &[u8] = b"EX Remote/password-controller/v1";
const CONFIRM: &[u8] = b"EX Remote/password-host-finished/v1";
const MAX_WIRE: usize = 1024;
const ATTEMPTS: usize = 5;
const WINDOW: Duration = Duration::from_secs(60);
struct Suite;
impl CipherSuite for Suite {
    type OprfCs = opaque_ke::Ristretto255;
    type KeyExchange = opaque_ke::TripleDh<opaque_ke::Ristretto255, Sha512>;
    type Ksf = opaque_ke::argon2::Argon2<'static>;
}
fn invalid<T, E>(value: std::result::Result<T, E>) -> Result<T> {
    value.map_err(|_| "Password authentication failed")
}
fn password_valid(password: &[u8]) -> bool {
    (12..=256).contains(&password.len()) &&
        std::str::from_utf8(password).is_ok_and(|s| !s.chars().any(char::is_control))
}
fn wire(bytes: &[u8]) -> Result<()> {
    if bytes.is_empty() || bytes.len() > MAX_WIRE { return Err("Invalid password authentication record"); }
    Ok(())
}
/// The context must be built from the actual connection, never an arbitrary
/// remote-supplied digest. Only the view/control profiles are accepted.
pub struct AuthContext {
    host: [u8; 32],
    digest: [u8; 32],
}
impl AuthContext {
    pub fn new(server: [u8; 32], requested_host: [u8; 32], binding: &RouteBinding, noise_hash: [u8; 32]) -> Result<Self> {
        if server == [0; 32] || noise_hash == [0; 32] ||
            requested_host != fingerprint(&binding.host) ||
            !matches!(binding.profile, 1 | 2 | 22 | 23) ||
            binding.requested != binding.granted {
            return Err("Invalid password route context");
        }
        let route = invalid(binding.context())?;
        let mut digest = Sha256::new();
        digest.update(DOMAIN);
        digest.update(server);
        digest.update(requested_host);
        digest.update(route);
        digest.update(noise_hash);
        Ok(Self { host: requested_host, digest: digest.finalize().into() })
    }
    fn identifiers(&self) -> Identifiers<'_> {
        Identifiers { client: Some(CLIENT_ID), server: Some(&self.host) }
    }
    fn params(&self) -> ServerLoginParameters<'_, '_> {
        ServerLoginParameters { context: Some(&self.digest), identifiers: self.identifiers() }
    }
}
/// Local-only host password record. Constructing a new record rotates
/// the OPAQUE setup as well. Export is only for a trusted local vault;
/// never transmit the record or setup to the signaling service.
pub struct HostPassword {
    host: [u8; 32],
    setup: ServerSetup<Suite>,
    record: ServerRegistration<Suite>,
}
impl HostPassword {
    pub fn create_local(host: [u8; 32], password: &[u8]) -> Result<Self> {
        if host == [0; 32] || !password_valid(password) { return Err("Use a valid host ID and a 12–256 byte password"); }
        let mut rng = OsRng;
        let setup = ServerSetup::<Suite>::new(&mut rng);
        // Both registration participants are local to the controlled device.
        let start = invalid(ClientRegistration::<Suite>::start(&mut rng, password))?;
        let response = invalid(ServerRegistration::<Suite>::start(&setup, start.message, &host))?;
        let finish = invalid(start.state.finish(&mut rng, password, response.message,
            ClientRegistrationFinishParameters { identifiers: Identifiers {
                client: Some(CLIENT_ID), server: Some(&host),
            }, ..Default::default() }))?;
        let record = ServerRegistration::<Suite>::finish(finish.message);
        Ok(Self { host, setup, record })
    }
    /// Local versioned record, bound to this host identity and configured
    /// server. Contains sensitive OPAQUE setup/private material, not the
    /// original password. Store only in the native credential store.
    pub fn encode_local(&self,server:[u8;32])->Result<Zeroizing<Vec<u8>>>{
        if server==[0;32]{return Err("Invalid saved password server");}
        let setup=Zeroizing::new(self.setup.serialize().to_vec());
        let record=Zeroizing::new(self.record.serialize().to_vec());
        if setup.is_empty()||record.is_empty()||setup.len()>1024||record.len()>1024||setup.len()+record.len()+76>2048{return Err("Invalid local password record");}
        let mut out=Zeroizing::new(Vec::new());
        out.extend_from_slice(b"EXRPW1\0");out.extend_from_slice(&self.host);out.extend_from_slice(&server);
        out.extend_from_slice(&(setup.len()as u16).to_be_bytes());out.extend_from_slice(&(record.len()as u16).to_be_bytes());
        out.extend_from_slice(&setup);out.extend_from_slice(&record);Ok(out)
    }
    pub fn decode_local(host:[u8;32],server:[u8;32],bytes:&[u8])->Result<Self>{
        if host==[0;32]||server==[0;32]||!(75..=2048).contains(&bytes.len())||!bytes.starts_with(b"EXRPW1\0")||
            bytes[7..39]!=host||bytes[39..71]!=server{return Err("Saved password identity or server mismatch");}
        let a=u16::from_be_bytes([bytes[71],bytes[72]])as usize;
        let b=u16::from_be_bytes([bytes[73],bytes[74]])as usize;
        if a==0||b==0||a>1024||b>1024||bytes.len()!=75+a+b{return Err("Invalid local password record");}
        let setup=invalid(ServerSetup::<Suite>::deserialize(&bytes[75..75+a]))?;
        let record=invalid(ServerRegistration::<Suite>::deserialize(&bytes[75+a..]))?;
        Ok(Self{host,setup,record})
    }
    pub fn respond(&self, ctx: AuthContext, request: &[u8]) -> Result<(HostPending, Vec<u8>)> {
        if self.host != ctx.host { return Err("Password authentication failed"); }
        wire(request)?;
        let request = invalid(CredentialRequest::<Suite>::deserialize(request))?;
        let result = invalid(ServerLogin::<Suite>::start(&mut OsRng, &self.setup, Some(self.record.clone()),
            request, &self.host, ctx.params()))?;
        let response = result.message.serialize().to_vec();
        Ok((HostPending { state: result.state, ctx }, response))
    }
}
/// Consumed one-shot controller attempt. No secret Debug, serialization or
/// exposed session key. The password is kept only in a zeroizing buffer.
pub struct ControllerPending {
    state: ClientLogin<Suite>,
    password: Zeroizing<Vec<u8>>,
    ctx: AuthContext,
}
impl ControllerPending {
    pub fn start(ctx: AuthContext, password: &[u8]) -> Result<(Self, Vec<u8>)> {
        if !password_valid(password) { return Err("Password authentication failed"); }
        let password = Zeroizing::new(password.to_vec());
        let start = invalid(ClientLogin::<Suite>::start(&mut OsRng, &password))?;
        let request = start.message.serialize().to_vec();
        Ok((Self { state: start.state, password, ctx }, request))
    }
    pub fn finish(self, response: &[u8]) -> Result<(AwaitHostConfirmation, Vec<u8>)> {
        wire(response)?;
        let response = invalid(CredentialResponse::<Suite>::deserialize(response))?;
        let result = invalid(self.state.finish(&mut OsRng, &self.password, response,
            ClientLoginFinishParameters { context: Some(&self.ctx.digest), identifiers: self.ctx.identifiers(), ..Default::default() }))?;
        let material = material(result.session_key.as_slice(), &self.ctx.digest)?;
        Ok((AwaitHostConfirmation { material }, result.message.serialize().to_vec()))
    }
}
pub struct HostPending {
    state: ServerLogin<Suite>,
    ctx: AuthContext,
}
impl HostPending {
    pub fn finish(self, finalization: &[u8]) -> Result<(PasswordProof, [u8; 32])> {
        wire(finalization)?;
        let message = invalid(CredentialFinalization::<Suite>::deserialize(finalization))?;
        let result = invalid(self.state.finish(message, self.ctx.params()))?;
        let material = material(result.session_key.as_slice(), &self.ctx.digest)?;
        let tag = confirmation(&material)?;
        Ok((PasswordProof { material }, tag))
    }
}
struct Material {
    // Independent derived keys. No raw OPAQUE session key is exposed.
    confirm: Zeroizing<[u8; 32]>,
    route: Zeroizing<[u8; 32]>,
    context: [u8; 32],
}
fn material(secret: &[u8], context: &[u8; 32]) -> Result<Material> {
    let kdf = Hkdf::<Sha512>::new(Some(context), secret);
    let mut confirm = Zeroizing::new([0; 32]);
    let mut route = Zeroizing::new([0; 32]);
    invalid(kdf.expand(b"EX Remote/password-host-confirm/v1", confirm.as_mut()))?;
    invalid(kdf.expand(b"EX Remote/password-route-key/v1", route.as_mut()))?;
    Ok(Material { confirm, route, context: *context })
}
fn confirmation(material: &Material) -> Result<[u8; 32]> {
    let mut mac = invalid(Hmac::<Sha256>::new_from_slice(material.confirm.as_ref()))?;
    mac.update(CONFIRM);
    mac.update(&material.context);
    Ok(mac.finalize().into_bytes().into())
}
/// Client must observe the host's successful finalization before it can use
/// the result; no proof is returned merely on receipt of the OPAQUE response.
pub struct AwaitHostConfirmation { material: Material }
impl AwaitHostConfirmation {
    pub fn verify(self, tag: &[u8]) -> Result<PasswordProof> {
        let mut mac = invalid(Hmac::<Sha256>::new_from_slice(self.material.confirm.as_ref()))?;
        mac.update(CONFIRM);
        mac.update(&self.material.context);
        invalid(mac.verify_slice(tag))?;
        Ok(PasswordProof { material: self.material })
    }
}
/// Password proof bound to one route. NOT an OS or media authorization.
/// A future authenticated channel owner must consume this key to bind the
/// successful PAKE to the actual media negotiation, not only check a flag.
pub struct PasswordProof { material: Material }
impl PasswordProof {
    pub fn into_route_key(self, expected: &AuthContext) -> Result<Zeroizing<[u8; 32]>> {
        if expected.digest != self.material.context { return Err("Wrong password route context"); }
        Ok(self.material.route)
    }
}
/// Local host attempt budget, shared across remote identities and reconnects
/// while the password listener is armed. Not a replacement for server abuse
/// controls; caller must retain one budget for the entire enabled lifetime.
#[derive(Default)]
pub struct AttemptBudget { recent: std::collections::VecDeque<Instant> }
impl AttemptBudget {
    pub fn charge(&mut self, now: Instant) -> Result<()> {
        while self.recent.front().is_some_and(|t| now.saturating_duration_since(*t) >= WINDOW) {
            self.recent.pop_front();
        }
        if self.recent.len() >= ATTEMPTS { return Err("Connection attempts temporarily limited"); }
        self.recent.push_back(now);
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use remote_ex_security::{DeviceIdentity, session::{VIEW, INPUT}};
    const PASSWORD: &[u8] = b"fixture-password-unique";
    fn binding() -> RouteBinding {
        RouteBinding { session: [1;16], controller: DeviceIdentity::generate().public_key(),
            host: DeviceIdentity::generate().public_key(), controller_nonce: [2;32], host_nonce: [3;32],
            requested: VIEW|INPUT, granted: VIEW|INPUT, profile:2, relay_only:false }
    }
    fn context(b: &RouteBinding) -> AuthContext {
        AuthContext::new([4;32], fingerprint(&b.host), b, [5;32]).unwrap()
    }
    #[test]
    fn correct_password_and_both_confirmations_yield_same_fresh_key() {
        let b=binding();
        let host=HostPassword::create_local(fingerprint(&b.host),PASSWORD).unwrap();
        let run=||{
            let (client,request)=ControllerPending::start(context(&b),PASSWORD).unwrap();
            let (pending,response)=host.respond(context(&b),&request).unwrap();
            let (waiting,finalization)=client.finish(&response).unwrap();
            let (server,tag)=pending.finish(&finalization).unwrap();
            let client=waiting.verify(&tag).unwrap();
            let a=server.into_route_key(&context(&b)).unwrap();
            let c=client.into_route_key(&context(&b)).unwrap();
            assert_eq!(*a,*c); a
        };
        assert_ne!(*run(),*run());
    }
    #[test]
    fn local_record_restore_is_bound_to_host_and_server(){
        let b=binding();let host=fingerprint(&b.host);let server=[4;32];
        let saved=HostPassword::create_local(host,PASSWORD).unwrap().encode_local(server).unwrap();
        assert!(!saved.windows(PASSWORD.len()).any(|v|v==PASSWORD));
        assert!(HostPassword::decode_local([9;32],server,&saved).is_err());
        assert!(HostPassword::decode_local(host,[9;32],&saved).is_err());
        assert!(HostPassword::decode_local(host,server,&saved[..saved.len()-1]).is_err());
        let restored=HostPassword::decode_local(host,server,&saved).unwrap();
        let (client,req)=ControllerPending::start(context(&b),PASSWORD).unwrap();
        let (pending,resp)=restored.respond(context(&b),&req).unwrap();
        let (waiting,fin)=client.finish(&resp).unwrap();
        let (proof,tag)=pending.finish(&fin).unwrap();
        assert_eq!(*proof.into_route_key(&context(&b)).unwrap(),*waiting.verify(&tag).unwrap().into_route_key(&context(&b)).unwrap());
    }
    #[test]
    fn wrong_password_tampered_context_and_wrong_host_fail() {
        let b=binding();let host=HostPassword::create_local(fingerprint(&b.host),PASSWORD).unwrap();
        let (client,req)=ControllerPending::start(context(&b),b"wrong-password-123").unwrap();
        let (_,resp)=host.respond(context(&b),&req).unwrap();assert!(client.finish(&resp).is_err());
        let (client,req)=ControllerPending::start(context(&b),PASSWORD).unwrap();
        let mut changed=b.clone();changed.relay_only=true;
        let (_,resp)=host.respond(context(&changed),&req).unwrap();assert!(client.finish(&resp).is_err());
        let (client,req)=ControllerPending::start(context(&b),PASSWORD).unwrap();
        let (_,resp)=host.respond(context(&b),&req).unwrap();
        let wrong=AuthContext::new([4;32],[9;32],&b,[5;32]);assert!(wrong.is_err());
        let (waiting,_)=client.finish(&resp).unwrap();assert!(waiting.verify(&[0;32]).is_err());
    }
    #[test]
    fn replayed_finalization_and_password_rotation_are_refused() {
        let b=binding();let host=HostPassword::create_local(fingerprint(&b.host),PASSWORD).unwrap();
        let (c,req)=ControllerPending::start(context(&b),PASSWORD).unwrap();
        let (pending,resp)=host.respond(context(&b),&req).unwrap();
        let (_,fin)=c.finish(&resp).unwrap();
        let (other,_)=host.respond(context(&b),&req).unwrap();
        assert!(other.finish(&fin).is_err());assert!(pending.finish(&fin).is_ok());
        let changed=HostPassword::create_local(fingerprint(&b.host),b"fixture-rotated-password").unwrap();
        let (c,req)=ControllerPending::start(context(&b),PASSWORD).unwrap();
        let (_,resp)=changed.respond(context(&b),&req).unwrap();assert!(c.finish(&resp).is_err());
    }
    #[test]
    fn invalid_scope_and_bounded_local_attempts() {
        let mut b=binding();b.profile=27;b.granted=VIEW;b.requested=VIEW;
        assert!(AuthContext::new([4;32],fingerprint(&b.host),&b,[5;32]).is_err());
        assert!(HostPassword::create_local([1;32],b"123").is_err());
        let mut budget=AttemptBudget::default();let now=Instant::now();
        for _ in 0..5 { assert!(budget.charge(now).is_ok()); }
        assert!(budget.charge(now+Duration::from_secs(59)).is_err());
        assert!(budget.charge(now+WINDOW).is_ok());
    }
}
