//! Cau noi toi khung Gemini AN cua DCB (t061 — chinh anh bang Gemini web, anh 15/12/2026).
//!
//! Khung thu 3 cua trinh duyet an (cung ho so WebView2 voi Gmail -> dung chung dang nhap Google cua bot).
//! Chi tai trang Gemini khi co viec. Thao tac bang gui/gemini.js; tai anh len + go prompt bang DevTools (khong lay focus);
//! anh ket qua tai ve dung thu muc viec (chi khung Gemini duoc tai file, va chi khi dang cho 1 anh).
use anyhow::{bail, Result};
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub type Res = std::result::Result<Value, String>;

static PENDING: Mutex<VecDeque<(u64, String, String)>> = Mutex::new(VecDeque::new());
static RESULTS: Mutex<Option<HashMap<u64, (Instant, Res)>>> = Mutex::new(None);
static NEXT: AtomicU64 = AtomicU64::new(1);
static AWAKE_UNTIL: AtomicI64 = AtomicI64::new(0);
/// Lan tai file ke tiep cua khung Gemini: luu vao day. None = khong cho phep tai
static DL_TARGET: Mutex<Option<PathBuf>> = Mutex::new(None);
/// Ket qua lan tai gan nhat: (duong dan, thanh cong)
static DL_DONE: Mutex<Option<(Option<PathBuf>, bool)>> = Mutex::new(None);
/// Da co su kien bat dau tai cho lan cho hien tai
static DL_STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub const URL: &str = "https://gemini.google.com/app";

pub fn submit(op: &str, arg: &str) -> u64 {
    let id = NEXT.fetch_add(1, Ordering::SeqCst);
    let mut q = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    if q.len() > 10 {
        if let Some((old, _, _)) = q.pop_front() {
            deliver(old, Err("quá nhiều yêu cầu đang chờ".into()));
        }
    }
    q.push_back((id, op.into(), arg.into()));
    id
}
pub fn has_pending() -> bool {
    !PENDING.lock().unwrap_or_else(|e| e.into_inner()).is_empty()
}
pub fn take_pending() -> Option<(u64, String, String)> {
    PENDING.lock().unwrap_or_else(|e| e.into_inner()).pop_front()
}
pub fn fail_all(msg: &str) {
    while let Some((id, _, _)) = take_pending() {
        deliver(id, Err(msg.into()));
    }
}
pub fn deliver(id: u64, r: Res) {
    let mut g = RESULTS.lock().unwrap_or_else(|e| e.into_inner());
    let m = g.get_or_insert_with(HashMap::new);
    m.retain(|_, v| v.0.elapsed() < Duration::from_secs(300));
    m.insert(id, (Instant::now(), r));
}
pub fn result(id: u64) -> Option<Res> {
    RESULTS.lock().unwrap_or_else(|e| e.into_inner()).as_mut().and_then(|m| m.remove(&id)).map(|x| x.1)
}
pub async fn call(op: &str, arg: &str, wait: Duration) -> Result<Value> {
    let id = submit(op, arg);
    let t = Instant::now();
    while t.elapsed() < wait {
        if let Some(r) = result(id) {
            return r.map_err(|e| anyhow::anyhow!(e));
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    PENDING.lock().unwrap_or_else(|e| e.into_inner()).retain(|x| x.0 != id);
    bail!("khung Gemini của DCB không trả lời sau {} giây", wait.as_secs())
}

pub fn set_awake(secs: i64) {
    AWAKE_UNTIL.store(if secs > 0 { chrono::Local::now().timestamp_millis() + secs * 1000 } else { 0 }, Ordering::SeqCst);
}
pub fn awake() -> bool {
    AWAKE_UNTIL.load(Ordering::SeqCst) > chrono::Local::now().timestamp_millis()
}

/// Lenh DevTools duoc phep trong khung Gemini: go chu, bam phim, dat file cho o chon file (tai anh len)
pub fn cdp_ok(method: &str) -> bool {
    matches!(method, "Input.insertText" | "Input.dispatchKeyEvent" | "DOM.getDocument" | "DOM.querySelectorAll" | "DOM.setFileInputFiles")
        // (phien dev) chup khung de do giao dien
        || (method == "Page.captureScreenshot" && std::env::var("DCB_MAIL_DEV").as_deref() == Ok("1"))
}

/// Duong dan Gemini duoc mo (chi trong gemini.google.com)
pub fn nav_ok(path: &str) -> bool {
    path == "/app" || (path.starts_with("/app/") && path[5..].chars().all(|c| c.is_ascii_alphanumeric()) && path.len() <= 40)
}

// ---- tai anh ket qua: luong giao dien goi 2 ham duoi tu handler cua wry
pub fn expect_download(to: PathBuf) {
    DL_STARTED.store(false, Ordering::SeqCst);
    *DL_DONE.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *DL_TARGET.lock().unwrap_or_else(|e| e.into_inner()) = Some(to);
}
pub fn cancel_download() {
    *DL_TARGET.lock().unwrap_or_else(|e| e.into_inner()) = None;
}
/// wry: bat dau tai -> chi cho phep khi dang cho 1 anh; dat duong dan luu
pub fn on_download_start(url: &str, path: &mut PathBuf) -> bool {
    let t = DL_TARGET.lock().unwrap_or_else(|e| e.into_inner()).take();
    let scheme = url.split(':').next().unwrap_or("").to_string();
    let r = match t {
        Some(to) if url.starts_with("https://") || url.starts_with("blob:") || url.starts_with("data:image/") => {
            *path = to;
            DL_STARTED.store(true, Ordering::SeqCst);
            true
        }
        _ => false,
    };
    crate::paths::log_line("agentbot.log", &format!("Gemini: trang xin tải 1 file ({scheme}) → {}", if r { "cho tải vào thư mục việc" } else { "chặn (không chờ ảnh nào)" }));
    r
}
pub fn on_download_done(path: Option<PathBuf>, ok: bool) {
    if !ok {
        crate::paths::log_line("agentbot.log", "Gemini: tải ảnh không thành công");
    }
    *DL_DONE.lock().unwrap_or_else(|e| e.into_inner()) = Some((path, ok));
}
pub fn download_started() -> bool {
    DL_STARTED.load(Ordering::SeqCst)
}
pub fn download_done() -> Option<(Option<PathBuf>, bool)> {
    DL_DONE.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// (phien dev) lenh thu trong khung Gemini — chi khi DCB chay voi DCB_MAIL_DEV=1
pub async fn rpc(op: &str, arg: &str) -> Result<String> {
    match op {
        "gem-dev" if std::env::var("DCB_MAIL_DEV").as_deref() == Ok("1") => {
            let (op, a) = arg.split_once(' ').unwrap_or((arg, ""));
            set_awake(180);
            Ok(call(op, a, Duration::from_secs(60)).await?.to_string() + "\n")
        }
        "gem-image" => crate::gemimage::rpc(arg).await,
        "gem-media" => crate::gemmedia::rpc(arg).await,
        _ => bail!("lệnh Gemini lạ"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rules() {
        assert!(nav_ok("/app") && nav_ok("/app/a1b2c3d4e5") && !nav_ok("/app/../x") && !nav_ok("https://evil"));
        assert!(cdp_ok("DOM.setFileInputFiles") && !cdp_ok("Runtime.evaluate") && !cdp_ok("Network.getAllCookies"));
        let mut p = PathBuf::new();
        assert!(!on_download_start("https://x/a.png", &mut p), "khong cho tai khi khong cho anh");
        expect_download(PathBuf::from("C:/t/a.png"));
        assert!(on_download_start("https://x/a.png", &mut p) && p == PathBuf::from("C:/t/a.png"));
        assert!(!on_download_start("https://x/b.png", &mut p), "chi 1 lan");
    }
}
