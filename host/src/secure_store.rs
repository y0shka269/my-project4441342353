//! Windows user-scoped DPAPI storage for OAuth refresh credentials.
#[cfg(windows)]
pub fn save(bytes: &[u8]) -> Result<(), String> {
    use std::{fs, path::PathBuf};
    use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::{CryptProtectData, CRYPT_INTEGER_BLOB}};
    let local = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is unavailable")?;
    let path = PathBuf::from(local).join("Haven").join("discord-session.bin");
    if let Some(parent) = path.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
    let mut input = CRYPT_INTEGER_BLOB { cbData: bytes.len().try_into().map_err(|_| "Credential is too large")?, pbData: bytes.as_ptr() as *mut u8 };
    let mut output = CRYPT_INTEGER_BLOB::default();
    let ok = unsafe { CryptProtectData(&mut input, std::ptr::null(), std::ptr::null(), std::ptr::null(), std::ptr::null(), 1, &mut output) };
    if ok == 0 { return Err("Windows DPAPI could not protect the Discord session".into()); }
    let encrypted = unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) }.to_vec();
    unsafe { LocalFree(output.pbData.cast()); }
    fs::write(path, encrypted).map_err(|e| e.to_string())
}

#[cfg(windows)]
pub fn load() -> Result<Vec<u8>, String> {
    use std::{fs, path::PathBuf};
    use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::{CryptUnprotectData, CRYPT_INTEGER_BLOB}};
    let local = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is unavailable")?;
    let path = PathBuf::from(local).join("Haven").join("discord-session.bin");
    let encrypted = fs::read(path).map_err(|e| e.to_string())?;
    let mut input = CRYPT_INTEGER_BLOB { cbData: encrypted.len().try_into().map_err(|_| "Credential file is too large")?, pbData: encrypted.as_ptr() as *mut u8 };
    let mut output = CRYPT_INTEGER_BLOB::default();
    let ok = unsafe { CryptUnprotectData(&mut input, std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), std::ptr::null(), 1, &mut output) };
    if ok == 0 { return Err("Windows DPAPI could not restore the Discord session for this Windows user".into()); }
    let bytes = unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) }.to_vec();
    unsafe { LocalFree(output.pbData.cast()); }
    Ok(bytes)
}

#[cfg(windows)]
pub fn clear() -> Result<(), String> {
    use std::{fs, path::PathBuf};
    let path = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is unavailable")?).join("Haven").join("discord-session.bin");
    match fs::remove_file(path) { Ok(()) => Ok(()), Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()), Err(e) => Err(e.to_string()) }
}

#[cfg(not(windows))]
pub fn save(_: &[u8]) -> Result<(), String> { Err("Secure Discord sessions are only persisted in the Windows app".into()) }
#[cfg(not(windows))]
pub fn load() -> Result<Vec<u8>, String> { Err("No saved Discord session".into()) }
#[cfg(not(windows))]
pub fn clear() -> Result<(), String> { Ok(()) }
