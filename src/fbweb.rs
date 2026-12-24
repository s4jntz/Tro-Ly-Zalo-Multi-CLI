//! Cau noi toi khung Facebook AN cua DCB (giong crate::mailbox cho Gmail).
//!
//! - Dong bo Messenger (anh 14/12): anh chon CO -> khung hien trang Messenger de ANH tu nhap PIN;
//!   bot chi xem trang co o PIN hay danh sach tin nhan da hien (dem so cuoc tro chuyen), khong doc noi dung,
//!   KHONG nhap / doc / luu PIN. Thay danh sach -> "MESSENGER: DA DONG BO", khung tu dong.
//! - Chon KHONG: bot chi doc thong bao (tieu de trang).
//! - Dau hieu checkpoint / khoa tai khoan: dung moi tinh nang Facebook va bao anh.
use anyhow::{bail, Result};
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub type Res = std::result::Result<Value, String>;

static PENDING: Mutex<VecDeque<(u64, String, String)>> = Mutex::new(VecDeque::new());
static RESULTS: Mutex<Option<HashMap<u64, (Instant, Res)>>> = Mutex::new(None);
static NEXT: AtomicU64 = AtomicU64::new(1);
/// Khung Facebook can "song" (ve + chay su kien, nam ngoai man hinh) toi moc nay (ms) — khi dang tra loi thay
static AWAKE_UNTIL: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

pub fn set_awake(secs: i64) {
    AWAKE_UNTIL.store(if secs > 0 { chrono::Local::now().timestamp_millis() + secs * 1000 } else { 0 }, Ordering::SeqCst);
}
pub fn awake() -> bool {
    AWAKE_UNTIL.load(Ordering::SeqCst) > chrono::Local::now().timestamp_millis()
}
/// Lenh DevTools duoc phep: chi go chu va bam phim
pub fn cdp_ok(method: &str) -> bool {
    method == "Input.insertText" || method == "Input.dispatchKeyEvent"
}

/// Xep 1 yeu cau cho khung Facebook. op: status | nav (arg = duong dan trong facebook.com)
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
    m.retain(|_, v| v.0.elapsed() < Duration::from_secs(120));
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
    bail!("khung Facebook của DCB không trả lời sau {} giây", wait.as_secs())
}

// ---- Messenger trong HUD: goi thoai / video (anh 16/12/2026)
// KHONG tu nhan cuoc goi, khong tu goi di, khong bat cam/mic khi anh chua bam, khong dang nhap thay anh.

/// Cuoc goi dang do chuong: (ten nguoi goi, goi video, luc thay lan cuoi)
static RING: Mutex<Option<(String, bool, Instant)>> = Mutex::new(None);
/// Anh bam NHAN / TU CHOI tren HUD -> khung Facebook bam nut tuong ung tren trang
static ANSWER: Mutex<Option<bool>> = Mutex::new(None);
/// Mic / cam chi duoc cap toi moc nay (ms): anh vua bam NHAN tren HUD
static ARMED_UNTIL: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);
/// Khung Facebook dang hien trong HUD (anh dang nhin, tu bam goi tren trang)
pub static SHOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Trang cuoc goi vua mo trong khung Facebook (anh nhan / tu goi) -> HUD hien khung Messenger
/// HUD dang ve hop cuoc goi (anh dang nhin HUD) — khong thi nhan Zalo bao anh
pub static RING_SEEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub static CALL_PAGE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Trang goi bao dang do chuong (hoac het). Ten cat ngan, bo ky tu dieu khien.
pub fn set_ring(on: bool, who: &str, video: bool) {
    let mut g = RING.lock().unwrap_or_else(|e| e.into_inner());
    if on {
        let who: String = who.chars().filter(|c| !c.is_control()).take(60).collect::<String>().trim().to_string();
        let first = g.is_none();
        *g = Some((if who.is_empty() { "Không rõ tên".into() } else { who }, video, Instant::now()));
        if first {
            crate::paths::log_line("agentbot.log", "Messenger: có cuộc gọi đến (HUD báo, chờ anh bấm NHẬN / TỪ CHỐI)");
            RING_SEEN.store(false, Ordering::SeqCst);
            // HUD dang an (anh dang choi game / di vang): KHONG bat cua so len, chi nhan anh 1 tin
            if !cfg!(test) {
                std::thread::spawn(|| {
                    std::thread::sleep(Duration::from_secs(3));
                    if !RING_SEEN.load(Ordering::SeqCst) {
                        if let Some((who, video)) = ring() {
                            crate::busy::notify_owner(&format!("📞 Có cuộc gọi Messenger {} từ {who}. Mở HUD DCB để bấm NHẬN / TỪ CHỐI (bot không tự nhận).", if video { "video" } else { "thoại" }));
                        }
                    }
                });
            }
        }
    } else {
        *g = None;
    }
}

/// Cuoc goi dang do chuong: tu het neu trang khong bao lai trong 15 giay
pub fn ring() -> Option<(String, bool)> {
    let mut g = RING.lock().unwrap_or_else(|e| e.into_inner());
    if g.as_ref().is_some_and(|r| r.2.elapsed() > Duration::from_secs(15)) {
        *g = None;
    }
    g.as_ref().map(|r| (r.0.clone(), r.1))
}

/// Anh bam tren HUD. NHAN: cap mic/cam 60 giay cho trang Facebook roi bam nut nhan tren trang.
pub fn answer(accept: bool) {
    if accept {
        ARMED_UNTIL.store(chrono::Local::now().timestamp_millis() + 60_000, Ordering::SeqCst);
    }
    *ANSWER.lock().unwrap_or_else(|e| e.into_inner()) = Some(accept);
    RING.lock().unwrap_or_else(|e| e.into_inner()).take();
    crate::paths::log_line("agentbot.log", if accept { "Messenger: anh bấm NHẬN cuộc gọi trên HUD" } else { "Messenger: anh bấm TỪ CHỐI cuộc gọi trên HUD" });
}

pub fn take_answer() -> Option<bool> {
    ANSWER.lock().unwrap_or_else(|e| e.into_inner()).take()
}

fn armed() -> bool {
    ARMED_UNTIL.load(Ordering::SeqCst) > chrono::Local::now().timestamp_millis()
}

/// Trang cua Facebook / Messenger (https, dung ten mien hoac ten mien con)
pub fn host_ok(uri: &str) -> bool {
    let Some(rest) = uri.strip_prefix("https://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host.contains('@') || host.contains(':') {
        return false;
    }
    let host = host.to_ascii_lowercase();
    ["facebook.com", "messenger.com"].iter().any(|d| host == *d || host.ends_with(&format!(".{d}")))
}

/// Quyen trinh duyet cho khung Facebook. mic/cam: chi trang Facebook / Messenger VA anh dang nhin khung trong HUD
/// (anh tu bam goi) hoac vua bam NHAN. Tu phat am (chuong): chi trang Facebook / Messenger. Con lai: tu choi.
pub fn permit(kind: &str, uri: &str) -> bool {
    if !host_ok(uri) {
        return false;
    }
    match kind {
        "mic" | "cam" => armed() || SHOWN.load(Ordering::SeqCst),
        "autoplay" => true,
        _ => false,
    }
}

/// Link mo cua so moi la trang cuoc goi cua Messenger
pub fn is_call_url(u: &str) -> bool {
    host_ok(u) && ["/groupcall/", "/videocall/", "/call/", "/calls/", "/rtc/", "/messenger_call", "/call_window"].iter().any(|p| u.contains(p))
}

/// Cua so moi tu khung Facebook duoc mo thanh CUA SO GOI rieng (anh bao 17/12/2026: bam goi khong duoc):
/// trang cuoc goi, hoac trang trong (Messenger mo cua so trong truoc roi moi chuyen sang trang goi),
/// VA anh dang nhin khung Messenger tren HUD (anh tu bam goi) hoac vua bam NHAN.
pub fn popup_ok(url: &str) -> bool {
    let blank = url.is_empty() || url == "about:blank";
    (blank || is_call_url(url)) && (armed() || SHOWN.load(Ordering::SeqCst))
}

/// Ghi log: chi ten mien + duong dan (bo ?tham so — co ma phien / id cuoc goi)
pub fn short_url(url: &str) -> String {
    let u = url.split(['?', '#']).next().unwrap_or("");
    let u = u.trim_start_matches("https://").trim_start_matches("http://");
    u.chars().take(80).collect()
}

/// Duong dan bot duoc phep mo trong khung Facebook
pub fn nav_ok(path: &str) -> bool {
    path == "/" || path == "/messages/" || path == "/notifications/"
}

/// Ket qua "status" cua trang Facebook (chi dem, khong noi dung)
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Status {
    pub path: String,
    /// dang hien o nhap PIN / khoi phuc tin nhan
    pub pin: bool,
    /// so cuoc tro chuyen dang hien trong danh sach
    pub convs: u32,
    /// dau hieu checkpoint / khoa tai khoan
    pub checkpoint: bool,
}

pub fn status_from(v: &Value) -> Status {
    Status {
        path: v["path"].as_str().unwrap_or("").chars().take(80).collect(),
        pin: v["pin"].as_bool().unwrap_or(false),
        convs: v["convs"].as_u64().unwrap_or(0).min(10_000) as u32,
        checkpoint: v["checkpoint"].as_bool().unwrap_or(false),
    }
}

/// Trang Messenger da "dong bo": danh sach tin nhan hien, khong con o PIN
pub fn looks_synced(s: &Status) -> bool {
    !s.pin && !s.checkpoint && s.convs > 0 && s.path.starts_with("/messages")
}

// ---- trang thai dong bo (data/state/messenger.json): khong chua PIN, khong noi dung
fn state_file() -> std::path::PathBuf {
    crate::paths::state().join("messenger.json")
}

pub fn synced() -> Option<String> {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(state_file()).ok()?).ok()?;
    (v["synced"].as_bool() == Some(true)).then(|| v["at"].as_str().unwrap_or("").to_string())
}

pub fn set_synced(on: bool) {
    let v = serde_json::json!({"synced": on, "at": chrono::Local::now().format("%Y-%m-%d %H:%M").to_string()});
    let _ = crate::paths::write_atomic(&state_file(), v.to_string().as_bytes());
}

/// Lenh Primary / CLI
pub async fn rpc(op: &str, _arg: &str) -> Result<String> {
    match op {
        "fb-status" => {
            let cfg = crate::config::Config::load()?;
            let choice = match cfg.messenger_sync {
                None => "anh chưa chọn (HUD sẽ hỏi)",
                Some(true) => "BẬT",
                Some(false) => "TẮT — bot chỉ đọc thông báo",
            };
            let sy = synced().map(|a| format!("ĐÃ ĐỒNG BỘ (lúc {a})")).unwrap_or_else(|| "chưa đồng bộ".into());
            // trang hien tai cua khung Facebook (chi dem, khong noi dung)
            let live = match call("status", "", Duration::from_secs(15)).await {
                Ok(v) => {
                    let s = status_from(&v);
                    format!("Khung Facebook: trang {} · ô PIN: {} · cuộc trò chuyện đang hiện: {}{}", s.path, if s.pin { "CÓ" } else { "không" }, s.convs, if s.checkpoint { " · ⚠ CÓ DẤU HIỆU CHECKPOINT / KHOÁ TÀI KHOẢN" } else { "" })
                }
                Err(e) => format!("Khung Facebook: {e:#}"),
            };
            Ok(format!("Đồng bộ Messenger: {choice}. Trạng thái: {sy}.\n{live}\n"))
        }
        "fb-dev" if std::env::var("DCB_MAIL_DEV").as_deref() == Ok("1") => {
            let (op, arg) = _arg.split_once(' ').unwrap_or((_arg, ""));
            if op == "type" || op == "type-enter" {
                return crate::fbreply::dev_type_test(arg, op == "type-enter").await.map(|s| s + "\n");
            }
            if op == "nav" {
                return call("nav", arg, Duration::from_secs(10)).await.map(|_| "ok\n".into());
            }
            Ok(call(op, arg, Duration::from_secs(30)).await?.to_string())
        }
        _ => bail!("lệnh facebook lạ"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// cac test doc / doi co SHOWN dung chung khoa (test chay song song)
    pub(crate) static SHOWN_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn synced_rules() {
        let _g = SHOWN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let s = status_from(&serde_json::json!({"path": "/messages/t/123/", "pin": false, "convs": 12, "checkpoint": false}));
        assert!(looks_synced(&s));
        assert!(!looks_synced(&Status { pin: true, ..s.clone() }));
        assert!(!looks_synced(&Status { convs: 0, ..s.clone() }));
        assert!(!looks_synced(&Status { path: "/".into(), ..s.clone() }));
        assert!(!looks_synced(&Status { checkpoint: true, ..s }));
        assert!(nav_ok("/messages/") && !nav_ok("https://evil/") && !nav_ok("/settings/"));
        assert!(host_ok("https://www.facebook.com/messages/") && host_ok("https://messenger.com/t/1") && host_ok("https://m.facebook.com"));
        assert!(!host_ok("http://www.facebook.com/") && !host_ok("https://facebook.com.evil.io/") && !host_ok("https://evilfacebook.com/") && !host_ok("https://x@facebook.com/"));
        assert!(!permit("mic", "https://evil.com/") && !permit("geo", "https://www.facebook.com/") && permit("autoplay", "https://www.facebook.com/"));
        assert!(!permit("cam", "https://www.facebook.com/"), "chua bam: khong cap cam");
        assert!(is_call_url("https://www.facebook.com/groupcall/ROOM:123/?call_id=1") && !is_call_url("https://evil.com/groupcall/"));
        set_ring(true, "Chi Lan\u{7}", true);
        assert_eq!(ring(), Some(("Chi Lan".into(), true)));
        answer(false);
        assert_eq!(ring(), None);
        assert_eq!(take_answer(), Some(false));
        assert!(!permit("mic", "https://www.facebook.com/"), "tu choi: khong cap mic");
        assert!(cdp_ok("Input.insertText") && !cdp_ok("Runtime.evaluate") && !cdp_ok("Network.getCookies"));
    }
}

#[cfg(test)]
mod popup_tests {
    use super::*;
    #[test]
    fn call_popup_rules() {
        let _g = super::tests::SHOWN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        SHOWN.store(false, Ordering::SeqCst);
        // anh khong nhin khung, khong bam NHAN: khong mo cua so nao
        assert!(!popup_ok("about:blank"));
        assert!(!popup_ok("https://www.facebook.com/groupcall/ROOM:1/?call_id=9"));
        SHOWN.store(true, Ordering::SeqCst);
        assert!(popup_ok("about:blank"));
        assert!(popup_ok(""));
        assert!(popup_ok("https://www.facebook.com/groupcall/ROOM:1/?call_id=9&has_video=true"));
        assert!(popup_ok("https://www.messenger.com/call/abc"));
        // trang ngoai / trang Facebook thuong / ten mien gia: khong phai cua so goi
        assert!(!popup_ok("https://evil.com/groupcall/x"));
        assert!(!popup_ok("https://facebook.com.evil.com/groupcall/x"));
        assert!(!popup_ok("https://www.facebook.com/photo/?fbid=1"));
        assert!(!popup_ok("http://www.facebook.com/groupcall/x"));
        SHOWN.store(false, Ordering::SeqCst);
        // log: bo tham so (ma cuoc goi)
        assert_eq!(short_url("https://www.facebook.com/groupcall/ROOM:1/?call_id=9&tok=s"), "www.facebook.com/groupcall/ROOM:1/");
        assert_eq!(short_url("about:blank"), "about:blank");
    }
}
