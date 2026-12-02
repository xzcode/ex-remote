//! Offline consistency of one explicitly selected release package and its
//! two sibling records. NOT publisher authentication or archive extraction.
use crate::updates::{self,Asset};
use serde::{Deserialize,Serialize};
use sha2::{Digest,Sha256};
use std::{collections::{BTreeMap,BTreeSet},fs,io::Read,path::Path};

const MAX_RECORD:u64=32*1024;
const MAX_PACKAGE:u64=1024*1024*1024;
const PACKAGES:[(&str,&str);6]=[
    ("Windows-x64.zip","windows"),("Windows-x64-Setup.exe","windows"),
    ("macOS-arm64.tar.gz","macos"),("macOS-arm64.dmg","macos"),
    ("Linux-x64.tar.gz","linux"),("Linux-x64.deb","linux"),
];
const WORKFLOWS:[&str;8]=["core-ci.yml","desktop-ci.yml","input-ci.yml","media-engine-ci.yml",
    "development-build.yml","linux-x11-ci.yml","container-ci.yml","workspace-ui-ci.yml"];
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Build{
    schema:u32,tag:String,commit:String,prerelease:bool,
    #[serde(default)]distribution_scope:Option<String>,
    required_workflow_runs:BTreeMap<String,String>,packages:Vec<Package>,
    physical_device_acceptance:String,license_review:String,publisher_signing:String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Package{name:String,size:u64,sha256:String,native_run_id:String,platform:String}
#[derive(Debug,Serialize)]
pub struct OfflineReport{
    pub tag:String,pub commit:String,pub asset:String,pub size:u64,pub sha256:String,
    pub package_matches:bool,pub recorded_workflows:usize,
    pub platform:String,pub compatible_with_local_platform:bool,
    pub publisher_authenticated:bool,
    pub official_records_matched:bool,
}
fn lower_hex(s:&str,n:usize)->bool{s.len()==n&&s.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))}
fn run_id(s:&str)->bool{!s.is_empty()&&s.len()<=24&&s.bytes().all(|b|b.is_ascii_digit())&&!s.starts_with('0')}
fn read_record(path:&Path)->Result<Vec<u8>,String>{
    let meta=fs::symlink_metadata(path).map_err(|_|"Required release record missing")?;
    if !meta.file_type().is_file()||meta.len()==0||meta.len()>MAX_RECORD{return Err("Invalid release record type or size".into());}
    let file=fs::File::open(path).map_err(|_|"Cannot open release record")?;
    let opened=file.metadata().map_err(|_|"Cannot inspect opened release record")?;
    if !opened.is_file()||opened.len()!=meta.len(){return Err("Release record changed before reading".into());}
    let mut data=Vec::new();
    file.take(MAX_RECORD+1).read_to_end(&mut data).map_err(|_|"Cannot read release record")?;
    if data.len()as u64!=meta.len(){return Err("Release record changed while reading".into());}
    Ok(data)
}
fn parse_records(build_bytes:&[u8],sum_bytes:&[u8])->Result<Build,String>{
    if build_bytes.len()as u64>MAX_RECORD||sum_bytes.len()as u64>MAX_RECORD{return Err("Release records exceed size limit".into());}
    let b:Build=serde_json::from_slice(build_bytes).map_err(|_|"Invalid RELEASE_BUILD.json")?;
    let version=updates::version(&b.tag).ok_or("Invalid release tag")?;
    if b.schema!=1||!b.prerelease||!version.pre.as_str().starts_with("alpha.")||!lower_hex(&b.commit,40)
        ||b.physical_device_acceptance!="pending"||b.license_review!="incomplete"||b.publisher_signing!="not_established"{
        return Err("Unsupported release record schema or scope".into());
    }
    // alpha.2 predates explicit desktop scope and the eighth workflow.
    let legacy=b.tag=="v0.1.0-alpha.2"&&b.distribution_scope.is_none();
    if !legacy&&b.distribution_scope.as_deref()!=Some("desktop"){return Err("Desktop release scope required".into());}
    let expected:BTreeSet<&str>=WORKFLOWS.iter().take(if legacy{7}else{8}).copied().collect();
    if b.required_workflow_runs.keys().map(String::as_str).collect::<BTreeSet<_>>()!=expected
        ||b.required_workflow_runs.values().any(|v|!run_id(v))||b.packages.len()!=6{
        return Err("Incomplete release build record".into());
    }
    let mut names=BTreeSet::new();
    for (suffix,platform) in PACKAGES{
        let name=format!("{}{}-{suffix}",updates::package_prefix(&b.tag),b.tag);
        let p=b.packages.iter().find(|p|p.name==name).ok_or("Missing exact release package")?;
        let workflow=if platform=="linux"{"linux-x11-ci.yml"}else{"development-build.yml"};
        if p.platform!=platform||p.size==0||p.size>MAX_PACKAGE||!lower_hex(&p.sha256,64)
            ||b.required_workflow_runs.get(workflow)!=Some(&p.native_run_id){
            return Err("Invalid package build record".into());
        }
        names.insert(name);
    }
    names.insert("RELEASE_BUILD.json".into());
    let text=std::str::from_utf8(sum_bytes).map_err(|_|"Invalid SHA256SUMS.txt encoding")?;
    let mut sums=BTreeMap::new();
    for line in text.lines(){
        let (hash,name)=line.split_once("  ").ok_or("Invalid checksum record")?;
        if !lower_hex(hash,64)||!names.contains(name)||sums.insert(name,hash).is_some(){return Err("Unexpected or duplicate checksum entry".into());}
    }
    if sums.len()!=names.len(){return Err("Incomplete checksum record".into());}
    let build_hash=remote_ex_signaling::hex(&Sha256::digest(build_bytes));
    if sums.get("RELEASE_BUILD.json").copied()!=Some(build_hash.as_str()){return Err("Release build record checksum mismatch".into());}
    if b.packages.iter().any(|p|sums.get(p.name.as_str()).copied()!=Some(p.sha256.as_str())){
        return Err("Package hashes differ between release records".into());
    }
    Ok(b)
}
/// Select one exact package file with native dialog, read only the fixed two
/// sibling records and the package itself. Other five packages need not exist.
pub fn inspect(path:&Path,local_os:&str,local_arch:&str)->Result<OfflineReport,String>{
    inspect_inner(path,local_os,local_arch,None)
}
/// Tie the exact selected package and both local records to the current
/// official API metadata, then verify their schema and mutual consistency.
/// The caller must supply an independently fetched fresh candidate.
pub fn inspect_official(path:&Path,local_os:&str,local_arch:&str,candidate:&updates::Candidate,asset_name:&str)->Result<OfflineReport,String>{
    inspect_inner(path,local_os,local_arch,Some((candidate,asset_name)))
}
fn verify_record(bytes:&[u8],candidate:&updates::Candidate,name:&str)->Result<(),String>{
    let record=candidate.evidence.iter().find(|r|r.name==name).ok_or("Official release record unavailable")?;
    let hash=remote_ex_signaling::hex(&Sha256::digest(bytes));
    if record.size!=bytes.len()as u64||record.sha256.as_deref()!=Some(hash.as_str()){
        return Err("Release record does not match official metadata".into());
    }
    Ok(())
}
fn inspect_inner(path:&Path,local_os:&str,local_arch:&str,official:Option<(&updates::Candidate,&str)>)->Result<OfflineReport,String>{
    if !path.is_absolute(){return Err("Choose an absolute local release package path".into());}
    let name=path.file_name().and_then(|n|n.to_str()).ok_or("Invalid package filename")?;
    let dir=path.parent().ok_or("Invalid package directory")?;
    if official.is_some_and(|(_,expected)|name!=expected){return Err("Choose the exact selected package filename".into());}
    let build_bytes=read_record(&dir.join("RELEASE_BUILD.json"))?;
    let sums=read_record(&dir.join("SHA256SUMS.txt"))?;
    if let Some((candidate,_))=official{
        verify_record(&build_bytes,candidate,"RELEASE_BUILD.json")?;
        verify_record(&sums,candidate,"SHA256SUMS.txt")?;
    }
    let b=parse_records(&build_bytes,&sums)?;
    let p=b.packages.iter().find(|p|p.name==name).ok_or("Choose the exact listed package filename")?;
    let asset=Asset{name:p.name.clone(),size:p.size,sha256:Some(p.sha256.clone())};
    if let Some((candidate,_))=official{
        if candidate.tag!=b.tag||!candidate.prerelease||candidate.assets.iter().find(|a|a.name==name)!=Some(&asset){
            return Err("Package record differs from selected official release".into());
        }
    }
    let matches=updates::check_archive(path,&asset)?;
    let compatible=match(p.platform.as_str(),local_os,local_arch){("windows","windows","x86_64")|("macos","macos","aarch64")|("linux","linux","x86_64")=>true,_=>false};
    Ok(OfflineReport{tag:b.tag,commit:b.commit,asset:p.name.clone(),size:p.size,sha256:p.sha256.clone(),package_matches:matches,
        recorded_workflows:b.required_workflow_runs.len(),platform:p.platform.clone(),compatible_with_local_platform:compatible,publisher_authenticated:false,official_records_matched:official.is_some()})
}

#[cfg(test)]
mod tests{
    use super::*;
    use serde_json::{json,Value};
    fn fixture(legacy:bool)->(Value,Vec<u8>){
        let tag=if legacy{"v0.1.0-alpha.2"}else{"v0.1.0-alpha.3"};
        let payload=b"offline package fixture, not executable".to_vec();
        let hash=remote_ex_signaling::hex(&Sha256::digest(&payload));
        let runs:BTreeMap<_,_>=WORKFLOWS.iter().take(if legacy{7}else{8}).map(|w|(*w,"123")).collect();
        let packages:Vec<_>=PACKAGES.iter().map(|(suffix,platform)|json!({"name":format!("{}{tag}-{suffix}",updates::package_prefix(tag)),"size":payload.len(),"sha256":hash,"native_run_id":"123","platform":platform})).collect();
        let mut b=json!({"schema":1,"tag":tag,"commit":"a".repeat(40),"prerelease":true,"required_workflow_runs":runs,"packages":packages,
            "physical_device_acceptance":"pending","license_review":"incomplete","publisher_signing":"not_established"});
        if !legacy{b["distribution_scope"]=json!("desktop");}
        (b,payload)
    }
    fn encode(b:&Value)->(Vec<u8>,Vec<u8>){
        let bytes=serde_json::to_vec(b).unwrap();
        let mut sums=String::new();
        for p in b["packages"].as_array().unwrap(){
            sums.push_str(&format!("{}  {}\n",p["sha256"].as_str().unwrap(),p["name"].as_str().unwrap()));
        }
        sums.push_str(&format!("{}  RELEASE_BUILD.json\n",remote_ex_signaling::hex(&Sha256::digest(&bytes))));
        (bytes,sums.into_bytes())
    }
    #[test]fn three_file_verification_requires_official_record_hashes(){
        let(b,payload)=fixture(false);let(bytes,sums)=encode(&b);
        let dir=tempfile::tempdir().unwrap();let root=dir.path();
        let name=b["packages"][4]["name"].as_str().unwrap();let path=root.join(name);
        fs::write(root.join("RELEASE_BUILD.json"),&bytes).unwrap();fs::write(root.join("SHA256SUMS.txt"),&sums).unwrap();
        fs::write(&path,&payload).unwrap();
        let asset=|name:&str,data:&[u8]|Asset{name:name.into(),size:data.len()as u64,sha256:Some(remote_ex_signaling::hex(&Sha256::digest(data)))};
        let candidate=updates::Candidate{tag:"v0.1.0-alpha.3".into(),prerelease:true,assets:vec![asset(name,&payload)],
            evidence:vec![asset("RELEASE_BUILD.json",&bytes),asset("SHA256SUMS.txt",&sums)]};
        let ok=inspect_official(&path,"linux","x86_64",&candidate,name).unwrap();
        assert!(ok.package_matches&&ok.official_records_matched&&!ok.publisher_authenticated);
        assert!(!inspect(&path,"linux","x86_64").unwrap().official_records_matched);
        assert!(inspect_official(&path,"linux","x86_64",&candidate,"other").is_err());
        let mut invalid=candidate.clone();invalid.evidence[0].sha256=None;
        assert!(inspect_official(&path,"linux","x86_64",&invalid,name).is_err());
        invalid=candidate.clone();invalid.assets[0].sha256=Some("ff".repeat(32));
        assert!(inspect_official(&path,"linux","x86_64",&invalid,name).is_err());
        // Recompute a self-consistent local pair with a different revision.
        let mut altered=b.clone();altered["commit"]="b".repeat(40).into();
        let (other_build,other_sums)=encode(&altered);
        fs::write(root.join("RELEASE_BUILD.json"),&other_build).unwrap();fs::write(root.join("SHA256SUMS.txt"),&other_sums).unwrap();
        assert!(inspect(&path,"linux","x86_64").unwrap().package_matches);
        assert!(inspect_official(&path,"linux","x86_64",&candidate,name).is_err());
        fs::write(root.join("RELEASE_BUILD.json"),&bytes).unwrap();fs::write(root.join("SHA256SUMS.txt"),&sums).unwrap();
        fs::write(&path,vec![0;payload.len()]).unwrap();
        let bad=inspect_official(&path,"linux","x86_64",&candidate,name).unwrap();
        assert!(!bad.package_matches&&bad.official_records_matched);
    }
    #[test]fn actual_offline_file_roundtrip_and_tamper_detection(){
        for legacy in [true,false]{
            let(b,payload)=fixture(legacy);let(bytes,sums)=encode(&b);
            let dir=tempfile::tempdir().unwrap();
            let root=dir.path();let p=root.join(b["packages"][4]["name"].as_str().unwrap());
            fs::write(root.join("RELEASE_BUILD.json"),&bytes).unwrap();fs::write(root.join("SHA256SUMS.txt"),&sums).unwrap();
            fs::write(&p,&payload).unwrap();
            let r=inspect(&p,"linux","x86_64").unwrap();assert!(r.package_matches&&r.compatible_with_local_platform&&!r.publisher_authenticated);
            assert_eq!(r.recorded_workflows,if legacy{7}else{8});
            assert!(!inspect(&p,"windows","x86_64").unwrap().compatible_with_local_platform);
            fs::write(&p,vec![0;payload.len()]).unwrap();assert!(!inspect(&p,"linux","x86_64").unwrap().package_matches);
            fs::write(root.join("RELEASE_BUILD.json"),b"{}").unwrap();assert!(inspect(&p,"linux","x86_64").is_err());
        }
    }
    #[test]fn rejects_conflicting_unbounded_or_unexpected_records(){
        let(b,_)=fixture(false);let(bytes,sums)=encode(&b);
        assert!(parse_records(&bytes,&sums).is_ok());
        let mut extra=sums.clone();extra.extend_from_slice(b"0000  ../escape\n");assert!(parse_records(&bytes,&extra).is_err());
        let mut duplicate=sums.clone();duplicate.extend_from_slice(&sums);assert!(parse_records(&bytes,&duplicate).is_err());
        assert!(parse_records(&bytes,&vec![0;MAX_RECORD as usize+1]).is_err());
        for (field,value) in [("publisher_signing",json!("verified")),("distribution_scope",json!("mobile")),("commit",json!("x".repeat(40)))]{
            let mut bad=b.clone();bad[field]=value;let(x,y)=encode(&bad);assert!(parse_records(&x,&y).is_err());
        }
        let mut bad=b.clone();bad["packages"][0]["name"]=json!("../evil");let(x,y)=encode(&bad);assert!(parse_records(&x,&y).is_err());
        let mut bad=b.clone();bad["packages"][0]["native_run_id"]=json!("999");let(x,y)=encode(&bad);assert!(parse_records(&x,&y).is_err());
        let mut mismatch=sums.clone();mismatch[0]=if mismatch[0]==b'a'{b'b'}else{b'a'};assert!(parse_records(&bytes,&mismatch).is_err());
    }
}
