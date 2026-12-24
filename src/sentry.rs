//! t062 — Canh phong bang webcam (anh yeu cau 15/12/2026).
//! Chi chay khi anh bat. 15 giay dau khong tinh (anh roi phong). Co chuyen dong (lien 2 lan do) ->
//! chup 3 anh cach 1 giay + clip 10 giay; gui NGAY anh dau ve Zalo (+ Telegram neu co), luu data\sentry\<ngay>\
//! va chep ngay len NAS (<NAS>\sentry). Cho 60 giay giua 2 lan bao. Coi tren loa: chi khi anh bat (--siren).
//! Tat: chi lenh cua anh (Primary, --because) hoac nut HUD; tat tu HUD van bao anh.
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub const WARMUP_S: u64 = 15;
pub const COOLDOWN_S: u64 = 60;
pub const CLIP_S: u64 = 10;
/// ti le diem anh thay doi (tren anh thu nho) de tinh la co chuyen dong
pub const THRESH: f32 = 0.03;
const SMALL_W: usize = 160;
const SMALL_H: usize = 90;

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
pub struct Alert {
    pub at: String,
    pub dir: String,
    pub still: String,
}

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
pub struct Sentry {
    pub on: bool,
    pub since_ms: i64,
    pub by: String,
    pub because: String,
    pub siren: bool,
    pub alerts: Vec<Alert>,
    /// webcam dang dung / loi gan nhat
    pub cam: String,
    pub err: String,
}

static RUNNING: AtomicBool = AtomicBool::new(false);

/// Kiem tra tren nha thu (DCB chay --dry-run + DCB_SENTRY_TEST=1): khong gui Telegram, cho doi nguong
fn test_mode() -> bool {
    std::env::var("DCB_SENTRY_TEST").is_ok()
}
fn thresh() -> f32 {
    if test_mode() {
        if let Some(t) = std::env::var("DCB_SENTRY_THRESH").ok().and_then(|v| v.parse().ok()) {
            return t;
        }
    }
    THRESH
}

fn file() -> PathBuf {
    crate::paths::state().join("sentry.json")
}

// ---------------- cua so xem webcam (DCB.exe --view sentry) ----------------
// anh 15/12/2026: xem webcam dang chia vao dau, khoanh vung nao.
// Cua so ghi "nhip" moi giay; DCB thay nhip con moi thi mo webcam (ke ca khi canh phong dang tat: chi xem,
// khong bao dong), ghi khung hinh nho + o chuyen dong cho cua so doc. Dong cua so -> het nhip -> dong webcam.

pub fn view_beat_file() -> PathBuf {
    crate::paths::state().join("sentry-view.beat")
}
pub fn live_jpg() -> PathBuf {
    crate::paths::state().join("sentry-live.jpg")
}
pub fn live_json() -> PathBuf {
    crate::paths::state().join("sentry-live.json")
}
// anh 15/12/2026: anh ve vung can tap trung tren cua so canh phong.
// Vung = cac hinh chu nhat theo ti le khung (0..1). Co vung thi chi chuyen dong trong vung moi tinh,
// nguong tinh tren dien tich vung. Chua ve vung = canh ca khung nhu cu.
pub fn zones_file() -> PathBuf {
    crate::paths::state().join("sentry-zones.json")
}
pub fn load_zones() -> Vec<[f32; 4]> {
    std::fs::read_to_string(zones_file()).ok().and_then(|s| serde_json::from_str::<Vec<[f32; 4]>>(&s).ok()).unwrap_or_default().into_iter().filter_map(norm_zone).collect()
}
pub fn save_zones(z: &[[f32; 4]]) -> anyhow::Result<()> {
    let z: Vec<[f32; 4]> = z.iter().copied().filter_map(norm_zone).collect();
    crate::paths::write_atomic(&zones_file(), serde_json::to_string(&z)?.as_bytes())?;
    crate::paths::log_line("agentbot.log", &format!("Canh phòng: lưu {} vùng canh", z.len()));
    Ok(())
}
/// sap lai goc, ep vao 0..1, bo vung qua nho (< 1% moi chieu)
fn norm_zone(z: [f32; 4]) -> Option<[f32; 4]> {
    let c = |v: f32| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
    let (x0, x1) = (c(z[0]).min(c(z[2])), c(z[0]).max(c(z[2])));
    let (y0, y1) = (c(z[1]).min(c(z[3])), c(z[1]).max(c(z[3])));
    (x1 - x0 >= 0.01 && y1 - y0 >= 0.01).then_some([x0, y0, x1, y1])
}
/// Mat na vung tren anh xam nho (1 = trong vung). None = khong co vung (canh ca khung).
pub fn zone_mask(z: &[[f32; 4]]) -> Option<Vec<u8>> {
    if z.is_empty() {
        return None;
    }
    let mut m = vec![0u8; SMALL_W * SMALL_H];
    for r in z {
        let (x0, x1) = ((r[0] * SMALL_W as f32).floor() as usize, ((r[2] * SMALL_W as f32).ceil() as usize).min(SMALL_W));
        let (y0, y1) = ((r[1] * SMALL_H as f32).floor() as usize, ((r[3] * SMALL_H as f32).ceil() as usize).min(SMALL_H));
        for y in y0..y1 {
            for x in x0..x1 {
                m[y * SMALL_W + x] = 1;
            }
        }
    }
    m.contains(&1).then_some(m)
}
/// Luoi o chuyen dong ve tren cua so (16 x 9 o, moi o 10x10 diem cua anh xam 160x90)
pub const CELL_W: usize = 16;
pub const CELL_H: usize = 9;
/// Co cua so xem dang mo (nhip trong 4 giay)
pub fn viewer_on() -> bool {
    std::fs::metadata(view_beat_file()).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|e| e < Duration::from_secs(4))
}
/// Khung live: thu nho <= 640 ngang, JPEG ~70 (vai chuc KB), ghi kieu thay file (cua so khong doc phai file do dang)
/// Khung xem truc tiep: thu nho tren luong webcam (nhanh), nen JPEG + ghi file o luong rieng (anh 15/12,
//: "video giat" -> ~30 hinh/giay, do chuyen dong van chay cham phia sau, khong lam cham hinh).
struct LiveJob {
    rgb: Vec<u8>,
    w: usize,
    h: usize,
    mask: Vec<u8>,
    frac: f32,
    on: bool,
    warm: bool,
    cam: String,
    zones: usize,
}

fn live_tx() -> &'static std::sync::mpsc::SyncSender<LiveJob> {
    static TX: std::sync::OnceLock<std::sync::mpsc::SyncSender<LiveJob>> = std::sync::OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::sync_channel::<LiveJob>(1);
        std::thread::spawn(move || {
            while let Ok(j) = rx.recv() {
                write_live(&j);
            }
        });
        tx
    })
}

fn publish_live(f: &crate::camera::Frame, mask: &[u8], frac: f32, on: bool, warm: bool, cam: &str, zones: usize) {
    let (w, h) = (f.w as usize, f.h as usize);
    if w == 0 || h == 0 || f.bgra.len() < w * h * 4 {
        return;
    }
    let sc = (640.0 / w as f32).min(1.0);
    let (ow, oh) = (((w as f32 * sc) as usize).max(1), ((h as f32 * sc) as usize).max(1));
    let mut rgb = Vec::with_capacity(ow * oh * 3);
    for y in 0..oh {
        let sy = (y * h / oh).min(h - 1);
        for x in 0..ow {
            let i = (sy * w + (x * w / ow).min(w - 1)) * 4;
            rgb.extend_from_slice(&[f.bgra[i + 2], f.bgra[i + 1], f.bgra[i]]);
        }
    }
    // luong ghi dang ban thi bo khung nay (khong bao gio de webcam phai cho)
    let _ = live_tx().try_send(LiveJob { rgb, w: ow, h: oh, mask: mask.to_vec(), frac, on, warm, cam: cam.to_string(), zones });
}

fn write_live(j: &LiveJob) {
    let (rgb, ow, oh, mask) = (&j.rgb, j.w, j.h, &j.mask);
    let (frac, on, warm, cam, zones) = (j.frac, j.on, j.warm, j.cam.as_str(), j.zones);
    let mut buf = Vec::new();
    if image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 80).encode(rgb, ow as u32, oh as u32, image::ExtendedColorType::Rgb8).is_err() {
        return;
    }
    let _ = crate::paths::write_atomic(&live_jpg(), &buf);
    let cells: String = (0..CELL_W * CELL_H)
        .map(|k| {
            let (cx, cy) = (k % CELL_W, k / CELL_W);
            let (bw, bh) = (SMALL_W / CELL_W, SMALL_H / CELL_H);
            let mut n = 0;
            for y in cy * bh..(cy + 1) * bh {
                for x in cx * bw..(cx + 1) * bw {
                    n += mask.get(y * SMALL_W + x).copied().unwrap_or(0) as usize;
                }
            }
            if n * 100 >= bw * bh * 12 { '1' } else { '0' }
        })
        .collect();
    let j = serde_json::json!({
        "ts": chrono::Local::now().timestamp_millis(), "w": ow, "h": oh, "frac": frac, "thr": thresh(),
        "on": on, "warm": warm, "cells": cells, "cam": cam, "zones": zones,
    });
    let _ = crate::paths::write_atomic(&live_json(), j.to_string().as_bytes());
}
pub fn load() -> Sentry {
    std::fs::read_to_string(file()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}
pub fn is_on() -> bool {
    !is_off()
}
/// Chi coi la DA TAT khi doc duoc file va on=false (hoac khong co file). Doc loi giua luc file dang ghi -> van canh tiep.
pub(crate) fn is_off() -> bool {
    for _ in 0..3 {
        match std::fs::read_to_string(file()) {
            Ok(t) => if let Ok(s) = serde_json::from_str::<Sentry>(&t) { return !s.on },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return true,
            Err(_) => {}
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}
fn save(s: &Sentry) {
    let _ = crate::paths::write_atomic(&file(), serde_json::to_string_pretty(s).unwrap_or_default().as_bytes());
}
/// Doc-sua-ghi co khoa (luong camera, lenh Primary, nut HUD cung chay trong DCB): khong ghi de lenh tat cua anh
static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
fn update<R>(f: impl FnOnce(&mut Sentry) -> R) -> R {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = load();
    let r = f(&mut s);
    save(&s);
    r
}
fn hm(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms).map(|t| t.with_timezone(&chrono::Local).format("%H:%M").to_string()).unwrap_or_default()
}

pub fn local_dir() -> PathBuf {
    crate::paths::data().join("sentry")
}
/// Thu muc tren NAS (canh thu muc brain)
pub fn nas_dir() -> Option<PathBuf> {
    let c = crate::config::Config::load().ok()?;
    Some(c.brain_dir.parent()?.join("sentry"))
}

pub fn turn_on(siren: bool, by: &str, because: &str) -> Result<Sentry> {
    let s = update(|s| {
        if !s.on {
            *s = Sentry { on: true, since_ms: chrono::Local::now().timestamp_millis(), by: by.into(), because: because.into(), ..Default::default() };
        }
        s.siren = siren;
        s.clone()
    });
    crate::paths::log_line("security.log", &format!("Canh phòng: BẬT bởi {by}{}", if siren { " (có còi)" } else { "" }));
    Ok(s)
}

/// Tat. Tra ve bao cao (None = dang tat san)
pub fn turn_off(by: &str) -> Option<String> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = load();
    if !s.on {
        return None;
    }
    s.on = false;
    save(&s);
    drop(_g);
    crate::paths::log_line("security.log", &format!("Canh phòng: TẮT bởi {by}"));
    Some(format!(
        "Đã tắt canh phòng lúc {} (canh từ {}). {}",
        chrono::Local::now().format("%H:%M"),
        hm(s.since_ms),
        if s.alerts.is_empty() { "Không có chuyển động nào.".to_string() } else { format!("Có {} lần báo động: {}.", s.alerts.len(), s.alerts.iter().map(|a| a.at.as_str()).collect::<Vec<_>>().join(", ")) }
    ))
}

pub fn status_text() -> String {
    let s = load();
    if !s.on {
        return "Canh phòng: TẮT.\n".into();
    }
    let mut t = format!("Canh phòng: ĐANG CANH từ {} ({}{}), {} lần báo động.", hm(s.since_ms), if s.cam.is_empty() { "webcam" } else { &s.cam }, if s.siren { ", có còi" } else { "" }, s.alerts.len());
    if let Some(a) = s.alerts.last() {
        t += &format!(" Lần gần nhất {}: {}", a.at, a.still);
    }
    if !s.err.is_empty() {
        t += &format!(" ⚠ {}", s.err);
    }
    t + "\n"
}

/// HUD: (canh tu hh:mm, so lan bao, anh gan nhat)
pub fn badge() -> Option<(String, usize, Option<String>)> {
    let s = load();
    s.on.then(|| (hm(s.since_ms), s.alerts.len(), s.alerts.last().map(|a| a.still.clone())))
}

/// Lenh Primary / CLI (qua zrpc)
pub fn rpc(op: &str, arg: &str) -> Result<String> {
    let a: serde_json::Value = serde_json::from_str(arg).unwrap_or_default();
    let because = a["because"].as_str().unwrap_or("").trim().to_string();
    match op {
        "sentry-on" => {
            if !crate::daemon::valid_owner_order(&because) {
                bail!("cần --because <id tin lệnh của anh> hợp lệ");
            }
            let s = turn_on(a["siren"].as_bool() == Some(true), "Primary", &because)?;
            let cams = crate::camera::list().unwrap_or_default();
            Ok(format!(
                "Đã bật canh phòng lúc {}. {} giây nữa bắt đầu canh (anh rời phòng). Webcam: {}. Có chuyển động: gửi ngay ảnh về Zalo{}, lưu clip 10 giây, chép lên NAS. Còi: {}.\n",
                hm(s.since_ms),
                WARMUP_S,
                if cams.is_empty() { "⚠ chưa thấy webcam nào".to_string() } else { cams.join(", ") },
                if crate::config::Config::load().ok().and_then(|c| c.telegram_owner_id).is_some() { " và Telegram" } else { "" },
                if s.siren { "BẬT" } else { "tắt" }
            ))
        }
        "sentry-off" => {
            if !crate::daemon::valid_owner_order(&because) {
                bail!("cần --because <id tin lệnh của anh> hợp lệ");
            }
            Ok(turn_off("anh (qua Primary)").map(|r| r + "\n").unwrap_or_else(|| "Canh phòng đang tắt sẵn.\n".into()))
        }
        "sentry-status" => Ok(status_text()),
        _ => bail!("lệnh canh phòng lạ"),
    }
}

// ---------------- phat hien chuyen dong ----------------

/// Thu nho anh BGRA ve 160x90 xam (trung binh tung o -> bot nhieu)
pub fn small_gray(bgra: &[u8], w: usize, h: usize) -> Vec<u8> {
    let mut out = vec![0u8; SMALL_W * SMALL_H];
    if w == 0 || h == 0 || bgra.len() < w * h * 4 {
        return out;
    }
    for sy in 0..SMALL_H {
        let (y0, y1) = (sy * h / SMALL_H, ((sy + 1) * h / SMALL_H).max(sy * h / SMALL_H + 1));
        for sx in 0..SMALL_W {
            let (x0, x1) = (sx * w / SMALL_W, ((sx + 1) * w / SMALL_W).max(sx * w / SMALL_W + 1));
            let (mut sum, mut n) = (0u32, 0u32);
            // lay mau thua (moi 2 diem) cho nhanh
            for y in (y0..y1).step_by(2) {
                for x in (x0..x1).step_by(2) {
                    let i = (y * w + x) * 4;
                    sum += (bgra[i] as u32 * 29 + bgra[i + 1] as u32 * 150 + bgra[i + 2] as u32 * 77) >> 8;
                    n += 1;
                }
            }
            out[sy * SMALL_W + sx] = (sum / n.max(1)) as u8;
        }
    }
    out
}

pub struct Motion {
    bg: Vec<f32>,
    /// diem thay doi o lan step gan nhat (1 = doi) - ve o chuyen dong tren cua so xem
    pub mask: Vec<u8>,
}

impl Default for Motion {
    fn default() -> Self {
        Self::new()
    }
}

impl Motion {
    pub fn new() -> Self {
        Motion { bg: vec![], mask: vec![] }
    }
    /// Ti le diem thay doi so voi nen (da bo lech sang toi chung cua ca khung: den / tu chinh sang cua camera)
    pub fn step(&mut self, g: &[u8]) -> f32 {
        self.step_in(g, None)
    }
    /// Nhu `step`, nhung neu co mat na vung thi ti le tinh tren so diem trong vung
    pub fn step_in(&mut self, g: &[u8], zone: Option<&[u8]>) -> f32 {
        if self.bg.len() != g.len() {
            self.bg = g.iter().map(|&v| v as f32).collect();
            return 0.0;
        }
        let n = g.len() as f32;
        let mc = g.iter().map(|&v| v as f32).sum::<f32>() / n;
        let mb = self.bg.iter().sum::<f32>() / n;
        let off = mc - mb;
        self.mask = g.iter().zip(&self.bg).map(|(&v, &b)| ((v as f32 - off - b).abs() > 25.0) as u8).collect();
        let (changed, total) = match zone.filter(|z| z.len() == self.mask.len()) {
            Some(z) => (self.mask.iter().zip(z).filter(|(&m, &k)| m == 1 && k == 1).count(), z.iter().filter(|&&k| k == 1).count().max(1)),
            None => (self.mask.iter().filter(|&&m| m == 1).count(), g.len()),
        };
        for (b, &v) in self.bg.iter_mut().zip(g) {
            *b += 0.05 * (v as f32 - *b);
        }
        changed as f32 / total as f32
    }
}

// ---------------- chay canh ----------------

fn notify(text: &str) {
    crate::busy::notify_owner(text);
}

fn send_image(path: &Path, caption: &str, rt: &tokio::runtime::Handle) {
    let m = crate::inbox::OutMsg::new("", "image", caption, vec![path.to_string_lossy().into_owned()]);
    let _ = m.write();
    // Telegram du phong: gui thang (khong cho Zalo)
    if test_mode() {
        return;
    }
    if let (Some(tok), Some(chat)) = (crate::telegram::token(), crate::config::Config::load().ok().and_then(|c| c.telegram_owner_id)) {
        let (p, c) = (path.to_path_buf(), caption.to_string());
        rt.spawn(async move {
            if let Err(e) = crate::telegram::send_document(&tok, chat, &p, &c).await {
                crate::paths::log_line("agentbot.log", &format!("Canh phòng: gửi Telegram lỗi: {e}"));
            }
        });
    }
}

static RT: std::sync::OnceLock<tokio::runtime::Handle> = std::sync::OnceLock::new();

fn send_file(path: &Path, caption: &str) {
    let m = crate::inbox::OutMsg::new("", "file", caption, vec![path.to_string_lossy().into_owned()]);
    let _ = m.write();
}

/// Chep len NAS (luong rieng, khong chan camera)
fn to_nas(src: &Path) {
    let Some(nas) = nas_dir() else { return };
    let Ok(rel) = src.strip_prefix(local_dir()) else { return };
    let dst = nas.join(rel);
    let src = src.to_path_buf();
    std::thread::spawn(move || {
        let r = dst.parent().map(std::fs::create_dir_all).unwrap_or(Ok(())).and_then(|_| std::fs::copy(&src, &dst));
        if let Err(e) = r {
            crate::paths::log_line("agentbot.log", &format!("Canh phòng: chép lên NAS lỗi ({}): {e}", src.display()));
        }
    });
}

fn siren() {
    std::thread::spawn(|| {
        // doi giong canh bao doc xong (toi da 32 giay) roi moi keu coi
        std::thread::sleep(Duration::from_millis(300));
        let w = Instant::now();
        while crate::sentry_voice::is_speaking() && w.elapsed() < Duration::from_secs(32) {
            std::thread::sleep(Duration::from_millis(200));
        }
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(CLIP_S) && !is_off() {
            unsafe {
                let _ = windows::Win32::System::Diagnostics::Debug::Beep(1800, 350);
                let _ = windows::Win32::System::Diagnostics::Debug::Beep(1100, 350);
            }
        }
    });
}

struct Event {
    dir: PathBuf,
    t0: Instant,
    stills: u8,
    clip: Option<crate::camera::Clip>,
    clip_path: PathBuf,
    at: String,
}

fn set_err(e: &str, cam: &str) {
    let s = load();
    if s.on && (s.err != e || (!cam.is_empty() && s.cam != cam)) {
        update(|s| {
            s.err = e.into();
            if !cam.is_empty() {
                s.cam = cam.into();
            }
        });
    }
}

fn finish_event(ev: Event) {
    if let Some(c) = ev.clip {
        let n = c.frames;
        match c.finish() {
            Ok(()) if n > 0 => {
                to_nas(&ev.clip_path);
                send_file(&ev.clip_path, &format!("Clip 10 giây lúc {} (canh phòng)", ev.at));
            }
            Ok(()) => {}
            Err(e) => crate::paths::log_line("agentbot.log", &format!("Canh phòng: {e}")),
        }
    }
}

fn worker(rt: tokio::runtime::Handle) {
    // ra khoi worker bang moi duong (ke ca panic) -> cho phep bat lai
    struct Done;
    impl Drop for Done {
        fn drop(&mut self) {
            RUNNING.store(false, Ordering::SeqCst);
        }
    }
    let _done = Done;
    if let Err(e) = crate::camera::init_thread() {
        set_err(&e.to_string(), "");
        RUNNING.store(false, Ordering::SeqCst);
        return;
    }
    let mut fail_since: Option<Instant> = None;
    let mut told_fail = false;
    let mut last_alert: Option<Instant> = None;
    'outer: while !is_off() || viewer_on() {
        let mut cam = match crate::camera::Cam::open("") {
            Ok(c) => c,
            Err(e) => {
                let t = *fail_since.get_or_insert_with(Instant::now);
                set_err(&format!("không mở được webcam: {e}"), "");
                if t.elapsed() > Duration::from_secs(60) && !told_fail && !is_off() {
                    told_fail = true;
                    notify(&format!("Canh phòng: không mở được webcam ({e}). Em vẫn thử lại liên tục."));
                }
                std::thread::sleep(Duration::from_secs(10));
                continue;
            }
        };
        fail_since = None;
        told_fail = false;
        set_err("", &format!("{} {}x{}", cam.name, cam.w, cam.h));
        crate::paths::log_line("agentbot.log", &format!("Canh phòng: mở webcam {} ({}x{})", cam.name, cam.w, cam.h));
        let since = load().since_ms;
        let mut opened = Instant::now();
        let mut warm = Duration::from_secs(WARMUP_S).saturating_sub(Duration::from_millis((chrono::Local::now().timestamp_millis() - since).max(0) as u64)).max(Duration::from_secs(5));
        let mut motion = Motion::new();
        let (mut hits, mut n) = (0u32, 0u64);
        let mut event: Option<Event> = None;
        let mut checked = Instant::now();
        // canh that (bao dong) hay chi mo de cua so xem
        let mut armed = !is_off();
        let mut view = viewer_on();
        let mut pub_at = Instant::now() - Duration::from_secs(1);
        let cam_name = cam.name.clone();
        // vung canh anh ve (doc lai khi file doi)
        let zmt = || std::fs::metadata(zones_file()).and_then(|m| m.modified()).ok();
        let mut zt = zmt();
        let mut zones = load_zones();
        let mut zm = zone_mask(&zones);
        let mut frac = 0.0f32;
        loop {
            if checked.elapsed() > Duration::from_secs(1) {
                checked = Instant::now();
                let on = !is_off();
                view = viewer_on();
                if !on && !view {
                    if let Some(ev) = event.take() {
                        finish_event(ev);
                    }
                    break 'outer;
                }
                if on && !armed {
                    // dang chi xem thi anh bat canh: tinh lai thoi gian lam nong tu luc bat
                    opened = Instant::now();
                    warm = Duration::from_secs(WARMUP_S);
                    hits = 0;
                }
                if !on {
                    if let Some(ev) = event.take() {
                        finish_event(ev);
                    }
                }
                armed = on;
            }
            let f = match cam.frame() {
                Ok(Some(f)) => f,
                Ok(None) => continue,
                Err(e) => {
                    set_err(&e.to_string(), "");
                    if let Some(ev) = event.take() {
                        finish_event(ev);
                    }
                    std::thread::sleep(Duration::from_secs(3));
                    continue 'outer;
                }
            };
            if let Some(ev) = event.as_mut() {
                if let Some(c) = ev.clip.as_mut() {
                    if let Err(e) = c.write(&f) {
                        crate::paths::log_line("agentbot.log", &format!("Canh phòng: ghi clip lỗi: {e}"));
                        ev.clip = None;
                    }
                }
                let el = ev.t0.elapsed();
                if ev.stills < 3 && el >= Duration::from_secs(ev.stills as u64) {
                    ev.stills += 1;
                    let p = ev.dir.join(format!("anh-{}.jpg", ev.stills));
                    if crate::camera::save_jpeg(&f, &p).is_ok() {
                        to_nas(&p);
                        if ev.stills > 1 {
                            send_image(&p, &format!("Canh phòng {} — ảnh {}/3", ev.at, ev.stills), &rt);
                        }
                    }
                }
                if el >= Duration::from_secs(CLIP_S) {
                    if let Some(ev) = event.take() {
                        finish_event(ev);
                    }
                }
            }
            n += 1;
            // xem truc tiep: moi khung webcam (toi da ~33 hinh/giay)
            if view && pub_at.elapsed() >= Duration::from_millis(30) {
                pub_at = Instant::now();
                publish_live(&f, &motion.mask, frac, armed, armed && opened.elapsed() < warm, &cam_name, zones.len());
            }
            if n % 3 != 0 {
                continue;
            }
            if n % 30 == 0 && zmt() != zt {
                zt = zmt();
                zones = load_zones();
                zm = zone_mask(&zones);
            }
            frac = motion.step_in(&small_gray(&f.bgra, f.w as usize, f.h as usize), zm.as_deref());
            if !armed || opened.elapsed() < warm {
                continue;
            }
            hits = if frac > thresh() { hits + 1 } else { 0 };
            if hits >= 2 && event.is_none() && last_alert.is_none_or(|t| t.elapsed() >= Duration::from_secs(COOLDOWN_S)) {
                last_alert = Some(Instant::now());
                hits = 0;
                let now = chrono::Local::now();
                let at = now.format("%H:%M:%S").to_string();
                let dir = local_dir().join(now.format("%Y-%m-%d").to_string()).join(now.format("%H%M%S").to_string());
                let _ = std::fs::create_dir_all(&dir);
                let still = dir.join("anh-1.jpg");
                if crate::camera::save_jpeg(&f, &still).is_ok() {
                    send_image(&still, &format!("CẢNH BÁO canh phòng: có chuyển động lúc {at} (webcam, {:.0}% {} thay đổi). Ảnh 1/3, clip 10 giây gửi sau.", frac * 100.0, if zones.is_empty() { "khung hình" } else { "vùng canh" }), &rt);
                    to_nas(&still);
                }
                crate::paths::log_line("security.log", &format!("Canh phòng: CÓ CHUYỂN ĐỘNG lúc {at} ({:.1}%)", frac * 100.0));
                let siren_on = update(|s| {
                    s.alerts.push(Alert { at: at.clone(), dir: dir.to_string_lossy().into(), still: still.to_string_lossy().into() });
                    s.siren
                });
                // giong canh bao qua loa (chi webcam); coi (neu anh bat) keu sau khi doc xong
                crate::sentry_voice::alarm();
                if siren_on {
                    siren();
                }
                let clip_path = dir.join("clip.mp4");
                let clip = match crate::camera::Clip::create(&clip_path, f.w, f.h, 30) {
                    Ok(mut c) => {
                        let _ = c.write(&f);
                        Some(c)
                    }
                    Err(e) => {
                        crate::paths::log_line("agentbot.log", &format!("Canh phòng: không tạo được clip: {e}"));
                        None
                    }
                };
                event = Some(Event { dir, t0: Instant::now(), stills: 1, clip, clip_path, at });
            }
        }
    }
    RUNNING.store(false, Ordering::SeqCst);
    crate::paths::log_line("agentbot.log", "Canh phòng: đã đóng webcam");
}

/// DCB: theo doi trang thai bat/tat, mo luong camera khi can
pub async fn run() {
    let _ = RT.set(tokio::runtime::Handle::current());
    let mut first = true;
    loop {
        let s = load();
        if s.on {
            // tao san giong canh bao (1 lan cho moi cau) de bao dong la doc ngay
            crate::sentry_voice::prepare_bg();
        }
        if s.on && first {
            // DCB vua khoi dong lai giua luc canh (may khoi dong lai / ai do tat app)
            notify(&format!("Canh phòng: DCB vừa khởi động lại lúc {} trong lúc đang canh (bật từ {}). Em canh tiếp.", chrono::Local::now().format("%H:%M"), hm(s.since_ms)));
        }
        first = false;
        if (s.on || viewer_on()) && !RUNNING.swap(true, Ordering::SeqCst) {
            let rt = tokio::runtime::Handle::current();
            std::thread::spawn(move || worker(rt));
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

/// Anh/clip canh phong (tren may) qua 30 ngay -> Thung rac. Ban tren NAS giu lai (anh tu xoa tren NAS khi can).
pub fn sweep_old() {
    let Ok(it) = std::fs::read_dir(local_dir()) else { return };
    let cutoff = (chrono::Local::now() - chrono::Duration::days(30)).format("%Y-%m-%d").to_string();
    for e in it.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name.len() == 10 && name < cutoff && e.path().is_dir() {
            match crate::recycle::to_recycle_bin(&e.path()) {
                Ok(()) => crate::paths::log_line("agentbot.log", &format!("Canh phòng: ảnh ngày {name} quá 30 ngày → Thùng rác")),
                Err(err) => crate::paths::log_line("agentbot.log", &format!("Canh phòng: không chuyển được {name} vào Thùng rác: {err}")),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(w: usize, h: usize, base: u8, rect: Option<(usize, usize, usize, usize, u8)>) -> Vec<u8> {
        let mut v = vec![0u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let mut c = base;
                if let Some((x0, y0, x1, y1, rc)) = rect {
                    if x >= x0 && x < x1 && y >= y0 && y < y1 {
                        c = rc;
                    }
                }
                let i = (y * w + x) * 4;
                v[i..i + 4].copy_from_slice(&[c, c, c, 255]);
            }
        }
        v
    }

    #[test]
    fn motion_rules() {
        let (w, h) = (640, 360);
        let mut m = Motion::new();
        let still = small_gray(&frame(w, h, 100, None), w, h);
        assert_eq!(m.step(&still), 0.0);
        assert!(m.step(&still) < 0.001, "khung dung yen");
        // ca phong sang len deu (bat den / camera tu chinh sang): khong tinh
        let bright = small_gray(&frame(w, h, 160, None), w, h);
        assert!(m.step(&bright) < 0.001, "sang toi chung khong phai chuyen dong");
        // nguoi di vao (khoi toi chiem ~10% khung)
        let mut m = Motion::new();
        m.step(&still);
        let person = small_gray(&frame(w, h, 100, Some((200, 50, 330, 230, 20))), w, h);
        let f = m.step(&person);
        assert!(f > THRESH && f < 0.2, "co nguoi: {f}");
    }

    #[test]
    fn zone_rules() {
        let (w, h) = (640, 360);
        let still = small_gray(&frame(w, h, 100, None), w, h);
        // nguoi o nua trai; vung ve o nua phai -> khong tinh
        let person = small_gray(&frame(w, h, 100, Some((40, 50, 200, 300, 20))), w, h);
        let right = zone_mask(&[[0.6, 0.0, 1.0, 1.0]]).unwrap();
        let mut m = Motion::new();
        m.step_in(&still, Some(&right));
        assert!(m.step_in(&person, Some(&right)) < 0.001, "ngoai vung khong tinh");
        // vung ve dung cho nguoi -> ti le tinh tren dien tich vung (lon hon nhieu so voi ca khung)
        let left = zone_mask(&[[0.0, 0.0, 0.4, 1.0]]).unwrap();
        let mut m = Motion::new();
        m.step_in(&still, Some(&left));
        let fz = m.step_in(&person, Some(&left));
        let mut m = Motion::new();
        m.step(&still);
        let ff = m.step(&person);
        assert!(fz > ff * 2.0, "vung {fz} / ca khung {ff}");
        // vung loi / qua nho bi bo
        assert!(zone_mask(&[]).is_none());
        assert_eq!(norm_zone([0.5, 0.5, 0.501, 0.9]), None);
        assert_eq!(norm_zone([0.9, 0.8, 0.1, 0.2]), Some([0.1, 0.2, 0.9, 0.8]));
    }
}

/// t113 (anh 19/12 19:51 "3. Xoá khỏi két"): camera Ezviz đã gỡ khỏi DCB.
/// Chạy mỗi lần DCB khởi động, chỉ làm việc khi còn dấu vết: chuyển file đăng nhập Ezviz (DPAPI) vào Thùng rác,
/// bỏ khoá ezviz_dual khỏi config.toml, rồi làm mới két trên NAS (két dựng lại từ đầu, không còn Ezviz).
/// Không đọc / in giá trị nào.
pub fn purge_ezviz() {
    const ORDER: &str = "";
    let mut done = vec![];
    for (p, what) in [(crate::paths::secrets().join("ezviz.json"), "data\\secrets\\ezviz.json"), (crate::paths::state().join("ezviz-prev-defence.json"), "data\\state\\ezviz-prev-defence.json")] {
        if p.exists() {
            match crate::recycle::to_recycle_bin(&p) {
                Ok(()) => done.push(format!("{what} → Thùng rác")),
                Err(e) => crate::paths::log_line("security.log", &format!("Ezviz: KHÔNG chuyển được {what} vào Thùng rác: {e:#}")),
            }
        }
    }
    let cfg_p = crate::paths::data().join("config.toml");
    if std::fs::read_to_string(&cfg_p).is_ok_and(|t| t.lines().any(|l| l.trim_start().starts_with("ezviz_dual"))) {
        // Config không còn trường ezviz_dual: nạp rồi lưu lại là khoá đó biến mất
        match crate::config::Config::load().and_then(|c| c.save()) {
            Ok(()) => done.push("ezviz_dual bỏ khỏi config.toml".into()),
            Err(e) => crate::paths::log_line("security.log", &format!("Ezviz: lưu lại config lỗi: {e:#}")),
        }
    }
    if done.is_empty() {
        return;
    }
    let vault = match crate::vault::refresh_shared() {
        Ok(n) => format!("két NAS đã dựng lại ({n} mục, không còn Ezviz)"),
        Err(e) => format!("két NAS CHƯA dựng lại được ({e:#}) — lần sao lưu két tới sẽ không còn Ezviz"),
    };
    crate::paths::log_line("security.log", &format!("đã xoá thông tin đăng nhập Ezviz theo lệnh anh {ORDER}: {}; {vault}", done.join("; ")));
    crate::paths::log_line("agentbot.log", "BẢO VỆ | đã xoá đăng nhập Ezviz theo lệnh anh (camera Ezviz đã gỡ)");
}
