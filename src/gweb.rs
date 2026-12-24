//! Viec Google tren web qua phien DA DANG NHAP cua DCB (anh 15/12/2026:
//! "Hud da dang nhap roi sao em cu phu thuoc vao claude va anti the").
//!
//! Khung an thu 4 (cung ho so WebView2 voi Gmail/Gemini -> chung dang nhap Google). Chi tai trang khi co viec.
//! An toan:
//! - chi https://*.google.com; KHONG bao gio trang dang nhap / tai khoan / mat khau / thanh toan / mua ban;
//! - khong dien o mat khau, the; khong bam nut mua / thanh toan; khong doc cookie / token;
//! - bam, dien, phim = thay doi -> bat buoc `--because <id tin anh>` (tin that cua anh); moi viec ghi security.log
//!   (o dien chi ghi do dai, khong ghi noi dung).
use anyhow::{bail, Result};
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub type Res = std::result::Result<Value, String>;

static PENDING: Mutex<VecDeque<(u64, String, String)>> = Mutex::new(VecDeque::new());
static RESULTS: Mutex<Option<HashMap<u64, (Instant, Res)>>> = Mutex::new(None);
static NEXT: AtomicU64 = AtomicU64::new(1);
static AWAKE_UNTIL: AtomicI64 = AtomicI64::new(0);

/// Trang Google khong bao gio mo (dang nhap, tai khoan, mat khau, thanh toan, mua ban, quan tri)
pub const BLOCKED: [&str; 14] = [
    "accounts.google.com",
    "myaccount.google.com",
    "passwords.google.com",
    "pay.google.com",
    "payments.google.com",
    "wallet.google.com",
    "admin.google.com",
    "takeout.google.com",
    "security.google.com",
    "families.google.com",
    "one.google.com",
    "play.google.com",
    "store.google.com",
    "ads.google.com",
];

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
    set_awake(120);
    let id = submit(op, arg);
    let t = Instant::now();
    while t.elapsed() < wait {
        if let Some(r) = result(id) {
            return r.map_err(|e| anyhow::anyhow!(e));
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
    PENDING.lock().unwrap_or_else(|e| e.into_inner()).retain(|x| x.0 != id);
    bail!("khung Google của DCB không trả lời sau {} giây", wait.as_secs())
}
pub fn set_awake(secs: i64) {
    AWAKE_UNTIL.store(if secs > 0 { chrono::Local::now().timestamp_millis() + secs * 1000 } else { 0 }, Ordering::SeqCst);
}
pub fn awake() -> bool {
    AWAKE_UNTIL.load(Ordering::SeqCst) > chrono::Local::now().timestamp_millis()
}

/// Host trong URL https (None neu khong phai https hoac co user:pass@)
fn host_of(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://")?;
    let hp = rest.split(['/', '?', '#']).next()?;
    if hp.contains('@') {
        return None;
    }
    let h = hp.split(':').next()?.to_ascii_lowercase();
    (!h.is_empty()).then_some(h)
}

/// URL duoc mo trong khung Google
pub fn url_ok(url: &str) -> Result<(), String> {
    let Some(h) = host_of(url) else { return Err("chỉ mở được địa chỉ https://…google.com".into()) };
    if !(h == "google.com" || h.ends_with(".google.com")) {
        return Err(format!("{h} không phải trang Google — khung này chỉ mở *.google.com"));
    }
    if BLOCKED.contains(&h.as_str()) {
        return Err(format!("{h} là trang đăng nhập / tài khoản / mật khẩu / thanh toán: DCB không bao giờ mở, anh tự làm"));
    }
    if url.contains("/ServiceLogin") || url.contains("/signin") {
        return Err("trang đăng nhập: DCB không bao giờ mở, anh tự làm".into());
    }
    Ok(())
}

fn log(line: &str) {
    crate::paths::log_line("security.log", &format!("gweb: {line}"));
}

/// Mot buoc tren trang dang mo (JS gweb.js)
async fn js(op: &str, a: Value) -> Result<Value> {
    call(op, &a.to_string(), Duration::from_secs(40)).await
}

pub async fn open(url: &str) -> Result<Value> {
    url_ok(url).map_err(|e| anyhow::anyhow!(e))?;
    let r = call("nav", url, Duration::from_secs(10)).await?;
    // cho trang tai xong (toi da 25 giay)
    let t = Instant::now();
    let mut st = Value::Null;
    while t.elapsed() < Duration::from_secs(25) {
        tokio::time::sleep(Duration::from_millis(700)).await;
        if let Ok(s) = js("state", json!({})).await {
            if s["ready"].as_bool() == Some(true) && s["url"].as_str().unwrap_or("") != "about:blank" {
                st = s;
                break;
            }
        }
    }
    let _ = r;
    log(&format!("mở {}", short(url)));
    if st["blocked"].as_bool() == Some(true) {
        bail!("Google chuyển sang trang đăng nhập / tài khoản ({}) — phiên Google của DCB có thể đã hết, anh đăng nhập lại ở ô MẠNG XÃ HỘI → GMAIL", st["host"].as_str().unwrap_or(""));
    }
    Ok(st)
}

fn short(url: &str) -> String {
    url.split(['?', '#']).next().unwrap_or(url).chars().take(120).collect()
}

fn need_owner(because: &str) -> Result<()> {
    if !crate::daemon::valid_owner_order(because) {
        bail!("cần --because <id tin của anh> (tin thật của anh trong hộp tin) cho thao tác thay đổi");
    }
    Ok(())
}

/// Thao tac dung chung cho lenh khac (contacts...): goi JS, ghi log neu la thay doi
pub async fn step(op: &str, a: Value, because: &str) -> Result<Value> {
    let change = matches!(op, "click" | "fill" | "key" | "clear");
    if change {
        need_owner(because)?;
    }
    let r = js(op, a.clone()).await?;
    if change {
        let what = match op {
            "fill" => format!("điền {} ký tự vào {}", a["value"].as_str().map(|s| s.chars().count()).unwrap_or(0), a["sel"].as_str().unwrap_or("")),
            _ => format!("{op} {} {}", a["aria"].as_str().or(a["text"].as_str()).map(|x| format!("\"{x}\"")).unwrap_or_default(), a["sel"].as_str().or(a["key"].as_str()).unwrap_or("")),
        };
        log(&format!("{what} trên {} (lệnh {because})", r["host"].as_str().unwrap_or("?")));
    }
    Ok(r)
}

/// Lenh tu CLI: {"op":..., ...}
pub async fn rpc(arg: &str) -> Result<String> {
    let a: Value = serde_json::from_str(arg).unwrap_or_default();
    let op = a["op"].as_str().unwrap_or("");
    let because = a["because"].as_str().unwrap_or("");
    let out = match op {
        "open" => open(a["url"].as_str().unwrap_or("")).await?,
        "state" | "text" | "find" => js(op, a.clone()).await?,
        "click" | "fill" | "key" | "clear" => step(op, a.clone(), because).await?,
        _ => bail!("lệnh gweb lạ"),
    };
    Ok(match op {
        "text" => format!("{}\n{}\n\n{}\n", out["title"].as_str().unwrap_or(""), out["url"].as_str().unwrap_or(""), out["text"].as_str().unwrap_or("")),
        _ => serde_json::to_string_pretty(&out).unwrap_or_default() + "\n",
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn urls() {
        assert!(url_ok("https://contacts.google.com/person/c123").is_ok());
        assert!(url_ok("https://calendar.google.com/calendar/u/0/r").is_ok());
        assert!(url_ok("https://google.com/").is_ok());
        assert!(url_ok("http://contacts.google.com/").is_err());
        assert!(url_ok("https://accounts.google.com/ServiceLogin").is_err());
        assert!(url_ok("https://myaccount.google.com/security").is_err());
        assert!(url_ok("https://pay.google.com/").is_err());
        assert!(url_ok("https://evilgoogle.com/").is_err());
        assert!(url_ok("https://contacts.google.com.evil.com/").is_err());
        assert!(url_ok("https://user@contacts.google.com/").is_err());
        assert!(url_ok("https://docs.google.com/x/ServiceLogin").is_err());
    }
}
