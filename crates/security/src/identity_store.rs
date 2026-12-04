//! Explicit persistent identity storage. Never replace an unreadable key,
//! silently fall back to a temporary identity or expose a seed to a webview.
use super::{DeviceIdentity, SigningKey};
use zeroize::Zeroizing;

/// Slot zero keeps the original M2 credential, so upgrades never silently
/// regenerate the established device ID. Extra slots are independent devices.
pub fn credential_name(slot:u8)->Result<&'static str,String>{
    match slot{0=>Ok("device-signing-v1"),1=>Ok("device-signing-slot2-v1"),2=>Ok("device-signing-slot3-v1"),_=>Err("Invalid device identity slot".into())}
}
pub trait SecretStore {
    fn load(&self) -> Result<Option<Zeroizing<Vec<u8>>>, String>;
    /// The caller must hold an exclusive creation lock. Never overwrite an
    /// existing credential. Re-read and verify after writing.
    fn create(&self, seed: &[u8;32]) -> Result<(), String>;
}

/// Import an exact seed held by a trusted native storage owner. Does not
/// generate, persist, export or enroll an identity.
pub fn decode_seed(seed: &[u8]) -> Result<DeviceIdentity, String> {
    let bytes: &[u8;32] = seed.try_into().map_err(|_| "Invalid stored identity length")?;
    if *bytes == [0;32] { return Err("Invalid stored identity".into()); }
    Ok(DeviceIdentity(SigningKey::from_bytes(bytes)))
}
pub fn load_or_create(store: &impl SecretStore) -> Result<DeviceIdentity, String> {
    if let Some(seed) = store.load()? { return decode_seed(&seed); }
    let id = DeviceIdentity::generate();
    let seed = Zeroizing::new(id.0.to_bytes());
    store.create(&seed)?;
    let saved = store.load()?.ok_or("Identity not persisted")?;
    let confirmed = decode_seed(&saved)?;
    if confirmed.public_key() != id.public_key() { return Err("Stored identity changed during creation".into()); }
    Ok(confirmed)
}

/// Separate per-device password verifier credential. Never use the identity
/// seed slot or any user-supplied storage name for password records.
pub fn password_credential_name(slot:u8)->Result<&'static str,String>{
    match slot{0=>Ok("host-password-record-v1"),1=>Ok("host-password-slot2-v1"),2=>Ok("host-password-slot3-v1"),_=>Err("Invalid device identity slot".into())}
}
const MAX_LOCAL_RECORD:usize=2048;
#[cfg(all(feature="native-vault", any(target_os="windows",target_os="macos")))]
pub mod native {
    use super::*;
    use fs2::FileExt;
    use std::fs::OpenOptions;
    struct Vault(keyring::Entry);
    impl SecretStore for Vault {
        fn load(&self) -> Result<Option<Zeroizing<Vec<u8>>>, String> {
            match self.0.get_secret() {
                Ok(seed) => Ok(Some(Zeroizing::new(seed))),
                Err(keyring::Error::NoEntry) => Ok(None),
                Err(_) => Err("Cannot read the system device identity credential".into()),
            }
        }
        fn create(&self, seed: &[u8;32]) -> Result<(), String> {
            if self.load()?.is_some() { return Err("Device identity already exists".into()); }
            self.0.set_secret(seed).map_err(|_| "Cannot save the system device identity credential".into())
        }
    }
    fn with_vault<T>(name:&str,f:impl FnOnce(Vault)->Result<T,String>)->Result<T,String>{
        let dir = dirs::data_local_dir().ok_or("No per-user data directory")?.join("Remote EX");
        std::fs::create_dir_all(&dir).map_err(|_| "Cannot create identity lock directory")?;
        let lock = OpenOptions::new().read(true).write(true).create(true).truncate(false)
            .open(dir.join("identity.lock")).map_err(|_| "Cannot open identity lock")?;
        lock.try_lock_exclusive().map_err(|_| "Another EX Remote instance is opening its identity")?;
        let vault = Vault(keyring::Entry::new("com.xzcode.remoteex", name)
            .map_err(|_| "Cannot access the system credential store")?);
        let result=f(vault);
        let _=FileExt::unlock(&lock);result
    }
    /// Explicitly requested storage; never fall back to an ephemeral identity.
    pub fn open()->Result<DeviceIdentity,String>{open_slot(0)}
    pub fn open_slot(slot:u8)->Result<DeviceIdentity,String>{
        with_vault(credential_name(slot)?,|vault|load_or_create(&vault))
    }
    pub fn load_password_record(slot:u8)->Result<Option<Zeroizing<Vec<u8>>>,String>{
        with_vault(password_credential_name(slot)?,|vault|{
            let value=vault.load()?;
            if value.as_ref().is_some_and(|v|v.is_empty()||v.len()>MAX_LOCAL_RECORD){return Err("Invalid local password record".into());}
            Ok(value)
        })
    }
    pub fn save_password_record(slot:u8,record:&[u8])->Result<(),String>{
        if record.is_empty()||record.len()>MAX_LOCAL_RECORD{return Err("Invalid local password record".into());}
        with_vault(password_credential_name(slot)?,|vault|{
            vault.0.set_secret(record).map_err(|_|"Cannot save local password record")?;
            let saved=vault.load()?.ok_or("Local password record was not saved")?;
            if saved.as_slice()!=record{return Err("Local password record verification failed".into());}Ok(())
        })
    }
    pub fn delete_password_record(slot:u8)->Result<(),String>{
        with_vault(password_credential_name(slot)?,|vault|{
            match vault.0.delete_credential(){
                Ok(())|Err(keyring::Error::NoEntry)=>Ok(()),
                Err(_)=>Err("Cannot remove local password record".into()),
            }
        })
    }
}

/// Linux's explicit local store is a dedicated mode-0700 directory and
/// mode-0600 files, NOT encrypted storage. Do not imply Secret Service/TPM
/// protection. Cooperating processes use the same lock; no symlinks or
/// hard-linked credentials are accepted and writes are atomic.
#[cfg(all(feature="native-vault",target_os="linux"))]
pub mod native {
    use super::*;
    use fs2::FileExt;
    use rustix::fs::{open as open_file,Mode,OFlags};
    use std::{fs::{self,File,DirBuilder},io::{Read,Write},os::unix::fs::{DirBuilderExt,MetadataExt},path::{Path,PathBuf}};
    fn uid()->u32{rustix::process::geteuid().as_raw()}
    fn private_dir(dir:&Path)->Result<(),String>{
        DirBuilder::new().recursive(true).mode(0o700).create(dir).map_err(|_|"Cannot create private EX Remote storage")?;
        let meta=fs::symlink_metadata(dir).map_err(|_|"Cannot inspect private storage")?;
        if !meta.is_dir()||meta.file_type().is_symlink()||meta.uid()!=uid()||meta.mode()&0o077!=0{return Err("EX Remote storage must be an owned private directory (0700)".into());}
        Ok(())
    }
    fn checked_file(file:&File,limit:u64)->Result<(),String>{
        let m=file.metadata().map_err(|_|"Cannot inspect private credential")?;
        if !m.is_file()||m.uid()!=uid()||m.mode()&0o077!=0||m.nlink()!=1||m.len()>limit{
            return Err("Invalid private EX Remote credential file".into());
        }
        Ok(())
    }
    fn read_record(path:&Path,limit:usize)->Result<Option<Zeroizing<Vec<u8>>>,String>{
        let fd=match open_file(path,OFlags::RDONLY|OFlags::NOFOLLOW|OFlags::CLOEXEC|OFlags::NONBLOCK,Mode::empty()){
            Ok(fd)=>fd,Err(rustix::io::Errno::NOENT)=>return Ok(None),Err(_)=>return Err("Cannot open private EX Remote credential".into()),
        };
        let file=File::from(fd);checked_file(&file,limit as u64)?;
        let mut value=Zeroizing::new(Vec::new());file.take((limit+1)as u64).read_to_end(&mut value).map_err(|_|"Cannot read private EX Remote credential")?;
        if value.is_empty()||value.len()>limit{return Err("Invalid private EX Remote credential size".into());}Ok(Some(value))
    }
    fn write_record(dir:&Path,path:&Path,record:&[u8],replace:bool)->Result<(),String>{
        if record.is_empty()||record.len()>MAX_LOCAL_RECORD{return Err("Invalid private credential size".into());}
        let mut tmp=tempfile::NamedTempFile::new_in(dir).map_err(|_|"Cannot stage private credential")?;
        tmp.write_all(record).and_then(|_|tmp.as_file().sync_all()).map_err(|_|"Cannot write private credential")?;
        checked_file(tmp.as_file(),MAX_LOCAL_RECORD as u64)?;
        if replace{
            // Refuse any existing malformed/unowned credential instead of
            // silently replacing it; explicit deletion is the recovery path.
            let _=read_record(path,MAX_LOCAL_RECORD)?;
            tmp.persist(path).map_err(|_|"Cannot replace private credential")?;
        }else{tmp.persist_noclobber(path).map_err(|_|"Cannot create private credential")?;}
        File::open(dir).and_then(|f|f.sync_all()).map_err(|_|"Cannot sync private storage")?;
        let saved=read_record(path,MAX_LOCAL_RECORD)?.ok_or("Credential missing after write")?;
        if saved.as_slice()!=record{return Err("Private credential verification failed".into());}Ok(())
    }
    fn root()->Result<PathBuf,String>{
        Ok(dirs::data_local_dir().ok_or("No per-user data directory")?.join("EX Remote").join("private-v1"))
    }
    fn with_lock<T>(dir:&Path,f:impl FnOnce()->Result<T,String>)->Result<T,String>{
        private_dir(dir)?;
        let fd=open_file(dir.join("credentials.lock"),OFlags::RDWR|OFlags::CREATE|OFlags::NOFOLLOW|OFlags::CLOEXEC|OFlags::NONBLOCK,Mode::RUSR|Mode::WUSR)
            .map_err(|_|"Cannot open private credential lock")?;
        let lock=File::from(fd);checked_file(&lock,0)?;
        lock.try_lock_exclusive().map_err(|_|"Another EX Remote instance is accessing local credentials")?;
        let result=f();let _=FileExt::unlock(&lock);result
    }
    struct Vault<'a>{dir:&'a Path,path:PathBuf}
    impl SecretStore for Vault<'_>{
        fn load(&self)->Result<Option<Zeroizing<Vec<u8>>>,String>{read_record(&self.path,32)}
        fn create(&self,seed:&[u8;32])->Result<(),String>{write_record(self.dir,&self.path,seed,false)}
    }
    fn identity_at(dir:&Path,slot:u8)->Result<DeviceIdentity,String>{
        let path=dir.join(credential_name(slot)?);with_lock(dir,||load_or_create(&Vault{dir,path}))
    }
    pub fn open()->Result<DeviceIdentity,String>{open_slot(0)}
    pub fn open_slot(slot:u8)->Result<DeviceIdentity,String>{identity_at(&root()?,slot)}
    pub fn load_password_record(slot:u8)->Result<Option<Zeroizing<Vec<u8>>>,String>{
        let dir=root()?;let path=dir.join(password_credential_name(slot)?);
        with_lock(&dir,||read_record(&path,MAX_LOCAL_RECORD))
    }
    pub fn save_password_record(slot:u8,record:&[u8])->Result<(),String>{
        let dir=root()?;let path=dir.join(password_credential_name(slot)?);
        with_lock(&dir,||write_record(&dir,&path,record,true))
    }
    pub fn delete_password_record(slot:u8)->Result<(),String>{
        let dir=root()?;let path=dir.join(password_credential_name(slot)?);
        with_lock(&dir,||{
            match fs::remove_file(path){Ok(())=>{},Err(e) if e.kind()==std::io::ErrorKind::NotFound=>{},Err(_)=>return Err("Cannot remove private password record".into())}
            File::open(&dir).and_then(|f|f.sync_all()).map_err(|_|"Cannot sync private storage".into())
        })
    }
    #[cfg(test)]mod tests{
        use super::*;
        use std::os::unix::fs::{PermissionsExt,symlink};
        #[test]fn private_linux_identity_roundtrip_and_refusal(){
            let tmp=tempfile::tempdir().unwrap();let dir=tmp.path().join("private");
            let a=identity_at(&dir,0).unwrap();let b=identity_at(&dir,0).unwrap();assert_eq!(a.fingerprint(),b.fingerprint());
            let path=dir.join(credential_name(0).unwrap());
            assert_eq!(fs::metadata(&path).unwrap().mode()&0o777,0o600);
            fs::set_permissions(&path,fs::Permissions::from_mode(0o644)).unwrap();assert!(identity_at(&dir,0).is_err());
            fs::remove_file(&path).unwrap();symlink(dir.join("nonexistent"),&path).unwrap();assert!(identity_at(&dir,0).is_err());
            fs::remove_file(&path).unwrap();fs::set_permissions(&dir,fs::Permissions::from_mode(0o755)).unwrap();assert!(identity_at(&dir,0).is_err());
        }
        #[test]fn private_record_replace_and_bad_file(){
            let tmp=tempfile::tempdir().unwrap();let dir=tmp.path().join("private");let path=dir.join("record");
            with_lock(&dir,||write_record(&dir,&path,b"fixture",true)).unwrap();
            assert_eq!(read_record(&path,MAX_LOCAL_RECORD).unwrap().unwrap().as_slice(),b"fixture");
            with_lock(&dir,||write_record(&dir,&path,b"rotated",true)).unwrap();
            assert_eq!(read_record(&path,MAX_LOCAL_RECORD).unwrap().unwrap().as_slice(),b"rotated");
            fs::set_permissions(&path,fs::Permissions::from_mode(0o644)).unwrap();
            assert!(with_lock(&dir,||write_record(&dir,&path,b"refused",true)).is_err());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    #[derive(Default)]
    struct Memory(RefCell<Option<Vec<u8>>>);
    impl SecretStore for Memory {
        fn load(&self) -> Result<Option<Zeroizing<Vec<u8>>>,String>{
            Ok(self.0.borrow().clone().map(Zeroizing::new))
        }
        fn create(&self, seed:&[u8;32])->Result<(),String>{
            let mut s=self.0.borrow_mut();
            if s.is_some(){return Err("already exists".into());}
            *s=Some(seed.to_vec());Ok(())
        }
    }
    #[test]
    fn stable_credential_names_and_slot_bounds(){
        assert_eq!(credential_name(0).unwrap(),"device-signing-v1");
        assert_ne!(credential_name(0).unwrap(),credential_name(1).unwrap());
        assert_ne!(credential_name(1).unwrap(),credential_name(2).unwrap());
        assert!(credential_name(3).is_err());
    }
    #[test]
    fn same_identity_across_loads_and_corruption_fails_closed(){
        let store=Memory::default();
        let a=load_or_create(&store).unwrap();
        let b=load_or_create(&store).unwrap();
        assert_eq!(a.fingerprint(),b.fingerprint());
        *store.0.borrow_mut()=Some(vec![0;32]);
        assert!(load_or_create(&store).is_err());
        assert_eq!(store.0.borrow().as_deref(),Some([0u8;32].as_slice()));
    }
}
