//! Explicit installation of the exact reviewed desktop media runtime.
//! No arbitrary URL, executable, destination, silent elevation or startup hook.
use serde::Serialize;
use sha2::{Digest,Sha256};
use std::{fs::{self,File,OpenOptions},io::{Read,Write},path::{Path,PathBuf},sync::atomic::{AtomicBool,Ordering},time::{Duration,SystemTime,UNIX_EPOCH}};
use tauri::{Manager,WebviewWindow};

const VERSION:&str="1.26.11";
#[derive(Clone,Copy)]
struct Spec {name:&'static str,url:&'static str,size:u64,sha256:&'static str}
fn spec(os:&str,arch:&str)->Option<Spec>{
    match (os,arch){
        ("windows","x86_64")=>Some(Spec{name:"gstreamer-1.0-msvc-x86_64-1.26.11.msi",
            url:"https://gstreamer.freedesktop.org/pkg/windows/1.26.11/msvc/gstreamer-1.0-msvc-x86_64-1.26.11.msi",
            size:88322048,sha256:"31cbc21fa0950b5c1e79c80959b2799805cb05a7a35953a13a9f790776137605"}),
        ("macos","aarch64")=>Some(Spec{name:"gstreamer-1.0-1.26.11-universal.pkg",
            url:"https://gstreamer.freedesktop.org/data/pkg/macos/1.26.11/gstreamer-1.0-1.26.11-universal.pkg",
            size:183628026,sha256:"bd6f3ad26126a6db726608f15622efaec383d672daa0a309775785d42c326f9c"}),
        _=>None,
    }
}
static BUSY:AtomicBool=AtomicBool::new(false);
struct Guard;
impl Guard {
    fn begin()->Result<Self,String>{
        BUSY.compare_exchange(false,true,Ordering::AcqRel,Ordering::Acquire).map(|_|Self).map_err(|_|"A runtime installer operation is already running".into())
    }
}
impl Drop for Guard{fn drop(&mut self){BUSY.store(false,Ordering::Release);}}
struct Partial(PathBuf);
impl Drop for Partial{fn drop(&mut self){let _=fs::remove_file(&self.0);}}
fn require_idle(window:&WebviewWindow)->Result<(),String>{
    if window.label()!="main"{return Err("Local main window required".into());}
    if window.state::<crate::lan::SessionManager>().busy()||window.state::<crate::lan::RoutedManagers>().any_busy()||window.state::<crate::presence::PresenceManager>().busy(){
        return Err("Finish active sessions and registration before installing a runtime".into());
    }
    Ok(())
}
fn verify_file(path:&Path,s:Spec)->Result<(),String>{
    let meta=fs::symlink_metadata(path).map_err(|_|"Runtime installer is unavailable")?;
    if !meta.file_type().is_file()||meta.len()!=s.size{return Err("Runtime installer size or file type differs; use the official installation guide".into());}
    let file=File::open(path).map_err(|_|"Cannot read runtime installer")?;
    let mut reader=file.take(s.size+1);
    let mut digest=Sha256::new();
    let mut buf=[0u8;64*1024];
    let mut count=0;
    loop{let n=reader.read(&mut buf).map_err(|_|"Cannot read runtime installer")?;if n==0{break;}count+=n as u64;digest.update(&buf[..n]);}
    if count!=s.size||format!("{:x}",digest.finalize())!=s.sha256{return Err("Runtime installer checksum differs; never execute this file".into());}
    Ok(())
}
async fn download(s:Spec,dir:&Path)->Result<PathBuf,String>{
    fs::create_dir_all(dir).map_err(|_|"Cannot create runtime installer cache")?;
    if !fs::symlink_metadata(dir).is_ok_and(|m|m.file_type().is_dir()){return Err("Invalid runtime installer cache".into());}
    let target=dir.join(s.name);
    match fs::symlink_metadata(&target){
        Ok(_)=>{verify_file(&target,s)?;return Ok(target);},
        Err(e) if e.kind()==std::io::ErrorKind::NotFound=>{},
        Err(_)=>return Err("Cannot inspect runtime installer cache".into()),
    }
    let nonce=SystemTime::now().duration_since(UNIX_EPOCH).map_err(|_|"Invalid local clock")?.as_nanos();
    let path=dir.join(format!("{}.partial-{}-{nonce}",s.name,std::process::id()));
    let mut options=OpenOptions::new();options.create_new(true).write(true);
    #[cfg(unix)] {use std::os::unix::fs::OpenOptionsExt;options.mode(0o600);}
    let file=options.open(&path).map_err(|_|"Cannot create a new runtime download")?;
    let partial=Partial(path);
    let mut file=file;
    let client=reqwest::Client::builder().https_only(true).redirect(reqwest::redirect::Policy::none()).http1_only()
        .connect_timeout(Duration::from_secs(20)).timeout(Duration::from_secs(600)).user_agent("EX-Remote-runtime-install").build().map_err(|_|"Cannot initialize runtime HTTPS download")?;
    let mut response=client.get(s.url).send().await.map_err(|_|"Cannot reach the official runtime download")?;
    if !response.status().is_success()||response.content_length().is_some_and(|n|n!=s.size){return Err("Unexpected official runtime response".into());}
    let mut count=0u64;let mut digest=Sha256::new();
    while let Some(chunk)=response.chunk().await.map_err(|_|"Runtime download interrupted; retry the explicit download")?{
        count=count.checked_add(chunk.len() as u64).ok_or("Runtime download overflow")?;
        if count>s.size{return Err("Runtime download exceeds reviewed size".into());}
        file.write_all(&chunk).map_err(|_|"Cannot write runtime installer")?;digest.update(&chunk);
    }
    if count!=s.size||format!("{:x}",digest.finalize())!=s.sha256{return Err("Official runtime download failed its exact SHA-256 and length checks".into());}
    file.sync_all().map_err(|_|"Cannot finish runtime installer download")?;drop(file);
    // Create the exact final name without replacing any existing file.
    match fs::hard_link(&partial.0,&target){
        Ok(())=>{},
        Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>verify_file(&target,s)?,
        Err(_)=>return Err("Cannot finalize runtime download; use the official installation guide".into()),
    }
    Ok(target)
}
fn open_installer(path:&Path)->Result<(),String>{
    // Normal interactive OS installer; never suppress consent or security prompts.
    #[cfg(target_os="windows")]
    {
        let root=std::env::var_os("SystemRoot").map(PathBuf::from).filter(|p|p.is_absolute()).ok_or("Cannot locate Windows Installer")?;
        let exe=root.join("System32").join("msiexec.exe");
        std::process::Command::new(exe).arg("/i").arg(path).arg("ADDLOCAL=ALL").spawn().map_err(|_|"Cannot open Windows Installer")?;
        Ok(())
    }
    #[cfg(target_os="macos")]
    {
        let status=std::process::Command::new("/usr/bin/open").arg("-a").arg("Installer").arg(path).status().map_err(|_|"Cannot open macOS Installer")?;
        if !status.success(){return Err("macOS Installer did not open".into());}Ok(())
    }
    #[cfg(not(any(target_os="windows",target_os="macos")))]
    {let _=path;Err("Use the distribution package manager for Linux".into())}
}
#[derive(Serialize)]
pub struct Receipt{version:&'static str,filename:&'static str,size:u64,sha256:&'static str,installer_opened:bool}
#[tauri::command]
pub async fn install_runtime(window:WebviewWindow,confirmed:bool)->Result<Receipt,String>{
    require_idle(&window)?;
    if !confirmed{return Err("Explicit download and installer approval required".into());}
    let _guard=Guard::begin()?;
    let s=spec(std::env::consts::OS,std::env::consts::ARCH).ok_or("Use the matching official runtime or distribution package manager")?;
    let dir=window.app_handle().path().app_cache_dir().map_err(|_|"Cannot locate app cache")?.join("runtime-installers");
    let path=download(s,&dir).await?;
    let path=tauri::async_runtime::spawn_blocking(move||{verify_file(&path,s)?;Ok::<_,String>(path)}).await.map_err(|_|"Runtime verification interrupted")??;
    require_idle(&window)?;
    open_installer(&path)?;
    Ok(Receipt{version:VERSION,filename:s.name,size:s.size,sha256:s.sha256,installer_opened:true})
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn reviewed_platforms_and_exact_payload(){
        assert_eq!(spec("windows","x86_64").unwrap().size,88322048);
        assert_eq!(spec("macos","aarch64").unwrap().size,183628026);
        assert!(spec("linux","x86_64").is_none()&&spec("windows","aarch64").is_none());
        let path=std::env::temp_dir().join(format!("rex-runtime-test-{}-{}",std::process::id(),SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
        let mut file=OpenOptions::new().create_new(true).write(true).open(&path).unwrap();
        file.write_all(b"abc").unwrap();drop(file);
        let s=Spec{name:"fixture",url:"https://example.invalid",size:3,sha256:"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"};
        assert!(verify_file(&path,s).is_ok());
        fs::write(&path,b"abd").unwrap();assert!(verify_file(&path,s).is_err());
        fs::write(&path,b"ab").unwrap();assert!(verify_file(&path,s).is_err());
        fs::remove_file(&path).unwrap();assert!(verify_file(&path,s).is_err());
    }
}
