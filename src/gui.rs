//! App cua so AgentBot (native, egui): thiet lap + trang thai tu cap nhat, khong can F5.
//! Dong cua so -> thu xuong khay he thong, AgentBot van chay nen. Thoat han: menu chuot phai o khay.
//! Khong co o chat: ra lenh cho bot qua Zalo.

use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

use eframe::egui::{self, Color32, RichText};
use tray_icon::{
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
    MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
};

use crate::{agents, brain, config::Config, daemon, paths, state};

mod kbpage;

mod backup_page;

mod browser;
mod mailui;
pub mod views;

/// Khung trinh duyet that: chay binh thuong, hoac ban xem truoc co DCB_PREVIEW_WEB (kiem WebView ngoai man hinh)
fn web_on() -> bool {
    !preview() || std::env::var("DCB_PREVIEW_WEB").is_ok()
}

/// Che do toi dang dung (cap nhat moi khung hinh theo lua chon cua anh / Windows)
static DARK: AtomicBool = AtomicBool::new(false);
fn dark() -> bool {
    DARK.load(Ordering::Relaxed)
}
/// Dang ve trang app ben trong HUD -> dung bang mau HUD (xanh cyan tren nen den)
static HUD_SKIN: AtomicBool = AtomicBool::new(false);
fn skin() -> bool {
    HUD_SKIN.load(Ordering::Relaxed)
}
fn hudc(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}
fn pick(light: (u8, u8, u8), darkc: (u8, u8, u8)) -> Color32 {
    let (r, g, b) = if dark() { darkc } else { light };
    Color32::from_rgb(r, g, b)
}
// Trong HUD: moi mau lay tu bo bien chung crate::hud::tok (doi theo RGB cua HUD), khong ma mau tho
use crate::hud::tok;
fn ok_c() -> Color32 { if skin() { tok::ok() } else { pick((18, 128, 92), (63, 185, 80)) } }
fn warn_c() -> Color32 { if skin() { tok::warn() } else { pick((181, 71, 8), (240, 136, 62)) } }
/// Chu tren nut chinh (nen accent nhat): token chu chinh cua HUD, ngoai HUD la trang
fn on_acc() -> Color32 { if skin() { tok::text() } else { Color32::WHITE } }
fn err_c() -> Color32 { if skin() { tok::err() } else { pick((200, 40, 40), (240, 90, 80)) } }
fn mute_c() -> Color32 { if skin() { tok::mute() } else { pick((102, 112, 133), (139, 148, 158)) } }
fn acc_c() -> Color32 { if skin() { let (r, g, b) = crate::hud::accent(); hudc(r / 5 * 3, g / 5 * 3, b / 5 * 3, 255) } else { pick((31, 111, 235), (76, 141, 255)) } }
fn text_c() -> Color32 { if skin() { tok::text() } else { pick((29, 36, 51), (230, 237, 243)) } }
fn bg_c() -> Color32 { if skin() { tok::surface() } else { pick((244, 246, 249), (13, 17, 23)) } }
fn side_c() -> Color32 { if skin() { tok::surface() } else { pick((255, 255, 255), (22, 27, 34)) } }
fn card_c() -> Color32 { if skin() { tok::raised() } else { pick((255, 255, 255), (28, 33, 40)) } }
fn border_c() -> Color32 { if skin() { tok::line(110) } else { pick((227, 231, 237), (48, 54, 61)) } }
fn nav_c() -> Color32 { if skin() { tok::active() } else { pick((232, 240, 254), (31, 42, 60)) } }
fn hover_c() -> Color32 { if skin() { tok::hover() } else { pick((243, 245, 248), (33, 38, 45)) } }
fn chip_c(ok: bool) -> Color32 {
    if skin() {
        let _ = ok;
        return tok::raised();
    }
    if ok { pick((220, 245, 234), (18, 52, 34)) } else { pick((254, 240, 199), (61, 39, 14)) }
}

/// Bo mau egui cho 2 che do
fn visuals(darkm: bool) -> egui::Visuals {
    let c = |l: (u8, u8, u8), d: (u8, u8, u8)| { let (r, g, b) = if darkm { d } else { l }; Color32::from_rgb(r, g, b) };
    let mut v = if darkm { egui::Visuals::dark() } else { egui::Visuals::light() };
    let border = c((227, 231, 237), (48, 54, 61));
    v.panel_fill = c((244, 246, 249), (13, 17, 23));
    v.window_fill = c((255, 255, 255), (28, 33, 40));
    v.extreme_bg_color = c((243, 245, 248), (13, 17, 23));
    v.faint_bg_color = c((248, 249, 251), (22, 27, 34));
    v.override_text_color = Some(c((29, 36, 51), (230, 237, 243)));
    v.hyperlink_color = c((31, 111, 235), (76, 141, 255));
    v.selection.bg_fill = c((31, 111, 235), (56, 120, 230));
    v.selection.stroke = egui::Stroke::new(1.0, Color32::WHITE);
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, border);
    v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, c((208, 213, 221), (61, 68, 77)));
    v.widgets.inactive.weak_bg_fill = c((241, 243, 246), (33, 38, 45));
    v.widgets.inactive.bg_fill = c((241, 243, 246), (33, 38, 45));
    v.widgets.hovered.weak_bg_fill = c((231, 235, 240), (44, 51, 60));
    v.widgets.hovered.bg_fill = c((231, 235, 240), (44, 51, 60));
    v.widgets.active.weak_bg_fill = c((221, 227, 235), (52, 60, 70));
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = egui::CornerRadius::same(8);
    }
    v
}

/// Bo mau egui cho trang app ve trong HUD: nen den, vien cyan, goc vuong
fn hud_visuals() -> egui::Visuals {
    let mut v = egui::Visuals::dark();
    let (ar, ag, ab) = crate::hud::accent();
    let cy = |a: u8| hudc(ar, ag, ab, a);
    // nen / nut pha theo mau trang thai cua HUD (15/12: truoc la xanh co dinh, HUD do/RGB ma nut van xanh)
    let sc = |k: f32, a: u8| hudc((ar as f32 * k) as u8, (ag as f32 * k) as u8, (ab as f32 * k) as u8, a);
    let lt = |k: f32| hudc((ar as f32 + (255.0 - ar as f32) * k) as u8, (ag as f32 + (255.0 - ag as f32) * k) as u8, (ab as f32 + (255.0 - ab as f32) * k) as u8, 255);
    let _ = (sc, cy);
    v.panel_fill = Color32::TRANSPARENT;
    v.window_fill = tok::surface();
    v.window_stroke = egui::Stroke::new(1.0, tok::line(160));
    v.extreme_bg_color = tok::field();
    v.faint_bg_color = tok::raised();
    v.text_cursor.blink = true;
    v.text_cursor.stroke = egui::Stroke::new(2.0, tok::acc());
    v.override_text_color = Some(tok::text());
    v.hyperlink_color = lt(0.35);
    // muc dang chon: nen toi pha accent + vien accent (khong to dac)
    v.selection.bg_fill = tok::active();
    v.selection.stroke = egui::Stroke::new(1.0, tok::acc());
    v.widgets.noninteractive.bg_fill = tok::raised();
    v.widgets.noninteractive.weak_bg_fill = tok::raised();
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, tok::line(90));
    v.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, tok::text());
    v.widgets.inactive.bg_fill = tok::raised();
    v.widgets.inactive.weak_bg_fill = tok::raised();
    v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, tok::line(110));
    v.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, tok::text());
    v.widgets.hovered.bg_fill = tok::hover();
    v.widgets.hovered.weak_bg_fill = tok::hover();
    v.widgets.hovered.bg_stroke = egui::Stroke::new(1.5, tok::acc());
    v.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, Color32::WHITE);
    v.widgets.hovered.expansion = 1.0;
    v.widgets.active.bg_fill = tok::active();
    v.widgets.active.weak_bg_fill = tok::active();
    v.widgets.active.bg_stroke = egui::Stroke::new(1.0, Color32::WHITE);
    v.widgets.open.weak_bg_fill = tok::hover();
    v.widgets.open.bg_fill = tok::hover();
    for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = egui::CornerRadius::same(1);
    }
    v
}

pub fn show_flag() -> std::path::PathBuf {
    paths::state().join("show.flag")
}

/// Cua so chi duoc hien khi anh chu dong mo (khay / shortcut / setup)
static WANT_VISIBLE: AtomicBool = AtomicBool::new(false);
/// mo app bang --restore (KhoiPhuc.cmd) -> vao thang tab Khoi phuc
static START_RESTORE: AtomicBool = AtomicBool::new(false);
/// --preview (chi de kiem tra giao dien): ve ngoai man hinh, khong taskbar, khong focus, tu chup tung trang roi thoat
static PREVIEW: AtomicBool = AtomicBool::new(false);
pub fn preview() -> bool {
    PREVIEW.load(Ordering::Relaxed)
}
/// --preview: DCB_PREVIEW_SIZE=720x1280 de chup thu man hinh doc
fn preview_size() -> Option<[f32; 2]> {
    if !preview() {
        return None;
    }
    let v = std::env::var("DCB_PREVIEW_SIZE").ok()?;
    let (w, h) = v.split_once('x')?;
    Some([w.trim().parse().ok()?, h.trim().parse().ok()?])
}

#[derive(Default)]
struct RestoreUi {
    items: Vec<crate::restore::Item>,
    log: Vec<String>,
    busy: bool,
    started: bool,
}

fn set_want_visible(v: bool) {
    WANT_VISIBLE.store(v, Ordering::SeqCst);
}

/// Gac cong doc lap voi vong ve cua eframe: 50ms/lan, cua so cua chinh DCB ma dang hien
/// trong khi anh khong mo -> an ngay (eframe tu hien cua so o khung hinh dau / khi khoi tao cham).
fn keep_hidden() {
    use windows_sys::Win32::{
        Foundation::{BOOL, HWND, LPARAM},
        UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, IsWindowVisible, ShowWindow, SW_HIDE},
    };
    unsafe extern "system" fn cb(h: HWND, _l: LPARAM) -> BOOL {
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, &mut pid);
        if pid == std::process::id() && IsWindowVisible(h) != 0 && !WANT_VISIBLE.load(Ordering::SeqCst) {
            ShowWindow(h, SW_HIDE);
        }
        1
    }
    loop {
        if !WANT_VISIBLE.load(Ordering::SeqCst) {
            unsafe {
                EnumWindows(Some(cb), 0);
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Diem vao cua DCB.exe (app chay ngam, ten tien trinh DCB)
pub fn main() -> anyhow::Result<()> {
    // Task Scheduler: `DCB.exe --backup-run <id>` -> chay 1 ban sao luu roi thoat (khong cua so, khong daemon)
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--backup-run") {
        paths::ensure_all()?;
        if let Some(id) = args.get(i + 1) {
            crate::backup::run_scheduled(id);
        }
        return Ok(());
    }
    // cua so rieng (cam Ezviz / canh phong): tien trinh rieng, khong daemon
    if let Some(i) = args.iter().position(|a| a == "--view") {
        let kind = args.get(i + 1).cloned().unwrap_or_default();
        return views::run(&kind, args.iter().any(|a| a == "--quiet"));
    }
    let hidden = std::env::args().any(|a| a == "--hidden");
    START_RESTORE.store(std::env::args().any(|a| a == "--restore"), Ordering::SeqCst);
    PREVIEW.store(std::env::args().any(|a| a == "--preview"), Ordering::SeqCst);
    paths::ensure_all()?;
    // Chi 1 AgentBot: neu app dang chay thi bao no hien cua so len roi thoat
    if let Some((kind, pid)) = daemon::running_instance() {
        if kind == "app" {
            if !hidden {
                let _ = std::fs::write(show_flag(), b"1");
            }
            return Ok(());
        }
        message_box(&format!("AgentBot đang chạy ở chế độ dòng lệnh (PID {pid}). Tắt tiến trình đó trước khi mở app."));
        return Ok(());
    }
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    let sh = match rt.block_on(daemon::start(false, "app")) {
        Ok(sh) => sh,
        Err(e) => {
            message_box(&format!("Không khởi động được AgentBot: {e}"));
            return Ok(());
        }
    };
    // --hidden (tu chay / khoi dong lai): KHONG BAO GIO hien cua so (anh choi game toan man hinh).
    // Chua dang nhap thi chi bao o khay; anh tu mo khi can.
    let cfg = Config::load().unwrap_or_default();
    let visible = !hidden;
    WANT_VISIBLE.store(visible && !preview(), Ordering::SeqCst);
    if hidden {
        std::thread::spawn(keep_hidden);
    }

    let (rgba, w, h) = icon_rgba(64);
    let bot_name = crate::persona::load(&cfg).name;
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(bot_name.clone())
            .with_app_id("DCB")
            .with_inner_size(preview_size().unwrap_or([1120.0, 780.0]))
            .with_min_inner_size([780.0, 520.0])
            // chay ngam: tao cua so o NGOAI man hinh (eframe van tu hien cua so o khung hinh dau)
            .with_position(if preview() { egui::pos2(-20000.0, -20000.0) } else if visible { egui::pos2(120.0, 60.0) } else { egui::pos2(-32000.0, -32000.0) })
            .with_visible(visible)
            // chay ngam: khong bao gio gianh focus (anh dang choi game toan man hinh)
            .with_active(visible && !preview())
            .with_taskbar(!preview())
            .with_icon(egui::IconData { rgba: rgba.clone(), width: w, height: h }),
        ..Default::default()
    };
    let r = eframe::run_native("DCB", opts, Box::new(move |cc| Ok(Box::new(App::new(cc, sh, !visible)))));
    let _ = std::fs::remove_file(daemon::daemon_pid_file());
    drop(rt);
    r.map_err(|e| anyhow::anyhow!("{e}"))
}

fn message_box(text: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONINFORMATION, MB_OK};
    // chay an (khoi dong cung Windows / restart ngam) hoac xem truoc: KHONG BAO GIO hien hop thoai (anh dang choi game) -> chi ghi log
    if preview() || std::env::args().any(|a| a == "--hidden") {
        paths::log_line("agentbot.log", &format!("(không hiện hộp thoại vì đang chạy ẩn) {text}"));
        return;
    }
    let w: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let t: Vec<u16> = "DCB".encode_utf16().chain([0]).collect();
    // SAFETY: chuoi UTF-16 ket thuc 0, song qua loi goi
    unsafe {
        MessageBoxW(std::ptr::null_mut(), w.as_ptr(), t.as_ptr(), MB_OK | MB_ICONINFORMATION);
    }
}

/// Bieu tuong: nen xanh bo goc, khung chat trang, 2 mat xanh
/// Danh sach cam cho trang Camera: dong dau "Da ket noi · N camera", sau do tung cam
fn cams_text(r: anyhow::Result<Vec<crate::ezviz::Cam>>) -> String {
    let dual = Config::load().map(|c| c.ezviz_dual).unwrap_or_default();
    match r {
        Ok(cams) if cams.is_empty() => "Đã kết nối · tài khoản chưa có camera nào.".to_string(),
        Ok(cams) => {
            let views: u32 = cams.iter().map(|c| c.views(&dual)).sum();
            let mut s = format!("Đã kết nối · {} camera{}", cams.len(), if views as usize != cams.len() { format!(" ({views} góc xem)") } else { String::new() });
            for c in &cams {
                let v = c.views(&dual);
                s.push_str(&format!("\n• {} — {}{}{}{}", c.name, if c.online { "online" } else { "MẤT KẾT NỐI" }, if v > 1 { format!(", {v} góc") } else { String::new() }, if c.defence { ", đang canh" } else { "" }, if c.encrypted { ", ảnh bị mã hoá" } else { "" }));
            }
            s
        }
        Err(e) => format!("Chưa lấy được danh sách: {e}"),
    }
}

pub(crate) fn icon_rgba(n: u32) -> (Vec<u8>, u32, u32) {
    let mut v = vec![0u8; (n * n * 4) as usize];
    let f = n as f32;
    for y in 0..n {
        for x in 0..n {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let r = f * 0.22;
            let dx = (fx - fx.clamp(r, f - r)).abs();
            let dy = (fy - fy.clamp(r, f - r)).abs();
            let inside = dx * dx + dy * dy <= r * r;
            if !inside {
                continue;
            }
            let i = ((y * n + x) * 4) as usize;
            let mut c = [31u8, 111, 235, 255];
            // khung chat trang
            let (bx0, bx1, by0, by1) = (f * 0.2, f * 0.8, f * 0.24, f * 0.68);
            let br = f * 0.12;
            let ddx = (fx - fx.clamp(bx0 + br, bx1 - br)).abs();
            let ddy = (fy - fy.clamp(by0 + br, by1 - br)).abs();
            let in_bubble = fx >= bx0 && fx <= bx1 && fy >= by0 && fy <= by1 && ddx * ddx + ddy * ddy <= br * br;
            let in_tail = fy > by1 - 1.0 && fy < f * 0.82 && fx > f * 0.3 && fx < f * 0.3 + (f * 0.82 - fy) * 0.9;
            if in_bubble || in_tail {
                c = [255, 255, 255, 255];
                for ex in [0.39f32, 0.61] {
                    let (cx, cy) = (f * ex, f * 0.46);
                    if (fx - cx).powi(2) + (fy - cy).powi(2) <= (f * 0.065).powi(2) {
                        c = [31, 111, 235, 255];
                    }
                }
            }
            v[i..i + 4].copy_from_slice(&c);
        }
    }
    (v, n, n)
}

pub(crate) fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let dir = std::path::Path::new("C:\\Windows\\Fonts");
    let mut add = |name: &str, file: &str, fam: egui::FontFamily| {
        if let Ok(b) = std::fs::read(dir.join(file)) {
            fonts.font_data.insert(name.into(), Arc::new(egui::FontData::from_owned(b)));
            fonts.families.entry(fam).or_default().insert(0, name.into());
        }
    };
    // Segoe UI co day du dau tieng Viet
    add("segoe", "segoeui.ttf", egui::FontFamily::Proportional);
    add("consolas", "consola.ttf", egui::FontFamily::Monospace);
    if let Ok(b) = std::fs::read(dir.join("segoeuib.ttf")) {
        fonts.font_data.insert("segoe-bold".into(), Arc::new(egui::FontData::from_owned(b)));
        fonts.families.insert(egui::FontFamily::Name("bold".into()), vec!["segoe-bold".into(), "segoe".into()]);
    } else {
        fonts.families.insert(egui::FontFamily::Name("bold".into()), fonts.families[&egui::FontFamily::Proportional].clone());
    }
    // ky hieu (✓ ⚠ …) khong co trong Segoe UI -> font du phong o cuoi danh sach
    if let Ok(b) = std::fs::read(dir.join("seguisym.ttf")) {
        fonts.font_data.insert("segoe-sym".into(), Arc::new(egui::FontData::from_owned(b)));
        for fam in [egui::FontFamily::Proportional, egui::FontFamily::Name("bold".into())] {
            if let Some(v) = fonts.families.get_mut(&fam) {
                v.push("segoe-sym".into());
            }
        }
    }
    crate::hud::add_font(&mut fonts);
    ctx.set_fonts(fonts);
    ctx.set_visuals_of(egui::Theme::Light, visuals(false));
    ctx.set_visuals_of(egui::Theme::Dark, visuals(true));
    ctx.all_styles_mut(|s| {
        use egui::{FontFamily, FontId, TextStyle};
        s.text_styles.insert(TextStyle::Body, FontId::new(15.0, FontFamily::Proportional));
        s.text_styles.insert(TextStyle::Button, FontId::new(15.0, FontFamily::Proportional));
        s.text_styles.insert(TextStyle::Small, FontId::new(13.0, FontFamily::Proportional));
        s.text_styles.insert(TextStyle::Monospace, FontId::new(13.5, FontFamily::Monospace));
        s.text_styles.insert(TextStyle::Heading, FontId::new(17.0, FontFamily::Name("bold".into())));
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.button_padding = egui::vec2(12.0, 6.0);
    });
}

struct App {
    sh: Arc<daemon::Shared>,
    tab: Page,
    /// tab con dang chon trong "Cai dat bot"
    set_sub: Page,
    rs: Arc<std::sync::Mutex<RestoreUi>>,
    conn: Vec<(&'static str, &'static str, bool, usize, usize)>,
    conn_at: Instant,
    agy_jobs: usize,
    /// so khung hinh dau con phai ep an (khoi dong ngam)
    hide_frames: u8,
    /// cua so dang o ngoai man hinh: lan dau hien thi phai keo vao giua
    offscreen: bool,
    tray: Option<TrayIcon>,
    quit: Arc<AtomicBool>,
    show_req: Arc<AtomicBool>,
    cfg: Config,
    cfg_at: Instant,
    // o nhap dang sua (khong bi trang thai ghi de)
    phone: String,
    allowed: Vec<String>,
    primary: String,
    dirty: bool,
    save_msg: String,
    qr_tex: Option<(u32, egui::TextureHandle)>,
    copied_at: Option<Instant>,
    // ten + tinh cach (dang sua thi khong bi ghi de)
    bot_name: String,
    name_edit: String,
    /// o nhap token Telegram (an), xoa ngay sau khi luu
    tg_token_edit: String,
    /// trang Camera: o nhap Ezviz (mat khau chi nam trong bo nho, luu xong xoa)
    ez_acc: String,
    ez_pw: String,
    ez_vc: String,
    ez_code: String,
    ez_sms: bool,
    ez_forget: bool,
    ez_cams: Arc<std::sync::Mutex<String>>,
    /// loi mo cua so xem (trang Camera)
    ez_view_err: String,
    /// giong canh bao canh phong: (bat?, cau) dang sua + thong bao luu
    sv_edit: Option<(bool, String)>,
    sv_msg: String,
    /// da tu lay danh sach cam 1 lan (sau khi DCB chay lai, trang Camera hien "Da ket noi · N camera")
    ez_auto: bool,
    tg_msg: String,
    traits_edit: String,
    learned: String,
    skills: String,
    kb: kbpage::KbUi,
    persona_dirty: bool,
    persona_msg: String,
    shown_title: String,
    /// ban sao cau hinh "Hanh vi" dang sua (luu bang nut)
    beh: Config,
    /// tim toa do thanh pho thoi tiet (chay nen)
    wx_geo: Arc<std::sync::Mutex<Option<Result<crate::weather::Place, String>>>>,
    wx_busy: bool,
    wx_note: String,
    /// ket qua bam "Kiem ngay" (o Cap nhat)
    upd_res: Arc<std::sync::Mutex<Option<String>>>,
    upd_busy: bool,
    /// cau hinh luc bat dau sua (so sanh de biet co thay doi chua luu)
    beh_base: Config,
    beh_dirty: bool,
    beh_msg: String,
    swear_text: String,
    rude_text: String,
    theme_applied: String,
    /// man hinh HUD toan man hinh (nut / F11; Esc thoat)
    hud_on: bool,
    hud: crate::hud::Hud,
    /// HUD dang mo luc DCB dung lan truoc -> mo lai (cho khi anh khong choi game toan man hinh)
    hud_restore: Option<crate::hud::Saved>,
    /// da hien cua so tren man hinh cu, cho bat toan man hinh
    hud_restore_shown: bool,
    hud_check_at: Instant,
    hud_saved: Option<crate::hud::Saved>,
    /// --preview: buoc dang chup, so khung hinh da cho, anh dang luu
    pv_step: usize,
    pv_frames: u32,
    /// khu lam viec trang dang mo (de kiem chong lan khi --preview)
    /// mo lai HUD khong duoc gianh focus: (cua so anh dang dung, luc mo)
    /// HUD tu mo lai: phu man bang cua so khong vien (khong lay focus). Giu vi tri/co cu (points) de tra lai khi dong;
    /// .1 = da chuyen sang toan man hinh that (sau khi anh bam vao)
    /// danh sach micro / loa (lam moi moi 10 giay khi mo the Giong noi)
    vdev: Option<(Vec<String>, Vec<String>, Instant)>,
    gem_key_edit: String,
    /// ket qua luu / kiem key: (ok?, chu) — giu tren man hinh toi lan sua sau
    gem_key_msg: Arc<std::sync::Mutex<Option<(bool, String)>>>,
    soft_fs: Option<((egui::Pos2, egui::Vec2), bool)>,
    focus_back: Option<(isize, Instant)>,
    pv_work: Option<egui::Rect>,
    pv_busy: Arc<AtomicBool>,
    bk: backup_page::BkUi,
    br: browser::Browser,
    /// hop thu Gmail ve kieu HUD
    mail_ui: mailui::MailUi,
    /// dang dang nhap cho bot: da thay trang bi dang xuat (dang nhap xong -> tu dong khung)
    login_out: bool,
    /// dang hoi anh "Dong bo tin nhan Messenger?"
    msg_ask: bool,
    /// khung GMAIL tren HUD dang hien Messenger (anh bam o FACEBOOK / nhan cuoc goi)
    messenger_view: bool,
    /// dang dong bo Messenger (anh nhap PIN trong khung)
    msync: Option<MSync>,
    /// ket qua dong bo / huy gan nhat (chu, loi?)
    msync_msg: Option<(String, bool)>,
    /// Messenger da dong bo (doc file trang thai moi 5 giay)
    msg_synced: (bool, Option<std::time::Instant>),
}

/// Dong bo Messenger dang chay: khung Facebook hien trang Messenger, anh tu nhap PIN; bot chi dem
struct MSync {
    started: std::time::Instant,
    req: Option<u64>,
    last_req: Option<std::time::Instant>,
    hits: u8,
    st: Option<crate::fbweb::Status>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Overview,
    /// trang gop cac cai dat cua bot
    Settings,
    Zalo,
    Telegram,
    Agents,
    Persona,
    Knowledge,
    Behavior,
    Windows,
    Camera,
    Backup,
    Restore,
}

impl Page {
    fn label(self) -> &'static str {
        match self {
            Page::Overview => "Tổng quan",
            Page::Settings => "Cài đặt bot",
            Page::Zalo => "Zalo",
            Page::Telegram => "Telegram",
            Page::Agents => "Agent & Primary",
            Page::Persona => "Tên & tính cách",
            Page::Knowledge => "Knowledge Base",
            Page::Behavior => "Hành vi bot",
            Page::Windows => "Cửa sổ agent",
            Page::Camera => "Camera",
            Page::Backup => "Sao lưu",
            Page::Restore => "Khôi phục",
        }
    }
    fn icon(self) -> &'static str {
        match self {
            Page::Overview => "⌂",
            Page::Settings => "⚙",
            Page::Zalo => "✉",
            Page::Telegram => "✈",
            Page::Agents => "◈",
            Page::Persona => "☺",
            Page::Knowledge => "✎",
            Page::Behavior => "☰",
            Page::Windows => "▣",
            Page::Camera => "◉",
            Page::Backup => "⇪",
            Page::Restore => "⟳",
        }
    }
    fn subtitle(self) -> &'static str {
        match self {
            Page::Overview => "Tình trạng bot và những việc còn cần làm.",
            Page::Settings => "Mọi cài đặt của bot trong 1 trang: Zalo, Telegram, agent & Primary, tên & tính cách, hành vi, cửa sổ agent.",
            Page::Zalo => "Đăng nhập nick bot và ghép nick chính của anh (chỉ nick này ra lệnh được).",
            Page::Telegram => "Kênh dự phòng khi riêng Zalo lỗi.",
            Page::Agents => "App AI đã đăng nhập sẵn trong máy, và phiên Primary nhận lệnh của anh.",
            Page::Persona => "Tên và tính cách bot, lưu trên NAS nên cài lại Windows không mất.",
            Page::Knowledge => "Kiến thức nền của bot (brain\\knowledge trên NAS): nạp từ link hoặc điều anh dạy, xem, sửa, duyệt.",
            Page::Behavior => "Cách bot phản hồi, báo thức, group, giọng nói và model Antigravity.",
            Page::Windows => "Ẩn cửa sổ app agent khỏi màn hình và Alt+Tab khi đang chơi game.",
            Page::Camera => "Canh phòng bằng webcam (bật/tắt, giọng cảnh báo) và xem ảnh camera Ezviz của anh.",
            Page::Backup => "Sao lưu tự động theo lịch lên NAS, OneDrive, Google Drive hoặc USB; nén .7z có mật khẩu, giữ N bản gần nhất.",
            Page::Restore => "Cài lại Windows / chuyển máy: kiểm tra và tự cài lại những gì còn thiếu.",
        }
    }
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, sh: Arc<daemon::Shared>, start_hidden: bool) -> Self {
        if !preview() {
            // giong noi tren may (micro chi mo khi anh bam MIC / phim tat)
            crate::voice::start(Arc::clone(&sh));
        } else if std::env::var_os("DCB_PREVIEW_VOICE").is_some() {
            crate::voice::preview_fake();
        }
        setup_fonts(&cc.egui_ctx);
        let quit = Arc::new(AtomicBool::new(false));
        let show_req = Arc::new(AtomicBool::new(false));
        let cfg = Config::load().unwrap_or_default();
        let p = crate::persona::load(&cfg);
        let tray = if preview() { None } else { build_tray(&cc.egui_ctx, Arc::clone(&quit), Arc::clone(&show_req), &p.name) };
        Self {
            tab: if START_RESTORE.load(Ordering::SeqCst) { Page::Restore } else { Page::Overview },
            set_sub: std::env::var("DCB_PREVIEW_SUB").ok().and_then(|v| v.parse::<usize>().ok()).and_then(|i| SETTINGS_SUBS.get(i).copied()).unwrap_or(Page::Zalo),
            rs: Arc::new(std::sync::Mutex::new(RestoreUi::default())),
            conn: vec![],
            conn_at: Instant::now() - Duration::from_secs(60),
            agy_jobs: 0,
            hide_frames: if start_hidden { 30 } else { 0 },
            offscreen: start_hidden,
            sh,
            tray,
            quit,
            show_req,
            phone: cfg.bot_phone.clone().unwrap_or_default(),
            beh: cfg.clone(),
            wx_geo: Default::default(),
            wx_busy: false,
            wx_note: String::new(),
            upd_res: Default::default(),
            upd_busy: false,
            beh_base: cfg.clone(),
            beh_dirty: false,
            beh_msg: String::new(),
            swear_text: cfg.swear_replies.join("\n"),
            rude_text: cfg.rude_replies.join("\n"),
            theme_applied: String::new(),
            hud_on: false,
            hud: crate::hud::Hud::default(),
            hud_restore: if preview() { None } else { crate::hud::load_saved().filter(|s| s.open) },
            hud_restore_shown: false,
            hud_check_at: Instant::now() - Duration::from_secs(60),
            hud_saved: if preview() { None } else { crate::hud::load_saved() },
            // DCB_PREVIEW_HUD_ONLY=1: chi chup HUD
            pv_step: if std::env::var("DCB_PREVIEW_HUD_ONLY").is_ok() { ALL_PAGES.len() * 2 } else { 0 },
            pv_frames: 0,
            vdev: None,
            gem_key_edit: String::new(),
            gem_key_msg: Arc::new(std::sync::Mutex::new(None)),
            soft_fs: None,
            focus_back: None,
            pv_work: None,
            pv_busy: Arc::new(AtomicBool::new(false)),
            bk: Default::default(),
            br: browser::Browser::default(),
            mail_ui: mailui::MailUi::default(),
            login_out: false,
            msg_ask: false,
            messenger_view: false,
            msync: None,
            msync_msg: None,
            msg_synced: (false, None),
            allowed: cfg.allowed_agents.clone(),
            primary: cfg.primary.clone(),
            cfg,
            cfg_at: Instant::now(),
            dirty: false,
            save_msg: String::new(),
            qr_tex: None,
            copied_at: None,
            bot_name: p.name.clone(),
            name_edit: p.name,
            tg_token_edit: String::new(),
            ez_acc: String::new(),
            ez_pw: String::new(),
            ez_vc: String::new(),
            ez_code: String::new(),
            ez_sms: false,
            ez_forget: false,
            ez_cams: Arc::new(std::sync::Mutex::new(String::new())),
            ez_view_err: String::new(),
            sv_edit: None,
            sv_msg: String::new(),
            ez_auto: false,
            tg_msg: String::new(),
            traits_edit: p.traits,
            learned: p.learned,
            skills: p.skills,
            kb: Default::default(),
            persona_dirty: false,
            persona_msg: String::new(),
            shown_title: String::new(),
        }
    }

    fn refresh_cfg(&mut self) {
        if self.cfg_at.elapsed() < Duration::from_millis(800) {
            return;
        }
        self.cfg_at = Instant::now();
        if let Ok(c) = Config::load() {
            if !self.dirty {
                self.allowed = c.allowed_agents.clone();
                self.primary = c.primary.clone();
                self.phone = c.bot_phone.clone().unwrap_or_default();
            }
            let p = crate::persona::load(&c);
            self.bot_name = p.name.clone();
            self.learned = p.learned;
            self.skills = p.skills;
            if !self.persona_dirty {
                self.name_edit = p.name;
                self.traits_edit = p.traits;
            }
            if !self.beh_dirty {
                self.reset_behavior(&c);
            }
            self.cfg = c;
        }
    }

    fn save_persona(&mut self) -> anyhow::Result<()> {
        let name = crate::persona::set_name(&self.name_edit)?;
        crate::persona::set_traits(&self.traits_edit)?;
        self.bot_name = name.clone();
        self.persona_dirty = false;
        Ok(())
    }

    /// Chi ghi cac muc o trang "Hanh vi" (khong de len cau hinh khac vua doi)
    fn save_behavior(&mut self) -> anyhow::Result<()> {
        let mut c = Config::load()?;
        let b = &self.beh;
        c.ack_react = b.ack_react.clone();
        c.typing = b.typing;
        c.hud_rgb = b.hud_rgb;
        let city = b.weather_city.trim().to_string();
        if !city.is_empty() && (b.weather_lat.is_none() || b.weather_lon.is_none()) {
            anyhow::bail!("bấm \"Tìm\" để lấy toạ độ cho thành phố \"{city}\" trước khi lưu");
        }
        c.weather_city = city;
        c.weather_lat = if c.weather_city.is_empty() { None } else { b.weather_lat };
        c.weather_lon = if c.weather_city.is_empty() { None } else { b.weather_lon };
        c.weather_units = if b.weather_units == "imperial" { "imperial".into() } else { "metric".into() };
        c.update_check = b.update_check;
        c.update_notify_zalo = b.update_notify_zalo;
        c.forward_dms = b.forward_dms;
        c.zalo_reminder = b.zalo_reminder;
        c.alarm_fast_secs = b.alarm_fast_secs.max(10);
        c.alarm_fast_minutes = b.alarm_fast_minutes;
        c.alarm_slow_secs = b.alarm_slow_secs.max(10);
        c.alarm_max_minutes = b.alarm_max_minutes.max(1);
        c.group_retention_days = b.group_retention_days.max(1);
        c.group_swear_guard = b.group_swear_guard;
        c.guest_in_groups = b.guest_in_groups;
        c.rude_after_tags = b.rude_after_tags;
        let rude: Vec<String> = self.rude_text.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
        if !rude.is_empty() {
            c.rude_replies = rude;
        }
        let lines: Vec<String> = self.swear_text.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
        if !lines.is_empty() {
            c.swear_reply = lines[0].clone();
            c.swear_replies = lines;
        }
        c.voice_engine = b.voice_engine.trim().to_string();
        c.voice_name = b.voice_name.trim().to_string();
        c.voice_mic_mode = if b.voice_mic_mode == "ptt" { "ptt".into() } else { "toggle".into() };
        let hk = b.voice_hotkey.trim().to_string();
        if !hk.is_empty() && crate::voice::parse_hotkey(&hk).is_none() {
            anyhow::bail!("phím tắt micro không hiểu được: \"{hk}\" (vd Ctrl+Alt+V, F8, Shift+Space)");
        }
        c.voice_hotkey = hk;
        c.voice_live_search = b.voice_live_search;
        c.voice_speed = b.voice_speed.clone();
        c.voice_in = b.voice_in.clone();
        c.voice_out = b.voice_out.clone();
        crate::voice::reload();
        c.fallback_model = b.fallback_model.trim().to_string();
        c.researcher_model = b.researcher_model.trim().to_string();
        c.quick_model = b.quick_model.trim().to_string();
        c.agy_project = b.agy_project.trim().to_string();
        c.save()?;
        self.reset_behavior(&c);
        self.cfg = c;
        self.beh_dirty = false;
        Ok(())
    }

    fn reset_behavior(&mut self, c: &Config) {
        self.beh = c.clone();
        self.beh_base = c.clone();
        self.swear_text = c.swear_replies.join("\n");
        self.rude_text = c.rude_replies.join("\n");
    }

    /// Bat/tat HUD. Chi doi che do cua so dang mo. Luu lai de lan chay sau mo lai dung cho.
    /// An HUD xuong khay (khong con cua so app cu de quay ve)
    fn hide_to_tray(&mut self, ctx: &egui::Context) {
        self.set_hud(ctx, false);
        set_want_visible(false);
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
    }

    fn set_hud(&mut self, ctx: &egui::Context, on: bool) {
        self.hud_on = on;
        self.hud_restore = None;
        if !preview() {
            match (on, self.soft_fs.take()) {
                // dang phu man kieu mem (chua bao gio lay focus) -> tra vien + vi tri/co cu
                (false, Some(((pos, size), false))) => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
                    ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos));
                }
                // da sang toan man hinh that tu kieu mem -> thoat roi tra vi tri/co cu
                (false, Some(((pos, size), true))) => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
                    ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos));
                }
                _ => ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(on)),
            }
            self.save_hud(ctx, on);
        }
    }

    /// HUD tu mo lai (khong phai anh bam): phu kin man hinh bang cua so khong vien. Doi vien / di chuyen / doi co
    /// trong winit deu SWP_NOACTIVATE; con Fullscreen thi winit luon kich hoat cua so -> khong dung o day
    /// (anh: khong cuop focus, khong pop up, moi truong hop; 14/12 Primary t048)
    fn set_hud_soft(&mut self, ctx: &egui::Context, mon: (i32, i32, i32, i32)) {
        let (outer, inner) = ctx.input(|i| (i.viewport().outer_rect, i.viewport().inner_rect));
        let pos = outer.map(|r| r.min).unwrap_or(egui::pos2(120.0, 60.0));
        let size = inner.map(|r| r.size()).unwrap_or(egui::vec2(1280.0, 800.0));
        self.place_hud_soft(ctx, mon, pos, size);
    }

    /// Phu kin man hinh `mon` (khong vien, khong focus); thoat HUD thi tra cua so ve `pos` / `size`
    fn place_hud_soft(&mut self, ctx: &egui::Context, mon: (i32, i32, i32, i32), pos: egui::Pos2, size: egui::Vec2) {
        let ppp = ctx.input(|i| i.viewport().native_pixels_per_point.unwrap_or(1.0).max(0.5));
        self.soft_fs = Some(((pos, size), false));
        self.hud_on = true;
        self.hud_restore = None;
        let (mx, my, mw, mh) = mon;
        ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(mx as f32 / ppp, my as f32 / ppp)));
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(mw as f32 / ppp, mh as f32 / ppp)));
        self.save_hud(ctx, true);
    }

    /// Anh bam mo khi cua so dang an ngoai man hinh: dat HUD dung man da luu (khong co / rut roi -> man chinh) roi phu kin;
    /// anh bam vao thi thanh toan man hinh that. Fullscreen thang tu cho an thi winit lay co man gan diem an nhat
    /// roi dat len man chinh -> HUD lech man, sai co (16/12, chay cua so that).
    fn open_hud_from_hidden(&mut self, ctx: &egui::Context, sv: Option<crate::hud::Saved>) {
        let (mx, my, mw, mh) = match sv {
            Some(s) => crate::hud::monitor_at(s.x, s.y),
            None => crate::hud::monitor_at(-999_999, -999_999),
        };
        let ppp = ctx.input(|i| i.viewport().native_pixels_per_point.unwrap_or(1.0)).max(0.5);
        let normal = egui::pos2((mx + mw / 8) as f32 / ppp, (my + mh / 8) as f32 / ppp);
        let size = egui::vec2((mw * 3 / 4) as f32 / ppp, (mh * 3 / 4) as f32 / ppp);
        self.place_hud_soft(ctx, (mx, my, mw, mh), normal, size);
        self.offscreen = false;
    }

    /// Ghi trang thai HUD + diem giua cua so (pixel that) neu khac lan truoc
    fn save_hud(&mut self, ctx: &egui::Context, open: bool) {
        let (rect, ppp) = ctx.input(|i| (i.viewport().outer_rect, i.viewport().native_pixels_per_point.unwrap_or(1.0)));
        let prev = self.hud_saved.unwrap_or_default();
        let (x, y) = match rect {
            // cua so dang o ngoai man hinh (an) -> giu cho cu
            Some(r) if r.center().x > -10000.0 => ((r.center().x * ppp) as i32, (r.center().y * ppp) as i32),
            _ => (prev.x, prev.y),
        };
        let s = crate::hud::Saved { open, x, y };
        if self.hud_saved != Some(s) {
            crate::hud::store(s);
            self.hud_saved = Some(s);
        }
    }

    /// Mo lai HUD nhu lan truoc: hien cua so tren man hinh cu (rut roi -> man hinh chinh), khong gianh focus,
    /// roi bat toan man hinh. Dang co game / app toan man hinh o phia truoc -> cho.
    fn restore_hud(&mut self, ctx: &egui::Context) {
        let Some(sv) = self.hud_restore else { return };
        if self.hide_frames > 0 || self.hud_check_at.elapsed() < Duration::from_secs(2) {
            return;
        }
        self.hud_check_at = Instant::now();
        if !self.hud_restore_shown {
            if crate::hud::fullscreen_app_active() {
                return;
            }
            let (mx, my, mw, mh) = crate::hud::monitor_at(sv.x, sv.y);
            let ppp = ctx.input(|i| i.viewport().native_pixels_per_point.unwrap_or(1.0)).max(0.5);
            // dat dung vi tri + co toan man TRUOC khi hien (16/12: truoc hien co thuong ~2 giay roi moi phu kin)
            let normal = egui::pos2((mx + mw / 8) as f32 / ppp, (my + mh / 8) as f32 / ppp);
            let size = ctx.input(|i| i.viewport().inner_rect.map(|r| r.size())).unwrap_or(egui::vec2(1280.0, 800.0));
            self.place_hud_soft(ctx, (mx, my, mw, mh), normal, size);
            set_want_visible(true);
            self.offscreen = false;
            self.focus_back = Some((crate::hud::foreground_other(), Instant::now()));
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            self.hud_restore_shown = true;
            crate::daemon::log("HUD: mở lại như lần trước (không lấy focus)");
        } else {
            self.set_hud_soft(ctx, crate::hud::monitor_at(sv.x, sv.y));
        }
    }

    fn set_theme(&mut self, t: &str) {
        if let Ok(mut c) = Config::load() {
            c.ui_theme = t.to_string();
            let _ = c.save();
            self.cfg = c;
        }
    }

    fn save_settings(&mut self) -> anyhow::Result<()> {
        let mut cfg = Config::load()?;
        let digits: String = self.phone.chars().filter(|c| c.is_ascii_digit() || *c == '+').collect();
        cfg.bot_phone = if digits.is_empty() { None } else { Some(digits) };
        let allowed: Vec<String> = self.allowed.iter().filter(|x| ["claude-desktop", "antigravity", "codex"].contains(&x.as_str())).cloned().collect();
        if !allowed.contains(&self.primary) {
            anyhow::bail!("Primary phải là agent đã được tick cho phép");
        }
        cfg.allowed_agents = allowed;
        cfg.primary = self.primary.clone();
        cfg.save()?;
        self.cfg = cfg;
        self.dirty = false;
        Ok(())
    }
}

fn build_tray(ctx: &egui::Context, quit: Arc<AtomicBool>, show_req: Arc<AtomicBool>, name: &str) -> Option<TrayIcon> {
    let menu = Menu::new();
    let open = MenuItem::with_id("open", "Mở HUD", true, None);
    let exit = MenuItem::with_id("quit", "Thoát hẳn (bot ngừng nhận tin)", true, None);
    menu.append(&open).ok()?;
    menu.append(&PredefinedMenuItem::separator()).ok()?;
    menu.append(&exit).ok()?;
    let (rgba, w, h) = icon_rgba(32);
    let icon = tray_icon::Icon::from_rgba(rgba, w, h).ok()?;
    let tray = TrayIconBuilder::new().with_tooltip(format!("{name} — đang chạy")).with_icon(icon).with_menu(Box::new(menu)).with_menu_on_left_click(false).build().ok()?;

    let c1 = ctx.clone();
    let s1 = Arc::clone(&show_req);
    TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
        let open = matches!(e, TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } | TrayIconEvent::DoubleClick { button: MouseButton::Left, .. });
        if open {
            s1.store(true, Ordering::SeqCst);
            c1.request_repaint();
        }
    }));
    let c2 = ctx.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| {
        if e.id.0 == "open" {
            show_req.store(true, Ordering::SeqCst);
        } else if e.id.0 == "quit" {
            quit.store(true, Ordering::SeqCst);
            c2.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        c2.request_repaint();
    })));
    Some(tray)
}

fn dot(ok: bool) -> RichText {
    RichText::new("●").color(if ok { ok_c() } else { warn_c() })
}

fn bold() -> egui::FontFamily {
    if skin() { hudf() } else { egui::FontFamily::Name("bold".into()) }
}
/// Font HUD (Bahnschrift, du dau tieng Viet)
fn hudf() -> egui::FontFamily {
    egui::FontFamily::Name(tok::FONT.into())
}

/// Nen nut co mau: trong HUD thanh kinh mo (nhin thay luoi phia sau), vien sang cung mau
fn bf(c: Color32) -> Color32 {
    if skin() { Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 60) } else { c }
}
fn bs(c: Color32) -> egui::Stroke {
    if skin() { egui::Stroke::new(1.2, Color32::from_rgba_unmultiplied(c.r().saturating_add(60), c.g().saturating_add(60), c.b().saturating_add(60), 230)) } else { egui::Stroke::NONE }
}

/// Thu tu the trong trang dang ve + tuoi khu lam viec (giay) -> cac the dung len lech pha
static CARD_IX: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static CARD_AGE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

thread_local! {
    /// Hang the dang ve canh nhau: (id, chieu cao trong muc tieu, cao tu nhien lon nhat khung nay)
    static CARD_ROW: std::cell::Cell<Option<(egui::Id, f32, f32)>> = const { std::cell::Cell::new(None) };
}
/// Bat dau 1 hang the canh nhau: cac the trong hang cung cao
fn row_begin(ui: &egui::Ui, salt: &str) {
    let id = egui::Id::unique(("card-row", salt));
    let h = ui.ctx().data(|d| d.get_temp::<f32>(id)).unwrap_or(0.0);
    CARD_ROW.with(|r| r.set(Some((id, h, 0.0))));
}
fn row_end(ui: &egui::Ui) {
    if let Some((id, h, m)) = CARD_ROW.with(|r| r.take()) {
        ui.ctx().data_mut(|d| d.insert_temp(id, m));
        if (m - h).abs() > 0.5 {
            ui.ctx().request_repaint();
        }
    }
}

/// The kieu kinh HUD: nen mo, vien goc vat phat sang, tieu de nho in hoa + duong ke trang tri
fn hud_card(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) -> egui::Response {
    let ix = CARD_IX.fetch_add(1, Ordering::Relaxed);
    let age = f64::from_bits(CARD_AGE.load(Ordering::Relaxed));
    // moi the 1 hieu ung ngau nhien rieng, lech pha nhe
    let k = ((age - ix as f64 * 0.05) / 0.32).clamp(0.0, 1.0) as f32;
    let resp = ui
        .scope(|ui| {
            ui.multiply_opacity(crate::hud::fx_alpha(crate::hud::card_kind(ix), k));
            egui::Frame::new().fill(tok::raised()).inner_margin(egui::Margin { left: fs(18.0) as i8, right: fs(18.0) as i8, top: fs(14.0) as i8, bottom: fs(16.0) as i8 }).show(ui, |ui| {
                ui.set_width(ui.available_width());
                if !title.is_empty() {
                    let r = ui.label(RichText::new(title.to_uppercase()).size(fs(13.0)).family(hudf()).extra_letter_spacing(2.4).color(tok::acc_text())).rect;
                    let (y, x0, x1) = (r.center().y, r.right() + 12.0, ui.max_rect().right());
                    if x1 > x0 + 20.0 {
                        let (ar, ag, ab) = crate::hud::accent();
                        ui.painter().line_segment([egui::pos2(x0, y), egui::pos2(x1 - 10.0, y)], egui::Stroke::new(1.0, hudc(ar, ag, ab, 70)));
                        ui.painter().rect_filled(egui::Rect::from_center_size(egui::pos2(x1 - 4.0, y), egui::vec2(fs(8.0), 2.0)), 0.0, hudc(ar, ag, ab, 230));
                    }
                    ui.add_space(8.0);
                }
                let top = ui.min_rect().top();
                add(ui);
                // trong 1 hang: ghi cao tu nhien, keo cao bang the cao nhat
                if let Some((id, h, m)) = CARD_ROW.with(|r| r.get()) {
                    let natural = ui.min_rect().bottom() - top;
                    CARD_ROW.with(|r| r.set(Some((id, h, m.max(natural)))));
                    // allocate_space tu cong them 1 khoang item_spacing.y
                    let pad = h - natural - ui.spacing().item_spacing.y;
                    if pad > 0.5 {
                        ui.allocate_space(egui::vec2(0.0, pad));
                    }
                }
            })
            .response
        })
        .inner;
    crate::hud::glass_edge(ui.painter(), resp.rect, 1.0);
    crate::hud::card_fx(ui.ctx(), ui.clip_rect(), resp.rect.expand(2.0), k, ix);
    if k < 1.0 {
        ui.ctx().request_repaint();
    }
    resp
}

/// Ty le chu/khoang cach cua trang mo trong HUD, tinh theo chieu ngan man (anh: can theo %, khong theo px,
/// 14/12/2026). 1.0 = HUD 1920x1080; ngoai HUD = 1.0.
static PAGE_S: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x3f80_0000);
pub(super) fn fs(x: f32) -> f32 {
    x * f32::from_bits(PAGE_S.load(Ordering::Relaxed))
}
/// Cot nhan cua form: ~20% be rong khung cha (co gioi han theo ty le chu)
pub(super) fn label_w(ui: &egui::Ui) -> f32 {
    (ui.available_width() * 0.2).clamp(fs(64.0), fs(170.0))
}

/// Dong form: nhan 1 cot (~20% khung), o nhap 1 cot con lai
pub(super) fn frow(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui)) {
    let lw = label_w(ui);
    ui.horizontal_top(|ui| {
        let h = ui.spacing().interact_size.y;
        ui.allocate_ui_with_layout(egui::vec2(lw, h), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_size(egui::vec2(lw, h));
            ui.set_max_width(lw);
            ui.label(RichText::new(label).color(mute_c()));
        });
        add(ui);
    });
}

/// Hang 3 cot co dinh theo ty le: trai (cham + ten) | giua (trang thai, tu xuong dong) | phai (nut, cung rong, can phai).
/// Khong cot nao tran sang cot ben.
pub(super) fn row3(ui: &mut egui::Ui, left: impl FnOnce(&mut egui::Ui), mid: impl FnOnce(&mut egui::Ui), right: impl FnOnce(&mut egui::Ui)) {
    let w = ui.available_width();
    let sp = ui.spacing().item_spacing.x;
    let lw = (w * 0.24).clamp(fs(80.0).min(w * 0.4), w * 0.4);
    let rw = (w * 0.28).clamp(fs(96.0).min(w * 0.4), w * 0.4);
    let mw = (w - lw - rw - 2.0 * sp).max(1.0);
    let h = ui.spacing().interact_size.y;
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(egui::vec2(lw, h), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_width(lw);
            ui.set_max_width(lw);
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            left(ui);
        });
        ui.allocate_ui_with_layout(egui::vec2(mw, h), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_min_width(mw);
            ui.set_max_width(mw);
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            ui.add_space(((h - ui.text_style_height(&egui::TextStyle::Body)) / 2.0).max(0.0));
            mid(ui);
        });
        ui.allocate_ui_with_layout(egui::vec2(rw, h), egui::Layout::top_down(egui::Align::Max), |ui| {
            ui.set_min_width(rw);
            ui.set_max_width(rw);
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            right(ui);
        });
    });
}
/// Nut lap day cot (cac nut trong cung cot rong bang nhau), chu dai thi xuong dong
pub(super) fn wide_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let h = ui.spacing().interact_size.y;
    // chu canh giua; nhan dai qua thi xuong dong (khong tran, khong don sang phai)
    let w = ui.available_width();
    ui.add_sized([w, h], egui::Button::new(egui::RichText::new(text)).wrap_mode(egui::TextWrapMode::Wrap))
}

fn card(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    if skin() {
        hud_card(ui, title, add);
        ui.add_space(14.0);
        return;
    }
    egui::Frame::new().fill(card_c()).stroke(egui::Stroke::new(1.0, border_c())).corner_radius(if skin() { 3.0 } else { 12.0 }).inner_margin(18.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        if !title.is_empty() {
            ui.label(RichText::new(title).size(fs(16.0)).family(bold()));
            ui.add_space(6.0);
        }
        add(ui);
    });
    ui.add_space(12.0);
}

/// Dong "da xong / san sang": trong HUD la cham phat sang + chu, ngoai HUD la "✓ chu"
fn ok_line(ui: &mut egui::Ui, text: &str) {
    if skin() {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(fs(16.0), fs(16.0)), egui::Sense::hover());
            crate::hud::glow_dot(ui.painter(), r.center(), ok_c(), ui.input(|i| i.time));
            if !text.is_empty() {
                ui.label(RichText::new(text).color(ok_c()));
            }
        });
    } else {
        ui.label(RichText::new(if text.is_empty() { "✓".to_string() } else { format!("✓ {text}") }).color(ok_c()));
    }
}

fn chip(ui: &mut egui::Ui, ok: bool, text: &str) {
    if skin() {
        // cham phat sang + chu nho cung mau
        let col = if ok { ok_c() } else { warn_c() };
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(fs(16.0), fs(16.0)), egui::Sense::hover());
            crate::hud::glow_dot(ui.painter(), r.center(), col, ui.input(|i| i.time));
            ui.label(RichText::new(text.to_uppercase()).color(col).small().extra_letter_spacing(1.2));
        });
        return;
    }
    egui::Frame::new().fill(chip_c(ok)).corner_radius(10.0).inner_margin(egui::Margin::symmetric(8, 2)).show(ui, |ui| {
        ui.label(RichText::new(text).color(if ok { ok_c() } else { warn_c() }).small());
    });
}

/// O trang thai o trang Tong quan; bam vao -> mo trang lien quan
/// Chi cho anh chup ngam: cuon trang xuong (DCB_PREVIEW_SCROLL=px). Chay that: giu nguyen, khong ep cuon.
fn pv_sa(sa: egui::ScrollArea) -> egui::ScrollArea {
    match std::env::var("DCB_PREVIEW_SCROLL").ok().and_then(|v| v.parse::<f32>().ok()) {
        Some(y) if preview() => sa.vertical_scroll_offset(y),
        _ => sa,
    }
}

/// Hang tieu de o: trang thai ben phai giu nguyen, tieu de cat "…" trong phan con lai (khong de len nhau)
fn tile_head(ui: &mut egui::Ui, title: RichText, ok: Option<bool>) {
    ui.horizontal(|ui| {
        let chip_w = if ok.is_some() { fs(118.0).min(ui.available_width() * 0.5) } else { 0.0 };
        let tw = (ui.available_width() - chip_w).max(fs(30.0));
        let h = ui.spacing().interact_size.y;
        ui.allocate_ui_with_layout(egui::vec2(tw, h), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_max_width(tw);
            let full = title.text().to_string();
            ui.add(egui::Label::new(title).truncate()).on_hover_text(full);
        });
        if let Some(ok) = ok {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| chip(ui, ok, if ok { "Ổn" } else { "Cần xem" }));
        }
    });
}

fn tile(ui: &mut egui::Ui, title: &str, value: &str, ok: Option<bool>) -> bool {
    if skin() {
        let r = hud_card(ui, "", |ui| {
            tile_head(ui, RichText::new(title.to_uppercase()).small().extra_letter_spacing(1.6).color(mute_c()), ok);
            ui.add(egui::Label::new(RichText::new(value).size(fs(16.0)).family(bold()).color(tok::text())).truncate());
        });
        ui.add_space(10.0);
        return r.interact(egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
    }
    let r = egui::Frame::new().fill(card_c()).stroke(egui::Stroke::new(1.0, border_c())).corner_radius(12.0).inner_margin(16.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        tile_head(ui, RichText::new(title).color(mute_c()), ok);
        ui.add(egui::Label::new(RichText::new(value).size(fs(16.0)).family(bold())).truncate());
    });
    ui.add_space(10.0);
    r.response.interact(egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

fn nav_item(ui: &mut egui::Ui, p: Page, selected: bool, warn: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 36.0), egui::Sense::click());
    let painter = ui.painter();
    if selected {
        painter.rect_filled(rect, 8.0, nav_c());
    } else if resp.hovered() {
        painter.rect_filled(rect, 8.0, hover_c());
    }
    let col = if selected { acc_c() } else { text_c() };
    painter.text(rect.left_center() + egui::vec2(14.0, 0.0), egui::Align2::LEFT_CENTER, p.icon(), egui::FontId::proportional(16.0), col);
    let fam = if selected { bold() } else { egui::FontFamily::Proportional };
    painter.text(rect.left_center() + egui::vec2(42.0, 0.0), egui::Align2::LEFT_CENTER, p.label(), egui::FontId::new(15.0, fam), col);
    if warn {
        painter.circle_filled(rect.right_center() - egui::vec2(14.0, 0.0), 4.0, warn_c());
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        // (thu nghiem) DCB_TICKLOG=1: ghi nhip vong cap nhat de kiem app con chay khi an xuong khay
        if std::env::var("DCB_TICKLOG").as_deref() == Ok("1") {
            static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let n = N.fetch_add(1, Ordering::Relaxed);
            if n % 20 == 0 {
                let _ = std::fs::write(crate::paths::state().join("ticks.txt"), format!("{n} {}", chrono::Local::now().format("%H:%M:%S")));
            }
        }
        if preview() && std::env::var("DCB_PREVIEW_MAIL").is_ok() {
            // ban xem truoc: thu mau de kiem bo cuc o GMAIL / dong FACEBOOK
            self.mail_ui.preview_sample();
            let it = |f: &str, t: &str| (f.to_string(), t.to_string(), String::new());
            *crate::hud::WEB_MAIL.lock().unwrap_or_else(|e| e.into_inner()) = Some(crate::hud::MailInfo {
                checked: true,
                plugin: true,
                authed: Some(true),
                unread: "12".into(),
                items: vec![it("Ngân hàng Vietcombank", "Sao kê tài khoản tháng 12/2026 — vui lòng kiểm tra"), it("Google", "Cảnh báo bảo mật: đăng nhập mới trên Windows"), it("Shopee", "Đơn hàng #2612 đang được giao")],
                snips: vec!["Kính gửi Quý khách, sao kê tháng 12 đã sẵn sàng…".into(); 3],
                links: vec![String::new(); 3],
                at: "22:50".into(),
                err: String::new(),
            });
            *crate::hud::WEB_FB.lock().unwrap_or_else(|e| e.into_inner()) = (Some(true), Some(3));
            let m = std::env::var("DCB_PREVIEW_MSG").ok().and_then(|x| x.parse().ok()).unwrap_or(3u8);
            crate::hud::WEB_MSG.store(m, Ordering::Relaxed);
            match std::env::var("DCB_PREVIEW_MAILPANE").unwrap_or_default().as_str() {
                "ask" => self.msg_ask = true,
                "msync" if self.msync.is_none() => {
                    self.br.login = Some(1);
                    self.br.active = 1;
                    self.msync = Some(MSync { started: std::time::Instant::now(), req: None, last_req: None, hits: 0, st: Some(crate::fbweb::Status { path: "/messages/".into(), pin: true, convs: 0, checkpoint: false }) });
                }
                _ => {}
            }
        }
        if web_on() {
            // khung trinh duyet: dat vi tri theo trang dang ve o khung hinh truoc; trang dong / hop xac nhan -> an
            if !self.br.want && !self.br.created() && browser::profile_dir().exists() && ctx.input(|i| i.time) > 20.0 {
                self.br.want = true; // anh da tung dang nhap: mo ngam de dem chua doc
            }
            // o MANG XA HOI: "gmail" = hop thu kieu HUD; "gmail-login" / "fb-login" = hien khung web de anh dang nhap cho bot
            if let Some(a) = crate::hud::WEB_OPEN.lock().unwrap_or_else(|e| e.into_inner()).take() {
                self.br.want = true;
                self.login_out = false;
                self.msg_ask = a == "fb-ask";
                self.messenger_view = a == "fb-msg" || a == "fb-call";
                self.br.login = match a.as_str() {
                    "gmail-login" => Some(0),
                    "fb-login" | "fb-msg" | "fb-call" => Some(1),
                    _ => None,
                };
                // o FACEBOOK: mo trang tin nhan (dang goi thi giu trang cuoc goi)
                if a == "fb-msg" && !crate::fbweb::CALL_PAGE.load(Ordering::SeqCst) {
                    crate::fbweb::submit("nav", "/messages/");
                }
                if a == "fb-sync" {
                    self.start_msync();
                }
            }
            // trang cuoc goi Messenger vua mo (anh nhan / tu bam goi): HUD dang mo thi hien khung Messenger
            if crate::fbweb::CALL_PAGE.swap(false, Ordering::SeqCst) && self.hud_on {
                self.hud.open = Some(crate::hud::HudPanel::Mail);
                self.br.login = Some(1);
                self.messenger_view = true;
            }
            // khung web chi hien khi khung GMAIL dang mo tren HUD
            if self.hud.open != Some(crate::hud::HudPanel::Mail) {
                self.br.login = None;
            }
            if self.br.login != Some(1) {
                self.messenger_view = false;
            }
            crate::hud::WEB_FB_VIEW.store(self.messenger_view, Ordering::Relaxed);
            if let Some(i) = self.br.login {
                match self.br.state(i).logged_in {
                    Some(false) => self.login_out = true,
                    // vua dang nhap xong -> dong khung web, ve hop thu
                    Some(true) if self.login_out => {
                        self.br.login = None;
                        self.login_out = false;
                        self.br.refresh_inbox();
                        crate::daemon::log(&format!("Trình duyệt: anh đã đăng nhập {} cho bot", browser::SITES[i].name));
                        // vua dang nhap Facebook: hoi anh co dong bo Messenger khong (neu chua chon)
                        if i == 1 && self.cfg.messenger_sync.is_none() {
                            self.msg_ask = true;
                        }
                    }
                    _ => {}
                }
            }
            self.msync_tick();
            self.br.sync(frame, ctx.pixels_per_point());
            // o GMAIL + dong FACEBOOK tren HUD lay tu khung web
            let g = self.br.state(0);
            let wm = self.br.mail.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let logged = g.logged_in == Some(true);
            let mi = crate::hud::MailInfo {
                checked: self.br.created(),
                plugin: true,
                authed: match g.logged_in {
                    Some(true) if wm.at.is_empty() => None,
                    x => x,
                },
                unread: wm.full.or(g.unread).filter(|_| logged).map(|n| n.to_string()).unwrap_or_default(),
                items: wm.rows.iter().map(|m| (m.from.clone(), m.subj.clone(), m.date.clone())).collect(),
                snips: wm.rows.iter().map(|m| m.snip.clone()).collect(),
                links: vec![],
                at: wm.at.clone(),
                // ban tin + danh sach tren trang deu khong doc duoc: bao ro, khong noi "khong co thu"
                err: if wm.full.is_none() && wm.rows.is_empty() && !wm.err.is_empty() { "chưa đọc được danh sách thư".into() } else { String::new() },
            };
            *crate::hud::WEB_MAIL.lock().unwrap_or_else(|e| e.into_inner()) = Some(mi);
            let f = self.br.state(1);
            *crate::hud::WEB_FB.lock().unwrap_or_else(|e| e.into_inner()) = (f.logged_in, f.unread);
            if self.msg_synced.1.is_none_or(|t| t.elapsed().as_secs() >= 5) {
                self.msg_synced = (crate::fbweb::synced().is_some(), Some(std::time::Instant::now()));
            }
            let m = match (self.cfg.messenger_sync, self.msg_synced.0) {
                (None, _) => 0,
                (Some(false), _) => 1,
                (Some(true), false) => 2,
                (Some(true), true) => 3,
            };
            crate::hud::WEB_MSG.store(m, Ordering::Relaxed);
        }
        // Dong cua so = thu xuong khay (tru khi chon Thoat)
        if ctx.input(|i| i.viewport().close_requested()) && !self.quit.load(Ordering::SeqCst) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if self.hud_on {
                self.set_hud(ctx, false);
            }
            set_want_visible(false);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
        let flag = show_flag();
        let from_flag = flag.exists() && std::fs::remove_file(&flag).is_ok();
        let want_show = self.show_req.swap(false, Ordering::SeqCst) || from_flag;
        if want_show {
            self.hide_frames = 0;
            set_want_visible(true);
            // anh tu mo (khay / shortcut / DCB.exe) trong luc HUD con cho game toan man hinh thoat de tu mo lai:
            // bo cho, mo HUD ngay. Khong thi cua so hien ra o trang thai khong-HUD, khong ve gi -> den xi (16/12 12:34).
            if let Some(sv) = self.hud_restore.take() {
                crate::daemon::log("HUD: anh tự mở trong lúc đang chờ game thoát → mở HUD ngay");
                if !preview() {
                    self.open_hud_from_hidden(ctx, Some(sv));
                }
            }
        }
        if self.hide_frames > 0 {
            self.hide_frames -= 1;
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
        // Bo han cua so app cu: cua so hien ra = HUD.
        // Khay, mo DCB.exe, shortcut, KhoiPhuc.cmd (--restore) deu vao HUD; dang khoi phuc vi tri HUD cu thi de restore_hud lo.
        if !preview() && !self.hud_on && self.hud_restore.is_none() && self.hide_frames == 0 && WANT_VISIBLE.load(Ordering::SeqCst) {
            if START_RESTORE.swap(false, Ordering::SeqCst) {
                if let Some(j) = ALL_PAGES.iter().position(|x| *x == Page::Restore) {
                    self.hud.open = Some(crate::hud::HudPanel::Page(j));
                }
            }
            if self.offscreen {
                let sv = self.hud_saved;
                self.open_hud_from_hidden(ctx, sv);
            } else {
                self.set_hud(ctx, true);
            }
        }
        if want_show {
            if self.offscreen {
                self.offscreen = false;
                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(120.0, 60.0)));
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        // HUD dang phu man kieu mem: anh bam vao (cua so co focus) -> chuyen sang toan man hinh that (de tren taskbar)
        if let Some((prev, false)) = self.soft_fs {
            if self.hud_on && ctx.input(|i| i.viewport().focused == Some(true)) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
                ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(true));
                self.soft_fs = Some((prev, true));
            }
        }
        if let Some((prev, t)) = self.focus_back {
            // 6 giay dau sau khi mo lai: Windows trao focus cho HUD thi tra ve ngay (anh dang choi game, cam pop up)
            if t.elapsed() > Duration::from_secs(6) {
                self.focus_back = None;
            } else {
                if crate::hud::give_focus_back(prev) {
                    crate::daemon::log("HUD: mở lại không giành focus (đã trả về cửa sổ anh đang dùng)");
                }
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }
        if !preview() {
            self.restore_hud(ctx);
            // HUD dang mo: nho man hinh dang dung (anh co the keo sang man khac)
            if self.hud_on && self.hud_check_at.elapsed() > Duration::from_secs(2) {
                self.hud_check_at = Instant::now();
                self.save_hud(ctx, true);
            }
        }
        // tu cap nhat trang thai, va de phat hien yeu cau "hien cua so" khi dang an
        ctx.request_repaint_after(Duration::from_millis(500));
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.refresh_cfg();
        let st = self.sh.ui.lock().unwrap().clone();
        let ctx = ui.ctx().clone();
        if self.shown_title != self.bot_name {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(self.bot_name.clone()));
            if let Some(t) = &self.tray {
                let _ = t.set_tooltip(Some(format!("{} — đang chạy", self.bot_name)));
            }
            self.shown_title = self.bot_name.clone();
        }

        // QR -> texture (chi tai lai khi ma doi)
        if st.login_running {
            if let Some(png) = &st.qr_png {
                if self.qr_tex.as_ref().map(|(v, _)| *v) != Some(st.qr_version) {
                    if let Ok(img) = image::load_from_memory_with_format(png, image::ImageFormat::Png) {
                        let rgba = img.to_rgba8();
                        let ci = egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw());
                        self.qr_tex = Some((st.qr_version, ctx.load_texture("qr", ci, egui::TextureOptions::NEAREST)));
                    }
                }
            }
        } else {
            self.qr_tex = None;
        }

        // ---- che do sang / toi (theo lua chon cua anh, mac dinh theo Windows)
        if self.theme_applied != self.cfg.ui_theme {
            ctx.set_theme(match self.cfg.ui_theme.as_str() {
                "light" => egui::ThemePreference::Light,
                "dark" => egui::ThemePreference::Dark,
                _ => egui::ThemePreference::System,
            });
            self.theme_applied = self.cfg.ui_theme.clone();
        }
        DARK.store(ctx.theme() == egui::Theme::Dark, Ordering::Relaxed);

        // ---- HUD toan man hinh (chi khi anh bam nut / F11 luc cua so dang mo)
        if ctx.input(|i| i.key_pressed(egui::Key::F11)) && self.hud_on {
            self.hide_to_tray(&ctx);
        }
        if self.hud_on {
            self.hud.refresh(&self.cfg, &st, &self.bot_name);
            let labels: Vec<&str> = ALL_PAGES.iter().map(|p| p.label()).collect();
            let st2 = st.clone();
            let act = egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(Color32::BLACK))
                .show(ui, |ui| {
                    let out = self.hud.ui(ui, &labels);
                    // trang mo trong HUD: ve dung trang cua app (lam duoc het viec nhu app), khoac mau HUD
                    if let Some((panel, rect)) = out.work {
                        HUD_SKIN.store(true, Ordering::Relaxed);
                        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::top_down(egui::Align::Min)));
                        child.set_clip_rect(rect);
                        child.style_mut().visuals = hud_visuals();
                        // ty le theo man: chu + khoang cach co theo chieu ngan HUD
                        let ps = (self.hud.base() / 15.9).clamp(0.8, 1.8);
                        PAGE_S.store(ps.to_bits(), Ordering::Relaxed);
                        {
                            let st = child.style_mut();
                            for f in st.text_styles.values_mut() {
                                f.size *= ps;
                                // cung font voi cac khung HUD (truoc 16/12 la Segoe UI -> lech kieu chu)
                                if f.family != egui::FontFamily::Monospace {
                                    f.family = hudf();
                                }
                            }
                            // chu thua hon, nut rong hon
                            st.spacing.item_spacing = egui::vec2(10.0, 9.0) * ps;
                            // hover / doi trang thai ~160 ms; giam chuyen dong (Windows) hoac dang choi game: khong hoat canh
                            st.animation_time = if crate::hud::reduce_motion() { 0.0 } else { 0.16 };
                            st.spacing.button_padding = egui::vec2(14.0, 6.0) * ps;
                            st.spacing.interact_size = egui::vec2(40.0, 26.0) * ps;
                            st.spacing.icon_width *= ps;
                            st.spacing.icon_width_inner *= ps;
                            st.spacing.icon_spacing *= ps;
                        }
                        self.pv_work = Some(rect);
                        // khong boi chon chu mo ta; thanh cuon dac, luon thay khi trang dai hon khung (khong "cut" noi dung)
                        child.style_mut().interaction.selectable_labels = false;
                        child.style_mut().spacing.scroll = egui::style::ScrollStyle::solid();
                        child.style_mut().spacing.scroll.bar_width = 8.0;
                        CARD_IX.store(0, Ordering::Relaxed);
                        CARD_AGE.store(if preview() { 99.0f64 } else { self.hud.work_age(ctx.input(|i| i.time)) }.to_bits(), Ordering::Relaxed);
                        child.set_opacity(out.fade);
                        if self.hud.modal() {
                            child.disable(); // hop xac nhan dang mo: khong bam duoc gi phia sau
                        }
                        if panel == crate::hud::HudPanel::Mail {
                            self.web_panel(&mut child);
                        } else if let crate::hud::HudPanel::Page(i) = panel {
                        let pg = ALL_PAGES[i];
                        child.label(RichText::new(pg.subtitle()).color(mute_c()));
                        child.add_space(8.0);
                        // nut trong trang chuyen sang trang khac (vd "Mở" o Tong quan) -> chuyen ngay trong HUD
                        let tab0 = self.tab;
                        self.page_body(&mut child, pg, &st2);
                        if self.tab != tab0 {
                            if is_sub(self.tab) {
                                self.set_sub = self.tab;
                                self.tab = Page::Settings;
                            }
                            if let Some(j) = ALL_PAGES.iter().position(|x| *x == self.tab) {
                                self.hud.open = Some(crate::hud::HudPanel::Page(j));
                            }
                            self.tab = tab0;
                        }
                        } else if let Some(text) = self.hud.panel_ui(&mut child, panel) {
                            // o ra lenh: tin cua anh (nguoi ngoi may), kenh "hud"
                            let res = daemon::owner_from_hud(&self.sh, &text);
                            self.hud.sent(&text, res);
                        }
                        HUD_SKIN.store(false, Ordering::Relaxed);
                        PAGE_S.store(1.0f32.to_bits(), Ordering::Relaxed);
                    }
                    out.action
                })
                .inner;
            match act {
                // khong con cua so app cu: thoat HUD = an xuong khay (bot van chay)
                crate::hud::HudAction::Exit => self.hide_to_tray(&ctx),
                crate::hud::HudAction::Open(i) => self.hud.open = Some(crate::hud::HudPanel::Page(i)),
                crate::hud::HudAction::None => {}
            }
            if preview() {
                self.preview_step(&ctx);
            }
            return;
        }

        // cua so app cu chi con dung cho --preview (chup tung trang); binh thuong cua so luon la HUD
        if !preview() {
            return;
        }
        egui::Panel::left("nav")
            .exact_size(232.0)
            .resizable(false)
            .frame(egui::Frame::new().fill(side_c()).inner_margin(egui::Margin::symmetric(14, 18)).stroke(egui::Stroke::new(1.0, border_c())))
            .show(ui, |ui| self.sidebar(ui, &st));
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(bg_c()).inner_margin(egui::Margin { left: 28, right: 24, top: 22, bottom: 8 }))
            .show(ui, |ui| {
                ui.label(RichText::new(self.tab.label()).size(fs(24.0)).family(bold()));
                ui.label(RichText::new(self.tab.subtitle()).color(mute_c()));
                ui.add_space(12.0);
                let tab = self.tab;
                self.page_body(ui, tab, &st);
            });
        if is_sub(self.tab) {
            self.set_sub = self.tab;
            self.tab = Page::Settings;
        }
        if preview() {
            self.preview_step(&ctx);
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // thoat han DCB: hien lai cac app da an (khong gianh focus) de anh khong "mat" app
        crate::winhide::restore(None);
        let _ = std::fs::remove_file(daemon::daemon_pid_file());
    }
}

impl App {
    /// Noi dung 1 trang — dung chung cho cua so app va khu lam viec trong HUD
    fn page_body(&mut self, ui: &mut egui::Ui, page: Page, st: &daemon::UiState) {
        if is_sub(page) {
            self.set_sub = page;
            return self.page_settings(ui, st);
        }
        match page {
            Page::Overview => self.page_overview(ui, st),
            Page::Settings => self.page_settings(ui, st),
            Page::Zalo => self.page_zalo(ui, st),
            Page::Telegram => self.page_telegram(ui),
            Page::Agents => self.page_agents(ui, st),
            Page::Persona => self.page_persona(ui),
            Page::Knowledge => self.page_kb(ui),
            Page::Behavior => self.page_behavior(ui),
            Page::Windows => self.connections_ui(ui),
            Page::Camera => self.page_camera(ui),
            Page::Backup => self.page_backup(ui),
            Page::Restore => self.restore_ui(ui),
        }
    }

    /// Co cham canh bao cho 1 trang / tab con (thieu buoc thiet lap)
    fn page_warn(&mut self, p: Page, st: &daemon::UiState) -> bool {
        let has_tok = crate::telegram::token_file().exists();
        match p {
            Page::Zalo => !st.connected || self.cfg.owner_uid.is_none(),
            Page::Telegram => has_tok && self.cfg.telegram_owner_id.is_none(),
            Page::Agents => self.cfg.primary_session.is_none(),
            Page::Backup => self.bk.any_failed(),
            Page::Settings => SETTINGS_SUBS.iter().any(|s| self.page_warn(*s, st)),
            _ => false,
        }
    }

    /// Trang "Cai dat bot": hang tab con + noi dung trang cu tuong ung
    fn page_settings(&mut self, ui: &mut egui::Ui, st: &daemon::UiState) {
        if !is_sub(self.set_sub) {
            self.set_sub = Page::Zalo;
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for p in SETTINGS_SUBS {
                let warn = self.page_warn(p, st);
                let txt = if warn { format!("{}  ●", p.label()) } else { p.label().to_string() };
                let on = self.set_sub == p;
                if skin() {
                    // tab kieu HUD: chu in hoa gian, muc dang chon = vien + vach accent duoi (khong to dac)
                    let rt = RichText::new(txt.to_uppercase()).family(hudf()).extra_letter_spacing(1.8).color(if on { tok::text() } else { tok::mute() });
                    let r = ui.add(egui::Button::new(rt).fill(if on { tok::active() } else { Color32::TRANSPARENT }).stroke(egui::Stroke::new(1.0, if on { tok::line(220) } else { tok::line(60) })).corner_radius(1.0));
                    if on {
                        ui.painter().rect_filled(egui::Rect::from_min_max(egui::pos2(r.rect.left(), r.rect.bottom() - 2.0), r.rect.right_bottom()), 0.0, tok::acc());
                    }
                    if r.on_hover_text(p.subtitle()).clicked() {
                        self.set_sub = p;
                    }
                    continue;
                }
                let mut rt = RichText::new(txt);
                if on {
                    rt = rt.family(bold());
                }
                if ui.add(egui::Button::selectable(on, rt)).on_hover_text(p.subtitle()).clicked() {
                    self.set_sub = p;
                }
            }
        });
        ui.add_space(4.0);
        ui.separator();
        ui.label(RichText::new(self.set_sub.subtitle()).color(mute_c()));
        ui.add_space(8.0);
        let sub = self.set_sub;
        ui.push_id(("settings-sub", sub.label()), |ui| match sub {
            Page::Zalo => self.page_zalo(ui, st),
            Page::Telegram => self.page_telegram(ui),
            Page::Agents => self.page_agents(ui, st),
            Page::Persona => self.page_persona(ui),
            Page::Behavior => self.page_behavior(ui),
            Page::Windows => self.connections_ui(ui),
            _ => {}
        });
    }

    fn restore_job(&self, ctx: &egui::Context, mode: u8) {
        let rs = Arc::clone(&self.rs);
        {
            let mut r = rs.lock().unwrap();
            if r.busy {
                return;
            }
            r.busy = true;
            r.started = true;
            if mode != 0 {
                r.log.clear();
            }
        }
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let cfg = Config::load().unwrap_or_default();
            let mut push = |l: String| {
                rs.lock().unwrap().log.push(l);
                ctx.request_repaint();
            };
            let items = match mode {
                1 => crate::restore::install(&cfg, &mut push),
                2 => {
                    match crate::restore::backup(&cfg) {
                        Ok(d) => push(format!("✓ đã sao lưu vào {}", d.display())),
                        Err(e) => push(format!("✗ sao lưu lỗi: {e}")),
                    }
                    crate::restore::check(&cfg)
                }
                _ => crate::restore::check(&cfg),
            };
            let mut r = rs.lock().unwrap();
            r.items = items;
            r.busy = false;
            ctx.request_repaint();
        });
    }

    /// Tab "Khoi phuc": 1 click cai lai moi thu sau khi cai lai Windows / chuyen may
    fn restore_ui(&mut self, ui: &mut egui::Ui) {
        if !self.rs.lock().unwrap().started {
            self.restore_job(ui.ctx(), 0);
        }
        let (items, log, busy) = {
            let r = self.rs.lock().unwrap();
            (r.items.clone(), r.log.clone(), r.busy)
        };
        pv_sa(egui::ScrollArea::vertical().auto_shrink(false)).show(ui, |ui| {
            card(ui, "Khôi phục môi trường (cài lại Windows / chuyển máy)", |ui| {
                ui.label(RichText::new("Kiểm tra và tự cài những gì còn thiếu: Python, bộ công cụ Office, Git, Claude Desktop, Antigravity, agy, cấu hình Primary, tự chạy DCB. Chạy lại bao nhiêu lần cũng được, không xoá hay ghi đè dữ liệu đã có. Bộ cài đặt được sao lưu tự động lên NAS (thư mục setup, có KhoiPhuc.cmd để chép app về máy mới).").color(mute_c()));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(!busy, |ui| {
                        if ui.add(egui::Button::new(RichText::new("Khôi phục tất cả (1 click)").color(on_acc())).fill(bf(acc_c())).stroke(bs(acc_c()))).clicked() {
                            self.restore_job(ui.ctx(), 1);
                        }
                        if ui.button("Kiểm tra lại").clicked() {
                            self.restore_job(ui.ctx(), 0);
                        }
                        if ui.button("Sao lưu lên NAS ngay").clicked() {
                            self.restore_job(ui.ctx(), 2);
                        }
                    });
                });
                if busy {
                    ui.horizontal_wrapped(|ui| {
                        ui.spinner();
                        ui.label(RichText::new("đang chạy… (cài phần mềm có thể mất vài phút, Windows có thể hỏi quyền)").color(mute_c()));
                    });
                }
                ui.add_space(8.0);
                for it in &items {
                    use crate::restore::State;
                    let (mark, col) = match it.state {
                        State::Ok => ("✓", ok_c()),
                        State::Missing => ("✗", warn_c()),
                        State::Manual => ("☞", acc_c()),
                        State::Optional => ("·", mute_c()),
                    };
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(mark).color(col).size(fs(16.0)));
                        ui.label(RichText::new(it.name).family(egui::FontFamily::Name("bold".into())));
                        let d = match it.state {
                            State::Manual => format!("anh làm: {}", it.detail),
                            State::Missing => format!("thiếu — {}", it.detail),
                            _ => it.detail.clone(),
                        };
                        ui.label(RichText::new(d).color(if it.state == State::Ok || it.state == State::Optional { mute_c() } else { col }));
                    });
                }
                if !log.is_empty() {
                    ui.add_space(8.0);
                    ui.separator();
                    for l in &log {
                        ui.label(RichText::new(l).monospace().small());
                    }
                }
            });
        });
    }

    /// Tab "Ket noi": agent nao dang noi voi bot, an/hien cua so cua chung
    fn connections_ui(&mut self, ui: &mut egui::Ui) {
        if self.conn_at.elapsed() > Duration::from_secs(2) {
            self.conn = crate::winhide::status();
            self.agy_jobs = crate::winhide::agy_jobs();
            self.conn_at = Instant::now();
        }
        let primary = match crate::state::primary() {
            crate::state::Primary::Armed => "đang thức chờ tin",
            crate::state::Primary::Busy => "đang xử lý việc",
            crate::state::Primary::Asleep => "đang ngủ (Antigravity trực thay)",
        };
        pv_sa(egui::ScrollArea::vertical().auto_shrink(false)).show(ui, |ui| {
            card(ui, "Agent đang kết nối với bot", |ui| {
                ui.label(RichText::new("Ẩn cửa sổ app agent khỏi màn hình, thanh taskbar và Alt+Tab để khỏi chuyển nhầm khi đang chơi game. App vẫn chạy ngầm và nhận việc bình thường. Bấm \"Hiện cửa sổ\" khi cần mở. Thoát hẳn DCB thì các cửa sổ tự hiện lại.").color(mute_c()));
                ui.add_space(8.0);
                let rows = self.conn.clone();
                for (id, name, running, vis, hid) in rows {
                    let hidden_on = self.cfg.hide_apps.iter().any(|a| a == id);
                    let mut st = if !running { "chưa chạy".to_string() } else if hidden_on { format!("đã ẩn ({hid} cửa sổ)") } else { format!("đang hiện ({vis} cửa sổ)") };
                    if id == "claude-desktop" && running {
                        st.push_str(&format!(" · Primary {primary}"));
                    }
                    if id == "antigravity" && self.agy_jobs > 0 {
                        st.push_str(&format!(" · {} việc đang chạy", self.agy_jobs));
                    }
                    let mut click = false;
                    row3(
                        ui,
                        |ui| {
                            let col = if running { ok_c() } else { mute_c() };
                            let (r, _) = ui.allocate_exact_size(egui::vec2(fs(16.0), fs(16.0)), egui::Sense::hover());
                            if skin() {
                                crate::hud::glow_dot(ui.painter(), r.center(), col, ui.input(|i| i.time));
                            } else {
                                ui.painter().circle_filled(r.center(), fs(4.0), col);
                            }
                            ui.label(RichText::new(name).family(bold()));
                        },
                        |ui| {
                            ui.label(RichText::new(&st).color(mute_c()));
                        },
                        |ui| {
                            // nhan ngan cho vua o (anh 16/12: chu bi chat); giai thich day du khi re chuot
                            click = wide_button(ui, if hidden_on { "Hiện cửa sổ" } else { "Ẩn cửa sổ" })
                                .on_hover_text(if hidden_on { "Hiện lại cửa sổ agent trên màn hình và Alt+Tab" } else { "Ẩn cửa sổ agent khỏi màn hình và Alt+Tab (agent vẫn chạy ngầm)" })
                                .clicked();
                        },
                    );
                    if click {
                        if let Ok(mut c) = Config::load() {
                            if hidden_on {
                                c.hide_apps.retain(|a| a != id);
                                let _ = c.save();
                                crate::winhide::restore(Some(id));
                            } else {
                                c.hide_apps.push(id.to_string());
                                let _ = c.save();
                                crate::winhide::enforce(&c.hide_apps);
                            }
                            self.cfg = c;
                            self.conn_at = Instant::now() - Duration::from_secs(60);
                        }
                    }
                    ui.add_space(fs(4.0));
                }
                row3(
                    ui,
                    |ui| {
                        let (r, _) = ui.allocate_exact_size(egui::vec2(fs(16.0), fs(16.0)), egui::Sense::hover());
                        ui.painter().circle_stroke(r.center(), fs(4.0), egui::Stroke::new(1.0, mute_c()));
                        ui.label(RichText::new("Codex").family(bold()));
                    },
                    |ui| {
                        ui.label(RichText::new("chưa cài — tính sau").color(mute_c()));
                    },
                    |_| {},
                );
            });
        });
    }
}


/// Kiem bo cuc trang mo trong HUD tu danh sach widget cua khung truoc: tra ve bao cao (dong dau = so loi)
fn layout_check(ctx: &egui::Context, work: Option<egui::Rect>) -> String {
    // chu ve truc tiep trong the HUD (tieu de, huy hieu): khong la widget nen kiem rieng
    let mut hud_bad = vec![];
    {
        let mut v = crate::hud::LABELS.lock().unwrap_or_else(|e| e.into_inner());
        // HUD xoa danh sach dau moi khung hinh: day la nhan cua khung hinh cuoi
        let last: Vec<(String, egui::Rect)> = v.clone();
        for (i, (na, a)) in last.iter().enumerate() {
            for (nb, b) in &last[i + 1..] {
                let x = a.intersect(*b);
                if x.is_positive() && x.width() > 1.5 && x.height() > 1.5 {
                    hud_bad.push(format!("DE CHU HUD «{na}» vs «{nb}» ({:.0}x{:.0})", x.width(), x.height()));
                }
            }
        }
        v.clear();
    }
    let Some(work) = work else { return format!("{} (khong co trang mo)\n{}\n", hud_bad.len(), hud_bad.join("\n")) };
    let ws: Vec<egui::Rect> = ctx.viewport(|v| {
        v.prev_pass
            .widgets
            .layer_ids()
            .flat_map(|l| v.prev_pass.widgets.get_layer(l).cloned().collect::<Vec<_>>())
            .filter(|w| w.visible && w.rect.is_positive() && work.contains(w.rect.center()) && w.rect.width() < work.width() * 0.98)
            .map(|w| w.rect)
            .collect()
    });
    let mut ws = ws;
    ws.sort_by(|a, b| (a.top(), a.left(), a.width(), a.height()).partial_cmp(&(b.top(), b.left(), b.width(), b.height())).unwrap_or(std::cmp::Ordering::Equal));
    ws.dedup_by(|a, b| (a.min - b.min).length() < 0.5 && (a.max - b.max).length() < 0.5);
    // la = widget khong chua widget nao khac (bo khung/hang chua)
    // (chua lech duoi 1px do lam tron so thuc van tinh la chua)
    let leaf: Vec<egui::Rect> = ws.iter().copied().filter(|a| !ws.iter().any(|b| b != a && a.expand(1.0).contains_rect(*b) && b.area() < a.area())).collect();
    let mut out = vec![];
    for a in &leaf {
        // chu bi bop thanh cot hep (moi dong 1-2 tu): hep ma cao hon 3 dong
        let line = ctx.global_style().text_styles.get(&egui::TextStyle::Body).map(|f| f.size).unwrap_or(14.0) * 1.3;
        if a.width() >= line * 1.2 && a.width() < line * 4.5 && a.height() > line * 3.2 {
            out.push(format!("BOP HEP {:.0},{:.0} {:.0}x{:.0}", a.left(), a.top(), a.width(), a.height()));
        }
        if a.right() > work.right() + 1.0 || a.left() < work.left() - 1.0 {
            out.push(format!("TRAN NGANG {:.0},{:.0} {:.0}x{:.0} (khung {:.0}..{:.0})", a.left(), a.top(), a.width(), a.height(), work.left(), work.right()));
        }
    }
    for (i, a) in leaf.iter().enumerate() {
        for b in &leaf[i + 1..] {
            let x = a.intersect(*b);
            if x.is_positive() && x.width() > 1.5 && x.height() > 1.5 {
                out.push(format!("CHONG {:.0},{:.0} {:.0}x{:.0}  vs  {:.0},{:.0} {:.0}x{:.0}", a.left(), a.top(), a.width(), a.height(), b.left(), b.top(), b.width(), b.height()));
            }
        }
    }
    out.extend(hud_bad);
    format!("{} (widget la: {}, khung {:.0}x{:.0})\n{}\n", out.len(), leaf.len(), work.width(), work.height(), out.join("\n"))
}

/// Danh sach TRANG (cua so app + o trang tren HUD). 15/12: cac trang cai dat cua bot gom vao "Cai dat bot" (tab con)
const ALL_PAGES: [Page; 6] = [Page::Overview, Page::Settings, Page::Knowledge, Page::Camera, Page::Backup, Page::Restore];
/// Tab con cua trang "Cai dat bot" (giu nguyen noi dung tung trang cu)
const SETTINGS_SUBS: [Page; 6] = [Page::Zalo, Page::Telegram, Page::Agents, Page::Persona, Page::Behavior, Page::Windows];

fn is_sub(p: Page) -> bool {
    SETTINGS_SUBS.contains(&p)
}

impl App {
    /// --preview: lan luot tung trang x (sang, toi) -> data/state/preview/<theme>-<n>.png, xong thi thoat
    fn preview_step(&mut self, ctx: &egui::Context) {
        ctx.request_repaint();
        if self.pv_busy.load(Ordering::SeqCst) {
            return;
        }
        let n = ALL_PAGES.len();
        if self.pv_step > n * 2 {
            self.quit.store(true, Ordering::SeqCst);
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        let hud_step = self.pv_step == n * 2;
        let theme = if self.pv_step < n { "light" } else { "dark" };
        let page = ALL_PAGES[self.pv_step % n];
        if hud_step {
            if !self.hud_on {
                self.hud_on = true;
                self.pv_frames = 0;
                return;
            }
        } else if self.cfg.ui_theme != theme || self.tab != page {
            self.set_theme(theme);
            self.tab = page;
            self.pv_frames = 0;
            return;
        }
        self.pv_frames += 1;
        // Sao luu: DCB_PREVIEW_BKEDIT=1 (hoac =drive / =gdrive) mo khung them ban sao luu de chup
        if page == Page::Backup && !hud_step && self.bk.preview_edit() {
            self.pv_frames = 0;
            return;
        }
        // HUD: cho anh tai xong (RAM); DCB_PREVIEW_ZOOM=1 chup luc dang phong to anh
        if self.pv_frames < if hud_step { std::env::var("DCB_PREVIEW_AT").ok().and_then(|v| v.parse().ok()).unwrap_or(240) } else if page == Page::Backup { 150 } else { 12 } {
            if hud_step && self.pv_frames == 200 && std::env::var("DCB_PREVIEW_ZOOM").is_ok() {
                self.hud.preview_zoom();
            }
            if hud_step && self.pv_frames == 200 {
                if std::env::var("DCB_PREVIEW_DONE").is_ok() {
                    self.hud.preview_done();
                }
                if let Some(i) = std::env::var("DCB_PREVIEW_SEL").ok().and_then(|v| v.parse().ok()) {
                    self.hud.preview_select(i);
                }
            }
            return;
        }
        let dir = paths::state().join("preview");
        let _ = std::fs::create_dir_all(&dir);
        let out = if hud_step { dir.join("hud.png") } else { dir.join(format!("{theme}-{}.png", self.pv_step % n + 1)) };
        if hud_step {
            // tu kiem bo cuc: chu/nut/o trong trang khong chong nhau, khong tran khung
            let rep = layout_check(ctx, self.pv_work);
            let _ = std::fs::write(dir.join("layout-check.txt"), rep);
        }
        let busy = Arc::clone(&self.pv_busy);
        busy.store(true, Ordering::SeqCst);
        let c2 = ctx.clone();
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |img| {
            let [w, h] = img.resolution();
            let raw: Vec<u8> = img.pixels().iter().flat_map(|p| p.to_array()).collect();
            let _ = image::save_buffer(&out, &raw, w as u32, h as u32, image::ExtendedColorType::Rgba8);
            busy.store(false, Ordering::SeqCst);
            c2.request_repaint();
        })));
        self.pv_step += 1;
    }

    fn sidebar(&mut self, ui: &mut egui::Ui, st: &daemon::UiState) {
        let ps = state::primary();
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(38.0, 38.0), egui::Sense::hover());
            ui.painter().rect_filled(rect, 10.0, acc_c());
            let initial: String = self.bot_name.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().collect()).unwrap_or_else(|| "D".into());
            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, initial, egui::FontId::new(19.0, bold()), Color32::WHITE);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.add(egui::Label::new(RichText::new(&self.bot_name).size(fs(16.0)).family(bold())).truncate());
                let (ok, txt) = if !st.connected {
                    (false, "Zalo chưa kết nối")
                } else if ps == state::Primary::Asleep {
                    (false, "Primary đang ngủ")
                } else {
                    (true, "Đang hoạt động")
                };
                ui.label(RichText::new(format!("● {txt}")).color(if ok { ok_c() } else { warn_c() }).small());
            });
        });
        ui.add_space(12.0);
        let groups: [(&str, &[Page]); 3] = [
            ("", &[Page::Overview]),
            ("BOT", &[Page::Settings, Page::Knowledge]),
            ("MÁY TÍNH", &[Page::Camera, Page::Backup, Page::Restore]),
        ];
        let cur = match self.cfg.ui_theme.as_str() {
            "light" => "light",
            "dark" => "dark",
            _ => "system",
        };
        let mut pick_t = None;
        let mut go: Option<Page> = None;
        // Chan (giao dien, HUD, an cua so) co dinh o day; menu o giua cuon duoc -> khong bao gio chong chu
        // cua so thap (< ~760px): chan gon 2 hang de menu hien du, khong phai cuon
        let compact = ui.available_height() < 780.0;
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            let hide_hint = "Ẩn cửa sổ: bot vẫn chạy ngầm, mở lại từ biểu tượng ở khay hệ thống";
            let hud_hint = "Chế độ HUD toàn màn hình. Phím tắt F11, Esc để thoát.";
            let mut hide = false;
            let mut hud = false;
            if compact {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let w = ((ui.available_width() - 6.0) / 2.0).max(10.0);
                    hud = ui.add_sized([w, 32.0], egui::Button::new(RichText::new("⛶  HUD").color(on_acc())).fill(bf(acc_c())).stroke(bs(acc_c()))).on_hover_text(hud_hint).clicked();
                    hide = ui.add_sized([w, 32.0], egui::Button::new("Ẩn cửa sổ")).on_hover_text(hide_hint).clicked();
                });
            } else {
                ui.add(egui::Label::new(RichText::new("Đóng hay ẩn cửa sổ thì bot vẫn chạy ngầm (tiến trình DCB, biểu tượng ở khay hệ thống).").color(mute_c()).size(fs(11.5))).wrap());
                hide = ui.add_sized([ui.available_width(), 32.0], egui::Button::new("Ẩn cửa sổ")).on_hover_text(hide_hint).clicked();
                ui.add_space(6.0);
                hud = ui.add_sized([ui.available_width(), 34.0], egui::Button::new(RichText::new("⛶  HUD toàn màn hình").color(on_acc())).truncate().fill(bf(acc_c())).stroke(bs(acc_c()))).on_hover_text(hud_hint).clicked();
            }
            if hide {
                set_want_visible(false);
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Visible(false));
            }
            if hud {
                let c = ui.ctx().clone();
                self.set_hud(&c, true);
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.spacing_mut().button_padding = egui::vec2(2.0, 4.0);
                let w = ((ui.available_width() - 8.0) / 3.0).max(10.0);
                for (k, lbl) in [("system", "Tự động"), ("light", "☀ Sáng"), ("dark", "☾ Tối")] {
                    if ui.add_sized([w, 28.0], egui::Button::selectable(cur == k, lbl).truncate()).on_hover_text(if k == "system" { "Theo chế độ sáng/tối của Windows" } else { "" }).clicked() {
                        pick_t = Some(k);
                    }
                }
            });
            if !compact {
                ui.label(RichText::new("GIAO DIỆN").color(mute_c()).size(fs(11.5)).family(bold()));
            }
            ui.add_space(4.0);
            ui.separator();
            // phan con lai phia tren: menu, cuon khi khong du cao
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                // thanh cuon hien ro (khong an) khi menu dai hon cho trong
                ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
                egui::ScrollArea::vertical().id_salt("nav_scroll").auto_shrink([false, false]).show(ui, |ui| {
                    for (title, pages) in groups {
                        if !title.is_empty() {
                            ui.add_space(if compact { 4.0 } else { 10.0 });
                            ui.label(RichText::new(title).color(mute_c()).size(fs(11.5)).family(bold()));
                        }
                        for &p in pages {
                            let warn = self.page_warn(p, st);
                            if nav_item(ui, p, self.tab == p || (p == Page::Settings && is_sub(self.tab)), warn) {
                                go = Some(p);
                            }
                        }
                    }
                    ui.add_space(6.0);
                });
            });
        });
        if let Some(p) = go {
            self.tab = p;
        }
        if let Some(k) = pick_t {
            self.set_theme(k);
        }
    }

    fn page_overview(&mut self, ui: &mut egui::Ui, st: &daemon::UiState) {
        let tg = crate::telegram::status();
        let has_tok = crate::telegram::token_file().exists();
        let ps = state::primary();
        // NAS: chi kiem 5 giay/lan (HUD ve lai 30 lan/giay, khong do o mang moi khung hinh)
        let brain_ok = {
            static C: std::sync::Mutex<Option<(Instant, bool)>> = std::sync::Mutex::new(None);
            let mut c = C.lock().unwrap();
            match *c {
                Some((t, v)) if t.elapsed() < Duration::from_secs(5) => v,
                _ => {
                    let v = brain::available(&self.cfg);
                    *c = Some((Instant::now(), v));
                    v
                }
            }
        };
        let n_agents = st.agents.iter().filter(|a| a.ready && self.cfg.allowed_agents.contains(&a.id)).count();
        let owner = match (&self.cfg.owner_uid, &self.cfg.owner_name) {
            (Some(_), n) => n.clone().unwrap_or_else(|| "đã ghép".into()),
            _ => "Chưa ghép".into(),
        };
        let tg_txt = if !has_tok {
            "Chưa bật".to_string()
        } else if self.cfg.telegram_owner_id.is_none() {
            "Chưa ghép tài khoản".to_string()
        } else if tg.username.is_empty() {
            if tg.state.is_empty() { "Đang kết nối…".to_string() } else { tg.state.clone() }
        } else {
            format!("@{} · {}", tg.username, if tg.state.is_empty() { "đang kết nối…" } else { tg.state.as_str() })
        };
        let tiles: Vec<(Page, &str, String, Option<bool>)> = vec![
            (Page::Zalo, "Zalo", st.zalo_state.clone(), Some(st.connected)),
            (Page::Zalo, "Nick chính của anh", owner, Some(self.cfg.owner_uid.is_some())),
            (Page::Telegram, "Telegram (dự phòng)", tg_txt, if has_tok { Some(tg.state == "Đã kết nối" && self.cfg.telegram_owner_id.is_some()) } else { None }),
            (Page::Agents, "Primary", ps.label().to_string(), Some(ps != state::Primary::Asleep && self.cfg.primary_session.is_some())),
            (Page::Agents, "Agent được dùng", if st.agents.is_empty() { "Đang dò…".into() } else { format!("{n_agents} agent") }, Some(n_agents > 0)),
            (Page::Restore, "Brain trên NAS", self.cfg.brain_dir.display().to_string(), Some(brain_ok)),
        ];
        let mut go = None;
        pv_sa(egui::ScrollArea::vertical().auto_shrink(false)).show(ui, |ui| {
            let cols = if ui.available_width() > 860.0 { 3 } else { 2 };
            for row in tiles.chunks(cols) {
                ui.columns(cols, |c| {
                    for (i, (p, t, v, ok)) in row.iter().enumerate() {
                        if tile(&mut c[i], t, v, *ok) {
                            go = Some(*p);
                        }
                    }
                });
            }
            ui.add_space(4.0);
            let mut todo: Vec<(bool, String, Page)> = vec![];
            if !st.connected {
                todo.push((true, "Đăng nhập Zalo cho nick bot".into(), Page::Zalo));
            }
            if self.cfg.owner_uid.is_none() {
                todo.push((true, "Ghép nick Zalo chính của anh (chỉ nick này ra lệnh được)".into(), Page::Zalo));
            }
            if self.cfg.primary_session.is_none() {
                todo.push((true, "Dựng phiên Primary trong Claude Desktop (1 lần)".into(), Page::Agents));
            } else if ps == state::Primary::Asleep {
                todo.push((false, "Primary đang ngủ. Task đánh thức sẽ gọi dậy trong vòng 1 giờ; tin đến lúc này Antigravity trực thay.".into(), Page::Agents));
            }
            if !brain_ok {
                todo.push((true, format!("Không truy cập được Brain ({}). Kiểm tra NAS / ổ mạng.", self.cfg.brain_dir.display()), Page::Restore));
            }
            if has_tok && self.cfg.telegram_owner_id.is_none() {
                todo.push((true, "Ghép tài khoản Telegram của anh".into(), Page::Telegram));
            } else if !has_tok {
                todo.push((false, "Tuỳ chọn: bật kênh dự phòng Telegram cho lúc riêng Zalo lỗi".into(), Page::Telegram));
            }
            card(ui, "Việc cần làm", |ui| {
                if todo.iter().all(|t| !t.0) {
                    ok_line(ui, "Bot đã sẵn sàng. Anh ra lệnh qua Zalo như bình thường.");
                }
                for (need, text, p) in &todo {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(if *need { "●" } else { "○" }).color(if *need { warn_c() } else { mute_c() }));
                        ui.label(RichText::new(text).color(if *need { text_c() } else { mute_c() }));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Mở").clicked() {
                                go = Some(*p);
                            }
                        });
                    });
                }
            });
            card(ui, "Group bot được đọc", |ui| {
                if self.cfg.groups_allowed.is_empty() {
                    ui.label(RichText::new("Chưa có. Nhắn /groups cho bot trên Zalo để chọn.").color(mute_c()));
                } else {
                    ui.horizontal_wrapped(|ui| {
                        for g in &self.cfg.groups_allowed {
                            egui::Frame::new().fill(hover_c()).corner_radius(10.0).inner_margin(egui::Margin::symmetric(10, 4)).show(ui, |ui| {
                                ui.label(&g.name);
                            });
                        }
                    });
                    ui.label(RichText::new(format!("Lưu lịch sử {} ngày. Đổi danh sách: nhắn /groups cho bot.", self.cfg.group_retention_days)).color(mute_c()).small());
                }
            });
        });
        if let Some(p) = go {
            self.tab = p;
        }
    }

    fn page_zalo(&mut self, ui: &mut egui::Ui, st: &daemon::UiState) {
        pv_sa(egui::ScrollArea::vertical().auto_shrink(false)).show(ui, |ui| {
            let wide = ui.available_width() > 860.0;
            if wide {
                row_begin(ui, "zalo");
                ui.columns(2, |cols| {
                    self.zalo_login_card(&mut cols[0], st);
                    self.zalo_owner_card(&mut cols[1]);
                });
                row_end(ui);
            } else {
                self.zalo_login_card(ui, st);
                self.zalo_owner_card(ui);
            }
        });
    }

    fn zalo_login_card(&mut self, ui: &mut egui::Ui, st: &daemon::UiState) {
        card(ui, "Đăng nhập nick bot", |ui| {

                        ui.horizontal_wrapped(|ui| {
                            ui.label(dot(st.connected));
                            ui.label(&st.zalo_state);
                        });
                        let mut ch = false;
                        frow(ui, "Số nick bot", |ui| {
                            ch = ui.add(egui::TextEdit::singleline(&mut self.phone).hint_text("vd 09xxxxxxxx").desired_width(ui.available_width())).changed();
                        });
                        if ch {
                            self.dirty = true;
                        }
                        let label = if st.connected { "Đăng nhập lại bằng mã QR" } else { "Đăng nhập bằng mã QR" };
                        if ui.add_enabled(!st.login_running && !self.sh.dry_run, egui::Button::new(RichText::new(label).color(on_acc())).fill(bf(acc_c())).stroke(bs(acc_c()))).clicked() {
                            if self.dirty {
                                let _ = self.save_settings();
                            }
                            self.sh.start_login();
                        }
                        if !st.login_status.is_empty() {
                            let bad = st.login_status.starts_with("Đăng nhập chưa xong");
                            ui.label(RichText::new(&st.login_status).color(if bad { warn_c() } else { mute_c() }));
                        }
                        if let Some((_, tex)) = &self.qr_tex {
                            ui.add(egui::Image::new(egui::load::SizedTexture::new(tex.id(), [240.0, 240.0])));
                        }
                        ui.label(RichText::new("Mở app Zalo CỦA SỐ BOT trên điện thoại → Quét mã QR → bấm Xác nhận. Không mở nick bot trên Zalo Web/PC ở nơi khác (bot sẽ bị ngắt kết nối).").color(mute_c()).small());
        });
    }

    fn zalo_owner_card(&mut self, ui: &mut egui::Ui) {
        card(ui, "Nick chính của anh (whitelist)", |ui| {

                        match (&self.cfg.owner_uid, &self.cfg.owner_name) {
                            (Some(uid), name) => {
                                ui.horizontal_wrapped(|ui| {
                                    ok_line(ui, "Đã ghép:");
                                    ui.label(name.clone().unwrap_or_default());
                                    ui.label(RichText::new(format!("(UID {uid})")).color(mute_c()).small());
                                });
                            }
                            _ => {
                                ui.label(RichText::new("Chưa ghép nick chính.").color(warn_c()));
                            }
                        }
                        if ui.add_enabled(self.cfg.owner_uid.is_none(), egui::Button::new("Tạo mã ghép 6 số")).clicked() {
                            daemon::new_pair_code();
                        }
                        if let Some((code, left)) = daemon::current_pair() {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(code.chars().map(|c| format!("{c} ")).collect::<String>()).monospace().size(fs(30.0)).strong());
                                ui.label(RichText::new(format!("còn {}:{:02}", left / 60, left % 60)).color(mute_c()));
                            });
                        }
                        ui.label(RichText::new("Dùng nick Zalo chính nhắn đúng mã này cho nick bot. Mã dùng 1 lần, hết hạn sau 10 phút. Nick khác nhắn bot sẽ bị bỏ qua hoàn toàn.").color(mute_c()).small());
        });
    }

    /// Luu lua chon dong bo Messenger
    fn set_msg_choice(&mut self, on: bool) {
        self.cfg.messenger_sync = Some(on);
        let r = Config::load().and_then(|mut c| {
            c.messenger_sync = Some(on);
            c.save()
        });
        if let Err(e) = r {
            self.msync_msg = Some((format!("Chưa lưu được lựa chọn: {e}"), true));
        }
        crate::daemon::log(&format!("Messenger: anh chọn {}", if on { "ĐỒNG BỘ tin nhắn" } else { "KHÔNG đồng bộ (bot chỉ đọc thông báo)" }));
    }

    /// Mo trang Messenger trong khung Facebook de anh nhap PIN
    fn start_msync(&mut self) {
        if self.br.state(1).logged_in != Some(true) && !preview() {
            self.msync_msg = Some(("Facebook của bot chưa đăng nhập — đăng nhập trước rồi đồng bộ.".into(), true));
            return;
        }
        self.msg_ask = false;
        self.msync_msg = None;
        self.br.want = true;
        self.br.login = Some(1);
        self.br.active = 1;
        self.br.fb_nav("/messages/");
        self.msync = Some(MSync { started: std::time::Instant::now(), req: None, last_req: None, hits: 0, st: None });
        crate::daemon::log("Messenger: mở trang Messenger để anh nhập PIN (bot không nhập / đọc PIN)");
    }

    fn stop_msync(&mut self, msg: &str, err: bool) {
        if self.msync.take().is_some() {
            self.br.fb_nav("/");
            if self.br.login == Some(1) {
                self.br.login = None;
            }
            self.msync_msg = Some((msg.into(), err));
            crate::daemon::log(&format!("Messenger: {msg}"));
        }
    }

    /// Theo doi trang Messenger: o PIN con hien? danh sach tin nhan da hien? (moi 2.5 giay, chi dem)
    fn msync_tick(&mut self) {
        let Some(m) = self.msync.as_mut() else { return };
        if preview() {
            return;
        }
        if self.br.login != Some(1) {
            return self.stop_msync("Đã đóng khung — chưa đồng bộ Messenger.", false);
        }
        if m.started.elapsed().as_secs() > 15 * 60 {
            return self.stop_msync("Quá 15 phút chưa thấy danh sách tin nhắn — đã dừng đồng bộ. Anh bấm ô FACEBOOK để thử lại.", true);
        }
        if let Some(id) = m.req {
            let Some(r) = crate::fbweb::result(id) else { return };
            m.req = None;
            let Ok(v) = r else { return };
            let s = crate::fbweb::status_from(&v);
            m.hits = if crate::fbweb::looks_synced(&s) { m.hits + 1 } else { 0 };
            let (cp, done) = (s.checkpoint, m.hits >= 2);
            m.st = Some(s);
            if cp {
                crate::paths::log_line("security.log", "Facebook: thấy dấu hiệu checkpoint / khoá tài khoản — dừng mọi tính năng Facebook");
                return self.stop_msync("Facebook báo kiểm tra bảo mật / khoá tài khoản — đã DỪNG. Anh xử lý trong trình duyệt của anh trước.", true);
            }
            if done {
                crate::fbweb::set_synced(true);
                self.msg_synced = (true, Some(std::time::Instant::now()));
                return self.stop_msync("MESSENGER: ĐÃ ĐỒNG BỘ.", false);
            }
        } else if m.last_req.is_none_or(|t| t.elapsed().as_millis() >= 2500) {
            m.last_req = Some(std::time::Instant::now());
            m.req = Some(crate::fbweb::submit("status", ""));
        }
    }

    /// "Dong bo tin nhan Messenger?" — Co / Khong (doi lai trong Hanh vi bot)
    fn msg_ask_ui(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        ui.label(RichText::new("ĐỒNG BỘ TIN NHẮN MESSENGER?").family(bold()).size(fs(17.0)).color(acc_c()));
        ui.add_space(6.0);
        ui.label(RichText::new("CÓ: khung Facebook của bot mở trang Messenger để anh tự nhập mã PIN (tài khoản không có PIN thì đồng bộ luôn). Bot không nhập, không đọc, không lưu PIN. Đồng bộ xong khung tự đóng.").color(text_c()));
        ui.add_space(4.0);
        ui.label(RichText::new("KHÔNG: bot chỉ đọc số thông báo Facebook, không mở Messenger.").color(text_c()));
        ui.add_space(4.0);
        ui.label(RichText::new("Đổi lại sau trong trang Hành vi bot → Mạng xã hội. Chế độ bận (bot trả lời thay anh trên Facebook) cần Messenger đã đồng bộ.").color(mute_c()).size(fs(12.5)));
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let fill = ui.visuals().selection.bg_fill;
            if ui.add(egui::Button::new(RichText::new("CÓ — ĐỒNG BỘ").family(bold()).color(on_acc())).fill(fill)).clicked() {
                self.set_msg_choice(true);
                self.start_msync();
            }
            if ui.button(RichText::new("KHÔNG").family(bold())).clicked() {
                self.set_msg_choice(false);
                self.msg_ask = false;
                self.msync_msg = Some(("Đã ghi: bot chỉ đọc thông báo Facebook.".into(), false));
            }
            if ui.button(RichText::new("ĐỂ SAU").family(bold())).clicked() {
                self.msg_ask = false;
            }
        });
        if let Some((m, err)) = &self.msync_msg {
            ui.add_space(6.0);
            ui.label(RichText::new(m).color(if *err { warn_c() } else { mute_c() }));
        }
    }

    /// Khung lon Gmail / Facebook (mo tu o GMAIL tren HUD; khong con trang rieng)
    /// Khung GMAIL tren HUD: hop thu kieu HUD; khung web Google / Facebook chi hien khi anh dang nhap cho bot
    fn web_panel(&mut self, ui: &mut egui::Ui) {
        if self.msg_ask && self.br.login.is_none() {
            return self.msg_ask_ui(ui);
        }
        if self.br.login.is_none() {
            if let Some((m, err)) = self.msync_msg.clone() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(m).family(bold()).color(if err { warn_c() } else { acc_c() }));
                    if ui.small_button("✕").clicked() {
                        self.msync_msg = None;
                    }
                });
            }
            self.mail_ui.ui(ui, &mut self.br);
            if web_on() {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
            }
            return;
        }
        if self.messenger_view && self.msync.is_none() {
            return self.messenger_ui(ui);
        }
        let states = self.br.states.lock().unwrap_or_else(|e| e.into_inner()).clone();
        ui.horizontal_wrapped(|ui| {
            // khung Google (gweb) dung chung dang nhap Gmail: khong can o dang nhap rieng
            for (i, site) in browser::SITES.iter().enumerate().filter(|(_, s)| s.key != "gweb") {
                let st = states.get(i).cloned().unwrap_or_default();
                let badge = match (st.logged_in, st.unread) {
                    (Some(false), _) => " · chưa đăng nhập".to_string(),
                    (_, Some(n)) if n > 0 => format!(" · {n} chưa đọc"),
                    (_, Some(_)) => " · 0 chưa đọc".to_string(),
                    _ => String::new(),
                };
                if ui.selectable_label(self.br.active == i, RichText::new(format!("{}{badge}", site.name)).family(bold())).clicked() {
                    self.br.active = i;
                    self.br.login = Some(i);
                }
                ui.add_space(6.0);
            }
            ui.separator();
            if ui.button("⟳ Tải lại").clicked() {
                self.br.reload();
            }
            if ui.button("⌂ Về trang chính").clicked() {
                self.br.home();
            }
            if ui.button(RichText::new("✓ XONG — VỀ HỘP THƯ").family(bold())).clicked() {
                self.br.login = None;
                self.br.refresh_inbox();
            }
        });
        if let Some(m) = &self.msync {
            let st = match &m.st {
                Some(s) if s.pin => "Đang chờ anh nhập mã PIN…".to_string(),
                Some(s) if s.convs > 0 => format!("Đã thấy danh sách tin nhắn ({} cuộc trò chuyện) — đang xác nhận…", s.convs),
                _ => "Đang mở Messenger…".to_string(),
            };
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("ĐỒNG BỘ MESSENGER").family(bold()).color(acc_c()));
                ui.label(RichText::new(st).color(text_c()));
                if ui.button(RichText::new("HUỶ ĐỒNG BỘ").family(bold())).clicked() {
                    self.stop_msync("Anh huỷ đồng bộ Messenger.", false);
                }
            });
            ui.label(RichText::new("Anh tự nhập mã PIN Messenger trong khung dưới (bot KHÔNG nhập, không đọc, không lưu PIN). Thấy danh sách tin nhắn là bot tự đóng khung.").color(mute_c()).size(fs(12.0)));
        } else {
            ui.label(RichText::new("ĐĂNG NHẬP CHO BOT: anh tự đăng nhập trong khung này (bot không nhập mật khẩu, không đọc cookie / token). Đăng nhập xong khung tự đóng. Không tải file về máy.").color(mute_c()).size(fs(12.0)));
        }
        ui.add_space(6.0);
        let r = ui.available_rect_before_wrap();
        let r = egui::Rect::from_min_max(r.min, egui::pos2(r.max.x, r.max.y.max(r.min.y + 120.0)));
        ui.allocate_rect(r, egui::Sense::hover());
        ui.painter().rect_filled(r, 6.0, card_c());
        let msg = if let Some(e) = &self.br.err {
            e.clone()
        } else if preview() {
            "Khung Gmail / Facebook hiển thị ở đây".into()
        } else {
            "Đang mở trang…".into()
        };
        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, msg, egui::FontId::proportional(fs(14.0)), mute_c());
        if web_on() {
            self.br.want = true;
            if !self.hud.modal() {
                self.br.show_at(r.shrink(1.0));
            }
            // dem chua doc + vi tri khung theo kip khi doi kich thuoc
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(400));
        }
    }

    /// Messenger trong HUD: anh tu doc, nhan, goi trong khung.
    /// Bot KHONG tu nhan / tu goi, mic / cam chi cap khi anh dang nhin khung nay hoac vua bam NHAN.
    fn messenger_ui(&mut self, ui: &mut egui::Ui) {
        let st = self.br.state(1);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("MESSENGER").family(bold()).color(acc_c()));
            if st.logged_in == Some(false) {
                ui.label(RichText::new("· Facebook của bot đang đăng xuất — anh tự đăng nhập trong khung").color(warn_c()));
            }
            ui.add_space(8.0);
            if ui.button("Tin nhắn").clicked() {
                crate::fbweb::submit("nav", "/messages/");
            }
            if ui.button("⟳ Tải lại").clicked() {
                self.br.active = 1;
                self.br.reload();
            }
        });
        ui.label(RichText::new("Gọi thoại / video: anh tự bấm gọi hoặc NHẬN. Mic / cam chỉ mở khi anh đang xem khung này hoặc vừa bấm NHẬN; bot không tự nhận, không tự gọi, không đăng nhập thay anh.").color(mute_c()).size(fs(12.0)));
        ui.add_space(6.0);
        let r = ui.available_rect_before_wrap();
        let r = egui::Rect::from_min_max(r.min, egui::pos2(r.max.x, r.max.y.max(r.min.y + 120.0)));
        ui.allocate_rect(r, egui::Sense::hover());
        ui.painter().rect_filled(r, 0.0, card_c());
        let msg = if let Some(e) = &self.br.err { e.clone() } else if preview() { "Khung Messenger hiển thị ở đây".into() } else { "Đang mở Messenger…".into() };
        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, msg, egui::FontId::proportional(fs(14.0)), mute_c());
        if web_on() {
            self.br.want = true;
            if !self.hud.modal() {
                self.br.show_at(r.shrink(1.0));
            }
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(400));
        }
    }

    fn page_camera(&mut self, ui: &mut egui::Ui) {
        pv_sa(egui::ScrollArea::vertical().auto_shrink(false)).show(ui, |ui| {
            card(ui, "Canh phòng bằng webcam", |ui| {
                let s = crate::sentry::load();
                ui.horizontal_wrapped(|ui| {
                    ui.label(dot(s.on));
                    ui.label(if s.on {
                        format!("Đang canh từ {} · {} lần báo động{}", chrono::DateTime::from_timestamp_millis(s.since_ms).map(|t| t.with_timezone(&chrono::Local).format("%H:%M").to_string()).unwrap_or_default(), s.alerts.len(), if s.cam.is_empty() { String::new() } else { format!(" · {}", s.cam) })
                    } else {
                        "Đang tắt".to_string()
                    });
                });
                if !s.err.is_empty() && s.on {
                    ui.label(RichText::new(format!("⚠ {}", s.err)).color(warn_c()));
                }
                if ui.button(if s.on { "Tắt canh phòng" } else { "Bật canh phòng" }).clicked() && !preview() {
                    if s.on {
                        if let Some(rep) = crate::sentry::turn_off("nút trên máy (trang Camera)") {
                            crate::busy::notify_owner(&format!("Canh phòng: ĐÃ TẮT TỪ MÁY lúc {}. {rep}", chrono::Local::now().format("%H:%M")));
                        }
                    } else if crate::sentry::turn_on(false, "nút trên máy (trang Camera)", "app").is_ok() {
                        crate::busy::notify_owner(&format!("Canh phòng: đã bật từ máy lúc {}. 15 giây nữa em bắt đầu canh bằng webcam.", chrono::Local::now().format("%H:%M")));
                    }
                }
                ui.label(RichText::new("Có chuyển động: gửi ngay 3 ảnh + clip 10 giây về Zalo (Telegram dự phòng), lưu trên máy và chép lên NAS. Bật/tắt từ máy luôn báo anh qua Zalo. Anh nhắn \"bật canh phòng\" / \"tắt canh phòng\" cũng được.").color(mute_c()).small());
            });
            // giong canh bao
            card(ui, "Giọng cảnh báo khi báo động", |ui| {
                if self.sv_edit.is_none() {
                    let c = Config::load().unwrap_or_default();
                    self.sv_edit = Some((c.sentry_voice, crate::sentry_voice::text(&c)));
                }
                let (on, txt) = self.sv_edit.as_mut().expect("sv_edit");
                ui.checkbox(on, "Có chuyển động thì loa máy đọc to câu dưới đây (đọc 3 lần, tối đa 30 giây)");
                ui.add(egui::TextEdit::multiline(txt).desired_rows(2).desired_width(f32::INFINITY));
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Lưu").clicked() && !preview() {
                        let (on, txt) = self.sv_edit.clone().expect("sv_edit");
                        self.sv_msg = match Config::load().and_then(|mut c| {
                            c.sentry_voice = on;
                            c.sentry_voice_text = if txt.trim() == crate::sentry_voice::DEFAULT_TEXT { String::new() } else { txt.trim().to_string() };
                            c.save()
                        }) {
                            Ok(()) => "Đã lưu. Đổi câu thì lần bật canh phòng tới em tạo lại giọng đọc.".into(),
                            Err(e) => format!("Lỗi lưu: {e:#}"),
                        };
                    }
                    if ui.button("Câu mặc định").clicked() {
                        if let Some(e) = self.sv_edit.as_mut() {
                            e.1 = crate::sentry_voice::DEFAULT_TEXT.into();
                        }
                    }
                    if ui.button("Nghe thử").on_hover_text("Đọc 1 lần câu đã lưu, giữ nguyên âm lượng").clicked() && !preview() {
                        crate::sentry_voice::test_play();
                        self.sv_msg = "Đang đọc thử (lần đầu cần vài giây để tạo giọng)…".into();
                    }
                    if crate::sentry_voice::is_speaking() && ui.button("Tắt giọng").clicked() {
                        crate::sentry_voice::silence("nút trong app (trang Camera)");
                    }
                });
                if !self.sv_msg.is_empty() {
                    ui.label(RichText::new(&self.sv_msg).color(mute_c()).small());
                }
                ui.label(RichText::new("Chỉ cho canh phòng bằng webcam. Báo động thật: máy đang tắt tiếng thì tạm bật tiếng và chỉnh loa lên ít nhất 85%, đọc xong trả về như cũ. Tối thiểu 1 phút mới đọc lại. Tắt ngay: nút SENTRY trên HUD, nút TẮT GIỌNG trong cửa sổ canh phòng, hoặc tắt canh phòng.").color(mute_c()).small());
            });
            card(ui, "Cửa sổ xem", |ui| {
                ui.horizontal_wrapped(|ui| {
                    for (kind, lbl, tip) in [
                        ("cams", "Mở cửa sổ cam Ezviz", "Các góc xem cam Ezviz (cam 2 mắt xếp 2 góc ở hàng dưới), ảnh chụp tự làm mới mỗi 30 giây"),
                        ("sentry", "Mở cửa sổ canh phòng (webcam)", "Webcam trực tiếp + ô đang có chuyển động; canh phòng tắt thì chỉ xem, không báo động"),
                    ] {
                        let open = crate::gui::views::is_open(kind);
                        if ui.add_enabled(!open, egui::Button::new(if open { format!("{lbl} (đang mở)") } else { lbl.to_string() })).on_hover_text(tip).clicked() && !preview() {
                            if let Err(e) = crate::gui::views::launch(kind, false) {
                                self.ez_view_err = e.to_string();
                            }
                        }
                    }
                });
                if !self.ez_view_err.is_empty() {
                    ui.label(RichText::new(&self.ez_view_err).color(warn_c()));
                }
                ui.label(RichText::new("Mỗi cửa sổ là một cửa sổ riêng, đóng là dừng chụp / tắt webcam. Mở cửa sổ canh phòng là bật webcam (đèn webcam sáng).").color(mute_c()).small());
            });
            card(ui, "Camera Ezviz", |ui| {
                if !crate::ezviz::installed() {
                    ui.label(RichText::new(format!("Chưa có bộ Ezviz ({}). Trang Khôi phục sẽ cài lại.", crate::paths::root().join("tools").join("ezviz").display())).color(warn_c()));
                    return;
                }
                let (busy, msg, wait_code) = crate::ezviz::login_state();
                let cur = crate::ezviz::load();
                let logged = cur.as_ref().is_some_and(|c| c.ok);
                if logged && !wait_code && !busy && !self.ez_auto && !preview() {
                    // tu lay danh sach 1 lan: anh thay ngay "Da ket noi · N camera" (khong phai bam)
                    self.ez_auto = true;
                    let out = Arc::clone(&self.ez_cams);
                    *out.lock().unwrap_or_else(|e| e.into_inner()) = "Đang lấy danh sách…".into();
                    std::thread::spawn(move || {
                        let t = cams_text(crate::ezviz::list());
                        *out.lock().unwrap_or_else(|e| e.into_inner()) = t;
                    });
                }
                if logged && !wait_code {
                    ui.horizontal_wrapped(|ui| {
                        ok_line(ui, "Đã đăng nhập:");
                        ui.label(crate::ezviz::account_masked().unwrap_or_default());
                        if cur.as_ref().is_some_and(|c| !c.verify_code.is_empty()) {
                            ui.label(RichText::new("· có mã tem cam").color(mute_c()));
                        }
                    });
                    ui.horizontal(|ui| {
                        if ui.add_enabled(!busy, egui::Button::new("Xem danh sách camera")).clicked() && !preview() {
                            let out = Arc::clone(&self.ez_cams);
                            *out.lock().unwrap_or_else(|e| e.into_inner()) = "Đang lấy danh sách…".into();
                            std::thread::spawn(move || {
                                let t = cams_text(crate::ezviz::list());
                                *out.lock().unwrap_or_else(|e| e.into_inner()) = t;
                            });
                        }
                        const CF: &str = "Bấm lần nữa để xoá";
                        if ui.button(if self.ez_forget { CF } else { "Xoá tài khoản khỏi máy" }).clicked() {
                            if self.ez_forget {
                                crate::ezviz::forget();
                                self.ez_forget = false;
                                self.ez_cams.lock().unwrap_or_else(|e| e.into_inner()).clear();
                            } else {
                                self.ez_forget = true;
                            }
                        }
                    });
                    let cams = self.ez_cams.lock().unwrap_or_else(|e| e.into_inner()).clone();
                    if !cams.is_empty() {
                        ui.label(cams.as_str());
                    }
                    if cams.contains("ảnh bị mã hoá") && cur.as_ref().is_some_and(|c| c.verify_code.is_empty()) {
                        ui.label(RichText::new(format!("Cam có dấu \"ảnh bị mã hoá\": {} (hoặc điền mã trên tem cam).", crate::ezviz::ENCRYPT_HINT)).color(warn_c()).small());
                    }
                } else {
                    // anh 15/12: tai khoan Ezviz cua anh dang nhap bang Google -> khong co mat khau
                    ui.label(RichText::new("Chỉ dùng được tài khoản Ezviz đăng nhập bằng email/số điện thoại + mật khẩu. Tài khoản đăng nhập bằng Google, Apple, Facebook hay TikTok không dùng được (không có mật khẩu): tạo một tài khoản Ezviz phụ bằng email + mật khẩu, rồi trong app Ezviz chia sẻ cam sang tài khoản đó.").color(warn_c()).small());
                    ui.add_space(6.0);
                    egui::Grid::new("ezviz-login").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                        ui.label("Tài khoản Ezviz");
                        ui.add(egui::TextEdit::singleline(&mut self.ez_acc).hint_text(cur.as_ref().map(|c| c.account.clone()).filter(|a| !a.is_empty()).unwrap_or_else(|| "email hoặc số điện thoại".into())).desired_width(fs(260.0)));
                        ui.end_row();
                        ui.label("Mật khẩu");
                        ui.add(egui::TextEdit::singleline(&mut self.ez_pw).password(true).hint_text(if cur.as_ref().is_some_and(|c| !c.password.is_empty()) { "(đã lưu, để trống nếu không đổi)" } else { "" }).desired_width(fs(260.0)));
                        ui.end_row();
                        ui.label("Mã trên tem cam");
                        ui.add(egui::TextEdit::singleline(&mut self.ez_vc).password(true).hint_text("tuỳ chọn, để trống được").desired_width(fs(260.0)));
                        ui.end_row();
                        ui.label("Nhận mã xác minh qua");
                        ui.horizontal(|ui| {
                            ui.radio_value(&mut self.ez_sms, false, "Email");
                            ui.radio_value(&mut self.ez_sms, true, "SMS");
                        });
                        ui.end_row();
                    });
                    let ch = if self.ez_sms { 1 } else { 3 };
                    if wait_code {
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut self.ez_code).hint_text("mã 4–6 số Ezviz gửi").desired_width(fs(160.0)));
                            if ui.add_enabled(!busy && !self.ez_code.trim().is_empty(), egui::Button::new("Xác nhận mã")).clicked() {
                                crate::ezviz::start_login(&self.ez_acc, &self.ez_pw, &self.ez_code, ch, &self.ez_vc);
                                self.ez_code.clear();
                                self.ez_pw.clear();
                            }
                            if ui.add_enabled(!busy, egui::Button::new("Gửi lại mã")).clicked() {
                                crate::ezviz::start_login(&self.ez_acc, &self.ez_pw, "", ch, &self.ez_vc);
                            }
                        });
                    } else if ui.add_enabled(!busy, egui::Button::new("Đăng nhập Ezviz")).clicked() && !preview() {
                        crate::ezviz::start_login(&self.ez_acc, &self.ez_pw, "", ch, &self.ez_vc);
                        self.ez_pw.clear();
                    }
                }
                // dang nhap xong thi khong hien lai cau "Dang dang nhap..." (da co dong "Da ket noi · N camera")
                if !msg.is_empty() && !(logged && !busy && !wait_code && msg.starts_with("Đang")) {
                    ui.label(RichText::new(&msg).color(if msg.starts_with("Chưa") { warn_c() } else { mute_c() }));
                }
                ui.label(RichText::new("Tài khoản và mật khẩu chỉ lưu trên máy này (mã hoá theo tài khoản Windows), có trong két sao lưu. Bot không bao giờ hỏi mật khẩu qua Zalo. Lần đầu Ezviz có thể gửi mã xác minh qua email/SMS: anh nhập mã ở đây. Không xem được video trực tiếp — chỉ ảnh chụp và ảnh báo động.").color(mute_c()).small());
            });
        });
    }

    fn page_telegram(&mut self, ui: &mut egui::Ui) {
        pv_sa(egui::ScrollArea::vertical().auto_shrink(false)).show(ui, |ui| {
            card(ui, "Kênh dự phòng Telegram", |ui| {

                        let st = crate::telegram::status();
                        let has_tok = crate::telegram::token_file().exists();
                        if has_tok {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(dot(st.state == "Đã kết nối"));
                                let bot = if st.username.is_empty() { String::new() } else { format!(" · bot @{}", st.username) };
                                ui.label(format!("{}{bot}", if st.state.is_empty() { "Đang kết nối…" } else { st.state.as_str() }));
                            });
                            const CONFIRM: &str = "Bấm \"Xoá token\" lần nữa để xác nhận. Xoá rồi Telegram ngừng nhận lệnh.";
                            if ui.small_button("Xoá token").clicked() {
                                if self.tg_msg == CONFIRM {
                                    crate::telegram::clear_token();
                                    self.tg_msg = "Đã xoá token.".into();
                                } else {
                                    self.tg_msg = CONFIRM.into();
                                }
                            }
                        } else {
                            ui.label(RichText::new("Chưa có token. Tạo bot bằng @BotFather trên Telegram rồi dán token vào đây.").color(mute_c()));
                            ui.horizontal(|ui| {
                                ui.add(egui::TextEdit::singleline(&mut self.tg_token_edit).password(true).hint_text("123456789:AA…").desired_width(fs(230.0)));
                                if ui.button("Lưu token").clicked() {
                                    match crate::telegram::save_token(&self.tg_token_edit) {
                                        Ok(()) => self.tg_msg = "Đã lưu token (mã hoá trên máy này).".into(),
                                        Err(e) => self.tg_msg = e.to_string(),
                                    }
                                    self.tg_token_edit.clear();
                                }
                            });
                        }
                        match (&self.cfg.telegram_owner_id, &self.cfg.telegram_owner_name) {
                            (Some(_), name) => {
                                ui.horizontal_wrapped(|ui| {
                                    ok_line(ui, "Đã ghép Telegram:");
                                    ui.label(name.clone().unwrap_or_default());
                                });
                            }
                            _ => {
                                let can = has_tok && self.cfg.owner_uid.is_some();
                                if ui.add_enabled(can, egui::Button::new("Tạo mã ghép Telegram")).clicked() {
                                    crate::telegram::new_pair_code();
                                }
                                if let Some((code, left)) = crate::telegram::current_pair() {
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(code.chars().map(|c| format!("{c} ")).collect::<String>()).monospace().size(fs(30.0)).strong());
                                        ui.label(RichText::new(format!("còn {}:{:02}", left / 60, left % 60)).color(mute_c()));
                                    });
                                    ui.label(RichText::new(format!("Trên Telegram mở bot{}, nhắn: /start {code}", if st.username.is_empty() { String::new() } else { format!(" @{}", st.username) })).color(mute_c()).small());
                                }
                            }
                        }
                        if !self.tg_msg.is_empty() {
                            ui.label(RichText::new(&self.tg_msg).color(mute_c()).small());
                        }
                        ui.label(RichText::new("Chỉ tài khoản Telegram đã ghép mới ra lệnh được. Mất Internet hoàn toàn thì Telegram cũng không dùng được — chỉ giúp khi riêng Zalo lỗi.").color(mute_c()).small());
            });
            let done = crate::telegram::token_file().exists() && self.cfg.telegram_owner_id.is_some();
            card(ui, if done { "" } else { "Cách bật" }, |ui| {
                let steps = |ui: &mut egui::Ui| for (i, t) in [
                    "Trên Telegram mở @BotFather, gửi /newbot, đặt tên và username kết thúc bằng \"bot\". BotFather gửi lại token.",
                    "Dán token vào ô ở trên rồi bấm Lưu token. Không gửi token qua chat cho ai.",
                    "Bấm Tạo mã ghép Telegram, rồi trên Telegram nhắn cho bot: /start và đủ 6 số.",
                    "Tạo lại két sao lưu (trang Sao lưu & khôi phục) để token có trong bản sao lưu.",
                ]
                .iter()
                .enumerate()
                {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(format!("{}.", i + 1)).family(bold()).color(acc_c()));
                        ui.label(*t);
                    });
                };
                if done {
                    ui.collapsing("Cách bật lại từ đầu", steps);
                } else {
                    steps(ui);
                }
            });
        });
    }

    fn page_agents(&mut self, ui: &mut egui::Ui, st: &daemon::UiState) {
        pv_sa(egui::ScrollArea::vertical().auto_shrink(false)).show(ui, |ui| {
            card(ui, "Agent được dùng", |ui| {

                    ui.label(RichText::new("AgentBot dùng các app đã đăng nhập sẵn trong máy, không đăng nhập hộ. Tick để cho phép, chọn 1 agent làm Primary (nhận lệnh từ Zalo và tự giao việc).").color(mute_c()));
                    egui::Grid::new("agents").num_columns(4).spacing([24.0, 10.0]).striped(true).show(ui, |ui| {
                        ui.label(RichText::new("Cho phép").strong());
                        ui.label(RichText::new("Primary").strong());
                        ui.label(RichText::new("Agent").strong());
                        ui.label(RichText::new("Tình trạng").strong());
                        ui.end_row();
                        if st.agents.is_empty() {
                            ui.label(RichText::new("Đang dò…").color(mute_c()));
                            ui.end_row();
                        }
                        for a in &st.agents {
                            let mut on = self.allowed.contains(&a.id);
                            if ui.add_enabled(a.ready, egui::Checkbox::without_text(&mut on)).changed() {
                                self.dirty = true;
                                if on {
                                    self.allowed.push(a.id.clone());
                                } else {
                                    self.allowed.retain(|x| x != &a.id);
                                }
                            }
                            let can_primary = a.ready && a.id != "codex";
                            if ui.add_enabled(can_primary, egui::RadioButton::new(self.primary == a.id, "")).clicked() {
                                self.primary = a.id.clone();
                                self.dirty = true;
                                if !self.allowed.contains(&a.id) {
                                    self.allowed.push(a.id.clone());
                                }
                            }
                            ui.label(&a.name);
                            ui.label(RichText::new(&a.note).color(if a.ready { ok_c() } else { mute_c() }));
                            ui.end_row();
                        }
                    });
                    ui.horizontal(|ui| {
                        if ui.add(egui::Button::new(RichText::new("Lưu").color(on_acc())).fill(bf(acc_c())).stroke(bs(acc_c()))).clicked() {
                            self.save_msg = match self.save_settings() {
                                Ok(()) => "Đã lưu.".into(),
                                Err(e) => format!("Lỗi: {e}"),
                            };
                        }
                        if ui.button("Dò lại").clicked() {
                            let sh = Arc::clone(&self.sh);
                            self.sh.handle.spawn(async move {
                                let a = agents::detect_and_cache().await;
                                sh.ui.lock().unwrap().agents = a;
                            });
                            self.dirty = false;
                        }
                        if self.dirty {
                            ui.label(RichText::new("Có thay đổi chưa lưu").color(warn_c()));
                        } else if !self.save_msg.is_empty() {
                            ui.label(RichText::new(&self.save_msg).color(mute_c()));
                        }
                    });
                    let ps = state::primary();
                    let sess = match &self.cfg.primary_session { Some(s) => format!(" · phiên {s}"), None => " · chưa dựng phiên Primary (xem mục bên dưới)".into() };
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Trạng thái Primary:").color(mute_c()));
                        ui.label(dot(ps != state::Primary::Asleep));
                        ui.label(format!("{}{sess}", ps.label()));
                    });
            });
            let sess = self.cfg.primary_session.clone();
            card(ui, "Dựng phiên Primary trong Claude Desktop (1 lần)", |ui| {
                let setup = |ui: &mut egui::Ui, me: &mut Self| {

                    ui.label("Mở Claude Desktop, tạo phiên mới, tự dán đoạn dưới rồi gửi. Phải là anh gõ trong app thì app mới lưu đúng quyền cho phiên Primary và task đánh thức.");
                    let text = setup_text(&me.cfg);
                    let mut t = text.as_str();
                    ui.add(egui::TextEdit::multiline(&mut t).font(egui::TextStyle::Monospace).desired_width(f32::INFINITY).desired_rows(6));
                    ui.horizontal(|ui| {
                        if ui.add(egui::Button::new(RichText::new("Sao chép đoạn thiết lập").color(on_acc())).fill(bf(acc_c())).stroke(bs(acc_c()))).clicked() {
                            ui.ctx().copy_text(text.clone());
                            me.copied_at = Some(Instant::now());
                        }
                        if me.copied_at.is_some_and(|t| t.elapsed() < Duration::from_secs(4)) {
                            ok_line(ui, "Đã sao chép — dán (Ctrl+V) vào phiên mới trong Claude Desktop");
                        }
                    });
                };
                match sess {
                    Some(id) => {
                        ui.horizontal_wrapped(|ui| {
                            ok_line(ui, "Đã dựng phiên Primary");
                            ui.label(RichText::new(id).color(mute_c()).small());
                        });
                        ui.collapsing("Dựng lại (khi cài lại máy hoặc phiên Primary bị xoá)", |ui| setup(ui, self));
                    }
                    None => setup(ui, self),
                }
            });
        });
    }

    fn page_persona(&mut self, ui: &mut egui::Ui) {
        pv_sa(egui::ScrollArea::vertical().auto_shrink(false)).show(ui, |ui| {
            card(ui, "", |ui| {

                    ui.label(RichText::new("Đặt tên và tính cách tuỳ ý. Lưu trên NAS (brain\\PERSONA.md) nên cài lại Windows không mất. Trên Zalo cũng đổi được: /ten <tên>, /tinhcach <mô tả>, hoặc nói kiểu \"từ giờ nói chuyện vui hơn\".").color(mute_c()));
                    let mut ch = false;
                    frow(ui, "Tên bot", |ui| {
                        ch |= ui.add(egui::TextEdit::singleline(&mut self.name_edit).hint_text(crate::persona::DEFAULT_NAME).desired_width(ui.available_width())).changed();
                    });
                    frow(ui, "Tính cách", |ui| {
                        ch |= ui.add(egui::TextEdit::multiline(&mut self.traits_edit).hint_text("mỗi dòng một ý").desired_width(ui.available_width()).desired_rows(10)).changed();
                    });
                    if ch {
                        self.persona_dirty = true;
                    }
                    frow(ui, "", |ui| {
                        if ui.add(egui::Button::new(RichText::new("Lưu tên và tính cách").color(on_acc())).fill(bf(acc_c())).stroke(bs(acc_c()))).clicked() {
                            self.persona_msg = match self.save_persona() {
                                Ok(()) => "Đã lưu.".into(),
                                Err(e) => format!("Lỗi: {e}"),
                            };
                        }
                        if ui.button("Về mặc định").clicked() {
                            let _ = crate::persona::reset_traits();
                            self.persona_dirty = false;
                            self.cfg_at = Instant::now() - Duration::from_secs(5);
                            self.persona_msg = "Đã về tính cách mặc định.".into();
                        }
                        if self.persona_dirty {
                            ui.label(RichText::new("Có thay đổi chưa lưu").color(warn_c()));
                        } else if !self.persona_msg.is_empty() {
                            ui.label(RichText::new(&self.persona_msg).color(mute_c()));
                        }
                    });
            });
            card(ui, "Kỹ năng đã luyện", |ui| {
                ui.label(RichText::new("Việc bot đã làm thành thạo. Bot tự ghi thêm khi luyện được việc mới; anh muốn sửa thì nhắn bot trên Zalo.").color(mute_c()));
                ui.add_space(4.0);
                if self.skills.is_empty() {
                    ui.label(RichText::new("(chưa có)").color(mute_c()));
                }
                for l in self.skills.lines().filter(|l| !l.trim().is_empty()) {
                    let l = l.trim().trim_start_matches('-').trim();
                    let (topic, rest) = match l.find([':', '—']) {
                        Some(i) => (&l[..i], l[i..].trim_start_matches([':', '—']).trim()),
                        None => (l, ""),
                    };
                    ui.horizontal_wrapped(|ui| {
                        ok_line(ui, "");
                        ui.label(RichText::new(topic.trim()).family(bold()));
                        if !rest.is_empty() {
                            ui.label(RichText::new(rest).color(mute_c()));
                        }
                    });
                }
            });
            card(ui, "Bot đã học được anh thích", |ui| {
                if self.learned.is_empty() {
                    ui.label(RichText::new("(chưa có)").color(mute_c()));
                } else {
                    ui.label(RichText::new(&self.learned).color(mute_c()));
                }
            });
        });
    }

    fn page_behavior(&mut self, ui: &mut egui::Ui) {
        let base = &self.beh_base;
        self.beh_dirty = serde_json::to_string(&self.beh).ok() != serde_json::to_string(base).ok() || self.swear_text != base.swear_replies.join("\n") || self.rude_text != base.rude_replies.join("\n");
        ui.horizontal(|ui| {
            if ui.add_enabled(self.beh_dirty, egui::Button::new(RichText::new("Lưu thay đổi").color(on_acc())).fill(bf(acc_c())).stroke(bs(acc_c()))).clicked() {
                self.beh_msg = match self.save_behavior() {
                    Ok(()) => "✓ Đã lưu. Bot dùng cài đặt mới ngay.".into(),
                    Err(e) => format!("Lỗi: {e}"),
                };
            }
            if ui.add_enabled(self.beh_dirty, egui::Button::new("Huỷ thay đổi")).clicked() {
                let c = self.beh_base.clone();
                self.reset_behavior(&c);
                self.beh_msg.clear();
            }
            if self.beh_dirty {
                ui.label(RichText::new("Có thay đổi chưa lưu").color(warn_c()));
            } else if !self.beh_msg.is_empty() {
                ui.label(RichText::new(&self.beh_msg).color(mute_c()));
            }
        });
        ui.add_space(8.0);
        let mut msg_choice: Option<bool> = None;
        pv_sa(egui::ScrollArea::vertical().auto_shrink(false)).show(ui, |ui| {
            let b = &mut self.beh;
            card(ui, "Phản hồi tin của anh", |ui| {
                ui.horizontal(|ui| {
                    ui.label("Thả reaction ngay khi nhận tin");
                    let reacts = [("off", "Tắt"), ("ok", "OK"), ("like", "Thích"), ("heart", "Tim"), ("haha", "Haha"), ("thanks", "Cảm ơn")];
                    let cur = reacts.iter().find(|r| r.0 == b.ack_react).map(|r| r.1).unwrap_or(b.ack_react.as_str()).to_string();
                    egui::ComboBox::from_id_salt("ack").selected_text(cur).show_ui(ui, |ui| {
                        for (v, l) in reacts {
                            ui.selectable_value(&mut b.ack_react, v.to_string(), l);
                        }
                    });
                });
                ui.checkbox(&mut b.typing, "Hiện \"đang soạn tin…\" khi Primary đang xử lý");
                ui.checkbox(&mut b.forward_dms, "Chuyển cho anh tin riêng người khác nhắn cho nick bot");
                ui.checkbox(&mut b.zalo_reminder, "Tạo thêm \"Nhắc hẹn\" của Zalo cho mỗi lịch (báo thức bằng tin nhắn vẫn chạy)");
            });
            card(ui, "Màu HUD", |ui| {
                ui.checkbox(&mut b.hud_rgb, "Lúc rảnh: màu HUD tự chuyển dần theo vòng RGB (chậm, không chớp)");
                ui.label(RichText::new("Tắt thì lúc rảnh HUD giữ màu xanh. Khi đang làm việc HUD luôn đỏ, việc hệ thống (sao lưu…) luôn vàng — toàn bộ HUD đổi theo.").color(mute_c()).small());
            });
            card(ui, "Thời tiết trên HUD", |ui| {
                if let Some(r) = self.wx_geo.lock().unwrap_or_else(|e| e.into_inner()).take() {
                    self.wx_busy = false;
                    match r {
                        Ok(p) => {
                            self.wx_note = format!("✓ {}{} · {:.4}, {:.4}", p.name, if p.region.is_empty() { String::new() } else { format!(" ({})", p.region) }, p.lat, p.lon);
                            b.weather_city = p.name;
                            b.weather_lat = Some(p.lat);
                            b.weather_lon = Some(p.lon);
                        }
                        Err(e) => self.wx_note = format!("Lỗi: {e}"),
                    }
                }
                if self.wx_busy {
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
                }
                ui.label(RichText::new("Hiện ở góc trên HUD (Open-Meteo, miễn phí). Nhập tên thành phố rồi bấm Tìm để lấy toạ độ. Để trống thì HUD ghi \"chưa chọn thành phố\" và không lấy thời tiết.").color(mute_c()));
                frow(ui, "Thành phố", |ui| {
                    let bw = 64.0;
                    let w = (ui.available_width() - 2.0 * (bw + ui.spacing().item_spacing.x)).max(120.0);
                    if ui.add(egui::TextEdit::singleline(&mut b.weather_city).hint_text("vd Hà Nội, Đà Nẵng, Tokyo").desired_width(w)).changed() {
                        b.weather_lat = None;
                        b.weather_lon = None;
                    }
                    let can = !self.wx_busy && !b.weather_city.trim().is_empty();
                    if ui.add_enabled(can, egui::Button::new(if self.wx_busy { "Đang tìm…" } else { "Tìm" }).min_size(egui::vec2(bw, 0.0))).clicked() {
                        self.wx_busy = true;
                        self.wx_note.clear();
                        let slot = Arc::clone(&self.wx_geo);
                        let name = b.weather_city.clone();
                        std::thread::spawn(move || {
                            let r = crate::weather::geocode(&name).map_err(|e| e.to_string());
                            *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(r);
                        });
                    }
                    if ui.add(egui::Button::new("Tắt").min_size(egui::vec2(bw, 0.0))).clicked() {
                        b.weather_city.clear();
                        b.weather_lat = None;
                        b.weather_lon = None;
                        self.wx_note.clear();
                    }
                });
                frow(ui, "Toạ độ", |ui| {
                    let t = match (b.weather_lat, b.weather_lon) {
                        (Some(a), Some(o)) => format!("{a:.4}, {o:.4}"),
                        _ if b.weather_city.trim().is_empty() => "—".to_string(),
                        _ => "chưa có — bấm Tìm".to_string(),
                    };
                    ui.label(t);
                });
                frow(ui, "Đơn vị", |ui| {
                    ui.radio_value(&mut b.weather_units, "metric".to_string(), "°C, km/h");
                    ui.radio_value(&mut b.weather_units, "imperial".to_string(), "°F, mph");
                });
                if !self.wx_note.is_empty() {
                    frow(ui, "", |ui| {
                        ui.label(RichText::new(&self.wx_note).color(mute_c()));
                    });
                }
            });
            card(ui, "Cập nhật", |ui| {
                if let Some(r) = self.upd_res.lock().unwrap_or_else(|e| e.into_inner()).take() {
                    self.upd_busy = false;
                    paths::log_line("agentbot.log", &format!("kiểm bản mới: {r}"));
                }
                if self.upd_busy {
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
                }
                ui.label(RichText::new(format!("Đang chạy v{}. Bot hỏi GitHub ({}) lúc khởi động và mỗi 6 giờ; có bản mới thì HUD hiện nhãn \"CÓ BẢN MỚI\", bấm vào để xem ghi chú. Bot không tự tải, không tự cài: cập nhật bằng git pull rồi build lại (README, mục \"Cập nhật\").", crate::update::current(), b.update_repo)).color(mute_c()));
                ui.checkbox(&mut b.update_check, "Kiểm bản mới trên GitHub");
                ui.add_enabled(b.update_check, egui::Checkbox::new(&mut b.update_notify_zalo, "Nhắn Zalo cho anh 1 lần cho mỗi bản mới"));
                let st = crate::update::load();
                frow(ui, "Lần kiểm gần nhất", |ui| {
                    let when = (st.checked_at > 0)
                        .then(|| chrono::DateTime::from_timestamp(st.checked_at, 0).map(|t| t.with_timezone(&chrono::Local).format("%H:%M %d/%m").to_string()))
                        .flatten()
                        .unwrap_or_else(|| "chưa kiểm".into());
                    let what = if !st.error.is_empty() {
                        format!("chưa kiểm được: {}", st.error)
                    } else {
                        match &st.latest {
                            Some(r) if crate::update::is_newer(&r.tag, crate::update::current()) => format!("có bản mới {}", r.tag),
                            Some(r) => format!("đang là bản mới nhất ({})", r.tag),
                            None => String::new(),
                        }
                    };
                    ui.label(if what.is_empty() { when } else { format!("{when} · {what}") });
                });
                frow(ui, "", |ui| {
                    if ui.add_enabled(!self.upd_busy, egui::Button::new(if self.upd_busy { "Đang kiểm…" } else { "Kiểm ngay" })).clicked() {
                        self.upd_busy = true;
                        let slot = Arc::clone(&self.upd_res);
                        let cfg = self.cfg.clone();
                        std::thread::spawn(move || {
                            let r = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
                                Ok(rt) => match rt.block_on(crate::update::check_now(&cfg)) {
                                    Ok(Some(r)) => format!("có bản mới {}", r.tag),
                                    Ok(None) => "đang là bản mới nhất".into(),
                                    Err(e) => e,
                                },
                                Err(e) => e.to_string(),
                            };
                            *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(r);
                        });
                    }
                });
            });
            card(ui, "Mạng xã hội", |ui| {
                let cur = self.cfg.messenger_sync;
                let mut on = cur == Some(true);
                if ui.checkbox(&mut on, "Đồng bộ tin nhắn Messenger trong khung Facebook của bot").changed() {
                    msg_choice = Some(on);
                }
                let st = match (cur, crate::fbweb::synced()) {
                    (None, _) => "Chưa chọn — HUD sẽ hỏi khi anh bấm ô FACEBOOK.".to_string(),
                    (Some(false), _) => "Tắt: bot chỉ đọc số thông báo Facebook.".to_string(),
                    (Some(true), Some(at)) => format!("MESSENGER: ĐÃ ĐỒNG BỘ (lúc {at})."),
                    (Some(true), None) => "Bật nhưng chưa đồng bộ — bấm ô FACEBOOK trên HUD để anh nhập PIN.".to_string(),
                };
                ui.label(RichText::new(st).color(mute_c()));
            });
            card(ui, "Báo thức", |ui| {
                ui.label(RichText::new("Khi đến giờ hẹn, bot nhắn liên tục cho tới khi anh trả lời.").color(mute_c()));
                egui::Grid::new("alarm").num_columns(2).spacing([16.0, 10.0]).show(ui, |ui| {
                    ui.label("Giai đoạn đầu: nhắn mỗi");
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut b.alarm_fast_secs).range(10..=3600).suffix(" giây"));
                        ui.label("trong");
                        ui.add(egui::DragValue::new(&mut b.alarm_fast_minutes).range(0..=240).suffix(" phút"));
                    });
                    ui.end_row();
                    ui.label("Sau đó: nhắn mỗi");
                    ui.add(egui::DragValue::new(&mut b.alarm_slow_secs).range(10..=3600).suffix(" giây"));
                    ui.end_row();
                    ui.label("Dừng hẳn sau");
                    ui.add(egui::DragValue::new(&mut b.alarm_max_minutes).range(1..=1440).suffix(" phút"));
                    ui.end_row();
                });
            });
            card(ui, "Trong group", |ui| {
                ui.horizontal(|ui| {
                    ui.label("Giữ lịch sử group để tóm tắt");
                    ui.add(egui::DragValue::new(&mut b.group_retention_days).range(1..=365).suffix(" ngày"));
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label("Người lạ tag bot từ lần thứ");
                    ui.add(egui::DragValue::new(&mut b.rude_after_tags).range(0..=50));
                    ui.label(RichText::new("(trong 30 phút) thì bot chửi. 0 = không bao giờ chửi.").color(mute_c()));
                });
                ui.label(RichText::new("Câu chửi (mỗi dòng 1 câu, chọn ngẫu nhiên; {bot} = tên bot, {owner} = tên anh)").color(mute_c()).small());
                ui.add(egui::TextEdit::multiline(&mut self.rude_text).desired_width(f32::INFINITY).desired_rows(4));
                ui.add_space(4.0);
                ui.checkbox(&mut b.guest_in_groups, "Khách tra cứu tag bot trong group có anh: bot trả lời ngay trong group (chỉ tìm web, trừ chung lượt/ngày của khách)");
                ui.add_space(4.0);
                ui.checkbox(&mut b.group_swear_guard, "Người khác chửi bot trong group: thả reaction giận và trích dẫn nhắc nói năng đàng hoàng");
                ui.label(RichText::new("Câu đáp khi bị chửi (mỗi dòng 1 câu, mỗi lần chọn NGẪU NHIÊN 1 câu chưa dùng với người đó; dùng hết thì chỉ thả reaction, 30 phút sau làm lại). {bot} {owner} {owner_short}").color(mute_c()).small());
                ui.add(egui::TextEdit::multiline(&mut self.swear_text).desired_width(f32::INFINITY).desired_rows(4));
            });
            if self.vdev.as_ref().is_none_or(|v| v.2.elapsed() > Duration::from_secs(10)) {
                self.vdev = Some((crate::voice::input_devices(), crate::voice::output_devices(), Instant::now()));
            }
            let (ins, outs) = self.vdev.as_ref().map(|v| (v.0.clone(), v.1.clone())).unwrap_or_default();
            card(ui, "Giọng nói (Gemini)", |ui| {
                ui.label(RichText::new("Bot chỉ nói bằng giọng Gemini: tin thoại Zalo và nói chuyện trực tiếp trên máy (nút MIC trên HUD hoặc phím tắt). Gemini lỗi / hết hạn mức miễn phí thì gửi chữ thay. Gói miễn phí: Google được dùng nội dung để cải thiện sản phẩm — đừng nói mật khẩu hay chuyện riêng qua giọng.").color(mute_c()));
                frow(ui, "Giọng nói", |ui| {
                    let engines = [("", "Tắt"), ("gemini", "Giọng Gemini")];
                    let cur = engines.iter().find(|e| e.0 == b.voice_engine.trim()).map(|e| e.1).unwrap_or("Tắt").to_string();
                    egui::ComboBox::from_id_salt("voice").width(ui.available_width()).selected_text(cur).show_ui(ui, |ui| {
                        for (v, l) in engines {
                            ui.selectable_value(&mut b.voice_engine, v.to_string(), l);
                        }
                    });
                });
                frow(ui, "Giọng", |ui| {
                    let cur = if b.voice_name.trim().is_empty() { format!("{} (mặc định)", crate::voice::DEFAULT_VOICE) } else { b.voice_name.clone() };
                    egui::ComboBox::from_id_salt("voice-name").width(ui.available_width()).selected_text(cur).show_ui(ui, |ui| {
                        ui.selectable_value(&mut b.voice_name, String::new(), format!("{} (mặc định)", crate::voice::DEFAULT_VOICE));
                        for (n, d) in crate::voice::VOICES {
                            ui.selectable_value(&mut b.voice_name, n.to_string(), format!("{n} — {d}"));
                        }
                    });
                });
                frow(ui, "Tốc độ nói", |ui| {
                    let cur = crate::voice::SPEEDS.iter().find(|s| s.0 == b.voice_speed).map(|s| s.1).unwrap_or("Nhanh");
                    egui::ComboBox::from_id_salt("voice-speed").width(ui.available_width()).selected_text(cur).show_ui(ui, |ui| {
                        for (code, name, _, _) in crate::voice::SPEEDS {
                            ui.selectable_value(&mut b.voice_speed, code.to_string(), name);
                        }
                    });
                });
                frow(ui, "Micro", |ui| {
                    egui::ComboBox::from_id_salt("voice-mode").width(ui.available_width()).selected_text(if b.voice_mic_mode == "ptt" { "Giữ để nói (push-to-talk)" } else { "Bấm bật / bấm tắt (toggle)" }).show_ui(ui, |ui| {
                        ui.selectable_value(&mut b.voice_mic_mode, "toggle".to_string(), "Bấm bật / bấm tắt (toggle)");
                        ui.selectable_value(&mut b.voice_mic_mode, "ptt".to_string(), "Giữ để nói (push-to-talk)");
                    });
                });
                frow(ui, "Tra Google", |ui| {
                    ui.checkbox(&mut b.voice_live_search, "Cho giọng nói tra Google Search (gói miễn phí không cho — chỉ bật khi có gói trả phí)");
                });
                frow(ui, "Phím tắt", |ui| {
                    ui.add(egui::TextEdit::singleline(&mut b.voice_hotkey).hint_text(format!("{} (dùng được cả khi đang ở app khác)", crate::voice::DEFAULT_HOTKEY)).desired_width(ui.available_width()));
                });
                for (label, list, val) in [("Đầu vào (micro)", &ins, &mut b.voice_in), ("Đầu ra (loa)", &outs, &mut b.voice_out)] {
                    frow(ui, label, |ui| {
                        let missing = !val.is_empty() && !list.contains(val);
                        let cur = if val.is_empty() { "Mặc định của Windows".to_string() } else if missing { format!("{val} (đã rút — đang dùng mặc định)") } else { val.clone() };
                        egui::ComboBox::from_id_salt(("voice-dev", label)).width(ui.available_width()).selected_text(cur).show_ui(ui, |ui| {
                            ui.selectable_value(val, String::new(), "Mặc định của Windows");
                            for d in list {
                                ui.selectable_value(val, d.clone(), d);
                            }
                        });
                    });
                }
                let km = Arc::clone(&self.gem_key_msg);
                let set_msg = move |m: Option<(bool, String)>| *km.lock().unwrap_or_else(|e| e.into_inner()) = m;
                frow(ui, "Key Gemini", |ui| {
                    if crate::voice::has_key() {
                        ui.label(RichText::new("đã có (mã hoá trên máy)").color(ok_c()));
                        if ui.button("Kiểm lại").clicked() {
                            set_msg(Some((true, "Đang kiểm key với Google…".into())));
                            let (sm, c) = (set_msg.clone(), ui.ctx().clone());
                            std::thread::spawn(move || {
                                sm(Some(match crate::voice::check_key() {
                                    Ok(()) => (true, "✓ Key hợp lệ".into()),
                                    Err(e) => (false, format!("{e:#}")),
                                }));
                                c.request_repaint();
                            });
                        }
                        if ui.button("Xoá key").clicked() {
                            crate::voice::remove_key();
                            crate::voice::reload();
                            set_msg(Some((true, "Đã xoá key".into())));
                        }
                    } else {
                        let w = (ui.available_width() - fs(90.0)).max(fs(80.0));
                        let r = ui.add(egui::TextEdit::singleline(&mut self.gem_key_edit).password(true).hint_text("dán key từ aistudio.google.com").desired_width(w));
                        if r.changed() {
                            set_msg(None);
                        }
                        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if ui.button("Lưu key").clicked() || enter {
                            match crate::voice::save_key(&self.gem_key_edit) {
                                Ok(()) => {
                                    // chi xoa o khi da luu; roi kiem voi Google o nen
                                    self.gem_key_edit.clear();
                                    crate::voice::reload();
                                    set_msg(Some((true, "Đã lưu key — đang kiểm với Google…".into())));
                                    let (sm, c) = (set_msg.clone(), ui.ctx().clone());
                                    std::thread::spawn(move || {
                                        sm(Some(match crate::voice::check_key() {
                                            Ok(()) => (true, "✓ Đã lưu, key hợp lệ".into()),
                                            Err(e) => (false, format!("Đã lưu nhưng {e:#}")),
                                        }));
                                        c.request_repaint();
                                    });
                                }
                                Err(e) => set_msg(Some((false, format!("Chưa lưu: {e:#}")))),
                            }
                        }
                    }
                });
                if let Some((ok, m)) = self.gem_key_msg.lock().unwrap_or_else(|e| e.into_inner()).clone() {
                    if ok {
                        ok_line(ui, &m);
                    } else {
                        ui.label(RichText::new(m).color(warn_c()));
                    }
                }
                let n = crate::voice::state().note;
                if !n.is_empty() {
                    ui.label(RichText::new(n).color(warn_c()).small());
                }
            });
            card(ui, "Antigravity", |ui| {
                ui.label(RichText::new("Model Antigravity dùng cho từng vai trò. Để đúng tên model trong agy.").color(mute_c()));
                // cung cot nhan / o nhap voi the Giong noi (frow)
                for (label, val, hint) in [
                    ("Trực thay khi Primary ngủ", &mut b.fallback_model, ""),
                    ("Tra cứu / nghiên cứu", &mut b.researcher_model, ""),
                    ("Việc nhanh", &mut b.quick_model, ""),
                    ("Dự án (agy --project)", &mut b.agy_project, "để trống = không gắn dự án"),
                ] {
                    frow(ui, label, |ui| {
                        ui.add(egui::TextEdit::singleline(val).hint_text(hint).desired_width(ui.available_width()));
                    });
                }
            });
        });
        if let Some(on) = msg_choice {
            self.set_msg_choice(on);
            if on && crate::fbweb::synced().is_none() {
                self.msg_ask = false;
            }
        }
    }
}

fn setup_text(cfg: &Config) -> String {
    crate::restore::primary_setup_text(cfg)
}
