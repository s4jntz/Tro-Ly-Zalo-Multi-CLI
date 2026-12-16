//! Trang thai cua Primary Claude, daemon tu biet tai may (khong ping ra ngoai):
//! - Thuc cho: tien trinh `agentbot wait` con song (waiter.pid)
//! - Ban: vua giao 1 tin cho Primary, chua chay lai lenh cho (primary.busy < 3 phut)
//! - Ngu: con lai -> Antigravity truc thay

use std::path::PathBuf;
#[cfg(windows)]
use windows_sys::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
#[cfg(windows)]
use windows_sys::Win32::System::Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

pub const BUSY_LEASE_SECS: u64 = 180;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Primary {
    Armed,
    Busy,
    Asleep,
}

impl Primary {
    pub fn label(self) -> &'static str {
        match self {
            Primary::Armed => "đang thức chờ",
            Primary::Busy => "đang bận xử lý",
            Primary::Asleep => "đang ngủ",
        }
    }
}

pub fn waiter_pid_file() -> PathBuf {
    crate::paths::state().join("waiter.pid")
}
pub fn busy_file() -> PathBuf {
    crate::paths::state().join("primary.busy")
}

#[cfg(not(windows))]
pub fn process_alive(pid: u32) -> bool {
    crate::os::portable::process_alive(pid)
}

#[cfg(windows)]
pub fn process_alive(pid: u32) -> bool {
    // SAFETY: OpenProcess/GetExitCodeProcess/CloseHandle on a handle we own.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return false;
        }
        let mut code: u32 = 0;
        let ok = GetExitCodeProcess(h, &mut code);
        CloseHandle(h);
        ok != 0 && code == STILL_ACTIVE as u32
    }
}

/// Tien trinh `pid` con chay VA dung la agentbot.exe / DCB.exe (PID cu co the da bi tien trinh khac dung lai)
#[cfg(not(windows))]
pub fn process_is_ours(pid: u32) -> bool {
    if !process_alive(pid) {
        return false;
    }
    let name = crate::os::portable::process_name(pid);
    let stem = std::path::Path::new(&name).file_stem().and_then(|s| s.to_str()).unwrap_or("").to_lowercase();
    stem.starts_with("agentbot") || stem.starts_with("dcb")
}

#[cfg(windows)]
pub fn process_is_ours(pid: u32) -> bool {
    use windows_sys::Win32::System::Threading::QueryFullProcessImageNameW;
    if !process_alive(pid) {
        return false;
    }
    // SAFETY: handle cua minh, bo dem du dai, dong handle truoc khi tra ve
    let name = unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return false;
        }
        let mut buf = [0u16; 1024];
        let mut n = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut n);
        CloseHandle(h);
        if ok == 0 {
            return false;
        }
        String::from_utf16_lossy(&buf[..n as usize])
    };
    let stem = std::path::Path::new(&name).file_stem().and_then(|s| s.to_str()).unwrap_or("").to_lowercase();
    stem == "agentbot" || stem == "dcb" || stem.starts_with("agentbot") || stem.starts_with("dcb")
}

pub fn primary() -> Primary {
    if let Ok(s) = std::fs::read_to_string(waiter_pid_file()) {
        if let Ok(pid) = s.trim().parse::<u32>() {
            if process_alive(pid) {
                return Primary::Armed;
            }
        }
    }
    if let Ok(meta) = std::fs::metadata(busy_file()) {
        if let Ok(m) = meta.modified() {
            if m.elapsed().map(|e| e.as_secs() < BUSY_LEASE_SECS).unwrap_or(false) {
                return Primary::Busy;
            }
        }
    }
    Primary::Asleep
}

pub fn mark_busy() {
    let _ = crate::paths::write_atomic(&busy_file(), chrono::Local::now().to_rfc3339().as_bytes());
}
pub fn clear_busy() {
    let _ = std::fs::remove_file(busy_file());
}
