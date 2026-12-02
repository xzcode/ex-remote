//! Native Android identity boundary. This library contains no JavaScript
//! bridge, generic signing interface, storage path input or network entrypoint.
use remote_ex_security::{identity_store::decode_seed,verify_controller_registration,verify_registration,DeviceIdentity};
use remote_ex_rendezvous_client::mobile_controller::{MobileProfile,ReviewedController};
use zeroize::Zeroizing;

mod session;

const SEED_LEN:usize=32;
const INFO_LEN:usize=64;

fn public_info(seed:&[u8])->Result<[u8;INFO_LEN],String>{
    let identity=decode_seed(seed)?;
    let mut out=[0;INFO_LEN];
    out[..32].copy_from_slice(&identity.public_key());
    out[32..].copy_from_slice(&identity.fingerprint());
    Ok(out)
}

/// Called only by the fixed JNI wrapper, with separate valid local buffers.
/// No raw signature or seed is returned. Bounds are checked before accessing
/// either pointer. The owner must provide readable/writable nonaliasing
/// buffers of the stated lengths for the duration of this call.
///
/// # Safety
/// Valid nonaliasing pointers to exactly 32 input and 64 output bytes.
#[no_mangle]
pub unsafe extern "C" fn rex_android_public_info(seed:*const u8,seed_len:usize,out:*mut u8,out_len:usize)->i32{
    if seed.is_null()||out.is_null()||seed_len!=SEED_LEN||out_len!=INFO_LEN{return 0;}
    // A separate zeroizing native copy, never an owned JNI reference.
    let mut copy=Zeroizing::new([0u8;SEED_LEN]);
    unsafe{std::ptr::copy_nonoverlapping(seed,copy.as_mut_ptr(),SEED_LEN);}
    match public_info(copy.as_ref()){
        Ok(info)=>{unsafe{std::ptr::copy_nonoverlapping(info.as_ptr(),out,INFO_LEN);}1},
        Err(_)=>0,
    }
}

/// Fixed offline native compatibility check. Generated identities are
/// disposable, no network connection, registration or permission is started.
fn probe()->bool{
    let a=DeviceIdentity::generate();let b=DeviceIdentity::generate();
    let server=[7;32];let challenge=[9;32];
    let proof=a.sign_controller_registration(&server,&challenge);
    verify_controller_registration(&a.public_key(),&server,&challenge,&proof)
        && !verify_registration(&a.public_key(),&server,&challenge,&proof)
        && ReviewedController::new("wss://localhost/v1/ws",server,&a,b.public_key(),MobileProfile::View,false,true).is_ok()
        && ReviewedController::new("wss://localhost/v1/ws",server,&a,b.public_key(),MobileProfile::View,false,false).is_err()
}

#[no_mangle]
pub extern "C" fn rex_android_probe()->i32{if probe(){1}else{0}}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn fixed_seed_is_stable_and_only_public_material_returned(){
        let seed=[42u8;32];
        let expected=decode_seed(&seed).unwrap();
        let info=public_info(&seed).unwrap();
        assert_eq!(&info[..32],&expected.public_key());assert_eq!(&info[32..],&expected.fingerprint());
        assert_eq!(info,public_info(&seed).unwrap());
        assert!(public_info(&[0;32]).is_err());assert!(public_info(&seed[..31]).is_err());
        assert_ne!(info,public_info(&[43;32]).unwrap());
    }
    #[test]fn ffi_exact_bounds_and_native_probe(){
        let seed=[42u8;32];let mut out=[0u8;64];
        unsafe{
            assert_eq!(rex_android_public_info(seed.as_ptr(),31,out.as_mut_ptr(),64),0);
            assert_eq!(rex_android_public_info(seed.as_ptr(),32,out.as_mut_ptr(),63),0);
            assert_eq!(rex_android_public_info(std::ptr::null(),32,out.as_mut_ptr(),64),0);
            assert_eq!(rex_android_public_info(seed.as_ptr(),32,std::ptr::null_mut(),64),0);
            assert_eq!(out,[0;64]);
            assert_eq!(rex_android_public_info(seed.as_ptr(),32,out.as_mut_ptr(),64),1);
        }
        assert_eq!(out,public_info(&seed).unwrap());assert_eq!(rex_android_probe(),1);
    }
}
