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
mod plugins_page;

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

mod app_core;
#[allow(unused_imports)]
pub use app_core::*;
mod widgets;
#[allow(unused_imports)]
pub use widgets::*;
mod app_frame;
#[allow(unused_imports)]
pub use app_frame::*;
mod app_misc;
#[allow(unused_imports)]
pub use app_misc::*;
mod app_pages;
#[allow(unused_imports)]
pub use app_pages::*;
fn ok_c() -> Color32 { if skin() { tok::ok() } else { pick((18, 128, 92), (63, 185, 80)) } }
fn warn_c() -> Color32 { if skin() { tok::warn() } else { pick((181, 71, 8), (240, 136, 62)) } }
/// Chu tren nut chinh (nen accent nhat): token chu chinh cua HUD, ngoai HUD la trang
fn on_acc() -> Color32 { if skin() { tok::text() } else { Color32::WHITE } }
fn err_c() -> Color32 { if skin() { tok::err() } else { pick((200, 40, 40), (240, 90, 80)) } }
fn mute_c() -> Color32 { if skin() { tok::mute() } else { pick((102, 112, 133), (139, 148, 158)) } }
fn acc_c() -> Color32 { if skin() { let (r, g, b) = crate::hud::accent(); hudc(r / 5 * 3, g / 5 * 3, b / 5 * 3, 255) } else { pick((31, 111, 235), (76, 141, 255)) } }
fn text_c() -> Color32 { if skin() { tok::text() } else { pick((29, 36, 51), (230, 237, 243)) } }
fn card_c() -> Color32 { if skin() { tok::raised() } else { pick((255, 255, 255), (28, 33, 40)) } }
fn border_c() -> Color32 { if skin() { tok::line(110) } else { pick((227, 231, 237), (48, 54, 61)) } }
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
/// t113: DCB do watchdog chạy lại (vừa chết bất thường): ẩn hoàn toàn, KHÔNG mở lại HUD
static WATCHDOG: AtomicBool = AtomicBool::new(false);
/// DCB bật trong 5 phút đầu sau khi anh đăng nhập Windows (Startup hoặc watchdog) và hud_on_login: hiện HUD 1 lần
/// (vẫn chờ anh thoát toàn màn hình / game, không lấy focus). Watchdog bật lại giữa phiên: vẫn ngầm.
static LOGIN_START: AtomicBool = AtomicBool::new(false);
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
    // cua so rieng (canh phong): tien trinh rieng, khong daemon (anh 15/12/2026)
    if let Some(i) = args.iter().position(|a| a == "--view") {
        let kind = args.get(i + 1).cloned().unwrap_or_default();
        return views::run(&kind, args.iter().any(|a| a == "--quiet"));
    }
    // t113 watchdog: task Windows chạy `DCB.exe --watchdog` mỗi 2 phút. DCB đang chạy / anh tự thoát / dev đang cài → thoát
    // ngay; DCB đã chết (vd plugin DLL làm sập) → chạy lại NGẦM như --hidden (không cửa sổ, không hộp thoại, không focus)
    let watchdog = args.iter().any(|a| a == "--watchdog");
    if watchdog {
        paths::ensure_all()?;
        let busy = std::fs::metadata(paths::state().join("system-busy.txt")).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|e| e.as_secs() < 600);
        if daemon::running_instance().is_some() || quit_flag().exists() || busy {
            return Ok(());
        }
        paths::log_line("agentbot.log", "watchdog: DCB không chạy (không phải anh tự thoát) → khởi động lại ngầm");
        paths::log_line("security.log", "watchdog: DCB đã dừng bất thường, khởi động lại ngầm");
        WATCHDOG.store(true, Ordering::SeqCst);
    }
    let hidden = watchdog || std::env::args().any(|a| a == "--hidden");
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
        message_box(&format!("AgentBot đang chạy ở chế độ dòng lệnh (PID {pid}). Tắt tiến trình đó trước khi mở HUD."));
        return Ok(());
    }
    let _ = std::fs::remove_file(quit_flag());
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
    if hidden && cfg.hud_on_login && !preview() && crate::hud::just_logged_in() {
        LOGIN_START.store(true, Ordering::SeqCst);
        paths::log_line("agentbot.log", &format!("vừa đăng nhập Windows ({}) → sẽ hiện HUD khi anh không ở toàn màn hình", if watchdog { "watchdog bật" } else { "Startup bật" }));
    }
    let visible = !hidden;
    WANT_VISIBLE.store(visible && !preview(), Ordering::SeqCst);
    if hidden {
        std::thread::spawn(keep_hidden);
    }

    let (rgba, w, h) = icon_rgba(64);
    set_app_id();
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
    crate::plugins::clear_call_markers();
    let _ = std::fs::remove_file(daemon::daemon_pid_file());
    drop(rt);
    r.map_err(|e| anyhow::anyhow!("{e}"))
}

/// Có file này = anh tự bấm "Thoát hẳn": watchdog để yên (xoá khi DCB chạy lại)
pub fn quit_flag() -> std::path::PathBuf {
    paths::state().join("dcb-quit.flag")
}

fn message_box(text: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONINFORMATION, MB_OK};
    // chay an (khoi dong cung Windows / restart ngam) hoac xem truoc: KHONG BAO GIO hien hop thoai (anh dang choi game) -> chi ghi log
    if preview() || std::env::args().any(|a| a == "--hidden" || a == "--watchdog") {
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
/// T137V5: AppUserModelID co dinh truoc khi tao cua so -> taskbar luon gom dung 1 nut DCB, dung icon
pub(crate) fn set_app_id() {
    // SAFETY: goi 1 lan luc khoi dong, chuoi hang so
    unsafe {
        let _ = windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(windows::core::w!("DCB.HUD"));
    }
}

/// T137V5: ban xem truoc / chup thu: cua so cua tien trinh nay khong co nut taskbar, du chi 1 khung hinh.
/// winit tinh lai kieu cua so (them WS_EX_APPWINDOW) moi lan doi co hien/vi tri, nen dat 1 lan la mat:
/// subclass chan WM_STYLECHANGING, luon ep WS_EX_TOOLWINDOW va bo WS_EX_APPWINDOW. Goi khi cua so con an.
pub(crate) fn tool_window_own() {
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowLongPtrW, GetWindowThreadProcessId, SetWindowLongPtrW, GWL_EXSTYLE, STYLESTRUCT, WM_STYLECHANGING, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW};
    unsafe extern "system" fn sub(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _id: usize, _data: usize) -> LRESULT {
        // SAFETY: lp tro toi STYLESTRUCT hop le trong WM_STYLECHANGING
        unsafe {
            if msg == WM_STYLECHANGING && wp as isize as i32 == GWL_EXSTYLE && lp != 0 {
                let ss = lp as *mut STYLESTRUCT;
                (*ss).styleNew = ((*ss).styleNew | WS_EX_TOOLWINDOW) & !WS_EX_APPWINDOW;
            }
            DefSubclassProc(h, msg, wp, lp)
        }
    }
    unsafe extern "system" fn each(h: HWND, _: LPARAM) -> BOOL {
        let mut pid = 0u32;
        // SAFETY: h do EnumWindows dua; chi dong vao cua so cua chinh tien trinh nay
        unsafe {
            GetWindowThreadProcessId(h, &mut pid);
            if pid == std::process::id() {
                SetWindowSubclass(h, Some(sub), 0x7137, 0);
                let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
                SetWindowLongPtrW(h, GWL_EXSTYLE, (ex | WS_EX_TOOLWINDOW as isize) & !(WS_EX_APPWINDOW as isize));
            }
        }
        1
    }
    // SAFETY: callback chi doc/ghi kieu cua so cua chinh tien trinh nay
    unsafe {
        EnumWindows(Some(each), 0);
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
    /// loi mo cua so xem (trang Camera)
    ez_view_err: String,
    /// giong canh bao canh phong: (bat?, cau) dang sua + thong bao luu
    sv_edit: Option<(bool, String)>,
    sv_msg: String,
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
    wx_geo: Arc<std::sync::Mutex<Option<Result<WxPlace, String>>>>,
    wx_busy: bool,
    wx_note: String,
    /// cau hinh luc bat dau sua (so sanh de biet co thay doi chua luu)
    beh_base: Config,
    beh_dirty: bool,
    beh_msg: String,
    swear_text: String,
    rude_text: String,
    /// man hinh HUD toan man hinh (nut / F11; Esc thoat)
    hud_on: bool,
    hud: crate::hud::Hud,
    eye_ov: crate::hud::EyeOverlay,
    /// HUD dang mo luc DCB dung lan truoc -> mo lai (cho khi anh khong choi game toan man hinh)
    hud_restore: Option<crate::hud::Saved>,
    /// da hien cua so tren man hinh cu, cho bat toan man hinh
    hud_restore_shown: bool,
    hud_check_at: Instant,
    hud_saved: Option<crate::hud::Saved>,
    /// --preview: buoc dang chup, so khung hinh da cho, anh dang luu
    pv_step: usize,
    pv_frames: u32,
    /// lúc bắt đầu chụp trang hiện tại (preview chờ đủ thời gian để khung HUD mở hết)
    pv_t0: Option<std::time::Instant>,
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
    pl: plugins_page::PlUi,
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
    /// trang gop cac cai dat cua bot (anh 15/12/2026: "Gom phan Setting ve Bot lai lam 1")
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
    /// t113: plugin DLL (anh 19/12/2026)
    Plugins,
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
            Page::Camera => "Canh phòng",
            Page::Backup => "Sao lưu",
            Page::Restore => "Khôi phục",
            Page::Plugins => "Plugin",
        }
    }
    fn subtitle(self) -> &'static str {
        match self {
            Page::Overview => "Tình trạng bot và những việc còn cần làm.",
            Page::Settings => "Mọi cài đặt của bot trong 1 trang: Zalo, Telegram, agent & Primary, tên & tính cách, hành vi, cửa sổ agent.",
            Page::Zalo => "Đăng nhập nick bot và ghép nick chính của anh (chỉ nick này ra lệnh được).",
            Page::Telegram => "Kênh dự phòng khi riêng Zalo lỗi.",
            Page::Agents => "App AI đã đăng nhập sẵn trong máy, và phiên Primary nhận lệnh của anh.",
            Page::Persona => "Tên và tính cách bot, lưu trong brain (có trong bản sao lưu).",
            Page::Knowledge => "Kiến thức nền của bot (brain\\knowledge): nạp từ link hoặc điều anh dạy, xem, sửa, duyệt.",
            Page::Behavior => "Cách bot phản hồi, báo thức, group, giọng nói và model Antigravity.",
            Page::Windows => "Ẩn cửa sổ app agent khỏi màn hình và Alt+Tab khi đang chơi game.",
            Page::Camera => "Canh phòng bằng webcam: bật/tắt, giọng cảnh báo, cửa sổ xem trực tiếp.",
            Page::Backup => "Sao lưu tự động theo lịch lên NAS, OneDrive, Google Drive hoặc USB; nén .7z có mật khẩu, giữ N bản gần nhất.",
            Page::Restore => "Cài lại Windows / chuyển máy: kiểm tra và tự cài lại những gì còn thiếu.",
            Page::Plugins => "Tính năng dạng plugin DLL: xem trạng thái, bật/tắt, nạp lại, quay bản cũ, nạp plugin mới mà không khởi động lại bot.",
        }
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
    hud_bad.extend(crate::hud::inkcheck::report());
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
const ALL_PAGES: [Page; 7] = [Page::Overview, Page::Settings, Page::Knowledge, Page::Camera, Page::Backup, Page::Restore, Page::Plugins];
/// Tab con cua trang "Cai dat bot" (giu nguyen noi dung tung trang cu)
const SETTINGS_SUBS: [Page; 6] = [Page::Zalo, Page::Telegram, Page::Agents, Page::Persona, Page::Behavior, Page::Windows];

fn is_sub(p: Page) -> bool {
    SETTINGS_SUBS.contains(&p)
}

fn setup_text(cfg: &Config) -> String {
    if cfg.primary == "antigravity" {
        return crate::restore::primary_setup_text(cfg);
    }
    let exe = crate::paths::cli_exe().display().to_string();
    let primary_md = cfg.brain_dir.join("PRIMARY.md");
    format!(
        "Thiết lập AgentBot Primary:\n\
1. Mở một phiên mới tên \"AgentBot · Primary\" (Opus 5.5, effort High) với nhiệm vụ: đọc {} và làm đúng giao thức trong đó, bắt đầu bằng việc chạy lệnh chờ {exe} wait ở nền.\n\
2. Ghi ID phiên đó: {exe} config set primary_session <ID phiên>\n\
3. Tạo scheduled task \"AgentBot · đánh thức Primary\" chạy MỖI GIỜ: chạy {exe} status --primary ; nếu kết quả là \"asleep\" thì gửi tin cho phiên Primary (send_message tới ID ở bước 2): \"AgentBot re-arm: chạy lại lệnh chờ theo PRIMARY.md và xử lý tin đang chờ\". Nếu \"armed\" hoặc \"busy\" thì dừng.\n\
4. Chạy task đó 1 lần ngay để kiểm tra.",
        primary_md.display()
    )
}

/// Kết quả tìm thành phố (plugin weather trả JSON)
#[derive(Clone, Debug)]
pub struct WxPlace {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    pub region: String,
}

/// t113 P1: tìm thành phố qua plugin weather
pub fn wx_geocode(name: &str) -> Result<WxPlace, String> {
    let out = crate::plugins::invoke("weather", &["geocode", name]).map_err(|e| e.to_string())?;
    let v: serde_json::Value = serde_json::from_str(&out).map_err(|_| format!("plugin weather trả lời lạ: {out}"))?;
    Ok(WxPlace {
        name: v["name"].as_str().unwrap_or(name).to_string(),
        lat: v["lat"].as_f64().ok_or("thiếu toạ độ")?,
        lon: v["lon"].as_f64().ok_or("thiếu toạ độ")?,
        region: v["region"].as_str().unwrap_or("").to_string(),
    })
}
