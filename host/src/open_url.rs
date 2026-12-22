#[cfg(windows)]
pub fn open(url: &str) -> Result<(), String> {
    if !url.starts_with("https://discord.com/oauth2/authorize?") { return Err("Only the trusted Discord OAuth URL may be opened.".into()); }
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let operation: Vec<u16> = "open".encode_utf16().chain(std::iter::once(0)).collect();
    let target: Vec<u16> = url.encode_utf16().chain(std::iter::once(0)).collect();
    let result = unsafe { ShellExecuteW(std::ptr::null_mut(), operation.as_ptr(), target.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL) };
    if (result as isize) <= 32 { Err(format!("Windows could not open the browser (ShellExecuteW={}).", result as isize)) } else { Ok(()) }
}

#[cfg(not(windows))]
pub fn open(_url: &str) -> Result<(), String> {
    Err("Opening the system browser is supported in the Windows Haven app.".into())
}

#[cfg(windows)]
pub fn open_folder(path: &std::path::Path) -> Result<(), String> {
    let folder = path.canonicalize().map_err(|e| format!("Cannot open selected server folder: {e}"))?;
    if !folder.is_dir() { return Err("Selected server path is not a folder.".into()); }
    std::process::Command::new("explorer.exe").arg(folder).spawn().map(|_| ()).map_err(|e| format!("Could not open File Explorer: {e}"))
}

#[cfg(not(windows))]
pub fn open_folder(_path: &std::path::Path) -> Result<(), String> {
    Err("Opening the selected server folder in File Explorer is supported on Windows.".into())
}

#[cfg(windows)]
pub fn open_file(root: &std::path::Path, relative: &str) -> Result<(), String> {
    let base = root.canonicalize().map_err(|e| format!("Server folder is unavailable: {e}"))?;
    let file = base.join(relative).canonicalize().map_err(|e| format!("File does not exist or cannot be opened: {e}"))?;
    if !file.starts_with(&base) || !file.is_file() { return Err("The selected file is outside the server folder or is not a regular file.".into()); }
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let operation: Vec<u16> = "open".encode_utf16().chain(std::iter::once(0)).collect();
    let target: Vec<u16> = file.to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
    let result = unsafe { ShellExecuteW(std::ptr::null_mut(), operation.as_ptr(), target.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL) };
    if (result as isize) <= 32 { Err(format!("Windows could not open this file (ShellExecuteW={}).", result as isize)) } else { Ok(()) }
}

#[cfg(not(windows))]
pub fn open_file(_root: &std::path::Path, _relative: &str) -> Result<(), String> {
    Err("Opening a file with its associated desktop application is supported in the Windows Haven app.".into())
}
