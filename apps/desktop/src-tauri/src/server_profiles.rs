//! Local server address book. A saved WSS URL and server ID are configuration,
//! not peer trust, permission, authentication bypass or auto-connect.
use rusqlite::{Connection,params};
use serde::{Serialize,Deserialize};
use tauri::{Manager,WebviewWindow};
use remote_ex_signaling::decode_hex;
use std::{io::{Read,Write},path::Path};
const LIMIT:usize=64;
const BACKUP_MAX:usize=256*1024;
#[derive(Debug,Clone,PartialEq,Eq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile{pub label:String,pub url:String,pub server_id:String}
fn validated(p:Profile)->Result<Profile,String>{
    let label=p.label.trim();
    if label.is_empty()||label.chars().count()>64||label.chars().any(char::is_control){return Err("Invalid server profile name".into());}
    let server_id=crate::trust::scope(&p.server_id)?;
    let url=p.url.trim();
    if url.len()>512||url.chars().any(|c|c.is_whitespace()||c.is_control()){return Err("Invalid WSS server profile URL".into());}
    let pin=decode_hex::<32>(&server_id).map_err(|_|"Invalid server ID")?;
    remote_ex_rendezvous_client::Endpoint::secure(url,pin)?;
    Ok(Profile{label:label.into(),url:url.into(),server_id})
}
fn list(db:&Connection)->Result<Vec<Profile>,String>{
    let mut stmt=db.prepare("SELECT label,url,server_id FROM server_profile ORDER BY label COLLATE NOCASE LIMIT 65").map_err(|_|"Cannot read server profiles")?;
    let rows=stmt.query_map([],|r|Ok(Profile{label:r.get(0)?,url:r.get(1)?,server_id:r.get(2)?})).map_err(|_|"Cannot read server profiles")?;
    let mut out=Vec::new();
    for row in rows{let p=row.map_err(|_|"Invalid stored server profile")?;let valid=validated(p.clone())?;if valid!=p{return Err("Invalid stored server profile".into());}out.push(valid);}
    if out.len()>LIMIT{return Err("Too many saved server profiles".into());}Ok(out)
}
fn save(db:&mut Connection,p:Profile,confirmed:bool)->Result<(),String>{
    if !confirmed{return Err("Verify the server ID independently and explicitly confirm saving".into());}
    let p=validated(p)?;
    let tx=db.transaction().map_err(|_|"Server profile database busy")?;
    let count:u32=tx.query_row("SELECT COUNT(*) FROM server_profile",[],|r|r.get(0)).map_err(|_|"Cannot count server profiles")?;
    if count>=LIMIT as u32{return Err("Server profile limit reached".into());}
    // No silent update of an existing name, endpoint or identity.
    tx.execute("INSERT INTO server_profile(label,url,server_id) VALUES(?1,?2,?3)",params![p.label,p.url,p.server_id]).map_err(|_|"Server name, URL or ID already saved; explicitly remove old profile first")?;
    tx.commit().map_err(|_|"Cannot save server profile".into())
}
fn remove(db:&Connection,id:&str,confirmed:bool)->Result<(),String>{
    if !confirmed{return Err("Confirm removing this saved server profile".into());}
    if db.execute("DELETE FROM server_profile WHERE server_id=?1",[crate::trust::scope(id)?]).map_err(|_|"Cannot remove server profile")?!=1{return Err("Saved server profile not found".into());}Ok(())
}
fn edit(db:&Connection,previous:Profile,next:Profile,confirmed:bool)->Result<(),String>{
    if !confirmed{return Err("Confirm editing this exact server configuration".into());}
    let previous=validated(previous)?;let next=validated(next)?;
    if previous.server_id!=next.server_id{return Err("Server ID cannot be changed by editing a profile".into());}
    // Compare-and-update: stale edits and conflicting labels/URLs are refused.
    if db.execute("UPDATE server_profile SET label=?1,url=?2 WHERE server_id=?3 AND label=?4 COLLATE BINARY AND url=?5",
        params![next.label,next.url,next.server_id,previous.label,previous.url]).map_err(|_|"Conflicting server profile name or URL")?!=1{
        return Err("Saved profile changed; refresh and review again".into());
    }
    Ok(())
}
#[tauri::command]
pub fn server_profile_edit(window:WebviewWindow,previous:Profile,profile:Profile,confirmed:bool)->Result<Vec<Profile>,String>{
    let path=crate::trust::database_path(&window)?;
    if window.state::<crate::lan::SessionManager>().busy()||window.state::<crate::lan::RoutedManagers>().any_busy()||window.state::<crate::presence::PresenceManager>().busy(){return Err("Finish active sessions before editing server configurations".into());}
    let db=crate::trust::open(&path)?;
    edit(&db,previous,profile,confirmed)?;list(&db)
}
#[tauri::command]
pub fn server_profiles_list(window:WebviewWindow)->Result<Vec<Profile>,String>{list(&crate::trust::open(&crate::trust::database_path(&window)?)?)}
#[tauri::command]
pub fn server_profile_save(window:WebviewWindow,profile:Profile,confirmed:bool)->Result<Vec<Profile>,String>{
    let mut db=crate::trust::open(&crate::trust::database_path(&window)?)?;save(&mut db,profile,confirmed)?;list(&db)
}
#[tauri::command]
pub fn server_profile_remove(window:WebviewWindow,server_id:String,confirmed:bool)->Result<Vec<Profile>,String>{
    let db=crate::trust::open(&crate::trust::database_path(&window)?)?;remove(&db,&server_id,confirmed)?;list(&db)
}
// Versioned, configuration-only interchange. Deliberately cannot deserialize
// device trust, local identity, private CA, grants, policies or credentials.
#[derive(Debug,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct ProfileBackup{schema:u32,profiles:Vec<Profile>}
#[derive(Debug,Serialize)]
pub struct ImportRow{profile:Profile,status:&'static str}
fn conflicts(a:&Profile,b:&Profile)->bool{
    a.server_id==b.server_id||a.url==b.url||a.label.eq_ignore_ascii_case(&b.label)
}
fn validated_batch(rows:Vec<Profile>)->Result<Vec<Profile>,String>{
    if rows.is_empty()||rows.len()>LIMIT{return Err("Invalid profile count".into());}
    let mut result=Vec::with_capacity(rows.len());
    for row in rows{
        let p=validated(row)?;
        if result.iter().any(|old|conflicts(old,&p)){return Err("Duplicate server name, URL or identity in backup".into());}
        result.push(p);
    }
    Ok(result)
}
fn parse_backup(bytes:&[u8])->Result<Vec<Profile>,String>{
    if bytes.is_empty()||bytes.len()>BACKUP_MAX{return Err("Invalid server backup size".into());}
    let b:ProfileBackup=serde_json::from_slice(bytes).map_err(|_|"Invalid configuration-only JSON backup")?;
    if b.schema!=1{return Err("Unsupported server backup schema".into());}
    validated_batch(b.profiles)
}
fn preview_import(db:&Connection,rows:Vec<Profile>)->Result<Vec<ImportRow>,String>{
    let existing=list(db)?;
    let rows=validated_batch(rows)?;
    Ok(rows.into_iter().map(|profile|{
        let status=if existing.iter().any(|p|p==&profile){"existing"}else if existing.iter().any(|p|conflicts(p,&profile)){"conflict"}else{"new"};
        ImportRow{profile,status}
    }).collect())
}
fn apply_import(db:&mut Connection,rows:Vec<Profile>,confirmed:bool)->Result<Vec<Profile>,String>{
    if !confirmed{return Err("Explicit independent review of imported server IDs required".into());}
    let rows=validated_batch(rows)?;
    let tx=db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).map_err(|_|"Server profile database busy")?;
    let existing=list(&tx)?;
    if existing.len()+rows.len()>LIMIT{return Err("Server profile limit reached".into());}
    // Recheck the exact reviewed batch under a write transaction. A concurrent
    // change, duplicate or conflict rolls back the whole selection.
    if rows.iter().any(|row|existing.iter().any(|p|conflicts(p,row))){return Err("Configuration conflicts changed; preview the backup again".into());}
    for p in rows{
        tx.execute("INSERT INTO server_profile(label,url,server_id) VALUES(?1,?2,?3)",params![p.label,p.url,p.server_id])
            .map_err(|_|"Conflicting server configuration; nothing imported")?;
    }
    let result=list(&tx)?;
    tx.commit().map_err(|_|"Cannot commit server configurations")?;
    Ok(result)
}
fn read_backup(path:&Path)->Result<Vec<Profile>,String>{
    let meta=std::fs::symlink_metadata(path).map_err(|_|"Cannot inspect server backup")?;
    if !meta.file_type().is_file()||meta.len()==0||meta.len()>BACKUP_MAX as u64{return Err("Choose a regular bounded JSON file".into());}
    let file=std::fs::File::open(path).map_err(|_|"Cannot open server backup")?;
    let opened=file.metadata().map_err(|_|"Cannot inspect opened server backup")?;
    if !opened.is_file()||opened.len()!=meta.len(){return Err("Server backup changed before reading".into());}
    let mut bytes=Vec::with_capacity(meta.len() as usize);
    file.take(BACKUP_MAX as u64+1).read_to_end(&mut bytes).map_err(|_|"Cannot read server backup")?;
    parse_backup(&bytes)
}
fn write_backup(path:&Path,rows:Vec<Profile>)->Result<usize,String>{
    let rows=validated_batch(rows)?;
    let count=rows.len();
    let mut bytes=serde_json::to_vec_pretty(&ProfileBackup{schema:1,profiles:rows}).map_err(|_|"Cannot encode server configurations")?;
    bytes.push(b'\n');
    if bytes.len()>BACKUP_MAX{return Err("Server backup exceeds size limit".into());}
    // Never replace or follow an existing file, including a symlink.
    let mut file=std::fs::OpenOptions::new().write(true).create_new(true).open(path).map_err(|_|"Choose a new unused backup filename")?;
    file.write_all(&bytes).and_then(|_|file.sync_all()).map_err(|_|"Backup write failed; the new file may be incomplete")?;
    Ok(count)
}
fn idle(window:&WebviewWindow,confirmed:bool)->Result<std::path::PathBuf,String>{
    if !confirmed{return Err("Explicit local configuration action required".into());}
    let path=crate::trust::database_path(window)?;
    if window.state::<crate::lan::SessionManager>().busy()||window.state::<crate::lan::RoutedManagers>().any_busy()||window.state::<crate::presence::PresenceManager>().busy(){return Err("Finish active sessions and registration first".into());}
    Ok(path)
}
#[tauri::command]
pub async fn server_profile_export(window:WebviewWindow,confirmed:bool)->Result<Option<usize>,String>{
    let db_path=idle(&window,confirmed)?;
    let rows=tauri::async_runtime::spawn_blocking(move||list(&crate::trust::open(&db_path)?)).await.map_err(|_|"Configuration read interrupted")??;
    if rows.is_empty(){return Err("No server configurations to export".into());}
    let Some(file)=rfd::AsyncFileDialog::new().add_filter("JSON", &["json"]).set_file_name("remote-ex-servers.json").save_file().await else{return Ok(None);};
    idle(&window,confirmed)?;
    let path=file.path().to_path_buf();
    tauri::async_runtime::spawn_blocking(move||write_backup(&path,rows).map(Some)).await.map_err(|_|"Backup write interrupted")?
}
#[tauri::command]
pub async fn server_profile_import_preview(window:WebviewWindow,confirmed:bool)->Result<Option<Vec<ImportRow>>,String>{
    idle(&window,confirmed)?;
    let Some(file)=rfd::AsyncFileDialog::new().add_filter("JSON", &["json"]).pick_file().await else{return Ok(None);};
    let db_path=idle(&window,confirmed)?;let path=file.path().to_path_buf();
    tauri::async_runtime::spawn_blocking(move||{
        let rows=read_backup(&path)?;preview_import(&crate::trust::open(&db_path)?,rows).map(Some)
    }).await.map_err(|_|"Backup read interrupted")?
}
#[tauri::command]
pub fn server_profile_import_apply(window:WebviewWindow,profiles:Vec<Profile>,confirmed:bool)->Result<Vec<Profile>,String>{
    let path=idle(&window,confirmed)?;
    apply_import(&mut crate::trust::open(&path)?,profiles,confirmed)
}
#[cfg(test)]mod tests{
    use super::*;
    fn row(n:u8)->Profile{
        Profile{label:format!("Server {n}"),url:format!("wss://s{n}.example.org/v1/ws"),server_id:format!("{n:02x}").repeat(32)}
    }
    #[test]fn configuration_backup_is_reviewed_and_transactional(){
        let mut db=crate::trust::open(Path::new(":memory:")).unwrap();
        let a=row(1);let b=row(2);let c=row(3);
        save(&mut db,a.clone(),true).unwrap();
        let data=serde_json::to_vec(&ProfileBackup{schema:1,profiles:vec![a.clone(),b.clone()]}).unwrap();
        let preview=preview_import(&db,parse_backup(&data).unwrap()).unwrap();
        assert_eq!(preview[0].status,"existing");assert_eq!(preview[1].status,"new");
        let mut conflict=c.clone();conflict.label="server 1".into();
        assert_eq!(preview_import(&db,vec![conflict.clone()]).unwrap()[0].status,"conflict");
        assert!(apply_import(&mut db,vec![b.clone(),conflict],true).is_err());
        assert_eq!(list(&db).unwrap(),vec![a.clone()]);
        assert!(apply_import(&mut db,vec![b.clone()],false).is_err());
        apply_import(&mut db,vec![b.clone(),c.clone()],true).unwrap();
        assert_eq!(list(&db).unwrap(),vec![a,b,c]);
        assert!(parse_backup(br#"{"schema":1,"profiles":[],"private_key":"x"}"#).is_err());
        assert!(parse_backup(br#"{"schema":2,"profiles":[]}"#).is_err());
        assert!(parse_backup(&vec![0;BACKUP_MAX+1]).is_err());
        assert!(validated_batch(vec![row(4),row(4)]).is_err());
        let mut bad=row(5);bad.url="wss://user:secret@example.org/v1/ws".into();
        assert!(validated_batch(vec![bad]).is_err());
        assert!(apply_import(&mut db,(4..=65).map(row).collect(),true).is_err());
        assert_eq!(list(&db).unwrap().len(),3);
    }
    #[test]fn backup_file_roundtrip_refuses_overwrite_and_nonregular(){
        let nonce=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir=std::env::temp_dir().join(format!("remote-ex-profile-test-{}-{nonce}",std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path=dir.join("servers.json");
        let rows=vec![row(1),row(2)];
        assert_eq!(write_backup(&path,rows.clone()).unwrap(),2);
        let first=std::fs::read(&path).unwrap();
        assert_eq!(read_backup(&path).unwrap(),rows);
        assert!(write_backup(&path,vec![row(3)]).is_err());
        assert_eq!(std::fs::read(&path).unwrap(),first);
        assert!(read_backup(&dir).is_err());
        #[cfg(unix)]{
            let link=dir.join("link.json");std::os::unix::fs::symlink(&path,&link).unwrap();
            assert!(read_backup(&link).is_err());assert!(write_backup(&link,vec![row(4)]).is_err());
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]fn explicit_config_only_never_replaces_pin(){
        let mut db=crate::trust::open(std::path::Path::new(":memory:")).unwrap();
        let p=Profile{label:"My server".into(),url:"wss://example.org:47822/v1/ws".into(),server_id:"12".repeat(32)};
        assert!(save(&mut db,p.clone(),false).is_err());
        assert!(save(&mut db,p.clone(),true).is_ok());
        assert_eq!(list(&db).unwrap(),vec![p.clone()]);
        let mut changed=p.clone();changed.server_id="34".repeat(32);
        assert!(save(&mut db,changed,true).is_err());
        for u in ["ws://example.org/v1/ws","wss://user:password@example.org/v1/ws","wss://example.org/v1/ws?secret=1","wss://example.org/other"]{let mut bad=p.clone();bad.url=u.into();assert!(validated(bad).is_err());}
        let mut renamed=p.clone();renamed.label="New label".into();renamed.url="wss://other.example.org/v1/ws".into();
        assert!(edit(&db,p.clone(),renamed.clone(),false).is_err());
        let mut wrong=renamed.clone();wrong.server_id="34".repeat(32);assert!(edit(&db,p.clone(),wrong,true).is_err());
        edit(&db,p.clone(),renamed.clone(),true).unwrap();
        assert_eq!(list(&db).unwrap(),vec![renamed.clone()]);
        assert!(edit(&db,p.clone(),renamed,true).is_err());
        assert!(remove(&db,&p.server_id,false).is_err());assert!(remove(&db,&p.server_id,true).is_ok());assert!(list(&db).unwrap().is_empty());
    }
}
