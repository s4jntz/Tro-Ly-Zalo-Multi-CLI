//! Khung Gmail + Facebook AN cua DCB (WebView2) — Primary t044, 14/12/2026.
//! Anh 14/12: HUD tu ve hop thu, KHONG hien web Google;
//! khung web chi hien khi anh bam "dang nhap cho bot" (bi dang xuat / xac minh). Facebook mo bang trinh duyet that cua anh.
//! Thu: JS trong khung Gmail (gui/mail.js) doc danh sach + ban in cua thu; ket qua qua crate::mailbox.
//! - Gmail + Facebook: anh TU dang nhap trong khung; DCB khong nhap mat khau, khong doc / xuat cookie, token.
//! - Khong co trang rieng: Gmail mo tu o GMAIL tren HUD (bam thu -> mo dung thu do), Facebook la tab thu 2 cua khung.
//! - Thu (nguoi gui, tieu de, doan dau, link) lay bang ban tin thu chua doc (Atom) cua chinh Gmail, goi TRONG khung
//!   (cung phien anh da dang nhap); chi giu trong bo nho HUD: khong ghi file, khong gui cho model / Zalo.
//! - So chua doc + da dang nhap chua: tu tieu de trang (document.title); chi so dem ghi ra data\state\browser.json.
//! - Zalo Web KHONG nhung (anh chot 14/12): Zalo chi de bot dung, mo Zalo Web da listener DCB.
//! - Khong lay focus: tao an, with_focused(false); chi hien khi khung dang mo. Khong tai file.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui;
use wry::raw_window_handle::HasWindowHandle;

use crate::paths;

pub struct Site {
    pub key: &'static str,
    pub name: &'static str,
    pub url: &'static str,
}

pub const SITES: [Site; 4] = [
    Site { key: "gmail", name: "Gmail", url: "https://mail.google.com/mail/u/0/#inbox" },
    Site { key: "facebook", name: "Facebook", url: "https://www.facebook.com/" },
    // t061: Gemini chinh anh (chung dang nhap Google voi Gmail); chi tai trang khi co viec
    Site { key: "gemini", name: "Gemini", url: crate::gemweb::URL },
    // viec Google tren web (danh ba...) qua phien da dang nhap cua DCB (anh 15/12); chi tai trang khi co viec
    Site { key: "gweb", name: "Google", url: "about:blank" },
];

#[derive(Default, Clone, serde::Serialize)]
pub struct SiteState {
    #[serde(skip)]
    pub title: String,
    pub unread: Option<u32>,
    pub logged_in: Option<bool>,
}


#[derive(Default, Clone)]
pub struct WebMail {
    /// tong so thu chua doc theo Gmail (None = chua lay)
    pub full: Option<u32>,
    /// Hop thu den (moi nhat truoc)
    pub rows: Vec<crate::mailbox::Row>,
    /// gio lay lan cuoi HH:MM ("" = chua lay)
    pub at: String,
    pub err: String,
}

/// T142 B4: khung dang hien cho anh xem (usize::MAX = khong khung nao)
static VISIBLE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(usize::MAX);

fn host_of(url: &str) -> Option<String> {
    let u = url::Url::parse(url).ok()?;
    if u.scheme() != "https" {
        return None;
    }
    u.host_str().map(|h| h.trim_end_matches('.').to_ascii_lowercase())
}

fn under(h: &str, d: &str) -> bool {
    h == d || h.ends_with(&format!(".{d}"))
}

/// T142 B4: trang duoc mo TRONG khung `frame` (ke ca trang dang nhap). Khung 0/2/3: Google; khung 1: Facebook/Messenger.
/// `extra`: config web_allow_hosts (vd SSO cong ty). about:blank luon duoc.
pub fn host_allowed(frame: usize, url: &str, extra: &[String]) -> bool {
    if url == "about:blank" {
        return true;
    }
    let Some(h) = host_of(url) else { return false };
    if extra.iter().any(|d| !d.trim().is_empty() && under(&h, d.trim().trim_start_matches("*.").to_ascii_lowercase().as_str())) {
        return true;
    }
    if frame == 1 {
        return ["facebook.com", "messenger.com", "fb.com", "fbcdn.net", "facebook.net", "m.me", "meta.com"].iter().any(|d| under(&h, d));
    }
    // Google: google.com + ten mien quoc gia (google.com.vn, google.co.uk…), youtube.com (dang nhap Google ghe qua accounts.youtube.com)
    let google_cc = {
        let parts: Vec<&str> = h.split('.').collect();
        parts.iter().position(|p| *p == "google").is_some_and(|i| {
            let tail = &parts[i + 1..];
            !tail.is_empty() && tail.len() <= 2 && tail.iter().all(|t| (2..=3).contains(&t.len()) && t.chars().all(|c| c.is_ascii_lowercase()))
        })
    };
    google_cc || ["youtube.com", "gstatic.com", "googleusercontent.com"].iter().any(|d| under(&h, d))
}

/// Mo link bang trinh duyet mac dinh (chi https / http)
fn open_external(url: &str) {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return;
    }
    let w: Vec<u16> = url.encode_utf16().chain(std::iter::once(0)).collect();
    let op: Vec<u16> = "open".encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: chuoi ket thuc bang 0, con tro hop le trong luc goi
    unsafe {
        windows_sys::Win32::UI::Shell::ShellExecuteW(std::ptr::null_mut(), op.as_ptr(), w.as_ptr(), std::ptr::null(), std::ptr::null(), windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL);
    }
}

/// Trang ngoai danh sach: khong mo trong khung. Anh dang xem khung (vua bam link) -> mo bang trinh duyet mac dinh;
/// khung dang an (trang tu chuyen huong) -> chi ghi log, khong bat cua so nao.
fn outside(frame: usize, url: &str) {
    // ban xem truoc (chup / kiem ngam): khong bao gio mo trinh duyet ngoai
    let viewing = VISIBLE.load(Ordering::SeqCst) == frame && !super::preview();
    paths::log_line("security.log", &format!("khung {} chặn mở {} → {}", SITES[frame].name, crate::fbweb::short_url(url), if viewing { "mở bằng trình duyệt mặc định" } else { "bỏ (khung đang ẩn)" }));
    if viewing {
        open_external(url);
    }
}

/// T142 B4: tin IPC chi nhan tu trang thuoc danh sach cua khung do
fn ipc_from_ok(frame: usize, req: &wry::http::Request<String>, extra: &[String]) -> bool {
    let u = req.uri().to_string();
    let ok = host_allowed(frame, &u, extra) && u != "about:blank";
    if !ok {
        paths::log_line("security.log", &format!("khung {}: bỏ tin IPC từ trang lạ {}", SITES[frame].name, crate::fbweb::short_url(&u)));
    }
    ok
}

/// Thu vien JS chay trong khung Gmail (danh sach, doc thu). Ket qua: {k:'res', id, ok, data|err} qua window.ipc
const MAIL_JS: &str = include_str!("mail.js");
/// Thu vien JS khung Facebook (chi dem / nhan biet trang thai, khong doc noi dung, khong dung toi PIN)
const FB_JS: &str = include_str!("fb.js");
/// Bao cuoc goi Messenger dang do chuong + chon mic / loa (chay san tren moi trang Facebook)
const FB_RING_JS: &str = include_str!("fbring.js");
/// Giao dien HUD cho khung Facebook / Messenger: mau theo HUD (RGB) + an thanh tren cung (anh 16/12/2026, phuong an 2)
const FB_SKIN_JS: &str = include_str!("fbskin.js");
/// Thu vien JS khung Gemini (chinh anh t061)
const GEM_JS: &str = include_str!("gemini.js");
/// Thu vien JS khung Google (gweb: doc / tim / bam / dien tren *.google.com)
const GWEB_JS: &str = include_str!("gweb.js");

/// Goi 1 lenh DevTools (da kiem trong danh sach cho phep) tren khung `v`; ket qua giao qua `deliver`
fn cdp_call(v: &wry::WebView, id: u64, arg: &str, inflight: &Arc<Mutex<Option<(u64, Instant)>>>, ok: fn(&str) -> bool, deliver: fn(u64, Result<serde_json::Value, String>)) {
    let a: serde_json::Value = serde_json::from_str(arg).unwrap_or_default();
    let m = a["m"].as_str().unwrap_or("").to_string();
    if !ok(&m) {
        deliver(id, Err("lệnh DevTools không được phép".into()));
        return;
    }
    let params = a["p"].to_string();
    use wry::WebViewExtWindows;
    let wv = v.webview();
    let inf2 = Arc::clone(inflight);
    *inflight.lock().unwrap_or_else(|e| e.into_inner()) = Some((id, Instant::now()));
    let h = webview2_com::CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |r, json| {
        deliver(id, r.map(|_| serde_json::from_str(&json).unwrap_or(serde_json::Value::Null)).map_err(|e| format!("DevTools: {e}")));
        let mut g = inf2.lock().unwrap_or_else(|e| e.into_inner());
        if g.is_some_and(|x| x.0 == id) {
            *g = None;
        }
        Ok(())
    }));
    let r = unsafe { wv.CallDevToolsProtocolMethod(&windows::core::HSTRING::from(m.as_str()), &windows::core::HSTRING::from(params.as_str()), &h) };
    if let Err(e) = r {
        deliver(id, Err(format!("DevTools: {e}")));
        let mut g = inflight.lock().unwrap_or_else(|e| e.into_inner());
        if g.is_some_and(|x| x.0 == id) {
            *g = None;
        }
    }
}

/// Quyen cua khung Facebook (mic / cam / tu phat am thanh): hoi crate::fbweb::permit theo trang xin quyen.
/// Khong luu vao ho so: lan sau lai hoi lai, khong co "da cho phep vinh vien".
fn fb_permissions(v: &wry::WebView) {
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    use windows::core::Interface;
    use wry::WebViewExtWindows;
    let wv = v.webview();
    let h = webview2_com::PermissionRequestedEventHandler::create(Box::new(|_, args| {
        let Some(args) = args else { return Ok(()) };
        let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
        unsafe { args.PermissionKind(&mut kind)? };
        let mut p = windows::core::PWSTR::null();
        unsafe { args.Uri(&mut p)? };
        let uri = webview2_com::take_pwstr(p);
        let k = match kind {
            COREWEBVIEW2_PERMISSION_KIND_MICROPHONE => "mic",
            COREWEBVIEW2_PERMISSION_KIND_CAMERA => "cam",
            COREWEBVIEW2_PERMISSION_KIND_AUTOPLAY => "autoplay",
            _ => "other",
        };
        let ok = crate::fbweb::permit(k, &uri);
        if let Ok(a3) = args.cast::<ICoreWebView2PermissionRequestedEventArgs3>() {
            let _ = unsafe { a3.SetSavesInProfile(false) };
        }
        unsafe { args.SetState(if ok { COREWEBVIEW2_PERMISSION_STATE_ALLOW } else { COREWEBVIEW2_PERMISSION_STATE_DENY })? };
        if k == "mic" || k == "cam" {
            let host = uri.trim_start_matches("https://").split('/').next().unwrap_or("").chars().take(60).collect::<String>();
            paths::log_line("agentbot.log", &format!("Khung Facebook xin quyền {k} ({host}): {}", if ok { "CHO" } else { "TỪ CHỐI (anh chưa bấm)" }));
        }
        Ok(())
    }));
    let mut token = 0i64;
    if let Err(e) = unsafe { wv.add_PermissionRequested(&h, &mut token) } {
        paths::log_line("agentbot.log", &format!("Khung Facebook: không gắn được bộ quyền mic/cam: {e}"));
    }
}

/// Ban thu gemini.js (phien dev): chi khi DCB_MAIL_DEV=1
/// Ban thu script trang (phien dev): chi khi DCB_MAIL_DEV=1, doc state\<file>
fn dev_lib(file: &str) -> Option<String> {
    (std::env::var("DCB_MAIL_DEV").ok()? == "1").then(|| std::fs::read_to_string(paths::state().join(file)).ok()).flatten()
}

pub struct Browser {
    ctx: Option<wry::WebContext>,
    views: Vec<wry::WebView>,
    pub states: Arc<Mutex<Vec<SiteState>>>,
    pub mail: Arc<Mutex<WebMail>>,
    /// yeu cau dang chay trong khung Gmail: (ma, luc gui); 0 = lay hop thu den dinh ky
    inflight: Arc<Mutex<Option<(u64, Instant)>>>,
    /// yeu cau dang chay trong khung Facebook
    fb_inflight: Arc<Mutex<Option<(u64, Instant)>>>,
    /// yeu cau dang chay trong khung Gemini
    gem_inflight: Arc<Mutex<Option<(u64, Instant)>>>,
    /// yeu cau dang chay trong khung Google (gweb)
    gweb_inflight: Arc<Mutex<Option<(u64, Instant)>>>,
    /// khung Gemini da tai trang (chi tai khi co viec)
    gem_loaded: bool,
    /// anh bam "dang nhap cho bot": hien khung web cua trang nay (0 Gmail, 1 Facebook); con lai khung luon an
    pub login: Option<usize>,
    /// tieu de Gmail doi (co thu moi / doc thu) -> lay lai danh sach
    poll_now: Arc<AtomicBool>,
    last_poll: Option<Instant>,
    /// url xin mo cua so moi -> mo ngay trong khung do
    pending: Arc<Mutex<Vec<Option<String>>>>,
    /// mo link nay khi khung tao xong
    open_after: Option<(usize, String)>,
    pub active: usize,
    /// anh da mo khung (hoac tu mo ngam) -> tao webview
    pub want: bool,
    shown: Option<egui::Rect>,
    last: Option<(i32, i32, u32, u32, usize)>,
    last_awake: bool,
    /// mau HUD da day vao khung Facebook lan cuoi (mau, luc day); None = khung dang an
    skin_last: Option<((u8, u8, u8), Instant)>,
    pub err: Option<String>,
}

impl Default for Browser {
    fn default() -> Self {
        Browser {
            ctx: None,
            views: vec![],
            states: Arc::new(Mutex::new(vec![SiteState::default(); SITES.len()])),
            mail: Arc::new(Mutex::new(WebMail::default())),
            inflight: Arc::new(Mutex::new(None)),
            fb_inflight: Arc::new(Mutex::new(None)),
            gem_inflight: Arc::new(Mutex::new(None)),
            gweb_inflight: Arc::new(Mutex::new(None)),
            gem_loaded: false,
            login: None,
            poll_now: Arc::new(AtomicBool::new(false)),
            last_poll: None,
            pending: Arc::new(Mutex::new(vec![None; SITES.len()])),
            open_after: None,
            active: 0,
            want: false,
            shown: None,
            last: None,
            last_awake: false,
            skin_last: None,
            err: None,
        }
    }
}

/// Ban thu mail.js (phien dev): chi khi DCB chay voi bien moi truong DCB_MAIL_DEV=1


pub fn profile_dir() -> std::path::PathBuf {
    paths::data().join("webview")
}

/// So chua doc + da dang nhap chua, chi tu tieu de trang
pub fn parse_title(site: &str, title: &str) -> (Option<u32>, Option<bool>) {
    let t = title.trim();
    if t.is_empty() {
        return (None, None);
    }
    let l = t.to_lowercase();
    let first_num = || -> Option<u32> {
        let i = t.find('(')?;
        let j = t[i + 1..].find(')')? + i + 1;
        t[i + 1..j].replace(['.', ','], "").trim().parse().ok()
    };
    match site {
        "gmail" => {
            // "Hop thu den (12) - ten@gmail.com - Gmail"; chua dang nhap: "Gmail" / trang accounts.google.com
            if t.contains('@') {
                (Some(first_num().unwrap_or(0)), Some(true))
            } else {
                (None, Some(false).filter(|_| l.contains("gmail") || l.contains("google") || l.contains("đăng nhập") || l.contains("sign in")))
            }
        }
        "facebook" => {
            if l.contains("log in") || l.contains("đăng nhập") || l.contains("login") || l.contains("sign up") || l.contains("đăng ký") {
                (None, Some(false))
            } else if t.starts_with('(') {
                (first_num(), Some(true))
            } else if l.contains("facebook") {
                (Some(0), Some(true))
            } else {
                (None, None)
            }
        }
        _ => (first_num(), None),
    }
}

/// Tin tu khung Gmail: {k:'res', id, ok, data|err}
pub fn parse_res(body: &str) -> Option<(u64, Result<serde_json::Value, String>)> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    if v["k"].as_str() != Some("res") {
        return None;
    }
    let id = v["id"].as_u64()?;
    Some((id, if v["ok"].as_bool() == Some(true) { Ok(v["data"].clone()) } else { Err(v["err"].as_str().unwrap_or("lỗi không rõ").chars().take(300).collect()) }))
}

/// Ket qua lay hop thu den dinh ky -> WebMail
pub fn poll_mail(v: &serde_json::Value) -> WebMail {
    WebMail {
        full: v["full"].as_i64().filter(|n| *n >= 0).map(|n| n as u32),
        rows: crate::mailbox::rows_from(&v["rows"]),
        at: chrono::Local::now().format("%H:%M").to_string(),
        err: String::new(),
    }
}

fn save_counts(states: &[SiteState]) {
    let mut m = serde_json::Map::new();
    for (s, st) in SITES.iter().zip(states) {
        m.insert(s.key.into(), serde_json::to_value(st).unwrap_or_default());
    }
    m.insert("at".into(), chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string().into());
    let _ = std::fs::write(paths::state().join("browser.json"), serde_json::Value::Object(m).to_string());
}

impl Browser {
    pub fn created(&self) -> bool {
        !self.views.is_empty()
    }

    pub fn state(&self, i: usize) -> SiteState {
        self.states.lock().unwrap_or_else(|e| e.into_inner()).get(i).cloned().unwrap_or_default()
    }

    /// Khung dang ve o vung nay (toa do cua so, diem egui)
    pub fn show_at(&mut self, r: egui::Rect) {
        self.shown = Some(r);
    }

    /// Lay lai Hop thu den ngay (nut LAM MOI tren HUD)
    pub fn refresh_inbox(&self) {
        self.poll_now.store(true, Ordering::SeqCst);
    }

    pub fn reload(&self) {
        if let Some(v) = self.views.get(self.active) {
            let _ = v.reload();
        }
        if self.active == 0 {
            self.poll_now.store(true, Ordering::SeqCst);
        }
    }
    pub fn home(&self) {
        if let Some(v) = self.views.get(self.active) {
            let _ = v.load_url(SITES[self.active].url);
        }
    }

    /// Goi dau moi khung hinh (luong giao dien): tao webview khi can, dat vi tri / an hien, lay thu dinh ky
    pub fn sync(&mut self, parent: &impl HasWindowHandle, ppp: f32) {
        let shown = self.shown.take();
        if crate::mailbox::has_pending() || crate::fbweb::has_pending() || crate::gemweb::has_pending() || crate::gweb::has_pending() {
            self.want = true; // co yeu cau thu / facebook: mo khung (an) neu chua mo
        }
        if self.want && self.views.is_empty() && self.err.is_none() {
            let dll_ok = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("WebView2Loader.dll").exists())).unwrap_or(false);
            if !dll_ok {
                self.err = Some("không mở được khung trình duyệt: thiếu WebView2Loader.dll cạnh DCB.exe (chép file này từ bản cài vào cùng thư mục rồi mở lại DCB)".into());
                paths::log_line("agentbot.log", &format!("Trình duyệt: {}", self.err.as_deref().unwrap_or("")));
            } else if let Err(e) = self.create(parent) {
                self.err = Some(format!("không mở được khung trình duyệt (WebView2): {e}"));
                paths::log_line("agentbot.log", &format!("Trình duyệt: {}", self.err.as_deref().unwrap_or("")));
            }
        }
        if self.views.is_empty() {
            return;
        }
        if let Some((i, u)) = self.open_after.take() {
            if let Some(v) = self.views.get(i) {
                let _ = v.load_url(&u);
            }
        }
        {
            let mut p = self.pending.lock().unwrap_or_else(|e| e.into_inner());
            for (i, slot) in p.iter_mut().enumerate() {
                if let (Some(u), Some(v)) = (slot.take(), self.views.get(i)) {
                    let _ = v.load_url(&u);
                }
            }
        }
        // anh bam NHAN / TU CHOI tren HUD: bam nut tuong ung tren hop cuoc goi cua trang
        if let (Some(a), Some(v)) = (crate::fbweb::take_answer(), self.views.get(1)) {
            let _ = v.evaluate_script(&format!("window.__dcbCall&&window.__dcbCall('{}')", if a { "accept" } else { "decline" }));
        }
        self.dispatch();
        self.dispatch_fb();
        self.dispatch_gem();
        self.dispatch_gweb();
        // khung web chi hien khi anh dang dang nhap cho bot (trang `login`) va khung dang ve
        let shown = shown.filter(|_| self.login.is_some());
        if let Some(i) = self.login {
            self.active = i;
        }
        let key = shown.map(|r| ((r.left() * ppp).round() as i32, (r.top() * ppp).round() as i32, (r.width() * ppp).max(1.0).round() as u32, (r.height() * ppp).max(1.0).round() as u32, self.active));
        // dang chay thao tac Gmail (khong phai lay dinh ky): de khung "song" ngoai vung nhin thay (ve duoc, chay hieu ung
        // cua Gmail nhu cua so soan thu) — nam ngoai cua so nen anh khong thay, khong lay focus
        let awake = self.inflight.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|x| x.0 != 0);
        // che do ban: dang tra loi thay tren Messenger -> khung Facebook cung "song" ngoai man hinh
        let awake1 = crate::fbweb::awake();
        let awake2 = crate::gemweb::awake();
        let awake3 = crate::gweb::awake();
        let awake = awake || awake1 || awake2 || awake3;
        // khung Messenger dang hien: nen / vien di theo mau HUD dang chay (vong RGB...). Day khi mau doi (toi da ~3 lan / giay)
        // va 1 giay / lan (trang moi mo lai lay mau dung); JS bo qua neu mau khong doi
        if key.is_some_and(|k| k.4 == 1) {
            let acc = crate::hud::accent();
            let due = self.skin_last.is_none_or(|(c, t)| (c != acc && t.elapsed() >= Duration::from_millis(300)) || t.elapsed() >= Duration::from_secs(1));
            if due {
                if let Some(v) = self.views.get(1) {
                    let _ = v.evaluate_script(&format!("window.__dcbSkin&&window.__dcbSkin({},{},{})", acc.0, acc.1, acc.2));
                }
                self.skin_last = Some((acc, Instant::now()));
            }
        } else {
            self.skin_last = None;
        }
        if key == self.last && awake == self.last_awake {
            return;
        }
        self.last = key;
        self.last_awake = awake;
        crate::fbweb::SHOWN.store(key.is_some_and(|k| k.4 == 1), Ordering::SeqCst);
        VISIBLE.store(key.map(|k| k.4).unwrap_or(usize::MAX), Ordering::SeqCst);
        for (i, v) in self.views.iter().enumerate() {
            match key {
                Some((x, y, w, h, a)) if a == i => {
                    let _ = v.set_bounds(wry::Rect { position: wry::dpi::PhysicalPosition::new(x, y).into(), size: wry::dpi::PhysicalSize::new(w, h).into() });
                    let _ = v.set_visible(true);
                }
                _ if (i == 0 && self.inflight.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|x| x.0 != 0)) || (i == 1 && awake1) || (i == 2 && awake2) || (i == 3 && awake3) => {
                    let _ = v.set_bounds(wry::Rect { position: wry::dpi::PhysicalPosition::new(-6000, 0).into(), size: wry::dpi::PhysicalSize::new(1400u32, 900u32).into() });
                    let _ = v.set_visible(true);
                }
                _ => {
                    let _ = v.set_visible(false);
                    // an nhung van rong nhu man hinh that: thanh cong cu Gmail du nut (khong bi gom vao "them")
                    let _ = v.set_bounds(wry::Rect { position: wry::dpi::PhysicalPosition::new(0, 0).into(), size: wry::dpi::PhysicalSize::new(1400u32, 900u32).into() });
                }
            }
        }
    }

    /// Mo 1 trang (trong danh sach cho phep) o khung Facebook
    pub fn fb_nav(&self, path: &str) {
        if !crate::fbweb::nav_ok(path) {
            return;
        }
        if let Some(v) = self.views.get(1) {
            let _ = v.load_url(&format!("https://www.facebook.com{path}"));
        }
    }

    /// Chay 1 yeu cau o khung Facebook khi ranh
    fn dispatch_fb(&mut self) {
        let mut inf = self.fb_inflight.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((id, t)) = *inf {
            if t.elapsed() < Duration::from_secs(20) {
                return;
            }
            crate::fbweb::deliver(id, Err("khung Facebook không trả lời (quá 20 giây)".into()));
            *inf = None;
        }
        match self.state(1).logged_in {
            Some(false) => {
                crate::fbweb::fail_all("Facebook của bot đang bị đăng xuất");
                return;
            }
            None if self.views.len() < 2 => return,
            _ => {}
        }
        let Some(v) = self.views.get(1) else { return };
        let Some((id, op, arg)) = crate::fbweb::take_pending() else { return };
        if op == "cdp" {
            // go chu / phim bang DevTools cua WebView2: khong can (va khong lay) focus cua Windows
            drop(inf);
            cdp_call(v, id, &arg, &self.fb_inflight, crate::fbweb::cdp_ok, crate::fbweb::deliver);
            return;
        }
        if op == "nav" {
            let r = if crate::fbweb::nav_ok(&arg) { v.load_url(&format!("https://www.facebook.com{arg}")).map(|_| serde_json::json!({"ok": true})).map_err(|e| e.to_string()) } else { Err("đường dẫn không được phép".into()) };
            crate::fbweb::deliver(id, r);
            return;
        }
        let lib = dev_lib("fb.dev.js").unwrap_or_else(|| FB_JS.to_string());
        let js = format!("{lib}\n;__fbm({id},{},{});", serde_json::Value::from(op.as_str()), serde_json::Value::from(arg.as_str()));
        match v.evaluate_script(&js) {
            Ok(()) => *inf = Some((id, Instant::now())),
            Err(e) => crate::fbweb::deliver(id, Err(format!("không chạy được trong khung Facebook: {e}"))),
        }
    }

    /// Chay 1 yeu cau o khung Gemini khi ranh (t061). Trang Gemini chi tai khi co yeu cau dau tien.
    fn dispatch_gem(&mut self) {
        let mut inf = self.gem_inflight.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((id, t)) = *inf {
            if t.elapsed() < Duration::from_secs(30) {
                return;
            }
            crate::gemweb::deliver(id, Err("khung Gemini không trả lời (quá 30 giây)".into()));
            *inf = None;
        }
        let Some(v) = self.views.get(2) else { return };
        if !crate::gemweb::has_pending() {
            return;
        }
        if !self.gem_loaded {
            self.gem_loaded = true;
            let _ = v.load_url(crate::gemweb::URL);
        }
        let Some((id, op, arg)) = crate::gemweb::take_pending() else { return };
        match op.as_str() {
            "cdp" => {
                drop(inf);
                cdp_call(v, id, &arg, &self.gem_inflight, crate::gemweb::cdp_ok, crate::gemweb::deliver);
            }
            "nav" => {
                let r = if crate::gemweb::nav_ok(&arg) { v.load_url(&format!("https://gemini.google.com{arg}")).map(|_| serde_json::json!({"ok": true})).map_err(|e| e.to_string()) } else { Err("đường dẫn không được phép".into()) };
                crate::gemweb::deliver(id, r);
            }
            _ => {
                let lib = dev_lib("gemini.dev.js").unwrap_or_else(|| GEM_JS.to_string());
                let js = format!("{lib}\n;__gem({id},{},{});", serde_json::Value::from(op.as_str()), serde_json::Value::from(arg.as_str()));
                match v.evaluate_script(&js) {
                    Ok(()) => *inf = Some((id, Instant::now())),
                    Err(e) => crate::gemweb::deliver(id, Err(format!("không chạy được trong khung Gemini: {e}"))),
                }
            }
        }
    }

    /// Khung Google (gweb): mo URL da kiem / chay 1 buoc gweb.js
    fn dispatch_gweb(&mut self) {
        let mut inf = self.gweb_inflight.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((id, t)) = *inf {
            if t.elapsed() < Duration::from_secs(35) {
                return;
            }
            crate::gweb::deliver(id, Err("khung Google không trả lời (quá 35 giây)".into()));
            *inf = None;
        }
        let Some(v) = self.views.get(3) else { return };
        let Some((id, op, arg)) = crate::gweb::take_pending() else { return };
        match op.as_str() {
            "nav" => {
                let r = match crate::gweb::url_ok(&arg) {
                    Ok(()) => v.load_url(&arg).map(|_| serde_json::json!({"ok": true})).map_err(|e| e.to_string()),
                    Err(e) => Err(e),
                };
                crate::gweb::deliver(id, r);
            }
            _ => {
                let js = format!("{GWEB_JS}\n;__gweb({id},{},{});", serde_json::Value::from(op.as_str()), serde_json::Value::from(arg.as_str()));
                match v.evaluate_script(&js) {
                    Ok(()) => *inf = Some((id, Instant::now())),
                    Err(e) => crate::gweb::deliver(id, Err(format!("không chạy được trong khung Google: {e}"))),
                }
            }
        }
    }

    /// Chay 1 yeu cau thu (hoac lay hop thu den dinh ky) khi khung Gmail ranh
    fn dispatch(&mut self) {
        let logged = self.state(0).logged_in;
        let mut inf = self.inflight.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((id, t)) = *inf {
            if t.elapsed() < Duration::from_secs(35) {
                return;
            }
            if id != 0 {
                crate::mailbox::deliver(id, Err("khung Gmail không trả lời (quá 35 giây)".into()));
            }
            *inf = None;
        }
        match logged {
            Some(false) => {
                crate::mailbox::fail_all("Gmail của bot đang bị đăng xuất — anh bấm ô MẠNG XÃ HỘI → GMAIL → ĐĂNG NHẬP CHO BOT");
                return;
            }
            None => return, // trang chua mo xong: yeu cau cho
            Some(true) => {}
        }
        let Some(v) = self.views.first() else { return };
        let (id, op, arg) = match crate::mailbox::take_pending() {
            Some(x) => x,
            None => {
                let due = self.last_poll.is_none_or(|t| t.elapsed() > Duration::from_secs(120));
                let soon = self.last_poll.is_none_or(|t| t.elapsed() > Duration::from_secs(5));
                if !(due || (soon && self.poll_now.swap(false, Ordering::SeqCst))) {
                    return;
                }
                self.last_poll = Some(Instant::now());
                (0, "poll".to_string(), String::new())
            }
        };
        // ban thu (chi khi DCB chay voi DCB_MAIL_DEV=1 do phien dev bat): doc mail.js tu file de sua nhanh
        let lib = dev_lib("mail.dev.js").unwrap_or_else(|| MAIL_JS.to_string());
        let js = format!("{lib}\n;__dcb({id},{},{});", serde_json::Value::from(op.as_str()), serde_json::Value::from(arg.as_str()));
        match v.evaluate_script(&js) {
            Ok(()) => *inf = Some((id, Instant::now())),
            Err(e) if id != 0 => crate::mailbox::deliver(id, Err(format!("không chạy được trong khung Gmail: {e}"))),
            Err(_) => {}
        }
    }

    fn create(&mut self, parent: &impl HasWindowHandle) -> wry::Result<()> {
        let dir = profile_dir();
        let _ = std::fs::create_dir_all(&dir);
        let ctx = self.ctx.get_or_insert_with(|| wry::WebContext::new(Some(dir)));
        let mut views = vec![];
        let (mic, spk) = crate::config::Config::load().map(|c| (c.voice_in, c.voice_out)).unwrap_or_default();
        let ring_js = format!("window.__DCB_MIC={};window.__DCB_SPK={};\n{FB_RING_JS}", serde_json::Value::from(mic), serde_json::Value::from(spk));
        let extra: std::sync::Arc<Vec<String>> = std::sync::Arc::new(crate::config::Config::load().map(|c| c.web_allow_hosts).unwrap_or_default());
        for (i, site) in SITES.iter().enumerate() {
            let (st, pend, poll) = (Arc::clone(&self.states), Arc::clone(&self.pending), Arc::clone(&self.poll_now));
            let mail = Arc::clone(&self.mail);
            let inflight = Arc::clone(&self.inflight);
            let fb_inflight = Arc::clone(&self.fb_inflight);
            let gem_inflight = Arc::clone(&self.gem_inflight);
            let gweb_inflight = Arc::clone(&self.gweb_inflight);
            let key = site.key;
            let (ex_nav, ex_win, ex_ipc) = (extra.clone(), extra.clone(), extra.clone());
            let mut b = wry::WebViewBuilder::new_with_web_context(ctx)
                // T142 B4: chi mo trang trong danh sach cua khung nay (ca trang dang nhap); trang khac ra trinh duyet mac dinh
                .with_navigation_handler(move |url| {
                    if host_allowed(i, &url, &ex_nav) {
                        return true;
                    }
                    outside(i, &url);
                    false
                })
                // Gemini: trang trong, chi tai khi co viec (dispatch_gem)
                .with_url(if i >= 2 { "about:blank" } else { site.url })
                .with_visible(false)
                // khong bao gio tu lay focus (anh dang choi game)
                .with_focused(false)
                .with_bounds(wry::Rect { position: wry::dpi::PhysicalPosition::new(0, 0).into(), size: wry::dpi::PhysicalSize::new(1400u32, 900u32).into() })
                .with_document_title_changed_handler(move |title| {
                    let (unread, logged) = parse_title(key, &title);
                    let mut g = st.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(s) = g.get_mut(i) {
                        if s.unread != unread && i == 0 {
                            poll.store(true, Ordering::SeqCst);
                        }
                        s.title = title;
                        s.unread = unread;
                        if logged.is_some() {
                            s.logged_in = logged;
                        }
                    }
                    save_counts(&g);
                })
                .with_new_window_req_handler(move |url, _| {
                    // Messenger mo cua so cuoc goi (anh tu bam goi / bam NHAN): mo CUA SO GOI rieng (popup WebView2, cung ho so dang nhap)
                    // de trang goi co dung cua so cha (window.opener) nhu trinh duyet that; chi khi anh dang nhin khung / vua bam NHAN
                    if i == 1 {
                        let show = crate::fbweb::short_url(&url);
                        if crate::fbweb::popup_ok(&url) {
                            paths::log_line("agentbot.log", &format!("Messenger mở cửa sổ gọi: {} → CHO MỞ (cửa sổ gọi riêng)", if show.is_empty() { "trang trống" } else { &show }));
                            if crate::fbweb::is_call_url(&url) {
                                crate::fbweb::CALL_PAGE.store(true, Ordering::SeqCst);
                            }
                            return wry::NewWindowResponse::Allow;
                        }
                        paths::log_line("agentbot.log", &format!("Messenger xin mở cửa sổ mới: {} → {}", if show.is_empty() { "trang trống" } else { &show }, if url.starts_with("http") { "mở trong khung" } else { "CHẶN (anh không đang xem khung)" }));
                    }
                    if host_allowed(i, &url, &ex_win) && url.starts_with("https://") {
                        if let Some(s) = pend.lock().unwrap_or_else(|e| e.into_inner()).get_mut(i) {
                            *s = Some(url);
                        }
                    } else if url.starts_with("https://") || url.starts_with("http://") {
                        outside(i, &url);
                    }
                    wry::NewWindowResponse::Deny
                })
                // khong tai file ve may — tru khung Gemini khi dang cho 1 anh ket qua (luu thang vao thu muc viec)
                .with_download_started_handler(move |url, path| i == 2 && crate::gemweb::on_download_start(&url, path))
                .with_download_completed_handler(move |_, path, ok| {
                    if i == 2 {
                        crate::gemweb::on_download_done(path, ok);
                    }
                });
            {
                use wry::WebViewBuilderExtWindows;
                // khung luon an: khong de Edge ham gio / ngu trang an (JS lay thu van chay dung gio)
                // T142 B4: KHONG tat SmartScreen nua (chan trang lua dao / tai file doc)
                b = b.with_additional_browser_args("--disable-features=msWebOOUI,msPdfOOUI,IntensiveWakeUpThrottling --disable-background-timer-throttling --disable-renderer-backgrounding --disable-backgrounding-occluded-windows --autoplay-policy=no-user-gesture-required");
            }
            if i == 3 {
                let ex_ipc = ex_ipc.clone();
                b = b.with_ipc_handler(move |req| {
                    if !ipc_from_ok(i, &req, &ex_ipc) {
                        return;
                    }
                    let Some((id, r)) = parse_res(req.body()).filter(|x| x.0 != 0) else { return };
                    {
                        let mut inf = gweb_inflight.lock().unwrap_or_else(|e| e.into_inner());
                        if inf.is_some_and(|x| x.0 == id) {
                            *inf = None;
                        }
                    }
                    crate::gweb::deliver(id, r);
                });
            }
            if i == 2 {
                let ex_ipc = ex_ipc.clone();
                b = b.with_ipc_handler(move |req| {
                    if !ipc_from_ok(i, &req, &ex_ipc) {
                        return;
                    }
                    let Some((id, r)) = parse_res(req.body()).filter(|x| x.0 != 0) else { return };
                    {
                        let mut inf = gem_inflight.lock().unwrap_or_else(|e| e.into_inner());
                        if inf.is_some_and(|x| x.0 == id) {
                            *inf = None;
                        }
                    }
                    crate::gemweb::deliver(id, r);
                });
            }
            if i == 1 {
                let ex_ipc = ex_ipc.clone();
                b = b.with_initialization_script(ring_js.clone());
                let (r, g, bl) = crate::hud::accent();
                b = b.with_initialization_script(format!("window.__DCB_ACC=[{r},{g},{bl}];\n{FB_SKIN_JS}"));
                b = b.with_ipc_handler(move |req| {
                    if !ipc_from_ok(i, &req, &ex_ipc) {
                        return;
                    }
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(req.body()) {
                        if v["k"].as_str() == Some("ring") {
                            crate::fbweb::set_ring(v["on"].as_bool() == Some(true), v["who"].as_str().unwrap_or(""), v["video"].as_bool() == Some(true));
                            return;
                        }
                        // anh bam nut goi trong khung / trang goi window.open: ghi log (chi ten mien + duong dan)
                        if v["k"].as_str() == Some("dial") {
                            paths::log_line("agentbot.log", &format!("Messenger: anh bấm gọi {} trong khung", if v["video"].as_bool() == Some(true) { "video" } else { "thoại" }));
                            return;
                        }
                        if v["k"].as_str() == Some("open") {
                            let u: String = v["u"].as_str().unwrap_or("").chars().take(100).collect();
                            paths::log_line("agentbot.log", &format!("Messenger: trang gọi window.open({u})"));
                            return;
                        }
                        if v["k"].as_str() == Some("call") {
                            if v["ok"].as_bool() != Some(true) {
                                paths::log_line("agentbot.log", "Messenger: không thấy nút trên hộp cuộc gọi (cuộc gọi có thể đã kết thúc)");
                            }
                            return;
                        }
                    }
                    let Some((id, r)) = parse_res(req.body()).filter(|x| x.0 != 0) else { return };
                    {
                        let mut inf = fb_inflight.lock().unwrap_or_else(|e| e.into_inner());
                        if inf.is_some_and(|x| x.0 == id) {
                            *inf = None;
                        }
                    }
                    crate::fbweb::deliver(id, r);
                });
            }
            if i == 0 {
                let ex_ipc = ex_ipc.clone();
                b = b.with_ipc_handler(move |req| {
                    if !ipc_from_ok(i, &req, &ex_ipc) {
                        return;
                    }
                    let Some((id, r)) = parse_res(req.body()) else { return };
                    {
                        let mut inf = inflight.lock().unwrap_or_else(|e| e.into_inner());
                        // T142 B4: id 0 = ket qua lay hop thu dinh ky: chi nhan khi DCB dang cho dung lan lay do
                        if id == 0 && !inf.is_some_and(|x| x.0 == 0) {
                            return;
                        }
                        if inf.is_some_and(|x| x.0 == id) {
                            *inf = None;
                        }
                    }
                    if id == 0 {
                        let mut m = mail.lock().unwrap_or_else(|e| e.into_inner());
                        match r {
                            Ok(v) => {
                                let mut n = poll_mail(&v);
                                if n.rows.is_empty() && !m.rows.is_empty() && n.full.unwrap_or(0) > 0 {
                                    n.rows = std::mem::take(&mut m.rows); // trang chua hien danh sach: giu danh sach cu
                                }
                                crate::mailbox::remember(&n.rows);
                                *m = n;
                            }
                            Err(e) => m.err = e,
                        }
                    } else {
                        crate::mailbox::deliver(id, r);
                    }
                });
            }
            let view = b.build_as_child(parent)?;
            if i == 1 {
                fb_permissions(&view);
            }
            views.push(view);
        }
        self.views = views;
        self.last = None;
        self.gem_loaded = false;
        paths::log_line("agentbot.log", "Trình duyệt: đã mở khung Gmail + Facebook + Gemini + Google (ẩn, không lấy focus)");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_res, parse_title, poll_mail};

    #[test]
    fn t142_frame_hosts() {
        use super::host_allowed as ok;
        let none: Vec<String> = vec![];
        for u in ["https://mail.google.com/mail/u/0/", "https://accounts.google.com/v3/signin/identifier", "https://accounts.google.com.vn/accounts/SetSID", "https://accounts.youtube.com/accounts/SetSID", "https://gemini.google.com/app", "https://www.google.co.uk/", "about:blank"] {
            assert!(ok(0, u, &none) && ok(2, u, &none), "{u}");
        }
        for u in ["https://www.facebook.com/login/", "https://auth.meta.com/login/", "https://www.messenger.com/t/1", "https://m.facebook.com/checkpoint/", "https://m.me/x"] {
            assert!(ok(1, u, &none), "{u}");
            assert!(!ok(0, u, &none), "khung Google không mở Facebook: {u}");
        }
        for u in ["https://evil.example/", "http://mail.google.com/", "https://google.com.evil.example/", "https://notgoogle.com/", "https://googleXcom.example/", "https://evilfacebook.com/", "file:///C:/a", "javascript:alert(1)", "data:text/html,x"] {
            assert!(!ok(0, u, &none) && !ok(1, u, &none), "{u}");
        }
        let extra = vec!["sso.congty.example".to_string()];
        assert!(ok(0, "https://sso.congty.example/login", &extra));
        assert!(!ok(0, "https://congty.example/login", &extra));
    }

    #[test]
    fn titles() {
        assert_eq!(parse_title("gmail", "Hộp thư đến (12) - ten@gmail.com - Gmail"), (Some(12), Some(true)));
        assert_eq!(parse_title("gmail", "Inbox - ten@gmail.com - Gmail"), (Some(0), Some(true)));
        assert_eq!(parse_title("gmail", "Gmail"), (None, Some(false)));
        assert_eq!(parse_title("facebook", "(3) Facebook"), (Some(3), Some(true)));
        assert_eq!(parse_title("facebook", "Facebook"), (Some(0), Some(true)));
        assert_eq!(parse_title("facebook", "Facebook - Đăng nhập hoặc đăng ký"), (None, Some(false)));
        assert_eq!(parse_title("facebook", "Facebook – log in or sign up"), (None, Some(false)));
        assert_eq!(parse_title("gmail", ""), (None, None));
    }

    #[test]
    fn res_msg() {
        let (id, r) = parse_res(r#"{"k":"res","id":7,"ok":true,"data":{"full":3,"rows":[{"id":"18c2f0a1b2c3","from":"A  B","subj":"x","unread":true}]}}"#).unwrap();
        assert_eq!(id, 7);
        let m = poll_mail(&r.unwrap());
        assert_eq!((m.full, m.rows.len(), m.rows[0].from.as_str()), (Some(3), 1, "A B"));
        let (_, e) = parse_res(r#"{"k":"res","id":9,"ok":false,"err":"x"}"#).unwrap();
        assert_eq!(e.unwrap_err(), "x");
        assert!(parse_res(r#"{"k":"mail"}"#).is_none());
    }
}
