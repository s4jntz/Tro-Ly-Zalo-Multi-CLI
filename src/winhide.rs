//! An cua so cac app agent (Claude Desktop, Antigravity) khoi man hinh, taskbar va Alt+Tab.
//! App van chay binh thuong (Primary van nhan viec). DCB nho cac cua so da an de hien lai,
//! va khi DCB thoat se hien lai het (khong de anh "mat" app).

use std::{collections::HashMap, sync::Mutex};

use windows_sys::Win32::{
    Foundation::{CloseHandle, BOOL, HWND, LPARAM},
    System::{
        Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS},
        Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION},
    },
    UI::WindowsAndMessaging::{
        EnumWindows, GetWindow, GetWindowLongW, GetWindowTextLengthW, GetWindowThreadProcessId, IsWindow, IsWindowVisible, ShowWindow, GWL_EXSTYLE, GW_OWNER, SW_HIDE, SW_SHOWNA,
        WS_EX_TOOLWINDOW,
    },
};

/// (id, ten hien thi)
pub const APPS: &[(&str, &str)] = &[("claude-desktop", "Claude Desktop (Primary)"), ("antigravity", "Antigravity")];

pub(crate) fn image_path(pid: u32) -> String {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return String::new();
        }
        let mut buf = [0u16; 1024];
        let mut n = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut n);
        CloseHandle(h);
        if ok == 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..n as usize]).to_lowercase()
    }
}

/// app nao so huu tien trinh co duong dan nay
fn app_of_path(p: &str) -> Option<&'static str> {
    if p.ends_with("\\claude.exe") && p.contains("\\windowsapps\\claude_") {
        Some("claude-desktop") // chi app Desktop, KHONG phai Claude CLI
    } else if p.ends_with("\\antigravity.exe") {
        Some("antigravity")
    } else {
        None
    }
}

struct Found {
    hwnd: HWND,
    app: &'static str,
    visible: bool,
}

unsafe extern "system" fn enum_cb(h: HWND, l: LPARAM) -> BOOL {
    let out = &mut *(l as *mut Vec<(HWND, u32)>);
    let mut pid = 0u32;
    GetWindowThreadProcessId(h, &mut pid);
    out.push((h, pid));
    1
}

/// Cua so chinh (top-level, co tieu de, khong phai tool window) cua cac app agent
fn app_windows() -> Vec<Found> {
    let mut all: Vec<(HWND, u32)> = vec![];
    unsafe {
        EnumWindows(Some(enum_cb), &mut all as *mut _ as LPARAM);
    }
    let mut cache: HashMap<u32, Option<&'static str>> = HashMap::new();
    let mut out = vec![];
    for (h, pid) in all {
        let app = *cache.entry(pid).or_insert_with(|| app_of_path(&image_path(pid)));
        let Some(app) = app else { continue };
        unsafe {
            if !GetWindow(h, GW_OWNER).is_null() || GetWindowTextLengthW(h) == 0 || (GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW) != 0 {
                continue;
            }
            out.push(Found { hwnd: h, app, visible: IsWindowVisible(h) != 0 });
        }
    }
    out
}

/// cua so DCB da an: (hwnd, app). Luu ra file de DCB khoi dong lai van hien lai duoc.
static HIDDEN: Mutex<Option<Vec<(isize, &'static str)>>> = Mutex::new(None);

fn hidden_file() -> std::path::PathBuf {
    crate::paths::state().join("hidden_windows.json")
}

fn with_hidden<R>(f: impl FnOnce(&mut Vec<(isize, &'static str)>) -> R) -> R {
    let mut g = HIDDEN.lock().unwrap_or_else(|e| e.into_inner());
    let v = g.get_or_insert_with(|| {
        let saved: Vec<(isize, String)> = std::fs::read(hidden_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        saved
            .into_iter()
            .filter(|(h, _)| unsafe { IsWindow(*h as HWND) } != 0)
            .filter_map(|(h, a)| APPS.iter().find(|(id, _)| *id == a).map(|(id, _)| (h, *id)))
            .collect()
    });
    let before = v.clone();
    let r = f(v);
    if *v != before {
        let _ = crate::paths::write_atomic(&hidden_file(), &serde_json::to_vec(&v.iter().map(|(h, a)| (*h, a.to_string())).collect::<Vec<_>>()).unwrap_or_default());
    }
    r
}

/// An moi cua so dang hien cua cac app trong `apps` (goi dinh ky: app tu hien lai cung bi an lai)
pub fn enforce(apps: &[String]) {
    if apps.is_empty() {
        return;
    }
    for f in app_windows() {
        if f.visible && apps.iter().any(|a| a == f.app) {
            unsafe {
                ShowWindow(f.hwnd, SW_HIDE);
            }
            with_hidden(|h| {
                if !h.iter().any(|(x, _)| *x == f.hwnd as isize) {
                    h.push((f.hwnd as isize, f.app));
                }
            });
        }
    }
}

/// Hien lai cac cua so DCB da an cua 1 app (None = tat ca), khong gianh focus
pub fn restore(app: Option<&str>) {
    with_hidden(|h| h.retain(|(hwnd, a)| {
        if app.is_none() || app == Some(*a) {
            unsafe {
                if IsWindow(*hwnd as HWND) != 0 {
                    ShowWindow(*hwnd as HWND, SW_SHOWNA);
                }
            }
            false
        } else {
            true
        }
    }));
}

/// Tinh trang tung app: (dang chay, so cua so dang hien, so cua so DCB dang an)
pub fn status() -> Vec<(&'static str, &'static str, bool, usize, usize)> {
    let wins = app_windows();
    let running = running_apps();
    let hidden = with_hidden(|h| h.clone());
    APPS.iter()
        .map(|(id, name)| {
            let vis = wins.iter().filter(|f| f.app == *id && f.visible).count();
            let hid = hidden.iter().filter(|(h, a)| a == id && unsafe { IsWindow(*h as HWND) } != 0).count();
            (*id, *name, running.iter().any(|a| a == id), vis, hid)
        })
        .collect()
}

/// So tien trinh agy (Antigravity CLI) dang chay = so viec dang giao cho Antigravity
pub fn agy_jobs() -> usize {
    processes().iter().filter(|n| n.as_str() == "agy.exe").count()
}

fn running_apps() -> Vec<&'static str> {
    let mut v = vec![];
    for n in processes() {
        if n == "antigravity.exe" && !v.contains(&"antigravity") {
            v.push("antigravity");
        }
    }
    if app_windows().iter().any(|f| f.app == "claude-desktop") {
        v.push("claude-desktop");
    }
    v
}

pub(crate) fn processes() -> Vec<String> {
    let mut out = vec![];
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap.is_null() || snap as isize == -1 {
            return out;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap, &mut e) != 0 {
            loop {
                let len = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
                out.push(String::from_utf16_lossy(&e.szExeFile[..len]).to_lowercase());
                if Process32NextW(snap, &mut e) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }
    out
}
