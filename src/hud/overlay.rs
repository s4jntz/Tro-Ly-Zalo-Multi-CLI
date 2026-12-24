//! T137: mat F.R.I.D.A.Y song thuong truc tren desktop (theo ITACHI App.cs Rest/Front, Oculus.cs, Screen.cs).
//! Mot cua so trong suot, luon tren cung, XUYEN CHUOT, khong lay focus, khong hien taskbar / Alt+Tab.
//! 3 cho: Nghi (goc phai duoi, nho), Truoc mat (giua day, khi nghe / nghi / noi), Nghi sau (cao hon, lon hon).
//! Chi ve lai khi co thu dang chuyen dong; an khi co app toan man hinh (game, phim, trinh chieu) hoac khi HUD dang mo.

use super::oculus::{DeepStyle, EyeState, Oculus, Spring};
use eframe::egui;
use egui::{Color32, Pos2, Rect, Vec2};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Vi tri cua mat tren desktop
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Rest,
    Front,
    Deep,
    Change,
    /// khoi dong lan dau: 3 cung ghep vong giua man roi bay ve goc
    Boot,
}

/// (tam x, tam y, ban kinh) theo don vi thiet ke cua ITACHI (man 1080 dong): w, b = rong va day vung lam viec / scale
pub fn spot_geom(s: Spot, w: f32, b: f32) -> (f32, f32, f32) {
    match s {
        Spot::Rest => (w - 62.0, b - 42.0, 25.0),
        Spot::Front => (w * 0.5, b - 118.0, 72.0),
        Spot::Deep => (w * 0.5, b - 190.0, 112.0),
        Spot::Change => (w * 0.5, b - 330.0, 205.0),
        Spot::Boot => (w * 0.5, (b + 12.0) * 0.455, 122.0),
    }
}

/// Chon cho dung theo trang thai that (ITACHI App.cs): co viec / dang nghe / dang noi -> ra truoc mat
pub fn pick_spot(state: EyeState, deep: bool, changing: bool) -> Spot {
    if deep {
        if changing {
            Spot::Change
        } else {
            Spot::Deep
        }
    } else if state != EyeState::Ambient {
        Spot::Front
    } else {
        Spot::Rest
    }
}

static HIDE_ALL: AtomicBool = AtomicBool::new(false);
/// Cong tac an han mat tren desktop (cau hinh hud_eye_overlay = tat)
pub fn set_hidden(v: bool) {
    HIDE_ALL.store(v, Ordering::Relaxed);
}

pub struct EyeOverlay {
    pub oc: Oculus,
    x: Spring,
    y: Spring,
    r: Spring,
    placed: bool,
    last: f64,
    busy_since: f64,
    pass: bool,
    styled: bool,
    hover: bool,
    open_req: bool,
    work: Option<(f32, f32, f32, f32, f32)>,
    work_at: f64,
    /// vua an vi HUD mo: lan hien sau bat dau o giua day (mat thu ve tu buong lai) roi moi ve goc
    was_hud: bool,
    booted: bool,
}

impl Default for EyeOverlay {
    fn default() -> Self {
        Self {
            oc: Oculus::default(),
            x: Spring::new(0.0, 7.5, 0.92),
            y: Spring::new(0.0, 7.5, 0.92),
            r: Spring::new(25.0, 8.5, 0.9),
            placed: false,
            last: -1.0,
            busy_since: -1.0,
            pass: true,
            styled: false,
            hover: false,
            open_req: false,
            work: None,
            work_at: f64::MIN,
            was_hud: false,
            booted: false,
        }
    }
}

/// Vung lam viec cua man hinh chinh (tru taskbar), px that, va chieu cao ca man hinh (de tinh scale = max(dpi/96, cao/1080))
fn work_area() -> Option<(f32, f32, f32, f32, f32)> {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETWORKAREA};
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: chi doc vung lam viec vao RECT da khoi tao
    let ok = unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut r as *mut RECT as *mut _, 0) };
    if ok == 0 || r.right <= r.left || r.bottom <= r.top {
        return None;
    }
    // SAFETY: chi doc kich thuoc man hinh
    let full_h = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetSystemMetrics(windows_sys::Win32::UI::WindowsAndMessaging::SM_CYSCREEN) } as f32;
    Some((r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32, full_h))
}

fn cursor() -> Option<(f32, f32)> {
    use windows_sys::Win32::Foundation::POINT;
    let mut p = POINT { x: 0, y: 0 };
    // SAFETY: chi doc vi tri chuot
    (unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut p) } != 0).then_some((p.x as f32, p.y as f32))
}

const TITLE: &str = "DCB · mắt";

/// Them kieu cua so khong lay focus + cua so cong cu (khong taskbar / Alt+Tab). XUYEN CHUOT do egui lo (MousePassthrough).
fn style_window() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST};
    let t: Vec<u16> = TITLE.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: tim cua so cua chinh minh theo tieu de rieng, chi doi kieu mo rong
    unsafe {
        let h = FindWindowW(std::ptr::null(), t.as_ptr());
        if h.is_null() {
            return false;
        }
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        let ex = (ex | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST) & !WS_EX_APPWINDOW;
        SetWindowLongPtrW(h, GWL_EXSTYLE, ex as isize);
    }
    true
}

impl EyeOverlay {
    /// Cap nhat trang thai that cua DCB vao mat. Tra ve true neu dang chuyen dong nhanh.
    fn feed(&mut self, now: f64, style: DeepStyle) -> bool {
        let dt = if self.last > 0.0 { (now - self.last) as f32 } else { 0.0 };
        self.last = now;
        let oc = &mut self.oc;
        oc.still = super::user_reduce_motion();
        oc.calm = super::reduce_motion();
        oc.style = style;
        let vs = crate::voice::state();
        let busy = matches!(crate::state::primary(), crate::state::Primary::Busy);
        let st = if vs.speaking { EyeState::Speaking } else if vs.mic_on { EyeState::Listening } else if busy { EyeState::Thinking } else { EyeState::Ambient };
        if st != oc.state {
            oc.set_state(st);
        }
        oc.level = (vs.level * 3.0).clamp(0.0, 1.0);
        if busy {
            if self.busy_since < 0.0 {
                self.busy_since = now;
            }
        } else {
            self.busy_since = -1.0;
        }
        if self.busy_since >= 0.0 && now - self.busy_since >= 8.0 {
            oc.deepen();
        } else if !busy {
            oc.relax();
        }
        let fast = oc.step(dt, false);
        let mut springs = false;
        for s in [&mut self.x, &mut self.y, &mut self.r] {
            s.step(dt.clamp(0.0, 0.1));
            springs |= !s.still();
        }
        fast || springs
    }

    /// Goi moi khung hinh tu App::logic. `hud_on`: buong lai (HUD day man hinh) dang mo -> mat nay nhuong cho mat trong HUD.
    /// Tra ve true khi anh bam vao mat (mo HUD).
    pub fn frame(&mut self, ctx: &egui::Context, hud_on: bool, style: DeepStyle) -> bool {
        let now = ctx.input(|i| i.time);
        if HIDE_ALL.load(Ordering::Relaxed) || hud_on || super::fullscreen_app_active() || crate::gui::preview() {
            // khong goi show_viewport -> egui dong cua so mat; van theo doi trang thai de lan hien sau dung cho
            self.feed(now, style);
            if hud_on {
                self.was_hud = true;
                self.booted = true; // HUD da mo truoc: khong chay khoi dong nua
            }
            self.placed = false;
            self.styled = false;
            self.pass = true;
            return false;
        }
        if self.work.is_none() || now - self.work_at > 5.0 {
            self.work = work_area().or(self.work);
            self.work_at = now;
        }
        let Some((wx, wy, ww, wh, full_h)) = self.work else { return false };
        let sc = ctx.native_pixels_per_point().unwrap_or(1.0).max(full_h / 1080.0).max(0.5);
        let moving = self.feed(now, style);
        let (dw, db) = (ww / sc, wh / sc - 12.0);
        if !self.placed {
            // cho xuat phat: vua dong buong lai -> giua day; lan dau -> giua man (khoi dong); khac -> dung cho
            let start = if self.was_hud {
                Spot::Front
            } else if !self.booted {
                self.oc.start_boot();
                Spot::Boot
            } else {
                pick_spot(self.oc.state, self.oc.deep, self.oc.changing())
            };
            let (sx, sy, sr) = spot_geom(start, dw, db);
            self.x.jump(sx);
            self.y.jump(sy);
            self.r.jump(sr);
            self.placed = true;
            self.was_hud = false;
            self.booted = true;
        }
        let spot = if self.oc.booting() { Spot::Boot } else { pick_spot(self.oc.state, self.oc.deep, self.oc.changing()) };
        let (tx, ty, tr) = spot_geom(spot, dw, db);
        self.x.to = tx;
        self.y.to = ty;
        self.r.to = tr;
        // chuot: lieu theo khi dang co viec; luc nghi cung lieu nhe (hon ban goc), chuot dung thi mat dung
        let (cx, cy) = (wx + self.x.v * sc, wy + self.y.v * sc);
        let rpx = self.r.v * sc;
        let mut hover = false;
        if let Some((mx, my)) = cursor() {
            let (dx, dy) = (mx - cx, my - cy);
            let k = if self.oc.state != EyeState::Ambient || self.oc.deep { 1.0 } else { 0.6 };
            self.oc.look_at(dx / (ww * 0.32) * k, dy / (wh * 0.39) * k);
            hover = dx * dx + dy * dy <= (rpx * 1.15).powi(2);
        }
        let ppp = ctx.pixels_per_point();
        let vp = egui::ViewportBuilder::default()
            .with_title(TITLE)
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_taskbar(false)
            .with_active(false)
            .with_resizable(false)
            .with_mouse_passthrough(true)
            .with_position(egui::pos2(wx / ppp, wy / ppp))
            .with_inner_size(egui::vec2(ww / ppp, wh / ppp));
        let id = egui::ViewportId::from_hash_of("dcb-eye-overlay");
        let mut clicked = false;
        let accent = {
            let v = super::ACC.load(Ordering::Relaxed);
            [((v >> 16) & 255) as f32 / 255.0, ((v >> 8) & 255) as f32 / 255.0, (v & 255) as f32 / 255.0]
        };
        let (sx, sy, sr) = (self.x.v * sc, self.y.v * sc, self.r.v * sc);
        let oc = &self.oc;
        let pass_now = self.pass;
        ctx.show_viewport_immediate(id, vp, |vctx, _class| {
            let vppp = vctx.pixels_per_point();
            egui::CentralPanel::default().frame(egui::Frame::NONE.fill(Color32::TRANSPARENT)).show(vctx, |ui| {
                let full = ui.max_rect();
                let cen = Pos2::new(sx / vppp, sy / vppp);
                let r = sr / vppp;
                let u = oc.uniforms(sr, false, accent);
                if !super::eye3d::paint(ui.painter(), cen, r, full, u) {
                    // GPU khong chay shader: ve dau hieu do ro rang thay vi mat phang
                    ui.painter().circle_stroke(cen, r, egui::Stroke::new(2.0, Color32::from_rgb(255, 80, 80)));
                }
                if !pass_now {
                    let resp = ui.interact(Rect::from_center_size(cen, Vec2::splat(r * 2.3)), ui.scope_id().with("dcb-eye-hit"), egui::Sense::click());
                    if resp.clicked() {
                        clicked = true;
                    }
                }
            });
            // chuot vao mat -> nhan chuot (de bam mo HUD); ra ngoai -> xuyen chuot 100%
            if hover == pass_now {
                vctx.send_viewport_cmd(egui::ViewportCommand::MousePassthrough(!hover));
            }
        });
        self.pass = !hover;
        self.hover = hover;
        if !self.styled {
            self.styled = style_window();
        }
        if moving {
            ctx.request_repaint_after(Duration::from_millis(16));
        } else {
            // dung yen: chi hoi lai trang thai / chuot thua, khong ve lien tuc
            ctx.request_repaint_after(Duration::from_millis(if self.oc.state == EyeState::Ambient { 120 } else { 33 }));
        }
        if clicked {
            self.open_req = true;
        }
        std::mem::take(&mut self.open_req)
    }
}

/// Xem truoc (chup anh khong can man hinh): ve mat o cho `spot` tren nen desktop gia, dung cung ma ve that.
pub fn preview_spot() -> Option<Spot> {
    if !crate::gui::preview() {
        return None;
    }
    match std::env::var("DCB_PREVIEW_OVERLAY").ok()?.as_str() {
        "rest" | "nghi" => Some(Spot::Rest),
        "front" | "truoc" => Some(Spot::Front),
        "deep" | "sau" => Some(Spot::Deep),
        "change" | "bien" => Some(Spot::Change),
        "boot" | "khoi-dong" => Some(Spot::Boot),
        _ => None,
    }
}

impl super::Hud {
    /// DCB_PREVIEW_OVERLAY: nen thu (desktop gia co 1 cua so app) + mat o dung cho, ty le theo khung xem truoc
    pub(super) fn draw_overlay_preview(&mut self, ui: &egui::Ui, full: Rect, spot: Spot) {
        let p = ui.painter();
        // nen thu: gradient + 1 cua so trinh duyet gia + taskbar
        for k in 0..24 {
            let f = k as f32 / 23.0;
            let r = Rect::from_min_max(Pos2::new(full.left(), full.top() + full.height() * f), Pos2::new(full.right(), full.top() + full.height() * (f + 1.0 / 23.0)));
            p.rect_filled(r, 0.0, Color32::from_rgb((70.0 + 60.0 * f) as u8, (90.0 + 40.0 * f) as u8, (120.0 + 30.0 * f) as u8));
        }
        let task_h = 48.0;
        let work = Rect::from_min_max(full.min, Pos2::new(full.right(), full.bottom() - task_h));
        p.rect_filled(Rect::from_min_max(Pos2::new(full.left(), work.bottom()), full.max), 0.0, Color32::from_rgb(28, 30, 36));
        let win = Rect::from_min_max(Pos2::new(work.left() + work.width() * 0.08, work.top() + work.height() * 0.06), Pos2::new(work.right() - work.width() * 0.08, work.bottom() - work.height() * 0.05));
        p.rect_filled(win, 8.0, Color32::from_rgb(246, 247, 249));
        p.rect_filled(Rect::from_min_size(win.min, Vec2::new(win.width(), 40.0)), 8.0, Color32::from_rgb(222, 226, 232));
        p.text(win.min + Vec2::new(18.0, 20.0), egui::Align2::LEFT_CENTER, "Trình duyệt · trang thử (nền thử cho ảnh, không phải màn hình anh)", egui::FontId::proportional(15.0), Color32::from_rgb(60, 64, 72));
        for i in 0..14 {
            let y = win.top() + 80.0 + i as f32 * 34.0;
            if y > win.bottom() - 20.0 {
                break;
            }
            let w = win.width() * (0.35 + 0.5 * ((i * 37 % 11) as f32 / 11.0));
            p.rect_filled(Rect::from_min_size(Pos2::new(win.left() + 40.0, y), Vec2::new(w, 12.0)), 4.0, Color32::from_rgb(200, 205, 214));
        }
        // mat: cung cong thuc cho va scale nhu ban that
        let ppp = ui.ctx().pixels_per_point();
        let sc = (work.height() * ppp / 1080.0).max(ppp);
        let (x, y, r) = spot_geom(spot, work.width() * ppp / sc, work.height() * ppp / sc - 12.0);
        let cen = Pos2::new(work.left() + x * sc / ppp, work.top() + y * sc / ppp);
        let rr = r * sc / ppp;
        let oc = &mut self.oc;
        oc.still = false;
        match spot {
            Spot::Rest => oc.set_state(EyeState::Ambient),
            Spot::Front => oc.set_state(EyeState::Thinking),
            Spot::Deep => {
                oc.set_state(EyeState::Thinking);
                oc.set_deep_time(super::oculus::cue::DEEP_END);
            }
            Spot::Change => {
                oc.set_state(EyeState::Thinking);
                oc.set_deep_time(2.6);
            }
            Spot::Boot => {
                oc.set_state(EyeState::Ambient);
                oc.set_boot_time(std::env::var("DCB_PREVIEW_BOOT").ok().and_then(|v| v.parse().ok()).unwrap_or(1.6));
            }
        }
        if let Ok(l) = std::env::var("DCB_PREVIEW_LOOK") {
            if let Some((a, b)) = l.split_once(',') {
                oc.look.jump(a.trim().parse().unwrap_or(0.0));
                oc.look_y.jump(b.trim().parse().unwrap_or(0.0));
            }
        }
        oc.step(0.0, false);
        let u = oc.uniforms(rr * ppp, false, [CYF[0], CYF[1], CYF[2]]);
        super::eye3d::paint(p, cen, rr, full, u);
    }
}

const CYF: [f32; 3] = [0.14, 0.58, 1.0];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spots_follow_itachi_numbers() {
        // man 1920x1080, taskbar 48: B = 1032 - 12
        let (x, y, r) = spot_geom(Spot::Rest, 1920.0, 1020.0);
        assert_eq!((x, y, r), (1858.0, 978.0, 25.0));
        let (x, y, r) = spot_geom(Spot::Front, 1920.0, 1020.0);
        assert_eq!((x, y, r), (960.0, 902.0, 72.0));
    }

    #[test]
    fn spot_choice() {
        assert_eq!(pick_spot(EyeState::Ambient, false, false), Spot::Rest);
        assert_eq!(pick_spot(EyeState::Listening, false, false), Spot::Front);
        assert_eq!(pick_spot(EyeState::Thinking, true, true), Spot::Change);
        assert_eq!(pick_spot(EyeState::Thinking, true, false), Spot::Deep);
    }
}
