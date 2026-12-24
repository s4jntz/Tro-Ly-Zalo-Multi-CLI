//! Tách từ hud.rs (t113 P4: chia file lớn, không đổi hành vi).
#![allow(unused_imports)]
use super::*;

pub(super) fn spaced(p: &egui::Painter, pos: Pos2, align: Align2, text: &str, size: f32, color: Color32, gap: f32) -> Rect {
    let mut job = LayoutJob::single_section(text.to_string(), TextFormat { font_id: hud_font(size), color, extra_letter_spacing: gap, ..Default::default() });
    job.wrap.max_width = f32::INFINITY;
    let g = p.layout_job(job);
    let r = align.anchor_size(pos, g.size());
    p.galley(r.min, g, color);
    seen_text(p, text, r, color);
    r
}

/// T137V4: moi chu HUD ve ra trong khung hinh (mua chu khung sau tranh het, bo kiem xem truoc dung de bat de/cat)
pub static FRAME_TEXT: std::sync::Mutex<Vec<Rect>> = std::sync::Mutex::new(Vec::new());
pub(super) fn seen_text(p: &egui::Painter, text: &str, r: Rect, color: Color32) {
    if p.opacity() <= 0.05 || color.a() <= 10 || !p.clip_rect().intersects(r) {
        return;
    }
    FRAME_TEXT.lock().unwrap_or_else(|e| e.into_inner()).push(r.intersect(p.clip_rect()));
    super::inkcheck::text(text, r, p.clip_rect());
}

/// Net phat sang: 3 lop (mo rong, vua, loi)
pub(super) fn glow_line(p: &egui::Painter, pts: Vec<Pos2>, w: f32, a: u8) {
    if super::inkcheck::on() && p.opacity() > 0.05 && a > 40 && p.clip_rect().is_positive() {
        super::inkcheck::ink_path("vien / net sang", &pts, w * 2.4 + 1.0);
    }
    p.add(Shape::line(pts.clone(), Stroke::new(w * 5.0, c(a / 12))));
    p.add(Shape::line(pts.clone(), Stroke::new(w * 2.4, c(a / 5))));
    p.add(Shape::line(pts, Stroke::new(w, c(a))));
}

pub(super) fn arc_pts(center: Pos2, r: f32, a0: f32, a1: f32) -> Vec<Pos2> {
    let n = (((a1 - a0).abs() * r) / 6.0).ceil().max(2.0) as usize;
    (0..=n).map(|i| {
        let a = a0 + (a1 - a0) * i as f32 / n as f32;
        center + Vec2::angled(a) * r
    }).collect()
}

/// Thang chu duy nhat cho ca HUD, tinh tu kich thuoc man hinh (b = co chu than)
#[derive(Clone, Copy)]
pub(super) struct Ty {
    pub(super) b: f32,
}
impl Ty {
    pub(super) fn small(self) -> f32 {
        self.b * 0.8
    }
    pub(super) fn head(self) -> f32 {
        self.b * 1.3
    }
    pub(super) fn gap(self) -> f32 {
        self.b * 0.14
    }
    pub(super) fn row(self) -> f32 {
        self.b * 1.75
    }
    pub(super) fn pad(self) -> f32 {
        self.b * 0.9
    }
    /// phan dau bang (tieu de + vach)
    pub(super) fn head_h(self) -> f32 {
        self.b * 2.9
    }
    pub(super) fn meter_h(self) -> f32 {
        self.b * 2.4
    }
    /// do cao khung chua `content` (phan than)
    pub(super) fn panel_h(self, content: f32) -> f32 {
        self.head_h() + content + self.pad()
    }
}

pub(super) fn text_w(p: &egui::Painter, text: &str, size: f32, gap: f32) -> f32 {
    let mut job = LayoutJob::single_section(text.to_string(), TextFormat { font_id: hud_font(size), extra_letter_spacing: gap, ..Default::default() });
    job.wrap.max_width = f32::INFINITY;
    p.layout_job(job).size().x
}

/// Cat chu cho vua `max_w` (do that, co dau "…")
pub(super) fn fit(p: &egui::Painter, text: &str, size: f32, gap: f32, max_w: f32) -> String {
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
/// Nut tron -/+ am luong giong bot (mau HUD); true = vua bam
pub(super) fn vol_btn(ui: &egui::Ui, p: &egui::Painter, cen: Pos2, r: f32, plus: bool) -> bool {
    let hit = ui.interact(Rect::from_center_size(cen, Vec2::splat(r * 2.0)), ui.scope_id().with(("hud-vol", plus, (cen.y * 0.1) as i32)), Sense::click());
    p.circle_filled(cen, r, Color32::from_rgba_unmultiplied(4, 12, 18, 235));
    p.circle_stroke(cen, r, Stroke::new(if hit.hovered() { 2.2 } else { 1.4 }, if hit.hovered() { white(255) } else { c(220) }));
    let col = if hit.hovered() { white(255) } else { c(245) };
    let a = r * 0.45;
    p.line_segment([cen - Vec2::new(a, 0.0), cen + Vec2::new(a, 0.0)], Stroke::new(2.0, col));
    if plus {
        p.line_segment([cen - Vec2::new(0.0, a), cen + Vec2::new(0.0, a)], Stroke::new(2.0, col));
    }
    if hit.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    hit.clicked()
}

/// Nut DUNG NOI (anh yeu cau 17/12/2026): vien mau HUD dang chay, nhip nhe; true = vua bam
pub(super) fn stop_pill(ui: &egui::Ui, p: &egui::Painter, r: Rect, t: f32, ty: &Ty) -> bool {
    let hit = ui.interact(r, ui.scope_id().with("hud-stop-speak"), Sense::click());
    let pulse = 0.6 + 0.4 * (t * 5.0).sin().abs();
    p.rect_filled(r, r.height() * 0.5, Color32::from_rgba_unmultiplied(4, 12, 18, 240));
    super::inkcheck::plate(r);
    p.rect_stroke(r, r.height() * 0.5, Stroke::new(if hit.hovered() { 2.4 } else { 1.6 }, c((255.0 * pulse) as u8)), egui::StrokeKind::Inside);
    let sq = r.height() * 0.32;
    let sc = Pos2::new(r.left() + r.height() * 0.62, r.center().y);
    p.rect_filled(Rect::from_center_size(sc, Vec2::splat(sq)), 1.5, if hit.hovered() { white(255) } else { c(250) });
    put(p, Pos2::new((sc.x + sq + r.right()) / 2.0, r.center().y), Align2::CENTER_CENTER, "DỪNG NÓI", ty.small(), if hit.hovered() { white(255) } else { white(235) }, ty.gap() * 1.5, r.width() - r.height());
    if hit.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    hit.clicked()
}

/// T137V5B: "HH:MM" = 1 galley 3 doan; giay le dau ":" mo di (truoc: o mau nen de len giua chu
/// -> font moi co cham duoi o chan so nen chi che cham tren va lo ca mieng che)
#[allow(clippy::too_many_arguments)]
pub(super) fn put_clock(p: &egui::Painter, pos: Pos2, align: Align2, h: u32, m: u32, size: f32, color: Color32, gap: f32, max_w: f32, dim: bool) -> Rect {
    let text = format!("{h:02}:{m:02}");
    let w = text_w(p, &text, size, gap);
    let k = if w > max_w && w > 0.0 { (max_w / w).max(0.4) } else { 1.0 };
    let (size, gap) = (size * k, gap * k);
    let fmt = |col: Color32| TextFormat { font_id: hud_font(size), color: col, extra_letter_spacing: gap, ..Default::default() };
    let mut job = LayoutJob::default();
    job.append(&format!("{h:02}"), 0.0, fmt(color));
    job.append(":", 0.0, fmt(if dim { color.gamma_multiply(0.22) } else { color }));
    job.append(&format!("{m:02}"), 0.0, fmt(color));
    job.wrap.max_width = f32::INFINITY;
    let g = p.layout_job(job);
    let r = align.anchor_size(pos, g.size());
    p.galley(r.min, g, color);
    seen_text(p, &text, r, color);
    r
}

/// dau ":" dong ho mo o giay le; giam chuyen dong thi dung yen. Xem truoc: DCB_PREVIEW_SEC=odd|even
pub(super) fn colon_dim(sec: u32) -> bool {
    if crate::gui::preview() {
        match std::env::var("DCB_PREVIEW_SEC").as_deref() {
            Ok("odd") => return true,
            Ok("even") => return false,
            _ => {}
        }
    }
    !super::persist::reduce_motion() && sec % 2 == 1
}

pub(super) fn put(p: &egui::Painter, pos: Pos2, align: Align2, text: &str, size: f32, color: Color32, gap: f32, max_w: f32) -> Rect {
    spaced(p, pos, align, &fit(p, text, size, gap, max_w), size, color, gap)
}

/// Ve chu, thu nho co chu (khong cat) neu rong hon max_w
pub(super) fn put_shrink(p: &egui::Painter, pos: Pos2, align: Align2, text: &str, size: f32, color: Color32, gap: f32, max_w: f32) -> Rect {
    let w = text_w(p, text, size, gap);
    let k = if w > max_w && w > 0.0 { (max_w / w).max(0.4) } else { 1.0 };
    spaced(p, pos, align, text, size * k, color, gap * k)
}

/// Khung bang co goc vat; tra ve vung than (da tru dau bang va le)
pub(super) fn frame(p: &egui::Painter, r: Rect, title: &str, right_title: bool, ty: Ty) -> Rect {
    frame_r(p, r, title, right_title, ty, 0.0)
}

/// `reserve`: chua cho ben trai tieu de (nhan nhu "2 CHO ANH")
/// Ban xem truoc: ghi vi tri chu tieu de / huy hieu cua cac the HUD de bo kiem bo cuc bat chu de chu
/// (anh 14/12: huy hieu "CHO ANH" de len tieu de VIEC DANG MO ma bo kiem khong bat)
pub static LABELS: std::sync::Mutex<Vec<(String, Rect)>> = std::sync::Mutex::new(Vec::new());
pub(super) fn note_label(p: &egui::Painter, name: &str, r: Rect) {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    // T137V4: bang dang an (vung ve rong / mo han) khong tinh
    if *ON.get_or_init(|| std::env::args().any(|a| a == "--preview")) && r.is_positive() && p.opacity() > 0.05 && p.clip_rect().intersects(r) {
        LABELS.lock().unwrap_or_else(|e| e.into_inner()).push((name.to_string(), r));
    }
}

pub(super) fn frame_r(p: &egui::Painter, r: Rect, title: &str, right_title: bool, ty: Ty, reserve: f32) -> Rect {
    // T137: mat kinh hinh thang (nghieng ve phia giua man), vat 2 goc sang, tieu de + vach nhan ngan
    let k = ty.b * 0.9;
    let side = side_of(p, r);
    let s = if side == 0.0 { 0.0 } else { (r.height() * 0.035).min(ty.pad() * 0.75) };
    let pts = panel_shape(r, side, k, s);
    glass_fill(p, &pts, r);
    if p.opacity() > 0.5 {
        super::guide::note_title(title, r);
    }
    // tia sang cham quanh vien khung (pha theo tieu de de cac khung khong chay dong deu)
    let t = p.ctx().input(|i| i.time) as f32;
    let ph = title.bytes().fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32)) as f32 / 977.0;
    fx_path(p, &pts, t, 0.06, ph.fract(), 0.09, 1.4, true);
    let mut closed = pts.clone();
    closed.push(pts[0]);
    glow_line(p, closed, 1.1, 175);
    let cuts: [usize; 2] = if side > 0.0 { [0, 3] } else { [1, 4] };
    for a in cuts {
        corner_glint(p, &pts, a, ty.b * 2.2, 255);
    }
    let pad = ty.pad();
    // T137V2: tieu de cach vien tren rong hon; bang ben phai (mep trai bi ha xuong s) thi ha theo
    let drop = if (side > 0.0 && !right_title) || (side < 0.0 && right_title) { s } else { 0.0 };
    let yt = r.top() + ty.head_h() * 0.5 + drop * 0.6;
    let mw = r.width() - 2.0 * pad - reserve;
    let tr = super::with_title(|| {
        if right_title {
            put_shrink(p, Pos2::new(r.right() - pad, yt), Align2::RIGHT_CENTER, title, ty.head(), white(240), ty.gap() * 1.6, mw)
        } else {
            put_shrink(p, Pos2::new(r.left() + pad, yt), Align2::LEFT_CENTER, title, ty.head(), white(240), ty.gap() * 1.6, mw)
        }
    });
    note_label(p, &format!("tiêu đề {title}"), tr);
    let yl = r.top() + ty.head_h() * 0.86 + drop * 0.3;
    p.line_segment([Pos2::new(r.left() + pad * 0.8, yl), Pos2::new(r.right() - pad * 0.8, yl)], Stroke::new(1.0, c(55)));
    let bw = ty.b * 3.2;
    let bx = if right_title { r.right() - pad * 0.8 - bw } else { r.left() + pad * 0.8 };
    p.line_segment([Pos2::new(bx, yl), Pos2::new(bx + bw, yl)], Stroke::new(2.4, c(235)));
    Rect::from_min_max(Pos2::new(r.left() + pad, r.top() + ty.head_h()), Pos2::new(r.right() - pad, r.bottom() - pad))
}

/// Dong khoa - gia tri trong vung than `inn`, y = tam dong
pub(super) fn row(p: &egui::Painter, inn: Rect, y: f32, k: &str, v: &str, vc: Color32, ty: Ty) {
    let kr = spaced(p, Pos2::new(inn.left(), y), Align2::LEFT_CENTER, k, ty.b, c(230), ty.gap());
    put(p, Pos2::new(inn.right(), y), Align2::RIGHT_CENTER, v, ty.b, vc, ty.gap(), inn.right() - kr.right() - ty.b);
}

/// Tia sang chay doc 1 duong khep kin (nhieu dinh): toc do = phan chu vi / giay, len = phan chu vi.
/// accent = mau trang thai (co quang), nguoc lai trang mo
pub(super) fn fx_path(p: &egui::Painter, pts: &[Pos2], t: f32, speed: f32, phase: f32, len: f32, w: f32, accent: bool) {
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

pub(super) const WEEKDAY: [&str; 7] = ["THỨ HAI", "THỨ BA", "THỨ TƯ", "THỨ NĂM", "THỨ SÁU", "THỨ BẢY", "CHỦ NHẬT"];

/// Ket qua tuong tac tren HUD
pub enum HudAction {
    None,
    Exit,
}

/// Tu an / hien khung: moi khung dung len lech pha nhe RV_STEP giay, moi khung RV_DUR giay
/// (anh: diu mat, 250-400 ms, 14/12/2026)
pub(super) const RV_DUR: f32 = 0.36;
/// moi khung cung nhip (anh yeu cau 15/12/2026: cot trai truot trai, cot phai truot phai, lich khep cung luc)
pub(super) const RV_STEP: f32 = 0.0;
pub(super) const RV_MAX: f32 = RV_DUR;
/// Do tre an khi chuot roi HUD (giay), tranh nhap nhay
pub(super) const RV_DELAY: f64 = 1.5;
/// An roi hien lai trong chung nay giay: chi mo dan nhanh, khong chay hieu ung lon
pub(super) const RV_QUICK: f64 = 10.0;

/// So hieu ung hien khung (anh: ~20 loai, ngau nhien rieng tung o, 14/12)
pub const FX_N: u8 = 20;
/// Hieu ung "giai ma chu" (tieu de trang mo chay chu giai ma khi boc trung)
pub(super) const FX_DECODE: u8 = 16;

pub(super) fn h01(a: u32, b: u32, s: u32) -> f32 {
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
pub(super) fn fx_layer(ctx: &egui::Context) -> egui::Painter {
    ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("hud-reveal")))
}

/// The trong trang mo tren HUD: hieu ung rieng tung the theo hat giong lan mo trang
pub(super) static CARD_SEED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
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

pub(super) fn ease(k: f32) -> f32 {
    1.0 - (1.0 - k.clamp(0.0, 1.0)).powi(3)
}

pub(super) fn lerp_rect(a: Rect, b: Rect, k: f32) -> Rect {
    Rect::from_min_max(a.min + (b.min - a.min) * k, a.max + (b.max - a.max) * k)
}

/// Re chuot kieu "khoa muc tieu": 4 goc thu vao quanh o + (tuy chon) tia sang quet ngang. `a` = 0..1 theo hoat canh.
pub(super) fn fx_hover(p: &egui::Painter, r: Rect, a: f32, t: f32, ty: Ty, sweep: bool) {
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
pub(super) fn fx_trace(p: &egui::Painter, r: Rect, t: f32, phase: f32) {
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
pub(super) fn fx_frame(p: &egui::Painter, r: Rect, a: f32, t: f32, ty: Ty) {
    p.rect_filled(r, 0.0, dk(0.09, (170.0 * a) as u8));
    glow_line(p, vec![r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()], 1.4, (220.0 * a) as u8);
    fx_hover(p, r, a, t, ty, false);
    let y = r.top() + r.height() * (t * 2.2).fract();
    p.line_segment([Pos2::new(r.left(), y), Pos2::new(r.right(), y)], Stroke::new(2.0, c((150.0 * a) as u8)));
}

/// Tieu de hien kieu "giai ma": k = 0..1
pub(super) fn decode(title: &str, k: f32, t: f32) -> String {
    let n = title.chars().count();
    let shown = (n as f32 * k).floor() as usize;
    if shown >= n {
        return title.to_string();
    }
    pub(super) const G: &[char] = &['0', '1', '#', '/', '<', '>', '=', '%', '*', '+'];
    let seed = (t * 40.0) as usize;
    title.chars().enumerate().map(|(i, ch)| if i < shown || ch == ' ' { ch } else if i < shown + 4 { G[(seed + i * 7) % G.len()] } else { ' ' }).collect()
}

/// Nut HUD nho (khung goc vuong, chu gian cach). Tra ve true khi bam.
pub(super) fn hud_button(p: &egui::Painter, ui: &egui::Ui, center: Pos2, text: &str, ty: Ty, id: &str) -> (bool, Rect) {
    let bw = text_w(p, text, ty.small(), ty.gap() * 1.5) + ty.b * 1.6;
    let r = Rect::from_center_size(center - Vec2::new(bw / 2.0, 0.0), Vec2::new(bw, ty.b * 1.7));
    let hit = ui.interact(r, ui.scope_id().with(("hud-btn", id)), Sense::click());
    p.rect_filled(r, 3.0, dk(0.09, 235));
    p.rect_stroke(r, 3.0, Stroke::new(1.0, if hit.hovered() { white(240) } else { c(140) }), egui::StrokeKind::Inside);
    fx_hover(p, r, ui.ctx().animate_bool_with_time(hit.id, hit.hovered(), 0.18), ui.input(|i| i.time) as f32, ty, true);
    put(p, r.center(), Align2::CENTER_CENTER, text, ty.small(), if hit.hovered() { white(255) } else { c(220) }, ty.gap() * 1.5, bw);
    (hit.on_hover_cursor(egui::CursorIcon::PointingHand).clicked(), r)
}

/// Khung khu lam viec (trang mo trong HUD): tieu de + nut DONG o goc phai. Tra ve (vung noi dung, bam dong?)
pub(super) fn draw_work(p: &egui::Painter, ui: &egui::Ui, r: Rect, title: &str, ty: Ty) -> (Rect, bool) {
    let y = r.top() + ty.head_h() * 0.45;
    let bw = text_w(p, "✕ ĐÓNG", ty.small(), ty.gap() * 1.5) + ty.b * 1.6;
    let inn = frame_r(p, r, title, false, ty, bw + ty.b * 0.6);
    let (close, _) = hud_button(p, ui, Pos2::new(r.right() - ty.pad(), y), "✕ ĐÓNG", ty, "work-close");
    // noi dung: chua le trong khung, tranh duong goc vat
    let body = Rect::from_min_max(Pos2::new(inn.left(), inn.top() + ty.b * 0.3), Pos2::new(inn.right(), inn.bottom()));
    (body, close)
}

/// Nen (T137): toi, 1 quang rat mo o giua troi cham; khung vien quanh man
pub(super) fn draw_grid(p: &egui::Painter, full: Rect, ty: Ty, t: f32) {
    let cen = full.center() + Vec2::new((t * 0.05).sin() * full.width() * 0.04, (t * 0.04).cos() * full.height() * 0.03);
    let reach = full.width().max(full.height()) * 0.55;
    // it lop (moi lop phu ca man ton GPU): 4 lop
    for k in 1..5 {
        let f = k as f32 / 5.0;
        p.circle_filled(cen, reach * (1.0 - f * 0.9), dk(0.22 * f, (4.0 + 8.0 * f) as u8));
    }
    draw_bezel(p, full, ty, t);
}

/// "Nova" -> "N. O. V. A" (cham giua cac chu, khong cham cuoi — anh yeu cau 15/12/2026)
pub(super) fn dotted(name: &str) -> String {
    name.to_uppercase().chars().filter(|ch| !ch.is_whitespace() && *ch != '"').map(String::from).collect::<Vec<_>>().join(". ")
}

/// Ten bot + phu de; tra ve day cua khoi
pub(super) fn draw_title(p: &egui::Painter, x: f32, top: f32, ty: Ty, d: &HudData, max_w: f32) -> f32 {
    let word = dotted(&d.bot);
    let r1 = put_shrink(p, Pos2::new(x, top), Align2::CENTER_TOP, &word, ty.b * 1.7, white(240), ty.b * 0.55, max_w);
    let r2 = put_shrink(p, Pos2::new(x, r1.bottom() + ty.b * 0.35), Align2::CENTER_TOP, &if d.tagline.is_empty() { format!("TRỢ LÝ RIÊNG CỦA {}", d.owner.to_uppercase()) } else { format!("TRỢ LÝ RIÊNG CỦA {} · {}", d.owner.to_uppercase(), d.tagline.to_uppercase()) }, ty.small(), c(200), ty.gap() * 2.0, max_w);
    r2.bottom()
}

/// Dong ho (gio lon + ngay + may); x theo canh `ax`; tra ve day khoi
pub(super) fn draw_clock(p: &egui::Painter, x: f32, top: f32, ax: egui::Align, ty: Ty, d: &HudData, max_w: f32) -> f32 {
    let now = Local::now();
    let a = Align2([ax, egui::Align::Min]);
    let cr = with_num(|| put_clock(p, Pos2::new(x, top), a, now.hour(), now.minute(), ty.b * 5.0, white(240), ty.b * 0.1, max_w, colon_dim(now.second())));
    let date = format!("{}, {} THÁNG {}, {}", WEEKDAY[now.weekday().num_days_from_monday() as usize], now.day(), now.month(), now.year());
    let r2 = put_shrink(p, Pos2::new(x, cr.bottom() + ty.b * 0.5), a, &date, ty.b, c(230), ty.gap() * 1.5, max_w);
    let r3 = put(p, Pos2::new(x, r2.bottom() + ty.b * 0.3), a, &format!("DCB · {}", d.host), ty.small(), c(170), ty.gap() * 1.5, max_w);
    let wx_ph = weather_placeholder(&d.weather_city);
    let wx = if d.weather.is_empty() { wx_ph.as_str() } else { d.weather.as_str() };
    let r4 = put_shrink(p, Pos2::new(x, r3.bottom() + ty.b * 0.35), a, wx, ty.small(), white(215), ty.gap() * 1.5, max_w);
    r4.bottom()
}
pub(super) fn sys_h(ty: Ty) -> f32 {
    ty.panel_h(7.0 * ty.row())
}
/// Ve bang HE THONG; tra ve o dong CANH PHONG (bam de bat/tat)
pub(super) fn draw_system(p: &egui::Painter, r: Rect, ty: Ty, d: &HudData) -> Rect {
    let inn = frame(p, r, "HỆ THỐNG", false, ty);
    let ok = |b: bool| if b { white(235) } else { rgb(WARM, 240) };
    let rows = [
        ("ZALO", d.zalo_text.clone(), ok(d.zalo)),
        ("TELEGRAM", match d.tg { None => "CHƯA BẬT".into(), Some(true) => "ĐÃ KẾT NỐI".into(), Some(false) => if d.tg_paired { "MẤT KẾT NỐI".into() } else { "CHƯA GHÉP".into() } }, match d.tg { None => c(160), Some(b) => ok(b) }),
        ("PRIMARY", d.primary.clone(), ok(d.primary_state != 0)),
        ("BRAIN", if d.brain_ok { "TRỰC TUYẾN".into() } else { "MẤT KẾT NỐI".into() }, ok(d.brain_ok)),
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

pub(super) fn tel_h(ty: Ty) -> f32 {
    ty.panel_h(4.0 * ty.meter_h() + 3.0 * ty.row() * 0.85)
}
pub(super) fn draw_telemetry(p: &egui::Painter, r: Rect, ty: Ty, d: &HudData) {
    // anh 19/12 12:37: so lieu truc quan, ro rang hon — moi chi so 1 o: so lon + don vi + xu huong 60 giay,
    // o dia dang vong gauge, mang tach 2 mau xuong/len, vuot nguong doi mau KEM chu (CAO / DAY)
    let inn = frame(p, r, "TELEMETRY", false, ty);
    let (w, h) = (inn.width(), inn.height());
    let g = ty.b * 0.9;
    let half = (w - g) / 2.0;
    let ha = h * 0.36;
    let hb = h * 0.29;
    let hc = h * 0.25;
    // ---- hang 1: CPU | BO NHO ----
    for (k, (name, v, hist)) in [("CPU", d.cpu, &d.hist[0]), ("BỘ NHỚ", d.ram, &d.hist[1])].into_iter().enumerate() {
        let x = inn.left() + k as f32 * (half + g);
        let top = inn.top();
        let (col, word) = level(v, 0.75, 0.9, "QUÁ TẢI");
        let lr = spaced(p, Pos2::new(x, top + ty.small() * 0.6), Align2::LEFT_CENTER, name, ty.small(), c(225), ty.gap());
        if !word.is_empty() {
            spaced(p, Pos2::new(x + half, top + ty.small() * 0.6), Align2::RIGHT_CENTER, word, ty.small(), col, ty.gap());
        }
        let big = (ha * 0.38).min(ty.b * 2.4);
        // so lon ben trai (chua san 3 chu so de duong xu huong khong nhay), xu huong 60 giay ben phai cung chieu cao
        let ny = (lr.bottom() + top + ha) / 2.0;
        let nr = with_num(|| p.text(Pos2::new(x, ny), Align2::LEFT_CENTER, format!("{:.0}", v * 100.0), hud_font(big), col));
        seen_text(p, "số %", nr, col);
        let pr = p.text(Pos2::new(nr.right() + ty.b * 0.15, nr.bottom() - big * 0.14), Align2::LEFT_BOTTOM, "%", hud_font(ty.small()), c(200));
        let nw = with_num(|| text_w(p, "100", big, 0.0));
        let sx = (x + nw + ty.b * 1.6).max(pr.right() + ty.b * 0.6);
        let sr = Rect::from_min_max(Pos2::new(sx, ny - big * 0.42), Pos2::new(x + half, ny + big * 0.42));
        sparkline(p, sr, hist, 1.0, if word.is_empty() { c(230) } else { col }, true);
    }
    // ---- hang 2: O D | NAS (vong gauge) ----
    let yb = inn.top() + ha;
    p.line_segment([Pos2::new(inn.left(), yb), Pos2::new(inn.right(), yb)], Stroke::new(1.0, c(40)));
    let name2 = if d.disk2_name.is_empty() { "NAS" } else { d.disk2_name.as_str() };
    for (k, (name, v, sp)) in [("Ổ D", Some(d.disk_d), d.space[0]), (name2, d.disk_z, d.space[1])].into_iter().enumerate() {
        let x = inn.left() + k as f32 * (half + g);
        let cy = yb + hb / 2.0;
        let rr = (hb * 0.30).min(half * 0.2);
        let cen = Pos2::new(x + rr + ty.b * 0.4, cy);
        let tx = cen.x + rr + ty.b * 1.1;
        let tw = x + half - tx;
        match v {
            Some(v) => {
                let (col, word) = level(v, 0.8, 0.9, "GẦN ĐẦY");
                gauge(p, cen, rr, v, col);
                with_num(|| p.text(cen, Align2::CENTER_CENTER, format!("{:.0}", v * 100.0), hud_font((rr * 0.78).max(ty.small())), col));
                put(p, Pos2::new(tx, cy - ty.b * 0.85), Align2::LEFT_CENTER, &if word.is_empty() { name.to_string() } else { format!("{name} · {word}") }, ty.small(), if word.is_empty() { c(225) } else { col }, ty.gap(), tw);
                let (free, total) = sp.unwrap_or((0, 0));
                with_num(|| {
                    put(p, Pos2::new(tx, cy + ty.b * 0.05), Align2::LEFT_CENTER, &format!("TRỐNG {}", human_bytes(free)), ty.small(), white(225), ty.gap(), tw);
                    put(p, Pos2::new(tx, cy + ty.b * 0.95), Align2::LEFT_CENTER, &format!("/ {}", human_bytes(total)), ty.small(), c(160), ty.gap(), tw);
                });
            }
            None => {
                gauge(p, cen, rr, 0.0, rgb(WARM, 240));
                put(p, Pos2::new(tx, cy - ty.b * 0.45), Align2::LEFT_CENTER, name, ty.small(), c(225), ty.gap(), tw);
                put(p, Pos2::new(tx, cy + ty.b * 0.45), Align2::LEFT_CENTER, if name == "USB" { "CHƯA CẮM" } else { "MẤT KẾT NỐI" }, ty.small(), rgb(WARM, 240), ty.gap(), tw);
            }
        }
    }
    // ---- hang 3: MANG (xuong accent, len cam) ----
    let yc = yb + hb;
    p.line_segment([Pos2::new(inn.left(), yc), Pos2::new(inn.right(), yc)], Stroke::new(1.0, c(40)));
    let ly = yc + ty.small() * 0.9;
    let lr = spaced(p, Pos2::new(inn.left(), ly), Align2::LEFT_CENTER, "MẠNG", ty.small(), c(225), ty.gap());
    let up_s = format!("↑ {}", human_rate(d.net_up));
    let dn_s = format!("↓ {}", human_rate(d.net_down));
    let ur = with_num(|| spaced(p, Pos2::new(inn.right(), ly), Align2::RIGHT_CENTER, &up_s, ty.small(), rgb(WARM, 240), ty.gap()));
    with_num(|| spaced(p, Pos2::new(ur.left() - ty.b, ly), Align2::RIGHT_CENTER, &dn_s, ty.small(), white(235), ty.gap()));
    let _ = lr;
    let nr = Rect::from_min_max(Pos2::new(inn.left(), ly + ty.small() * 0.9), Pos2::new(inn.right(), yc + hc - ty.b * 0.2));
    let mx = d.hist[2].iter().chain(d.hist[3].iter()).cloned().fold(32.0 * 1024.0, f32::max) * 1.15;
    sparkline(p, nr, &d.hist[2], mx, c(230), true);
    sparkline(p, nr, &d.hist[3], mx, rgb(WARM, 230), false);
    // ---- chan: may chay bao lau + so tien trinh ----
    let up = d.up_secs;
    let uptime = if up >= 86400 { format!("{} NGÀY {:02}:{:02}", up / 86400, up / 3600 % 24, up / 60 % 60) } else { format!("{:02}:{:02}:{:02}", up / 3600, up / 60 % 60, up % 60) };
    let fy = (yc + hc + inn.bottom()) / 2.0;
    let kr = spaced(p, Pos2::new(inn.left(), fy), Align2::LEFT_CENTER, "MÁY CHẠY", ty.small(), c(200), ty.gap());
    with_num(|| spaced(p, Pos2::new(kr.right() + ty.b * 0.6, fy), Align2::LEFT_CENTER, &uptime, ty.small(), white(225), ty.gap()));
    with_num(|| spaced(p, Pos2::new(inn.right(), fy), Align2::RIGHT_CENTER, &format!("{} TIẾN TRÌNH", d.procs), ty.small(), c(200), ty.gap()));
}

pub(super) fn cal_cell_h(ty: Ty) -> f32 {
    ty.row() * 0.9
}
/// phan co dinh cua bang LICH (dau bang + thu + luoi 6 tuan + dong SAP TOI), chua tinh cac dong viec
pub(super) fn sched_fixed(ty: Ty) -> f32 {
    ty.panel_h(ty.row() * 0.8 + 6.0 * cal_cell_h(ty) + ty.row() * 1.05)
}

pub(super) enum CalAct {
    Shift(i32),
    Today,
    Day(chrono::NaiveDate),
}

/// Lich ca thang + SAP TOI. Bam ‹ › doi thang, bam ten thang ve thang nay, bam 1 ngay xem viec ngay do.
/// `ui` = None: chi ve (ban to luc an HUD, khong bam duoc)
pub(super) fn draw_schedule(p: &egui::Painter, ui: Option<&egui::Ui>, r: Rect, ty: Ty, d: &HudData, ym: (i32, u32), sel: Option<chrono::NaiveDate>, rows_n: usize) -> Option<CalAct> {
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



pub(super) fn mail_h(ty: Ty) -> f32 {
    ty.panel_h(4.0 * ty.row())
}

/// Bieu tuong ung dung trong o MANG XA HOI (ve bang net, cung mau HUD)
pub(super) fn app_icon(p: &egui::Painter, ctr: Pos2, s: f32, app: usize, col: Color32) {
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

/// O "MANG XA HOI" (anh 14/12): moi ung dung 1 khoi 2 dong co icon, huy hieu so,
/// dong duoi = thong bao moi nhat. Tra ve ung dung duoc bam (0 Gmail, 1 Facebook).
pub(super) fn draw_social(p: &egui::Painter, ui: &egui::Ui, r: Rect, ty: Ty, d: &HudData) -> Option<usize> {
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
        note_label(p, &format!("{name} tên"), nr);
        if !badge.is_empty() {
            let bw = inn.right() - nr.right() - ty.b;
            let b = put(p, Pos2::new(inn.right(), y1), Align2::RIGHT_CENTER, &badge, ty.small(), rgb(WARM, 240), ty.gap(), bw);
            note_label(p, &format!("{name} huy hiệu"), b);
        }
        let l = put(p, Pos2::new(x, y0 + ty.row() * 1.45), Align2::LEFT_CENTER, &sub, ty.small(), sc, ty.gap() * 0.5, inn.right() - x);
        note_label(p, &format!("{name} dòng tin"), l);
    }
    hit
}

/// Cua so hoan tac sau khi bam Done (giay)
pub(super) const UNDO_S: f64 = 10.0;


/// Nut gon tren HUD (anh 15/12/2026)
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Quick {
    Task,
    History,
    Sentry,
    SentrySet,
    Silence,
    Primary,
}

/// Cao bang NHANH (3 hang nut co chu phu). 21/12 22:29 anh chup: 4 hang cu qua thap, chu phu nut PRIMARY dinh day nut
/// -> 4.6 hang; bang MAIL ben canh cao theo (cung hang luoi).
pub(super) fn quick_h(ty: Ty) -> f32 {
    ty.panel_h(ty.row() * 5.4)
}

/// Bang NHANH: TASK · HISTORY (bat ra trong HUD) / SENTRY ON/OFF + ⚙ (cua so canh phong) / PRIMARY (doi Claude <-> Antigravity, T126)
pub(super) fn draw_quick(p: &egui::Painter, ui: &egui::Ui, r: Rect, ty: Ty, d: &HudData, open: Option<HudPanel>) -> Option<(Quick, Rect)> {
    let inn = frame_r(p, r, "NHANH", false, ty, 0.0);
    let g = ty.b * 0.6;
    let bh = ((inn.height() - 2.0 * g) / 3.0).max(ty.b * 2.1);
    let bw = (inn.width() - g) / 2.0;
    let waiting = d.tasks.iter().filter(|t| t.1).count();
    // so viec CHUA XONG: viec anh vua bam Done (con 10 giay hoan tac, gach ngang) khong tinh (anh chup 21/12 22:29: "5 việc")
    let open_n = (0..d.tasks.len()).filter(|i| !d.task_struck.get(*i).copied().unwrap_or(false)).count();
    let sentry_on = d.sentry.is_some();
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
            // T137V2: khoi 2 dong dat GIUA nut, le tren = le duoi (truoc: chu dinh mep tren)
            let (ls, ss2, lg) = (ty.small() * 1.05, ty.small() * 0.8, ty.b * 0.3);
            let top = rc.center().y - (ls + lg + ss2) / 2.0;
            put_shrink(p, Pos2::new(rc.center().x, top + ls / 2.0), Align2::CENTER_CENTER, label, ls, tc, ty.gap() * 1.5, rc.width() - ty.b);
            put_shrink(p, Pos2::new(rc.center().x, top + ls + lg + ss2 / 2.0), Align2::CENTER_CENTER, sub, ss2, if accent.is_some() { tc } else { c(170) }, ty.gap(), rc.width() - ty.b);
        }
        if hit.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            out = Some((q, rc));
        }
    };
    let tsub = if waiting > 0 { format!("{open_n} VIỆC · {waiting} CHỜ ANH") } else { format!("{open_n} VIỆC") };
    btn(cell(0, 0), "task", "TASK", &tsub, open == Some(HudPanel::Tasks), (waiting > 0).then(|| rgb(WARM, 240)), Quick::Task);
    btn(cell(0, 1), "hist", "HISTORY", &format!("{} LỆNH", d.cmds.len()), open == Some(HudPanel::Cmds), None, Quick::History);
    // SENTRY: ca hang duoi; o ON/OFF + nut ⚙ vuong nho ben phai (mo cua so canh phong: xem webcam + ve vung)
    let sr = Rect::from_min_max(cell(1, 0).min, cell(1, 1).max);
    let gw = bh.min(sr.width() * 0.34);
    let (mr, gr) = (Rect::from_min_max(sr.min, Pos2::new(sr.right() - gw - g * 0.5, sr.bottom())), Rect::from_min_max(Pos2::new(sr.right() - gw, sr.top()), sr.max));
    let talking = crate::sentry_voice::is_speaking();
    btn(mr, "sentry", "SENTRY", if talking { "BẤM ĐỂ TẮT GIỌNG" } else if sentry_on { "ON" } else { "OFF" }, sentry_on, sentry_on.then_some(red), if talking { Quick::Silence } else { Quick::Sentry });
    btn(gr, "sentry-set", "⚙", "", set_open, None, Quick::SentrySet);
    // PRIMARY: ca hang thu 3; hien ai dang la Primary, bam de doi (co hop xac nhan)
    let pr = Rect::from_min_max(cell(2, 0).min, cell(2, 1).max);
    let who = if d.primary_anti { "ANTIGRAVITY · BẤM ĐỂ VỀ CLAUDE".to_string() } else { format!("CLAUDE · {} · BẤM ĐỂ ĐỔI", d.primary) };
    btn(pr, "primary", "PRIMARY", &who, false, d.primary_anti.then(|| rgb(WARM, 240)), Quick::Primary);
    out
}


/// Bang danh sach trang (man hinh ngang); bam 1 lan de mo ngay trong HUD
pub(super) fn draw_pages(p: &egui::Painter, ui: &egui::Ui, r: Rect, ty: Ty, pages: &[&str], warn: &[bool], sel: Option<usize>) -> Option<(usize, Rect)> {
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
        let w = warn.get(i).copied().unwrap_or(false);
        put(p, Pos2::new(x, y), Align2::LEFT_CENTER, &name.to_uppercase(), ty.b, col, ty.gap(), inn.right() - x - if w { ty.b * 1.2 } else { 0.0 });
        if w {
            // trang can anh xu ly (thieu buoc thiet lap, sao luu / plugin loi): cham cam o mep phai
            p.circle_filled(Pos2::new(inn.right() - ty.b * 0.4, y), ty.b * 0.24, rgb(WARM, 240));
        }
        if hit.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            out = Some((i, rect));
        }
    }
    out
}
