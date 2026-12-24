//! Chuyen file/thu muc vao Thung rac Windows (co the khoi phuc) — khong bao gio xoa vinh vien.
use anyhow::{bail, Result};
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

pub fn to_recycle_bin(p: &Path) -> Result<()> {
    use windows::Win32::UI::Shell::{SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FO_DELETE, SHFILEOPSTRUCTW};
    if !p.is_absolute() || !p.exists() {
        bail!("đường dẫn không hợp lệ");
    }
    // chuoi ket thuc bang 2 ky tu 0
    let from: Vec<u16> = p.as_os_str().encode_wide().chain([0, 0]).collect();
    let mut op = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: windows::core::PCWSTR(from.as_ptr()),
        fFlags: (FOF_ALLOWUNDO.0 | FOF_NOCONFIRMATION.0 | FOF_SILENT.0 | FOF_NOERRORUI.0) as u16,
        ..Default::default()
    };
    let r = unsafe { SHFileOperationW(&mut op) };
    if r != 0 || op.fAnyOperationsAborted.as_bool() {
        bail!("Windows từ chối (mã {r})");
    }
    if p.exists() {
        bail!("vẫn còn sau khi chuyển");
    }
    Ok(())
}
