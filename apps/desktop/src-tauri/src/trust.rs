//! Local SQLite public-key pin book. A saved pin establishes identity only,
//! not an input, screen, file, unattended or future session grant.
use remote_ex_security::{fingerprint,PublicKey};
use remote_ex_signaling::{decode_hex,hex};
use rusqlite::{params,Connection};
use serde::Serialize;
use std::path::Path;
use tauri::{Manager,WebviewWindow};
#[derive(Debug,Clone,Serialize,PartialEq,Eq)]
pub struct TrustedDevice { pub device_id:String,pub public_key:String,pub label:String,pub group_name:String,pub note:String,pub favorite:bool }
fn canonical_key(s:&str)->Result<PublicKey,String>{
    let bytes=decode_hex::<32>(s).map_err(|_|"Expected full 64-character hexadecimal key")?;
    if bytes==[0;32]{return Err("Zero key is not valid".into());}Ok(bytes)
}
pub(crate) fn scope(s:&str)->Result<String,String>{Ok(hex(&canonical_key(s)?))}
pub(crate) fn open(path:&Path)->Result<Connection,String>{
    let db=Connection::open(path).map_err(|_|"Cannot open trusted device database")?;
    db.busy_timeout(std::time::Duration::from_secs(2)).map_err(|_|"Cannot configure database")?;
    db.execute_batch("PRAGMA foreign_keys=ON; CREATE TABLE IF NOT EXISTS trusted_device (
      server_id TEXT NOT NULL, device_id TEXT NOT NULL, public_key TEXT NOT NULL,
      label TEXT NOT NULL COLLATE NOCASE,
      PRIMARY KEY(server_id,device_id), UNIQUE(server_id,label)
    ); CREATE TABLE IF NOT EXISTS device_metadata (
      server_id TEXT NOT NULL,device_id TEXT NOT NULL,group_name TEXT NOT NULL DEFAULT '',note TEXT NOT NULL DEFAULT '',favorite INTEGER NOT NULL DEFAULT 0,
      PRIMARY KEY(server_id,device_id), FOREIGN KEY(server_id,device_id) REFERENCES trusted_device(server_id,device_id) ON DELETE CASCADE
    ); CREATE TABLE IF NOT EXISTS host_policy (
      server_id TEXT NOT NULL,device_id TEXT NOT NULL,peer_key TEXT NOT NULL,host_key TEXT NOT NULL,url TEXT NOT NULL,
      display_id INTEGER NOT NULL,display_name TEXT NOT NULL,display_width INTEGER NOT NULL,display_height INTEGER NOT NULL,
      mode TEXT NOT NULL CHECK(mode IN ('view','control')),quality TEXT NOT NULL,
      relay_only INTEGER NOT NULL,extended INTEGER NOT NULL,expires_at INTEGER NOT NULL,
      PRIMARY KEY(server_id,device_id), FOREIGN KEY(server_id,device_id) REFERENCES trusted_device(server_id,device_id) ON DELETE CASCADE
    ); CREATE TABLE IF NOT EXISTS server_profile (
      server_id TEXT PRIMARY KEY, label TEXT NOT NULL COLLATE NOCASE UNIQUE, url TEXT NOT NULL UNIQUE
    ); CREATE TABLE IF NOT EXISTS session_history (
      id INTEGER PRIMARY KEY,server_id TEXT NOT NULL,device_id TEXT NOT NULL,mode TEXT NOT NULL,ended_at INTEGER NOT NULL,outcome TEXT NOT NULL,duration_sec INTEGER NOT NULL
    ); CREATE TABLE IF NOT EXISTS transfer_history (
      id INTEGER PRIMARY KEY,server_id TEXT NOT NULL,device_id TEXT NOT NULL,
      mode TEXT NOT NULL,direction TEXT NOT NULL,ended_at INTEGER NOT NULL,
      outcome TEXT NOT NULL,duration_sec INTEGER NOT NULL,
      done INTEGER,total INTEGER,verified INTEGER NOT NULL,checkpoint INTEGER
    );").map_err(|_|"Cannot initialize trusted devices")?;
    Ok(db)
}
pub(crate) fn database_path(window:&WebviewWindow)->Result<std::path::PathBuf,String>{
    if window.label()!="main"{return Err("Local main window required".into());}
    let dir=window.app_handle().path().app_local_data_dir().map_err(|_|"No app data directory")?;
    std::fs::create_dir_all(&dir).map_err(|_|"Cannot create local app data directory")?;
    Ok(dir.join("trusted-devices.sqlite3"))
}
fn database(window:&WebviewWindow)->Result<Connection,String>{open(&database_path(window)?)} 
pub(crate) fn list(db:&Connection,server:&str)->Result<Vec<TrustedDevice>,String>{
    let server=scope(server)?;
    let mut statement=db.prepare("SELECT d.device_id,d.public_key,d.label,coalesce(m.group_name,''),coalesce(m.note,''),coalesce(m.favorite,0) FROM trusted_device d LEFT JOIN device_metadata m ON d.server_id=m.server_id AND d.device_id=m.device_id WHERE d.server_id=?1 ORDER BY coalesce(m.favorite,0) DESC,coalesce(m.group_name,''),d.label LIMIT 257").map_err(|_|"Cannot read trust records")?;
    let rows=statement.query_map([server],|r|Ok(TrustedDevice{device_id:r.get(0)?,public_key:r.get(1)?,label:r.get(2)?,group_name:r.get(3)?,note:r.get(4)?,favorite:r.get(5)?})).map_err(|_|"Cannot read trust records")?;
    let records=rows.collect::<Result<Vec<_>,_>>().map_err(|_|"Invalid trust record")?;
    if records.len()>256{return Err("Too many trust records".into());}
    for d in &records{if hex(&fingerprint(&canonical_key(&d.public_key)?))!=d.device_id{return Err("Stored device key does not match its fingerprint".into());}}
    Ok(records)
}
fn add(db:&mut Connection,server:&str,id:&str,key:&str,label:&str,confirmed:bool)->Result<(),String>{
    if !confirmed{return Err("Independently verify and explicitly confirm the device key".into());}
    let server=scope(server)?;let key=canonical_key(key)?;
    let device_id=hex(&fingerprint(&key));
    if scope(id)?!=device_id{return Err("Device ID does not match public key".into());}
    let label=label.trim();
    if label.is_empty()||label.chars().count()>64||label.chars().any(char::is_control){return Err("Invalid device name".into());}
    let tx=db.transaction().map_err(|_|"Trust database busy")?;
    let count:u32=tx.query_row("SELECT count(*) FROM trusted_device WHERE server_id=?1",[&server],|r|r.get(0)).map_err(|_|"Cannot count trust records")?;
    if count>=256{return Err("Trust record limit exceeded".into());}
    tx.execute("INSERT INTO trusted_device(server_id,device_id,public_key,label) VALUES(?1,?2,?3,?4)",
        params![server,device_id,hex(&key),label]).map_err(|_|"Device or name already exists. Revoke the old pin before trusting a changed key.")?;
    tx.commit().map_err(|_|"Cannot save trusted device".to_owned())
}
fn remove(db:&Connection,server:&str,id:&str,confirmed:bool)->Result<(),String>{
    if !confirmed{return Err("Confirm removal of the device pin".into());}
    if db.execute("DELETE FROM trusted_device WHERE server_id=?1 AND device_id=?2",params![scope(server)?,scope(id)?]).map_err(|_|"Cannot revoke device pin")?!=1{return Err("Device pin not found".into());}
    Ok(())
}
#[tauri::command]
pub fn trusted_list(window:WebviewWindow,server_id:String)->Result<Vec<TrustedDevice>,String>{list(&database(&window)?,&server_id)}
#[tauri::command]
pub fn trusted_add(window:WebviewWindow,server_id:String,device_id:String,public_key:String,label:String,confirmed:bool)->Result<Vec<TrustedDevice>,String>{
    let mut db=database(&window)?;add(&mut db,&server_id,&device_id,&public_key,&label,confirmed)?;list(&db,&server_id)
}
#[tauri::command]
pub fn trusted_remove(window:WebviewWindow,server_id:String,device_id:String,confirmed:bool)->Result<Vec<TrustedDevice>,String>{
    let db=database(&window)?;remove(&db,&server_id,&device_id,confirmed)?;
    window.state::<crate::lan::RoutedManagers>().revoke_pin(&scope(&server_id)?,&scope(&device_id)?);
    list(&db,&server_id)
}
#[cfg(test)]
mod tests{
    use super::*;
    use remote_ex_security::DeviceIdentity;
    #[test]
    fn transfer_receipts_are_bounded_scoped_and_keep_integrity_separate(){
        let mut db=open(Path::new(":memory:")).unwrap();let server="01".repeat(32);
        let mut receipt=TransferReceipt{device_id:"02".repeat(32),mode:"file".into(),direction:"receive".into(),ended_at:123,outcome:"failed".into(),duration_sec:5,done:Some(7),total:Some(10),verified:false,checkpoint:Some(7)};
        insert_transfer(&mut db,&server,&receipt).unwrap();
        assert_eq!(list_transfers(&db,&server).unwrap(),vec![receipt.clone()]);
        assert!(list_transfers(&db,&"03".repeat(32)).unwrap().is_empty());
        receipt.done=Some(11);assert!(insert_transfer(&mut db,&server,&receipt).is_err());
        receipt.done=Some(10);receipt.checkpoint=None;receipt.verified=true;
        for _ in 0..201{insert_transfer(&mut db,&server,&receipt).unwrap();}
        assert_eq!(list_transfers(&db,&server).unwrap().len(),200);
        assert_eq!(list_transfers(&db,&server).unwrap()[0].outcome,"failed");
    }
    #[test]
    fn alpha2_on_disk_database_survives_brand_upgrade(){
        // Frozen alpha.2 schema from 6a42d6e. This is a disposable on-disk
        // fixture, not a read or migration of the user's actual database.
        const LEGACY:&str="PRAGMA foreign_keys=ON; CREATE TABLE IF NOT EXISTS trusted_device (
          server_id TEXT NOT NULL, device_id TEXT NOT NULL, public_key TEXT NOT NULL,
          label TEXT NOT NULL COLLATE NOCASE,
          PRIMARY KEY(server_id,device_id), UNIQUE(server_id,label)
        ); CREATE TABLE IF NOT EXISTS device_metadata (
          server_id TEXT NOT NULL,device_id TEXT NOT NULL,group_name TEXT NOT NULL DEFAULT '',note TEXT NOT NULL DEFAULT '',favorite INTEGER NOT NULL DEFAULT 0,
          PRIMARY KEY(server_id,device_id), FOREIGN KEY(server_id,device_id) REFERENCES trusted_device(server_id,device_id) ON DELETE CASCADE
        ); CREATE TABLE IF NOT EXISTS host_policy (
          server_id TEXT NOT NULL,device_id TEXT NOT NULL,peer_key TEXT NOT NULL,host_key TEXT NOT NULL,url TEXT NOT NULL,
          display_id INTEGER NOT NULL,display_name TEXT NOT NULL,display_width INTEGER NOT NULL,display_height INTEGER NOT NULL,
          mode TEXT NOT NULL CHECK(mode IN ('view','control')),quality TEXT NOT NULL,
          relay_only INTEGER NOT NULL,extended INTEGER NOT NULL,expires_at INTEGER NOT NULL,
          PRIMARY KEY(server_id,device_id), FOREIGN KEY(server_id,device_id) REFERENCES trusted_device(server_id,device_id) ON DELETE CASCADE
        ); CREATE TABLE IF NOT EXISTS server_profile (
          server_id TEXT PRIMARY KEY, label TEXT NOT NULL COLLATE NOCASE UNIQUE, url TEXT NOT NULL UNIQUE
        ); CREATE TABLE IF NOT EXISTS session_history (
          id INTEGER PRIMARY KEY,server_id TEXT NOT NULL,device_id TEXT NOT NULL,mode TEXT NOT NULL,ended_at INTEGER NOT NULL,outcome TEXT NOT NULL,duration_sec INTEGER NOT NULL
        );";
        let nonce=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir=std::env::temp_dir().join(format!("ex-remote-legacy-db-{}-{nonce}",std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path=dir.join("trusted-devices.sqlite3");
        let server="01".repeat(32);let peer=DeviceIdentity::generate();let id=hex(&peer.fingerprint());let key=hex(&peer.public_key());
        let host=hex(&DeviceIdentity::generate().public_key());let url="wss://legacy.example.org/v1/ws";
        let expires=crate::policy::now().unwrap()+86400;
        {
            let db=Connection::open(&path).unwrap();
            db.execute_batch(LEGACY).unwrap();
            db.execute("INSERT INTO trusted_device(server_id,device_id,public_key,label) VALUES(?1,?2,?3,'Old device')",params![server,id,key]).unwrap();
            db.execute("INSERT INTO device_metadata(server_id,device_id,group_name,note,favorite) VALUES(?1,?2,'Legacy group','Legacy note',1)",params![server,id]).unwrap();
            db.execute("INSERT INTO server_profile(server_id,label,url) VALUES(?1,'Old server',?2)",params![server,url]).unwrap();
            db.execute("INSERT INTO session_history(server_id,device_id,mode,ended_at,outcome,duration_sec) VALUES(?1,?2,'view',123,'passed',45)",params![server,id]).unwrap();
            db.execute("INSERT INTO host_policy(server_id,device_id,peer_key,host_key,url,display_id,display_name,display_width,display_height,mode,quality,relay_only,extended,expires_at)
                VALUES(?1,?2,?3,?4,?5,1,'Legacy display',1920,1080,'view','compat',0,0,?6)",params![server,id,key,host,url,expires]).unwrap();
        }
        // Reopen using current code, preserve all old rows, add the M8
        // transfer-history table without replacing trust or host policy.
        {
            let mut db=open(&path).unwrap();
            let records=list(&db,&server).unwrap();
            assert_eq!(records,vec![TrustedDevice{device_id:id.clone(),public_key:key.clone(),label:"Old device".into(),group_name:"Legacy group".into(),note:"Legacy note".into(),favorite:true}]);
            let saved:(String,String)=db.query_row("SELECT label,url FROM server_profile WHERE server_id=?1",[&server],|r|Ok((r.get(0)?,r.get(1)?))).unwrap();
            assert_eq!(saved,("Old server".into(),url.into()));
            let history:(String,i64,String,i64)=db.query_row("SELECT mode,ended_at,outcome,duration_sec FROM session_history WHERE server_id=?1 AND device_id=?2",params![server,id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).unwrap();
            assert_eq!(history,("view".into(),123,"passed".into(),45));
            assert!(list_transfers(&db,&server).unwrap().is_empty());
            let receipt=TransferReceipt{device_id:id.clone(),mode:"file".into(),direction:"receive".into(),ended_at:124,outcome:"passed".into(),duration_sec:3,done:Some(2),total:Some(2),verified:true,checkpoint:None};
            insert_transfer(&mut db,&server,&receipt).unwrap();
            assert_eq!(list_transfers(&db,&server).unwrap(),vec![receipt]);
            assert_eq!(list(&db,&server).unwrap(),records);
            assert!(list(&db,&"02".repeat(32)).unwrap().is_empty());
        }
        let policy=crate::policy::get(&path,&server,&id).unwrap();
        assert_eq!(policy.peer_key,key);assert_eq!(policy.host_key,host);assert_eq!(policy.expires_at,expires);
        assert_eq!(policy.mode,"view");assert!(!policy.extended&&!policy.relay_only);
        // Reading a saved policy does not activate it, and an expired policy
        // remains stored but is never an accepted current authorization.
        {
            let db=open(&path).unwrap();
            db.execute("UPDATE host_policy SET expires_at=1 WHERE server_id=?1 AND device_id=?2",params![server,id]).unwrap();
        }
        assert!(crate::policy::get(&path,&server,&id).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn scoped_pins_require_confirmation_and_never_silently_replace_keys(){
        let mut db=open(Path::new(":memory:")).unwrap();
        let a=DeviceIdentity::generate();let b=DeviceIdentity::generate();
        let server="01".repeat(32);let id=hex(&a.fingerprint());let key=hex(&a.public_key());
        assert!(add(&mut db,&server,&id,&key,"Work",false).is_err());
        assert!(add(&mut db,&server,&id,&hex(&b.public_key()),"Work",true).is_err());
        add(&mut db,&server,&id,&key,"Work",true).unwrap();
        assert!(add(&mut db,&server,&hex(&b.fingerprint()),&hex(&b.public_key()),"work",true).is_err());
        metadata(&db,&server,&id,"Office","Test note",true).unwrap();
        let devices=list(&db,&server).unwrap();
        assert_eq!(devices[0].device_id,id);assert!(devices[0].favorite);assert_eq!(devices[0].group_name,"Office");
        assert!(rename(&db,&server,&id,&key,"Work","Renamed",false).is_err());
        assert!(rename(&db,&server,&id,&hex(&b.public_key()),"Work","Renamed",true).is_err());
        rename(&db,&server,&id,&key,"Work","Renamed",true).unwrap();
        assert!(rename(&db,&server,&id,&key,"Work","Stale",true).is_err());
        let renamed=list(&db,&server).unwrap();assert_eq!(renamed[0].label,"Renamed");assert_eq!(renamed[0].public_key,key);assert!(renamed[0].favorite);
        assert!(list(&db,&"02".repeat(32)).unwrap().is_empty());
        assert!(remove(&db,&server,&id,false).is_err());
        remove(&db,&server,&id,true).unwrap();assert!(list(&db,&server).unwrap().is_empty());
    }
}

fn metadata(db:&Connection,server:&str,id:&str,group:&str,note:&str,favorite:bool)->Result<(),String>{
    if group.chars().count()>64||note.chars().count()>256||group.chars().chain(note.chars()).any(char::is_control){return Err("Invalid metadata".into());}
    db.execute("INSERT INTO device_metadata(server_id,device_id,group_name,note,favorite) VALUES(?1,?2,?3,?4,?5)
      ON CONFLICT(server_id,device_id) DO UPDATE SET group_name=excluded.group_name,note=excluded.note,favorite=excluded.favorite",
      params![scope(server)?,scope(id)?,group.trim(),note.trim(),favorite]).map_err(|_|"Cannot update trusted device metadata")?;Ok(())
}
#[tauri::command]
pub fn trusted_metadata(window:WebviewWindow,server_id:String,device_id:String,group_name:String,note:String,favorite:bool)->Result<Vec<TrustedDevice>,String>{
    let db=database(&window)?;metadata(&db,&server_id,&device_id,&group_name,&note,favorite)?;list(&db,&server_id)
}
fn rename(db:&Connection,server:&str,id:&str,key:&str,previous:&str,label:&str,confirmed:bool)->Result<(),String>{
    if !confirmed{return Err("Explicit device rename required".into());}
    let server=scope(server)?;let id=scope(id)?;let key=canonical_key(key)?;
    if hex(&fingerprint(&key))!=id{return Err("Device key does not match its fingerprint".into());}
    let label=label.trim();
    if label.is_empty()||label.chars().count()>64||label.chars().any(char::is_control){return Err("Invalid device name".into());}
    if db.execute("UPDATE trusted_device SET label=?1 WHERE server_id=?2 AND device_id=?3 AND public_key=?4 AND label=?5 COLLATE BINARY",
        params![label,server,id,hex(&key),previous]).map_err(|_|"Device name already exists")?!=1{return Err("Device changed; refresh and review again".into());}
    Ok(())
}
#[tauri::command]
pub fn trusted_rename(window:WebviewWindow,server_id:String,device_id:String,public_key:String,previous:String,label:String,confirmed:bool)->Result<Vec<TrustedDevice>,String>{
    let db=database(&window)?;rename(&db,&server_id,&device_id,&public_key,&previous,&label,confirmed)?;list(&db,&server_id)
}
#[derive(Serialize)]
pub struct HistoryEntry{device_id:String,mode:String,ended_at:i64,outcome:String,duration_sec:i64}
pub(crate) fn record_history(path:&Path,server:&str,id:&str,mode:&str,outcome:&str,duration:u64)->Result<(),String>{
    let db=open(path)?;
    if !matches!(mode,"test"|"view"|"control")||!matches!(outcome,"passed"|"failed"|"canceled"){return Err("Invalid history state".into());}
    let time=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|_|"Invalid clock")?.as_secs() as i64;
    db.execute("INSERT INTO session_history(server_id,device_id,mode,ended_at,outcome,duration_sec) VALUES(?1,?2,?3,?4,?5,?6)",params![scope(server)?,scope(id)?,mode,time,outcome,duration.min(i64::MAX as u64) as i64]).map_err(|_|"Cannot record history")?;
    db.execute("DELETE FROM session_history WHERE id IN (SELECT id FROM session_history ORDER BY id DESC LIMIT -1 OFFSET 200)",[]).map_err(|_|"Cannot limit history")?;Ok(())
}
#[tauri::command]
pub fn connection_history(window:WebviewWindow,server_id:String)->Result<Vec<HistoryEntry>,String>{
    let db=database(&window)?;let mut stmt=db.prepare("SELECT device_id,mode,ended_at,outcome,duration_sec FROM session_history WHERE server_id=?1 ORDER BY id DESC LIMIT 200").map_err(|_|"Cannot read history")?;
    let rows=stmt.query_map([scope(&server_id)?],|r|Ok(HistoryEntry{device_id:r.get(0)?,mode:r.get(1)?,ended_at:r.get(2)?,outcome:r.get(3)?,duration_sec:r.get(4)?})).map_err(|_|"Cannot read history")?;
    rows.collect::<Result<Vec<_>,_>>().map_err(|_|"Invalid history".to_owned())
}
#[tauri::command]
pub fn clear_connection_history(window:WebviewWindow,server_id:String,confirmed:bool)->Result<(),String>{
    if !confirmed{return Err("Confirm clearing connection history".into());}
    database(&window)?.execute("DELETE FROM session_history WHERE server_id=?1",[scope(&server_id)?]).map_err(|_|"Cannot clear history")?;Ok(())
}
/// Opt-in transfer receipt. No filenames, paths, content, hashes, keys,
/// authorization, or remote error text. Session outcome and integrity are
/// separate: an ended or canceled session must not imply successful bytes.
#[derive(Debug,Clone,Serialize,PartialEq,Eq)]
pub struct TransferReceipt{
    pub device_id:String,pub mode:String,pub direction:String,pub ended_at:i64,
    pub outcome:String,pub duration_sec:i64,pub done:Option<u64>,pub total:Option<u64>,
    pub verified:bool,pub checkpoint:Option<u64>,
}
fn valid_receipt(r:&TransferReceipt)->bool{
    use remote_ex_desktop_features::exchange::MAX_FILE;
    matches!(r.mode.as_str(),"file"|"directory"|"catalog"|"catalog_batch")
        &&matches!(r.direction.as_str(),"send"|"receive")
        &&matches!(r.outcome.as_str(),"passed"|"failed"|"canceled")
        &&r.ended_at>=0&&(0..=3600).contains(&r.duration_sec)
        &&match (r.done,r.total){(Some(d),Some(t))=>d<=t&&t<=MAX_FILE,(None,None)=>true,_=>false}
        &&r.checkpoint.is_none_or(|v|r.mode=="file"&&r.direction=="receive"&&v>0&&v<=MAX_FILE)
}
fn insert_transfer(db:&mut Connection,server:&str,r:&TransferReceipt)->Result<(),String>{
    if !valid_receipt(r){return Err("Invalid transfer receipt".into());}
    let server=scope(server)?;let id=scope(&r.device_id)?;
    let tx=db.transaction().map_err(|_|"Transfer history database busy")?;
    tx.execute("INSERT INTO transfer_history(server_id,device_id,mode,direction,ended_at,outcome,duration_sec,done,total,verified,checkpoint)
        VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
        params![server,id,r.mode,r.direction,r.ended_at,r.outcome,r.duration_sec,r.done,r.total,r.verified,r.checkpoint]).map_err(|_|"Cannot save transfer history")?;
    tx.execute("DELETE FROM transfer_history WHERE id IN (SELECT id FROM transfer_history ORDER BY id DESC LIMIT -1 OFFSET 200)",[]).map_err(|_|"Cannot bound transfer history")?;
    tx.commit().map_err(|_|"Cannot commit transfer history".into())
}
pub(crate) fn record_transfer(path:&Path,server:&str,mut r:TransferReceipt)->Result<(),String>{
    r.ended_at=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|_|"Invalid clock")?.as_secs() as i64;
    insert_transfer(&mut open(path)?,server,&r)
}
fn list_transfers(db:&Connection,server:&str)->Result<Vec<TransferReceipt>,String>{
    let mut stmt=db.prepare("SELECT device_id,mode,direction,ended_at,outcome,duration_sec,done,total,verified,checkpoint FROM transfer_history WHERE server_id=?1 ORDER BY id DESC LIMIT 200").map_err(|_|"Cannot read transfer history")?;
    let rows=stmt.query_map([scope(server)?],|r|Ok(TransferReceipt{device_id:r.get(0)?,mode:r.get(1)?,direction:r.get(2)?,ended_at:r.get(3)?,outcome:r.get(4)?,duration_sec:r.get(5)?,done:r.get(6)?,total:r.get(7)?,verified:r.get(8)?,checkpoint:r.get(9)?})).map_err(|_|"Cannot read transfer history")?;
    let rows=rows.collect::<Result<Vec<_>,_>>().map_err(|_|"Invalid transfer history")?;
    if rows.iter().any(|r|!valid_receipt(r)||scope(&r.device_id).as_deref()!=Ok(r.device_id.as_str())){return Err("Invalid stored transfer receipt".into());}
    Ok(rows)
}
#[tauri::command]
pub fn transfer_history(window:WebviewWindow,server_id:String)->Result<Vec<TransferReceipt>,String>{list_transfers(&database(&window)?,&server_id)}
#[tauri::command]
pub fn clear_transfer_history(window:WebviewWindow,server_id:String,confirmed:bool)->Result<(),String>{
    if !confirmed{return Err("Confirm clearing transfer history".into());}
    database(&window)?.execute("DELETE FROM transfer_history WHERE server_id=?1",[scope(&server_id)?]).map_err(|_|"Cannot clear transfer history")?;Ok(())
}
#[tauri::command]
pub fn invitation_create(window:WebviewWindow,url:String,server_id:String,public_key:String,mode:String)->Result<String,String>{
    if window.label()!="main"{return Err("Local main window required".into());}
    remote_ex_desktop_features::invitation::Invitation::create(&url,&server_id,&public_key,&mode)?.encode()
}
#[tauri::command]
pub fn invitation_parse(window:WebviewWindow,code:String)->Result<remote_ex_desktop_features::invitation::Invitation,String>{
    if window.label()!="main"{return Err("Local main window required".into());}
    remote_ex_desktop_features::invitation::Invitation::decode(code.trim())
}
