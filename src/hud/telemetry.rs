//! Tách từ hud.rs (t113 P4: chia file lớn, không đổi hành vi).
#![allow(unused_imports)]
use super::*;

/// Duong xu huong: to vung duoi duong + chấm cuoi
pub(super) fn sparkline(p: &egui::Painter, r: Rect, vals: &[f32], max: f32, col: Color32, fill: bool) {
    if vals.len() < 2 || max <= 0.0 {
        p.line_segment([Pos2::new(r.left(), r.bottom()), Pos2::new(r.right(), r.bottom())], Stroke::new(1.0, c(60)));
        return;
    }
    let n = 60usize.max(vals.len());
    let dx = r.width() / (n - 1) as f32;
    let x0 = r.right() - dx * (vals.len() - 1) as f32;
    let pt = |i: usize, v: f32| Pos2::new(x0 + dx * i as f32, r.bottom() - (v / max).clamp(0.0, 1.0) * r.height());
    let pts: Vec<Pos2> = vals.iter().enumerate().map(|(i, v)| pt(i, *v)).collect();
    // nen luoi mo: 50%
    p.line_segment([Pos2::new(r.left(), r.center().y), Pos2::new(r.right(), r.center().y)], Stroke::new(1.0, c(22)));
    p.line_segment([Pos2::new(r.left(), r.bottom()), Pos2::new(r.right(), r.bottom())], Stroke::new(1.0, c(70)));
    if fill {
        let fc = col.gamma_multiply(0.16);
        for w in pts.windows(2) {
            p.add(Shape::convex_polygon(vec![w[0], w[1], Pos2::new(w[1].x, r.bottom()), Pos2::new(w[0].x, r.bottom())], fc, Stroke::NONE));
        }
    }
    p.add(Shape::line(pts.clone(), Stroke::new(1.5, col)));
    if let Some(l) = pts.last() {
        p.circle_filled(*l, 2.4, col);
    }
}

/// Vong gauge: nen vong mo + cung gia tri tu dinh theo chieu kim dong ho
pub(super) fn gauge(p: &egui::Painter, cen: Pos2, r: f32, v: f32, col: Color32) {
    let w = (r * 0.2).max(2.0);
    p.circle_stroke(cen, r, Stroke::new(w, c(32)));
    let a0 = -std::f32::consts::FRAC_PI_2;
    let a1 = a0 + v.clamp(0.0, 1.0) * std::f32::consts::TAU;
    if v > 0.0 {
        p.add(Shape::line(arc_pts(cen, r, a0, a1), Stroke::new(w, col)));
    }
    // vach chia 10%
    for i in 0..10 {
        let a = a0 + i as f32 / 10.0 * std::f32::consts::TAU;
        let (s, cs) = a.sin_cos();
        p.line_segment([Pos2::new(cen.x + cs * (r + w * 0.9), cen.y + s * (r + w * 0.9)), Pos2::new(cen.x + cs * (r + w * 1.5), cen.y + s * (r + w * 1.5))], Stroke::new(1.0, c(90)));
    }
}

/// mau + chu trang thai theo nguong (trang thai khong chi bang mau)
pub(super) fn level(v: f32, warn: f32, crit: f32, crit_word: &'static str) -> (Color32, &'static str) {
    if v >= crit {
        (rgb(RED, 240), crit_word)
    } else if v >= warn {
        (rgb(WARM, 240), "CAO")
    } else {
        (white(235), "")
    }
}

pub(super) fn human_bytes(b: u64) -> String {
    let g = b as f64 / 1_073_741_824.0;
    if g >= 1024.0 { format!("{:.1} TB", g / 1024.0) } else { format!("{:.0} GB", g) }
}
