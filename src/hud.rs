//! Man hinh HUD toan man hinh cua DCB (anh bat bang nut "Chế độ HUD" / F11, Esc de thoat).
//! Bo cuc va phong cach lay cam hung tu A.L.I.C.E. (github.com/texas0418/ALICE, MIT, (c) 2026 Simon Shih):
//! nen den, net phat sang, vong tron trung tam, bang he thong, dong thoi gian 24h, chu chay.
//! Ve lai hoan toan bang egui (khong nhung trinh duyet, khong mang, khong ma ngoai). Du lieu that cua bot.

use std::{
    collections::HashMap,
    path::PathBuf,
    time::{Duration, Instant},
};

use chrono::{Datelike, Local, Timelike};
use eframe::egui::{self, text::LayoutJob, Align2, RichText, Color32, FontFamily, FontId, Pos2, Rect, Sense, Shape, Stroke, TextFormat, Vec2};

use crate::{brain, config::Config, paths, scheduler, state};

const CY: (u8, u8, u8) = (92, 200, 236);
const WARM: (u8, u8, u8) = (255, 168, 64);
const RED: (u8, u8, u8) = (255, 90, 90);
/// Mau HUD theo trang thai: xanh = ranh, do = dang lam viec,
/// vang = viec he thong (sao luu, dong bo NAS, cap nhat). Vang uu tien hon do.
const MOOD_WORK: (u8, u8, u8) = (255, 86, 86);
const MOOD_SYS: (u8, u8, u8) = (255, 196, 60);
static ACC: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(((CY.0 as u32) << 16) | ((CY.1 as u32) << 8) | CY.2 as u32);

/// Mau chu dao hien tai cua HUD (chuyen mau muot giua cac trang thai)
pub fn accent() -> (u8, u8, u8) {
    let v = ACC.load(std::sync::atomic::Ordering::Relaxed);
    ((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

fn c(a: u8) -> Color32 {
    let (r, g, b) = accent();
    Color32::from_rgba_unmultiplied(r, g, b, a)
}
fn rgb(t: (u8, u8, u8), a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(t.0, t.1, t.2, a)
}
/// Nen toi pha theo mau trang thai (truoc 15/12 la xanh co dinh -> HUD do/vang ma nen van xanh)
fn dk(k: f32, a: u8) -> Color32 {
    let (r, g, b) = accent();
    Color32::from_rgba_unmultiplied((r as f32 * k) as u8, (g as f32 * k) as u8, (b as f32 * k) as u8, a)
}
/// HSV -> RGB (h do, s v 0..1)
fn hsv(h: f32, s: f32, v: f32) -> (u8, u8, u8) {
    let h = h.rem_euclid(360.0) / 60.0;
    let c = v * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    let f = |t: f32| ((t + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    (f(r), f(g), f(b))
}
/// Vong RGB luc ranh: 1 vong / 3 phut, bat dau tu xanh cu cua HUD (195 do)
const RGB_PERIOD: f64 = 180.0;

/// Dong ho cua vong RGB = gio that (giay): moi tien trinh DCB (HUD, cua so Cam / Sentry) chay CUNG pha mau
pub fn rgb_clock() -> f64 {
    std::env::var("DCB_PREVIEW_RGB_T").ok().and_then(|v| v.parse::<f64>().ok()).unwrap_or_else(|| Local::now().timestamp_millis() as f64 / 1000.0)
}

/// Mau dich theo trang thai: vang viec he thong > do dang lam > vong RGB luc ranh (tat khi giam chuyen dong / choi game) > xanh
pub fn mood_color(mood: u8, rgb_on: bool) -> (u8, u8, u8) {
    match mood {
        2 => MOOD_SYS,
        1 => MOOD_WORK,
        _ if rgb_on && !reduce_motion() => hsv(195.0 + (rgb_clock() / RGB_PERIOD * 360.0) as f32, 0.62, 0.93),
        _ => CY,
    }
}

/// Dat mau chu dao cho tien trinh nay (cua so Cam / Sentry tu tinh theo trang thai HUD)
pub fn set_accent(t: (u8, u8, u8)) {
    ACC.store(((t.0 as u32) << 16) | ((t.1 as u32) << 8) | t.2 as u32, std::sync::atomic::Ordering::Relaxed);
}

fn mood_file() -> std::path::PathBuf {
    paths::state().join("hud-mood.txt")
}

/// HUD ghi trang thai mau (khi doi, hoac 10 giay / lan de biet con moi) cho cua so Cam / Sentry
pub fn publish_mood(mood: u8, rgb_on: bool) {
    use std::sync::atomic::{AtomicI64, AtomicU32, Ordering};
    static LAST: AtomicU32 = AtomicU32::new(u32::MAX);
    static AT: AtomicI64 = AtomicI64::new(0);
    let v = (mood as u32) << 1 | rgb_on as u32;
    let now = Local::now().timestamp_millis();
    if LAST.swap(v, Ordering::Relaxed) != v || now - AT.load(Ordering::Relaxed) > 10_000 {
        AT.store(now, Ordering::Relaxed);
        let _ = paths::write_atomic(&mood_file(), format!("{mood} {}", rgb_on as u8).as_bytes());
    }
}

/// Trang thai mau cho cua so Cam / Sentry: lay tu HUD neu con moi (30 giay); HUD dang an thi tu suy:
/// dang nang cap / sao luu -> vang, con lai -> vong RGB theo cai dat
pub fn read_mood(cfg_rgb: bool) -> (u8, bool) {
    let f = mood_file();
    let fresh = std::fs::metadata(&f).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|e| e < std::time::Duration::from_secs(30));
    if fresh {
        if let Ok(s) = std::fs::read_to_string(&f) {
            let mut it = s.split_whitespace();
            if let (Some(Ok(m)), Some(r)) = (it.next().map(|x| x.parse::<u8>()), it.next()) {
                return (m.min(2), r == "1");
            }
        }
    }
    (if paths::state().join("system-busy.txt").exists() { 2 } else { 0 }, cfg_rgb)
}

/// Bo bien mau DUY NHAT cho moi trang mo trong HUD (anh 16/12/2026,
/// KB thiet-ke-ui): nen trung tinh giong khung HUD (pha nhe mau RGB dang chay), accent chi o vien / tieu de / muc dang chon /
/// chi bao; chu trang + chu phu xam trung tinh. Trang trong HUD khong duoc dung ma mau tho.
pub mod tok {
    use super::{c, dk, white, Color32};
    /// nen khung (= nen cac khung HUD)
    pub fn surface() -> Color32 { dk(0.09, 178) }
    /// the / hop con trong khung
    pub fn raised() -> Color32 { dk(0.14, 120) }
    /// o nhap chu
    pub fn field() -> Color32 { dk(0.05, 200) }
    pub fn hover() -> Color32 { dk(0.22, 165) }
    pub fn active() -> Color32 { dk(0.32, 210) }
    /// vien / vach (accent, do dam a)
    pub fn line(a: u8) -> Color32 { c(a) }
    /// accent day du (muc dang chon, chi bao)
    pub fn acc() -> Color32 { c(255) }
    /// accent sang (tieu de the, nhan) — doc duoc tren nen toi
    pub fn acc_text() -> Color32 {
        let (r, g, b) = super::accent();
        let l = |x: u8| (x as f32 + (255.0 - x as f32) * 0.3) as u8;
        Color32::from_rgb(l(r), l(g), l(b))
    }
    pub fn text() -> Color32 { white(240) }
    /// chu phu: xam trung tinh (khong pha xanh / do)
    pub fn mute() -> Color32 { Color32::from_rgb(168, 176, 184) }
    pub fn ok() -> Color32 { Color32::from_rgb(90, 235, 170) }
    pub fn warn() -> Color32 { Color32::from_rgb(255, 176, 84) }
    pub fn err() -> Color32 { Color32::from_rgb(255, 96, 88) }
    pub const FONT: &str = "hud";
}

fn white(a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(225, 245, 255, a)
}
fn hud_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(if NUM_FONT.with(|n| n.get()) { "hudnum" } else { "hud" }.into()))
}

thread_local! {
    /// Dang ve SO (dong ho, telemetry): dung font chu so deu chieu rong
    static NUM_FONT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Vi tri nhan "CO BAN MOI" vua ve o dai dau (de bat cu bam sau khi ve)
    static UPD_CHIP: std::cell::Cell<Option<Rect>> = const { std::cell::Cell::new(None) };
}

/// Ve (va do) chu bang font so: chu so deu chieu rong, so doi khong lam chu xe dich
fn with_num<R>(f: impl FnOnce() -> R) -> R {
    NUM_FONT.with(|n| n.set(true));
    let r = f();
    NUM_FONT.with(|n| n.set(false));
    r
}

/// Du lieu hien tren HUD (doc lai dinh ky, khong doc file moi khung hinh)
#[derive(Default, Clone)]
pub struct HudData {
    pub zalo: bool,
    pub zalo_text: String,
    pub tg: Option<bool>,
    pub tg_paired: bool,
    pub primary: String,
    pub primary_state: u8, // 0 ngu, 1 cho, 2 ban
    pub brain_ok: bool,
    pub agents: usize,
    pub voice: bool,
    pub owner: String,
    pub bot: String,
    pub schedules: Vec<(String, String, bool)>, // gio, tieu de, bao thuc
    /// bang LICH (15/12/2026): Google Calendar + lich hen DCB quanh thang dang xem
    pub cal: Vec<crate::gcal::Item>,
    pub cal_err: String,
    /// (tieu de, dang cho anh)
    pub tasks: Vec<(String, bool)>,
    /// Facebook trong khung web: (da dang nhap?, so thong bao)
    pub fb: (Option<bool>, Option<u32>),
    /// Messenger: 0 chua hoi anh, 1 tat (chi thong bao), 2 bat nhung chua dong bo, 3 da dong bo
    pub msg: u8,
    /// che do ban (t053): (nhan "DANG BAN TOI hh:mm", so nguoi da tra loi thay, tra loi thay da bi dung)
    pub busy: Option<(String, usize, bool)>,
    /// canh phong webcam (t062): (canh tu hh:mm, so lan bao dong)
    pub sentry: Option<(String, usize)>,
    /// id song song voi `tasks` (rong = viec dang cu, khong bam Done duoc)
    pub task_ids: Vec<String>,
    /// song song voi `tasks`: true = anh vua bam Done (con trong 10 giay hoan tac) — van nam tai cho, gach ngang
    pub task_struck: Vec<bool>,
    /// viec vua xong trong 3 gio: (nhan, id)
    pub done: Vec<(String, String)>,
    /// viec dang mo, day du (khung mo rong)
    pub task_items: Vec<TaskItem>,
    /// hoi thoai anh go tren HUD (o ra lenh)
    pub chat: Vec<ChatLine>,
    /// 0 ranh, 1 dang lam viec, 2 viec he thong
    pub mood: u8,
    pub mood_text: String,
    /// lenh gan day cua anh (da xac thuc), moi nhat truoc
    pub cmds: Vec<Cmd>,
    pub cpu: f32,
    pub ram: f32,
    pub disk_d: f32,
    pub disk_z: Option<f32>,
    pub host: String,
    /// may chay duoc bao lau (giay)
    pub up_secs: u64,
    /// mang (byte/giay)
    pub net_down: f32,
    pub net_up: f32,
    pub procs: usize,
    /// "HÀ NỘI 24°C · CÓ MÂY · ẨM 78%" (rong = chua lay duoc)
    pub weather: String,
    /// thanh pho trong config (rong = chua chon)
    pub weather_city: String,
    /// ban moi tren GitHub anh chua an (None = dang moi nhat / tat kiem)
    pub update: Option<crate::update::Release>,
    pub mail: MailInfo,
}

/// Gmail ca nhan qua plugin Antigravity co san (gmail.exe, chi doc). Anh chot 14/12/2026.
#[derive(Default, Clone)]
pub struct MailInfo {
    /// da kiem tra xong it nhat 1 lan
    pub checked: bool,
    /// None = chua biet
    pub authed: Option<bool>,
    pub plugin: bool,
    /// so thu chua doc (vd "3", "5+")
    pub unread: String,
    /// (nguoi gui, tieu de, gio)
    pub items: Vec<(String, String, String)>,
    /// doan dau tung thu (cung thu tu items; chi trong bo nho)
    pub snips: Vec<String>,
    /// link mo dung thu trong khung Gmail
    pub links: Vec<String>,
    /// gio lay thu lan cuoi (HH:MM)
    pub at: String,
    pub err: String,
}

/// Mot viec dang mo (so viec cua Primary)
#[derive(Default, Clone)]
pub struct TaskItem {
    pub id: String,
    pub text: String,
    pub status: String,
    pub updated: String,
    /// ghi chu moi nhat
    pub last: String,
    pub waiting: bool,
    /// vua xong (trong 3 gio): gach ngang, mo, xuong cuoi danh sach
    pub done: bool,
}

/// Mot dong hoi thoai tren o ra lenh HUD
#[derive(Default, Clone)]
pub struct ChatLine {
    /// true = anh go, false = bot tra loi
    pub me: bool,
    pub time: String,
    pub text: String,
}

/// Mot lenh anh gui bot
#[derive(Default, Clone)]
pub struct Cmd {
    pub ts: i64,
    pub time: String,
    /// "ZALO" | "TELEGRAM" | ten group
    pub chan: String,
    pub text: String,
    /// 0 chua lay, 1 dang xu ly, 2 da tra loi
    pub status: u8,
    /// link anh anh gui (chi https *.zdn.vn), xem truc tiep, khong luu dia
    pub img: Option<String>,
}

/// Anh trong bang lenh: chi nam trong RAM
enum Pic {
    Loading,
    Ready(egui::TextureHandle),
    Failed,
}

pub struct Hud {
    pub data: HudData,
    at: Option<Instant>,
    cpu_prev: Option<(u64, u64)>,
    pics: std::collections::HashMap<String, Pic>,
    pic_tx: std::sync::mpsc::Sender<(String, Option<egui::ColorImage>)>,
    pic_rx: std::sync::mpsc::Receiver<(String, Option<egui::ColorImage>)>,
    /// anh dang phong to trong HUD
    zoom: Option<String>,
    /// Khu lam viec dang mo trong HUD (thay cho bang tong quan). Anh yeu cau 14/12/2026
    ///: HUD va app la 2 cach dung ngang nhau -> moi trang thao tac ngay trong HUD.
    pub open: Option<HudPanel>,
    /// mau dang hien (chuyen dan ve mau trang thai)
    tint: [f32; 3],
    /// nhan viec he thong dang chay (vang)
    sys: Option<String>,
    /// o ra lenh
    input: String,
    send_err: Option<String>,
    focus_input: bool,
    // ---- hoat canh ----
    /// gon song tai diem bam: (vi tri, thoi diem)
    ripples: Vec<(Pos2, f64)>,
    /// khu lam viec bung ra tu o / khung vua bam
    origin_next: Option<Rect>,
    anim_from: Option<Rect>,
    anim_t0: f64,
    prev_open: Option<HudPanel>,
    last_work: Option<Rect>,
    /// dang thu ve: (tu vung, ve vung, thoi diem)
    closing: Option<(Rect, Option<Rect>, f64)>,
    /// chuot roi khung Viec/Lenh mo rong tu luc nay
    leave_at: Option<f64>,
    // ---- so lieu song ----
    tel_at: Option<Instant>,
    net_prev: Option<(Instant, u64, u64)>,
    /// gia tri thanh bar dang hien (chay dan toi so that)
    shown: [f32; 4],
    weather: std::sync::Arc<std::sync::Mutex<(Option<Instant>, String, String)>>,
    /// canh bao hologram: (chu, het luc)
    alert: Option<(String, f64)>,
    sec_seen: Option<std::time::SystemTime>,
    /// tam vong giua (canh bao hologram hien o day)
    ring_c: Option<Pos2>,
    /// ban kinh vong o khung hinh nay (None = vong khong ve, vd dang mo trang) - nut noi o tam vong
    ring_r: Option<f32>,
    mail: std::sync::Arc<std::sync::Mutex<(Option<Instant>, MailInfo)>>,
    /// tieng tick khi bam; tat = co file state/hud-sound.off
    sound_on: bool,
    /// id viec anh vua bam Done -> (thoi diem, trang thai cu) — hieu ung gach + hoan tac 10 giay
    task_fx: HashMap<String, (Instant, String)>,
    /// bang LICH: thang dang xem, ngay anh bam chon
    cal_ym: (i32, u32),
    cal_sel: Option<chrono::NaiveDate>,
    /// lich full (luc an HUD) da hien du: (vung, co chu, so dong) -> nhan bam o cuoi khung hinh
    cal_big_r: Option<(Rect, Ty, usize)>,
    /// lan cuoi anh re chuot / bam tren lich full
    cal_touch: f64,
    /// lich mo ra tu khoi ngay thang: 0 = thu gon, 1 = mo het (chay theo thoi gian ~300 ms)
    cal_k: f32,
    cal_t: f64,
    /// mau RGB luc ranh (Cai dat bot > Hanh vi bot)
    rgb_on: bool,
    /// anh bam Esc tren hop cuoc goi: an hop cho cuoc goi nay (KHONG tu choi), con chuong thi van nghe / nhan trong Messenger
    ring_hide: Option<String>,
    /// lan bam Done/hoan tac gan nhat: 0.8 giay sau do khong nhan bam (chong bam dup / bam lien tuc)
    task_cool: Option<Instant>,
    /// hop xac nhan Done dang mo: (id, nhan viec)
    confirm: Option<(String, String)>,
    /// tu an khung: tien do hien (giay hoat canh, 0 = an het)
    rv: f32,
    /// lan cuoi chuot con tren HUD
    rv_seen: f64,
    /// dang hien (true) hay dang an (false)
    rv_showing: bool,
    /// luc an het lan cuoi (de biet hien lai trong 10 giay)
    rv_zero_at: f64,
    /// lan hien nay chi mo dan (an/hien lai nhanh)
    fx_quick: bool,
    /// hieu ung tung o: 0..8 khung HUD, 9 trang mo, 10 hop xac nhan
    fx_kind: [u8; 11],
    fx_seed: u32,
    confirm_t0: f64,
    /// co chu goc HUD khung vua ve (de trang mo co chu theo ty le man)
    b_last: f32,
    /// nut MIC dang bi giu (push-to-talk bang chuot)
    mic_down: bool,
}

/// Noi dung mo trong khu lam viec cua HUD. Chu ve (App) ve noi dung vao `HudOut::work`.
/// Sau nay them camera: `HudPanel::Camera(id)` + 1 o "CAMERA" trong danh sach o; khung, nut dong,
/// Esc, bo cuc doc/ngang da dung chung san.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HudPanel {
    /// trang so i trong danh sach `pages` cua ham ve
    Page(usize),
    /// khung "Viec dang mo" mo rong (doc du ten + ghi chu)
    Tasks,
    /// khung "Lenh gan day" mo rong
    Cmds,
    /// khung Gmail mo rong (thu chua doc / nut ket noi)
    Mail,
    /// o ra lenh: anh go lenh ngay tren HUD (kenh "hud"), tra loi hien tai cho
    Console,
    /// ghi chu ban moi tren GitHub (bam nhan "CO BAN MOI" o dai dau)
    Update,
}

/// Ket qua 1 khung hinh HUD
pub struct HudOut {
    pub action: HudAction,
    /// khu lam viec: (noi dung, vung de chu ve) — None khi dang o bang tong quan / anh phong to
    pub work: Option<(HudPanel, Rect)>,
    /// do hien cua noi dung khu lam viec (hien dan sau khi khung bung xong)
    pub fade: f32,
}

impl Default for Hud {
    fn default() -> Self {
        let (pic_tx, pic_rx) = std::sync::mpsc::channel();
        Self { data: HudData::default(), at: None, cpu_prev: None, pics: Default::default(), pic_tx, pic_rx, zoom: None, open: None, tint: [CY.0 as f32, CY.1 as f32, CY.2 as f32], sys: None, input: String::new(), send_err: None, focus_input: false, ripples: vec![], origin_next: None, anim_from: None, anim_t0: 0.0, prev_open: None, last_work: None, closing: None, leave_at: None, tel_at: None, net_prev: None, shown: [0.0; 4], weather: Default::default(), alert: None, sec_seen: None, ring_c: None, ring_r: None, mail: { mail_cleanup(); Default::default() }, sound_on: !paths::state().join("hud-sound.off").exists(), task_fx: HashMap::new(), cal_ym: { let t = Local::now(); (t.year(), t.month()) }, cal_sel: None, cal_big_r: None, cal_touch: f64::MIN, cal_k: 0.0, cal_t: 0.0, rgb_on: true, ring_hide: None, task_cool: None, confirm: None, rv: 0.0, rv_seen: f64::MIN, rv_showing: false, rv_zero_at: f64::MIN, fx_quick: false, fx_kind: [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10], fx_seed: 1, confirm_t0: -1.0, b_last: 15.9, mic_down: false }
    }
}

fn pics_seq() -> usize {
    static SEQ: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// Chi xem anh tu may chu anh cua Zalo, qua https
fn photo_ok(u: &str) -> bool {
    reqwest::Url::parse(u).ok().is_some_and(|x| x.scheme() == "https" && x.host_str().is_some_and(|h| h.ends_with(".zdn.vn")))
}

/// "[Ảnh] <link>\nChú thích: ..." -> ("[Ảnh] chu thich", Some(link))
fn split_photo(t: &str) -> (String, Option<String>) {
    let t = t.trim();
    let Some(rest) = t.strip_prefix("[Ảnh]") else { return (t.to_string(), None) };
    let rest = rest.trim_start();
    let url = rest.split_whitespace().next().unwrap_or("").to_string();
    let cap = rest.split_once("Chú thích:").map(|x| x.1.trim().to_string()).filter(|s| !s.is_empty());
    let label = match cap {
        Some(c) => format!("[Ảnh] {c}"),
        None => "[Ảnh]".to_string(),
    };
    (label, photo_ok(&url).then_some(url))
}

/// Tai anh vao RAM (khong ghi dia, khong cache file), thu nho, gui ve vong ve
fn fetch_photo(url: String, tx: std::sync::mpsc::Sender<(String, Option<egui::ColorImage>)>) {
    std::thread::spawn(move || {
        const MAX: usize = 12 * 1024 * 1024;
        let img = (|| -> Option<egui::ColorImage> {
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().ok()?;
            let bytes = rt.block_on(async {
                let c = reqwest::Client::builder()
                    .timeout(Duration::from_secs(20))
                    .redirect(reqwest::redirect::Policy::custom(|a| if a.previous().len() < 5 && photo_ok(a.url().as_str()) { a.follow() } else { a.stop() }))
                    .build()
                    .ok()?;
                let mut r = c.get(&url).send().await.ok()?;
                if !r.status().is_success() || r.content_length().is_some_and(|n| n as usize > MAX) {
                    return None;
                }
                let mut buf = Vec::new();
                while let Some(ch) = r.chunk().await.ok()? {
                    buf.extend_from_slice(&ch);
                    if buf.len() > MAX {
                        return None;
                    }
                }
                Some(buf)
            })?;
            let im = image::load_from_memory(&bytes).ok()?.thumbnail(900, 900).to_rgba8();
            Some(egui::ColorImage::from_rgba_unmultiplied([im.width() as usize, im.height() as usize], im.as_raw()))
        })();
        let _ = tx.send((url, img));
    });
}

fn ft(f: windows_sys::Win32::Foundation::FILETIME) -> u64 {
    ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64
}

/// (tong, ban) thoi gian CPU tu luc may chay
fn cpu_times() -> Option<(u64, u64)> {
    use windows_sys::Win32::{Foundation::FILETIME, System::Threading::GetSystemTimes};
    let z = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut idle, mut kernel, mut user) = (z, z, z);
    // SAFETY: 3 con tro toi bien cuc bo hop le
    if unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } == 0 {
        return None;
    }
    let total = ft(kernel) + ft(user); // kernel da gom idle
    Some((total, total - ft(idle)))
}

fn ram_used() -> f32 {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    // SAFETY: cau truc khoi tao 0, dat dwLength dung kich thuoc
    let mut m: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    if unsafe { GlobalMemoryStatusEx(&mut m) } == 0 {
        return 0.0;
    }
    m.dwMemoryLoad as f32 / 100.0
}

/// Tong byte vao/ra cua card mang that (bo loopback, card ao, lop loc)
fn net_bytes() -> Option<(u64, u64)> {
    use windows_sys::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2};
    let mut t: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
    // SAFETY: GetIfTable2 cap phat bang, doc NumEntries dong roi FreeMibTable
    unsafe {
        if GetIfTable2(&mut t) != 0 || t.is_null() {
            return None;
        }
        let n = (*t).NumEntries as usize;
        let rows = std::slice::from_raw_parts((*t).Table.as_ptr(), n);
        let (mut i, mut o) = (0u64, 0u64);
        for r in rows {
            let f = r.InterfaceAndOperStatusFlags._bitfield;
            if f & 1 == 1 && f & 2 == 0 && r.Type != 24 && r.OperStatus == 1 {
                i += r.InOctets;
                o += r.OutOctets;
            }
        }
        FreeMibTable(t as *const _);
        Some((i, o))
    }
}

fn uptime_secs() -> u64 {
    // SAFETY: ham khong doi so
    unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() / 1000 }
}

fn human_rate(b: f32) -> String {
    if b >= 1024.0 * 1024.0 {
        format!("{:.1} MB/s", b / 1024.0 / 1024.0)
    } else {
        format!("{:.0} kB/s", b / 1024.0)
    }
}

/// Thoi tiet theo config (Open-Meteo), 15 phut/lan, chay nen. Chi ghi ket qua neu cau hinh chua doi trong luc lay.
fn fetch_weather(slot: std::sync::Arc<std::sync::Mutex<(Option<Instant>, String, String)>>, key: String, city: String, lat: f64, lon: f64, units: String) {
    std::thread::spawn(move || {
        let line = crate::weather::current_line(&city, lat, lon, &units);
        if let (Ok(mut s), Some(l)) = (slot.lock(), line) {
            if s.2 == key {
                s.1 = l;
            }
        }
    });
}

fn gmail_exe() -> PathBuf {
    PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default()).join(".gemini").join("antigravity-cli").join("plugin_bin").join("gmail").join("gmail.exe")
}

/// "Nguyen Van A <a@x.com>" -> "Nguyen Van A"
fn mail_name(s: &str) -> String {
    let s = s.trim();
    let n = s.split('<').next().unwrap_or(s).trim().trim_matches('"').trim();
    if n.is_empty() { s.trim_matches(['<', '>']).to_string() } else { n.to_string() }
}

/// Xoa file thu tam con sot (vd DCB bi tat giua chung luc dang lay thu)
fn mail_cleanup() {
    let dir = paths::data().join("gmail");
    let _ = std::fs::remove_file(dir.join("gmail-inbox.json"));
    let _ = std::fs::remove_file(dir.join("gmail-unread.json"));
}

static MAIL_BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// anh bam LAM MOI
/// Gmail tu khung web (gui cap nhat moi khung hinh); None = chua co khung
pub static WEB_MAIL: std::sync::Mutex<Option<MailInfo>> = std::sync::Mutex::new(None);
/// Facebook: (da dang nhap?, so thong bao)
pub static WEB_FB: std::sync::Mutex<(Option<bool>, Option<u32>)> = std::sync::Mutex::new((None, None));
/// Anh bam 1 thu tren o GMAIL -> gui mo dung thu do trong khung
/// Khung GMAIL tren HUD dang hien Messenger (doi tieu de / goi y)
pub static WEB_FB_VIEW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub static WEB_OPEN: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
/// id gia cua hop xac nhan "tat che do ban" (khong trung id viec t###)
const BUSY_OFF: &str = "__busy_off__";
const SENTRY_TOGGLE: &str = "__sentry__";
/// Messenger (xem HudData::msg)
pub static WEB_MSG: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
static MAIL_REQ: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Doc file JSON do PowerShell ghi (UTF-16 co BOM hoac UTF-8)
fn read_json_any(p: &std::path::Path) -> Option<serde_json::Value> {
    let b = std::fs::read(p).ok()?;
    let t = if b.len() >= 2 && b[0] == 0xFF && b[1] == 0xFE {
        let u: Vec<u16> = b[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        String::from_utf16_lossy(&u)
    } else {
        String::from_utf8_lossy(b.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(&b)).to_string()
    };
    serde_json::from_str(t.trim()).ok()
}

/// Thu chua doc (chi so luong + nguoi gui + tieu de) qua DANG NHAP CUA ANTIGRAVITY.
/// gmail.exe chay rieng khong co dang nhap (Google chan client mac dinh, 403 restricted_client); chi khi
/// chay ben trong agy thi Antigravity moi cap quyen. Nen DCB goi agy che do khong hoi (-p) voi quyen PHIEN
/// (--settings, khong luu vao settings.json cua agy) chi cho dung 2 lenh readonly, ket qua ghi ra file trong
/// data\gmail (mo hinh khong doc noi dung thu); DCB lay tieu de roi XOA file ngay. --sandbox bat.
fn fetch_mail(slot: std::sync::Arc<std::sync::Mutex<(Option<Instant>, MailInfo)>>) {
    use std::sync::atomic::Ordering;
    if MAIL_BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        let mut mi = MailInfo { checked: true, plugin: gmail_exe().exists(), ..Default::default() };
        let agy = crate::agents::agy_path();
        if mi.plugin && agy.is_some() {
            let dir = paths::data().join("gmail");
            let _ = std::fs::create_dir_all(&dir);
            let (fi, fu) = (dir.join("gmail-inbox.json"), dir.join("gmail-unread.json"));
            let _ = std::fs::remove_file(&fi);
            let _ = std::fs::remove_file(&fu);
            let exe = gmail_exe().to_string_lossy().to_string();
            let c1 = format!("{exe} readonly get-label INBOX --json > gmail-inbox.json");
            let c2 = format!("{exe} readonly read \"is:unread in:inbox\" --max 5 --json > gmail-unread.json");
            let settings = serde_json::json!({ "permissions": { "allow": [format!("command({c1})"), format!("command({c2})")] } });
            let sf = dir.join("agy-session-settings.json");
            let _ = std::fs::write(&sf, settings.to_string());
            let prompt = format!("Run these two shell commands, each exactly verbatim, and nothing else. Command 1: {c1}   Command 2: {c2}   Do not open or read the output files. Reply with only the word DONE.");
            use std::os::windows::process::CommandExt;
            let out = std::process::Command::new(agy.unwrap())
                .current_dir(&dir)
                .args(["-p", &prompt, "--settings"])
                .arg(&sf)
                .args(["--sandbox", "--effort", "low", "--print-timeout", "150s", "--output-format", "stream-json"])
                .creation_flags(0x0800_0000)
                .stdin(std::process::Stdio::null())
                .output();
            let log = out.map(|o| String::from_utf8_lossy(&o.stdout).to_string() + &String::from_utf8_lossy(&o.stderr)).unwrap_or_default();
            let inbox = read_json_any(&fi);
            let list = read_json_any(&fu);
            // khong giu noi dung thu tren dia
            let _ = std::fs::remove_file(&fi);
            let _ = std::fs::remove_file(&fu);
            if let Some(v) = inbox {
                mi.authed = Some(true);
                mi.unread = v["messagesUnread"].as_u64().map(|n| n.to_string()).unwrap_or_default();
                for m in list.as_ref().and_then(|l| l.as_array()).into_iter().flatten() {
                    let h = |name: &str| {
                        m["payload"]["headers"].as_array().into_iter().flatten().find(|x| x["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(name))).and_then(|x| x["value"].as_str()).unwrap_or("").to_string()
                    };
                    let when = m["internalDate"].as_str().and_then(|x| x.parse::<i64>().ok()).and_then(chrono::DateTime::from_timestamp_millis).map(|t| t.with_timezone(&chrono::Local).format("%d/%m %H:%M").to_string()).unwrap_or_default();
                    mi.items.push((mail_name(&h("From")), h("Subject"), when));
                }
                mi.at = chrono::Local::now().format("%H:%M").to_string();
            } else {
                let l = log.to_lowercase();
                if l.contains("needs authentication") || l.contains("no credentials found") || l.contains("sign in") {
                    mi.authed = Some(false);
                } else if l.contains("quota") {
                    mi.err = "hết lượt dùng Antigravity, thử lại sau".into();
                } else {
                    mi.err = "chưa lấy được thư qua Antigravity".into();
                }
            }
        }
        // nhat ky: chi trang thai + so luong, khong ghi nguoi gui / tieu de
        let st = match (mi.authed, mi.err.is_empty()) {
            (Some(true), _) => format!("Gmail qua Antigravity: {} thư chưa đọc, lấy {} tiêu đề", if mi.unread.is_empty() { "?" } else { &mi.unread }, mi.items.len()),
            (Some(false), _) => "Gmail qua Antigravity: Antigravity chưa đăng nhập Gmail".to_string(),
            (_, false) => format!("Gmail qua Antigravity: {}", mi.err),
            _ => "Gmail: chưa có plugin Gmail hoặc agy".to_string(),
        };
        crate::paths::log_line("agentbot.log", &st);
        if let Ok(mut s) = slot.lock() {
            s.1 = mi;
        }
        MAIL_BUSY.store(false, Ordering::SeqCst);
    });
}

/// Tieng tick nhe (WAV 16-bit trong RAM): 28ms, 2.6kHz tat dan, am luong nho
fn tick_wav() -> &'static [u8] {
    static W: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    W.get_or_init(|| {
        let rate = 44100u32;
        let n = (rate as f32 * 0.028) as usize;
        let mut pcm = Vec::with_capacity(n * 2);
        for i in 0..n {
            let t = i as f32 / rate as f32;
            let env = (-t / 0.0055).exp() * (t / 0.0006).min(1.0);
            let v = ((t * 2600.0 * std::f32::consts::TAU).sin() * 0.8 + (t * 5200.0 * std::f32::consts::TAU).sin() * 0.2) * env * 0.16;
            pcm.extend_from_slice(&((v * 32767.0) as i16).to_le_bytes());
        }
        let mut w = Vec::with_capacity(44 + pcm.len());
        w.extend_from_slice(b"RIFF");
        w.extend_from_slice(&(36 + pcm.len() as u32).to_le_bytes());
        w.extend_from_slice(b"WAVEfmt ");
        w.extend_from_slice(&16u32.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes());
        w.extend_from_slice(&rate.to_le_bytes());
        w.extend_from_slice(&(rate * 2).to_le_bytes());
        w.extend_from_slice(&2u16.to_le_bytes());
        w.extend_from_slice(&16u16.to_le_bytes());
        w.extend_from_slice(b"data");
        w.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
        w.extend_from_slice(&pcm);
        w
    })
}

fn play_tick() {
    if fullscreen_app_active() {
        return; // game / app toan man hinh dang o truoc: im lang
    }
    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
    // SAFETY: bo dem WAV tinh, song suot chuong trinh (SND_ASYNC doc sau khi ham tra ve)
    unsafe {
        PlaySoundW(tick_wav().as_ptr() as *const u16, std::ptr::null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT);
    }
}

/// Ty le da dung cua o dia (None = khong truy cap duoc)
fn disk_used(root: &str) -> Option<f32> {
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let w: Vec<u16> = root.encode_utf16().chain([0]).collect();
    let (mut free, mut total, mut tfree) = (0u64, 0u64, 0u64);
    // SAFETY: chuoi UTF-16 ket thuc 0, con tro toi bien cuc bo
    if unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut free, &mut total, &mut tfree) } == 0 || total == 0 {
        return None;
    }
    Some(1.0 - tfree as f32 / total as f32)
}

/// Tieu de ngan: cau dau, toi da ~70 ky tu
fn short_title(s: &str) -> String {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let cut = s.find(". ").or_else(|| s.find("; ")).unwrap_or(s.len());
    s[..cut].trim_end_matches(['.', ';', ':', ' ']).to_string()
}

/// Viec dang mo, doc thang so viec cua Primary: brain/memory/tasks.jsonl (dong moi nhat cua moi id thang).
/// Khong co file do thi doc brain/TASKS.md (dong "- [ ] ...").
fn open_tasks(cfg: &Config) -> Vec<TaskItem> {
    let dir = brain::dir(cfg);
    if let Ok(t) = std::fs::read_to_string(dir.join("memory").join("tasks.jsonl")) {
        let mut last: std::collections::BTreeMap<String, serde_json::Value> = Default::default();
        for l in t.lines() {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(l.trim()) {
                if let Some(id) = v["id"].as_str() {
                    last.insert(id.to_string(), v);
                }
            }
        }
        // viec xong trong 3 gio gan day van hien (gach ngang) de anh thay cai vua xong
        let recent = |v: &serde_json::Value| {
            v["updated"].as_str().and_then(|u| chrono::NaiveDateTime::parse_from_str(u, "%Y-%m-%d %H:%M").ok()).is_some_and(|u| Local::now().naive_local() - u < chrono::Duration::hours(3))
        };
        let mut out: Vec<TaskItem> = last
            .iter()
            .filter(|(_, v)| match v["status"].as_str() {
                Some("huy") => false,
                Some("xong") => recent(v),
                _ => true,
            })
            .map(|(id, v)| TaskItem {
                id: id.clone(),
                text: v["text"].as_str().unwrap_or("").trim().to_string(),
                status: v["status"].as_str().unwrap_or("").to_string(),
                updated: v["updated"].as_str().unwrap_or("").to_string(),
                last: v["log"].as_array().and_then(|a| a.last()).and_then(|x| x.as_str()).unwrap_or("").to_string(),
                waiting: v["status"].as_str() == Some("cho_anh"),
                done: v["status"].as_str() == Some("xong"),
            })
            .collect();
        out.reverse(); // viec moi nhat truoc
        // thu tu viec xong / dang mo do refresh() sap (viec anh vua bam Done nam yen 10 giay)
        return out;
    }
    let Ok(t) = std::fs::read_to_string(dir.join("TASKS.md")) else { return vec![] };
    t.lines().filter_map(|l| l.trim().strip_prefix("- [ ]").map(|x| x.trim().to_string())).filter(|x| !x.is_empty()).map(|x| TaskItem { text: x, ..Default::default() }).collect()
}

fn json_files(dir: PathBuf) -> Vec<PathBuf> {
    std::fs::read_dir(dir).map(|it| it.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect()).unwrap_or_default()
}

/// Lenh gan day cua anh (chi tin cua anh, dung chu ky), moi nhat truoc, kem trang thai
fn owner_cmds(cfg: &Config) -> Vec<Cmd> {
    let Ok(key) = crate::inbox::hmac_key() else { return vec![] };
    // tin da tra loi: reply_to trong outbox (da gui + dang cho gui)
    let mut sent = json_files(paths::outbox_sent());
    sent.sort();
    let mut replied = std::collections::HashSet::new();
    for p in sent.iter().rev().take(150).chain(json_files(paths::outbox()).iter()) {
        if let Ok(v) = std::fs::read(p).map_err(|_| ()).and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).map_err(|_| ())) {
            // reply --to <id> ghi reply_to; send-to (gui nguoi khac / group theo lenh anh) ghi because = id tin anh
            // -> ca hai deu tinh la da xu ly
            for k in ["reply_to", "because"] {
                if let Some(r) = v[k].as_str().filter(|r| !r.is_empty()) {
                    replied.insert(r.to_string());
                }
            }
        }
    }
    let mut msgs: Vec<(PathBuf, bool)> = json_files(paths::inbox()).into_iter().map(|p| (p, true)).chain(json_files(paths::inbox_processed()).into_iter().map(|p| (p, false))).collect();
    msgs.sort_by(|a, b| a.0.file_name().cmp(&b.0.file_name()));
    let mut out = vec![];
    for (p, pending) in msgs.iter().rev().take(60) {
        let Ok(m) = crate::inbox::read_in(p) else { continue };
        if !cfg.is_owner(&m.from_uid) || !m.sig_ok(&key) {
            continue;
        }
        let time = chrono::DateTime::from_timestamp_millis(m.ts).map(|d| d.with_timezone(&Local).format("%H:%M").to_string()).unwrap_or_default();
        let chan = match (&m.group_name, m.channel.as_deref()) {
            (Some(g), _) if !g.trim().is_empty() => g.trim().to_uppercase(),
            (_, _) if m.group_id.is_some() => "GROUP".into(),
            (_, Some("telegram")) => "TELEGRAM".into(),
            (_, Some("hud")) => "HUD".into(),
            _ => "ZALO".into(),
        };
        let (text, img) = split_photo(&m.text);
        let text: String = text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(600).collect();
        let status = if *pending { 0 } else if replied.contains(&m.id) { 2 } else { 1 };
        out.push(Cmd { ts: m.ts, time, chan, text, status, img });
        if out.len() >= 10 {
            break;
        }
    }
    out
}

/// Hoi thoai anh go tren HUD: tin anh (kenh "hud", dung chu ky) + tra loi cua bot (outbox HUD-*), cu truoc
fn hud_chat(cfg: &Config) -> Vec<ChatLine> {
    let Ok(key) = crate::inbox::hmac_key() else { return vec![] };
    let mut files: Vec<PathBuf> = json_files(paths::inbox()).into_iter().chain(json_files(paths::inbox_processed())).chain(json_files(paths::inbox_fallback())).collect();
    files.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
    let mut mine = vec![];
    for p in files.iter().rev().take(300) {
        let Ok(m) = crate::inbox::read_in(p) else { continue };
        if m.channel.as_deref() == Some("hud") && cfg.is_owner(&m.from_uid) && m.sig_ok(&key) {
            mine.push(m);
            if mine.len() >= 20 {
                break;
            }
        }
    }
    mine.reverse();
    let ids: std::collections::HashSet<&str> = mine.iter().map(|m| m.id.as_str()).collect();
    let mut outs: Vec<PathBuf> = json_files(paths::outbox_sent()).into_iter().filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("HUD-"))).collect();
    outs.extend(json_files(paths::outbox()));
    let mut replies: std::collections::HashMap<String, Vec<(String, ChatLine)>> = Default::default();
    for p in outs {
        let Ok(o) = std::fs::read(&p).map_err(|_| ()).and_then(|b| serde_json::from_slice::<crate::inbox::OutMsg>(&b).map_err(|_| ())) else { continue };
        if !ids.contains(o.reply_to.as_str()) || !o.to_contact.is_empty() || matches!(o.kind.as_str(), "react" | "typing" | "react_other") {
            continue;
        }
        let name = p.file_name().map(|n| n.to_string_lossy().trim_start_matches("HUD-").to_string()).unwrap_or_default();
        let time = std::fs::metadata(&p).and_then(|m| m.modified()).map(|t| chrono::DateTime::<Local>::from(t).format("%H:%M").to_string()).unwrap_or_default();
        replies.entry(o.reply_to.clone()).or_default().push((name, ChatLine { me: false, time, text: o.render() }));
    }
    let mut out = vec![];
    for m in mine {
        let time = chrono::DateTime::from_timestamp_millis(m.ts).map(|d| d.with_timezone(&Local).format("%H:%M").to_string()).unwrap_or_default();
        out.push(ChatLine { me: true, time, text: m.text.clone() });
        if let Some(mut r) = replies.remove(&m.id) {
            r.sort_by(|a, b| a.0.cmp(&b.0));
            out.extend(r.into_iter().map(|x| x.1));
        }
    }
    out
}

/// Viec he thong dang chay (HUD chuyen vang): sao luu, nhan Primary/dev dat, dong bo NAS
fn system_busy() -> Option<String> {
    let fresh = |m: std::fs::Metadata, secs: u64| m.modified().ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d.as_secs() < secs);
    if let Ok(rd) = std::fs::read_dir(paths::state()) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.starts_with("backup-") && n.ends_with(".lock") && e.metadata().is_ok_and(|m| fresh(m, 6 * 3600)) {
                return Some("ĐANG SAO LƯU".into());
            }
        }
    }
    // nhan do Primary / phien dev ghi khi lam viec he thong dai (cap nhat, khoi phuc...): het han sau 30 phut;
    // "ĐANG NÂNG CẤP": het han sau 2 gio, dev xoa khi cai xong
    let f = paths::state().join("system-busy.txt");
    if let Ok(m) = std::fs::metadata(&f) {
        let s: String = std::fs::read_to_string(&f).unwrap_or_default().trim().chars().take(40).collect::<String>().to_uppercase();
        if fresh(m, if s.contains("NÂNG CẤP") { 7200 } else { 1800 }) {
            return Some(if s.is_empty() { "ĐANG BẢO TRÌ".into() } else { s });
        }
    }
    if crate::winhide::processes().iter().any(|p| p == "robocopy.exe") {
        return Some("ĐANG ĐỒNG BỘ NAS".into());
    }
    None
}

impl Hud {
    /// (chi --preview) phong to anh dau tien da tai xong
    /// Xem truoc: gia lap anh vua bam 1 lan vao o trang i
    /// 100 = Viec dang mo, 101 = Lenh gan day, 102 = o ra lenh
    /// Thoi gian (giay) tu luc noi dung khu lam viec bat dau hien — cho cac the trong trang dung len lech pha
    /// Co chu goc cua HUD (tinh tu kich thuoc man), de trang mo co theo ty le
    pub fn base(&self) -> f32 {
        self.b_last
    }

    pub fn work_age(&self, now: f64) -> f64 {
        now - self.anim_t0 - 0.16
    }

    /// Dang hoi xac nhan (khoa khu lam viec phia sau)
    pub fn modal(&self) -> bool {
        // cuoc goi dang do chuong: an khung web (cua so con WebView2 nam DE LEN hop NHAN / TU CHOI)
        let ring = crate::fbweb::ring().filter(|r| self.ring_hide.as_deref() != Some(r.0.as_str()));
        self.confirm.is_some() || ring.is_some() || (crate::gui::preview() && std::env::var("DCB_PREVIEW_RING").is_ok())
    }

    /// (chi --preview, DCB_PREVIEW_DONE=1) gia lap anh bam dup ✓ o dong dau: lan 2 phai bi bo qua (chong bam dup)
    pub fn preview_done(&mut self) {
        let ids: Vec<String> = self.data.task_ids.iter().zip(self.data.task_struck.iter()).filter(|(i, s)| !i.is_empty() && !**s).map(|(i, _)| i.clone()).collect();
        if let Some(first) = ids.first() {
            if std::env::var("DCB_PREVIEW_DONE").as_deref() == Ok("ask") {
                self.confirm = Some((first.clone(), first.clone()));
                return;
            }
            self.mark_task(first, true);
            // dong ke tiep truot len? khong: dong vua bam nam yen; lan bam thu 2 ngay sau do bi chan
            if let Some(second) = ids.get(1) {
                self.mark_task(second, true);
            }
        }
    }

    pub fn preview_select(&mut self, i: usize) {
        self.open = Some(match i {
            100 => HudPanel::Tasks,
            101 => HudPanel::Cmds,
            102 => HudPanel::Console,
            103 => HudPanel::Mail,
            104 => HudPanel::Update,
            _ => HudPanel::Page(i),
        });
    }

    /// Ket qua gui lenh tu o ra lenh
    pub fn sent(&mut self, text: &str, res: anyhow::Result<String>) {
        match res {
            Ok(_) => {
                self.send_err = None;
                self.data.chat.push(ChatLine { me: true, time: Local::now().format("%H:%M").to_string(), text: text.trim().to_string() });
                self.at = None; // doc lai ngay
            }
            Err(e) => {
                self.input = text.to_string();
                self.send_err = Some(format!("Chưa gửi được: {e:#}"));
            }
        }
        self.focus_input = true;
    }

    pub fn preview_zoom(&mut self) {
        self.zoom = self.data.cmds.iter().filter_map(|c| c.img.clone()).find(|u| matches!(self.pics.get(u), Some(Pic::Ready(_))));
    }

    /// Cap nhat du lieu: trang thai moi 1 giay, file moi 3 giay
    /// Lich FULL luc HUD an (anh 15/12 "khi hien hud ra thi phan lich chi can display o day
    /// [khoi ngay thang dau HUD] thoi, con luc an di thi display full"). Hien dan khi cac bang da thu ve; bam duoc
    /// (doi thang, chon ngay) ma HUD khong hien lai — nhan bam o cuoi khung hinh (tren cac bang an).
    /// Sua 15/12: chi 1 khoi lich — o man ngang lich mo ra NGAY DUOI khoi ngay thang goc
    /// tren-trai (nhu khoi do keo dai xuong), HUD hien lai thi thu ve. Mo/thu bang truot xuong ~300 ms, khong mo dan.
    fn cal_big(&mut self, p: &egui::Painter, area: Rect, ty: Ty, portrait: bool) {
        use chrono::Datelike;
        let now = p.ctx().input(|i| i.time);
        self.cal_t = now;
        // lich mo / khep CUNG NHIP voi cac khung (cung tien do rv, cung duong cong): HUD hien -> lich khep, HUD an -> lich mo
        let km = std::env::var("DCB_PREVIEW_CALK").ok().and_then(|v| v.parse::<f32>().ok()).map(|v| 1.0 - v).unwrap_or_else(|| self.rv_k(0));
        self.cal_k = 1.0 - km;
        let hk = self.cal_k;
        self.cal_big_r = None;
        if hk <= 0.0 || area.width() < ty.b * 10.0 {
            return;
        }
        // an lau hon 1 phut va anh khong dung lich: ve lai thang nay, bo ngay dang chon
        let t = Local::now();
        if self.rv <= 0.0 && now - self.rv_zero_at.max(self.cal_touch) > 60.0 && (self.cal_sel.is_some() || self.cal_ym != (t.year(), t.month())) {
            self.cal_ym = (t.year(), t.month());
            self.cal_sel = None;
            self.at = None;
        }
        let big = Ty { b: ty.b * if portrait { 1.45 } else { 1.3 } };
        let fixed = sched_fixed(big);
        let fit = (((area.height() - fixed) / big.row()).floor() as i32).clamp(2, 10) as usize;
        // khung co theo so viec that (it nhat 3 dong), khong de khoang trong thua
        let have = match self.cal_sel {
            Some(dsel) => crate::gcal::on_day(&self.data.cal, dsel).len(),
            None => crate::gcal::upcoming(&self.data.cal, 10).len(),
        };
        let rows = have.clamp(3, fit.max(3)).min(fit);
        let r = Rect::from_min_size(area.min, Vec2::new(area.width(), (fixed + rows as f32 * big.row()).min(area.height().max(fixed))));
        // truot NGANG: HUD hien -> lich truot sang phai va mo dan, cot trai tu mep trai vao nhu day lich di;
        // HUD an -> lich tu ben phai truot ve dung cho, hien dan. Cung tien do / duong cong voi cac khung, khong co gian doc.
        let e = ease(km);
        let rr = r.translate(Vec2::new(e * r.width() * 0.6, 0.0));
        let mut q = p.clone();
        q.multiply_opacity(1.0 - e);
        draw_schedule(&q, None, rr, big, &self.data, self.cal_ym, self.cal_sel, rows);
        if hk >= 0.99 {
            self.cal_big_r = Some((r, big, rows));
        }
    }

    fn cal_act(&mut self, a: CalAct) {
        use chrono::Datelike;
        match a {
            CalAct::Shift(k) => {
                self.cal_ym = crate::gcal::shift(self.cal_ym.0, self.cal_ym.1, k);
                self.cal_sel = None;
            }
            CalAct::Today => {
                let t = Local::now();
                self.cal_ym = (t.year(), t.month());
                self.cal_sel = None;
            }
            CalAct::Day(d) => {
                self.cal_sel = if self.cal_sel == Some(d) { None } else { Some(d) };
                if (d.year(), d.month()) != self.cal_ym {
                    self.cal_ym = (d.year(), d.month());
                }
            }
        }
        // lay ngay du lieu thang moi, khong cho chu ky lam moi
        self.at = None;
    }

    pub fn refresh(&mut self, cfg: &Config, st: &crate::daemon::UiState, bot: &str) {
        let console = self.open == Some(HudPanel::Console);
        let slow = self.at.is_none_or(|t| t.elapsed() > Duration::from_secs(if console { 1 } else { 3 }));
        let d = &mut self.data;
        d.zalo = st.connected;
        d.zalo_text = if st.connected { "ĐÃ KẾT NỐI".into() } else { "MẤT KẾT NỐI".into() };
        let has_tok = crate::telegram::token_file().exists();
        d.tg_paired = cfg.telegram_owner_id.is_some();
        d.tg = has_tok.then(|| crate::telegram::status().state == "Đã kết nối" && cfg.telegram_owner_id.is_some());
        let ps = state::primary();
        (d.primary, d.primary_state) = match ps {
            state::Primary::Armed => ("CHỜ LỆNH".into(), 1),
            state::Primary::Busy => ("ĐANG XỬ LÝ".into(), 2),
            state::Primary::Asleep => ("ĐANG NGỦ".into(), 0),
        };
        d.agents = st.agents.iter().filter(|a| a.ready && cfg.allowed_agents.contains(&a.id)).count();
        d.voice = !cfg.voice_engine.trim().is_empty();
        d.owner = cfg.owner_name.clone().unwrap_or_else(|| "anh".into());
        d.bot = bot.to_string();
        // mau theo trang thai: vang viec he thong > do dang lam (Primary dang xu ly / tin anh chua xong) > xanh
        let now_ms = Local::now().timestamp_millis();
        let pending = d.cmds.iter().any(|c| c.status == 0 || (c.status == 1 && now_ms - c.ts < 15 * 60 * 1000));
        d.mood = if self.sys.is_some() { 2 } else if ps == state::Primary::Busy || pending { 1 } else { 0 };
        d.mood_text = self.sys.clone().unwrap_or_default();
        self.rgb_on = cfg.hud_rgb;
        if !crate::gui::preview() {
            publish_mood(d.mood, self.rgb_on);
        }
        if let Some(m) = std::env::var("DCB_PREVIEW_MOOD").ok().and_then(|v| v.parse::<u8>().ok()) {
            d.mood = m;
            d.mood_text = "ĐANG SAO LƯU".into();
        }
        if std::env::var("DCB_PREVIEW_ALERT").is_ok() && self.alert.is_none() {
            self.alert = Some(("NOT AUTHORIZED · ĐÃ TỪ CHỐI NGƯỜI LẠ".into(), 0.0));
        }
        if self.tel_at.is_none_or(|t| t.elapsed() >= Duration::from_secs(1)) {
            self.tel_at = Some(Instant::now());
            if let Some(now_t) = cpu_times() {
                if let Some((t0, b0)) = self.cpu_prev {
                    let (dt, db) = (now_t.0.saturating_sub(t0), now_t.1.saturating_sub(b0));
                    if dt > 0 {
                        d.cpu = (db as f32 / dt as f32).clamp(0.0, 1.0);
                    }
                }
                self.cpu_prev = Some(now_t);
            }
            d.ram = ram_used();
            d.up_secs = uptime_secs();
            if let Some((i, o)) = net_bytes() {
                let now_i = Instant::now();
                if let Some((t0, i0, o0)) = self.net_prev {
                    let dt = now_i.duration_since(t0).as_secs_f32().max(0.2);
                    d.net_down = i.saturating_sub(i0) as f32 / dt;
                    d.net_up = o.saturating_sub(o0) as f32 / dt;
                }
                self.net_prev = Some((now_i, i, o));
            }
        }
        if !slow {
            return;
        }
        self.at = Some(Instant::now());
        d.update = if crate::gui::preview() && std::env::var("DCB_PREVIEW_UPDATE").is_ok() {
            let (a, b, c) = crate::update::parse_ver(crate::update::current()).unwrap_or_default();
            let tag = format!("v{a}.{b}.{}", c + 1);
            Some(crate::update::Release {
                name: tag.clone(),
                tag,
                url: "https://github.com/".into(),
                notes: "- Ví dụ ghi chú phát hành: sửa lỗi, thêm tính năng.\n- Cập nhật: git pull rồi build lại.".into(),
                published: "2026-12-20".into(),
            })
        } else {
            crate::update::for_hud(cfg)
        };
        d.brain_ok = brain::available(cfg);
        let now = Local::now();
        let mut sc: Vec<(chrono::DateTime<Local>, String, bool)> = scheduler::list(cfg)
            .into_iter()
            .filter(|s| s.state == "pending" || s.state == "firing")
            .map(|s| (s.due_at(), s.title.clone(), s.alarm))
            .filter(|(t, _, _)| *t <= now + chrono::Duration::hours(24))
            .collect();
        sc.sort_by_key(|x| x.0);
        d.schedules = sc.into_iter().take(7).map(|(t, title, a)| (t.format("%H:%M").to_string(), title, a)).collect();
        crate::gcal::want(self.cal_ym.0, self.cal_ym.1);
        d.cal = crate::gcal::items(cfg, self.cal_ym.0, self.cal_ym.1);
        d.cal_err = crate::gcal::error();
        let label = |t: &TaskItem| if t.id.is_empty() { short_title(&t.text) } else { format!("{} {}", t.id, short_title(&t.text)) };
        // viec anh vua bam Done: nam yen tai cho trong 10 giay (khong de viec khac truot vao duoi con tro), het han moi xuong cuoi
        let fresh: std::collections::HashSet<String> = self.task_fx.iter().filter(|(_, (t0, _))| t0.elapsed().as_secs_f64() < UNDO_S).map(|(k, _)| k.clone()).collect();
        let stay = |t: &TaskItem| !t.done || fresh.contains(&t.id);
        d.task_items = open_tasks(cfg);
        d.task_items.sort_by_key(|t| !stay(t));
        d.tasks = d.task_items.iter().filter(|t| stay(t)).map(|t| (label(t), t.waiting && !t.done)).collect();
        d.task_ids = d.task_items.iter().filter(|t| stay(t)).map(|t| t.id.clone()).collect();
        d.task_struck = d.task_items.iter().filter(|t| stay(t)).map(|t| t.done).collect();
        d.done = d.task_items.iter().filter(|t| !stay(t)).map(|t| (label(t), t.id.clone())).collect();
        d.cmds = owner_cmds(cfg);
        if console {
            d.chat = hud_chat(cfg);
        }
        self.sys = system_busy();
        // anh: tai link moi, bo anh khong con trong bang (giai phong RAM)
        let want: std::collections::HashSet<String> = d.cmds.iter().filter_map(|c| c.img.clone()).collect();
        self.pics.retain(|u, _| want.contains(u));
        for u in want {
            if !self.pics.contains_key(&u) {
                self.pics.insert(u.clone(), Pic::Loading);
                fetch_photo(u, self.pic_tx.clone());
            }
        }
        // thoi tiet: 15 phut/lan (lay lai sau 2 phut neu loi)
        {
            let mut w = self.weather.lock().unwrap();
            let key = crate::weather::key(&cfg.weather_city, cfg.weather_lat, cfg.weather_lon, &cfg.weather_units);
            if w.2 != key {
                // doi thanh pho / don vi -> bo dong cu, lay lai ngay
                *w = (None, String::new(), key.clone());
            }
            self.data.weather_city = cfg.weather_city.trim().to_string();
            let coords = cfg.weather_lat.zip(cfg.weather_lon).filter(|_| !cfg.weather_city.trim().is_empty());
            let due = coords.is_some() && match w.0 {
                None => true,
                Some(t) => t.elapsed() > Duration::from_secs(if w.1.is_empty() { 120 } else { 900 }),
            };
            if due {
                w.0 = Some(Instant::now());
                let (lat, lon) = coords.unwrap_or_default();
                fetch_weather(self.weather.clone(), key, cfg.weather_city.clone(), lat, lon, cfg.weather_units.clone());
            }
            self.data.weather = w.1.clone();
        }
        // Gmail qua Antigravity (~17 nghin token + ~20 giay moi lan): CHI lay khi anh bam LAM MOI, khong tu lam moi
        {
            let mut m = self.mail.lock().unwrap();
            if MAIL_REQ.swap(false, std::sync::atomic::Ordering::SeqCst) {
                m.0 = Some(Instant::now());
                fetch_mail(self.mail.clone());
            }
            self.data.mail = m.1.clone();
        }
        // Gmail trong khung web: thay cho plugin Antigravity
        if let Some(wm) = WEB_MAIL.lock().unwrap_or_else(|e| e.into_inner()).clone() {
            self.data.mail = wm;
        }
        self.data.fb = *WEB_FB.lock().unwrap_or_else(|e| e.into_inner());
        self.data.msg = WEB_MSG.load(std::sync::atomic::Ordering::Relaxed);
        self.data.busy = if crate::gui::preview() && std::env::var("DCB_PREVIEW_BUSY").is_ok() {
            if std::env::var("DCB_PREVIEW_BUSY").as_deref() == Ok("ask") && self.confirm.is_none() {
                self.confirm = Some((BUSY_OFF.into(), "CHẾ ĐỘ BẬN".into()));
            }
            Some(("ĐANG BẬN TỚI 21:30".into(), 3, std::env::var("DCB_PREVIEW_BUSY").as_deref() == Ok("stop")))
        } else {
            let b = crate::busy::load();
            crate::busy::badge().map(|t| (t, b.replied.len(), !b.fb_stopped.is_empty()))
        };
        self.data.sentry = if crate::gui::preview() && std::env::var("DCB_PREVIEW_SENTRY").is_ok() {
            if std::env::var("DCB_PREVIEW_SENTRY").as_deref() == Ok("ask") && self.confirm.is_none() {
                self.confirm = Some((SENTRY_TOGGLE.into(), "CANH PHÒNG".into()));
            }
            Some(("22:10".into(), 2))
        } else {
            crate::sentry::badge().map(|(t, n, _)| (t, n))
        };
        // canh bao hologram khi vua tu choi nguoi la (security.log, 12 giay gan day)
        let sec = paths::logs().join("security.log");
        if let Ok(mt) = std::fs::metadata(&sec).and_then(|m| m.modified()) {
            if self.sec_seen != Some(mt) {
                let first = self.sec_seen.is_none();
                self.sec_seen = Some(mt);
                let fresh = mt.elapsed().is_ok_and(|e| e.as_secs() < 12);
                if !first && fresh {
                    let tail = std::fs::read_to_string(&sec).ok().and_then(|t| t.lines().last().map(|l| l.to_lowercase())).unwrap_or_default();
                    if ["từ chối", "không thuộc whitelist", "không phải anh"].iter().any(|k| tail.contains(k)) {
                        self.alert = Some(("NOT AUTHORIZED · ĐÃ TỪ CHỐI NGƯỜI LẠ".into(), 0.0));
                    }
                }
            }
        }
        let d = &mut self.data;
        d.procs = crate::winhide::processes().len();
        d.disk_d = disk_used("D:\\").unwrap_or(0.0);
        d.disk_z = disk_used(&format!("{}\\", cfg.brain_dir.components().next().map(|c| c.as_os_str().to_string_lossy().to_string()).unwrap_or_else(|| "Z:".into())));
        d.host = std::env::var("COMPUTERNAME").unwrap_or_default();
    }
}

// ---------- ve ----------

fn spaced(p: &egui::Painter, pos: Pos2, align: Align2, text: &str, size: f32, color: Color32, gap: f32) -> Rect {
    let mut job = LayoutJob::single_section(text.to_string(), TextFormat { font_id: hud_font(size), color, extra_letter_spacing: gap, ..Default::default() });
    job.wrap.max_width = f32::INFINITY;
    let g = p.layout_job(job);
    let r = align.anchor_size(pos, g.size());
    p.galley(r.min, g, color);
    r
}

/// Net phat sang: 3 lop (mo rong, vua, loi)
fn glow_line(p: &egui::Painter, pts: Vec<Pos2>, w: f32, a: u8) {
    p.add(Shape::line(pts.clone(), Stroke::new(w * 5.0, c(a / 12))));
    p.add(Shape::line(pts.clone(), Stroke::new(w * 2.4, c(a / 5))));
    p.add(Shape::line(pts, Stroke::new(w, c(a))));
}

fn arc_pts(center: Pos2, r: f32, a0: f32, a1: f32) -> Vec<Pos2> {
    let n = (((a1 - a0).abs() * r) / 6.0).ceil().max(2.0) as usize;
    (0..=n).map(|i| {
        let a = a0 + (a1 - a0) * i as f32 / n as f32;
        center + Vec2::angled(a) * r
    }).collect()
}

/// Thang chu duy nhat cho ca HUD, tinh tu kich thuoc man hinh (b = co chu than)
#[derive(Clone, Copy)]
struct Ty {
    b: f32,
}
impl Ty {
    fn small(self) -> f32 {
        self.b * 0.8
    }
    fn head(self) -> f32 {
        self.b * 1.3
    }
    fn gap(self) -> f32 {
        self.b * 0.14
    }
    fn row(self) -> f32 {
        self.b * 1.75
    }
    fn pad(self) -> f32 {
        self.b * 0.9
    }
    /// phan dau bang (tieu de + vach)
    fn head_h(self) -> f32 {
        self.b * 2.9
    }
    fn meter_h(self) -> f32 {
        self.b * 2.4
    }
    /// do cao khung chua `content` (phan than)
    fn panel_h(self, content: f32) -> f32 {
        self.head_h() + content + self.pad()
    }
}

fn text_w(p: &egui::Painter, text: &str, size: f32, gap: f32) -> f32 {
    let mut job = LayoutJob::single_section(text.to_string(), TextFormat { font_id: hud_font(size), extra_letter_spacing: gap, ..Default::default() });
    job.wrap.max_width = f32::INFINITY;
    p.layout_job(job).size().x
}

/// Cat chu cho vua `max_w` (do that, co dau "…")
fn fit(p: &egui::Painter, text: &str, size: f32, gap: f32, max_w: f32) -> String {
    if text_w(p, text, size, gap) <= max_w {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let t: String = chars[..mid].iter().collect::<String>().trim_end().to_string() + "…";
        if text_w(p, &t, size, gap) <= max_w {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    chars[..lo].iter().collect::<String>().trim_end().to_string() + "…"
}

/// Ve chu, cat cho vua max_w
fn put(p: &egui::Painter, pos: Pos2, align: Align2, text: &str, size: f32, color: Color32, gap: f32, max_w: f32) -> Rect {
    spaced(p, pos, align, &fit(p, text, size, gap, max_w), size, color, gap)
}

/// Ve chu, thu nho co chu (khong cat) neu rong hon max_w
fn put_shrink(p: &egui::Painter, pos: Pos2, align: Align2, text: &str, size: f32, color: Color32, gap: f32, max_w: f32) -> Rect {
    let w = text_w(p, text, size, gap);
    let k = if w > max_w && w > 0.0 { (max_w / w).max(0.4) } else { 1.0 };
    spaced(p, pos, align, text, size * k, color, gap * k)
}

/// Khung bang co goc vat; tra ve vung than (da tru dau bang va le)
fn frame(p: &egui::Painter, r: Rect, title: &str, right_title: bool, ty: Ty) -> Rect {
    frame_r(p, r, title, right_title, ty, 0.0)
}

/// `reserve`: chua cho ben trai tieu de (nhan nhu "2 CHO ANH")
/// Ban xem truoc: ghi vi tri chu tieu de / huy hieu cua cac the HUD de bo kiem bo cuc bat chu de chu
///
pub static LABELS: std::sync::Mutex<Vec<(String, Rect)>> = std::sync::Mutex::new(Vec::new());
fn note_label(name: &str, r: Rect) {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *ON.get_or_init(|| std::env::args().any(|a| a == "--preview")) && r.is_positive() {
        LABELS.lock().unwrap_or_else(|e| e.into_inner()).push((name.to_string(), r));
    }
}

fn frame_r(p: &egui::Painter, r: Rect, title: &str, right_title: bool, ty: Ty, reserve: f32) -> Rect {
    let k = ty.b * 0.8;
    let pts = vec![
        Pos2::new(r.left(), r.top()),
        Pos2::new(r.right() - k, r.top()),
        Pos2::new(r.right(), r.top() + k),
        Pos2::new(r.right(), r.bottom()),
        Pos2::new(r.left() + k, r.bottom()),
        Pos2::new(r.left(), r.bottom() - k),
        Pos2::new(r.left(), r.top()),
    ];
    p.add(Shape::convex_polygon(pts[..6].to_vec(), dk(0.09, 178), Stroke::NONE));
    // tia sang cham quanh vien khung (pha theo tieu de de cac khung khong chay dong deu)
    let t = p.ctx().input(|i| i.time) as f32;
    let ph = title.bytes().fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32)) as f32 / 977.0;
    fx_path(p, &pts[..6], t, 0.06, ph.fract(), 0.09, 1.4, true);
    glow_line(p, pts, 1.2, 200);
    let pad = ty.pad();
    let yt = r.top() + ty.head_h() * 0.45;
    let mw = r.width() - 2.0 * pad - reserve;
    let tr = if right_title {
        put_shrink(p, Pos2::new(r.right() - pad, yt), Align2::RIGHT_CENTER, title, ty.head(), white(235), ty.gap() * 1.6, mw)
    } else {
        put_shrink(p, Pos2::new(r.left() + pad, yt), Align2::LEFT_CENTER, title, ty.head(), white(235), ty.gap() * 1.6, mw)
    };
    note_label(&format!("tiêu đề {title}"), tr);
    let yl = r.top() + ty.head_h() * 0.82;
    p.line_segment([Pos2::new(r.left() + pad * 0.8, yl), Pos2::new(r.right() - pad * 0.8, yl)], Stroke::new(1.0, c(140)));
    Rect::from_min_max(Pos2::new(r.left() + pad, r.top() + ty.head_h()), Pos2::new(r.right() - pad, r.bottom() - pad))
}

/// Dong khoa - gia tri trong vung than `inn`, y = tam dong
fn row(p: &egui::Painter, inn: Rect, y: f32, k: &str, v: &str, vc: Color32, ty: Ty) {
    let kr = spaced(p, Pos2::new(inn.left(), y), Align2::LEFT_CENTER, k, ty.b, c(230), ty.gap());
    put(p, Pos2::new(inn.right(), y), Align2::RIGHT_CENTER, v, ty.b, vc, ty.gap(), inn.right() - kr.right() - ty.b);
}

/// Thanh do (nhan + % o tren, thanh o duoi); y = dinh muc
fn meter(p: &egui::Painter, inn: Rect, y: f32, k: &str, v: f32, ty: Ty) {
    let yt = y + ty.b * 0.6;
    spaced(p, Pos2::new(inn.left(), yt), Align2::LEFT_CENTER, k, ty.small(), c(225), ty.gap());
    with_num(|| spaced(p, Pos2::new(inn.right(), yt), Align2::RIGHT_CENTER, &format!("{:.0}%", v * 100.0), ty.small(), white(225), ty.gap()));
    let n = 24;
    let w = inn.width() / n as f32;
    let on = (v.clamp(0.0, 1.0) * n as f32).round() as usize;
    let by = y + ty.b * 1.35;
    for i in 0..n {
        let b = Rect::from_min_size(Pos2::new(inn.left() + i as f32 * w, by), Vec2::new((w - 2.0).max(1.0), ty.b * 0.42));
        let col = if i < on { if v > 0.9 { rgb(RED, 230) } else { white(220) } } else { c(40) };
        p.rect_filled(b, 1.0, col);
    }
}

/// Vien ngoai man HUD "song":
/// goc ngoac nhip vao/ra, duong vien mo quanh man, 2 tia sang chay nguoc pha doc theo vien, theo mau trang thai
fn corner_brackets(p: &egui::Painter, r: Rect, ty: Ty, t: f32) {
    let br = (t * 1.4).sin() * 0.5 + 0.5; // 0..1
    let (m, l) = (ty.b * (0.6 - 0.18 * br), ty.b * (3.0 + 1.6 * br));
    let a = (130.0 + 90.0 * br) as u8;
    for (x, y, sx, sy) in [(r.left() + m, r.top() + m, 1.0, 1.0), (r.right() - m, r.top() + m, -1.0, 1.0), (r.left() + m, r.bottom() - m, 1.0, -1.0), (r.right() - m, r.bottom() - m, -1.0, -1.0)] {
        glow_line(p, vec![Pos2::new(x + sx * l, y), Pos2::new(x, y), Pos2::new(x, y + sy * l)], 1.2, a);
    }
    // vien mo quanh man + tia sang
    let o = r.shrink(ty.b * 0.6);
    p.rect_stroke(o, 0.0, Stroke::new(1.0, c(28)), egui::StrokeKind::Middle);
    let path = [o.left_top(), o.right_top(), o.right_bottom(), o.left_bottom()];
    fx_path(p, &path, t, 0.045, 0.0, 0.11, 2.0, true);
    fx_path(p, &path, t, 0.045, 0.5, 0.11, 2.0, true);
    // vach nho truot doc canh tren / duoi
    let n = 24;
    for i in 0..n {
        let f = ((i as f32 / n as f32) + t * 0.02).fract();
        let x = o.left() + f * o.width();
        let al = (40.0 * (1.0 - (f * 2.0 - 1.0).abs())) as u8;
        p.line_segment([Pos2::new(x, o.top()), Pos2::new(x, o.top() + ty.b * 0.35)], Stroke::new(1.0, c(al)));
        p.line_segment([Pos2::new(o.right() - (x - o.left()), o.bottom()), Pos2::new(o.right() - (x - o.left()), o.bottom() - ty.b * 0.35)], Stroke::new(1.0, c(al)));
    }
}

/// Tia sang chay doc 1 duong khep kin (nhieu dinh): toc do = phan chu vi / giay, len = phan chu vi.
/// accent = mau trang thai (co quang), nguoc lai trang mo
fn fx_path(p: &egui::Painter, pts: &[Pos2], t: f32, speed: f32, phase: f32, len: f32, w: f32, accent: bool) {
    let n = pts.len();
    if n < 2 {
        return;
    }
    let seg: Vec<f32> = (0..n).map(|i| pts[i].distance(pts[(i + 1) % n])).collect();
    let per: f32 = seg.iter().sum();
    if per < 1.0 {
        return;
    }
    let at = |d: f32| -> Pos2 {
        let mut d = d.rem_euclid(per);
        for i in 0..n {
            if d <= seg[i] || i == n - 1 {
                let k = if seg[i] > 0.0 { (d / seg[i]).min(1.0) } else { 0.0 };
                return pts[i] + (pts[(i + 1) % n] - pts[i]) * k;
            }
            d -= seg[i];
        }
        pts[0]
    };
    let head = (t * speed + phase).fract() * per;
    let len = per * len;
    let steps = 14;
    // vi tri tich luy cua tung dinh (de chen dinh goc: tia di vong qua goc, khong cat cheo)
    let mut cum = Vec::with_capacity(n);
    let mut acc = 0.0;
    for sg in &seg {
        cum.push(acc);
        acc += sg;
    }
    let dl = len / steps as f32;
    for i in 0..steps {
        let d1 = head - dl * (i + 1) as f32; // duoi
        let d0 = d1 + dl; // dau
        let mut ptsv = vec![at(d1)];
        let base = d1.rem_euclid(per);
        let mut mids: Vec<(f32, Pos2)> = Vec::new();
        for (j, &cj) in cum.iter().enumerate() {
            let rel = (cj - base).rem_euclid(per);
            if rel > 0.0 && rel < dl {
                mids.push((rel, pts[j]));
            }
        }
        mids.sort_by(|x, y| x.0.total_cmp(&y.0));
        ptsv.extend(mids.into_iter().map(|m| m.1));
        ptsv.push(at(d0));
        let k = 1.0 - i as f32 / steps as f32;
        for wv in ptsv.windows(2) {
            if accent {
                p.line_segment([wv[0], wv[1]], Stroke::new(w * 3.5, c((k * 70.0) as u8)));
                p.line_segment([wv[0], wv[1]], Stroke::new(w, if k > 0.55 { white((k * 235.0) as u8) } else { c((k * 255.0) as u8) }));
            } else {
                p.line_segment([wv[0], wv[1]], Stroke::new(w, white((k * 200.0) as u8)));
            }
        }
    }
}

const WEEKDAY: [&str; 7] = ["THỨ HAI", "THỨ BA", "THỨ TƯ", "THỨ NĂM", "THỨ SÁU", "THỨ BẢY", "CHỦ NHẬT"];

/// Ket qua tuong tac tren HUD
pub enum HudAction {
    None,
    Exit,
    /// mo trang so i trong APP (thoat HUD) — nut "MO TRONG APP" o khu lam viec
    Open(usize),
}

/// Tu an / hien khung: moi khung dung len lech pha nhe RV_STEP giay, moi khung RV_DUR giay
///
const RV_DUR: f32 = 0.36;
/// moi khung cung nhip
const RV_STEP: f32 = 0.0;
const RV_MAX: f32 = RV_DUR;
/// Do tre an khi chuot roi HUD (giay), tranh nhap nhay
const RV_DELAY: f64 = 1.5;
/// An roi hien lai trong chung nay giay: chi mo dan nhanh, khong chay hieu ung lon
const RV_QUICK: f64 = 10.0;

/// So hieu ung hien khung
pub const FX_N: u8 = 20;
/// Hieu ung "giai ma chu" (tieu de trang mo chay chu giai ma khi boc trung)
const FX_DECODE: u8 = 16;

fn h01(a: u32, b: u32, s: u32) -> f32 {
    let mut x = a.wrapping_mul(0x9E37_79B1) ^ b.wrapping_mul(0x85EB_CA77) ^ s.wrapping_mul(0xC2B2_AE3D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    x = x.wrapping_mul(0x297A_2D39);
    x ^= x >> 15;
    (x & 0xFFFF) as f32 / 65535.0
}

/// Do dam noi dung khi hieu ung chay toi k (0..1)
pub fn fx_alpha(kind: u8, k: f32) -> f32 {
    let e = ease(k.clamp(0.0, 1.0));
    match kind % FX_N {
        1 | 15 | 16 | 19 => e,
        _ => 0.35 + 0.65 * e,
    }
}

/// Ve lop phu cua hieu ung `kind` len khung r (painter lop tren cung). k 0..1, khong nhay manh.
/// Moi hieu ung che phan chua hien bang mat na toi + duong sang mo dan.
pub fn fx_overlay(fx: &egui::Painter, r: Rect, k: f32, kind: u8, seed: u32) {
    if k >= 1.0 {
        return;
    }
    let k = k.clamp(0.0, 1.0);
    let e = ease(k);
    let g = 1.0 - e; // do sang duong trang tri, tat dan
    let mk = dk(0.04, 255);
    let mask = |x0: f32, y0: f32, x1: f32, y1: f32| {
        if x1 > x0 + 0.5 && y1 > y0 + 0.5 {
            fx.rect_filled(Rect::from_min_max(Pos2::new(x0, y0), Pos2::new(x1, y1)), 0.0, mk);
        }
    };
    let line = |a: Pos2, b: Pos2, al: f32| {
        fx.line_segment([a, b], Stroke::new(4.0, c((60.0 * al) as u8)));
        fx.line_segment([a, b], Stroke::new(1.3, white((235.0 * al) as u8)));
    };
    let (l, t, rr, bt) = (r.left(), r.top(), r.right(), r.bottom());
    let (w, h, cx, cy) = (r.width(), r.height(), r.center().x, r.center().y);
    match kind % FX_N {
        // 0 vach sang mo ngang roi tach doc
        0 => {
            let a = ease((k / 0.35).min(1.0));
            let b2 = ease(((k - 0.35) / 0.65).clamp(0.0, 1.0));
            let hh = h * 0.5 * b2;
            mask(l, t, rr, cy - hh);
            mask(l, cy + hh, rr, bt);
            let hw = w * 0.5 * a;
            for y in [cy - hh, cy + hh] {
                line(Pos2::new(cx - hw, y), Pos2::new(cx + hw, y), 1.0 - b2 * 0.9);
            }
        }
        // 1 vien ve dan quanh khung
        1 => {
            fx.rect_filled(r, 0.0, dk(0.04, (240.0 * g) as u8));
            let per = 2.0 * (w + h);
            let mut left = per * e;
            let pts = [Pos2::new(l, t), Pos2::new(rr, t), Pos2::new(rr, bt), Pos2::new(l, bt), Pos2::new(l, t)];
            for i in 0..4 {
                if left <= 0.0 {
                    break;
                }
                let (p0, p1) = (pts[i], pts[i + 1]);
                let len = p0.distance(p1);
                let q = if left >= len { p1 } else { p0 + (p1 - p0) * (left / len) };
                line(p0, q, 0.4 + 0.6 * g);
                left -= len;
            }
        }
        // 2 quet tu tren xuong / 3 tu duoi len
        2 => {
            let y = t + h * e;
            mask(l, y, rr, bt);
            line(Pos2::new(l, y), Pos2::new(rr, y), g);
        }
        3 => {
            let y = bt - h * e;
            mask(l, t, rr, y);
            line(Pos2::new(l, y), Pos2::new(rr, y), g);
        }
        // 4 lau trai sang phai / 5 phai sang trai
        4 => {
            let x = l + w * e;
            mask(x, t, rr, bt);
            line(Pos2::new(x, t), Pos2::new(x, bt), g);
        }
        5 => {
            let x = rr - w * e;
            mask(l, t, x, bt);
            line(Pos2::new(x, t), Pos2::new(x, bt), g);
        }
        // 6 mong mat: mo tu tam ra 4 phia
        6 => {
            let v = Rect::from_center_size(r.center(), r.size() * e);
            mask(l, t, rr, v.top());
            mask(l, v.bottom(), rr, bt);
            mask(l, v.top(), v.left(), v.bottom());
            mask(v.right(), v.top(), rr, v.bottom());
            fx.rect_stroke(v, 0.0, Stroke::new(1.2, white((220.0 * g) as u8)), egui::StrokeKind::Middle);
        }
        // 7 tach doc tu giua ra 2 ben
        7 => {
            let hw = w * 0.5 * e;
            mask(l, t, cx - hw, bt);
            mask(cx + hw, t, rr, bt);
            line(Pos2::new(cx - hw, t), Pos2::new(cx - hw, bt), g);
            line(Pos2::new(cx + hw, t), Pos2::new(cx + hw, bt), g);
        }
        // 8 dai ngang mo tu giua (khong vach)
        8 => {
            let hh = h * 0.5 * e;
            mask(l, t, rr, cy - hh);
            mask(l, cy + hh, rr, bt);
        }
        // 9 rem ngang
        9 => {
            let n = 7.0f32.min((h / 14.0).max(2.0)).floor();
            let sh = h / n;
            for i in 0..n as i32 {
                let y0 = t + i as f32 * sh;
                mask(l, y0 + sh * e, rr, y0 + sh);
            }
        }
        // 10 rem doc
        10 => {
            let n = 9.0f32.min((w / 18.0).max(2.0)).floor();
            let sw = w / n;
            for i in 0..n as i32 {
                let x0 = l + i as f32 * sw;
                mask(x0 + sw * e, t, x0 + sw, bt);
            }
        }
        // 11 tan diem (luoi o vuong hien ngau nhien)
        11 => {
            let cs = 16.0f32;
            let (nx, ny) = ((w / cs).ceil() as u32, (h / cs).ceil() as u32);
            for j in 0..ny {
                for i in 0..nx {
                    let th = h01(i, j, seed);
                    if th > e {
                        let x0 = l + i as f32 * cs;
                        let y0 = t + j as f32 * cs;
                        mask(x0, y0, (x0 + cs).min(rr), (y0 + cs).min(bt));
                        if th - e < 0.06 {
                            fx.circle_filled(Pos2::new(x0 + cs / 2.0, y0 + cs / 2.0), 1.4, white(200));
                        }
                    }
                }
            }
        }
        // 12 ban co 2 nhip
        12 => {
            let cs = 28.0f32;
            let (nx, ny) = ((w / cs).ceil() as u32, (h / cs).ceil() as u32);
            for j in 0..ny {
                for i in 0..nx {
                    let th = if (i + j) % 2 == 0 { 0.4 } else { 0.85 };
                    if e < th {
                        let x0 = l + i as f32 * cs;
                        let y0 = t + j as f32 * cs;
                        mask(x0, y0, (x0 + cs).min(rr), (y0 + cs).min(bt));
                    }
                }
            }
        }
        // 13 mo tu goc tren trai / 14 goc duoi phai
        13 => {
            let (x, y) = (l + w * e, t + h * e);
            mask(x, t, rr, bt);
            mask(l, y, x, bt);
            line(Pos2::new(x, t), Pos2::new(x, y), g);
            line(Pos2::new(l, y), Pos2::new(x, y), g);
        }
        14 => {
            let (x, y) = (rr - w * e, bt - h * e);
            mask(l, t, x, bt);
            mask(x, t, rr, y);
            line(Pos2::new(x, y), Pos2::new(x, bt), g);
            line(Pos2::new(x, y), Pos2::new(rr, y), g);
        }
        // 15 4 goc ngoac bay vao
        15 => {
            fx.rect_filled(r, 0.0, dk(0.04, (230.0 * g) as u8));
            let off = 36.0 * g;
            let s2 = (w.min(h) * 0.22).clamp(8.0, 26.0);
            let st = Stroke::new(1.8, white((240.0 * (0.3 + 0.7 * g)) as u8));
            for (px, py, dx, dy) in [(l, t, 1.0, 1.0), (rr, t, -1.0, 1.0), (l, bt, 1.0, -1.0), (rr, bt, -1.0, -1.0)] {
                let o = Pos2::new(px - dx * off, py - dy * off);
                fx.line_segment([o, o + Vec2::new(dx * s2, 0.0)], st);
                fx.line_segment([o, o + Vec2::new(0.0, dy * s2)], st);
            }
        }
        // 16 nhieu ngang (giai ma) : vai vach toi ngau nhien tat dan
        16 => {
            let step = (k * 24.0) as u32;
            for i in 0..6u32 {
                if h01(i, step, seed) < g {
                    let y = t + h * h01(i + 7, step, seed);
                    let hh = (h * 0.12 * h01(i + 13, step, seed)).max(2.0);
                    mask(l, y, rr, (y + hh).min(bt));
                    fx.line_segment([Pos2::new(l, y), Pos2::new(rr, y)], Stroke::new(1.0, c((160.0 * g) as u8)));
                }
            }
        }
        // 17 cot hien lech nhau (cheo)
        17 => {
            let n = 12u32;
            let sw = w / n as f32;
            for i in 0..n {
                let f = (k * 1.6 - i as f32 / n as f32 * 0.6).clamp(0.0, 1.0);
                let y = t + h * ease(f);
                mask(l + i as f32 * sw, y, l + (i + 1) as f32 * sw, bt);
            }
        }
        // 18 cot mo tu giua ra
        18 => {
            let n = 12u32;
            let sw = w / n as f32;
            for i in 0..n {
                let d = ((i as f32 + 0.5) / n as f32 - 0.5).abs() * 2.0;
                if e < d * 0.9 + 0.05 {
                    mask(l + i as f32 * sw, t, l + (i + 1) as f32 * sw, bt);
                }
            }
        }
        // 19 hat tu ngoai bay ve vien khung
        _ => {
            fx.rect_filled(r, 0.0, dk(0.04, (220.0 * g) as u8));
            for i in 0..28u32 {
                let u = h01(i, 1, seed);
                let per = 2.0 * (w + h) * u;
                let to = if per < w { Pos2::new(l + per, t) } else if per < w + h { Pos2::new(rr, t + per - w) } else if per < 2.0 * w + h { Pos2::new(rr - (per - w - h), bt) } else { Pos2::new(l, bt - (per - 2.0 * w - h)) };
                let from = r.center() + Vec2::angled(h01(i, 2, seed) * std::f32::consts::TAU) * (w.max(h) * (0.7 + 0.4 * h01(i, 3, seed)));
                let q = from + (to - from) * e;
                fx.circle_filled(q, 1.6, white((230.0 * (0.25 + 0.75 * g)) as u8));
            }
        }
    }
}

/// Bo hieu ung ngau nhien cho n o: khong trung nhau trong cung lan, khong lap kieu vua dung cua chinh o do
pub fn fx_pick(last: &[u8], seed: u64) -> Vec<u8> {
    let mut pool: Vec<u8> = (0..FX_N).collect();
    let mut x = seed | 1;
    for i in (1..pool.len()).rev() {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        pool.swap(i, (x % (i as u64 + 1)) as usize);
    }
    let mut out = Vec::with_capacity(last.len());
    for &prev in last {
        let pos = pool.iter().position(|&k| k != prev).unwrap_or(0);
        out.push(pool.remove(pos));
        if pool.is_empty() {
            pool = (0..FX_N).collect();
        }
    }
    out
}

pub fn fx_seed_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(7)
}

/// Lop ve hieu ung (tren cung)
fn fx_layer(ctx: &egui::Context) -> egui::Painter {
    ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("hud-reveal")))
}

/// The trong trang mo tren HUD: hieu ung rieng tung the theo hat giong lan mo trang
static CARD_SEED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
pub fn card_kind(ix: usize) -> u8 {
    let s = CARD_SEED.load(std::sync::atomic::Ordering::Relaxed);
    ((s % FX_N as u64) as usize + ix * 7) as u8 % FX_N
}
/// Ve lop phu hieu ung cho 1 the trong trang (cat theo vung nhin thay cua trang)
pub fn card_fx(ctx: &egui::Context, clip: Rect, r: Rect, k: f32, ix: usize) {
    if k < 1.0 {
        let fx = fx_layer(ctx).with_clip_rect(clip);
        fx_overlay(&fx, r, k, card_kind(ix), ix as u32 + 101);
    }
}

/// Vien the kieu kinh HUD (trang mo trong HUD): goc vat, vien sang 2 lop, dau goc trang;
/// k < 1: the dang dung len (vach quet chay tu tren xuong, vien sang hon)
pub fn glass_edge(p: &egui::Painter, r: Rect, k: f32) {
    let cut = (r.height() * 0.18).clamp(6.0, 12.0);
    let pts = vec![
        Pos2::new(r.left() + cut, r.top()),
        Pos2::new(r.right(), r.top()),
        Pos2::new(r.right(), r.bottom() - cut),
        Pos2::new(r.right() - cut, r.bottom()),
        Pos2::new(r.left(), r.bottom()),
        Pos2::new(r.left(), r.top() + cut),
        Pos2::new(r.left() + cut, r.top()),
    ];
    let boost = 1.0 - k.clamp(0.0, 1.0);
    p.add(Shape::line(pts.clone(), Stroke::new(4.0, c((26.0 + 60.0 * boost) as u8))));
    p.add(Shape::line(pts, Stroke::new(1.0, c((120.0 + 120.0 * boost) as u8))));
    // dau goc sang: tren trai (theo goc vat) va duoi phai
    let w = (r.width() * 0.08).clamp(10.0, 28.0);
    let s2 = Stroke::new(2.0, white(225));
    p.line_segment([Pos2::new(r.left() + cut, r.top()), Pos2::new(r.left() + cut + w, r.top())], s2);
    p.line_segment([Pos2::new(r.left(), r.top() + cut), Pos2::new(r.left(), r.top() + cut + w * 0.6)], s2);
    p.line_segment([Pos2::new(r.right() - cut, r.bottom()), Pos2::new(r.right() - cut - w, r.bottom())], s2);
    p.line_segment([Pos2::new(r.right(), r.bottom() - cut), Pos2::new(r.right(), r.bottom() - cut - w * 0.6)], s2);
    // vach chia nho tren canh tren
    for i in 0..4 {
        let x = r.right() - 8.0 - i as f32 * 6.0;
        p.line_segment([Pos2::new(x, r.top() + 3.0), Pos2::new(x, r.top() + 6.0)], Stroke::new(1.0, c(150)));
    }
    if k < 1.0 {
        let y = r.top() + r.height() * ease(k);
        p.line_segment([Pos2::new(r.left(), y), Pos2::new(r.right(), y)], Stroke::new(5.0, c((70.0 * boost) as u8)));
        p.line_segment([Pos2::new(r.left(), y), Pos2::new(r.right(), y)], Stroke::new(1.2, white((230.0 * boost) as u8)));
    }
}

/// Cham trang thai phat sang (thay chu ✓)
pub fn glow_dot(p: &egui::Painter, cen: Pos2, col: Color32, t: f64) {
    let pulse = 0.75 + 0.25 * ((t * 2.4).sin() as f32);
    let a = |x: f32| Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), (x * pulse).clamp(0.0, 255.0) as u8);
    p.circle_filled(cen, 7.5, a(28.0));
    p.circle_filled(cen, 5.0, a(70.0));
    p.circle_filled(cen, 3.0, col);
    p.circle_stroke(cen, 7.5, Stroke::new(1.0, a(120.0)));
}

fn ease(k: f32) -> f32 {
    1.0 - (1.0 - k.clamp(0.0, 1.0)).powi(3)
}

fn lerp_rect(a: Rect, b: Rect, k: f32) -> Rect {
    Rect::from_min_max(a.min + (b.min - a.min) * k, a.max + (b.max - a.max) * k)
}

/// Re chuot kieu "khoa muc tieu": 4 goc thu vao quanh o + (tuy chon) tia sang quet ngang. `a` = 0..1 theo hoat canh.
fn fx_hover(p: &egui::Painter, r: Rect, a: f32, t: f32, ty: Ty, sweep: bool) {
    if a <= 0.01 {
        return;
    }
    let rr = r.expand((1.0 - a) * ty.b * 0.9 + 2.0);
    let k = (r.height() * 0.35).min(ty.b * 0.9);
    let st = Stroke::new(1.6, white((230.0 * a) as u8));
    for (x, y, dx, dy) in [(rr.left(), rr.top(), 1.0, 1.0), (rr.right(), rr.top(), -1.0, 1.0), (rr.left(), rr.bottom(), 1.0, -1.0), (rr.right(), rr.bottom(), -1.0, -1.0)] {
        p.line_segment([Pos2::new(x, y), Pos2::new(x + dx * k, y)], st);
        p.line_segment([Pos2::new(x, y), Pos2::new(x, y + dy * k)], st);
    }
    if sweep {
        p.rect_filled(r, 3.0, c((26.0 * a) as u8));
        let pc = p.with_clip_rect(r.shrink(1.0));
        let x = r.left() - r.width() * 0.2 + r.width() * 1.4 * (t * 0.8).fract();
        let w = (r.width() * 0.16).max(6.0);
        for i in 0..6 {
            let f = i as f32 / 6.0;
            pc.line_segment([Pos2::new(x - w * f, r.top()), Pos2::new(x - w * f, r.bottom())], Stroke::new(w / 6.0 + 0.6, c(((1.0 - f) * 60.0 * a) as u8)));
        }
    }
}

/// Tia sang nho chay quanh vien o (lech pha moi o -> ca hang o "song")
fn fx_trace(p: &egui::Painter, r: Rect, t: f32, phase: f32) {
    let (w, h) = (r.width(), r.height());
    let per = 2.0 * (w + h);
    let at = |d: f32| -> Pos2 {
        let d = d.rem_euclid(per);
        if d < w {
            Pos2::new(r.left() + d, r.top())
        } else if d < w + h {
            Pos2::new(r.right(), r.top() + d - w)
        } else if d < 2.0 * w + h {
            Pos2::new(r.right() - (d - w - h), r.bottom())
        } else {
            Pos2::new(r.left(), r.bottom() - (d - 2.0 * w - h))
        }
    };
    let head = ((t * 0.16 + phase).fract()) * per;
    let len = per * 0.12;
    let n = 10;
    for i in 0..n {
        let a = head - len * i as f32 / n as f32;
        let b = head - len * (i + 1) as f32 / n as f32;
        // chia nho de qua goc khong cat cheo
        let (pa, pb) = (at(a), at(b));
        if (pa.x - pb.x).abs() < 0.5 || (pa.y - pb.y).abs() < 0.5 {
            p.line_segment([pa, pb], Stroke::new(1.6, white(((1.0 - i as f32 / n as f32) * 200.0) as u8)));
        }
    }
}

/// Khung dang bung / thu: vien sang + goc + vach quet doc
fn fx_frame(p: &egui::Painter, r: Rect, a: f32, t: f32, ty: Ty) {
    p.rect_filled(r, 0.0, dk(0.09, (170.0 * a) as u8));
    glow_line(p, vec![r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()], 1.4, (220.0 * a) as u8);
    fx_hover(p, r, a, t, ty, false);
    let y = r.top() + r.height() * (t * 2.2).fract();
    p.line_segment([Pos2::new(r.left(), y), Pos2::new(r.right(), y)], Stroke::new(2.0, c((150.0 * a) as u8)));
}

/// Tieu de hien kieu "giai ma": k = 0..1
fn decode(title: &str, k: f32, t: f32) -> String {
    let n = title.chars().count();
    let shown = (n as f32 * k).floor() as usize;
    if shown >= n {
        return title.to_string();
    }
    const G: &[char] = &['0', '1', '#', '/', '<', '>', '=', '%', '*', '+'];
    let seed = (t * 40.0) as usize;
    title.chars().enumerate().map(|(i, ch)| if i < shown || ch == ' ' { ch } else if i < shown + 4 { G[(seed + i * 7) % G.len()] } else { ' ' }).collect()
}

/// Nut HUD nho (khung goc vuong, chu gian cach). Tra ve true khi bam.
fn hud_button(p: &egui::Painter, ui: &egui::Ui, center: Pos2, text: &str, ty: Ty, id: &str) -> (bool, Rect) {
    let bw = text_w(p, text, ty.small(), ty.gap() * 1.5) + ty.b * 1.6;
    let r = Rect::from_center_size(center - Vec2::new(bw / 2.0, 0.0), Vec2::new(bw, ty.b * 1.7));
    let hit = ui.interact(r, ui.scope_id().with(("hud-btn", id)), Sense::click());
    p.rect_filled(r, 3.0, dk(0.09, 235));
    p.rect_stroke(r, 3.0, Stroke::new(1.0, if hit.hovered() { white(240) } else { c(140) }), egui::StrokeKind::Inside);
    fx_hover(p, r, ui.ctx().animate_bool_with_time(hit.id, hit.hovered(), 0.18), ui.input(|i| i.time) as f32, ty, true);
    put(p, r.center(), Align2::CENTER_CENTER, text, ty.small(), if hit.hovered() { white(255) } else { c(220) }, ty.gap() * 1.5, bw);
    (hit.on_hover_cursor(egui::CursorIcon::PointingHand).clicked(), r)
}

/// Khung khu lam viec (trang mo trong HUD): tieu de + nut MO TRONG APP / DONG o goc phai.
/// Tra ve (vung noi dung, bam mo trong app?, bam dong?)
fn draw_work(p: &egui::Painter, ui: &egui::Ui, r: Rect, title: &str, ty: Ty, app_btn: bool) -> (Rect, bool, bool) {
    let y = r.top() + ty.head_h() * 0.45;
    let bw = text_w(p, "✕ ĐÓNG", ty.small(), ty.gap() * 1.5) + ty.b * 1.6 + if app_btn { text_w(p, "MỞ TRONG APP", ty.small(), ty.gap() * 1.5) + ty.b * 2.2 } else { 0.0 };
    let inn = frame_r(p, r, title, false, ty, bw + ty.b * 0.6);
    let (close, cr) = hud_button(p, ui, Pos2::new(r.right() - ty.pad(), y), "✕ ĐÓNG", ty, "work-close");
    let app = app_btn && hud_button(p, ui, Pos2::new(cr.left() - ty.b * 0.6, y), "MỞ TRONG APP", ty, "work-app").0;
    // noi dung: chua le trong khung, tranh duong goc vat
    let body = Rect::from_min_max(Pos2::new(inn.left(), inn.top() + ty.b * 0.3), Pos2::new(inn.right(), inn.bottom()));
    (body, app, close)
}

/// Nen luoi luc giac (kieu JARVIS System Monitor): rat mo, 2 vung sang troi cham + dai quet doc
fn draw_grid(p: &egui::Painter, full: Rect, ty: Ty, t: f32) {
    let rs = ty.b * 1.9;
    let (w, h) = (full.width(), full.height());
    let l1 = full.center() + Vec2::new((t * 0.07).cos() * w * 0.38, (t * 0.05).sin() * h * 0.34);
    let l2 = full.center() + Vec2::new((t * 0.043 + 2.0).sin() * w * 0.4, (t * 0.061 + 1.0).cos() * h * 0.38);
    let reach = w.min(h) * 0.42;
    let band = full.top() + h * ((t * 0.09).fract() * 1.3 - 0.15);
    let dx = rs * 1.5;
    let dy = rs * 3f32.sqrt();
    let mut shapes = Vec::with_capacity(900);
    let mut col = 0;
    let mut x = full.left();
    while x < full.right() + rs {
        let mut y = full.top() + if col % 2 == 1 { dy / 2.0 } else { 0.0 };
        while y < full.bottom() + rs {
            let cp = Pos2::new(x, y);
            let glow = |l: Pos2| (1.0 - l.distance(cp) / reach).max(0.0).powi(2);
            let a = 7.0 + 30.0 * glow(l1) + 22.0 * glow(l2) + 18.0 * (1.0 - ((y - band).abs() / (ty.b * 3.0))).max(0.0);
            let pts: Vec<Pos2> = (0..6).map(|i| cp + Vec2::angled(i as f32 * std::f32::consts::TAU / 6.0) * (rs * 0.94)).collect();
            shapes.push(Shape::closed_line(pts, Stroke::new(1.0, c(a.min(70.0) as u8))));
            y += dy;
        }
        x += dx;
        col += 1;
    }
    p.extend(shapes);
    corner_brackets(p, full, ty, t);
}

/// "Tro Ly" -> "T. R. O. L. Y" (cham giua cac chu, khong cham cuoi — anh yeu cau 15/12/2026)
fn dotted(name: &str) -> String {
    name.to_uppercase().chars().filter(|ch| !ch.is_whitespace() && *ch != '"').map(String::from).collect::<Vec<_>>().join(". ")
}

/// Ten bot + phu de; tra ve day cua khoi
fn draw_title(p: &egui::Painter, x: f32, top: f32, ty: Ty, d: &HudData, max_w: f32) -> f32 {
    let word = dotted(&d.bot);
    let r1 = put_shrink(p, Pos2::new(x, top), Align2::CENTER_TOP, &word, ty.b * 1.7, white(240), ty.b * 0.55, max_w);
    let r2 = put_shrink(p, Pos2::new(x, r1.bottom() + ty.b * 0.35), Align2::CENTER_TOP, &format!("TRỢ LÝ RIÊNG CỦA {}", d.owner.to_uppercase()), ty.small(), c(200), ty.gap() * 2.0, max_w);
    r2.bottom()
}

/// Dong ho (gio lon + ngay + may); x theo canh `ax`; tra ve day khoi
fn draw_clock(p: &egui::Painter, x: f32, top: f32, ax: egui::Align, ty: Ty, d: &HudData, max_w: f32) -> f32 {
    let now = Local::now();
    let a = Align2([ax, egui::Align::Min]);
    let cr = with_num(|| put_shrink(p, Pos2::new(x, top), a, &format!("{:02}:{:02}", now.hour(), now.minute()), ty.b * 5.0, white(240), ty.b * 0.1, max_w));
    if now.second() % 2 == 1 {
        p.rect_filled(Rect::from_center_size(cr.center(), Vec2::new(ty.b * 0.45, ty.b * 2.4)), 0.0, Color32::from_black_alpha(120));
    }
    let date = format!("{}, {} THÁNG {}, {}", WEEKDAY[now.weekday().num_days_from_monday() as usize], now.day(), now.month(), now.year());
    let r2 = put_shrink(p, Pos2::new(x, cr.bottom() + ty.b * 0.2), a, &date, ty.b, c(230), ty.gap() * 1.5, max_w);
    let r3 = host_line(p, Pos2::new(x, r2.bottom() + ty.b * 0.3), ax, ty, d, max_w);
    let wx_ph = crate::weather::placeholder(&d.weather_city);
    let wx = if d.weather.is_empty() { wx_ph.as_str() } else { d.weather.as_str() };
    let r4 = put_shrink(p, Pos2::new(x, r3.bottom() + ty.b * 0.35), a, wx, ty.small(), white(215), ty.gap() * 1.5, max_w);
    r4.bottom()
}
/// Dong "DCB · MAY"; co ban moi thi them nhan "CO BAN MOI vX" (vien am, nhip nhe) ngay sau, cung dong.
/// Ca cum can theo `ax` quanh `pos.x`. Ghi vi tri nhan vao UPD_CHIP de bat cu bam.
fn host_line(p: &egui::Painter, pos: Pos2, ax: egui::Align, ty: Ty, d: &HudData, max_w: f32) -> Rect {
    let host = format!("DCB · {}", d.host);
    let Some(u) = d.update.as_ref() else {
        return put(p, pos, Align2([ax, egui::Align::Min]), &host, ty.small(), c(170), ty.gap() * 1.5, max_w);
    };
    let chip = format!("CÓ BẢN MỚI {}", u.tag.to_uppercase());
    let (padx, pady, sp) = (ty.b * 0.45, ty.b * 0.12, ty.b * 0.7);
    let hw = text_w(p, &host, ty.small(), ty.gap() * 1.5).min(max_w * 0.45);
    let cw = (text_w(p, &chip, ty.small(), ty.gap() * 1.5) + padx * 2.0).min(max_w - hw - sp).max(ty.b * 3.0);
    let total = hw + sp + cw;
    let x0 = match ax {
        egui::Align::Min => pos.x,
        egui::Align::Center => pos.x - total / 2.0,
        egui::Align::Max => pos.x - total,
    };
    let hr = put(p, Pos2::new(x0, pos.y), Align2::LEFT_TOP, &host, ty.small(), c(170), ty.gap() * 1.5, hw);
    let cr = Rect::from_min_max(Pos2::new(x0 + hw + sp, hr.top() - pady), Pos2::new(x0 + hw + sp + cw, hr.bottom() + pady));
    let t = p.ctx().input(|i| i.time) as f32;
    let a = 0.75 + 0.25 * (t * 2.6).sin();
    p.rect_filled(cr, 2.0, Color32::from_rgba_unmultiplied(48, 30, 4, 200));
    p.rect_stroke(cr, 2.0, Stroke::new(1.2, rgb(WARM, (235.0 * a) as u8)), egui::StrokeKind::Inside);
    put_shrink(p, cr.center(), Align2::CENTER_CENTER, &chip, ty.small(), rgb(WARM, 245), ty.gap() * 1.5, cw - padx);
    UPD_CHIP.with(|c| c.set(Some(cr)));
    hr.union(cr)
}

/// Dai dau man ngang: trai = ngay/thoi tiet/may,
/// giua = ten bot, phai = gio. Tra ve day dai; moi khung ben duoi bat dau cung 1 duong.
fn draw_header_land(p: &egui::Painter, l: f32, rgt: f32, colw: f32, top: f32, ty: Ty, d: &HudData) -> f32 {
    let now = Local::now();
    let date = format!("{}, {} THÁNG {}, {}", WEEKDAY[now.weekday().num_days_from_monday() as usize], now.day(), now.month(), now.year());
    let r1 = put_shrink(p, Pos2::new(l, top), Align2::LEFT_TOP, &date, ty.b, c(230), ty.gap() * 1.5, colw);
    let wx_ph = crate::weather::placeholder(&d.weather_city);
    let wx = if d.weather.is_empty() { wx_ph.as_str() } else { d.weather.as_str() };
    let r2 = put_shrink(p, Pos2::new(l, r1.bottom() + ty.b * 0.35), Align2::LEFT_TOP, wx, ty.small(), white(215), ty.gap() * 1.5, colw);
    let r3 = host_line(p, Pos2::new(l, r2.bottom() + ty.b * 0.3), egui::Align::Min, ty, d, colw);
    let hb = r3.bottom();
    let cr = with_num(|| put_shrink(p, Pos2::new(rgt, top), Align2::RIGHT_TOP, &format!("{:02}:{:02}", now.hour(), now.minute()), (hb - top) * 0.92, white(240), ty.b * 0.1, colw));
    if now.second() % 2 == 1 {
        p.rect_filled(Rect::from_center_size(cr.center(), Vec2::new(ty.b * 0.35, cr.height() * 0.45)), 0.0, Color32::from_black_alpha(120));
    }
    let hb = hb.max(cr.bottom());
    // ten bot giua, can giua theo chieu doc cua dai
    let tw = rgt - l - 2.0 * colw;
    let th = draw_title(&p.with_clip_rect(Rect::NOTHING), 0.0, 0.0, ty, d, tw);
    draw_title(p, (l + rgt) / 2.0, top + ((hb - top - th) / 2.0).max(0.0), ty, d, tw);
    hb
}


fn draw_ring(p: &egui::Painter, cen: Pos2, r: f32, ty: Ty, t: f32, d: &HudData) {
    let s = ty.b / 13.0;
    let busy = d.primary_state == 2;
    let speed = if busy { 2.4 } else { 1.0 };
    p.circle_stroke(cen, r, Stroke::new(1.0, c(70)));
    // lop hat kieu loi JARVIS: hat quay cham, nhap nhay, vai hat cam lam diem nhan
    for i in 0..72 {
        let fr = ((i as f32 * 12.9898).sin() * 43758.547).fract().abs();
        let rr = r * (0.52 + 0.36 * fr);
        let sp = 0.04 + 0.22 * ((i * 7 % 11) as f32 / 11.0);
        let a = t * sp * if i % 2 == 0 { 1.0 } else { -1.0 } + i as f32 * 2.399;
        let tw = 0.5 + 0.5 * (t * (1.2 + fr * 3.0) + i as f32).sin();
        let col = if i % 13 == 0 { rgb(WARM, (90.0 + 150.0 * tw) as u8) } else { c((50.0 + 150.0 * tw) as u8) };
        p.circle_filled(cen + Vec2::angled(a) * rr, (1.0 + 1.8 * tw) * s.max(0.8), col);
    }
    for i in 0..120 {
        let a = i as f32 * std::f32::consts::TAU / 120.0;
        let long = i % 10 == 0;
        let (r0, r1) = if long { (r - 14.0 * s, r + 6.0 * s) } else { (r - 6.0 * s, r) };
        p.line_segment([cen + Vec2::angled(a) * r0, cen + Vec2::angled(a) * r1], Stroke::new(if long { 1.6 } else { 1.0 }, c(if long { 200 } else { 90 })));
    }
    for (lbl, a) in [("N", -90f32), ("E", 0.0), ("S", 90.0), ("W", 180.0)] {
        spaced(p, cen + Vec2::angled(a.to_radians()) * (r + ty.b * 1.4), Align2::CENTER_CENTER, lbl, ty.small(), c(200), 0.0);
    }
    let rot = t * 0.12 * speed;
    for (k, (rr, w, segs, dir)) in [(r * 0.93, 4.0, 3, 1.0f32), (r * 0.8, 2.0, 5, -1.0), (r * 0.68, 3.0, 2, 1.0)].iter().enumerate() {
        let n = *segs as f32;
        for j in 0..*segs {
            let a0 = rot * dir * (1.0 + k as f32 * 0.4) + j as f32 * std::f32::consts::TAU / n;
            let len = std::f32::consts::TAU / n * (0.55 + 0.25 * ((j + k) % 2) as f32);
            glow_line(p, arc_pts(cen, *rr, a0, a0 + len), *w * 0.7 * s.max(1.0), if k == 1 { 230 } else { 170 });
        }
    }
    for i in 0..36 {
        let a = -rot * 1.6 + i as f32 * std::f32::consts::TAU / 36.0;
        if i % 4 != 0 {
            p.line_segment([cen + Vec2::angled(a) * (r * 0.735), cen + Vec2::angled(a) * (r * 0.76)], Stroke::new(3.0 * s.max(1.0), white(if i % 3 == 0 { 220 } else { 90 })));
        }
    }
    for i in 0..6 {
        let a = rot * 0.7 + i as f32 * std::f32::consts::TAU / 6.0;
        let tip = cen + Vec2::angled(a) * (r * 0.86);
        let b1 = cen + Vec2::angled(a - 0.03) * (r * 0.83);
        let b2 = cen + Vec2::angled(a + 0.03) * (r * 0.83);
        p.add(Shape::convex_polygon(vec![tip, b1, b2], white(200), Stroke::NONE));
    }
    let (ri, ro) = (r * 0.47, r * 0.6);
    for i in 0..180 {
        let a = i as f32 * std::f32::consts::TAU / 180.0;
        let amp = if busy { 0.55 } else if d.primary_state == 1 { 0.3 } else { 0.12 };
        let w = 0.35 + amp * (0.5 + 0.5 * (t * 3.0 * speed + i as f32 * 0.37).sin() * (t * 1.3 + i as f32 * 0.11).cos());
        p.line_segment([cen + Vec2::angled(a) * ri, cen + Vec2::angled(a) * (ri + (ro - ri) * w)], Stroke::new(1.4 * s.max(1.0), white(if i % 2 == 0 { 170 } else { 90 })));
    }
    for k in 0..18 {
        let rr = ri * (1.0 - k as f32 / 18.0);
        p.circle_filled(cen, rr, { let (r, g, b) = accent(); Color32::from_rgba_unmultiplied((r as f32 * 0.25) as u8, (g as f32 * 0.35) as u8, (b as f32 * 0.38) as u8, (6 + k * 2) as u8) });
    }
    p.circle_stroke(cen, ri, Stroke::new(1.0, c(150)));
    // chu ben trong theo co cua vong de khong tran
    let k = (ri / 150.0).clamp(0.5, 2.5);
    let status_col = if d.mood == 2 { c(255) } else if d.primary_state == 0 { rgb(WARM, 230) } else { white(235) };
    let status = if d.mood == 2 { &d.mood_text } else { &d.primary };
    put_shrink(p, cen - Vec2::new(0.0, ri * 0.42), Align2::CENTER_CENTER, status, 15.0 * k, status_col, 4.0 * k, ri * 1.6);
    let br = spaced(p, cen + Vec2::new(-6.0 * k, 4.0 * k), Align2::CENTER_CENTER, &d.task_struck.iter().filter(|s| !**s).count().to_string(), 80.0 * k, white(245), 0.0);
    spaced(p, Pos2::new(br.right() + 4.0, br.bottom() - 18.0 * k), Align2::LEFT_BOTTOM, "VIỆC", 15.0 * k, c(220), 1.0);
    put_shrink(p, cen + Vec2::new(0.0, ri * 0.48), Align2::CENTER_CENTER, if d.zalo { "ĐANG NGHE ZALO" } else { "CHỜ KẾT NỐI ZALO" }, 12.0 * k, c(220), 3.0 * k, ri * 1.6);
}

fn sys_h(ty: Ty) -> f32 {
    ty.panel_h(7.0 * ty.row())
}
/// Ve bang HE THONG; tra ve o dong CANH PHONG (bam de bat/tat)
fn draw_system(p: &egui::Painter, r: Rect, ty: Ty, d: &HudData) -> Rect {
    let inn = frame(p, r, "HỆ THỐNG", false, ty);
    let ok = |b: bool| if b { white(235) } else { rgb(WARM, 240) };
    let rows = [
        ("ZALO", d.zalo_text.clone(), ok(d.zalo)),
        ("TELEGRAM", match d.tg { None => "CHƯA BẬT".into(), Some(true) => "ĐÃ KẾT NỐI".into(), Some(false) => if d.tg_paired { "MẤT KẾT NỐI".into() } else { "CHƯA GHÉP".into() } }, match d.tg { None => c(160), Some(b) => ok(b) }),
        ("PRIMARY", d.primary.clone(), ok(d.primary_state != 0)),
        ("BRAIN NAS", if d.brain_ok { "TRỰC TUYẾN".into() } else { "MẤT KẾT NỐI".into() }, ok(d.brain_ok)),
        ("AGENT", format!("{} SẴN SÀNG", d.agents), ok(d.agents > 0)),
        ("GIỌNG NÓI", if d.voice { "BẬT".into() } else { "TẮT".into() }, c(200)),
        (
            "CANH PHÒNG",
            match &d.sentry {
                None => "TẮT".into(),
                Some((t, 0)) => format!("ĐANG CANH TỪ {t}"),
                Some((t, n)) => format!("TỪ {t} · {n} BÁO ĐỘNG"),
            },
            match &d.sentry {
                None => c(200),
                Some((_, 0)) => white(240),
                Some(_) => rgb(WARM, 240),
            },
        ),
    ];
    let n = rows.len();
    let dy = (inn.height() / n as f32).max(ty.row());
    for (i, (k, v, col)) in rows.into_iter().enumerate() {
        row(p, inn, inn.top() + dy * (i as f32 + 0.5), k, &v, col, ty);
    }
    let y = inn.top() + dy * (n as f32 - 0.5);
    Rect::from_min_max(Pos2::new(inn.left(), y - dy / 2.0), Pos2::new(inn.right(), y + dy / 2.0))
}

fn tel_h(ty: Ty) -> f32 {
    ty.panel_h(4.0 * ty.meter_h() + 3.0 * ty.row() * 0.85)
}
fn draw_telemetry(p: &egui::Painter, r: Rect, ty: Ty, d: &HudData) {
    let inn = frame(p, r, "TELEMETRY", false, ty);
    let items = [("CPU", Some(d.cpu)), ("BỘ NHỚ", Some(d.ram)), ("Ổ D", Some(d.disk_d)), ("NAS", d.disk_z)];
    let rows_h = 3.0 * ty.row() * 0.85;
    let mh = inn.height() - rows_h;
    let dy = (mh / items.len() as f32).max(ty.meter_h());
    for (i, (k, v)) in items.into_iter().enumerate() {
        let y = inn.top() + dy * i as f32 + (dy - ty.meter_h()) / 2.0;
        match v {
            Some(v) => meter(p, inn, y, k, v, ty),
            None => row(p, inn, y + ty.b, k, "MẤT KẾT NỐI", rgb(WARM, 240), ty),
        }
    }
    let up = d.up_secs;
    let uptime = if up >= 86400 { format!("{}N {:02}:{:02}", up / 86400, up / 3600 % 24, up / 60 % 60) } else { format!("{:02}:{:02}:{:02}", up / 3600, up / 60 % 60, up % 60) };
    let y0 = inn.top() + mh + ty.row() * 0.42;
    let small_row = |y: f32, k: &str, v: &str| {
        let kr = spaced(p, Pos2::new(inn.left(), y), Align2::LEFT_CENTER, k, ty.small(), c(225), ty.gap());
        with_num(|| put(p, Pos2::new(inn.right(), y), Align2::RIGHT_CENTER, v, ty.small(), white(225), ty.gap(), inn.right() - kr.right() - ty.b));
    };
    small_row(y0, "UPTIME", &uptime);
    small_row(y0 + ty.row() * 0.85, "MẠNG", &format!("↓ {}  ↑ {}", human_rate(d.net_down), human_rate(d.net_up)));
    small_row(y0 + ty.row() * 1.7, "TIẾN TRÌNH", &d.procs.to_string());
}

fn cal_cell_h(ty: Ty) -> f32 {
    ty.row() * 0.9
}
/// phan co dinh cua bang LICH (dau bang + thu + luoi 6 tuan + dong SAP TOI), chua tinh cac dong viec
fn sched_fixed(ty: Ty) -> f32 {
    ty.panel_h(ty.row() * 0.8 + 6.0 * cal_cell_h(ty) + ty.row() * 1.05)
}

enum CalAct {
    Shift(i32),
    Today,
    Day(chrono::NaiveDate),
}

/// Lich ca thang + SAP TOI. Bam ‹ › doi thang, bam ten thang ve thang nay, bam 1 ngay xem viec ngay do.
/// `ui` = None: chi ve (ban to luc an HUD, khong bam duoc)
fn draw_schedule(p: &egui::Painter, ui: Option<&egui::Ui>, r: Rect, ty: Ty, d: &HudData, ym: (i32, u32), sel: Option<chrono::NaiveDate>, rows_n: usize) -> Option<CalAct> {
    use chrono::Datelike;
    let mut act = None;
    let tap = |rc: Rect, name: &str, k: i64| -> (bool, bool) {
        ui.map(|u| {
            let h = u.interact(rc, u.scope_id().with((name, k)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            (h.hovered(), h.clicked())
        })
        .unwrap_or((false, false))
    };
    let today = Local::now().date_naive();
    let label = format!("THÁNG {} · {}", ym.1, ym.0);
    let aw = ty.b * 1.6;
    let lw = text_w(p, &label, ty.small(), ty.gap());
    let inn = frame_r(p, r, "LỊCH", false, ty, lw + aw * 2.0 + ty.b);
    // dau bang: ‹ THANG 12 · 2026 ›
    let yh = r.top() + ty.head_h() * 0.45;
    let xr = r.right() - ty.pad();
    let nx = Rect::from_center_size(Pos2::new(xr - aw * 0.5, yh), Vec2::new(aw, ty.b * 1.6));
    let lb = Rect::from_min_max(Pos2::new(nx.left() - lw - ty.b * 0.4, yh - ty.b * 0.8), Pos2::new(nx.left() - ty.b * 0.4, yh + ty.b * 0.8));
    let pv = Rect::from_center_size(Pos2::new(lb.left() - ty.b * 0.4 - aw * 0.5, yh), Vec2::new(aw, ty.b * 1.6));
    let cur = ym == (today.year(), today.month());
    spaced(p, Pos2::new(lb.right(), yh), Align2::RIGHT_CENTER, &label, ty.small(), if cur { white(235) } else { rgb(WARM, 235) }, ty.gap());
    for (rc, t, k) in [(pv, "‹", -1), (nx, "›", 1)] {
        let (hov, clk) = tap(rc, "cal-shift", k as i64);
        p.text(rc.center(), Align2::CENTER_CENTER, t, egui::FontId::proportional(ty.b * 1.3), if hov { white(255) } else { c(200) });
        if clk {
            act = Some(CalAct::Shift(k));
        }
    }
    if !cur && tap(lb, "cal-today", 0).1 {
        act = Some(CalAct::Today);
    }
    // thu
    let cw = inn.width() / 7.0;
    let wy = inn.top() + ty.row() * 0.4;
    for (i, w) in ["T2", "T3", "T4", "T5", "T6", "T7", "CN"].iter().enumerate() {
        spaced(p, Pos2::new(inn.left() + cw * (i as f32 + 0.5), wy), Align2::CENTER_CENTER, w, ty.small(), if i == 6 { rgb(WARM, 200) } else { c(170) }, ty.gap());
    }
    let ch = cal_cell_h(ty);
    let g0 = inn.top() + ty.row() * 0.8;
    let start = crate::gcal::grid_start(ym.0, ym.1);
    for k in 0..42 {
        let day = start + chrono::Duration::days(k);
        let (row, col) = ((k / 7) as f32, (k % 7) as f32);
        let cell = Rect::from_min_size(Pos2::new(inn.left() + cw * col, g0 + ch * row), Vec2::new(cw, ch));
        let inside = day.month() == ym.1;
        let evs = crate::gcal::on_day(&d.cal, day);
        let (hov, clk) = tap(cell, "cal-day", k);
        if day == today {
            p.rect_filled(cell.shrink(ty.b * 0.12), 2.0, c(70));
            p.rect_stroke(cell.shrink(ty.b * 0.12), 2.0, Stroke::new(1.2, white(230)), egui::StrokeKind::Inside);
        } else if Some(day) == sel {
            p.rect_stroke(cell.shrink(ty.b * 0.12), 2.0, Stroke::new(1.2, rgb(WARM, 230)), egui::StrokeKind::Inside);
        } else if hov {
            p.rect_stroke(cell.shrink(ty.b * 0.12), 2.0, Stroke::new(1.0, c(120)), egui::StrokeKind::Inside);
        }
        let col_t = if day == today {
            white(255)
        } else if !inside {
            c(80)
        } else if day.weekday() == chrono::Weekday::Sun {
            rgb(WARM, 215)
        } else {
            white(215)
        };
        p.text(Pos2::new(cell.center().x, cell.top() + ch * 0.38), Align2::CENTER_CENTER, day.day().to_string(), egui::FontId::proportional(ty.b * 0.95), col_t);
        // cham: trang = Google, cam = bao thuc / lich hen DCB (toi da 3)
        let n = evs.len().min(3);
        for (j, e) in evs.iter().take(3).enumerate() {
            let x = cell.center().x + (j as f32 - (n as f32 - 1.0) / 2.0) * ty.b * 0.42;
            let col_d = if e.src == 0 { if inside { white(230) } else { c(110) } } else { rgb(WARM, if inside { 235 } else { 120 }) };
            p.circle_filled(Pos2::new(x, cell.top() + ch * 0.86), ty.b * 0.12, col_d);
        }
        if clk {
            act = Some(CalAct::Day(day));
        }
    }
    // SAP TOI / viec cua ngay dang chon
    let ly = g0 + ch * 6.0 + ty.row() * 0.15;
    p.line_segment([Pos2::new(inn.left(), ly), Pos2::new(inn.right(), ly)], Stroke::new(1.0, c(70)));
    let (head, list): (String, Vec<crate::gcal::Item>) = match sel {
        Some(dsel) => (format!("NGÀY {}", dsel.format("%d/%m/%Y")), crate::gcal::on_day(&d.cal, dsel).into_iter().take(rows_n).cloned().collect()),
        None => ("SẮP TỚI".into(), crate::gcal::upcoming(&d.cal, rows_n)),
    };
    let hy = ly + ty.row() * 0.45;
    spaced(p, Pos2::new(inn.left(), hy), Align2::LEFT_CENTER, &head, ty.small(), c(190), ty.gap());
    if !d.cal_err.is_empty() {
        spaced(p, Pos2::new(inn.right(), hy), Align2::RIGHT_CENTER, "GOOGLE: CHƯA LẤY ĐƯỢC", ty.small(), rgb(WARM, 220), ty.gap());
    }
    let y0 = ly + ty.row() * 0.9;
    if list.is_empty() {
        spaced(p, Pos2::new(inn.left(), y0 + ty.row() * 0.5), Align2::LEFT_CENTER, if sel.is_some() { "KHÔNG CÓ LỊCH" } else { "CHƯA CÓ LỊCH SẮP TỚI" }, ty.b, c(170), ty.gap());
        return act;
    }
    let whens: Vec<String> = list
        .iter()
        .map(|it| match (&it.time, sel.is_some()) {
            (Some(t), true) => t.clone(),
            (None, true) => "CẢ NGÀY".into(),
            (Some(t), false) => format!("{} {t}", it.date.format("%d/%m")),
            (None, false) => it.date.format("%d/%m").to_string(),
        })
        .collect();
    // cot ngay/gio rong dung bang chu dai nhat dang hien (khong chua cho thua -> ten viec it bi cat)
    let tw = whens.iter().map(|w| text_w(p, w, ty.b, ty.gap())).fold(0.0, f32::max);
    let lx = inn.left() + tw + ty.b * 1.8;
    for (i, it) in list.iter().enumerate() {
        let y = y0 + ty.row() * (i as f32 + 0.5);
        let when = &whens[i];
        let hot = it.date == today;
        spaced(p, Pos2::new(inn.left(), y), Align2::LEFT_CENTER, when, ty.b, if it.src != 0 { rgb(WARM, 240) } else if hot { white(245) } else { white(220) }, ty.gap());
        p.circle_filled(Pos2::new(lx - ty.b * 0.85, y), ty.b * 0.16, if it.src != 0 { rgb(WARM, 230) } else { c(180) });
        put(p, Pos2::new(lx, y), Align2::LEFT_CENTER, &it.title.to_uppercase(), ty.b, if hot { white(245) } else { c(220) }, ty.gap(), inn.right() - lx);
    }
    act
}



fn mail_h(ty: Ty) -> f32 {
    ty.panel_h(4.0 * ty.row())
}

/// Bieu tuong ung dung trong o MANG XA HOI (ve bang net, cung mau HUD)
fn app_icon(p: &egui::Painter, ctr: Pos2, s: f32, app: usize, col: Color32) {
    let st = Stroke::new((s * 0.08).max(1.2), col);
    match app {
        0 => {
            // phong thu
            let r = Rect::from_center_size(ctr, Vec2::new(s, s * 0.72));
            p.rect_stroke(r, s * 0.08, st, egui::StrokeKind::Middle);
            p.line_segment([r.left_top(), Pos2::new(r.center().x, r.top() + r.height() * 0.58)], st);
            p.line_segment([r.right_top(), Pos2::new(r.center().x, r.top() + r.height() * 0.58)], st);
        }
        _ => {
            // vong tron + chu f
            p.circle_stroke(ctr, s * 0.5, st);
            p.text(ctr + Vec2::new(s * 0.04, s * 0.04), Align2::CENTER_CENTER, "f", FontId::proportional(s * 0.78), col);
        }
    }
}

/// O "MANG XA HOI": moi ung dung 1 khoi 2 dong co icon, huy hieu so,
/// dong duoi = thong bao moi nhat. Tra ve ung dung duoc bam (0 Gmail, 1 Facebook).
fn draw_social(p: &egui::Painter, ui: &egui::Ui, r: Rect, ty: Ty, d: &HudData) -> Option<usize> {
    let inn = frame_r(p, r, "MẠNG XÃ HỘI", false, ty, 0.0);
    let m = &d.mail;
    let g = match (m.checked, m.authed) {
        (false, _) => (String::new(), "ĐANG MỞ GMAIL NGẦM…".to_string(), c(160)),
        (_, Some(false)) => ("CHƯA ĐĂNG NHẬP".to_string(), "BẤM ĐỂ ĐĂNG NHẬP CHO BOT".to_string(), c(160)),
        (_, None) => (String::new(), "ĐANG LẤY THƯ…".to_string(), c(160)),
        (_, Some(true)) => (
            if !m.unread.is_empty() && m.unread != "0" { format!("{} CHƯA ĐỌC", m.unread) } else { String::new() },
            match m.items.first() {
                Some((f, s, _)) => format!("{f} — {s}"),
                None if !m.err.is_empty() => m.err.to_uppercase(),
                None => "KHÔNG CÓ THƯ".to_string(),
            },
            white(225),
        ),
    };
    let msg = match d.msg {
        0 => "ĐỒNG BỘ MESSENGER? BẤM ĐỂ CHỌN",
        2 => "MESSENGER CHƯA ĐỒNG BỘ · BẤM ĐỂ ĐỒNG BỘ",
        3 => "MESSENGER: ĐÃ ĐỒNG BỘ",
        _ => "",
    };
    let f = match d.fb {
        _ if d.busy.is_some() => {
            let (t, n, stopped) = d.busy.clone().unwrap_or_default();
            let sub = if stopped { "TRẢ LỜI THAY ĐÃ DỪNG · BẤM ĐỂ TẮT CHẾ ĐỘ BẬN".to_string() } else { format!("ĐÃ TRẢ LỜI THAY {n} NGƯỜI · BẤM ĐỂ TẮT NGAY") };
            (t, sub, rgb(WARM, 235))
        }
        (Some(false), _) => ("CHƯA ĐĂNG NHẬP".to_string(), "BẤM ĐỂ ĐĂNG NHẬP CHO BOT".to_string(), c(160)),
        (Some(true), n) if d.msg == 0 || d.msg == 2 => (n.filter(|n| *n > 0).map(|n| format!("{n} THÔNG BÁO")).unwrap_or_default(), msg.to_string(), rgb(WARM, 220)),
        (_, Some(n)) if n > 0 => (format!("{n} THÔNG BÁO"), if msg.is_empty() { "BẤM ĐỂ MỞ TRÌNH DUYỆT CỦA ANH".to_string() } else { format!("{msg} · BẤM ĐỂ MỞ") }, c(190)),
        (Some(true), _) => (String::new(), if msg.is_empty() { "KHÔNG CÓ THÔNG BÁO MỚI · BẤM ĐỂ MỞ".to_string() } else { format!("{msg} · BẤM ĐỂ MỞ") }, c(160)),
        _ => (String::new(), "ĐANG MỞ NGẦM…".to_string(), c(160)),
    };
    let mut hit = None;
    for (i, (name, (badge, sub, sc))) in [("GMAIL", g), ("FACEBOOK", f)].into_iter().enumerate() {
        let y0 = inn.top() + ty.row() * 2.0 * i as f32;
        let br = Rect::from_min_max(Pos2::new(inn.left(), y0), Pos2::new(inn.right(), y0 + ty.row() * 2.0));
        let h = ui.interact(br, ui.scope_id().with(("hud-social", i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        if h.hovered() {
            p.rect_filled(br, 2.0, c(40));
        }
        if h.clicked() {
            hit = Some(i);
        }
        if i > 0 {
            p.line_segment([Pos2::new(inn.left(), y0), Pos2::new(inn.right(), y0)], Stroke::new(1.0, c(60)));
        }
        let s = ty.row() * 1.05;
        app_icon(p, Pos2::new(inn.left() + s * 0.5, y0 + ty.row()), s, i, c(220));
        let x = inn.left() + s + ty.b * 0.7;
        let y1 = y0 + ty.row() * 0.55;
        let nr = spaced(p, Pos2::new(x, y1), Align2::LEFT_CENTER, name, ty.small(), c(230), ty.gap());
        note_label(&format!("{name} tên"), nr);
        if !badge.is_empty() {
            let bw = inn.right() - nr.right() - ty.b;
            let b = put(p, Pos2::new(inn.right(), y1), Align2::RIGHT_CENTER, &badge, ty.small(), rgb(WARM, 240), ty.gap(), bw);
            note_label(&format!("{name} huy hiệu"), b);
        }
        let l = put(p, Pos2::new(x, y0 + ty.row() * 1.45), Align2::LEFT_CENTER, &sub, ty.small(), sc, ty.gap() * 0.5, inn.right() - x);
        note_label(&format!("{name} dòng tin"), l);
    }
    hit
}

/// Cua so hoan tac sau khi bam Done (giay)
const UNDO_S: f64 = 10.0;


/// Nut gon tren HUD
#[derive(Clone, Copy, PartialEq)]
enum Quick {
    Task,
    History,
    Cam,
    Sentry,
    SentrySet,
    Silence,
}

fn quick_h(ty: Ty) -> f32 {
    ty.panel_h(ty.row() * 2.0 + ty.b * 2.4)
}

/// Bang NHANH: TASK · HISTORY (bat ra trong HUD) / CAM (cua so rieng) · SENTRY ON/OFF + ⚙ (cua so canh phong)
fn draw_quick(p: &egui::Painter, ui: &egui::Ui, r: Rect, ty: Ty, d: &HudData, open: Option<HudPanel>) -> Option<(Quick, Rect)> {
    let inn = frame_r(p, r, "NHANH", false, ty, 0.0);
    let g = ty.b * 0.6;
    let bh = ((inn.height() - g) / 2.0).max(ty.b * 1.8);
    let bw = (inn.width() - g) / 2.0;
    let waiting = d.tasks.iter().filter(|t| t.1).count();
    let sentry_on = d.sentry.is_some();
    let cam_open = crate::gui::views::is_open("cams");
    let set_open = crate::gui::views::is_open("sentry");
    let red = rgb(MOOD_WORK, 240);
    let mut out = None;
    let cell = |i: usize, j: usize| Rect::from_min_size(Pos2::new(inn.left() + j as f32 * (bw + g), inn.top() + i as f32 * (bh + g)), Vec2::new(bw, bh));
    let mut btn = |rc: Rect, id: &str, label: &str, sub: &str, on: bool, accent: Option<Color32>, q: Quick| {
        let hit = ui.interact(rc, ui.scope_id().with(("hud-quick", id)), Sense::click());
        let hov = hit.hovered();
        p.rect_filled(rc, 3.0, if on { dk(0.3, 220) } else { dk(0.09, 220) });
        let sc = accent.unwrap_or(if hov || on { white(235) } else { c(140) });
        p.rect_stroke(rc, 3.0, Stroke::new(if on || accent.is_some() { 1.6 } else { 1.0 }, sc), egui::StrokeKind::Inside);
        fx_hover(p, rc, ui.ctx().animate_bool_with_time(hit.id, hov, 0.18), ui.input(|i| i.time) as f32, ty, true);
        let tc = accent.unwrap_or(if hov || on { white(255) } else { c(230) });
        if sub.is_empty() {
            put_shrink(p, rc.center(), Align2::CENTER_CENTER, label, ty.small() * 1.1, tc, ty.gap() * 1.5, rc.width() - ty.b);
        } else {
            put_shrink(p, rc.center() - Vec2::new(0.0, ty.b * 0.45), Align2::CENTER_CENTER, label, ty.small() * 1.1, tc, ty.gap() * 1.5, rc.width() - ty.b);
            put_shrink(p, rc.center() + Vec2::new(0.0, ty.b * 0.6), Align2::CENTER_CENTER, sub, ty.small() * 0.8, if accent.is_some() { tc } else { c(170) }, ty.gap(), rc.width() - ty.b);
        }
        if hit.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            out = Some((q, rc));
        }
    };
    let tsub = if waiting > 0 { format!("{} VIỆC · {waiting} CHỜ ANH", d.tasks.len()) } else { format!("{} VIỆC", d.tasks.len()) };
    btn(cell(0, 0), "task", "TASK", &tsub, open == Some(HudPanel::Tasks), (waiting > 0).then(|| rgb(WARM, 240)), Quick::Task);
    btn(cell(0, 1), "hist", "HISTORY", &format!("{} LỆNH", d.cmds.len()), open == Some(HudPanel::Cmds), None, Quick::History);
    btn(cell(1, 0), "cam", "CAM", if cam_open { "ĐANG MỞ · BẤM ĐỂ ĐÓNG" } else { "4 GÓC EZVIZ" }, cam_open, None, Quick::Cam);
    // SENTRY: o ON/OFF + nut ⚙ vuong nho ben phai (mo cua so canh phong: xem webcam + ve vung)
    let sr = cell(1, 1);
    let gw = bh.min(sr.width() * 0.34);
    let (mr, gr) = (Rect::from_min_max(sr.min, Pos2::new(sr.right() - gw - g * 0.5, sr.bottom())), Rect::from_min_max(Pos2::new(sr.right() - gw, sr.top()), sr.max));
    let talking = crate::sentry_voice::is_speaking();
    btn(mr, "sentry", "SENTRY", if talking { "BẤM ĐỂ TẮT GIỌNG" } else if sentry_on { "ON" } else { "OFF" }, sentry_on, sentry_on.then_some(red), if talking { Quick::Silence } else { Quick::Sentry });
    btn(gr, "sentry-set", "⚙", "", set_open, None, Quick::SentrySet);
    out
}


/// Bang danh sach trang (man hinh ngang); bam 1 lan de mo ngay trong HUD
fn draw_pages(p: &egui::Painter, ui: &egui::Ui, r: Rect, ty: Ty, pages: &[&str], sel: Option<usize>) -> Option<(usize, Rect)> {
    let inn = frame(p, r, "TRANG", false, ty);
    let dy = (inn.height() / pages.len().max(1) as f32).clamp(ty.row() * 0.78, ty.row() * 1.5);
    let mut out = None;
    for (i, name) in pages.iter().enumerate() {
        let y = inn.top() + dy * (i as f32 + 0.5);
        let rect = Rect::from_center_size(Pos2::new(inn.center().x, y), Vec2::new(inn.width() + ty.pad(), dy - 2.0));
        let hit = ui.interact(rect, ui.scope_id().with(("hud-page", i)), Sense::click());
        let on = sel == Some(i);
        if hit.hovered() || on {
            p.rect_filled(rect, 2.0, c(if on { 45 } else { 28 }));
        }
        fx_hover(p, rect, ui.ctx().animate_bool_with_time(hit.id, hit.hovered(), 0.18), ui.input(|i| i.time) as f32, ty, true);
        let col = if hit.hovered() || on { white(255) } else { c(225) };
        let mk = spaced(p, Pos2::new(inn.left(), y), Align2::LEFT_CENTER, "›", ty.b * 1.1, col, 0.0);
        let x = mk.right() + ty.b * 0.6;
        put(p, Pos2::new(x, y), Align2::LEFT_CENTER, &name.to_uppercase(), ty.b, col, ty.gap(), inn.right() - x);
        if hit.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            out = Some((i, rect));
        }
    }
    out
}

impl Hud {
    /// Tien do hien cua khung thu i (0..1)
    fn rv_k(&self, i: usize) -> f32 {
        ((self.rv - i as f32 * RV_STEP) / RV_DUR).clamp(0.0, 1.0)
    }
    /// Painter cho khung thu i: khung ben trai truot tu ngoai mep trai vao, ben phai tu mep phai vao, khung giua mo dan.
    /// Vao: ease-out; ra: chay nguoc cung duong cong (thanh ease-in). Xong hoat canh -> ve thang, khong lop rieng.
    fn rp(&self, p: &egui::Painter, r: Rect, i: usize) -> egui::Painter {
        let k = self.rv_k(i);
        if k >= 1.0 {
            return p.clone();
        }
        if k <= 0.0 {
            return p.with_clip_rect(Rect::NOTHING);
        }
        let e = ease(k);
        let full = p.clip_rect();
        let dx = r.center().x - full.center().x;
        let side = if dx < -full.width() * 0.04 { -1.0 } else if dx > full.width() * 0.04 { 1.0 } else { 0.0 };
        if side == 0.0 {
            let mut q = p.clone();
            q.multiply_opacity(e);
            return q;
        }
        let dist = if side < 0.0 { r.right() - full.left() } else { full.right() - r.left() } + 24.0;
        let parent = p.layer_id();
        let layer = egui::LayerId::new(parent.order, parent.id.with(("hud-slide", i)));
        let ctx = p.ctx().clone();
        ctx.set_sublayer(parent, layer);
        ctx.set_transform_layer(layer, egui::emath::TSTransform::from_translation(Vec2::new(side * dist * (1.0 - e), 0.0)));
        let mut q = egui::Painter::new(ctx, layer, full);
        q.multiply_opacity(0.4 + 0.6 * e);
        q
    }
    /// Boc hieu ung moi cho cac o `slots`
    fn pick_slots(&mut self, slots: &[usize]) {
        let seed = fx_seed_now();
        let last: Vec<u8> = slots.iter().map(|&i| self.fx_kind[i]).collect();
        for (j, k) in fx_pick(&last, seed).into_iter().enumerate() {
            self.fx_kind[slots[j]] = k;
        }
        self.fx_seed = seed as u32;
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, pages: &[&str]) -> HudOut {
        // bo kiem bo cuc chi xet nhan cua khung hinh nay
        LABELS.lock().unwrap_or_else(|e| e.into_inner()).clear();
        let full = ui.max_rect();
        let _ = ui.allocate_rect(full, Sense::click());
        let p = ui.painter_at(full);
        p.rect_filled(full, 0.0, Color32::BLACK);
        let t = ui.input(|i| i.time) as f32;
        let mut d = self.data.clone();
        // thanh bar chay dan toi so that (khong nhay cuc)
        {
            let kk = (ui.input(|i| i.stable_dt).min(0.1) * 4.0).min(1.0);
            let real = [d.cpu, d.ram, d.disk_d, d.disk_z.unwrap_or(0.0)];
            for j in 0..4 {
                self.shown[j] += (real[j] - self.shown[j]) * kk;
            }
            d.cpu = self.shown[0];
            d.ram = self.shown[1];
            d.disk_d = self.shown[2];
            if d.disk_z.is_some() {
                d.disk_z = Some(self.shown[3]);
            }
        }
        // chuyen mau muot (~0.4 giay) ve mau trang thai, khong nhap nhay
        let target = mood_color(d.mood, self.rgb_on);
        let k = (ui.input(|i| i.stable_dt).min(0.1) * 2.5).min(1.0);
        for (j, v) in [target.0, target.1, target.2].into_iter().enumerate() {
            self.tint[j] += (v as f32 - self.tint[j]) * k;
        }
        let px = |x: f32| x.round().clamp(0.0, 255.0) as u32;
        ACC.store((px(self.tint[0]) << 16) | (px(self.tint[1]) << 8) | px(self.tint[2]), std::sync::atomic::Ordering::Relaxed);
        // anh tai xong -> texture (RAM)
        while let Ok((u, img)) = self.pic_rx.try_recv() {
            if let Some(slot) = self.pics.get_mut(&u) {
                *slot = match img {
                    Some(ci) => Pic::Ready(ui.ctx().load_texture(format!("hud-pic-{}", pics_seq()), ci, egui::TextureOptions::LINEAR)),
                    None => Pic::Failed,
                };
            }
        }
        let (w, h) = (full.width(), full.height());
        let portrait = h > w * 1.05;
        // mot thang chu cho tat ca, tinh tu man hinh
        // anh muon chu nho lai
        let ty = Ty { b: if portrait { (w / 58.0).min(h / 108.0) } else { (h / 68.0).min(w / 112.0) }.max(10.0) };
        let m = (w.min(h) * 0.035).max(ty.b); // le an toan
        let gap = ty.b * 0.9;
        self.b_last = ty.b;
        let mut action = HudAction::None;
        let task_act: Option<(String, bool)> = None;
        let task_r: Option<Rect> = None;
        let mut quick: Option<(Quick, Rect)> = None;
        self.ring_r = None;
        // trang dang mo trong khu lam viec
        if matches!(self.open, Some(HudPanel::Page(i)) if i >= pages.len()) {
            self.open = None;
        }
        let sel = match self.open {
            Some(HudPanel::Page(i)) => Some(i),
            _ => None,
        };
        let opened = self.open.is_some();
        let mut toggle: Option<(HudPanel, Rect)> = None;
        let now = ui.input(|i| i.time);
        // tu an khung khi chuot roi HUD > 1.5 giay; khong an khi dang mo trang / o lenh / hop xac nhan / anh / dang go
        {
            if let Some(pp) = ui.input(|i| i.pointer.hover_pos()) {
                // dang an HUD ma chuot nam tren lich full: xem / bam lich, KHONG lam HUD hien lai (anh 15/12)
                if !self.rv_showing && self.cal_big_r.is_some_and(|(r, _, _)| r.contains(pp)) {
                    self.cal_touch = now;
                } else {
                    self.rv_seen = now;
                }
            }
            let keep = self.open.is_some() || self.confirm.is_some() || self.zoom.is_some() || ui.ctx().egui_wants_keyboard_input();
            let show = keep || now - self.rv_seen < RV_DELAY;
            if show && !self.rv_showing {
                // bat dau hien: tu an het va da qua 10 giay -> boc hieu ung moi cho tung o; khong thi chi mo dan
                self.fx_quick = self.rv > 0.0 || now - self.rv_zero_at < RV_QUICK || reduce_motion();
                if !self.fx_quick {
                    self.pick_slots(&[0, 1, 2, 3, 4, 5, 6, 7, 8]);
                }
            }
            self.rv_showing = show;
            let dt = ui.input(|i| i.stable_dt).min(0.1);
            let was = self.rv;
            self.rv = if show { (self.rv + dt).min(RV_MAX) } else { (self.rv - dt).max(0.0) };
            if was > 0.0 && self.rv <= 0.0 {
                self.rv_zero_at = now;
            }
            if std::env::var("DCB_PREVIEW_HUD_ONLY").is_ok() {
                // xem truoc: hien du, hoac DCB_PREVIEW_RV=<giay hoat canh> de chup giua chung
                self.rv = std::env::var("DCB_PREVIEW_RV").ok().and_then(|v| v.parse().ok()).unwrap_or(RV_MAX);
                self.rv_showing = true;
                self.fx_quick = false;
                if let Some(f) = std::env::var("DCB_PREVIEW_FX").ok().and_then(|v| v.parse::<u8>().ok()) {
                    self.fx_kind = [f; 11];
                }
            }
        }
        // khu lam viec vua doi -> bat dau hoat canh bung (tu o vua bam) hoac thu ve
        if self.open != self.prev_open {
            if self.open.is_some() {
                self.anim_t0 = now;
                self.anim_from = self.origin_next.take();
                self.pick_slots(&[9]);
                CARD_SEED.store(fx_seed_now(), std::sync::atomic::Ordering::Relaxed);
            } else if let Some(lw) = self.last_work {
                self.closing = Some((lw, self.anim_from, now));
            }
            self.origin_next = None;
            self.leave_at = None;
            self.prev_open = self.open;
        }
        if ui.input(|i| i.pointer.any_click()) {
            if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
                self.ripples.push((pos, now));
                if self.sound_on {
                    play_tick();
                }
            }
        }
        let mut clicked: Option<usize> = None;
        let mut work_r: Option<Rect> = None;
        draw_grid(&p, full, ty, t);
        // chu chay + huong dan, trong vung an toan
        let band = Rect::from_min_max(Pos2::new(full.left() + m, full.bottom() - m - ty.b * 1.7), Pos2::new(full.right() - m, full.bottom() - m));
        // hang nut gon (cao 1.7b*BK), tam o hint_y; khung phia tren luon cach nut >= 0.5b
        const BK: f32 = 0.78;
        let tb = Ty { b: ty.b * BK };
        let hint_y = band.top() - ty.b * 0.95;
        let bottom = hint_y - ty.b * (0.85 * BK + 0.5);
        let top = full.top() + m;
        let (l, rgt) = (full.left() + m, full.right() - m);
        let hint;
        if portrait {
            let cx = full.center().x;
            let cw = rgt - l;
            let y = draw_title(&p, cx, top, ty, &d, cw);
            let y = draw_clock(&p, cx, y + ty.b * 0.8, egui::Align::Center, ty, &d, cw);
            // vong ~40% chieu ngang, nhung nho lai neu phan ben duoi khong du cho (khong de nut de len khung lenh)
            // o trang: 2 hang chan (10 o -> 5 x 2, khong hang le; Primary chot 14/12 theo quy tac can chinh cua anh)
            let cols = pages.len().div_ceil(2).max(1);
            // o trang dung chung khoang cach gap -> 2 o = dung 1 cot cua luoi 2 cot ben duoi
            let g2 = gap;
            let chh = ty.b * 2.2;
            let pages_h = pages.len().div_ceil(cols) as f32 * (chh + g2) - g2 + gap * 1.5;
            let below = pages_h
                + sys_h(ty).max(tel_h(ty)) + gap
                + mail_h(ty).max(quick_h(ty)) + gap
                + ty.panel_h(2.0 * ty.row());
            let room = (bottom - y - ty.b * 4.6 - below) / 2.0;
            let r = (w * 0.2).min(h * 0.115).min(room).max(w * 0.08);
            let cen = Pos2::new(cx, y + ty.b * 2.2 + r);
            draw_ring(&p, cen, r, ty, t, &d);
            self.ring_c = Some(cen);
            self.ring_r = Some(r);
            // o trang: 2 hang ngay duoi vong
            let chw = (cw - g2 * (cols as f32 - 1.0)) / cols as f32;
            let y0 = cen.y + r + ty.b * 2.4;
            let p0 = p.clone();
            self.cal_big(&p0, Rect::from_min_max(Pos2::new(l, y0), Pos2::new(rgt, bottom)), ty, true);
            let p = self.rp(&p0, Rect::from_min_max(Pos2::new(l, y0), Pos2::new(rgt, y0 + pages_h - gap * 1.5)), 0);
            for (i, name) in pages.iter().enumerate() {
                let (rw, cl) = (i / cols, i % cols);
                let rect = Rect::from_min_size(Pos2::new(l + cl as f32 * (chw + g2), y0 + rw as f32 * (chh + g2)), Vec2::new(chw, chh));
                let hit = ui.interact(rect, ui.scope_id().with(("hud-page", i)), Sense::click());
                p.rect_filled(rect, 4.0, dk(0.09, 200));
                let on = sel == Some(i);
                p.rect_stroke(rect, 4.0, Stroke::new(if on { 2.0 } else { 1.0 }, if hit.hovered() || on { white(230) } else { c(110) }), egui::StrokeKind::Inside);
                let ha = ui.ctx().animate_bool_with_time(hit.id, hit.hovered(), 0.18);
                if ha < 0.5 && !on {
                    fx_trace(&p, rect, t, i as f32 * 0.137);
                }
                fx_hover(&p, rect, ha, t, ty, true);
                put_shrink(&p, rect.center(), Align2::CENTER_CENTER, &name.to_uppercase(), ty.small(), if hit.hovered() || on { white(255) } else { c(225) }, ty.gap(), chw - ty.b);
                if hit.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    clicked = Some(i);
                    self.origin_next = Some(rect);
                }
            }
            let p = p0;
            let mut y = y0 + pages.len().div_ceil(cols) as f32 * (chh + g2) - g2 + gap * 1.5;
            if opened {
                // khu lam viec thay cho cac bang ben duoi; o trang phia tren van bam de chuyen trang
                work_r = Some(Rect::from_min_max(Pos2::new(l, y), Pos2::new(rgt, bottom)));
            } else {
            // hang 1: he thong | telemetry
            let pw = (cw - gap) / 2.0;
            let h1 = sys_h(ty).max(tel_h(ty));
            let (sr, tl) = (Rect::from_min_size(Pos2::new(l, y), Vec2::new(pw, h1)), Rect::from_min_size(Pos2::new(l + pw + gap, y), Vec2::new(pw, h1)));
            let sen = draw_system(&self.rp(&p, sr, 1), sr, ty, &d);
            if panel_hit(ui, sen, "sentry").clicked() {
                self.confirm = Some((SENTRY_TOGGLE.into(), "CANH PHÒNG".into()));
            }
            draw_telemetry(&self.rp(&p, tl, 2), tl, ty, &d);
            y += h1 + gap;
            // hang 2 (cung luoi 2 cot voi hang 1): trai = mang xa hoi, phai = hang nut gon TASK/HISTORY/CAM/SENTRY
            //
            let h2 = mail_h(ty).max(quick_h(ty));
            let mr = Rect::from_min_size(Pos2::new(l, y), Vec2::new(pw, h2));
            let mh = panel_hit(ui, mr, "mail");
            let pm = self.rp(&p, mr, 4);
            if let Some(i) = draw_social(&pm, ui, mr, ty, &d) {
                if i == 1 && d.busy.is_some() {
                    // che do ban: hoi xac nhan roi tat ngay
                    self.confirm = Some((BUSY_OFF.into(), "CHẾ ĐỘ BẬN".into()));
                } else if i == 1 && d.fb.0 == Some(true) && (d.msg == 0 || d.msg == 2) {
                    // Messenger: hoi anh co dong bo khong / mo trang Messenger de anh nhap PIN
                    *WEB_OPEN.lock().unwrap_or_else(|e| e.into_inner()) = Some(if d.msg == 0 { "fb-ask" } else { "fb-sync" }.into());
                    self.open = Some(HudPanel::Mail);
                    self.origin_next = Some(mr);
                } else if i == 1 && d.fb.0 == Some(true) {
                    // Facebook: mo Messenger ngay trong HUD (goi thoai / video duoc) — anh 16/12
                    *WEB_OPEN.lock().unwrap_or_else(|e| e.into_inner()) = Some("fb-msg".into());
                    self.open = Some(HudPanel::Mail);
                    self.origin_next = Some(mr);
                } else {
                    let a = match i {
                        1 => "fb-login",
                        _ if d.mail.authed == Some(false) => "gmail-login",
                        _ => "gmail",
                    };
                    *WEB_OPEN.lock().unwrap_or_else(|e| e.into_inner()) = Some(a.into());
                    self.open = Some(HudPanel::Mail);
                    self.origin_next = Some(mr);
                }
            }
            panel_glow(&pm, mr, &mh, false, &mut toggle, HudPanel::Mail);
            let qr = Rect::from_min_size(Pos2::new(l + pw + gap, y), Vec2::new(pw, h2));
            if let Some(q) = draw_quick(&self.rp(&p, qr, 5), ui, qr, ty, &d, self.open) {
                quick = Some(q);
            }
            }
            hint = "BẤM GIỮA VÒNG TRÒN ĐỂ NÓI · ENTER ĐỂ RA LỆNH · ESC ĐỂ ẨN XUỐNG KHAY".to_string();
        } else {
            let colw = w * 0.22;
            // cot trai: he thong / trang / telemetry
            let s_h = sys_h(ty);
            let t_h = tel_h(ty);
            // luoi chung: 1 duong mep tren (row_top), 1 duong mep duoi (bottom), khoang cach deu = gap
            let row_top = draw_header_land(&p, l, rgt, colw, top, ty, &d) + gap;
            // lich ban to luc an HUD: mo ra ngay duoi khoi ngay thang (cot trai), rong hon cot mot chut, van ngoai vong
            self.cal_big(&p, Rect::from_min_max(Pos2::new(l, row_top), Pos2::new(l + colw * 1.1, bottom)), ty, false);
            let sr = Rect::from_min_size(Pos2::new(l, row_top), Vec2::new(colw, s_h));
            let sen = draw_system(&self.rp(&p, sr, 0), sr, ty, &d);
            if panel_hit(ui, sen, "sentry").clicked() {
                self.confirm = Some((SENTRY_TOGGLE.into(), "CANH PHÒNG".into()));
            }
            let tel = Rect::from_min_max(Pos2::new(l, bottom - t_h), Pos2::new(l + colw, bottom));
            draw_telemetry(&self.rp(&p, tel, 2), tel, ty, &d);
            let pg = Rect::from_min_max(Pos2::new(l, row_top + s_h + gap), Pos2::new(l + colw, tel.top() - gap));
            if pg.height() > ty.panel_h(ty.row()) {
                if let Some((i, rc)) = draw_pages(&self.rp(&p, pg, 1), ui, pg, ty, pages, sel) {
                    clicked = Some(i);
                    self.origin_next = Some(rc);
                }
            }
            // cot phai: mang xa hoi / hang nut gon TASK · HISTORY · CAM · SENTRY (anh 15/12
            // bo 2 bang LENH GAN DAY / VIEC DANG MO; phan con lai de danh cho view khac)
            let rx = rgt - colw;
            let y = row_top;
            let mr = Rect::from_min_size(Pos2::new(rx, y), Vec2::new(colw, mail_h(ty)));
            let mh = panel_hit(ui, mr, "mail");
            let pm = self.rp(&p, mr, 4);
            if let Some(i) = draw_social(&pm, ui, mr, ty, &d) {
                if i == 1 && d.busy.is_some() {
                    // che do ban: hoi xac nhan roi tat ngay
                    self.confirm = Some((BUSY_OFF.into(), "CHẾ ĐỘ BẬN".into()));
                } else if i == 1 && d.fb.0 == Some(true) && (d.msg == 0 || d.msg == 2) {
                    // Messenger: hoi anh co dong bo khong / mo trang Messenger de anh nhap PIN
                    *WEB_OPEN.lock().unwrap_or_else(|e| e.into_inner()) = Some(if d.msg == 0 { "fb-ask" } else { "fb-sync" }.into());
                    self.open = Some(HudPanel::Mail);
                    self.origin_next = Some(mr);
                } else if i == 1 && d.fb.0 == Some(true) {
                    // Facebook: mo Messenger ngay trong HUD (goi thoai / video duoc) — anh 16/12
                    *WEB_OPEN.lock().unwrap_or_else(|e| e.into_inner()) = Some("fb-msg".into());
                    self.open = Some(HudPanel::Mail);
                    self.origin_next = Some(mr);
                } else {
                    let a = match i {
                        1 => "fb-login",
                        _ if d.mail.authed == Some(false) => "gmail-login",
                        _ => "gmail",
                    };
                    *WEB_OPEN.lock().unwrap_or_else(|e| e.into_inner()) = Some(a.into());
                    self.open = Some(HudPanel::Mail);
                    self.origin_next = Some(mr);
                }
            }
            panel_glow(&pm, mr, &mh, self.open == Some(HudPanel::Mail), &mut toggle, HudPanel::Mail);
            let y = y + mail_h(ty) + gap;
            let qr = Rect::from_min_size(Pos2::new(rx, y), Vec2::new(colw, quick_h(ty)));
            if let Some(q) = draw_quick(&self.rp(&p, qr, 5), ui, qr, ty, &d, self.open) {
                quick = Some(q);
            }
            // giua: ten + vong
            let ml = l + colw + gap;
            let mr = rx - gap;
            let area = Rect::from_min_max(Pos2::new(ml, row_top), Pos2::new(mr, bottom));
            if opened {
                // khu lam viec o giua (thay vong tron), 2 cot ben van chay
                work_r = Some(area);
            } else {
                let r = (area.height() / 2.0 - ty.b * 2.0).min(area.width() / 2.0 - ty.b * 2.0).max(ty.b * 4.0);
                draw_ring(&p, area.center(), r, ty, t, &d);
                self.ring_c = Some(area.center());
                self.ring_r = Some(r);
            }
            hint = "BẤM GIỮA VÒNG TRÒN ĐỂ NÓI · ENTER ĐỂ RA LỆNH · ESC ĐỂ ẨN XUỐNG KHAY".to_string();
        }
        // hang nut gon: TASK / HISTORY bat ra trong HUD; CAM / SENTRY ⚙ la cua so rieng; SENTRY ON/OFF hoi xac nhan
        if let Some((q, rc)) = quick {
            match q {
                Quick::Task => toggle = Some((HudPanel::Tasks, rc)),
                Quick::History => toggle = Some((HudPanel::Cmds, rc)),
                Quick::Sentry => self.confirm = Some((SENTRY_TOGGLE.into(), "CANH PHÒNG".into())),
                Quick::Silence => {
                    crate::sentry_voice::silence("nút SENTRY trên HUD");
                }
                Quick::Cam | Quick::SentrySet => {
                    let kind = if q == Quick::Cam { "cams" } else { "sentry" };
                    let r = if crate::gui::views::is_open(kind) { crate::gui::views::close(kind) } else { crate::gui::views::launch(kind, false) };
                    if let Err(e) = r {
                        self.send_err = Some(e.to_string());
                    }
                }
            }
        }
        // NUT NOI o tam vong tron:
        // bam = bat/tat nghe (che do giu-de-noi: giu chuot). Thay nut MIC nho o duoi.
        if let (Some(cen), Some(rr)) = (self.ring_c, self.ring_r) {
            let hr = rr * 0.42;
            let mrect = Rect::from_center_size(cen, Vec2::splat(hr * 2.0));
            let mhit = ui.interact(mrect, ui.scope_id().with("hud-mic-center"), Sense::click_and_drag());
            let inside = mhit.hover_pos().is_some_and(|q| q.distance(cen) <= hr);
            let down = mhit.is_pointer_button_down_on() && mhit.interact_pointer_pos().is_some_and(|q| q.distance(cen) <= hr);
            if down != self.mic_down {
                self.mic_down = down;
                crate::voice::hud_press(down);
            }
            let vs = crate::voice::state();
            let red = Color32::from_rgb(255, 72, 72);
            if vs.mic_on || vs.connecting || vs.reconnecting {
                // dang nghe: vong do nhip theo muc am + chu ro rang
                let pulse = 0.55 + 0.45 * (t * 4.0).sin().abs();
                let lv = (vs.level * 3.0).clamp(0.0, 1.0);
                p.circle_stroke(cen, hr * (1.0 + 0.08 * lv), Stroke::new(2.0 + 3.0 * lv, red.gamma_multiply(pulse)));
                p.circle_stroke(cen, hr * 1.12, Stroke::new(1.0, red.gamma_multiply(0.5)));
                for k in 0..48 {
                    let a = k as f32 / 48.0 * std::f32::consts::TAU + t * 0.6;
                    let ph = ((t * 9.0 + k as f32 * 0.9).sin() * 0.5 + 0.5) * lv;
                    let (r0, r1) = (hr * 1.16, hr * (1.18 + 0.22 * ph));
                    let dv = Vec2::new(a.cos(), a.sin());
                    p.line_segment([cen + dv * r0, cen + dv * r1], Stroke::new(2.0, red.gamma_multiply(0.85)));
                }
                let tt = if vs.reconnecting || vs.connecting { "ĐANG NỐI MIC…" } else if vs.speaking { "ĐANG NÓI · BẤM ĐỂ TẮT" } else { "ĐANG NGHE · BẤM ĐỂ TẮT" };
                put(&p, cen + Vec2::new(0.0, hr * 1.42 + ty.b * 0.4), Align2::CENTER_CENTER, tt, ty.small(), red, ty.gap() * 1.5, rr * 2.0);
                ui.ctx().request_repaint_after(Duration::from_millis(40));
            } else if inside {
                p.circle_stroke(cen, hr, Stroke::new(1.5, white(200)));
                put(&p, cen + Vec2::new(0.0, hr * 1.42 + ty.b * 0.4), Align2::CENTER_CENTER, "🎤 BẤM ĐỂ NÓI", ty.small(), white(230), ty.gap() * 1.5, rr * 2.0);
            }
            if inside {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        }
        let mut hint = hint;
        if let Some((id, done)) = task_act {
            if !done {
                self.mark_task(&id, false);
            } else if self.confirm.is_none() {
                // bam ✓ -> hoi xac nhan truoc
                let label = d.task_ids.iter().position(|x| *x == id).and_then(|i| d.tasks.get(i)).map(|t| t.0.clone()).unwrap_or_else(|| id.clone());
                self.confirm = Some((id, label));
            }
        }
        let mut hint_c = c(150);
        // khu lam viec: khung + nut; noi dung do App ve vao `work`
        let mut work = None;
        let mut fade = 1.0f32;
        if let (Some(panel), Some(wr)) = (self.open, work_r) {
            let title = match panel {
                HudPanel::Page(i) => pages.get(i).map(|n| n.to_uppercase()).unwrap_or_default(),
                HudPanel::Tasks => "VIỆC ĐANG MỞ".into(),
                HudPanel::Cmds => "LỆNH GẦN ĐÂY".into(),
                HudPanel::Mail if WEB_FB_VIEW.load(std::sync::atomic::Ordering::Relaxed) => "MESSENGER".into(),
                HudPanel::Mail => "GMAIL".into(),
                HudPanel::Console => format!("RA LỆNH CHO {}", d.bot.to_uppercase()),
                HudPanel::Update => d.update.as_ref().map(|r| format!("CÓ BẢN MỚI · {}", r.tag.to_uppercase())).unwrap_or_else(|| "CẬP NHẬT".into()),
            };
            self.last_work = Some(wr);
            const GROW: f64 = 0.16;
            let k = ((now - self.anim_t0) / GROW) as f32;
            if k < 1.0 {
                // khung bung tu o vua bam ra vung lam viec; chua ve noi dung
                let from = self.anim_from.unwrap_or_else(|| Rect::from_center_size(wr.center(), wr.size() * 0.08));
                fx_frame(&p, lerp_rect(from, wr, ease(k)), 0.5 + 0.5 * ease(k), t, ty);
            } else {
                // hieu ung ngau nhien rieng cho moi lan mo trang
                let kind = if std::env::var("DCB_PREVIEW_HUD_ONLY").is_ok() { std::env::var("DCB_PREVIEW_FX").ok().and_then(|v| v.parse().ok()).unwrap_or(self.fx_kind[9]) } else { self.fx_kind[9] };
                let dk = ((now - self.anim_t0 - GROW) / RV_DUR as f64) as f32;
                let shown = if dk < 1.0 && kind == FX_DECODE { decode(&title, dk, t) } else { title.clone() };
                let (body, to_app, close) = draw_work(&p, ui, wr, &shown, ty, false);
                if dk < 1.0 {
                    fx_overlay(&fx_layer(ui.ctx()), wr.expand(2.0), dk, kind, self.fx_seed.wrapping_add(9));
                }
                fade = fx_alpha(kind, dk);
                if let (true, HudPanel::Page(i)) = (to_app, panel) {
                    action = HudAction::Open(i);
                } else if close {
                    self.open = None;
                } else {
                    work = Some((panel, body));
                }
                // Viec / Lenh mo rong: roi chuot khoi khung ~0.7 giay thi tu thu gon
                // (khung Gmail/Facebook khong tu thu gon: khung web giu chuot nen HUD tuong chuot da roi khung)
                if matches!(panel, HudPanel::Tasks | HudPanel::Cmds) {
                    let near = |r: Rect, q: Pos2| r.expand(ty.b * 0.6).contains(q);
                    let inside = ui.input(|i| i.pointer.hover_pos()).is_some_and(|q| near(wr, q) || self.anim_from.is_some_and(|o| near(o, q)));
                    match (inside, self.leave_at) {
                        (true, _) => self.leave_at = None,
                        (false, None) => self.leave_at = Some(now),
                        (false, Some(t0)) if now - t0 > 0.7 => {
                            self.open = None;
                            work = None;
                        }
                        _ => {}
                    }
                }
            }
            hint = match panel {
                HudPanel::Console => "GÕ LỆNH RỒI ENTER ĐỂ GỬI · SHIFT+ENTER XUỐNG DÒNG · ESC ĐỂ THU GỌN".into(),
                HudPanel::Update => "GHI CHÚ BẢN MỚI · BOT KHÔNG TỰ TẢI, KHÔNG TỰ CÀI · ESC HOẶC ✕ ĐÓNG".into(),
                HudPanel::Page(_) => format!("ĐANG MỞ «{title}» TRONG HUD · BẤM Ô KHÁC ĐỂ CHUYỂN · ESC HOẶC ✕ ĐÓNG ĐỂ VỀ BẢNG TỔNG QUAN"),
                HudPanel::Mail if WEB_FB_VIEW.load(std::sync::atomic::Ordering::Relaxed) => "MESSENGER · ANH TỰ BẤM GỌI / NHẬN · BOT KHÔNG TỰ GỌI, KHÔNG TỰ NHẬN · ✕ ĐÓNG ĐỂ VỀ BẢNG TỔNG QUAN".into(),
                HudPanel::Mail => "HỘP THƯ GMAIL · CHỌN THƯ ĐỂ ĐỌC · BẤM ✕ ĐÓNG ĐỂ VỀ BẢNG TỔNG QUAN".into(),
                _ => "ĐANG XEM ĐẦY ĐỦ · RỜI CHUỘT KHỎI KHUNG ĐỂ TỰ THU GỌN · ESC HOẶC ✕ ĐÓNG".into(),
            };
            hint_c = white(220);
        }
        if let Some(i) = clicked {
            // bam o dang mo -> dong; o khac -> chuyen trang
            self.open = if sel == Some(i) { None } else { Some(HudPanel::Page(i)) };
        }
        // nhan "CO BAN MOI" o dai dau -> mo khung ghi chu
        if let Some(r) = UPD_CHIP.with(|c| c.take()) {
            if ui.interact(r, ui.scope_id().with("hud-update"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Xem ghi chú bản mới").clicked() {
                toggle = Some((HudPanel::Update, r));
            }
        }
        if let Some((pn, rc)) = toggle {
            self.open = if self.open == Some(pn) { None } else { Some(pn) };
            self.origin_next = Some(rc);
        }
        // hang nut + huong dan cung tu an (khung thu 7), chu chay (khung thu 8)
        let p0 = p.clone();
        let p = self.rp(&p0, Rect::from_min_max(Pos2::new(l, hint_y - tb.b * 1.1), Pos2::new(rgt, hint_y + tb.b * 1.1)), 7);
        // nut thoat HUD ro rang, goc phai dong huong dan
        let bt = "ẨN XUỐNG KHAY";
        let bw = text_w(&p, bt, tb.small(), tb.gap() * 1.5) + tb.b * 1.6;
        let brect = Rect::from_center_size(Pos2::new(rgt - bw / 2.0, hint_y), Vec2::new(bw, tb.b * 1.7));
        let bhit = ui.interact(brect, ui.scope_id().with("hud-exit"), Sense::click());
        p.rect_filled(brect, 3.0, dk(0.09, 220));
        p.rect_stroke(brect, 3.0, Stroke::new(1.0, if bhit.hovered() { white(240) } else { c(140) }), egui::StrokeKind::Inside);
        put(&p, brect.center(), Align2::CENTER_CENTER, bt, tb.small(), if bhit.hovered() { white(255) } else { c(220) }, tb.gap() * 1.5, bw);
        if bhit.clicked() {
            action = HudAction::Exit;
        }
        // nut ra lenh (goc trai) - anh dan 14/12/2026: go lenh ngay tren HUD
        let ct = if self.open == Some(HudPanel::Console) { "THU GỌN Ô LỆNH" } else { "RA LỆNH" };
        let cw2 = text_w(&p, ct, tb.small(), tb.gap() * 1.5) + tb.b * 1.6;
        let (cmd_click, cmd_r) = hud_button(&p, ui, Pos2::new(l + cw2, hint_y), ct, tb, "hud-console");
        let enter = self.zoom.is_none()
            && !matches!(self.open, Some(HudPanel::Page(_)) | Some(HudPanel::Console))
            && self.confirm.is_none()
            && ui.memory(|m| m.focused().is_none())
            && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if cmd_click || enter {
            self.open = if self.open == Some(HudPanel::Console) { None } else { Some(HudPanel::Console) };
            self.origin_next = Some(cmd_r);
            self.focus_input = true;
            self.at = None;
            if self.open.is_none() {
                work = None;
            }
        }
        let st = if self.sound_on { "ÂM: BẬT" } else { "ÂM: TẮT" };
        let sw = text_w(&p, st, tb.small(), tb.gap() * 1.5) + tb.b * 1.6;
        let (snd, _) = hud_button(&p, ui, Pos2::new(cmd_r.right() + ty.b * 0.6 + sw, hint_y), st, tb, "hud-sound");
        if snd {
            self.sound_on = !self.sound_on;
            let f = paths::state().join("hud-sound.off");
            if self.sound_on {
                let _ = std::fs::remove_file(&f);
            } else {
                let _ = std::fs::write(&f, b"off");
            }
        }
        // nut MIC: noi chuyen bang giong Gemini (t051). Toggle: bam bat/tat; push-to-talk: giu chuot
        let vs = crate::voice::state();
        let red = Color32::from_rgb(255, 72, 72);
        let vt = if vs.reconnecting { "MIC: ĐANG NỐI LẠI" } else if vs.connecting { "MIC: ĐANG NỐI" } else if vs.mic_on && vs.speaking { "MIC BẬT · ĐANG NÓI" } else if vs.mic_on { "MIC BẬT · ĐANG NGHE" } else if vs.connected { "MIC: ĐÃ TẮT" } else { "MIC: TẮT" };
        let dot_w = tb.b * 1.1;
        let vw = text_w(&p, vt, tb.small(), tb.gap() * 1.5) + tb.b * 1.6 + if vs.mic_on { dot_w } else { 0.0 };
        let vx0 = l + cw2 + ty.b * 0.6 + sw + ty.b * 0.6;
        let vr = Rect::from_min_size(Pos2::new(vx0, hint_y - tb.b * 0.85), Vec2::new(vw, tb.b * 1.7));
        // nut MIC nho o duoi chi con khi vong tron khong hien (dang mo trang): binh thuong noi bang tam vong
        let small_mic = self.ring_r.is_none();
        let vhit = ui.interact(vr, ui.scope_id().with("hud-mic"), if small_mic { Sense::click_and_drag() } else { Sense::hover() });
        if small_mic {
            let down = vhit.is_pointer_button_down_on();
            if down != self.mic_down {
                self.mic_down = down;
                crate::voice::hud_press(down);
            }
        }
        let mut lw = cw2 + ty.b * 0.6 + sw;
        if small_mic {
        p.rect_filled(vr, 3.0, if vs.mic_on { Color32::from_rgba_unmultiplied(70, 8, 10, 235) } else { dk(0.09, 235) });
        p.rect_stroke(vr, 3.0, Stroke::new(if vs.mic_on { 1.6 } else { 1.0 }, if vs.mic_on { red } else if vhit.hovered() { white(240) } else { c(140) }), egui::StrokeKind::Inside);
        let tx0 = if vs.mic_on {
            // cham do nhap nhay = micro dang mo
            let pulse = 0.55 + 0.45 * (t * 5.0).sin().abs();
            p.circle_filled(Pos2::new(vr.left() + tb.b * 0.8, hint_y), tb.b * 0.28, red.gamma_multiply(pulse));
            vr.left() + dot_w
        } else {
            vr.left()
        };
        put(&p, Pos2::new((tx0 + vr.right()) / 2.0, hint_y), Align2::CENTER_CENTER, vt, tb.small(), if vs.mic_on { white(255) } else if vhit.hovered() { white(255) } else { c(220) }, tb.gap() * 1.5, vw);
        lw += ty.b * 0.6 + vw;
        if vs.mic_on {
            // song am: 7 vach theo muc am micro
            let bx = vr.right() + tb.b * 0.5;
            for k in 0..7 {
                let ph = ((t * 9.0 + k as f32 * 1.3).sin() * 0.5 + 0.5) * 0.5 + 0.5;
                let hh = (vs.level * 3.0).clamp(0.08, 1.0) * ph * tb.b * 1.4;
                let x = bx + k as f32 * tb.b * 0.32;
                p.rect_filled(Rect::from_center_size(Pos2::new(x, hint_y), Vec2::new(tb.b * 0.16, hh.max(2.0))), 1.0, red);
            }
            lw += tb.b * 2.8;
        }
        }
        if vs.mic_on || vs.speaking || vs.connecting {
            ui.ctx().request_repaint_after(Duration::from_millis(40));
        }
        // chu noi chuyen (transcription) + thong bao, hien khi dang noi hoac trong 20 giay sau
        let recent = vs.last_at.is_some_and(|a| a.elapsed() < Duration::from_secs(20));
        if (vs.mic_on || vs.speaking || recent) && (!vs.lines.is_empty() || !vs.note.is_empty()) {
            let n = vs.lines.len().min(3);
            let rows = n + usize::from(!vs.note.is_empty());
            let bw2 = (rgt - l) * 0.62;
            let lh = ty.b * 1.35;
            // lop tren cung: khong bi trang dang mo ve de len
            let p = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("hud-voice-box")));
            let box_r = Rect::from_min_size(Pos2::new(full.center().x - bw2 / 2.0, hint_y - tb.b * 1.4 - lh * rows as f32 - ty.b * 0.9), Vec2::new(bw2, lh * rows as f32 + ty.b * 0.6));
            p.rect_filled(box_r, 4.0, dk(0.07, 255));
            p.rect_stroke(box_r, 4.0, Stroke::new(1.0, if vs.mic_on { red } else { c(120) }), egui::StrokeKind::Inside);
            let mut y = box_r.top() + ty.b * 0.3 + lh / 2.0;
            let maxw = bw2 - ty.b * 1.2;
            for (me, text) in vs.lines.iter().skip(vs.lines.len() - n) {
                let who = if *me { "ANH" } else { d.bot.as_str() };
                // dong dai: giu phan cuoi (moi nhat)
                let tail: String = { let cs: Vec<char> = text.chars().collect(); let k = cs.len().saturating_sub(140); cs[k..].iter().collect() };
                let line = format!("{}: {}", who.to_uppercase(), tail.trim());
                put_shrink(&p, Pos2::new(box_r.left() + ty.b * 0.6, y), Align2::LEFT_CENTER, &line, ty.b * 0.95, if *me { white(235) } else { c(235) }, 0.0, maxw);
                y += lh;
            }
            if !vs.note.is_empty() {
                put_shrink(&p, Pos2::new(box_r.left() + ty.b * 0.6, y), Align2::LEFT_CENTER, &vs.note, ty.b * 0.9, Color32::from_rgb(255, 176, 64), 0.0, maxw);
            }
        }
        put_shrink(&p, Pos2::new(full.center().x, hint_y), Align2::CENTER_CENTER, &hint, ty.small() * 0.9, hint_c, ty.gap() * 1.5, (rgt - l) - 2.0 * (bw.max(lw) + ty.b));
        let p = p0;
        // dong chu chay o day: anh che xau, bo
        let _ = band;
        // anh phong to (bam bat ky dau / Esc de dong)
        let mut esc_used = false;
        if let Some(u) = self.zoom.clone() {
            if let Some(Pic::Ready(t)) = self.pics.get(&u) {
                let hit = ui.interact(full, ui.scope_id().with("hud-zoom"), Sense::click());
                p.rect_filled(full, 0.0, Color32::from_black_alpha(215));
                let sz = t.resolution_vec2();
                let k = ((w * 0.86) / sz.x).min((h * 0.78) / sz.y);
                let r = Rect::from_center_size(full.center(), sz * k);
                p.image(t.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                glow_line(&p, vec![r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()], 1.0, 200);
                let cap = d.cmds.iter().find(|c| c.img.as_deref() == Some(u.as_str())).map(|c| format!("{} · {}  {}", c.time, c.chan, c.text)).unwrap_or_default();
                put(&p, Pos2::new(full.center().x, r.bottom() + ty.b * 1.2), Align2::CENTER_CENTER, &cap, ty.b, white(230), 0.0, w - 2.0 * m);
                put_shrink(&p, Pos2::new(full.center().x, r.top() - ty.b * 1.2), Align2::CENTER_CENTER, "BẤM BẤT KỲ ĐÂU HOẶC ESC ĐỂ ĐÓNG ẢNH", ty.small(), c(170), ty.gap() * 1.5, w - 2.0 * m);
                if hit.clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    self.zoom = None;
                    esc_used = true;
                }
            } else {
                self.zoom = None;
            }
        }
        if self.zoom.is_some() {
            work = None; // anh phong to dang phu len: khong ve trang de
        }
        // hop xac nhan dong viec: XAC NHAN / HUY, Enter = xac nhan, Esc = huy; chan bam vao moi thu phia sau
        if self.confirm.is_some() && self.confirm_t0 < 0.0 {
            self.confirm_t0 = now;
            self.pick_slots(&[10]);
        } else if self.confirm.is_none() {
            self.confirm_t0 = -1.0;
        }
        if let Some((id, label)) = self.confirm.clone() {
            let _block = ui.interact(full, ui.scope_id().with("hud-confirm-block"), Sense::click());
            let fp = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("hud-confirm")));
            fp.rect_filled(full, 0.0, Color32::from_black_alpha(150));
            let bw = (w * 0.3).max(ty.b * 28.0).min(w - 2.0 * m);
            let bh = ty.head_h() + ty.row() * 1.6 + ty.b * 3.4;
            // dat ngay tren khung VIEC DANG MO neu dang hien, khong thi giua man hinh
            let cen = task_r.map(|r| Pos2::new(r.center().x, r.top() - bh / 2.0 - gap)).unwrap_or(full.center());
            let cen = Pos2::new(cen.x.clamp(m + bw / 2.0, w - m - bw / 2.0), cen.y.clamp(m + bh / 2.0, h - m - bh / 2.0));
            let br = Rect::from_center_size(cen, Vec2::new(bw, bh));
            fp.rect_filled(br, 0.0, dk(0.07, 245));
            let is_busy = id == BUSY_OFF;
            let sen_on = d.sentry.is_some();
            let (title, ask) = if is_busy {
                ("TẮT CHẾ ĐỘ BẬN", "TẮT NGAY? BOT NGỪNG TRẢ LỜI THAY".to_string())
            } else if id == SENTRY_TOGGLE {
                if sen_on {
                    ("TẮT CANH PHÒNG", "TẮT CANH? EM SẼ BÁO ANH QUA ZALO".to_string())
                } else {
                    ("BẬT CANH PHÒNG", "BẬT CANH BẰNG WEBCAM? 15 GIÂY SAU BẮT ĐẦU".to_string())
                }
            } else {
                ("XÁC NHẬN ĐÓNG VIỆC", format!("ĐÓNG {label}?"))
            };
            let inn = frame_r(&fp, br, title, false, ty, 0.0);
            put(&fp, Pos2::new(inn.left(), inn.top() + ty.row() * 0.5), Align2::LEFT_CENTER, &ask, ty.b, white(240), 0.0, inn.width());
            put(&fp, Pos2::new(inn.left(), inn.top() + ty.row() * 1.3), Align2::LEFT_CENTER, "ENTER = XÁC NHẬN · ESC = HUỶ", ty.small(), c(160), ty.gap(), inn.width());
            let by = inn.bottom() - ty.b * 1.1;
            let (no, nr) = hud_button(&fp, ui, Pos2::new(inn.right(), by), "HUỶ", ty, "confirm-no");
            let (yes, _) = hud_button(&fp, ui, Pos2::new(nr.left() - ty.b * 0.8, by), "XÁC NHẬN", ty, "confirm-yes");
            let ck = ((now - self.confirm_t0) / RV_DUR as f64) as f32;
            if ck < 1.0 {
                fx_overlay(&fp, br.expand(2.0), ck, self.fx_kind[10], self.fx_seed.wrapping_add(10));
                ui.ctx().request_repaint();
            }
            let (k_ok, k_no) = ui.input(|i| (i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape)));
            if yes || k_ok {
                self.confirm = None;
                if id == BUSY_OFF {
                    if !crate::gui::preview() {
                        if let Some(rep) = crate::busy::turn_off("anh tắt trên HUD", "Anh (HUD)") {
                            crate::busy::notify_owner(&rep);
                        }
                    }
                } else if id == SENTRY_TOGGLE {
                    if !crate::gui::preview() {
                        // bam tai may: luon bao anh qua Zalo (neu nguoi la tat canh, anh van biet)
                        if sen_on {
                            if let Some(rep) = crate::sentry::turn_off("nút trên máy (HUD)") {
                                crate::busy::notify_owner(&format!("Canh phòng: ĐÃ TẮT TỪ MÁY lúc {}. {rep}", chrono::Local::now().format("%H:%M")));
                            }
                        } else if crate::sentry::turn_on(false, "nút trên máy (HUD)", "hud").is_ok() {
                            crate::busy::notify_owner(&format!("Canh phòng: đã bật từ máy lúc {}. 15 giây nữa em bắt đầu canh bằng webcam.", chrono::Local::now().format("%H:%M")));
                        }
                    }
                } else {
                    self.mark_task(&id, true);
                }
            } else if no || k_no {
                self.confirm = None;
            }
            esc_used |= k_no;
        }
        // cuoc goi Messenger dang do chuong: hop NHAN / TU CHOI kieu HUD. Khong tu nhan; Esc khong lam gi
        //
        let ring = if crate::gui::preview() { std::env::var("DCB_PREVIEW_RING").ok().map(|w| (w, true)) } else { crate::fbweb::ring() };
        if ring.is_none() {
            self.ring_hide = None;
        }
        let ring = ring.filter(|r| self.ring_hide.as_deref() != Some(r.0.as_str()));
        if let Some((who, video)) = ring {
            crate::fbweb::RING_SEEN.store(true, std::sync::atomic::Ordering::SeqCst);
            let _block = ui.interact(full, ui.scope_id().with("hud-ring-block"), Sense::click());
            let fp = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("hud-ring")));
            fp.rect_filled(full, 0.0, Color32::from_black_alpha(150));
            let bw = (w * 0.32).max(ty.b * 30.0).min(w - 2.0 * m);
            let bh = ty.head_h() + ty.row() * 2.2 + ty.b * 3.4;
            let br = Rect::from_center_size(full.center(), Vec2::new(bw, bh));
            for k in 0..3 {
                let t = ((now * 0.7 + k as f64 / 3.0) % 1.0) as f32;
                fp.circle_stroke(br.center(), bh * 0.6 + t * bh * 0.9, Stroke::new(1.5, c((110.0 * (1.0 - t)) as u8)));
            }
            fp.rect_filled(br, 0.0, dk(0.07, 245));
            let inn = frame_r(&fp, br, if video { "CUỘC GỌI VIDEO ĐẾN · MESSENGER" } else { "CUỘC GỌI THOẠI ĐẾN · MESSENGER" }, false, ty, 0.0);
            put(&fp, Pos2::new(inn.left(), inn.top() + ty.row() * 0.6), Align2::LEFT_CENTER, &who.to_uppercase(), ty.b * 1.35, white(245), ty.gap(), inn.width());
            put(&fp, Pos2::new(inn.left(), inn.top() + ty.row() * 1.55), Align2::LEFT_CENTER, "BOT KHÔNG TỰ NHẬN · MIC / CAM CHỈ BẬT KHI ANH BẤM NHẬN · ESC = ẨN HỘP, KHÔNG TỪ CHỐI", ty.small(), c(160), ty.gap(), inn.width());
            let by = inn.bottom() - ty.b * 1.1;
            let (no, nr) = hud_button(&fp, ui, Pos2::new(inn.right(), by), "TỪ CHỐI", ty, "ring-no");
            let (yes, _) = hud_button(&fp, ui, Pos2::new(nr.left() - ty.b * 0.8, by), "NHẬN", ty, "ring-yes");
            if !crate::gui::preview() {
                if yes {
                    crate::fbweb::answer(true);
                    *WEB_OPEN.lock().unwrap_or_else(|e| e.into_inner()) = Some("fb-call".into());
                    self.open = Some(HudPanel::Mail);
                } else if no {
                    crate::fbweb::answer(false);
                }
            }
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.ring_hide = Some(who.clone());
            }
            esc_used = true;
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
        }
        if !esc_used && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            // Esc: dang mo trang -> ve bang tong quan; dang o bang tong quan -> thoat HUD
            if self.open.is_some() {
                self.open = None;
                work = None;
            } else {
                action = HudAction::Exit;
            }
        }
        // khung thu ve cho cu + gon song diem bam: ve tren cung
        let fp = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("hud-fx")));
        // canh bao hologram (vd tu choi nguoi la): hien 3.5 giay, rung nhe, mo dan
        if let Some((txt, until)) = self.alert.clone() {
            let until = if until == 0.0 { now + 3.5 } else { until };
            self.alert = Some((txt.clone(), until));
            let left = (until - now) as f32;
            if left <= 0.0 {
                self.alert = None;
            } else {
                let a = (left / 0.6).min(1.0) * if ((now * 12.0) as i64) % 7 == 0 { 0.55 } else { 1.0 };
                let cen = self.ring_c.unwrap_or(full.center());
                let bw = (w * 0.62).min(ty.b * 40.0);
                let br = Rect::from_center_size(cen, Vec2::new(bw, ty.b * 4.2));
                fp.rect_filled(br, 0.0, Color32::from_rgba_unmultiplied(40, 6, 6, (170.0 * a) as u8));
                for k in 0..3 {
                    let rr = br.expand(k as f32 * 3.0);
                    fp.rect_stroke(rr, 0.0, Stroke::new(1.2, rgb(RED, ((200 - k * 60) as f32 * a) as u8)), egui::StrokeKind::Outside);
                }
                let jit = ((now * 37.0).sin() * 2.0) as f32;
                put_shrink(&fp, cen + Vec2::new(jit, -ty.b * 0.4), Align2::CENTER_CENTER, &txt, ty.head(), rgb(RED, (240.0 * a) as u8), ty.gap() * 2.0, bw - ty.b * 2.0);
                put_shrink(&fp, cen + Vec2::new(0.0, ty.b * 1.2), Align2::CENTER_CENTER, "CHỈ CHỦ BOT ĐƯỢC RA LỆNH", ty.small(), rgb(WARM, (220.0 * a) as u8), ty.gap() * 2.0, bw - ty.b * 2.0);
            }
        }
        if let Some((a, b, t0)) = self.closing {
            let k = ((now - t0) / 0.24) as f32;
            if k >= 1.0 || self.open.is_some() {
                self.closing = None;
            } else {
                let to = b.unwrap_or_else(|| Rect::from_center_size(a.center(), a.size() * 0.08));
                fx_frame(&fp, lerp_rect(a, to, ease(k)), 1.0 - k, t, ty);
            }
        }
        self.ripples.retain(|r| now - r.1 < 0.5);
        for (pos, t0) in &self.ripples {
            let k = ((now - t0) / 0.5) as f32;
            let e = ease(k);
            fp.circle_stroke(*pos, ty.b * (0.4 + 2.6 * e), Stroke::new(2.2 * (1.0 - k) + 0.4, c(((1.0 - k) * 230.0) as u8)));
            fp.circle_stroke(*pos, ty.b * (0.2 + 1.5 * e), Stroke::new(1.0, white(((1.0 - k) * 170.0) as u8)));
        }
        if let Some((r, big, rows)) = self.cal_big_r {
            let q = ui.painter().with_clip_rect(Rect::NOTHING);
            let a = draw_schedule(&q, Some(&*ui), r, big, &self.data, self.cal_ym, self.cal_sel, rows);
            if let Some(a) = a {
                self.cal_touch = now;
                self.cal_act(a);
            }
        }
        if self.open.is_none() {
            self.last_work = None;
        }
        ui.ctx().request_repaint_after(Duration::from_millis(if self.ripples.is_empty() && self.closing.is_none() && now - self.anim_t0 > 1.0 { 33 } else { 16 }));
        HudOut { action, work, fade }
    }
}

/// Vung bam cua 1 khung tren bang tong quan (dang ky truoc khi ve noi dung de anh thumbnail ben trong van bam duoc)
fn panel_hit(ui: &egui::Ui, r: Rect, id: &str) -> egui::Response {
    ui.interact(r, ui.scope_id().with(("hud-panel", id)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Vien sang khi re chuot / dang mo; bam -> bat/tat khung mo rong
fn panel_glow(p: &egui::Painter, r: Rect, h: &egui::Response, on: bool, toggle: &mut Option<(HudPanel, Rect)>, pn: HudPanel) {
    if on {
        p.rect_stroke(r.shrink(2.0), 0.0, Stroke::new(1.5, white(210)), egui::StrokeKind::Inside);
    }
    let a = h.ctx.animate_bool_with_time(h.id, h.hovered(), 0.2);
    fx_hover(p, r.shrink(4.0), a, h.ctx.input(|i| i.time) as f32, Ty { b: (r.width() / 22.0).clamp(10.0, 30.0) }, false);
    if h.clicked() {
        *toggle = Some((pn, r));
    }
}

fn task_status(s: &str) -> &str {
    match s {
        "moi" => "MỚI",
        "dang_lam" => "ĐANG LÀM",
        "cho_anh" => "CHỜ ANH",
        "" => "",
        x => x,
    }
}

impl Hud {
    /// Noi dung khu lam viec khong phai trang app (App goi, da khoac mau HUD).
    /// Tra ve chu anh vua bam gui o o ra lenh.
    /// Anh bam Done (done=true) / Hoan tac (false) tren HUD tai may. Tuong duong
    /// `agentbot.exe task update <id> --status xong --note "anh bấm Done trên HUD lúc HH:MM"`.
    fn mark_task(&mut self, id: &str, done: bool) {
        if self.task_cool.is_some_and(|t| t.elapsed() < Duration::from_millis(800)) {
            return; // bam dup / bam lien tuc: bo qua
        }
        self.task_cool = Some(Instant::now());
        let Ok(cfg) = Config::load() else { return };
        let hm = Local::now().format("%H:%M").to_string();
        if done {
            let prev = self.data.task_items.iter().find(|t| t.id == id).map(|t| t.status.clone()).filter(|s| !s.is_empty()).unwrap_or_else(|| "dang_lam".into());
            match crate::memstore::task_update(&cfg, id, Some("xong"), &format!("anh bấm Done trên HUD lúc {hm}"), None) {
                Ok(_) => {
                    self.task_fx.insert(id.to_string(), (Instant::now(), prev));
                    paths::log_line("agentbot.log", &format!("anh bấm Done việc {id} trên HUD"));
                }
                Err(e) => paths::log_line("agentbot.log", &format!("bấm Done việc {id} lỗi: {e}")),
            }
        } else if let Some((_, prev)) = self.task_fx.remove(id) {
            match crate::memstore::task_update(&cfg, id, Some(&prev), &format!("anh hoàn tác Done trên HUD lúc {hm}"), None) {
                Ok(_) => paths::log_line("agentbot.log", &format!("anh hoàn tác Done việc {id} trên HUD")),
                Err(e) => paths::log_line("agentbot.log", &format!("hoàn tác việc {id} lỗi: {e}")),
            }
        }
        self.task_fx.retain(|_, (t0, _)| t0.elapsed() < Duration::from_secs(3600));
        self.at = None; // doc lai ngay
    }

    pub fn panel_ui(&mut self, ui: &mut egui::Ui, panel: HudPanel) -> Option<String> {
        let (acc, txt, mute, warm) = (c(255), white(240), c(170), rgb(WARM, 240));
        match panel {
            HudPanel::Page(_) => None,
            HudPanel::Update => {
                let Some(r) = self.data.update.clone() else {
                    ui.label(RichText::new(format!("Đang chạy bản mới nhất (v{}).", crate::update::current())).color(mute));
                    return None;
                };
                ui.label(RichText::new(format!("{} · đang chạy v{}", r.name, crate::update::current())).strong().color(warm));
                if !r.published.is_empty() {
                    ui.label(RichText::new(format!("Phát hành ngày {}", r.published)).color(mute));
                }
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.button(RichText::new("MỞ TRANG PHÁT HÀNH").strong().color(acc)).on_hover_text(&r.url).clicked() && !crate::gui::preview() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(&r.url));
                    }
                    if ui.button(RichText::new("ẨN THÔNG BÁO NÀY").strong()).on_hover_text("Không nhắc lại bản này nữa; bản sau vẫn báo").clicked() {
                        if !crate::gui::preview() {
                            crate::update::dismiss(&r.tag);
                        }
                        self.data.update = None;
                        self.open = None;
                    }
                });
                ui.add_space(4.0);
                ui.label(RichText::new("Cập nhật: git pull rồi build lại theo README, mục \"Cập nhật\". Bot không tự tải, không tự cài.").color(mute));
                ui.separator();
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.label(RichText::new(if r.notes.is_empty() { "(bản này không có ghi chú)" } else { r.notes.as_str() }).color(txt));
                });
                None
            }
            HudPanel::Tasks => {
                let mut act: Option<(String, bool)> = None;
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    if self.data.task_items.is_empty() {
                        ui.label(RichText::new("Không có việc đang mở.").color(mute));
                    }
                    for t in &self.data.task_items {
                        let undo = self.task_fx.get(&t.id).is_some_and(|(t0, _)| t0.elapsed().as_secs_f64() < UNDO_S);
                        ui.horizontal_wrapped(|ui| {
                            if !t.id.is_empty() {
                                if t.done {
                                    if undo && ui.button(RichText::new("↶ HOÀN TÁC").strong()).clicked() {
                                        act = Some((t.id.clone(), false));
                                    }
                                } else if ui.button(RichText::new("✓ DONE").strong().color(acc)).on_hover_text("Đánh dấu việc này đã xong (sẽ hỏi xác nhận)").clicked() {
                                    act = Some((t.id.clone(), true));
                                }
                                ui.label(RichText::new(&t.id).strong().color(if t.done { mute } else { acc }));
                            }
                            if t.done {
                                ui.label(RichText::new("XONG").strong().color(rgb((90, 235, 170), 220)));
                            } else {
                                ui.label(RichText::new(task_status(&t.status)).strong().color(if t.waiting { warm } else { acc }));
                            }
                            if !t.updated.is_empty() {
                                ui.label(RichText::new(format!("cập nhật {}", t.updated)).small().color(mute));
                            }
                        });
                        if t.done {
                            ui.label(RichText::new(&t.text).strikethrough().color(mute));
                        } else {
                            ui.label(RichText::new(&t.text).color(txt));
                        }
                        if !t.last.is_empty() && !t.done {
                            ui.label(RichText::new(format!("Mới nhất: {}", t.last)).small().color(mute));
                        }
                        ui.add_space(4.0);
                        ui.separator();
                    }
                });
                if let Some((id, done)) = act {
                    if !done {
                        self.mark_task(&id, false);
                    } else if self.confirm.is_none() {
                        let label = self.data.task_items.iter().find(|t| t.id == id).map(|t| format!("{} {}", t.id, short_title(&t.text))).unwrap_or_else(|| id.clone());
                        self.confirm = Some((id, label));
                    }
                }
                None
            }
            HudPanel::Cmds => {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    if self.data.cmds.is_empty() {
                        ui.label(RichText::new("Chưa có lệnh.").color(mute));
                    }
                    for cm in &self.data.cmds {
                        let (sl, sc) = match cm.status {
                            0 => ("CHỜ", acc),
                            1 => ("ĐANG XỬ LÝ", warm),
                            _ => ("ĐÃ TRẢ LỜI", mute),
                        };
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(&cm.time).color(acc));
                            ui.label(RichText::new(&cm.chan).small().color(mute));
                            ui.label(RichText::new(sl).strong().color(sc));
                            if cm.img.is_some() {
                                ui.label(RichText::new("[có ảnh]").small().color(mute));
                            }
                        });
                        ui.label(RichText::new(&cm.text).color(txt));
                        ui.add_space(4.0);
                        ui.separator();
                    }
                });
                None
            }
            HudPanel::Mail => {
                let m = self.data.mail.clone();
                let busy = MAIL_BUSY.load(std::sync::atomic::Ordering::SeqCst);
                ui.horizontal(|ui| {
                    if ui.add_enabled(!busy, egui::Button::new(RichText::new(if busy { "ĐANG LẤY THƯ…" } else { "LÀM MỚI" }).strong())).clicked() {
                        MAIL_REQ.store(true, std::sync::atomic::Ordering::SeqCst);
                        self.at = None;
                    }
                    let note = "chỉ lấy khi anh bấm LÀM MỚI (mỗi lần ~17 nghìn token Antigravity)";
                    ui.label(RichText::new(if m.at.is_empty() { note.to_string() } else { format!("lấy lần cuối lúc {} · {note}", m.at) }).small().color(mute));
                });
                ui.add_space(6.0);
                if busy {
                    ui.label(RichText::new("Đang lấy thư qua Antigravity (khoảng 20 giây)…").color(mute));
                } else if !m.checked {
                    ui.label(RichText::new("Chưa lấy thư. Bấm LÀM MỚI để lấy số thư chưa đọc và 5 tiêu đề mới nhất.").color(mute));
                } else if !m.plugin {
                    ui.label(RichText::new("Chưa thấy plugin Gmail của Antigravity hoặc lệnh agy.").color(warm));
                } else if m.authed == Some(false) {
                    ui.label(RichText::new("Antigravity chưa đăng nhập Gmail.").strong().color(warm));
                    ui.label(RichText::new("Mở app Antigravity, gõ /gmail, bấm Sign in trên thẻ plugin Gmail. DCB dùng chính đăng nhập đó, không có nút đăng nhập riêng và không đọc token.").color(txt));
                } else if !m.err.is_empty() {
                    ui.label(RichText::new(&m.err).color(warm));
                } else {
                    ui.label(RichText::new(format!("{} thư chưa đọc trong hộp đến", if m.unread.is_empty() { "0" } else { &m.unread })).strong().color(txt));
                    ui.add_space(4.0);
                    for (from, subj, date) in &m.items {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(from).strong().color(acc));
                            if !date.is_empty() {
                                ui.label(RichText::new(date).small().color(mute));
                            }
                        });
                        ui.label(RichText::new(subj).color(txt));
                        ui.add_space(4.0);
                        ui.separator();
                    }
                    ui.label(RichText::new(format!("Chỉ hiện người gửi và tiêu đề, nội dung thư không lưu trên máy. Muốn đọc, soạn hay trả lời: nhắn {} (thư gửi đi luôn chờ anh duyệt).", self.data.bot)).small().color(mute));
                }
                None
            }
            HudPanel::Console => {
                let bot = self.data.bot.clone();
                let owner = self.data.owner.clone();
                let busy = self.data.chat.last().is_some_and(|l| l.me);
                egui::ScrollArea::vertical().max_height((ui.available_height() - 120.0).max(60.0)).auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
                    if self.data.chat.is_empty() {
                        ui.label(RichText::new(format!("Gõ lệnh ở ô bên dưới. {bot} nhận như tin {owner} nhắn Zalo và trả lời ngay tại đây (không gửi qua Zalo).")).color(mute));
                    }
                    for l in &self.data.chat {
                        let who = if l.me { owner.to_uppercase() } else { bot.to_uppercase() };
                        ui.label(RichText::new(format!("{who} · {}", l.time)).small().strong().color(if l.me { mute } else { acc }));
                        ui.label(RichText::new(&l.text).color(txt));
                        ui.add_space(6.0);
                    }
                    if busy {
                        ui.label(RichText::new(format!("{bot} đang xử lý…")).italics().color(warm));
                    }
                });
                ui.add_space(6.0);
                let id = ui.make_persistent_id("hud-console-input");
                // Enter = gui, Shift+Enter = xuong dong
                let enter = ui.memory(|m| m.has_focus(id)) && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
                let r = ui.add(
                    egui::TextEdit::multiline(&mut self.input)
                        .id(id)
                        .desired_rows(2)
                        .desired_width(f32::INFINITY)
                        .hint_text("Gõ lệnh… (Enter gửi · Shift+Enter xuống dòng · không gõ mật khẩu ở đây)"),
                );
                if self.focus_input {
                    r.request_focus();
                    self.focus_input = false;
                }
                let mut send = None;
                ui.horizontal(|ui| {
                    let click = ui.button(RichText::new("GỬI").strong()).clicked();
                    if (click || enter) && !self.input.trim().is_empty() {
                        send = Some(std::mem::take(&mut self.input));
                    }
                    if let Some(e) = &self.send_err {
                        ui.label(RichText::new(e).color(warm));
                    }
                });
                send
            }
        }
    }
}

// ---------- nho HUD giua cac lan chay ----------

/// Trang thai HUD luu lai (data/state/hud.json): dang mo? o man hinh nao (diem giua cua so, pixel that)
#[derive(serde::Serialize, serde::Deserialize, Default, Clone, Copy, PartialEq, Debug)]
pub struct Saved {
    pub open: bool,
    pub x: i32,
    pub y: i32,
}

fn saved_path() -> PathBuf {
    paths::state().join("hud.json")
}

pub fn load_saved() -> Option<Saved> {
    serde_json::from_slice(&std::fs::read(saved_path()).ok()?).ok()
}

pub fn store(s: Saved) {
    let p = saved_path();
    let tmp = p.with_extension("json.tmp");
    if let Ok(b) = serde_json::to_vec(&s) {
        if std::fs::write(&tmp, b).is_ok() {
            let _ = std::fs::rename(&tmp, &p);
        }
    }
}

/// Vung man hinh (trai, tren, rong, cao; pixel that) chua diem (x, y).
/// Man hinh do da rut ra -> man hinh chinh.
pub fn monitor_at(x: i32, y: i32) -> (i32, i32, i32, i32) {
    use windows_sys::Win32::{
        Foundation::POINT,
        Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTOPRIMARY},
    };
    // SAFETY: goi Win32 voi cau truc khoi tao day du
    unsafe {
        let m = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTOPRIMARY);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(m, &mut mi) == 0 {
            return (0, 0, 1920, 1080);
        }
        let r = mi.rcMonitor;
        (r.left, r.top, r.right - r.left, r.bottom - r.top)
    }
}

/// Anh dang choi game / trinh chieu / app toan man hinh o phia truoc? (khi do KHONG duoc tu mo HUD)
/// Cua so dang duoc dung (khong phai cua DCB), 0 = khong co / la cua DCB
pub fn foreground_other() -> isize {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    // SAFETY: chi doc handle cua so dang focus
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_null() {
            return 0;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(fg, &mut pid);
        if pid == std::process::id() {
            0
        } else {
            fg as isize
        }
    }
}

/// DCB lo lay focus (vd HUD mo lai sau khi cai) -> tra focus ve cua so anh dang dung. true = da tra
pub fn give_focus_back(prev: isize) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId, IsWindow, SetForegroundWindow};
    if prev == 0 {
        return false;
    }
    // SAFETY: handle lay tu GetForegroundWindow, kiem IsWindow truoc khi dung
    unsafe {
        let fg = GetForegroundWindow();
        let mut pid = 0u32;
        GetWindowThreadProcessId(fg, &mut pid);
        if fg.is_null() || pid != std::process::id() {
            return false;
        }
        let h = prev as windows_sys::Win32::Foundation::HWND;
        IsWindow(h) != 0 && SetForegroundWindow(h) != 0
    }
}

/// Windows tat "Animation effects" (giam chuyen dong) hoac dang co game / app toan man hinh phia truoc:
/// HUD bo hieu ung lap (RGB chay, boc o) — chi con mo dan ngan. Hoi Windows toi da 1 lan / 2 giay.
pub fn reduce_motion() -> bool {
    use std::sync::atomic::{AtomicI64, AtomicBool, Ordering};
    static AT: AtomicI64 = AtomicI64::new(0);
    static VAL: AtomicBool = AtomicBool::new(false);
    if let Ok(v) = std::env::var("DCB_PREVIEW_REDUCE") {
        return v == "1";
    }
    let now = Local::now().timestamp_millis();
    if now - AT.load(Ordering::Relaxed) > 2000 {
        AT.store(now, Ordering::Relaxed);
        let mut on: i32 = 1;
        // SPI_GETCLIENTAREAANIMATION = 0x1042
        let ok = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::SystemParametersInfoW(0x1042, 0, &mut on as *mut i32 as *mut _, 0) };
        VAL.store((ok != 0 && on == 0) || fullscreen_app_active(), Ordering::Relaxed);
    }
    VAL.load(Ordering::Relaxed)
}

pub fn fullscreen_app_active() -> bool {
    use windows_sys::Win32::{
        Foundation::RECT,
        Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST},
        UI::{
            Shell::{SHQueryUserNotificationState, QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN},
            WindowsAndMessaging::{GetClassNameW, GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId, IsZoomed},
        },
    };
    // SAFETY: chi doc trang thai cua so, cau truc khoi tao day du
    unsafe {
        let mut st = 0;
        if SHQueryUserNotificationState(&mut st) == 0 && matches!(st, QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE) {
            return true;
        }
        let fg = GetForegroundWindow();
        if fg.is_null() {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(fg, &mut pid);
        if pid == std::process::id() {
            return false;
        }
        let mut cls = [0u16; 64];
        let n = GetClassNameW(fg, cls.as_mut_ptr(), cls.len() as i32).max(0) as usize;
        let cls = String::from_utf16_lossy(&cls[..n]);
        if cls == "Progman" || cls == "WorkerW" || cls == "Shell_TrayWnd" {
            return false; // man hinh nen / thanh tac vu
        }
        // cua so phong to (maximize) khong phai game: vien an 8px lam no trum kin man khong co taskbar
        // -> HUD cho mai khong mo lai (16/12, Firefox phong to o man doc)
        if IsZoomed(fg) != 0 {
            return false;
        }
        let mut wr: RECT = std::mem::zeroed();
        if GetWindowRect(fg, &mut wr) == 0 {
            return false;
        }
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 {
            return false;
        }
        let m = mi.rcMonitor;
        wr.left <= m.left && wr.top <= m.top && wr.right >= m.right && wr.bottom >= m.bottom
    }
}

/// Font HUD: Bahnschrift (co san tren Windows 10/11, kieu DIN gon), du phong Segoe UI
pub fn add_font(fonts: &mut egui::FontDefinitions) {
    let dir = std::path::Path::new("C:\\Windows\\Fonts");
    let mut fam = vec![];
    if let Ok(b) = std::fs::read(dir.join("bahnschrift.ttf")) {
        fonts.font_data.insert("bahn".into(), std::sync::Arc::new(egui::FontData::from_owned(b)));
        fam.push("bahn".to_string());
    }
    fam.extend(fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default());
    // font so (dong ho, telemetry): Segoe UI co chu so deu chieu rong, net gan Bahnschrift; thieu thi dung Bahnschrift
    let mut num = vec![];
    if let Ok(b) = std::fs::read(dir.join("segoeui.ttf")) {
        fonts.font_data.insert("segnum".into(), std::sync::Arc::new(egui::FontData::from_owned(b)));
        num.push("segnum".to_string());
    }
    num.extend(fam.iter().cloned());
    fonts.families.insert(FontFamily::Name("hud".into()), fam);
    fonts.families.insert(FontFamily::Name("hudnum".into()), num);
}

#[cfg(test)]
mod tests {
    #[test]
    fn title_no_trailing_dot() {
        assert_eq!(super::dotted("Bot A"), "B. O. T. A");
        assert_eq!(super::dotted("Tro Ly"), "T. R. O. L. Y");
    }

    #[test]
    fn saved_roundtrip_and_monitor_fallback() {
        let sv = super::Saved { open: true, x: -1200, y: 400 };
        let back: super::Saved = serde_json::from_str(&serde_json::to_string(&sv).unwrap()).unwrap();
        assert_eq!(back, sv);
        // man hinh khong ton tai -> man hinh chinh (co kich thuoc that)
        let (_, _, w, h) = super::monitor_at(-999_999, -999_999);
        assert!(w > 0 && h > 0);
        let _ = super::fullscreen_app_active(); // khong duoc loi
    }

    /// Chi de chup thu: ghi 1 tin (da ky) cua anh vao hop thu da xu ly cua AGENTBOT_HOME hien tai
    #[test]
    #[ignore]
    fn write_sample_cmd() {
        let text = std::env::var("AGENTBOT_SAMPLE_TEXT").unwrap();
        let cfg = crate::config::Config::load().unwrap();
        let k = crate::inbox::hmac_key().unwrap();
        let m = crate::inbox::InMsg::signed(&k, cfg.owner_uid.as_deref().unwrap(), "Anh", &text);
        let p = crate::paths::inbox_processed().join(format!("{}.json", m.id));
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, serde_json::to_vec(&m).unwrap()).unwrap();
    }

    #[test]
    fn photos_only_from_zalo_https() {
        let (l, u) = super::split_photo("[Ảnh] https://photo-stal-18.zdn.vn/a/b.jpg\nChú thích: Check lại giao diện");
        assert_eq!(l, "[Ảnh] Check lại giao diện");
        assert_eq!(u.as_deref(), Some("https://photo-stal-18.zdn.vn/a/b.jpg"));
        assert_eq!(super::split_photo("[Ảnh] https://evil.example/x.jpg").1, None);
        assert_eq!(super::split_photo("[Ảnh] http://photo-stal-1.zdn.vn/x.jpg").1, None);
        assert_eq!(super::split_photo("[Ảnh] https://zdn.vn.evil.com/x.jpg").1, None);
        assert_eq!(super::split_photo("chào"), ("chào".to_string(), None));
    }

    #[test]
    fn short_titles() {
        assert_eq!(super::short_title("Telegram: tự thả reaction; sửa PRIMARY"), "Telegram: tự thả reaction");
        assert_eq!(super::short_title("Sau kỳ quay Power 6/55. Dữ liệu 60 kỳ"), "Sau kỳ quay Power 6/55");
        assert_eq!(super::short_title("Giao diện HUD"), "Giao diện HUD");
    }
}

#[cfg(test)]
mod fx_tests {
    use super::*;

    #[test]
    fn pick_distinct_and_no_repeat() {
        for seed in 1..200u64 {
            let last: Vec<u8> = (0..9).map(|i| ((seed as u8).wrapping_add(i * 3)) % FX_N).collect();
            let v = fx_pick(&last, seed * 7919);
            assert_eq!(v.len(), 9);
            let mut u = v.clone();
            u.sort();
            u.dedup();
            assert_eq!(u.len(), 9, "trung hieu ung trong cung lan: {v:?}");
            for (a, b) in v.iter().zip(&last) {
                assert_ne!(a, b, "lap hieu ung vua dung");
                assert!(*a < FX_N);
            }
        }
        // 1 o: khong lap kieu cu
        for seed in 1..100u64 {
            assert_ne!(fx_pick(&[5], seed)[0], 5);
        }
    }

    #[test]
    fn alpha_ends_full() {
        for k in 0..FX_N {
            assert!((fx_alpha(k, 1.0) - 1.0).abs() < 1e-4);
            assert!(fx_alpha(k, 0.0) <= 0.36);
        }
    }
}
