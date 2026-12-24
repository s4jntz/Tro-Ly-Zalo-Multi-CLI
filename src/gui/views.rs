//! Cua so rieng phong cach HUD — chay thanh tien trinh rieng `DCB.exe --view sentry`
//! (anh 15/12/2026; cua so cam Ezviz da go 19/12 theo anh):
//! - sentry: webcam truc tiep + luoi o chuyen dong (DCB mo webcam khi cua so dang mo; dong = tat webcam).
//! Tien trinh rieng: mo duoc ca khi HUD dang an, khong dung vong ve cua DCB, dong la dung han.

use std::{
    path::PathBuf,
    sync::Mutex,
    time::{Duration, Instant},
};

use eframe::egui::{self, Align2, Color32, FontFamily, FontId, Pos2, Rect, Sense, Stroke, Vec2};

use crate::{config::Config, paths};

// Mau theo HUD (anh chon 16/12/2026): cung bo bien crate::hud::tok, mau nhan chay theo
// trang thai / vong RGB cua HUD (cung pha, lay theo gio that), nen trung tinh nhu cac khung HUD.
fn c_acc() -> Color32 {
    crate::hud::tok::acc()
}
fn c_text() -> Color32 {
    crate::hud::tok::text()
}
fn c_warn() -> Color32 {
    crate::hud::tok::warn()
}
fn c_err() -> Color32 {
    crate::hud::tok::err()
}
fn c_bg() -> Color32 {
    let (r, g, b) = crate::hud::accent();
    Color32::from_rgb((r as f32 * 0.04) as u8, (g as f32 * 0.04) as u8, (b as f32 * 0.04) as u8)
}

/// Moi khung hinh: mau nhan muot ve mau trang thai cua HUD (doc trang thai 1 lan / giay)
fn tick_accent(ctx: &egui::Context) {
    static ST: Mutex<Option<([f32; 3], Instant, (u8, bool), Instant, bool)>> = Mutex::new(None);
    let mut g = ST.lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    let st = g.get_or_insert_with(|| {
        let rgb = Config::load().map(|c| c.hud_rgb).unwrap_or(true);
        let m = crate::hud::read_mood(rgb);
        let t = crate::hud::mood_color(m.0, m.1);
        ([t.0 as f32, t.1 as f32, t.2 as f32], now, m, now, rgb)
    });
    if now.duration_since(st.3) >= Duration::from_secs(1) {
        st.3 = now;
        st.2 = crate::hud::read_mood(st.4);
    }
    let dt = now.duration_since(st.1).as_secs_f32().min(0.1);
    st.1 = now;
    let t = crate::hud::mood_color(st.2 .0, st.2 .1);
    let k = (dt * 2.5).min(1.0);
    for (j, v) in [t.0, t.1, t.2].into_iter().enumerate() {
        st.0[j] += (v as f32 - st.0[j]) * k;
    }
    let px = |x: f32| x.round().clamp(0.0, 255.0) as u8;
    crate::hud::set_accent((px(st.0[0]), px(st.0[1]), px(st.0[2])));
    ctx.request_repaint_after(Duration::from_millis(250));
}

fn hf(s: f32) -> FontId {
    FontId::new(s, FontFamily::Name("hud".into()))
}
fn al(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

pub fn close_flag(kind: &str) -> PathBuf {
    paths::state().join(format!("view-{kind}.close"))
}

fn mutex_name(kind: &str) -> Vec<u16> {
    format!("Local\\DCB-view-{kind}\0").encode_utf16().collect()
}

/// Cua so loai nay dang mo (tien trinh khac giu mutex)
pub fn is_open(kind: &str) -> bool {
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE},
    };
    let n = mutex_name(kind);
    // SAFETY: chi mo / dong handle mutex co ten
    unsafe {
        let h = OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, n.as_ptr());
        if h.is_null() {
            return false;
        }
        CloseHandle(h);
        true
    }
}

/// Cua so dang dung truoc (foreground) co phai cua DCB khong (HUD toan man hinh khong tinh la game)
fn fg_is_dcb() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    // SAFETY: chi doc cua so dang dung truoc
    let pid = unsafe {
        let fg = GetForegroundWindow();
        if fg.is_null() {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(fg, &mut pid);
        pid
    };
    crate::winhide::image_path(pid).ends_with("\\dcb.exe")
}

/// Dang co app toan man hinh khong phai DCB (game, trinh chieu)
pub fn game_in_front() -> bool {
    crate::hud::fullscreen_app_active() && !fg_is_dcb()
}

/// Mo cua so. quiet = Primary mo theo tin nhan: khong lay focus, KHONG mo khi dang co game toan man hinh
pub fn launch(kind: &str, quiet: bool) -> anyhow::Result<String> {
    anyhow::ensure!(kind == "sentry", "cửa sổ lạ: {kind} (chỉ còn: sentry — camera Ezviz đã gỡ)");
    if is_open(kind) {
        return Ok("cửa sổ đang mở sẵn".into());
    }
    if quiet && game_in_front() {
        anyhow::bail!("máy đang chạy app toàn màn hình (game?) nên không mở cửa sổ để khỏi đè lên. Anh thoát ra rồi nhắn lại, hoặc bấm trên HUD (trang Camera)");
    }
    let exe = std::env::current_exe()?.with_file_name("DCB.exe");
    let mut cmd = std::process::Command::new(exe);
    cmd.args(["--view", kind]);
    if quiet {
        cmd.arg("--quiet");
    }
    let _ = std::fs::remove_file(close_flag(kind));
    cmd.spawn()?;
    Ok(if quiet { "đã mở (không lấy focus)".into() } else { "đã mở".into() })
}

/// Dong cua so (cua so tu thoat trong ~1 giay)
pub fn close(kind: &str) -> anyhow::Result<String> {
    if !is_open(kind) {
        return Ok("cửa sổ không mở".into());
    }
    std::fs::write(close_flag(kind), b"1")?;
    Ok("đã đóng".into())
}

/// Diem vao tien trinh cua so (DCB.exe --view <kind> [--quiet])
pub fn run(kind: &str, quiet: bool) -> anyhow::Result<()> {
    use windows_sys::Win32::{
        Foundation::{GetLastError, ERROR_ALREADY_EXISTS},
        System::Threading::CreateMutexW,
    };
    paths::ensure_all()?;
    let n = mutex_name(kind);
    // SAFETY: tao mutex co ten de chi co 1 cua so moi loai; handle giu den khi tien trinh thoat
    unsafe {
        let h = CreateMutexW(std::ptr::null(), 0, n.as_ptr());
        if h.is_null() || GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
    }
    let _ = std::fs::remove_file(close_flag(kind));
    if quiet && game_in_front() {
        return Ok(()); // tuyet doi khong de len game
    }
    anyhow::ensure!(kind == "sentry", "cửa sổ lạ: {kind}");
    let (title, size) = ("DCB · Canh phòng", [1040.0, 720.0]);
    let (rgba, w, h) = crate::gui::icon_rgba(64);
    let shot = shot_path().is_some();
    let size = std::env::var("DCB_VIEW_SIZE").ok().and_then(|v| v.split_once('x').and_then(|(a, b)| Some([a.parse().ok()?, b.parse().ok()?]))).unwrap_or(size);
    let mut vb = egui::ViewportBuilder::default()
        .with_title(title)
        .with_app_id(format!("DCB-view-{kind}"))
        .with_inner_size(size)
        .with_min_inner_size([560.0, 380.0])
        .with_active(!quiet && !shot)
        .with_icon(egui::IconData { rgba, width: w, height: h });
    if shot {
        // chup thu (kiem bo cuc): ve ngoai man hinh, khong taskbar, khong focus
        vb = vb.with_position(egui::pos2(-20000.0, -20000.0)).with_taskbar(false);
    }
    let opts = eframe::NativeOptions { viewport: vb, ..Default::default() };
    crate::gui::set_app_id();
    eframe::run_native(
        title,
        opts,
        Box::new(move |cc| {
            crate::gui::setup_fonts(&cc.egui_ctx);
            cc.egui_ctx.set_theme(egui::Theme::Dark);
            Ok(Box::new(SentryView::new()) as Box<dyn eframe::App>)
        }),
    )
    .map_err(|e| anyhow::anyhow!("{e}"))
}

// ---------------- chup thu (DCB_VIEW_SHOT=<png>, DCB_VIEW_SHOT_AT=<giay>) ----------------

fn shot_path() -> Option<PathBuf> {
    std::env::var("DCB_VIEW_SHOT").ok().map(PathBuf::from)
}

fn shot_step(ctx: &egui::Context, t0: Instant, sent: &mut bool) {
    let Some(out) = shot_path() else { return };
    let at = std::env::var("DCB_VIEW_SHOT_AT").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(4.0);
    if *sent || t0.elapsed().as_secs_f32() < at {
        ctx.request_repaint();
        return;
    }
    *sent = true;
    let c2 = ctx.clone();
    ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |img| {
        let [w, h] = img.resolution();
        let raw: Vec<u8> = img.pixels().iter().flat_map(|p| p.to_array()).collect();
        let _ = image::save_buffer(&out, &raw, w as u32, h as u32, image::ExtendedColorType::Rgba8);
        c2.send_viewport_cmd(egui::ViewportCommand::Close);
    })));
}

// ---------------- khung chung ----------------

/// Khung kieu HUD; fill = to nen toi (o trong) — ve de len anh thi de false
fn frame_box(p: &egui::Painter, r: Rect, c: Color32, fill: bool) {
    if fill {
        p.rect_filled(r, 0.0, crate::hud::tok::raised());
    }
    p.rect_stroke(r, 0.0, Stroke::new(1.0, al(c, 110)), egui::StrokeKind::Inside);
    let k = (r.width().min(r.height()) * 0.08).clamp(8.0, 22.0);
    for (o, dx, dy) in [(r.left_top(), 1.0, 1.0), (r.right_top(), -1.0, 1.0), (r.left_bottom(), 1.0, -1.0), (r.right_bottom(), -1.0, -1.0)] {
        p.line_segment([o, o + Vec2::new(k * dx, 0.0)], Stroke::new(2.0, c));
        p.line_segment([o, o + Vec2::new(0.0, k * dy)], Stroke::new(2.0, c));
    }
}

/// Ve anh vua khung, giu ty le; tra ve vung anh that
fn fit_image(p: &egui::Painter, tex: &egui::TextureHandle, r: Rect) -> Rect {
    let s = tex.resolution_vec2();
    let k = (r.width() / s.x).min(r.height() / s.y);
    let ir = Rect::from_center_size(r.center(), s * k);
    p.image(tex.id(), ir, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
    ir
}

fn header(ui: &mut egui::Ui, title: &str, sub: &str, sub_c: Color32) -> Rect {
    let full = ui.max_rect();
    let hr = Rect::from_min_size(full.min, Vec2::new(full.width(), 52.0));
    let p = ui.painter();
    p.text(hr.left_center() + Vec2::new(18.0, -8.0), Align2::LEFT_CENTER, title, hf(20.0), c_text());
    p.text(hr.left_center() + Vec2::new(18.0, 13.0), Align2::LEFT_CENTER, sub, hf(12.0), sub_c);
    p.line_segment([hr.left_bottom() + Vec2::new(12.0, 0.0), hr.right_bottom() - Vec2::new(12.0, 0.0)], Stroke::new(1.0, al(c_acc(), 90)));
    hr
}

fn hud_button(ui: &mut egui::Ui, r: Rect, text: &str, c: Color32, id: &str) -> bool {
    let resp = ui.interact(r, ui.scope_id().with(id), Sense::click());
    let p = ui.painter();
    p.rect_filled(r, 0.0, if resp.hovered() { al(c, 40) } else { al(c, 14) });
    p.rect_stroke(r, 0.0, Stroke::new(1.0, al(c, if resp.hovered() { 255 } else { 150 })), egui::StrokeKind::Inside);
    p.text(r.center(), Align2::CENTER_CENTER, text, hf(12.5), c);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Kiem co dong (Primary dong cua so qua lenh) — 1 lan / giay
fn want_close(kind: &str, last: &mut Instant) -> bool {
    if last.elapsed() < Duration::from_secs(1) {
        return false;
    }
    *last = Instant::now();
    close_flag(kind).exists()
}

// ---------------- cua so canh phong (webcam) ----------------

struct SentryView {
    beat: Instant,
    tex: Option<egui::TextureHandle>,
    jpg_t: Option<std::time::SystemTime>,
    live: serde_json::Value,
    got_at: Option<Instant>,
    poll: Instant,
    st: crate::sentry::Sentry,
    st_at: Instant,
    close_chk: Instant,
    opened: Instant,
    shot_sent: bool,
    /// vung canh da luu + ban dang sua (Some = dang ve)
    zones: Vec<[f32; 4]>,
    edit: Option<Vec<[f32; 4]>>,
    drag: Option<Pos2>,
    note: Option<(String, Instant)>,
}

impl SentryView {
    fn new() -> Self {
        let _ = std::fs::write(crate::sentry::view_beat_file(), b"1");
        SentryView {
            beat: Instant::now(),
            tex: None,
            jpg_t: None,
            live: serde_json::Value::Null,
            got_at: None,
            poll: Instant::now(),
            st: crate::sentry::load(),
            st_at: Instant::now(),
            close_chk: Instant::now(),
            opened: Instant::now(),
            shot_sent: false,
            zones: crate::sentry::load_zones(),
            edit: std::env::var("DCB_VIEW_ZONES_EDIT").ok().map(|_| crate::sentry::load_zones()),
            drag: None,
            note: None,
        }
    }

    fn tick(&mut self, ctx: &egui::Context) {
        if self.beat.elapsed() >= Duration::from_secs(1) {
            self.beat = Instant::now();
            let _ = std::fs::write(crate::sentry::view_beat_file(), b"1");
        }
        if self.st_at.elapsed() >= Duration::from_secs(1) {
            self.st_at = Instant::now();
            self.st = crate::sentry::load();
        }
        if self.poll.elapsed() >= Duration::from_millis(12) {
            self.poll = Instant::now();
            let t = std::fs::metadata(crate::sentry::live_jpg()).and_then(|m| m.modified()).ok();
            // chi nhan khung moi hon luc mo cua so (khong hien khung cu cua lan truoc)
            let fresh = t.is_some_and(|t| t.elapsed().is_ok_and(|e| e < Duration::from_secs(3)));
            if t.is_some() && t != self.jpg_t && fresh {
                self.jpg_t = t;
                // cap nhat texture tai cho (khong tao moi moi khung)
                if let Some(ci) = std::fs::read(crate::sentry::live_jpg()).ok().and_then(|b| image::load_from_memory(&b).ok()).map(|i| i.to_rgba8()).map(|i| egui::ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], i.as_raw())) {
                    match self.tex.as_mut() {
                        Some(tx) => tx.set(ci, egui::TextureOptions::LINEAR),
                        None => self.tex = Some(ctx.load_texture("sentry-live", ci, egui::TextureOptions::LINEAR)),
                    }
                    self.got_at = Some(Instant::now());
                }
                if let Ok(s) = std::fs::read_to_string(crate::sentry::live_json()) {
                    if let Ok(v) = serde_json::from_str(&s) {
                        self.live = v;
                    }
                }
            }
        }
    }
}

impl eframe::App for SentryView {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        tick_accent(ui.ctx());
        if want_close("sentry", &mut self.close_chk) {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
        let ctx = ui.ctx().clone();
        self.tick(&ctx);
        let on = self.st.on;
        egui::CentralPanel::default().frame(egui::Frame::new().fill(c_bg())).show(ui, |ui| {
            let full = ui.max_rect();
            let (sub, sc) = if on {
                (format!("ĐANG CANH TỪ {} · CÓ CHUYỂN ĐỘNG SẼ BÁO ĐỘNG VỀ ZALO", chrono::DateTime::from_timestamp_millis(self.st.since_ms).map(|t| t.with_timezone(&chrono::Local).format("%H:%M").to_string()).unwrap_or_default()), c_err())
            } else {
                ("CANH PHÒNG ĐANG TẮT · CHỈ XEM ĐỂ CHỈNH HƯỚNG WEBCAM, KHÔNG BÁO ĐỘNG".to_string(), c_warn())
            };
            let hr = header(ui, "CANH PHÒNG · WEBCAM", &sub, sc);
            // nut bat / tat + bao dong gan nhat
            let br = Rect::from_min_size(Pos2::new(hr.right() - 190.0, hr.top() + 11.0), Vec2::new(172.0, 30.0));
            if hud_button(ui, br, if on { "TẮT CANH PHÒNG" } else { "BẬT CANH PHÒNG" }, if on { c_warn() } else { c_err() }, "toggle") {
                let now = chrono::Local::now().format("%H:%M");
                if on {
                    if let Some(rep) = crate::sentry::turn_off("nút trên máy (cửa sổ canh phòng)") {
                        crate::busy::notify_owner(&format!("Canh phòng: ĐÃ TẮT TỪ MÁY lúc {now}. {rep}"));
                    }
                } else if crate::sentry::turn_on(false, "nút trên máy (cửa sổ canh phòng)", "app").is_ok() {
                    crate::busy::notify_owner(&format!("Canh phòng: đã bật từ máy lúc {now}. 15 giây nữa em bắt đầu canh bằng webcam."));
                }
                self.st = crate::sentry::load();
            }
            // ⚙ VUNG CANH: ve vung tap trung (anh 15/12)
            let zb = Rect::from_min_size(Pos2::new(br.left() - 150.0, br.top()), Vec2::new(138.0, 30.0));
            let mut right_x = zb.left();
            if let Some(ed) = self.edit.clone() {
                let sb = Rect::from_min_size(Pos2::new(br.left() - 96.0, br.top()), Vec2::new(84.0, 30.0));
                let xb = Rect::from_min_size(Pos2::new(sb.left() - 108.0, br.top()), Vec2::new(96.0, 30.0));
                let hb = Rect::from_min_size(Pos2::new(xb.left() - 84.0, br.top()), Vec2::new(72.0, 30.0));
                right_x = hb.left();
                if hud_button(ui, sb, "LƯU", c_acc(), "z-save") {
                    match crate::sentry::save_zones(&ed) {
                        Ok(()) => {
                            self.zones = crate::sentry::load_zones();
                            self.note = Some((if self.zones.is_empty() { "ĐÃ LƯU: CANH TOÀN KHUNG HÌNH".into() } else { format!("ĐÃ LƯU {} VÙNG CANH", self.zones.len()) }, Instant::now()));
                            self.edit = None;
                        }
                        Err(e) => self.note = Some((format!("LỖI LƯU VÙNG: {e}"), Instant::now())),
                    }
                }
                if hud_button(ui, xb, "XOÁ VÙNG", c_warn(), "z-clear") {
                    self.edit = Some(vec![]);
                }
                if hud_button(ui, hb, "HUỶ", al(c_text(), 200), "z-cancel") {
                    self.edit = None;
                    self.drag = None;
                }
            } else if hud_button(ui, zb, "⚙ VÙNG CANH", c_acc(), "z-edit") {
                self.edit = Some(self.zones.clone());
            }
            // dang doc giong canh bao: nut tat ngay (thay cho dong bao dong gan nhat)
            if crate::sentry_voice::is_speaking() && self.edit.is_none() {
                let sb = Rect::from_min_size(Pos2::new(zb.left() - 150.0, br.top()), Vec2::new(138.0, 30.0));
                right_x = sb.left();
                if hud_button(ui, sb, "TẮT GIỌNG", c_err(), "voice-off") {
                    crate::sentry_voice::silence("nút trong cửa sổ canh phòng");
                }
            }
            let last = self.st.alerts.last().map(|a| format!("BÁO ĐỘNG GẦN NHẤT: {}", a.at)).unwrap_or_else(|| "CHƯA CÓ BÁO ĐỘNG".into());
            let last = match &self.note {
                Some((t, at)) if at.elapsed() < Duration::from_secs(4) => t.clone(),
                _ if self.edit.is_some() => String::new(),
                _ => last,
            };
            ui.painter().text(Pos2::new(right_x - 16.0, hr.center().y), Align2::RIGHT_CENTER, last, hf(13.0), if self.st.alerts.is_empty() { al(c_text(), 170) } else { c_warn() });

            let foot = 40.0;
            let area = Rect::from_min_max(Pos2::new(full.left() + 14.0, hr.bottom() + 12.0), Pos2::new(full.right() - 14.0, full.bottom() - foot - 10.0));
            let p = ui.painter_at(area.expand(3.0));
            let stale = self.got_at.is_none_or(|t| t.elapsed() > Duration::from_secs(4));
            match (&self.tex, stale) {
                (Some(tx), false) => {
                    let ir = fit_image(&p, tx, area);
                    // vung canh = ca khung hinh: khung sang + luoi mo + o dang co chuyen dong to do
                    let cells = self.live["cells"].as_str().unwrap_or("");
                    let (cw, ch) = (ir.width() / crate::sentry::CELL_W as f32, ir.height() / crate::sentry::CELL_H as f32);
                    for x in 1..crate::sentry::CELL_W {
                        let xx = ir.left() + x as f32 * cw;
                        p.line_segment([Pos2::new(xx, ir.top()), Pos2::new(xx, ir.bottom())], Stroke::new(1.0, al(c_acc(), 26)));
                    }
                    for y in 1..crate::sentry::CELL_H {
                        let yy = ir.top() + y as f32 * ch;
                        p.line_segment([Pos2::new(ir.left(), yy), Pos2::new(ir.right(), yy)], Stroke::new(1.0, al(c_acc(), 26)));
                    }
                    for (k, c) in cells.chars().enumerate() {
                        if c == '1' {
                            let (x, y) = (k % crate::sentry::CELL_W, k / crate::sentry::CELL_W);
                            let cr = Rect::from_min_size(Pos2::new(ir.left() + x as f32 * cw, ir.top() + y as f32 * ch), Vec2::new(cw, ch));
                            p.rect_filled(cr.shrink(1.0), 0.0, al(c_err(), 70));
                            p.rect_stroke(cr.shrink(1.0), 0.0, Stroke::new(1.5, al(c_err(), 220)), egui::StrokeKind::Inside);
                        }
                    }
                    // vung canh: ngoai vung lam toi, vien vang; dang sua thi keo chuot de ve
                    let shown = self.edit.clone().unwrap_or_else(|| self.zones.clone());
                    let to_r = |z: &[f32; 4]| Rect::from_min_max(Pos2::new(ir.left() + z[0] * ir.width(), ir.top() + z[1] * ir.height()), Pos2::new(ir.left() + z[2] * ir.width(), ir.top() + z[3] * ir.height()));
                    // (bo lop lam mo ngoai vung: anh thay nhu mang xam khung ve do, 15/12)
                    if !shown.is_empty() {
                        for (i, z) in shown.iter().enumerate() {
                            let zr = to_r(z);
                            p.rect_stroke(zr, 0.0, Stroke::new(2.0, c_warn()), egui::StrokeKind::Inside);
                            p.text(zr.left_top() + Vec2::new(6.0, 12.0), Align2::LEFT_CENTER, format!("VÙNG {}", i + 1), hf(11.5), c_warn());
                        }
                    }
                    if let Some(ed) = self.edit.as_mut() {
                        let hit = ui.interact(ir, ui.scope_id().with("zone-draw"), Sense::click_and_drag());
                        let norm = |q: Pos2| [((q.x - ir.left()) / ir.width()).clamp(0.0, 1.0), ((q.y - ir.top()) / ir.height()).clamp(0.0, 1.0)];
                        if hit.drag_started() {
                            self.drag = hit.interact_pointer_pos();
                        }
                        if let (Some(a), Some(b)) = (self.drag, hit.interact_pointer_pos().or(ui.input(|i| i.pointer.hover_pos()))) {
                            let dr = Rect::from_two_pos(a, b).intersect(ir);
                            p.rect_filled(dr, 0.0, al(c_warn(), 40));
                            p.rect_stroke(dr, 0.0, Stroke::new(2.0, c_warn()), egui::StrokeKind::Inside);
                            if hit.drag_stopped() {
                                let (n0, n1) = (norm(a), norm(b));
                                ed.push([n0[0], n0[1], n1[0], n1[1]]);
                                ed.retain(|z| (z[2] - z[0]).abs() >= 0.01 && (z[3] - z[1]).abs() >= 0.01);
                                for z in ed.iter_mut() {
                                    *z = [z[0].min(z[2]), z[1].min(z[3]), z[0].max(z[2]), z[1].max(z[3])];
                                }
                                self.drag = None;
                            }
                        }
                        if hit.secondary_clicked() {
                            if let Some(q) = hit.interact_pointer_pos() {
                                if let Some(i) = ed.iter().rposition(|z| to_r(z).contains(q)) {
                                    ed.remove(i);
                                }
                            }
                        }
                        hit.on_hover_cursor(egui::CursorIcon::Crosshair);
                    }
                    frame_box(&p.with_clip_rect(area.expand(3.0)), ir, if self.edit.is_some() { c_warn() } else if on { c_err() } else { c_acc() }, false);
                    let zl = match (self.edit.as_ref(), shown.len()) {
                        (Some(_), 0) => "KÉO CHUỘT TRÊN HÌNH ĐỂ VẼ VÙNG · CHƯA CÓ VÙNG = CANH TOÀN KHUNG".to_string(),
                        (Some(_), n) => format!("KÉO CHUỘT ĐỂ VẼ THÊM · CHUỘT PHẢI VÀO VÙNG ĐỂ BỎ · {n} VÙNG · BẤM LƯU ĐỂ ÁP DỤNG"),
                        (None, 0) => "VÙNG CANH: TOÀN KHUNG HÌNH".to_string(),
                        (None, n) => format!("VÙNG CANH: {n} VÙNG ĐÃ VẼ"),
                    };
                    let lw = ui.fonts_mut(|f| f.layout_no_wrap(zl.clone(), hf(12.5), c_text()).size().x) + 20.0;
                    p.rect_filled(Rect::from_min_size(ir.left_top() + Vec2::new(8.0, ir.height() - 32.0), Vec2::new(lw, 24.0)), 2.0, Color32::from_rgba_unmultiplied(0, 0, 0, 170));
                    p.text(ir.left_top() + Vec2::new(18.0, ir.height() - 20.0), Align2::LEFT_CENTER, zl, hf(12.5), if self.edit.is_some() || !shown.is_empty() { c_warn() } else if on { c_err() } else { c_acc() });
                }
                _ => {
                    frame_box(&p, area, c_acc(), true);
                    let msg = if !self.st.err.is_empty() && self.opened.elapsed() > Duration::from_secs(6) {
                        format!("CHƯA MỞ ĐƯỢC WEBCAM: {}", self.st.err)
                    } else if self.opened.elapsed() > Duration::from_secs(15) {
                        "CHƯA CÓ HÌNH: DCB CHƯA CHẠY HOẶC WEBCAM ĐANG BẬN".to_string()
                    } else {
                        "ĐANG MỞ WEBCAM…".to_string()
                    };
                    p.text(area.center(), Align2::CENTER_CENTER, msg, hf(15.0), c_acc());
                }
            }
            // chan: muc thay doi so voi nguong bao dong
            let fr = Rect::from_min_max(Pos2::new(full.left() + 14.0, full.bottom() - foot), Pos2::new(full.right() - 14.0, full.bottom() - 10.0));
            let frac = self.live["frac"].as_f64().unwrap_or(0.0) as f32;
            let thr = self.live["thr"].as_f64().unwrap_or(0.05).max(0.001) as f32;
            let warm = self.live["warm"].as_bool().unwrap_or(false);
            let cam = self.live["cam"].as_str().unwrap_or("").to_uppercase();
            let zs = if self.live["zones"].as_u64().unwrap_or(0) > 0 { " (TRONG VÙNG)" } else { "" };
            let txt = format!("THAY ĐỔI{zs} {:.1}% · NGƯỠNG {:.1}%{}", frac * 100.0, thr * 100.0, if warm { " · ĐANG LÀM NÓNG" } else { "" });
            let pf = ui.painter();
            pf.text(fr.left_center(), Align2::LEFT_CENTER, txt, hf(13.0), c_text());
            pf.text(fr.right_center(), Align2::RIGHT_CENTER, cam, hf(12.0), al(c_text(), 150));
            let bar = Rect::from_min_size(Pos2::new(fr.left() + 330.0, fr.center().y - 4.0), Vec2::new((fr.width() - 330.0 - 260.0).max(60.0), 8.0));
            pf.rect_filled(bar, 1.0, al(c_acc(), 30));
            let k = (frac / (thr * 2.0)).clamp(0.0, 1.0);
            pf.rect_filled(Rect::from_min_size(bar.min, Vec2::new(bar.width() * k, bar.height())), 1.0, if frac > thr { c_err() } else { c_acc() });
            let tx = bar.left() + bar.width() * 0.5;
            pf.line_segment([Pos2::new(tx, bar.top() - 4.0), Pos2::new(tx, bar.bottom() + 4.0)], Stroke::new(1.5, c_warn()));
        });
        ui.ctx().request_repaint_after(Duration::from_millis(12));
        shot_step(&ctx, self.opened, &mut self.shot_sent);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // het nhip ngay -> DCB dong webcam (neu canh phong dang tat)
        let _ = std::fs::remove_file(crate::sentry::view_beat_file());
    }
}
