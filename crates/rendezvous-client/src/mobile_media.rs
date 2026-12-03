//! Native mobile receive-only media negotiation. Owns signed SDP and encrypted
//! ICE before handing exact reviewed descriptions to the trusted media owner.
//! The Android owner must verify actual DTLS certificates and capture readiness.
use crate::{Connection,Result,mobile_controller::AuthenticatedControllerRoute,secure_route::RouteCipher};
use remote_ex_rendezvous_protocol::{Client,Signal,IceConfig,IceItem,ice_url};
use remote_ex_security::{DeviceIdentity,pairing::ApprovedPairing,route_binding::RouteBinding,session::VIEW};
use remote_ex_signaling::{decode_hex,hex};
use std::time::{Duration,SystemTime,UNIX_EPOCH};
use serde::{Serialize,Deserialize};

#[derive(Clone,Debug,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IceReview{pub stun:Option<String>,pub turn:Option<String>,pub relay_only:bool}
impl IceReview{
    pub fn validate(&self)->Result<()>{
        if let Some(s)=&self.stun{ice_url(s,&["stun"]).map_err(str::to_owned)?;}
        if let Some(t)=&self.turn{ice_url(t,&["turn","turns"]).map_err(str::to_owned)?;}
        if self.relay_only&&self.turn.is_none(){return Err("Forced relay requires reviewed TURN".into());}
        Ok(())
    }
    fn accepts(&self,cfg:&IceConfig)->Result<()>{
        self.validate()?;cfg.validate().map_err(str::to_owned)?;
        if cfg.stun.as_ref().is_some_and(|s|self.stun.as_ref()!=Some(s)){
            return Err("Unreviewed STUN server".into());
        }
        if let Some(turn)=&cfg.turn{
            let now=SystemTime::now().duration_since(UNIX_EPOCH).map_err(|_|"Invalid clock")?.as_secs();
            if self.turn.as_ref()!=Some(&turn.url)||turn.expires_at<=now+10||turn.expires_at>now+600{
                return Err("Unreviewed or expired TURN configuration".into());
            }
        }else if self.relay_only{return Err("Reviewed relay unavailable".into());}
        Ok(())
    }
}
fn fingerprint(sdp:&str,answer:bool)->Result<String>{
    if sdp.len()>remote_ex_security::profiles::MAX_SEALED_CLEAR||sdp.contains('\0')||!(sdp.starts_with("v=0\r\n")||sdp.starts_with("v=0\n"))||sdp.lines().any(|l|l.starts_with("a=candidate:")||l=="a=end-of-candidates"){return Err("Invalid SDP version, size or premature ICE".into());}
    let lines:Vec<_>=sdp.lines().collect();
    let media:Vec<_>=lines.iter().enumerate().filter_map(|(i,l)|l.starts_with("m=").then_some(i)).collect();
    if media.len()!=2||!lines[media[0]].starts_with("m=video ")||!lines[media[1]].starts_with("m=application "){
        return Err("Expected exact VP8 video and data-only SDP".into());
    }
    let session=&lines[..media[0]];
    let video=&lines[media[0]..media[1]];
    let data=&lines[media[1]..];
    let port=|line:&str|line.split_ascii_whitespace().nth(1).and_then(|p|p.parse::<u16>().ok());
    let video_port=port(video[0]).filter(|p|*p!=0).ok_or("Inactive or invalid video port")?;
    let data_port=port(data[0]).ok_or("Invalid data-channel port")?;
    if !video.iter().any(|l|l.eq_ignore_ascii_case("a=rtpmap:96 VP8/90000"))
        ||session.contains(&"a=bundle-only")||video.contains(&"a=bundle-only"){
        return Err("Expected exact VP8 video and data-only SDP".into());
    }
    // GStreamer's max-bundle initial offer uses a zero port for the SCTP
    // m-line with a=bundle-only. RFC 9143 section 7.2 distinguishes this
    // from a rejected m-line. Accept only that exact two-media group,
    // with the nonzero video m-line as the transport tag. Answers must
    // accept both media; neither an unbundled zero port nor zero video
    // is valid. All original SDP bytes are still signed unchanged.
    let marker_count=data.iter().filter(|l|**l=="a=bundle-only").count();
    if data_port==0 {
        if answer||marker_count!=1{return Err("Rejected or unbundled data channel".into());}
        fn mid(section:&[&str])->Option<String>{
            let mut tags=section.iter().filter_map(|l|l.strip_prefix("a=mid:"));
            let tag=tags.next()?;
            if tags.next().is_some()||tag.is_empty()||tag.len()>64||!tag.bytes().all(|c|c.is_ascii_graphic()){
                return None;
            }
            Some(tag.to_owned())
        }
        let v=mid(video).ok_or("Invalid BUNDLE video mid")?;
        let d=mid(data).ok_or("Invalid BUNDLE data mid")?;
        let groups:Vec<_>=lines.iter().filter(|l|l.starts_with("a=group:BUNDLE")).collect();
        let expected=format!("a=group:BUNDLE {v} {d}");
        if v==d||groups.len()!=1||!session.contains(&expected.as_str())
            ||data[0]!="m=application 0 UDP/DTLS/SCTP webrtc-datachannel"||video_port==0{
            return Err("Data channel is not in the exact video BUNDLE group".into());
        }
    }else if marker_count!=0{
        return Err("Unexpected nonzero bundle-only data channel".into());
    }
    if answer&&(!sdp.lines().any(|l|l=="a=recvonly")||sdp.lines().any(|l|matches!(l,"a=sendrecv"|"a=sendonly"))){
        return Err("Controller SDP must be receive-only".into());
    }
    let mut result=None;let mut count=0;
    for line in sdp.lines().filter_map(|l|l.strip_prefix("a=fingerprint:")){
        count+=1;
        let (alg,value)=line.split_once(' ').ok_or("Invalid SDP fingerprint")?;
        let pairs:Vec<_>=value.split(':').collect();
        if count>8||!alg.eq_ignore_ascii_case("sha-256")||pairs.len()!=32||pairs.iter().any(|p|p.len()!=2||!p.bytes().all(|b|b.is_ascii_hexdigit())){
            return Err("Invalid SHA-256 SDP fingerprint".into());
        }
        let f=pairs.concat().to_ascii_lowercase();
        if result.as_ref().is_some_and(|old|old!=&f){return Err("Conflicting SDP fingerprints".into());}
        result=Some(f);
    }
    result.ok_or_else(||"Missing SDP fingerprint".into())
}
/// Validate the exact proposed host SDP without exposing any certificate or
/// candidate data. Used by the native controller and real GStreamer CI.
pub fn validate_host_offer(sdp:&str)->Result<()>{fingerprint(sdp,false).map(|_|())}
fn checked_ice(items:&[IceItem],relay:bool)->Result<()>{
    Signal::IceBatch{items:items.to_vec()}.validate().map_err(str::to_owned)?;
    for item in items{
        if item.mline>1{return Err("Unexpected media line".into());}
        if !item.candidate.is_empty(){
            let p:Vec<_>=item.candidate.split_ascii_whitespace().collect();
            if !item.candidate.starts_with("candidate:")||p.len()<8||p[6]!="typ"||!matches!(p[7],"host"|"srflx"|"prflx"|"relay")||relay&&p[7]!="relay"{
                return Err("Invalid or unapproved ICE candidate".into());
            }
        }
    }
    Ok(())
}
#[derive(Serialize,Debug,Clone,PartialEq,Eq)]
pub struct Geometry{pub x:u32,pub y:u32,pub width:u32,pub height:u32,pub count:u8}
pub struct OfferState{conn:Connection,cipher:RouteCipher,approved:ApprovedPairing,binding:RouteBinding,offer:String,remote_fp:String}
pub struct SignedState{conn:Connection,cipher:RouteCipher,binding:RouteBinding,local_fp:String,remote_fp:String}
pub struct TransportState{conn:Connection,cipher:RouteCipher,binding:RouteBinding,local_fp:String,remote_fp:String}
pub struct LiveRoute{conn:Connection,binding:RouteBinding}
impl OfferState{
    pub async fn open(route:AuthenticatedControllerRoute,review:&IceReview)->Result<(Self,IceConfig)>{
        let (mut conn,mut cipher,approved,binding)=route.into_media_parts();
        if !matches!(binding.profile,1|2)||binding.relay_only!=review.relay_only{return Err("Unsupported native media profile".into());}
        cipher.send(&mut conn,Signal::Quality{preset:"compat".into()}).await?;
        match cipher.receive(&mut conn).await?{Signal::Quality{preset} if preset=="compat"=>{},_=>return Err("Host quality differs".into())}
        let cfg=conn.request_ice(&hex(&binding.session)).await?;
        review.accepts(&cfg)?;
        let Signal::Offer{sdp:offer}=cipher.receive(&mut conn).await? else{return Err("Expected approved host offer".into());};
        let remote_fp=fingerprint(&offer,false)?;
        Ok((Self{conn,cipher,approved,binding,offer,remote_fp},cfg))
    }
    pub fn offer(&self)->&str{&self.offer}
    pub fn session(&self)->String{hex(&self.binding.session)}
    pub async fn sign_answer(mut self,id:&DeviceIdentity,answer:String)->Result<SignedState>{
        let local_fp=fingerprint(&answer,true)?;
        if local_fp==self.remote_fp{return Err("DTLS identity collision".into());}
        let signed=self.approved.sign(id,self.binding.host_nonce,self.offer.as_bytes(),answer.as_bytes()).map_err(|_|"Invalid local SDP proof")?;
        self.cipher.send(&mut self.conn,Signal::Answer{sdp:answer.clone()}).await?;
        let Signal::Proof{signature}=self.cipher.receive(&mut self.conn).await? else{return Err("Missing host SDP proof".into());};
        let local=signed.signature();
        signed.finish(&decode_hex::<64>(&signature).map_err(|_|"Invalid host signature")?,self.offer.as_bytes(),answer.as_bytes()).map_err(|_|"Host SDP signature mismatch")?;
        self.cipher.send(&mut self.conn,Signal::Proof{signature:hex(&local)}).await?;
        Ok(SignedState{conn:self.conn,cipher:self.cipher,binding:self.binding,local_fp,remote_fp:self.remote_fp})
    }
}
impl SignedState{
    pub fn fingerprints(&self)->(&str,&str){(&self.local_fp,&self.remote_fp)}
    pub async fn exchange(mut self,items:Vec<IceItem>)->Result<(TransportState,Vec<IceItem>)>{
        checked_ice(&items,self.binding.relay_only)?;
        self.cipher.send(&mut self.conn,Signal::IceBatch{items}).await?;
        let Signal::IceBatch{items}=self.cipher.receive(&mut self.conn).await? else{return Err("Missing host ICE batch".into());};
        checked_ice(&items,self.binding.relay_only)?;
        Ok((TransportState{conn:self.conn,cipher:self.cipher,binding:self.binding,local_fp:self.local_fp,remote_fp:self.remote_fp},items))
    }
}
impl TransportState{
    /// Caller is the trusted native media owner and reports observed connected
    /// certificate stats, never unverified SDP text in place of those stats.
    pub async fn ready(mut self,local:&str,remote:&str,relay_both:bool)->Result<(LiveRoute,Geometry)>{
        if local!=self.local_fp||remote!=self.remote_fp||self.binding.relay_only&&!relay_both{return Err("Connected DTLS or relay mismatch".into());}
        let Signal::Geometry{x,y,width,height}=self.cipher.receive_limit(&mut self.conn,Duration::from_secs(45)).await? else{return Err("Missing approved geometry".into());};
        if x.checked_add(width).is_none_or(|n|n>960)||y.checked_add(height).is_none_or(|n|n>540){return Err("Geometry exceeds compat canvas".into());}
        let count=if self.binding.granted==VIEW{
            match self.cipher.receive(&mut self.conn).await?{Signal::ViewLayout{count} if (1..=4).contains(&count)=>count,_=>return Err("Missing approved display layout".into())}
        }else{1};
        Ok((LiveRoute{conn:self.conn,binding:self.binding},Geometry{x,y,width,height,count}))
    }
}
impl LiveRoute{
    pub async fn tick(&mut self)->Result<()>{self.conn.route_tick().await}
    pub async fn close(mut self)->Result<()>{
        let session=hex(&self.binding.session);
        self.conn.send(Client::Close{session:session.clone()}).await?;
        self.conn.finish_route(&session).await?;
        self.conn.close().await
    }
}
#[cfg(test)]mod tests{
    use super::*;
    fn sdp(fp:&str,direction:&str)->String{format!("v=0\r\nm=video 9 UDP/TLS/RTP/SAVPF 96\r\na=rtpmap:96 VP8/90000\r\na={direction}\r\na=fingerprint:sha-256 {fp}\r\nm=application 9 UDP/DTLS/SCTP webrtc-datachannel\r\n")}
    #[test]fn gst_max_bundle_offer_has_active_data_channel(){
        let fp=(0..32).map(|_|"AB").collect::<Vec<_>>().join(":");
        let offer=format!("v=0\r\na=group:BUNDLE video0 application1\r\nm=video 9 UDP/TLS/RTP/SAVPF 96\r\na=rtpmap:96 VP8/90000\r\na=sendonly\r\na=mid:video0\r\na=fingerprint:sha-256 {fp}\r\nm=application 0 UDP/DTLS/SCTP webrtc-datachannel\r\na=bundle-only\r\na=mid:application1\r\na=sctp-port:5000\r\na=fingerprint:sha-256 {fp}\r\n");
        assert_eq!(fingerprint(&offer,false).unwrap(),"ab".repeat(32));
        assert!(validate_host_offer(&offer).is_ok());
        for bad in [
            offer.replace("a=bundle-only\r\n",""),
            offer.replace("a=group:BUNDLE video0 application1\r\n",""),
            offer.replace("a=group:BUNDLE video0 application1","a=group:BUNDLE application1 video0"),
            offer.replace("a=mid:application1","a=mid:video0"),
            offer.replace("a=mid:application1","a=mid:application1\r\na=mid:extra"),
            offer.replace("m=video 9","m=video 0"),
            offer.replace("m=application 0","m=application 9"),
            offer.replace("UDP/DTLS/SCTP webrtc-datachannel","UDP/DTLS/SCTP other"),
            offer.replace("a=bundle-only\r\n","").replace("a=mid:video0","a=mid:video0\r\na=bundle-only"),
            offer.replace("a=group:BUNDLE video0 application1","a=group:BUNDLE video0 application1\r\na=group:BUNDLE video0 application1"),
        ]{assert!(validate_host_offer(&bad).is_err());}
        let answer=offer.replace("a=sendonly","a=recvonly");
        assert!(fingerprint(&answer,true).is_err());
        assert!(fingerprint(&answer.replace("m=application 0","m=application 9").replace("a=bundle-only\r\n",""),true).is_ok());
    }
    #[test]fn exact_sdp_and_ice_boundaries(){
        let f=(0..32).map(|_|"AB").collect::<Vec<_>>().join(":");
        let good=sdp(&f,"recvonly");
        assert_eq!(fingerprint(&good,true).unwrap(),"ab".repeat(32));
        assert!(fingerprint(&sdp(&f,"sendrecv"),true).is_err());
        assert!(fingerprint(&good.replace("m=application","m=audio"),true).is_err());
        assert!(fingerprint(&good.replace("sha-256","sha-1"),true).is_err());
        assert!(fingerprint(&(good+"a=fingerprint:sha-256 "+&f.replace("AB","CD")+"\r\n"),true).is_err());
        let c=IceItem{mline:0,candidate:"candidate:1 1 UDP 123 127.0.0.1 5000 typ host".into()};
        assert!(checked_ice(&[c.clone()],false).is_ok());assert!(checked_ice(&[c],true).is_err());
        assert!(checked_ice(&[],false).is_err());
        assert!(IceReview{stun:None,turn:None,relay_only:true}.validate().is_err());
    }
}
