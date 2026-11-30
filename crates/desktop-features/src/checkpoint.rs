//! Explicit local checkpoint format. No authorization is stored. Both peer
//! keys and the complete source offer must match a newly approved session.
use crate::exchange::{Kind,Offer,MAX_FILE};
use serde::{Deserialize,Serialize};
use sha2::{Digest,Sha256};
use std::io::{Read,Write};
const MAGIC:&[u8;8]=b"REXPART1";
const MAX_HEADER:usize=4096;

#[derive(Debug,Clone,Copy,PartialEq,Eq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scope{pub sender:[u8;32],pub receiver:[u8;32]}
impl Scope{
    fn validate(self)->Result<(),String>{
        if self.sender==[0;32]||self.receiver==[0;32]||self.sender==self.receiver{return Err("Invalid checkpoint peer scope".into());}
        Ok(())
    }
}
#[derive(Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct Header{scope:Scope,offer:Offer,offset:u64,prefix_hash:[u8;32]}
pub fn digest(data:&[u8])->[u8;32]{Sha256::digest(data).into()}
pub fn save(mut out:impl Write,scope:Scope,offer:&Offer,prefix:&[u8])->Result<(),String>{
    scope.validate()?;offer.validate()?;
    if offer.kind!=Kind::File||prefix.is_empty()||prefix.len()as u64>offer.size||prefix.len()as u64>MAX_FILE{return Err("Invalid checkpoint prefix".into());}
    let h=Header{scope,offer:offer.clone(),offset:prefix.len()as u64,prefix_hash:digest(prefix)};
    let data=serde_json::to_vec(&h).map_err(|_|"Cannot encode checkpoint")?;
    if data.len()>MAX_HEADER{return Err("Checkpoint header exceeds limit".into());}
    out.write_all(MAGIC).and_then(|_|out.write_all(&(data.len()as u32).to_be_bytes())).and_then(|_|out.write_all(&data)).and_then(|_|out.write_all(prefix)).and_then(|_|out.flush()).map_err(|_|"Cannot write checkpoint".into())
}
/// Local inspection is advisory: even a valid prefix is not a grant or
/// proof that a future peer/source matches. No keys or file bytes are returned.
#[derive(Debug,Clone,Serialize,PartialEq,Eq)]
pub struct Inspection{pub name:String,pub total:u64,pub offset:u64}
fn read_header(input:&mut impl Read)->Result<Header,String>{
    let mut magic=[0;8];let mut len=[0;4];
    input.read_exact(&mut magic).and_then(|_|input.read_exact(&mut len)).map_err(|_|"Truncated checkpoint header")?;
    let n=u32::from_be_bytes(len)as usize;
    if &magic!=MAGIC||n==0||n>MAX_HEADER{return Err("Invalid checkpoint format".into());}
    let mut data=vec![0;n];input.read_exact(&mut data).map_err(|_|"Truncated checkpoint header")?;
    let h:Header=serde_json::from_slice(&data).map_err(|_|"Invalid checkpoint metadata")?;
    h.scope.validate()?;h.offer.validate()?;
    if h.offer.kind!=Kind::File||h.offset==0||h.offset>h.offer.size||h.offset>MAX_FILE{return Err("Invalid checkpoint prefix".into());}
    Ok(h)
}
fn verify_prefix(input:&mut impl Read,output:&mut impl Write,h:&Header)->Result<(),String>{
    let mut left=h.offset;let mut hash=Sha256::new();let mut buf=[0u8;8192];
    while left>0{
        let n=buf.len().min(left as usize);
        input.read_exact(&mut buf[..n]).map_err(|_|"Truncated checkpoint content")?;
        hash.update(&buf[..n]);
        output.write_all(&buf[..n]).map_err(|_|"Cannot retain checkpoint prefix")?;
        left-=n as u64;
    }
    let mut extra=[0u8;1];
    if input.read(&mut extra).map_err(|_|"Cannot read checkpoint")?!=0||<[u8;32]>::from(hash.finalize())!=h.prefix_hash{return Err("Checkpoint content integrity mismatch".into());}
    Ok(())
}
pub fn inspect(mut input:impl Read)->Result<Inspection,String>{
    let h=read_header(&mut input)?;
    verify_prefix(&mut input,&mut std::io::sink(),&h)?;
    Ok(Inspection{name:h.offer.name,total:h.offer.size,offset:h.offset})
}
pub fn inspect_path(path:&std::path::Path)->Result<Inspection,String>{
    if !path.is_absolute(){return Err("Choose an absolute local checkpoint path".into());}
    let meta=std::fs::symlink_metadata(path).map_err(|_|"Cannot inspect checkpoint file")?;
    let cap=MAX_FILE+MAX_HEADER as u64+12;
    if !meta.file_type().is_file()||meta.len()==0||meta.len()>cap{return Err("Invalid checkpoint file type or size".into());}
    let file=std::fs::File::open(path).map_err(|_|"Cannot open checkpoint")?;
    let opened=file.metadata().map_err(|_|"Cannot inspect opened checkpoint")?;
    if !opened.is_file()||opened.len()!=meta.len(){return Err("Checkpoint changed before inspection".into());}
    // The read is bounded even if the selected file grows.
    inspect(file.take(cap+1))
}
pub fn load(mut input:impl Read,scope:Scope,offer:&Offer)->Result<Vec<u8>,String>{
    scope.validate()?;offer.validate()?;
    let h=read_header(&mut input)?;
    if h.scope!=scope||h.offer!=*offer{return Err("Checkpoint peer or source file does not match this new session".into());}
    let mut prefix=Vec::with_capacity(h.offset as usize);
    verify_prefix(&mut input,&mut prefix,&h)?;
    Ok(prefix)
}
#[cfg(test)]mod tests{
    use super::*;
    use crate::exchange::{describe,Receiver};
    #[test]fn inspect_checks_bytes_but_never_confers_scope(){
        let data=b"test file content";
        let offer=describe(&data[..],Kind::File,"a.txt".into()).unwrap();
        let scope=Scope{sender:[1;32],receiver:[2;32]};
        let mut encoded=Vec::new();save(&mut encoded,scope,&offer,&data[..7]).unwrap();
        assert_eq!(inspect(&encoded[..]).unwrap(),Inspection{name:"a.txt".into(),total:data.len()as u64,offset:7});
        assert!(load(&encoded[..],Scope{sender:[3;32],receiver:[2;32]},&offer).is_err());
        assert!(inspect(&encoded[..encoded.len()-1]).is_err());
        let mut extra=encoded.clone();extra.push(0);assert!(inspect(&extra[..]).is_err());
        let mut corrupt=encoded.clone();*corrupt.last_mut().unwrap()^=1;assert!(inspect(&corrupt[..]).is_err());
        let dir=tempfile::tempdir().unwrap();let path=dir.path().join("part.rex");
        std::fs::write(&path,encoded).unwrap();assert_eq!(inspect_path(&path).unwrap().offset,7);
        assert!(inspect_path(dir.path()).is_err());
        assert!(inspect_path(std::path::Path::new("relative.rex")).is_err());
    }
    #[test]fn resume_rehashes_prefix_and_requires_same_identity_and_offer(){
        let bytes=b"test file content";let scope=Scope{sender:[1;32],receiver:[2;32]};
        let offer=describe(&bytes[..],Kind::File,"a.txt".into()).unwrap();
        let mut encoded=Vec::new();save(&mut encoded,scope,&offer,&bytes[..7]).unwrap();
        let prefix=load(&encoded[..],scope,&offer).unwrap();
        let mut receiver=Receiver::with_prefix(Vec::new(),offer.clone(),true,&prefix).unwrap();
        assert_eq!(receiver.offset(),7);receiver.push(7,&bytes[7..]).unwrap();
        assert_eq!(receiver.finish().unwrap(),bytes);
        assert!(load(&encoded[..],Scope{sender:[3;32],receiver:[2;32]},&offer).is_err());
        let mut other=offer.clone();other.sha256=[0;32];assert!(load(&encoded[..],scope,&other).is_err());
        *encoded.last_mut().unwrap()^=1;assert!(load(&encoded[..],scope,&offer).is_err());
        assert!(Receiver::with_prefix(Vec::new(),offer,false,&prefix).is_err());
    }
}
