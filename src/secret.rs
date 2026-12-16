//! Bi mat (cookie Zalo, khoa HMAC, khoa ma hoa tin group) duoc ma hoa bang Windows DPAPI:
//! chi dung tai khoan Windows nay tren may nay moi giai ma duoc. Khong sync len NAS.
//! macOS: AES-256-GCM voi khoa chinh trong Keychain (os::portable).

use anyhow::{bail, Result};
use std::path::Path;
#[cfg(windows)]
pub use dpapi::{protect, unprotect};
#[cfg(not(windows))]
pub use crate::os::portable::{protect, unprotect};

#[cfg(windows)]
mod dpapi {
use anyhow::{bail, Result};
use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Security::Cryptography::{
    CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
};

fn blob(data: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 }
}

pub fn protect(data: &[u8]) -> Result<Vec<u8>> {
    let input = blob(data);
    let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
    // SAFETY: input points to a live slice; out is filled by the API and freed with LocalFree.
    let ok = unsafe {
        CryptProtectData(&input, std::ptr::null(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out)
    };
    if ok == 0 {
        bail!("DPAPI protect that bai");
    }
    let v = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec() };
    unsafe { LocalFree(out.pbData as _) };
    Ok(v)
}

pub fn unprotect(data: &[u8]) -> Result<Vec<u8>> {
    let input = blob(data);
    let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
    let ok = unsafe {
        CryptUnprotectData(&input, std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out)
    };
    if ok == 0 {
        bail!("DPAPI unprotect that bai (file bi mat cua tai khoan/may khac?)");
    }
    let v = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec() };
    unsafe { LocalFree(out.pbData as _) };
    Ok(v)
}
}

pub fn write(path: &Path, plain: &[u8]) -> Result<()> {
    crate::paths::write_atomic(path, &protect(plain)?)?;
    Ok(())
}

pub fn read(path: &Path) -> Result<Vec<u8>> {
    unprotect(&std::fs::read(path)?)
}

/// Khoa ngau nhien 32 byte, tao 1 lan, luu bang DPAPI.
pub fn key32(name: &str) -> Result<[u8; 32]> {
    let p = crate::paths::secrets().join(format!("{name}.key"));
    if p.exists() {
        let v = read(&p)?;
        if v.len() == 32 {
            let mut k = [0u8; 32];
            k.copy_from_slice(&v);
            return Ok(k);
        }
        bail!("khoa {name} hong");
    }
    let k: [u8; 32] = rand::random();
    write(&p, &k)?;
    Ok(k)
}

#[cfg(test)]
mod tests {
    #[test]
    fn dpapi_roundtrip() {
        let b = super::protect(b"xin chao").unwrap();
        assert_ne!(b, b"xin chao");
        assert_eq!(super::unprotect(&b).unwrap(), b"xin chao");
    }
}
