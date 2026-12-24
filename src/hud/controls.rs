//! T137V5: bảng ĐIỀU KHIỂN của HUD (theo ITACHI Kinds.cs Review "Controls", Hud.cs Dock, Panel.cs, App.cs Drag).
//! Lưu ở data/state/hud-controls.json: giảm chuyển động, nền tối, màn khởi động, âm lượng giao diện / khởi động,
//! bảng đang ẩn, vị trí bảng anh đã kéo (tính theo tỉ lệ màn, đổi cỡ màn vẫn đúng chỗ).
//! Xem thử trạng thái / nghe thử chỉ là hiệu ứng trên HUD: không chạy việc thật, không gửi gì đi.
use super::*;
use std::sync::atomic::{AtomicBool, Ordering};

/// Nhóm bảng bật / tắt từ thanh nút dưới: (khoá, nhãn nút, biểu tượng)
pub(super) const GROUPS: [(&str, &str, u8); 3] = [("he-thong", "HỆ THỐNG", 4), ("may", "MÁY", 5), ("tai-khoan", "TÀI KHOẢN", 6)];

/// Bảng -> nhóm
pub(super) fn group_of(panel: &str) -> &'static str {
    match panel {
        "sys" | "tel" => "he-thong",
        "storage" | "cores" | "machine" => "may",
        "mail" | "quick" => "tai-khoan",
        _ => "",
    }
}

/// Giảm chuyển động do anh bật trong bảng ĐIỀU KHIỂN (cộng với cài đặt của Windows)
static STILL: AtomicBool = AtomicBool::new(false);
pub fn still() -> bool {
    STILL.load(Ordering::Relaxed)
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Ctl {
    pub still: bool,
    pub dim: bool,
    /// tắt màn khởi động (mắt bay vào + tiếng khởi động) khi mở HUD
    pub boot_off: bool,
    /// âm lượng tiếng giao diện / tiếng khởi động, 0..100
    pub ui_vol: u8,
    pub boot_vol: u8,
    /// nhóm bảng đang ẩn (GROUPS)
    pub hidden: Vec<String>,
    /// vị trí anh kéo: bảng -> (dx, dy) theo tỉ lệ chiều rộng / cao màn
    pub offs: std::collections::BTreeMap<String, (f32, f32)>,
}

impl Default for Ctl {
    fn default() -> Self {
        Self { still: false, dim: false, boot_off: false, ui_vol: 80, boot_vol: 80, hidden: vec![], offs: Default::default() }
    }
}

fn file() -> PathBuf {
    paths::state().join("hud-controls.json")
}

impl Ctl {
    pub fn load() -> Self {
        let c: Ctl = std::fs::read_to_string(file()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        c.apply();
        c
    }
    pub fn save(&self) {
        self.apply();
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(file(), s);
        }
    }
    /// đẩy giá trị sang phần phát tiếng / giảm chuyển động
    pub fn apply(&self) {
        STILL.store(self.still, Ordering::Relaxed);
        super::sound::UI_VOL.store(self.ui_vol.min(100), Ordering::Relaxed);
        super::sound::BOOT_VOL.store(self.boot_vol.min(100), Ordering::Relaxed);
    }
    pub fn shown(&self, panel: &str) -> bool {
        let g = group_of(panel);
        g.is_empty() || !self.hidden.iter().any(|h| h == g)
    }
    pub fn group_on(&self, g: &str) -> bool {
        !self.hidden.iter().any(|h| h == g)
    }
    pub fn toggle_group(&mut self, g: &str) {
        if let Some(i) = self.hidden.iter().position(|h| h == g) {
            self.hidden.remove(i);
        } else {
            self.hidden.push(g.to_string());
        }
        self.save();
    }
    /// vùng bảng sau khi cộng chỗ anh đã kéo, giữ trong màn
    pub fn place(&self, panel: &str, r: Rect, full: Rect) -> Rect {
        let Some(&(dx, dy)) = self.offs.get(panel) else { return r };
        clamp_into(r.translate(Vec2::new(dx * full.width(), dy * full.height())), full)
    }
    pub fn nudge(&mut self, panel: &str, d: Vec2, full: Rect) {
        let e = self.offs.entry(panel.to_string()).or_insert((0.0, 0.0));
        e.0 += d.x / full.width().max(1.0);
        e.1 += d.y / full.height().max(1.0);
    }
}

/// đẩy vùng vào trong màn (bảng kéo không bị lọt ra ngoài)
pub(super) fn clamp_into(r: Rect, full: Rect) -> Rect {
    let dx = if r.left() < full.left() { full.left() - r.left() } else if r.right() > full.right() { full.right() - r.right() } else { 0.0 };
    let dy = if r.top() < full.top() { full.top() - r.top() } else if r.bottom() > full.bottom() { full.bottom() - r.bottom() } else { 0.0 };
    r.translate(Vec2::new(dx, dy))
}

/// Xem thử trạng thái (6 giây): 0 khởi động, 1 đang nghe, 2 đang nói, 3 đang làm, 4 Sharingan
pub(super) const DEMO_S: f64 = 6.0;
pub(super) const DEMOS: [&str; 5] = ["KHỞI ĐỘNG", "ĐANG NGHE", "ĐANG NÓI", "ĐANG LÀM", "FOCUS MODE"];

impl Hud {
    /// Xem trước: DCB_PREVIEW_DEMO=<0..4> ép trạng thái xem thử (chụp ảnh)
    pub(super) fn demo_kind(&self, now: f64) -> Option<u8> {
        if crate::gui::preview() {
            if let Some(k) = std::env::var("DCB_PREVIEW_DEMO").ok().and_then(|v| v.parse::<u8>().ok()) {
                return Some(k);
            }
        }
        self.demo.filter(|(_, t0)| now - t0 < DEMO_S).map(|(k, _)| k)
    }

    /// Khung kéo + nút ✕ của 1 bảng tổng quan. Gọi SAU khi vẽ bảng. Kéo ở dải tiêu đề; ✕ hiện khi chuột trên bảng.
    pub(super) fn panel_chrome(&mut self, ui: &egui::Ui, p: &egui::Painter, panel: &'static str, r: Rect, full: Rect, ty: Ty) {
        if !p.clip_rect().intersects(r) || p.clip_rect().width() <= 0.0 {
            return;
        }
        let strip = Rect::from_min_max(r.min, Pos2::new(r.right() - ty.b * 2.2, r.top() + ty.b * 2.0));
        let id = ui.scope_id().with(("hud-drag", panel));
        let h = ui.interact(strip, id, Sense::drag());
        if h.hovered() || h.dragged() {
            ui.ctx().set_cursor_icon(if h.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
        }
        if h.dragged() {
            let d = h.drag_delta();
            if d != Vec2::ZERO {
                self.ctl.nudge(panel, d, full);
            }
        }
        if h.drag_stopped() {
            self.ctl.save();
        }
        let g = group_of(panel);
        let hover = ui.input(|i| i.pointer.hover_pos()).is_some_and(|q| r.contains(q));
        let forced = crate::gui::preview() && std::env::var("DCB_PREVIEW_CHROME").ok().as_deref() == Some(panel);
        if g.is_empty() || !(hover || forced) {
            return;
        }
        // ✕ đóng: đặt trên góc phải trên của bảng (ngoài dòng tiêu đề, không đè chữ bên phải tiêu đề)
        let cr = ty.b * 0.75;
        let cen = Pos2::new(r.right() - cr * 0.2, r.top() + cr * 0.2);
        let hit = ui.interact(Rect::from_center_size(cen, Vec2::splat(cr * 2.4)), ui.scope_id().with(("hud-x", panel)), Sense::click());
        let hot = hit.hovered() || forced;
        p.circle_filled(cen, cr, Color32::from_rgba_unmultiplied(3, 8, 13, 245));
        p.circle_stroke(cen, cr, Stroke::new(1.3, if hot { white(240) } else { c(170) }));
        let k = cr * 0.42;
        let st = Stroke::new(1.6, if hot { white(250) } else { c(220) });
        p.line_segment([cen + Vec2::new(-k, -k), cen + Vec2::new(k, k)], st);
        p.line_segment([cen + Vec2::new(-k, k), cen + Vec2::new(k, -k)], st);
        super::inkcheck::plate(Rect::from_center_size(cen, Vec2::splat(cr * 2.0)));
        if hit.on_hover_text("Ẩn nhóm bảng này (bật lại ở thanh nút dưới)").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            self.ctl.toggle_group(g);
            super::sound::cue("dismiss", self.sound_on);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn groups_and_place() {
        let mut c = Ctl::default();
        assert!(c.shown("sys") && c.shown("pages"));
        c.hidden.push("he-thong".into());
        assert!(!c.shown("sys") && !c.shown("tel") && c.shown("mail") && c.shown("pages"));
        let full = Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 500.0));
        let r = Rect::from_min_size(Pos2::new(10.0, 10.0), Vec2::new(100.0, 50.0));
        c.nudge("sys", Vec2::new(100.0, 50.0), full);
        assert_eq!(c.place("sys", r, full).min, Pos2::new(110.0, 60.0));
        // keo ra ngoai man -> bi day lai vao trong
        c.nudge("sys", Vec2::new(5000.0, 0.0), full);
        assert_eq!(c.place("sys", r, full).right(), 1000.0);
        let j = serde_json::to_string(&c).unwrap();
        assert_eq!(serde_json::from_str::<Ctl>(&j).unwrap(), c);
        assert_eq!(serde_json::from_str::<Ctl>("{}").unwrap().ui_vol, 80);
    }
}

impl Hud {
    /// Bật / tắt nút ÂM của HUD (tắt = có file state/hud-sound.off)
    pub(super) fn set_sound(&mut self, on: bool) {
        self.sound_on = on;
        let f = paths::state().join("hud-sound.off");
        if on {
            let _ = std::fs::remove_file(&f);
        } else {
            let _ = std::fs::write(&f, b"off");
        }
    }

    /// Bắt đầu xem thử 1 trạng thái (chỉ hiệu ứng trên HUD)
    pub(super) fn start_demo(&mut self, k: u8, now: f64) {
        self.demo = Some((k, now));
        if k == 0 {
            self.fly_t0 = -1.0;
            self.oc.start_boot();
            super::sound::cue_boot(self.sound_on);
        }
    }

    /// Nội dung bảng ĐIỀU KHIỂN (App vẽ trong khu làm việc, đã khoác màu HUD)
    pub(super) fn controls_ui(&mut self, ui: &mut egui::Ui) {
        let now = ui.input(|i| i.time);
        let mute = c(170);
        let head = |ui: &mut egui::Ui, t: &str| {
            ui.add_space(6.0);
            ui.label(RichText::new(t).small().strong().color(c(205)));
        };
        let btn = |ui: &mut egui::Ui, lab: &str, on: bool| ui.add(egui::Button::new(RichText::new(lab).strong()).selected(on)).clicked();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            head(ui, "MỞ BẢNG");
            ui.horizontal_wrapped(|ui| {
                for (lab, pn) in [("VIỆC ĐANG MỞ", HudPanel::Tasks), ("LỆNH GẦN ĐÂY", HudPanel::Cmds), ("RA LỆNH", HudPanel::Console)] {
                    if btn(ui, lab, false) {
                        self.open = Some(pn);
                        self.focus_input = pn == HudPanel::Console;
                    }
                }
                if btn(ui, "HIỆN LẠI MỌI BẢNG", false) {
                    self.ctl.hidden.clear();
                    self.ctl.save();
                }
                if btn(ui, "ĐẶT LẠI VỊ TRÍ BẢNG", false) {
                    self.ctl.offs.clear();
                    self.ctl.save();
                }
                if btn(ui, "ĐÓNG TẤT CẢ", false) {
                    self.open = None;
                }
            });
            head(ui, "XEM THỬ TRẠNG THÁI · CHỈ LÀ HIỆU ỨNG, KHÔNG CHẠY VIỆC THẬT");
            ui.horizontal_wrapped(|ui| {
                let cur = self.demo_kind(now);
                for (k, lab) in DEMOS.iter().enumerate() {
                    if btn(ui, lab, cur == Some(k as u8)) {
                        self.start_demo(k as u8, now);
                    }
                }
            });
            head(ui, "NGHE THỬ TIẾNG");
            if !self.sound_on {
                ui.label(RichText::new("Đang tắt tiếng: bật ÂM ở thanh nút dưới (hoặc bỏ TẮT TIẾNG bên dưới) để nghe thử.").small().color(mute));
            }
            ui.horizontal_wrapped(|ui| {
                for (f, lab) in super::sound::NAMES {
                    if btn(ui, lab, false) {
                        if f == "startup" {
                            super::sound::cue_boot(self.sound_on);
                        } else {
                            super::sound::cue(f, self.sound_on);
                        }
                    }
                }
            });
            head(ui, "CHUYỂN ĐỘNG VÀ ÂM THANH");
            ui.horizontal_wrapped(|ui| {
                // nut bat / tat co khung ca luc tat (toggle_value cua egui tat thi mat khung, nhin nhu chu thuong)
                let tog = |ui: &mut egui::Ui, v: &mut bool, lab: &str| {
                    let r = ui.add(egui::Button::new(RichText::new(format!("{} {lab}", if *v { "■" } else { "□" })).strong()).selected(*v));
                    if r.clicked() {
                        *v = !*v;
                    }
                    r.clicked()
                };
                let mut ch = tog(ui, &mut self.ctl.still, "GIẢM CHUYỂN ĐỘNG");
                ch |= tog(ui, &mut self.ctl.dim, "NỀN TỐI");
                let mut boot = !self.ctl.boot_off;
                if tog(ui, &mut boot, "MÀN KHỞI ĐỘNG") {
                    self.ctl.boot_off = !boot;
                    ch = true;
                }
                let mut muted = !self.sound_on;
                if tog(ui, &mut muted, "TẮT TIẾNG") {
                    self.set_sound(!muted);
                }
                if ch {
                    self.ctl.save();
                }
            });
            head(ui, "ÂM LƯỢNG");
            // thanh truot ro rang tren nen HUD (skin HUD de ray trong suot)
            let vis = ui.visuals_mut();
            vis.widgets.inactive.bg_fill = Color32::from_rgb(22, 48, 64);
            vis.widgets.inactive.weak_bg_fill = Color32::from_rgb(22, 48, 64);
            vis.selection.bg_fill = c(210);
            ui.spacing_mut().slider_width = (ui.available_width() * 0.45).clamp(160.0, 420.0);
            ui.spacing_mut().slider_rail_height = 6.0;
            let vol = |ui: &mut egui::Ui, lab: &str, v: &mut u8| {
                let r = ui.add(egui::Slider::new(v, 0..=100).suffix("%").trailing_fill(true).text(lab));
                r.drag_stopped() || (r.changed() && !r.dragged())
            };
            if vol(ui, "GIAO DIỆN", &mut self.ctl.ui_vol) {
                self.ctl.save();
                super::sound::cue("panel", self.sound_on);
            }
            if vol(ui, "KHỞI ĐỘNG", &mut self.ctl.boot_vol) {
                self.ctl.save();
                super::sound::cue_boot(self.sound_on);
            }
            ui.add_space(6.0);
            ui.label(RichText::new("Thanh nút dưới: HỆ THỐNG / MÁY / TÀI KHOẢN bật tắt nhóm bảng, FOCUS MODE giữ mắt ở chế độ tập trung. Kéo dải tiêu đề của bảng để dời chỗ, DCB nhớ vị trí.").small().color(mute));
        });
    }
}
