//! User-initiated release discovery and browser download links. Fixed official
//! HTTPS metadata endpoint, bounded body, no API redirects or auto-install.
use remote_ex_desktop_features::updates::{self,Report};
use serde::Serialize;
use std::{sync::Mutex,time::{Duration,Instant}};
use tauri::{Manager,WebviewWindow};
use tauri_plugin_opener::OpenerExt;
static LAST:Mutex<Option<Instant>>=Mutex::new(None);
// Only metadata fetched successfully from the fixed official API can be used
// by the local archive checker; no caller-supplied hashes or paths.
static VERIFIED_METADATA:Mutex<Option<(Instant,updates::Candidate)>>=Mutex::new(None);
static RELEASE_BUSY:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);
const METADATA_TTL:Duration=Duration::from_secs(900);
#[derive(Serialize)]
pub struct BuildInfo{version:String,tag:Option<String>,commit:Option<String>,platform:String,arch:String}
fn local(window:&WebviewWindow)->Result<(),String>{
    if window.label()!="main"{return Err("Local main window required".into());}
    Ok(())
}
fn require_idle(window:&WebviewWindow)->Result<(),String>{
    if window.state::<crate::lan::SessionManager>().busy()||window.state::<crate::lan::RoutedManagers>().any_busy()||window.state::<crate::presence::PresenceManager>().busy(){
        return Err("Finish active sessions and registration before release operations".into());
    }
    Ok(())
}
struct BusyGuard;
impl BusyGuard{
    fn begin()->Result<Self,String>{
        if RELEASE_BUSY.compare_exchange(false,true,std::sync::atomic::Ordering::AcqRel,std::sync::atomic::Ordering::Acquire).is_err(){
            return Err("Another release operation is running".into());
        }
        Ok(Self)
    }
}
impl Drop for BusyGuard{fn drop(&mut self){RELEASE_BUSY.store(false,std::sync::atomic::Ordering::Release);}}
fn candidate_at(saved:Option<&(Instant,updates::Candidate)>,tag:&str,now:Instant)->Result<updates::Candidate,String>{
    let (at,candidate)=saved.ok_or("Check official release metadata first")?;
    if now.saturating_duration_since(*at)>=METADATA_TTL||candidate.tag!=tag{return Err("Refresh official release metadata first".into());}
    Ok(candidate.clone())
}
fn fresh_candidate(tag:&str)->Result<updates::Candidate,String>{
    let saved=VERIFIED_METADATA.lock().map_err(|_|"Release metadata unavailable")?;
    candidate_at(saved.as_ref(),tag,Instant::now())
}
fn current()->BuildInfo{
    BuildInfo{version:env!("CARGO_PKG_VERSION").into(),tag:option_env!("REMOTE_EX_BUILD_TAG").filter(|s|updates::version(s).is_some()).map(str::to_owned),commit:option_env!("REMOTE_EX_BUILD_COMMIT").filter(|s|s.len()==40&&s.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))).map(str::to_owned),platform:std::env::consts::OS.into(),arch:std::env::consts::ARCH.into()}
}
#[tauri::command]
pub fn build_info(window:WebviewWindow)->Result<BuildInfo,String>{local(&window)?;Ok(current())}
#[tauri::command]
pub async fn check_updates(window:WebviewWindow,include_previews:bool,confirmed:bool)->Result<Report,String>{
    local(&window)?;
    if !confirmed{return Err("Explicit check for updates required".into());}
    require_idle(&window)?;
    let _guard=BusyGuard::begin()?;
    // An unsuccessful refresh must never leave old metadata usable.
    *VERIFIED_METADATA.lock().map_err(|_|"Release metadata unavailable")?=None;
    {
        let mut last=LAST.lock().map_err(|_|"Update check unavailable")?;
        if last.is_some_and(|t|t.elapsed()<Duration::from_secs(10)){return Err("Please wait before checking again".into());}
        *last=Some(Instant::now());
    }
    let client=reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).connect_timeout(Duration::from_secs(4)).timeout(Duration::from_secs(12)).user_agent("EX-Remote-release-check").build().map_err(|_|"Cannot initialize HTTPS release check")?;
    let mut response=client.get(updates::RELEASES_API).header("Accept","application/vnd.github+json").send().await.map_err(|_|"Cannot reach official release service")?;
    if !response.status().is_success(){return Err(format!("Official release service returned HTTP {}",response.status().as_u16()));}
    const MAX:usize=1024*1024;
    if response.content_length().is_some_and(|n|n>MAX as u64){return Err("Release response exceeds limit".into());}
    let mut bytes=Vec::new();
    while let Some(chunk)=response.chunk().await.map_err(|_|"Release response interrupted")?{
        if bytes.len().saturating_add(chunk.len())>MAX{return Err("Release response exceeds limit".into());}bytes.extend_from_slice(&chunk);
    }
    let b=current();
    let report=updates::select(&bytes,b.tag.as_deref(),b.commit.as_deref(),&b.platform,&b.arch,include_previews)?;
    require_idle(&window)?;
    *VERIFIED_METADATA.lock().map_err(|_|"Release metadata unavailable")?=report.candidate.clone().map(|candidate|(Instant::now(),candidate));
    Ok(report)
}
/// Fixed local buttons only; never accept arbitrary URLs or open downloaded binaries.
#[tauri::command]
pub fn open_help(window:WebviewWindow,target:String,confirmed:bool)->Result<(),String>{
    local(&window)?;if !confirmed{return Err("Confirm opening an official help page".into());}
    let url=match target.as_str(){
        "releases"=>updates::RELEASES_PAGE,
        "gstreamer"=>"https://gstreamer.freedesktop.org/download/",
        "webview2"=>"https://developer.microsoft.com/en-us/microsoft-edge/webview2/",
        "install"=>"https://github.com/xzcode/ex-remote/blob/master/docs/INSTALL.md",
        _=>return Err("Unknown official help page".into()),
    };
    window.app_handle().opener().open_url(url,None::<&str>).map_err(|_|"Cannot open default browser".into())
}

#[tauri::command]
pub fn open_release(window:WebviewWindow,tag:String,confirmed:bool)->Result<(),String>{
    local(&window)?;if !confirmed{return Err("Confirm opening an official release page".into());}
    let url=updates::release_page(&tag)?;
    window.app_handle().opener().open_url(url,None::<&str>).map_err(|_|"Cannot open official release page".into())
}

/// Open only an exact asset advertised by a fresh, matching official API
/// response. The default browser handles downloads; never execute a file.
#[tauri::command]
pub fn open_release_asset(window:WebviewWindow,tag:String,asset_name:String,confirmed:bool)->Result<(),String>{
    local(&window)?;
    if !confirmed{return Err("Explicit release download action required".into());}
    require_idle(&window)?;
    let _guard=BusyGuard::begin()?;
    let candidate=fresh_candidate(&tag)?;
    candidate.published_asset(&asset_name).ok_or("Asset not available in selected release")?;
    let url=updates::asset_page(&tag,&asset_name)?;
    window.app_handle().opener().open_url(url,None::<&str>).map_err(|_|"Cannot open official asset download".into())
}

#[derive(Serialize)]
pub struct ArchiveCheck{asset:String,matches:bool}
#[tauri::command]
pub async fn verify_release_archive(window:WebviewWindow,tag:String,asset_name:String,confirmed:bool)->Result<Option<ArchiveCheck>,String>{
    local(&window)?;if !confirmed{return Err("Explicit local archive verification required".into());}
    require_idle(&window)?;
    let _guard=BusyGuard::begin()?;
    let candidate=fresh_candidate(&tag)?;
    let asset=candidate.published_asset(&asset_name).filter(|a|a.sha256.is_some()).cloned().ok_or("No matching official release digest")?;
    let Some(file)=rfd::AsyncFileDialog::new().set_title("EX Remote — verify downloaded release file").pick_file().await else{return Ok(None);};
    require_idle(&window)?;
    fresh_candidate(&tag)?;
    let path=file.path().to_path_buf();
    let result=tauri::async_runtime::spawn_blocking(move||updates::check_archive(&path,&asset).map(|matches|ArchiveCheck{asset:asset.name,matches})).await.map_err(|_|"Archive verification interrupted")??;
    Ok(Some(result))
}

/// Compare one package plus its two sibling evidence files against the
/// fresh official metadata and their own versioned consistency record.
#[tauri::command]
pub async fn verify_release_set(window:WebviewWindow,tag:String,asset_name:String,confirmed:bool)->Result<Option<remote_ex_desktop_features::release_evidence::OfflineReport>,String>{
    local(&window)?;
    if !confirmed{return Err("Explicit three-file release verification required".into());}
    require_idle(&window)?;
    let _guard=BusyGuard::begin()?;
    let candidate=fresh_candidate(&tag)?;
    if !candidate.prerelease||!updates::version(&tag).is_some_and(|v|v.pre.as_str().starts_with("alpha."))||!candidate.assets.iter().any(|a|a.name==asset_name&&a.sha256.is_some())||
        !["SHA256SUMS.txt","RELEASE_BUILD.json"].iter().all(|name|candidate.evidence.iter().any(|a|a.name==*name&&a.sha256.is_some())){
        return Err("Official digests for the selected package and both release records are required".into());
    }
    let Some(file)=rfd::AsyncFileDialog::new().set_title("EX Remote — verify package and release records").pick_file().await else{return Ok(None);};
    require_idle(&window)?;
    let candidate=fresh_candidate(&tag)?;
    let path=file.path().to_path_buf();
    tauri::async_runtime::spawn_blocking(move||remote_ex_desktop_features::release_evidence::inspect_official(
        &path,std::env::consts::OS,std::env::consts::ARCH,&candidate,&asset_name
    ).map(Some)).await.map_err(|_|"Release verification interrupted")?
}

/// Offline consistency only. The two sibling evidence files are untrusted
/// local data, not fetched metadata or proof of publisher identity.
#[tauri::command]
pub async fn verify_offline_release(window:WebviewWindow,confirmed:bool)->Result<Option<remote_ex_desktop_features::release_evidence::OfflineReport>,String>{
    local(&window)?;
    if !confirmed{return Err("Explicit offline package inspection required".into());}
    require_idle(&window)?;
    let _guard=BusyGuard::begin()?;
    let Some(file)=rfd::AsyncFileDialog::new().set_title("EX Remote — inspect offline release package").pick_file().await else{return Ok(None);};
    require_idle(&window)?;
    let path=file.path().to_path_buf();
    tauri::async_runtime::spawn_blocking(move||remote_ex_desktop_features::release_evidence::inspect(&path,std::env::consts::OS,std::env::consts::ARCH).map(Some)).await.map_err(|_|"Offline inspection interrupted")?
}

#[cfg(test)]mod tests{
    use super::*;
    #[test]fn official_metadata_is_scoped_and_expires(){
        let now=Instant::now();
        let candidate=updates::Candidate{tag:"v0.1.0-alpha.3".into(),prerelease:true,assets:vec![],evidence:vec![]};
        let saved=(now,candidate.clone());
        assert_eq!(candidate_at(Some(&saved),&candidate.tag,now+Duration::from_secs(899)).unwrap(),candidate);
        assert!(candidate_at(Some(&saved),&candidate.tag,now+METADATA_TTL).is_err());
        assert!(candidate_at(Some(&saved),"v0.1.0-alpha.2",now).is_err());
        assert!(candidate_at(None,&candidate.tag,now).is_err());
    }
}
