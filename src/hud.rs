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

mod sysinfo;
#[allow(unused_imports)]
pub use sysinfo::*;
mod draw;
#[allow(unused_imports)]
pub use draw::*;
mod view;
#[allow(unused_imports)]
pub use view::*;
mod view2;
#[allow(unused_imports)]
pub use view2::*;
mod persist;
#[allow(unused_imports)]
pub use persist::*;
mod events;
#[allow(unused_imports)]
pub use events::*;
mod eye;
mod eye3d;
mod fx2d;
mod guide;
pub mod inkcheck;
mod overlay;
pub use overlay::{set_hidden as set_eye_overlay_hidden, EyeOverlay};
pub mod oculus;
#[allow(unused_imports)]
pub use eye::*;
mod telemetry;
mod sysmon;
mod sound;
mod controls;
pub use sysmon::SysMon;
#[allow(unused_imports)]
pub use telemetry::*;

const CY: (u8, u8, u8) = (92, 200, 236);
const WARM: (u8, u8, u8) = (255, 168, 64);
const RED: (u8, u8, u8) = (255, 90, 90);
/// Mau HUD theo trang thai (anh dan 14/12/2026): xanh = ranh, do = dang lam viec,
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
    let fam = if NUM_FONT.with(|n| n.get()) {
        "hudnum"
    } else if TITLE_FONT.with(|n| n.get()) {
        "hudtitle"
    } else {
        "hud"
    };
    FontId::new(size, FontFamily::Name(fam.into()))
}

thread_local! {
    /// Dang ve SO (dong ho, telemetry): dung font chu so deu chieu rong (anh chon 16/12/2026)
    static NUM_FONT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Dang ve TIEU DE bang: DCB Oxa VN SemiBold (nhu ITACHI: tieu de SemiBold, nhan / so Medium)
    static TITLE_FONT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Ve (va do) chu bang font tieu de
fn with_title<R>(f: impl FnOnce() -> R) -> R {
    TITLE_FONT.with(|n| n.set(true));
    let r = f();
    TITLE_FONT.with(|n| n.set(false));
    r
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
    /// T126: Antigravity dang la Primary
    pub primary_anti: bool,
    pub brain_ok: bool,
    pub agents: usize,
    pub voice: bool,
    pub owner: String,
    pub tagline: String,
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
    /// kieu mat luc nghi sau: sharingan / goc / tat (cau hinh hud_eye_style)
    pub eye_style: String,
    /// lenh gan day cua anh (da xac thuc), moi nhat truoc
    pub cmds: Vec<Cmd>,
    pub cpu: f32,
    pub ram: f32,
    pub disk_d: f32,
    pub disk_z: Option<f32>,
    /// T143: ten o thu 2 (NAS / o chua brain / USB sao luu khi brain da nam tren o D)
    pub disk2_name: String,
    pub host: String,
    /// may chay duoc bao lau (giay)
    pub up_secs: u64,
    /// mang (byte/giay)
    pub net_down: f32,
    pub net_up: f32,
    pub procs: usize,
    /// T137: tai tung nhan, GPU, o dia (bang TRANG THAI MAY / NHAN XU LY / O DIA)
    pub sys: SysMon,
    /// "HÀ NỘI 24°C · CÓ MÂY · ẨM 78%" (rong = chua lay duoc)
    pub weather: String,
    /// lich su 60 giay: CPU, bo nho (0..1), mang xuong, mang len (byte/giay)
    pub hist: [Vec<f32>; 4],
    /// dung luong trong / tong (byte): o D, NAS
    pub space: [Option<(u64, u64)>; 2],
    /// thanh pho trong config (rong = chua chon)
    pub weather_city: String,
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
    /// cham canh bao canh ten trang trong o TRANG (cung thu tu `pages`)
    pub page_warn: Vec<bool>,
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
    // ---- hoat canh (anh dan 14/12/2026: "tuong lai" kieu phim vien tuong) ----
    /// gon song tai diem bam: (vi tri, thoi diem)
    ripples: Vec<(Pos2, f64)>,
    /// t112: mua code nen khi dev dang sua DCB (anh 19/12)
    rain: crate::devrain::Rain,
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
    // ---- so lieu song (anh dan 14/12/2026) ----
    tel_at: Option<Instant>,
    net_prev: Option<(Instant, u64, u64)>,
    /// gia tri thanh bar dang hien (chay dan toi so that)
    shown: [f32; 4],
    weather: std::sync::Arc<std::sync::Mutex<(Option<Instant>, String, String)>>,
    /// canh bao hologram: (chu, het luc)
    alert: Option<(String, f64)>,
    sec_seen: Option<std::time::SystemTime>,
    /// thong bao noi "co tra loi moi" (anh yeu cau 17/12/2026): (gio, chu, lenh giong, het luc)
    reply_note: Option<(String, String, bool, f64)>,
    reply_seen: Option<std::time::SystemTime>,
    /// tam vong giua (canh bao hologram hien o day)
    ring_c: Option<Pos2>,
    /// ban kinh vong o khung hinh nay (None = vong khong ve, vd dang mo trang) - nut noi o tam vong
    ring_r: Option<f32>,
    mail: std::sync::Arc<std::sync::Mutex<(Option<Instant>, MailInfo)>>,
    /// tieng tick khi bam (anh chon 14/12/2026); tat = co file state/hud-sound.off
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
    /// tu an khung (anh dan 14/12/2026): tien do hien (giay hoat canh, 0 = an het)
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
    /// lan cuoi thay bot dang phat tieng (giay egui) — nut DUNG NOI giu them 1,5 giay cho khoi nhap nhay giua cac doan
    spoke_at: f64,
    /// lan cuoi anh bam -/+ am luong (hien "GIONG x%" 2 giay)
    vol_at: f64,
    /// luong su kien luc idle (anh 19/12 12:37)
    feed: Feed,
    /// T137: huong nhin cua mat (-1..1), van toc lo xo, dich (theo chuot)
    eye: Vec2,
    eye_v: Vec2,
    eye_tgt: Vec2,
    oc: oculus::Oculus,
    oc_t: f64,
    busy_since: f64,
    eye_flood: f32,
    /// T137 mo buong lai: thoi diem mat bat dau bay tu goc vao giua (-1 = cho khung hinh dau, MIN = khong bay)
    fly_t0: f64,
    /// phu de giong noi: cau bot dang noi + luc bat dau go chu
    sub_txt: String,
    /// T137V2 dong buong lai: thoi diem bat dau (MIN = khong dong)
    close_t0: f64,
    /// T137V2 con tro dan: o dang chi, luc bat dau bay, diem xuat phat, vi tri hien tai
    guide_key: String,
    guide_t0: f64,
    guide_from: Pos2,
    guide_pos: Pos2,
    /// T137V3 vung khong ve mua chu (lay tu khung hinh truoc) + vung them cua khung hinh nay
    rain_avoid: Vec<Rect>,
    rain_extra: Vec<Rect>,
    rain_hole: Option<(Pos2, f32)>,
    sub_t0: f64,
    eye_gold: bool,
    fps_n: u32,
    fps_t0: f64,
    /// T137V5: cai dat bang DIEU KHIEN (luu data/state/hud-controls.json)
    ctl: controls::Ctl,
    /// T137V5: anh bat SHARINGAN tu thanh nut duoi (giu den khi tat)
    deep_hold: bool,
    /// T137V6 xem truoc doan ra: da dat san trang thai FOCUS roi goi relax()
    pv_relaxed: bool,
    /// T137V5: dang xem thu trang thai (loai, luc bat dau)
    demo: Option<(u8, f64)>,
}

/// Noi dung mo trong khu lam viec cua HUD. Chu ve (App) ve noi dung vao `HudOut::work`.
/// Sau nay them camera: `HudPanel::Camera(id)` + 1 o "CAMERA" trong danh sach o; khung, nut dong,
/// Esc, bo cuc doc/ngang da dung chung san.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HudPanel {
    /// trang so i trong danh sach `pages` cua ham ve
    Page(usize),
    /// T137V5: bang DIEU KHIEN (xem thu trang thai, nghe thu, chuyen dong, am luong, hien / an bang)
    Controls,
    /// khung "Viec dang mo" mo rong (doc du ten + ghi chu)
    Tasks,
    /// khung "Lenh gan day" mo rong
    Cmds,
    /// khung Gmail mo rong (thu chua doc / nut ket noi)
    Mail,
    /// o ra lenh: anh go lenh ngay tren HUD (kenh "hud"), tra loi hien tai cho
    Console,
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
        Self { page_warn: Vec::new(), data: HudData::default(), at: None, cpu_prev: None, pics: Default::default(), pic_tx, pic_rx, zoom: None, open: None, tint: [CY.0 as f32, CY.1 as f32, CY.2 as f32], sys: None, input: String::new(), send_err: None, focus_input: false, ripples: vec![], origin_next: None, anim_from: None, anim_t0: 0.0, prev_open: None, last_work: None, closing: None, leave_at: None, tel_at: None, net_prev: None, shown: [0.0; 4], weather: Default::default(), alert: None, sec_seen: None, reply_note: None, reply_seen: None, ring_c: None, ring_r: None, mail: { mail_cleanup(); Default::default() }, sound_on: !paths::state().join("hud-sound.off").exists(), task_fx: HashMap::new(), cal_ym: { let t = Local::now(); (t.year(), t.month()) }, cal_sel: None, cal_big_r: None, cal_touch: f64::MIN, cal_k: 0.0, cal_t: 0.0, rgb_on: true, ring_hide: None, task_cool: None, confirm: None, rv: 0.0, rv_seen: f64::MIN, rv_showing: false, rv_zero_at: f64::MIN, fx_quick: false, fx_kind: [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10], fx_seed: 1, confirm_t0: -1.0, b_last: 15.9, mic_down: false, spoke_at: f64::MIN, vol_at: f64::MIN, feed: Feed::default(), rain: Default::default(), eye: Vec2::ZERO, eye_v: Vec2::ZERO, eye_tgt: Vec2::ZERO, oc: oculus::Oculus::default(), oc_t: -1.0, busy_since: -1.0, eye_flood: 0.0, eye_gold: false, fps_n: 0, fps_t0: -1.0, fly_t0: f64::MIN, sub_txt: String::new(), sub_t0: 0.0, close_t0: f64::MIN, guide_key: String::new(), guide_t0: 0.0, guide_from: Pos2::ZERO, guide_pos: Pos2::ZERO, rain_avoid: Vec::new(), rain_extra: Vec::new(), rain_hole: None, ctl: controls::Ctl::load(), deep_hold: false, pv_relaxed: false, demo: None }
    }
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
            104 => HudPanel::Controls,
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
    /// Lich FULL luc HUD an (anh 15/12: "khi hien hud ra thi phan lich chi can display o day
    /// [khoi ngay thang dau HUD] thoi, con luc an di thi display full"). Hien dan khi cac bang da thu ve; bam duoc
    /// (doi thang, chon ngay) ma HUD khong hien lai — nhan bam o cuoi khung hinh (tren cac bang an).
    /// Sua 15/12: chi 1 khoi lich — o man ngang lich mo ra NGAY DUOI khoi ngay thang goc
    /// tren-trai (nhu khoi do keo dai xuong), HUD hien lai thi thu ve. Mo/thu bang truot xuong ~300 ms, khong mo dan.
    fn cal_big(&mut self, p: &egui::Painter, area: Rect, ty: Ty, portrait: bool) -> Option<(Rect, Ty, f32)> {
        use chrono::Datelike;
        let now = p.ctx().input(|i| i.time);
        self.cal_t = now;
        // lich mo / khep CUNG NHIP voi cac khung (cung tien do rv, cung duong cong): HUD hien -> lich khep, HUD an -> lich mo
        let km = std::env::var("DCB_PREVIEW_CALK").ok().and_then(|v| v.parse::<f32>().ok()).map(|v| 1.0 - v).unwrap_or_else(|| self.rv_k(0));
        self.cal_k = 1.0 - km;
        // T137V2: dang dong buong lai -> khong mo lich / luong su kien / bang may (chi khung tan + mat thu ve)
        if self.close_t0 != f64::MIN || (crate::gui::preview() && std::env::var("DCB_PREVIEW_CLOSE").is_ok()) {
            self.cal_k = 0.0;
        }
        let hk = self.cal_k;
        self.cal_big_r = None;
        if hk <= 0.0 || area.width() < ty.b * 10.0 {
            return None;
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
        // truot NGANG (anh 15/12/2026): HUD hien -> lich truot sang phai va mo dan, cot trai tu mep trai vao nhu day lich di;
        // HUD an -> lich tu ben phai truot ve dung cho, hien dan. Cung tien do / duong cong voi cac khung, khong co gian doc.
        let e = ease(km);
        let rr = r.translate(Vec2::new(e * r.width() * 0.6, 0.0));
        let mut q = p.clone();
        q.multiply_opacity(1.0 - e);
        draw_schedule(&q, None, rr, big, &self.data, self.cal_ym, self.cal_sel, rows);
        if hk >= 0.99 {
            self.cal_big_r = Some((r, big, rows));
        }
        Some((r, big, hk))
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
        d.primary_anti = cfg.primary == "antigravity";
        (d.primary, d.primary_state) = if d.primary_anti { ("ANTIGRAVITY".into(), 1) } else { match ps {
            state::Primary::Armed => ("CHỜ LỆNH".into(), 1),
            state::Primary::Busy => ("ĐANG XỬ LÝ".into(), 2),
            state::Primary::Asleep => ("ĐANG NGỦ".into(), 0),
        } };
        d.agents = st.agents.iter().filter(|a| a.ready && cfg.allowed_agents.contains(&a.id)).count();
        d.voice = !cfg.voice_engine.trim().is_empty();
        d.owner = cfg.owner_name.clone().unwrap_or_else(|| "anh".into());
        d.tagline = cfg.hud_tagline.trim().to_string();
        d.bot = bot.to_string();
        // mau theo trang thai: vang viec he thong > do dang lam (Primary dang xu ly / tin anh chua xong) > xanh
        let now_ms = Local::now().timestamp_millis();
        let pending = d.cmds.iter().any(|c| c.status == 0 || (c.status == 1 && now_ms - c.ts < 15 * 60 * 1000));
        d.mood = if self.sys.is_some() { 2 } else if ps == state::Primary::Busy || pending { 1 } else { 0 };
        d.mood_text = self.sys.clone().unwrap_or_default();
        self.rgb_on = cfg.hud_rgb;
        d.eye_style = if crate::gui::preview() { std::env::var("DCB_PREVIEW_EYE_STYLE").unwrap_or_else(|_| cfg.hud_eye_style.clone()) } else { cfg.hud_eye_style.clone() };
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
            d.sys.tick();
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
            for (k, v) in [d.cpu, d.ram, d.net_down, d.net_up].into_iter().enumerate() {
                d.hist[k].push(v);
                if d.hist[k].len() > 60 {
                    d.hist[k].remove(0);
                }
            }
        }
        if !slow {
            return;
        }
        self.at = Some(Instant::now());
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
            let mut w = self.weather.lock().unwrap_or_else(|e| e.into_inner());
            let key = weather_key(&cfg.weather_city, cfg.weather_lat, cfg.weather_lon, &cfg.weather_units);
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
            let mut m = self.mail.lock().unwrap_or_else(|e| e.into_inner());
            if MAIL_REQ.swap(false, std::sync::atomic::Ordering::SeqCst) {
                m.0 = Some(Instant::now());
                fetch_mail(self.mail.clone());
            }
            self.data.mail = m.1.clone();
        }
        // Gmail trong khung web (anh 14/12): thay cho plugin Antigravity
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
        // tra loi moi cho lenh tren HUD (daemon ghi state/hud-reply.json): thong bao noi + am bao
        let rf = crate::inbox::hud_reply_flag();
        if let Ok(mt) = std::fs::metadata(&rf).and_then(|m| m.modified()) {
            if self.reply_seen != Some(mt) {
                let first = self.reply_seen.is_none();
                self.reply_seen = Some(mt);
                if !first && mt.elapsed().is_ok_and(|e| e.as_secs() < 30) {
                    if let Ok(v) = std::fs::read_to_string(&rf).map(|t| serde_json::from_str::<serde_json::Value>(&t).unwrap_or_default()) {
                        let text = v["text"].as_str().unwrap_or("").to_string();
                        if !text.trim().is_empty() {
                            self.reply_note = Some((v["at"].as_str().unwrap_or("").to_string(), text, v["voice"].as_bool().unwrap_or(false), 0.0));
                            if self.sound_on {
                                play_tick();
                            }
                        }
                    }
                }
            }
        }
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
        // T143: brain da ve o D -> o thu 2 la USB sao luu (khong lap lai o D)
        let bdrive = cfg.brain_dir.components().next().map(|c| c.as_os_str().to_string_lossy().to_uppercase()).unwrap_or_else(|| "Z:".into());
        let (zroot, zname) = if bdrive == "D:" {
            (crate::backup::usb_backup_root_cached(), "USB".to_string())
        } else {
            let remote = bdrive.starts_with("\\\\") || crate::backup::is_network_root(&format!("{bdrive}\\"));
            (Some(format!("{bdrive}\\")), if remote { "NAS".to_string() } else { format!("Ổ {}", bdrive.trim_end_matches(':')) })
        };
        d.disk_z = zroot.as_deref().and_then(disk_used);
        d.disk2_name = zname;
        // --preview: ten may gia (anh chup README khong lo ten may that)
        d.host = if crate::gui::preview() { std::env::var("DCB_PREVIEW_HOST").unwrap_or_else(|_| "MAY-TINH".into()) } else { std::env::var("COMPUTERNAME").unwrap_or_default() };
        d.space = [disk_space("D:\\"), zroot.as_deref().and_then(disk_space)];
        let snap = self.data.clone();
        self.feed.scan(cfg, &snap, &self.sys);
    }
}

fn disk_space(root: &str) -> Option<(u64, u64)> {
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let w: Vec<u16> = root.encode_utf16().chain([0]).collect();
    let (mut free, mut total, mut tfree) = (0u64, 0u64, 0u64);
    // SAFETY: chuoi UTF-16 ket thuc 0, con tro toi bien cuc bo
    if unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut free, &mut total, &mut tfree) } == 0 || total == 0 {
        return None;
    }
    Some((tfree, total))
}

// ---------- ve ----------

// ---------- nho HUD giua cac lan chay ----------

// ---------- LUONG SU KIEN luc idle (anh 19/12 12:37) ----------
// O cua ben phai, doi xung khung LICH, chu kieu hacker go tung ky tu. CHI dong that: tin anh nhan / bot gui,
// su kien DCB (Zalo, Primary, NAS, sao luu...), bao ve group. Khong hien noi dung tin (chi ten + loai).

// ---------- TELEMETRY moi: o so lon + sparkline 60 giay + vong gauge (anh 19/12 12:37) ----------

