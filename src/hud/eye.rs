//! T137: HUD kiểu buồng lái — khung viền quanh màn, bảng nghiêng
//! phối cảnh có góc vát + viền sáng, ô đồng hồ giữa cạnh trên, mắt ở giữa xoay theo chuột (lò xo), thanh nút dưới.
//! Khung / bảng / nút vẽ bằng egui theo ITACHI (MIT, ghi nguồn trong THIRD_PARTY_LICENSES.md); mắt, kính và khung kim loại
//! chép + chuyển ngữ shader của ITACHI (eye3d.frag, fx2d.frag). Hoa văn Sharingan: xem THIRD_PARTY_LICENSES.md.
//! Không dùng tên / logo ITACHI. Mọi số liệu vẽ ra là dữ liệu thật của HUD.
#![allow(unused_imports)]
use super::*;

/// Khung nằm bên nào màn (so tâm khung với tâm vùng vẽ): -1 trái, 1 phải, 0 giữa (hộp thoại, khu làm việc)
pub(super) fn side_of(p: &egui::Painter, r: Rect) -> f32 {
    let full = p.clip_rect();
    if !full.is_finite() || full.width() < 10.0 || !r.is_finite() {
        return 0.0;
    }
    let dx = r.center().x - full.center().x;
    if dx < -full.width() * 0.12 {
        -1.0
    } else if dx > full.width() * 0.12 {
        1.0
    } else {
        0.0
    }
}

/// Đường bao bảng: hình thang (cạnh phía trong màn thấp hơn `s` ở trên và dưới = nghiêng phối cảnh), vát 2 góc `k`.
/// Trái: vát góc trên-trong + dưới-ngoài; phải: đối xứng; giữa: góc trên-phải + dưới-trái (như khung cũ).
pub(super) fn panel_shape(r: Rect, side: f32, k: f32, s: f32) -> Vec<Pos2> {
    let (l, t, rr, b) = (r.left(), r.top(), r.right(), r.bottom());
    let (lt, lb, rt, rb) = if side < 0.0 {
        (t, b, t + s, b - s)
    } else if side > 0.0 {
        (t + s, b - s, t, b)
    } else {
        (t, b, t, b)
    };
    let w = (rr - l).max(1.0);
    let top_y = |x: f32| lt + (rt - lt) * (x - l) / w;
    let bot_y = |x: f32| lb + (rb - lb) * (x - l) / w;
    if side > 0.0 {
        vec![Pos2::new(l, lt + k), Pos2::new(l + k, top_y(l + k)), Pos2::new(rr, rt), Pos2::new(rr, rb - k), Pos2::new(rr - k, bot_y(rr - k)), Pos2::new(l, lb)]
    } else {
        vec![Pos2::new(l, lt), Pos2::new(rr - k, top_y(rr - k)), Pos2::new(rr, rt + k), Pos2::new(rr, rb), Pos2::new(l + k, bot_y(l + k)), Pos2::new(l, lb - k)]
    }
}

/// Mặt kính: chuyển màu từ trên (sáng hơn) xuống dưới (tối hơn), theo màu trạng thái
pub(super) fn glass_fill(p: &egui::Painter, pts: &[Pos2], r: Rect) {
    if pts.len() < 3 {
        return;
    }
    // T137V2: kinh shader nhu ITACHI (anh gom o mep, luoi cham, sang tu tren); GPU loi thi ve phang nhu cu
    if super::fx2d::glass(p, pts) {
        return;
    }
    let col = |y: f32| {
        let f = 1.0 - ((y - r.top()) / r.height().max(1.0)).clamp(0.0, 1.0);
        dk(0.05 + 0.10 * f, (172.0 + 30.0 * f) as u8)
    };
    let n = pts.len() as u32;
    let cen = pts.iter().fold(Vec2::ZERO, |a, q| a + q.to_vec2()) / n as f32;
    let mut m = egui::Mesh::default();
    m.colored_vertex(cen.to_pos2(), col(cen.y));
    for q in pts {
        m.colored_vertex(*q, col(q.y));
    }
    for i in 0..n {
        m.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    p.add(Shape::mesh(m));
}

/// Vệt sáng ở 1 góc vát: chạy dọc cạnh kề 1 đoạn `len`, qua góc vát, sang cạnh kia
pub(super) fn corner_glint(p: &egui::Painter, pts: &[Pos2], a: usize, len: f32, a8: u8) {
    let n = pts.len();
    let (pa, qa, qb, pb) = (pts[(a + n - 1) % n], pts[a], pts[(a + 1) % n], pts[(a + 2) % n]);
    let along = |from: Pos2, to: Pos2| from + (to - from).normalized() * len.min(from.distance(to) * 0.45);
    glow_line(p, vec![along(qa, pa), qa, qb, along(qb, pb)], 1.8, a8);
}

/// Hình học khung viền quanh màn: (khung trong, nửa rộng phần lõm giữa cạnh trên, độ sâu phần lõm, góc vát)
pub(super) fn bezel_geom(full: Rect, ty: Ty) -> (Rect, f32, f32, f32) {
    let o = full.shrink(ty.b * 0.45);
    (o, (ty.b * 11.0).min(o.width() * 0.2), ty.b * 1.9, ty.b * 3.4)
}

/// Khung viền quanh màn: góc vát, phần lõm giữa cạnh trên (chỗ tên bot + đồng hồ), các vệt sáng ở góc / giữa cạnh,
/// vạch mờ dọc 2 cạnh bên, 2 tia sáng chạy quanh viền (theo màu trạng thái)
pub(super) fn draw_bezel(p: &egui::Painter, full: Rect, ty: Ty, t: f32) {
    let (o, nw, nd, cc) = bezel_geom(full, ty);
    let cx = o.center().x;
    let (top, bot) = (o.top(), o.bottom());
    let pts = vec![
        Pos2::new(o.left() + cc, top),
        Pos2::new(cx - nw - nd, top),
        Pos2::new(cx - nw, top + nd),
        Pos2::new(cx + nw, top + nd),
        Pos2::new(cx + nw + nd, top),
        Pos2::new(o.right() - cc, top),
        Pos2::new(o.right(), top + cc),
        Pos2::new(o.right(), bot - cc),
        Pos2::new(o.right() - cc, bot),
        Pos2::new(o.left() + cc, bot),
        Pos2::new(o.left(), bot - cc),
        Pos2::new(o.left(), top + cc),
    ];
    // T137V2: khung kim loai co khoi + den (ps_metal ITACHI): phan ngoai duong vien + mep cong vao trong
    super::fx2d::metal(p, &pts, full, ty.b * 0.55);
    let mut closed = pts.clone();
    closed.push(pts[0]);
    glow_line(p, closed, 1.0, 95);
    fx_path(p, &pts, t, 0.035, 0.0, 0.08, 1.8, true);
    fx_path(p, &pts, t, 0.035, 0.5, 0.08, 1.8, true);
    // T137V3 den khung nhu ITACHI cockpit.jpg: thanh sang day co quang (loi trang), vet cheo 2 goc duoi,
    // quang xanh mo doc mep tren / day. Truoc la net manh 2 px.
    let br = (t * 1.1).sin() * 0.5 + 0.5;
    let a = (225.0 + 30.0 * br) as u8;
    let s1 = (ty.b / 16.0).max(0.7);
    let w = o.width();
    let lx = w * 0.09;
    let ly = o.height() * 0.12;
    // quang mo doc 2 canh tren / duoi (anh den hat vao khung)
    // T137V4: 1 dai mo dan lien tuc (truoc: 5 vach chong -> thay bac)
    for (y0, dir) in [(top, 1.0f32), (bot, -1.0)] {
        soft_band(p, o.left() + cc, o.right() - cc, y0, y0 + dir * ty.b * 1.9, c(20), ty.b * 3.0);
    }
    // goc vat: tren vua, duoi sang manh (vet cheo + toa ra ngoai)
    lamp(p, &[Pos2::new(o.left(), top + cc + ly), Pos2::new(o.left(), top + cc), Pos2::new(o.left() + cc, top), Pos2::new(o.left() + cc + lx * 0.4, top)], 2.4 * s1, a);
    lamp(p, &[Pos2::new(o.right(), top + cc + ly), Pos2::new(o.right(), top + cc), Pos2::new(o.right() - cc, top), Pos2::new(o.right() - cc - lx * 0.4, top)], 2.4 * s1, a);
    for sx in [-1.0f32, 1.0] {
        let x0 = if sx < 0.0 { o.left() } else { o.right() };
        let a0 = Pos2::new(x0, bot - cc);
        let b0 = Pos2::new(x0 - sx * cc, bot);
        lamp(p, &[Pos2::new(x0, bot - cc - ly * 0.5), a0, b0, Pos2::new(x0 - sx * (cc + lx * 0.3), bot)], 3.2 * s1, 255);
        // quang mo o goc + thanh den cheo rieng nam NGOAI mep vat (phia goc man, nhu ITACHI)
        let mid = a0.lerp(b0, 0.5);
        soft_dot(p, mid, ty.b * 3.4, c(30));
        let outward = Vec2::new(sx, 1.0).normalized() * ty.b * 1.1;
        lamp(p, &[a0.lerp(b0, 0.12) + outward, a0.lerp(b0, 0.62) + outward], 4.2 * s1, 255);
    }
    // thanh sang tren: gan 2 goc (nhu goc: 5%-13% chieu rong)
    for sx in [-1.0f32, 1.0] {
        let xa = cx + sx * (w * 0.5 - cc - lx * 0.55);
        let xb = cx + sx * (w * 0.5 - cc - lx * 1.55);
        lamp(p, &[Pos2::new(xa, top), Pos2::new(xb, top)], 3.4 * s1, a);
        let xc = cx + sx * (w * 0.5 - cc - lx * 1.75);
        lamp(p, &[Pos2::new(xc, top), Pos2::new(xc - sx * lx * 0.25, top)], 2.0 * s1, a / 2 + 60);
    }
    let nl = ty.b * 2.4;
    lamp(p, &[Pos2::new(cx - nw - nd - nl, top), Pos2::new(cx - nw - nd, top), Pos2::new(cx - nw, top + nd), Pos2::new(cx - nw + nl, top + nd)], 2.2 * s1, a);
    lamp(p, &[Pos2::new(cx + nw + nd + nl, top), Pos2::new(cx + nw + nd, top), Pos2::new(cx + nw, top + nd), Pos2::new(cx + nw - nl, top + nd)], 2.2 * s1, a);
    // thanh sang day: giua (12% rong) + 2 thanh 2 ben + vach ngan
    lamp(p, &[Pos2::new(cx - w * 0.0625, bot), Pos2::new(cx + w * 0.0625, bot)], 3.6 * s1, 255);
    for sx in [-1.0f32, 1.0] {
        lamp(p, &[Pos2::new(cx + sx * w * 0.31, bot), Pos2::new(cx + sx * w * 0.405, bot)], 3.0 * s1, a);
        for k in 0..2 {
            let x = cx + sx * (w * 0.08 + k as f32 * ty.b * 1.4);
            lamp(p, &[Pos2::new(x, bot), Pos2::new(x + sx * ty.b * 0.8, bot)], 2.0 * s1, a / 2 + 60);
        }
    }
    for sx in [o.left(), o.right()] {
        for f in [0.36f32, 0.64] {
            let y = top + o.height() * f;
            lamp(p, &[Pos2::new(sx, y - ty.b * 1.6), Pos2::new(sx, y + ty.b * 1.6)], 2.6 * s1, a);
        }
        // vach mo doc canh ben (phia trong)
        let ix = if sx < cx { sx + ty.b * 0.45 } else { sx - ty.b * 0.45 };
        let n = 26;
        for i in 0..n {
            let y = top + cc + ty.b * 2.0 + (o.height() - 2.0 * cc - ty.b * 4.0) * i as f32 / (n - 1) as f32;
            p.line_segment([Pos2::new(ix, y), Pos2::new(ix + if sx < cx { ty.b * 0.35 } else { -ty.b * 0.35 }, y)], Stroke::new(1.0, c(if i % 5 == 0 { 70 } else { 30 })));
        }
    }
}

/// Den khung: quang rong mo + quang vua + loi sang gan trang (nhu thanh den cua ITACHI)
pub(super) fn lamp(p: &egui::Painter, pts: &[Pos2], w: f32, a: u8) {
    let (r, g, b) = accent();
    let core = Color32::from_rgba_unmultiplied(((r as u16 + 2 * 235) / 3) as u8, ((g as u16 + 2 * 248) / 3) as u8, ((b as u16 + 2 * 255) / 3) as u8, a);
    if super::inkcheck::on() && p.opacity() > 0.05 && p.clip_rect().is_positive() {
        super::inkcheck::ink_path("thanh den khung", pts, w * 4.0);
    }
    // T137V4: quang tan min lien tuc, dau tron (truoc: 4 net chong -> thay hinh chu nhat, dau vuong)
    soft_line(p, pts, &[(w * 0.85, core), (w * 1.6, c((a as u16 * 3 / 4) as u8)), (w * 3.6, c(a / 6)), (w * 7.5, Color32::TRANSPARENT)]);
}

/// Net tan min: `prof` = (ban kinh, mau) tu loi ra ngoai; mau noi suy tuyen tinh giua cac moc, 2 dau tron.
pub(super) fn soft_line(p: &egui::Painter, pts: &[Pos2], prof: &[(f32, Color32)]) {
    use egui::epaint::{Mesh, Vertex, WHITE_UV};
    if pts.len() < 2 || prof.is_empty() {
        return;
    }
    let mut m = Mesh::default();
    let v = |m: &mut Mesh, pos: Pos2, color: Color32| {
        m.vertices.push(Vertex { pos, uv: WHITE_UV, color });
        (m.vertices.len() - 1) as u32
    };
    let mut q: Vec<Pos2> = Vec::with_capacity(pts.len());
    for &pt in pts {
        if q.last().is_none_or(|l: &Pos2| l.distance(pt) > 0.01) {
            q.push(pt);
        }
    }
    if q.len() < 2 {
        return;
    }
    let pts = &q[..];
    // mat cat ngang: -rn..-r0, r0..rn (giua -r0..r0 cung mau loi); goc noi vat (miter) -> khong ho, khong chong
    let mut offs: Vec<(f32, Color32)> = prof.iter().rev().map(|&(r, c)| (-r, c)).collect();
    offs.extend(prof.iter().map(|&(r, c)| (r, c)));
    let np = pts.len();
    let mut rows: Vec<u32> = Vec::with_capacity(np);
    for i in 0..np {
        let dp = if i > 0 { (pts[i] - pts[i - 1]).normalized() } else { (pts[1] - pts[0]).normalized() };
        let dn = if i + 1 < np { (pts[i + 1] - pts[i]).normalized() } else { dp };
        let (n1, n2) = (Vec2::new(-dp.y, dp.x), Vec2::new(-dn.y, dn.x));
        let nm = if (n1 + n2).length() < 1e-3 { n1 } else { (n1 + n2).normalized() };
        let k = 1.0 / nm.dot(n1).max(0.5);
        rows.push(m.vertices.len() as u32);
        for &(o, col) in &offs {
            v(&mut m, pts[i] + nm * (o * k), col);
        }
    }
    let no = offs.len() as u32;
    for i in 0..np - 1 {
        let (r0, r1) = (rows[i], rows[i + 1]);
        for j in 0..no - 1 {
            m.add_triangle(r0 + j, r1 + j, r1 + j + 1);
            m.add_triangle(r0 + j, r1 + j + 1, r0 + j + 1);
        }
    }
    // 2 dau: nua hinh tron
    let ends = [(pts[0], pts[0] - pts[1]), (pts[pts.len() - 1], pts[pts.len() - 1] - pts[pts.len() - 2])];
    for (e, dir) in ends {
        if dir.length() < 0.01 {
            continue;
        }
        let t = dir.normalized();
        let n = Vec2::new(-t.y, t.x);
        let seg = 10;
        let cen = v(&mut m, e, prof[0].1);
        let mut prev: Vec<u32> = vec![cen; seg + 1];
        for &(r, col) in prof {
            let ring: Vec<u32> = (0..=seg)
                .map(|k| {
                    let ang = std::f32::consts::PI * k as f32 / seg as f32;
                    v(&mut m, e + (n * ang.cos() + t * ang.sin()) * r, col)
                })
                .collect();
            for k in 0..seg {
                if prev[k] == prev[k + 1] {
                    m.add_triangle(prev[k], ring[k], ring[k + 1]);
                } else {
                    m.add_triangle(prev[k], ring[k], ring[k + 1]);
                    m.add_triangle(prev[k], ring[k + 1], prev[k + 1]);
                }
            }
            prev = ring;
        }
    }
    p.add(Shape::mesh(m));
}

/// Vanh sang tan min: dam nhat o ban kinh `r`, mo dan ve 0 o r +- `hw`
pub(super) fn soft_ring(p: &egui::Painter, cen: Pos2, r: f32, hw: f32, col: Color32) {
    use egui::epaint::{Mesh, Vertex, WHITE_UV};
    let mut m = Mesh::default();
    let seg = ((r * 0.5) as usize).clamp(48, 360);
    for k in 0..=seg {
        let d = Vec2::angled(std::f32::consts::TAU * k as f32 / seg as f32);
        for (rr, cc) in [((r - hw).max(0.0), Color32::TRANSPARENT), (r, col), (r + hw, Color32::TRANSPARENT)] {
            m.vertices.push(Vertex { pos: cen + d * rr, uv: WHITE_UV, color: cc });
        }
    }
    for k in 0..seg as u32 {
        let (a, b) = (3 * k, 3 * k + 3);
        for j in 0..2 {
            m.add_triangle(a + j, b + j, b + j + 1);
            m.add_triangle(a + j, b + j + 1, a + j + 1);
        }
    }
    p.add(Shape::mesh(m));
}

/// Cham sang tan min: giua `col`, mo dan ve 0 o ban kinh `r`
pub(super) fn soft_dot(p: &egui::Painter, cen: Pos2, r: f32, col: Color32) {
    use egui::epaint::{Mesh, Vertex, WHITE_UV};
    let mut m = Mesh::default();
    m.vertices.push(Vertex { pos: cen, uv: WHITE_UV, color: col });
    let seg = 36;
    for k in 0..=seg {
        let a = std::f32::consts::TAU * k as f32 / seg as f32;
        let half = col.gamma_multiply(0.35);
        m.vertices.push(Vertex { pos: cen + Vec2::angled(a) * r * 0.45, uv: WHITE_UV, color: half });
        m.vertices.push(Vertex { pos: cen + Vec2::angled(a) * r, uv: WHITE_UV, color: Color32::TRANSPARENT });
    }
    for k in 0..seg as u32 {
        let (i0, o0, i1, o1) = (1 + 2 * k, 2 + 2 * k, 3 + 2 * k, 4 + 2 * k);
        m.add_triangle(0, i0, i1);
        m.add_triangle(i0, o0, o1);
        m.add_triangle(i0, o1, i1);
    }
    p.add(Shape::mesh(m));
}

/// Dai sang ngang mo dan: tu y0 (mau `col`) toi y1 (trong), 2 dau mo dan trong `fade` px
pub(super) fn soft_band(p: &egui::Painter, x0: f32, x1: f32, y0: f32, y1: f32, col: Color32, fade: f32) {
    use egui::epaint::{Mesh, Vertex, WHITE_UV};
    if x1 - x0 <= 2.0 * fade {
        return;
    }
    let mut m = Mesh::default();
    let xs = [x0, x0 + fade, x1 - fade, x1];
    for (j, &x) in xs.iter().enumerate() {
        let edge = j == 0 || j == 3;
        m.vertices.push(Vertex { pos: Pos2::new(x, y0), uv: WHITE_UV, color: if edge { Color32::TRANSPARENT } else { col } });
        m.vertices.push(Vertex { pos: Pos2::new(x, y1), uv: WHITE_UV, color: Color32::TRANSPARENT });
    }
    for j in 0..3u32 {
        let (a, b, c2, d) = (2 * j, 2 * j + 1, 2 * j + 2, 2 * j + 3);
        m.add_triangle(a, b, d);
        m.add_triangle(a, d, c2);
    }
    p.add(Shape::mesh(m));
}

/// Ô nhỏ trên cạnh trên (thời tiết / máy): khung vát 1 góc, chữ nhỏ; trả về vùng ô
pub(super) fn chip(p: &egui::Painter, pos: Pos2, right: bool, text: &str, ty: Ty, max_w: f32) -> Rect {
    let h = ty.b * 1.75;
    let tw = text_w(p, text, ty.small(), ty.gap() * 1.2).min(max_w - ty.b * 1.6);
    let w = tw + ty.b * 1.6;
    let r = if right { Rect::from_min_size(Pos2::new(pos.x - w, pos.y), Vec2::new(w, h)) } else { Rect::from_min_size(pos, Vec2::new(w, h)) };
    let k = ty.b * 0.5;
    let pts = vec![Pos2::new(r.left() + k, r.top()), r.right_top(), Pos2::new(r.right(), r.bottom() - k), Pos2::new(r.right() - k, r.bottom()), r.left_bottom(), Pos2::new(r.left(), r.top() + k)];
    p.add(Shape::convex_polygon(pts.clone(), dk(0.12, 200), Stroke::NONE));
    let mut closed = pts;
    closed.push(Pos2::new(r.left() + k, r.top()));
    glow_line(p, closed, 1.0, 190);
    put_shrink(p, r.center(), Align2::CENTER_CENTER, text, ty.small(), white(230), ty.gap() * 1.2, w - ty.b);
    r
}

/// Đầu màn ngang kiểu buồng lái: tên bot trong phần lõm của khung viền, ô đồng hồ (giờ + ngày) treo giữa cạnh trên,
/// phụ đề dưới ô; 2 ô nhỏ trên 2 cột: trái = thời tiết, phải = máy. Trả về (mép trên 2 cột bảng, đáy khối giữa).
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_header_eye(p: &egui::Painter, full: Rect, l: f32, rgt: f32, colw: f32, top: f32, ty: Ty, d: &HudData) -> (f32, f32) {
    let (o, nw, nd, _) = bezel_geom(full, ty);
    let cx = o.center().x;
    put_shrink(p, Pos2::new(cx, o.top() + nd * 0.5), Align2::CENTER_CENTER, &dotted(&d.bot), ty.b * 1.05, white(240), ty.b * 0.35, nw * 2.0);
    // o dong ho: hinh thang (day hep hon), vat 2 goc duoi
    let bw = (nw * 2.0 - ty.b * 2.0).max(ty.b * 12.0);
    // T137V4: do chieu cao that cua chu gio + ngay -> ngay cach chan so gio ro rang (truoc: dinh sat)
    let (tsize, dsize) = (ty.b * 2.7, ty.small());
    let th = with_num(|| p.layout_no_wrap("00:00".into(), hud_font(tsize), white(245)).size().y);
    let dh = p.layout_no_wrap("TH".into(), hud_font(dsize), white(245)).size().y;
    let bh = (ty.b * 0.3 + th + ty.b * 0.5 + dh + ty.b * 0.6).max(ty.b * 5.0);
    let br = Rect::from_min_size(Pos2::new(cx - bw / 2.0, o.top() + nd + ty.b * 0.55), Vec2::new(bw, bh));
    let k = ty.b * 1.1;
    let pts = vec![br.left_top(), br.right_top(), Pos2::new(br.right(), br.bottom() - k), Pos2::new(br.right() - k, br.bottom()), Pos2::new(br.left() + k, br.bottom()), Pos2::new(br.left(), br.bottom() - k)];
    glass_fill(p, &pts, br);
    let mut closed = pts.clone();
    closed.push(pts[0]);
    glow_line(p, closed, 1.3, 230);
    // 2 vach dung sang 2 ben o
    for sx in [-1.0f32, 1.0] {
        let x = cx + sx * (bw / 2.0 + ty.b * 0.7);
        glow_line(p, vec![Pos2::new(x, br.top() + ty.b * 0.6), Pos2::new(x, br.bottom() - ty.b * 0.2)], 1.6, 210);
    }
    let now = Local::now();
    let cr = with_num(|| put_clock(p, Pos2::new(cx, br.top() + ty.b * 0.3), Align2::CENTER_TOP, now.hour(), now.minute(), tsize, white(245), ty.b * 0.08, bw - ty.b * 2.0, colon_dim(now.second())));
    let date = format!("{}, {} THÁNG {}, {}", WEEKDAY[now.weekday().num_days_from_monday() as usize], now.day(), now.month(), now.year());
    put_shrink(p, Pos2::new(cx, cr.bottom() + ty.b * 0.5), Align2::CENTER_TOP, &date, dsize, c(225), ty.gap() * 1.4, bw - ty.b * 2.0);
    // phu de duoi o
    let sub = if d.tagline.is_empty() { format!("TRỢ LÝ RIÊNG CỦA {}", d.owner.to_uppercase()) } else { format!("TRỢ LÝ RIÊNG CỦA {} · {}", d.owner.to_uppercase(), d.tagline.to_uppercase()) };
    let sr = put_shrink(p, Pos2::new(cx, br.bottom() + ty.b * 0.5), Align2::CENTER_TOP, &sub, ty.small() * 0.9, c(185), ty.gap() * 1.8, rgt - l - 2.0 * colw - ty.b * 2.0);
    // 2 o nho tren 2 cot
    let wx_ph = weather_placeholder(&d.weather_city);
    let wx = if d.weather.is_empty() { wx_ph.as_str() } else { d.weather.as_str() };
    let c1 = chip(p, Pos2::new(l + ty.b * 1.2, top), false, wx, ty, colw - ty.b * 1.2);
    let c2 = chip(p, Pos2::new(rgt - ty.b * 1.2, top), true, &format!("DCB · {}", d.host), ty, colw - ty.b * 1.2);
    (c1.bottom().max(c2.bottom()), sr.bottom())
}

/// Hình elip (xoay mắt): điểm ở góc `a`, bán kính `rad` quanh `c0`, co theo trục (sx, sy)
fn ep(c0: Pos2, a: f32, rad: f32, sx: f32, sy: f32) -> Pos2 {
    c0 + Vec2::new(a.cos() * rad * sx, a.sin() * rad * sy)
}

fn ellipse(c0: Pos2, rad: f32, sx: f32, sy: f32, n: usize) -> Vec<Pos2> {
    (0..n).map(|i| ep(c0, i as f32 * std::f32::consts::TAU / n as f32, rad, sx, sy)).collect()
}

/// Mắt giữa HUD: thước ngắm 4 góc + vạch chữ thập, mặt số vạch nhỏ, các vòng sáng quay chậm, tròng mắt + đồng tử
/// xoay theo `look` (-1..1, đã qua lò xo): tròng dịch về phía chuột và dẹt lại như quả cầu xoay; các vòng trong lệch nhẹ (chiều sâu).
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_eye(p: &egui::Painter, cen: Pos2, r: f32, ty: Ty, t: f32, d: &HudData, look: Vec2, listening: bool, flat_inner: bool) {
    use std::f32::consts::{PI, TAU};
    let s = (ty.b / 13.0).max(0.8);
    let busy = d.primary_state == 2;
    let speed = if busy { 2.2 } else { 1.0 };
    // nen toi + quang mo quanh mat
    for k in 0..4 {
        let f = (k + 1) as f32 / 4.0;
        p.circle_filled(cen, r * (1.1 - 0.15 * k as f32), dk(0.18 * f, (12.0 + 14.0 * f) as u8));
    }
    // thuoc ngam: 4 goc vuong + chu thap + cham
    let q = r * 1.14;
    let arm = r * 0.16;
    for (sx, sy) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let cpt = cen + Vec2::new(sx * q, sy * q);
        glow_line(p, vec![cpt - Vec2::new(0.0, sy * arm), cpt, cpt - Vec2::new(sx * arm, 0.0)], 1.3, 215);
    }
    for (dx, dy) in [(0.0f32, -1.0f32), (0.0, 1.0), (-1.0, 0.0), (1.0, 0.0)] {
        let dv = Vec2::new(dx, dy);
        p.line_segment([cen + dv * (r * 1.04), cen + dv * (r * 1.2)], Stroke::new(1.2, c(170)));
        p.circle_filled(cen + dv * (r * 1.28), 2.2 * s, c(220));
        if dy == 0.0 {
            p.line_segment([cen + dv * (r * 1.36), cen + dv * (r * 1.75)], Stroke::new(1.0, c(55)));
        }
    }
    // T137V3: mat so ngoai sang + co quang nhu ITACHI (truoc mo, manh): vong chinh day, vach sang, quang toa
    // T137V4: quang vong mo dan lien tuc (truoc: 2 net day -> mep cung)
    soft_ring(p, cen, r * 0.96, r * 0.1, c(12));
    soft_ring(p, cen, r, 5.0 * s, c(34));
    p.circle_stroke(cen, r, Stroke::new(2.6 * s, c(90)));
    p.circle_stroke(cen, r, Stroke::new(1.3 * s, white(200)));
    p.circle_stroke(cen, r * 0.9, Stroke::new(1.0 * s, c(110)));
    for i in 0..180 {
        let a = i as f32 * TAU / 180.0;
        let long = i % 5 == 0;
        let (r0, r1) = if long { (r * 0.905, r * 0.985) } else { (r * 0.935, r * 0.985) };
        let (q0, q1) = (cen + Vec2::angled(a) * r0, cen + Vec2::angled(a) * r1);
        if long {
            p.line_segment([q0, q1], Stroke::new(3.2 * s, c(45)));
        }
        p.line_segment([q0, q1], Stroke::new(if long { 1.5 * s } else { 1.1 * s }, c(if long { 245 } else { 150 })));
    }
    // 2 vach trang quay rat cham tren mat so
    for j in 0..2 {
        let a = t * 0.04 * speed + j as f32 * PI + 1.1;
        p.line_segment([cen + Vec2::angled(a) * (r * 0.89), cen + Vec2::angled(a) * (r * 1.01)], Stroke::new(3.2 * s, white(235)));
    }
    // vong sang thu 2 (lech rat nhe theo huong nhin)
    let c2 = cen + look * (r * 0.025);
    p.circle_stroke(c2, r * 0.84, Stroke::new(3.0 * s, c(30)));
    p.circle_stroke(c2, r * 0.84, Stroke::new(1.2 * s, c(170)));
    let rot = t * 0.1 * speed;
    for (j, (a0, len, w, al)) in [(0.0f32, 1.55f32, 3.2f32, 255u8), (2.2, 0.9, 2.2, 210), (3.6, 1.7, 3.2, 255), (5.6, 0.45, 2.0, 190)].iter().enumerate() {
        let a = rot * if j % 2 == 0 { 1.0 } else { -0.7 } + a0;
        lamp(p, &arc_pts(c2, r * 0.8, a, a + len), *w * 0.75 * s, *al);
    }
    // vong thu 3: gach rời quay nguoc
    let c3 = cen + look * (r * 0.05);
    for i in 0..10 {
        let a = -rot * 1.4 + i as f32 * TAU / 10.0;
        let arc = arc_pts(c3, r * 0.68, a, a + TAU / 10.0 * 0.62);
        if i % 3 == 0 {
            p.add(Shape::line(arc.clone(), Stroke::new(5.0 * s, c(35))));
        }
        p.add(Shape::line(arc, Stroke::new(2.0 * s, c(if i % 3 == 0 { 240 } else { 130 }))));
    }
    if !flat_inner {
        // long mat ve bang shader (eye3d.rs)
        return;
    }
    // CHI KHI GPU KHONG CHAY DUOC SHADER: mat phang cu + bao loi ro rang (khong lang le)
    // trong mat: dich ve phia chuot + det lai theo truc (qua cau xoay)
    let ri = r * 0.5;
    let ic = cen + Vec2::new(look.x * r * 0.15, look.y * r * 0.12);
    let (sx, sy) = (1.0 - 0.17 * look.x.abs(), 1.0 - 0.17 * look.y.abs());
    // vanh vach nho quanh trong
    for i in 0..120 {
        let a = i as f32 * TAU / 120.0;
        if i % 15 == 7 {
            continue;
        }
        p.line_segment([ep(ic, a, ri * 1.0, sx, sy), ep(ic, a, ri * 1.07, sx, sy)], Stroke::new(1.0, white(if i % 2 == 0 { 170 } else { 80 })));
    }
    p.add(Shape::closed_line(ellipse(ic, ri * 0.95, sx, sy, 96), Stroke::new(1.4, c(210))));
    // mat trong: toi o ria, sang dan vao trong
    for k in 0..8 {
        let f = k as f32 / 7.0;
        p.add(Shape::convex_polygon(ellipse(ic, ri * (0.93 - 0.5 * f), sx, sy, 72), dk(0.1 + 0.32 * f, (60.0 + 120.0 * f) as u8), Stroke::NONE));
    }
    // soi tia trong mong mat
    let pupil = ri * if listening { 0.36 } else if busy { 0.25 } else { 0.3 };
    for i in 0..150 {
        let h = ((i as f32 * 12.9898).sin() * 43758.547).fract().abs();
        let a = i as f32 * TAU / 150.0 + h * 0.03;
        let r1 = ri * (0.62 + 0.3 * h);
        p.line_segment([ep(ic, a, pupil * 1.12, sx, sy), ep(ic, a, r1, sx, sy)], Stroke::new(1.0, c((60.0 + 140.0 * h) as u8)));
    }
    // vong sang quanh dong tu + dong tu + dom sang
    p.add(Shape::closed_line(ellipse(ic, pupil * 1.18, sx, sy, 64), Stroke::new(2.2 * s, c(235))));
    p.add(Shape::convex_polygon(ellipse(ic, pupil, sx, sy, 64), Color32::from_rgb(2, 4, 8), Stroke::new(1.2, c(160))));
    let hl = ic + Vec2::new(-pupil * 0.55 * sx, -pupil * 0.62 * sy) + look * pupil * 0.15;
    let hp: Vec<Pos2> = (0..24).map(|i| {
        let a = i as f32 * TAU / 24.0;
        let v = Vec2::new(a.cos() * pupil * 0.34, a.sin() * pupil * 0.18);
        let (cs, sn) = ((-0.45f32).cos(), (-0.45f32).sin());
        hl + Vec2::new(v.x * cs - v.y * sn, v.x * sn + v.y * cs)
    }).collect();
    p.add(Shape::convex_polygon(hp, white(225), Stroke::NONE));
    p.circle_filled(ic, 2.0 * s, c(200));
    put(p, cen + Vec2::new(0.0, -r * 0.6), Align2::CENTER_CENTER, "LỖI SHADER MẮT 3D · XEM agentbot.log", ty.small(), Color32::from_rgb(255, 90, 90), ty.gap(), r * 1.6);
}

impl Hud {
    /// T137V2: do hien cua chu quanh mat khi dong buong lai (tat nhanh trong 40% dau)
    pub(super) fn close_fade(&self, now: f64) -> f32 {
        let c = crate::gui::preview().then(|| std::env::var("DCB_PREVIEW_CLOSE").ok().and_then(|v| v.parse::<f32>().ok())).flatten().or((self.close_t0 != f64::MIN).then_some((now - self.close_t0) as f32));
        c.map_or(1.0, |c| (1.0 - c / (CLOSE_S * 0.4)).clamp(0.0, 1.0))
    }
}

/// Dòng trạng thái dưới mắt: trạng thái Primary / tâm trạng · số việc chưa xong · Zalo (dữ liệu thật như vòng cũ)
pub(super) fn draw_eye_status(p: &egui::Painter, top_c: Pos2, ty: Ty, d: &HudData, max_w: f32) -> Rect {
    let status = if d.mood == 2 { d.mood_text.clone() } else { d.primary.clone() };
    let n = d.task_struck.iter().filter(|s| !**s).count();
    let zl = if d.zalo { "ĐANG NGHE ZALO" } else { "CHỜ KẾT NỐI ZALO" };
    let text = format!("{}  ·  {n} VIỆC  ·  {zl}", status.to_uppercase());
    let col = if d.mood == 2 { c(255) } else if d.primary_state == 0 { rgb(WARM, 235) } else { white(235) };
    let w = (text_w(p, &text, ty.small(), ty.gap() * 1.6) + ty.b * 2.4).min(max_w);
    let r = Rect::from_min_size(Pos2::new(top_c.x - w / 2.0, top_c.y), Vec2::new(w, ty.b * 1.8));
    let k = ty.b * 0.6;
    let pts = vec![Pos2::new(r.left() + k, r.top()), Pos2::new(r.right() - k, r.top()), Pos2::new(r.right(), r.center().y), Pos2::new(r.right() - k, r.bottom()), Pos2::new(r.left() + k, r.bottom()), Pos2::new(r.left(), r.center().y)];
    p.add(Shape::convex_polygon(pts.clone(), dk(0.1, 210), Stroke::NONE));
    let mut closed = pts.clone();
    closed.push(pts[0]);
    glow_line(p, closed, 1.0, 170);
    put_shrink(p, r.center(), Align2::CENTER_CENTER, &text, ty.small(), col, ty.gap() * 1.6, w - ty.b * 1.6);
    r
}

/// Nền thanh nút dưới: thanh vát 2 đầu, viền sáng, 2 vạch đứng sáng ngoài 2 đầu
pub(super) fn dock_frame(p: &egui::Painter, r: Rect, ty: Ty) {
    let k = r.height() * 0.42;
    let pts = vec![Pos2::new(r.left() + k, r.top()), Pos2::new(r.right() - k, r.top()), Pos2::new(r.right(), r.top() + k), Pos2::new(r.right(), r.bottom() - k * 0.3), Pos2::new(r.right() - k * 0.3, r.bottom()), Pos2::new(r.left() + k * 0.3, r.bottom()), Pos2::new(r.left(), r.bottom() - k * 0.3), Pos2::new(r.left(), r.top() + k)];
    glass_fill(p, &pts, r);
    let mut closed = pts.clone();
    closed.push(pts[0]);
    glow_line(p, closed, 1.2, 210);
    for x in [r.left() - ty.b * 0.9, r.right() + ty.b * 0.9] {
        glow_line(p, vec![Pos2::new(x, r.top() + r.height() * 0.2), Pos2::new(x, r.bottom() - r.height() * 0.2)], 2.0, 220);
    }
}

/// Biểu tượng nút dưới (vẽ nét): 0 ra lệnh (bàn phím), 1 micro, 2 loa (`off` = gạch chéo), 3 ẩn xuống khay
pub(super) fn dock_icon(p: &egui::Painter, cen: Pos2, s: f32, icon: u8, off: bool, col: Color32) {
    let st = Stroke::new(1.5, col);
    match icon {
        0 => {
            let r = Rect::from_center_size(cen, Vec2::new(s * 1.5, s * 0.95));
            p.rect_stroke(r, 2.0, st, egui::StrokeKind::Middle);
            for row in 0..2 {
                for k in 0..4 {
                    p.circle_filled(Pos2::new(r.left() + s * 0.3 + k as f32 * s * 0.3, r.top() + s * 0.28 + row as f32 * s * 0.25), 1.3, col);
                }
            }
            p.line_segment([Pos2::new(r.left() + s * 0.4, r.bottom() - s * 0.2), Pos2::new(r.right() - s * 0.4, r.bottom() - s * 0.2)], st);
        }
        1 => {
            let cap = Rect::from_center_size(cen - Vec2::new(0.0, s * 0.2), Vec2::new(s * 0.55, s * 0.9));
            p.rect_stroke(cap, s * 0.27, st, egui::StrokeKind::Middle);
            p.add(Shape::line(arc_pts(cen - Vec2::new(0.0, s * 0.15), s * 0.5, 0.15, std::f32::consts::PI - 0.15), st));
            p.line_segment([cen + Vec2::new(0.0, s * 0.35), cen + Vec2::new(0.0, s * 0.62)], st);
            p.line_segment([cen + Vec2::new(-s * 0.25, s * 0.62), cen + Vec2::new(s * 0.25, s * 0.62)], st);
        }
        2 => {
            let pts = vec![cen + Vec2::new(-s * 0.6, -s * 0.2), cen + Vec2::new(-s * 0.3, -s * 0.2), cen + Vec2::new(0.05 * s, -s * 0.5), cen + Vec2::new(0.05 * s, s * 0.5), cen + Vec2::new(-s * 0.3, s * 0.2), cen + Vec2::new(-s * 0.6, s * 0.2), cen + Vec2::new(-s * 0.6, -s * 0.2)];
            p.add(Shape::line(pts, st));
            if off {
                p.line_segment([cen + Vec2::new(s * 0.25, -s * 0.25), cen + Vec2::new(s * 0.65, s * 0.25)], st);
                p.line_segment([cen + Vec2::new(s * 0.25, s * 0.25), cen + Vec2::new(s * 0.65, -s * 0.25)], st);
            } else {
                for k in 1..3 {
                    p.add(Shape::line(arc_pts(cen + Vec2::new(-s * 0.05, 0.0), s * 0.28 * k as f32, -0.7, 0.7), st));
                }
            }
        }
        4 => {
            // HE THONG: 3 dong + cham trang thai
            for k in 0..3 {
                let y = cen.y - s * 0.4 + k as f32 * s * 0.4;
                p.circle_filled(Pos2::new(cen.x - s * 0.5, y), 1.6, col);
                p.line_segment([Pos2::new(cen.x - s * 0.25, y), Pos2::new(cen.x + s * 0.6, y)], st);
            }
        }
        5 => {
            // MAY: 3 cot do
            for (k, hh) in [0.5f32, 0.9, 0.7].iter().enumerate() {
                let x = cen.x - s * 0.45 + k as f32 * s * 0.45;
                p.rect_stroke(Rect::from_min_max(Pos2::new(x - s * 0.13, cen.y + s * 0.5 - s * hh), Pos2::new(x + s * 0.13, cen.y + s * 0.5)), 1.0, st, egui::StrokeKind::Middle);
            }
        }
        6 => {
            // TAI KHOAN: nguoi
            p.circle_stroke(cen - Vec2::new(0.0, s * 0.25), s * 0.24, st);
            p.add(Shape::line(arc_pts(cen + Vec2::new(0.0, s * 0.62), s * 0.5, std::f32::consts::PI + 0.25, std::f32::consts::TAU - 0.25), st));
        }
        7 => {
            // SHARINGAN: mat + 3 phay
            p.circle_stroke(cen, s * 0.55, st);
            p.circle_filled(cen, s * 0.14, col);
            for k in 0..3 {
                let a = k as f32 * std::f32::consts::TAU / 3.0 - 1.2;
                p.circle_filled(cen + Vec2::new(a.cos(), a.sin()) * s * 0.33, s * 0.09, col);
            }
        }
        8 => {
            // DIEU KHIEN: 3 thanh truot
            for (k, at) in [0.3f32, 0.7, 0.45].iter().enumerate() {
                let y = cen.y - s * 0.4 + k as f32 * s * 0.4;
                p.line_segment([Pos2::new(cen.x - s * 0.6, y), Pos2::new(cen.x + s * 0.6, y)], st);
                p.circle_filled(Pos2::new(cen.x - s * 0.6 + s * 1.2 * at, y), s * 0.12, col);
            }
        }
        _ => {
            p.line_segment([cen + Vec2::new(0.0, -s * 0.55), cen + Vec2::new(0.0, s * 0.2)], st);
            p.add(Shape::line(vec![cen + Vec2::new(-s * 0.3, -s * 0.05), cen + Vec2::new(0.0, s * 0.25), cen + Vec2::new(s * 0.3, -s * 0.05)], st));
            p.line_segment([cen + Vec2::new(-s * 0.6, s * 0.55), cen + Vec2::new(s * 0.6, s * 0.55)], st);
        }
    }
}

/// 1 nút tròn của thanh dưới: vòng + biểu tượng + nhãn dưới. `hot` = màu nhấn riêng (vd micro đang mở = đỏ)
#[allow(clippy::too_many_arguments)]
pub(super) fn dock_btn(p: &egui::Painter, ui: &egui::Ui, cen: Pos2, rad: f32, icon: u8, off: bool, label: &str, on: bool, hot: Option<Color32>, ty: Ty, id: &str, hold: bool) -> egui::Response {
    dock_btn_ex(p, ui, cen, rad, icon, off, label, on, hot, ty, id, hold, false)
}

thread_local! {
    /// T137V5: be rong toi da nhan / vung bam cua 1 nut thanh duoi (= khoang cach giua 2 nut)
    pub(super) static DOCK_LW: std::cell::Cell<f32> = const { std::cell::Cell::new(f32::MAX) };
    /// T137V5B: MOT co chu cho ca 9 nhan (0 = theo ty.small() * 0.9), tinh theo nhan dai nhat
    pub(super) static DOCK_LS: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
}

/// nhan duoi nut: co chu chung DOCK_LS (khong tu thu nho tung nhan -> to nho lon xon)
fn dock_label(p: &egui::Painter, pos: Pos2, label: &str, col: Color32, ty: Ty) {
    let base = ty.small() * 0.9;
    let s = DOCK_LS.with(|v| v.get());
    let s = if s > 0.0 { s } else { base };
    spaced(p, pos, Align2::CENTER_CENTER, label, s, col, ty.gap() * s / base);
}

/// co chu chung cho cac nhan: vua o rong `step`, chua khe >= 1 chu giua 2 nhan
pub(super) fn dock_label_size(p: &egui::Painter, labels: &[&str], step: f32, ty: Ty) -> f32 {
    let base = ty.small() * 0.9;
    labels.iter().fold(base, |s, l| {
        let w = text_w(p, l, base, ty.gap()) + text_w(p, "M", base, 0.0);
        if w > step && w > 0.0 { s.min(base * step / w) } else { s }
    })
}

/// Xem truoc: ep trang thai nut de chup anh (DCB_PREVIEW_DOCKSTATE="console:hover,mic:press,sound:on,exit:lock")
fn forced_state(id: &str) -> Option<String> {
    if !crate::gui::preview() {
        return None;
    }
    let v = std::env::var("DCB_PREVIEW_DOCKSTATE").ok()?;
    v.split(',').find_map(|kv| kv.split_once(':').filter(|(k, _)| *k == id).map(|(_, s)| s.to_string()))
}

/// Nut thanh duoi kieu buong lai, du 5 trang thai: thuong / di chuot qua / dang bam / dang bat (vach sang duoi) / khoa (o khoa, khong bam duoc)
#[allow(clippy::too_many_arguments)]
pub(super) fn dock_btn_ex(p: &egui::Painter, ui: &egui::Ui, cen: Pos2, rad: f32, icon: u8, off: bool, label: &str, on: bool, hot: Option<Color32>, ty: Ty, id: &str, hold: bool, lock: bool) -> egui::Response {
    let force = forced_state(id);
    let lock = lock || force.as_deref() == Some("lock");
    let on = on || force.as_deref() == Some("on");
    let lw = DOCK_LW.with(|w| w.get()).min(rad * 4.4);
    let hit_r = Rect::from_center_size(cen + Vec2::new(0.0, rad * 0.55), Vec2::new(lw.min(rad * 4.2), rad * 3.3));
    let sense = if lock { Sense::hover() } else if hold { Sense::click_and_drag() } else { Sense::click() };
    let mut hit = ui.interact(hit_r, ui.scope_id().with(("hud-dock", id)), sense);
    if !lock {
        hit = hit.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    let hov = (hit.hovered() && !lock) || matches!(force.as_deref(), Some("hover") | Some("press"));
    let press = (hit.is_pointer_button_down_on() && !lock) || force.as_deref() == Some("press");
    let ha = ui.ctx().animate_bool_with_time(hit.id, hov, 0.18);
    let ha = if force.is_some() && hov { 1.0 } else { ha };
    // dang bam: nut lun xuong (nho lai 7%), nen sang hon
    let r = if press { rad * 0.93 } else { rad };
    if lock {
        p.circle_filled(cen, r, dk(0.04, 200));
        p.circle_stroke(cen, r, Stroke::new(1.0, c(70)));
        dock_icon(p, cen, r * 0.62, icon, off, c(80));
        // o khoa nho goc phai tren
        let lc = cen + Vec2::new(r * 0.72, -r * 0.62);
        let body = Rect::from_center_size(lc + Vec2::new(0.0, r * 0.12), Vec2::new(r * 0.5, r * 0.38));
        p.rect_filled(body, 2.0, rgb(WARM, 230));
        p.circle_stroke(lc - Vec2::new(0.0, r * 0.08), r * 0.15, Stroke::new(1.6, rgb(WARM, 230)));
        dock_label(p, cen + Vec2::new(0.0, rad + ty.b * 0.75), label, c(110), ty);
        return hit;
    }
    let ring = hot.unwrap_or(if hov || on || press { white(235) } else { c(170) });
    let fill = if press { dk(0.42, 235) } else if on || hot.is_some() { dk(0.28, 220) } else { dk(0.08 + 0.1 * ha, 220) };
    p.circle_filled(cen, r, fill);
    p.circle_stroke(cen, r, Stroke::new(if on || hot.is_some() || press { 1.8 } else { 1.2 }, ring));
    p.circle_stroke(cen, r * (1.15 + 0.1 * ha), Stroke::new(1.0, c((40.0 + 120.0 * ha) as u8)));
    if press {
        p.circle_stroke(cen, r * 0.82, Stroke::new(1.0, white(120)));
    }
    dock_icon(p, cen, r * 0.62, icon, off, hot.unwrap_or(if hov || on || press { white(255) } else { c(235) }));
    dock_label(p, cen + Vec2::new(0.0, rad + ty.b * 0.75), label, if hov || on { white(250) } else { white(200) }, ty);
    if on {
        let y = rad + ty.b * 1.45;
        p.line_segment([cen + Vec2::new(-rad * 0.6, y), cen + Vec2::new(rad * 0.6, y)], Stroke::new(2.0, c(235)));
        p.line_segment([cen + Vec2::new(-rad * 0.9, y), cen + Vec2::new(rad * 0.9, y)], Stroke::new(5.0, c(40)));
    }
    hit
}

/// T137V5: vong tron chi ve phan nam TREN duong `cut` (de trong cho nhan chu ben duoi), co dang ky voi bo kiem chu de
pub(super) fn arc_above(p: &egui::Painter, cen: Pos2, r: f32, cut: f32, st: Stroke, name: &'static str) {
    let n = 72;
    let mut run: Vec<Pos2> = Vec::new();
    let flush = |run: &mut Vec<Pos2>| {
        if run.len() > 1 {
            super::inkcheck::ink_path(name, run, st.width + 2.0);
            p.add(egui::Shape::line(std::mem::take(run), st));
        }
        run.clear();
    };
    // bat dau tu dinh (-90 do) de doan cung khong bi tach o diem noi
    for i in 0..=n {
        let a = -std::f32::consts::FRAC_PI_2 + i as f32 / n as f32 * std::f32::consts::TAU;
        let q = cen + Vec2::new(a.cos(), a.sin()) * r;
        if q.y < cut {
            run.push(q);
        } else {
            flush(&mut run);
        }
    }
    flush(&mut run);
}

/// ban kinh mat 3D so voi mat so ngoai (anh mau cockpit.jpg: vanh kim loai ~0.4 mat so)
pub(super) const EYE_K: f32 = 0.42;
/// xem truoc: DCB_PREVIEW_EYEK phong to mat de chup can (khong anh huong ban that)
pub(super) fn eye_k() -> f32 {
    if crate::gui::preview() {
        if let Some(k) = std::env::var("DCB_PREVIEW_EYEK").ok().and_then(|v| v.parse::<f32>().ok()) {
            return k;
        }
    }
    EYE_K
}

/// toc do go chu phu de (ky tu / giay), xap xi toc do noi tieng Viet
pub(super) const SUB_CPS: f32 = 42.0;

/// cat chu thanh dong vua `w`, toi da `max` dong — giu phan DAU, dong cuoi bi cat thi them "…"
fn wrap_head(p: &egui::Painter, text: &str, size: f32, w: f32, max: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut words = text.split_whitespace().peekable();
    for word in words.by_ref() {
        let t = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
        if text_w(p, &t, size, 0.0) > w && !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
            cur = word.to_string();
            if out.len() == max {
                break;
            }
        } else {
            cur = t;
        }
    }
    if out.len() < max && !cur.is_empty() {
        out.push(cur);
    } else if out.len() == max && (!cur.is_empty() || words.peek().is_some()) {
        let last = out.last_mut().unwrap();
        while !last.is_empty() && text_w(p, &format!("{last} …"), size, 0.0) > w {
            last.pop();
        }
        last.push_str(" …");
    }
    out
}

/// cat chu thanh dong vua `w` (do that), toi da `max` dong — dong cuoi giu phan MOI NHAT
fn wrap_tail(p: &egui::Painter, text: &str, size: f32, w: f32, max: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        let t = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
        if text_w(p, &t, size, 0.0) > w && !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
            cur = word.to_string();
        } else {
            cur = t;
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    let n = out.len();
    if n > max {
        let mut v = out.split_off(n - max);
        v[0] = format!("… {}", v[0]);
        return v;
    }
    out
}

/// thoi gian mat bay tu goc vao giua khi mo buong lai (ITACHI panel.end 1.3 s)
pub(super) const FLY_S: f32 = 1.3;
/// dong buong lai: khung tan + mat thu ve giua day (video goc ~1.5 s; DCB nen den, khong thay desktop sau -> 0.9 s)
pub(super) const CLOSE_S: f32 = 0.9;

impl Hud {
    /// Goi khi HUD vua mo tu khay / mat nho: mat se bay cheo tu goc phai duoi vao giua
    pub fn fly_in(&mut self) {
        // T137V5: anh tat "man khoi dong" trong bang DIEU KHIEN -> mo HUD khong bay, khong tieng
        if self.ctl.boot_off {
            return;
        }
        self.fly_t0 = -1.0;
        super::sound::cue_boot(self.sound_on);
    }

    /// Vi tri / co mat trong luc bay + do hien cua vong mat so (0..1). Khong bay: tra nguyen.
    pub(super) fn fly(&mut self, ui: &egui::Ui, full: Rect, cen: Pos2, r: f32) -> (Pos2, f32, f32) {
        let now = ui.input(|i| i.time);
        let s = full.height() / 1080.0;
        // dong buong lai: mat thu nho ve giua day (cho mat "truoc mat" tren desktop), vong mat so tat dan
        let closing = crate::gui::preview().then(|| std::env::var("DCB_PREVIEW_CLOSE").ok().and_then(|v| v.parse::<f32>().ok())).flatten().or((self.close_t0 != f64::MIN).then_some((now - self.close_t0) as f32));
        if let Some(c) = closing {
            let u = (c / CLOSE_S).clamp(0.0, 1.0);
            let k = u * u * (3.0 - 2.0 * u);
            let to = Pos2::new(full.center().x, full.bottom() - 118.0 * s);
            return (cen.lerp(to, k), r + (72.0 * s - r) * k, (1.0 - u * 1.6).clamp(0.0, 1.0));
        }
        let forced = crate::gui::preview().then(|| std::env::var("DCB_PREVIEW_FLY").ok().and_then(|v| v.parse::<f32>().ok())).flatten();
        let u = if let Some(s) = forced {
            s / FLY_S
        } else {
            if self.fly_t0 == -1.0 {
                self.fly_t0 = now;
                super::sound::cue("panel", self.sound_on);
            }
            if self.fly_t0 < 0.0 || reduce_motion() {
                self.fly_t0 = f64::MIN;
                return (cen, r, 1.0);
            }
            ((now - self.fly_t0) as f32) / FLY_S
        };
        if u >= 1.0 {
            self.fly_t0 = f64::MIN;
            return (cen, r, 1.0);
        }
        if forced.is_none() {
            ui.ctx().request_repaint();
        }
        let u = u.clamp(0.0, 1.0);
        let k = u * u * (3.0 - 2.0 * u);
        // diem xuat phat = cho mat nho tren desktop (goc phai duoi, R25 theo man 1080)
        let from = Pos2::new(full.right() - 62.0 * s, full.bottom() - 54.0 * s);
        // duong bay hoi cong len (khong cat thang qua bang)
        let mid = Pos2::new((from.x + cen.x) * 0.5, from.y.min(cen.y) - full.height() * 0.04);
        let a = from.lerp(mid, k);
        let b = mid.lerp(cen, k);
        let pos = a.lerp(b, k);
        let rr = 25.0 * s + (r - 25.0 * s) * k;
        let dial = ((u - 0.55) / 0.45).clamp(0.0, 1.0);
        (pos, rr, dial)
    }

    /// T137 phu de 2 ben mat khi dang noi chuyen bang giong: trai = anh vua noi, phai = bot tra loi (go dan tung chu).
    /// `lo`..`hi` = khoang ngang giua 2 cot bang; `er` = ban kinh mat 3D.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_subs(&mut self, ui: &egui::Ui, p: &egui::Painter, cen: Pos2, er: f32, lo: f32, hi: f32, ty: Ty) {
        let vs = crate::voice::state();
        let now = ui.input(|i| i.time);
        let fresh = vs.last_at.is_some_and(|t| t.elapsed().as_secs_f32() < 12.0) || vs.speaking;
        if !(vs.connected || vs.mic_on) || !fresh || vs.lines.is_empty() {
            return;
        }
        let me = vs.lines.iter().rev().find(|l| l.0).map(|l| l.1.clone());
        let bot = vs.lines.iter().rev().find(|l| !l.0 && !l.1.starts_with('↪')).map(|l| l.1.clone());
        if let Some(b) = &bot {
            if *b != self.sub_txt {
                self.sub_txt = b.clone();
                self.sub_t0 = now;
            }
        }
        let typed_s = crate::gui::preview().then(|| std::env::var("DCB_PREVIEW_SUBT").ok().and_then(|v| v.parse::<f32>().ok())).flatten();
        let el = typed_s.unwrap_or((now - self.sub_t0) as f32);
        let gap = ty.b * 1.2;
        let size = ty.small();
        let box_w = |x0: f32, x1: f32| (x1 - x0).clamp(0.0, ty.b * 22.0);
        let note = vs.note.clone();
        let draw = |x0: f32, x1: f32, right: bool, who: &str, text: &str, col: Color32| {
            let w = box_w(x0, x1);
            if w < ty.b * 8.0 {
                return;
            }
            let lines = if text.is_empty() { vec![] } else { wrap_tail(p, text, size, w - ty.b * 1.6, 4) };
            // bao he thong: giu DAU cau (phan nghia), thua thi cat duoi (khac loi noi: giu phan moi nhat)
            let notes = if right && !note.is_empty() { wrap_head(p, &note, size, w - ty.b * 1.6, 2) } else { vec![] };
            let h = ty.b * 2.4 + (lines.len() + notes.len()) as f32 * size * 1.45 + ty.b * 0.6;
            let x = if right { x0 } else { x1 - w };
            let r = Rect::from_min_size(Pos2::new(x, cen.y - h / 2.0), Vec2::new(w, h));
            let pts = panel_shape(r, if right { 1.0 } else { -1.0 }, ty.b * 0.6, 0.0);
            // T137V4: nen duc truoc lop kinh -> vong mat / vach chia phia sau khong lo qua chu
            p.add(Shape::convex_polygon(pts.clone(), Color32::from_rgba_unmultiplied(3, 8, 13, 250), Stroke::NONE));
            super::inkcheck::plate(r);
            glass_fill(p, &pts, r);
            let mut cl = pts.clone();
            cl.push(pts[0]);
            p.add(Shape::line(cl, Stroke::new(1.0, c(150))));
            let tx = if right { r.left() + ty.b * 0.8 } else { r.right() - ty.b * 0.8 };
            let al = if right { Align2::LEFT_CENTER } else { Align2::RIGHT_CENTER };
            spaced(p, Pos2::new(tx, r.top() + ty.b * 1.1), al, who, size, col, ty.gap());
            for (i, ln) in lines.iter().enumerate() {
                spaced(p, Pos2::new(tx, r.top() + ty.b * 2.4 + size * (0.72 + 1.45 * i as f32)), al, ln, size, white(235), 0.0);
            }
            for (j, ln) in notes.iter().enumerate() {
                let i = lines.len() + j;
                spaced(p, Pos2::new(tx, r.top() + ty.b * 2.4 + size * (0.72 + 1.45 * i as f32)), al, ln, size, rgb(WARM, 235), 0.0);
            }
        };
        if let Some(m) = me {
            draw(lo, cen.x - er - gap, false, "ANH", &m, c(220));
        }
        if let Some(b) = bot {
            let n = b.chars().count();
            let k = ((el * SUB_CPS) as usize).min(n);
            let mut shown: String = b.chars().take(k).collect();
            if k < n {
                shown.push('▍');
                if typed_s.is_none() {
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
                }
            }
            draw(cen.x + er + gap, hi, true, "F.R.I.D.A.Y", &shown, rgb(WARM, 235));
        } else if !note.is_empty() {
            draw(cen.x + er + gap, hi, true, "F.R.I.D.A.Y", "", rgb(WARM, 235));
        }
    }

    /// T137: mat 3D (shader) trong vong ngam; tra ve false neu GPU khong chay duoc shader
    #[allow(clippy::too_many_arguments)]
    pub(super) fn eye3d(&mut self, ui: &egui::Ui, p: &egui::Painter, cen: Pos2, r: f32, full: Rect, look: Vec2, d: &HudData) -> bool {
        use super::oculus::{DeepStyle, EyeState};
        let now = ui.input(|i| i.time);
        let dt = if self.oc_t > 0.0 { (now - self.oc_t) as f32 } else { 0.0 };
        self.oc_t = now;
        let s_on = self.sound_on;
        // T137V5: xem thu trang thai (chi hieu ung) + SHARINGAN bat tay tu thanh nut
        let demo = self.demo_kind(now);
        let hold_deep = self.deep_hold || demo == Some(4);
        let oc = &mut self.oc;
        // T137V6: doan chuyen vao / ra FOCUS MODE chi bo khi anh giam chuyen dong; co game chi dung chuyen dong nen
        oc.still = user_reduce_motion();
        oc.calm = reduce_motion();
        let vs = crate::voice::state();
        let busy = d.busy.is_some() || d.mood == 1 || d.primary_state == 2;
        let st = match demo {
            Some(1) => EyeState::Listening,
            Some(2) => EyeState::Speaking,
            Some(3) => EyeState::Thinking,
            _ if vs.speaking => EyeState::Speaking,
            _ if vs.mic_on => EyeState::Listening,
            _ if busy => EyeState::Thinking,
            _ => EyeState::Ambient,
        };
        if st != oc.state {
            oc.set_state(st);
        }
        oc.level = (vs.level * 3.0).clamp(0.0, 1.0);
        oc.look.jump(look.x);
        oc.look_y.jump(look.y);
        oc.style = DeepStyle::parse(&d.eye_style);
        // nghi sau: chi khi dang co viec that su chay lau (>= 8 giay); xong viec thi ve xanh
        if busy {
            if self.busy_since < 0.0 {
                self.busy_since = now;
            }
        } else {
            self.busy_since = -1.0;
        }
        let pv = crate::gui::preview();
        let pv_deep = if pv { std::env::var("DCB_PREVIEW_DEEP").ok().and_then(|v| v.parse::<f32>().ok()) } else { None };
        let pv_boot = if pv { std::env::var("DCB_PREVIEW_BOOT").ok().and_then(|v| v.parse::<f32>().ok()) } else { None };
        // T137V6 xem truoc: chay THAT doan vao (DCB_PREVIEW_DEEP_RUN=giay) / doan ra (DCB_PREVIEW_RELAX_RUN=giay) qua deepen/relax + step,
        // dung lai o moc do de chup. Neu doan chuyen bi bo (still) thi anh chup ra trang thai cuoi.
        let pv_run = if pv { std::env::var("DCB_PREVIEW_DEEP_RUN").ok().and_then(|v| v.parse::<f32>().ok()) } else { None };
        let pv_relax = if pv { std::env::var("DCB_PREVIEW_RELAX_RUN").ok().and_then(|v| v.parse::<f32>().ok()) } else { None };
        let mut dt = dt;
        if let Some(t) = pv_run {
            oc.deepen();
            dt = (t - oc.deep_time()).clamp(0.0, dt);
        } else if let Some(t) = pv_relax {
            if !self.pv_relaxed {
                oc.set_deep_time(super::oculus::cue::DEEP_END);
                oc.relax();
                self.pv_relaxed = true;
            }
            dt = if oc.relax_time() < 0.0 { 0.0 } else { (t - oc.relax_time()).clamp(0.0, dt) };
        }
        if pv_run.is_some() || pv_relax.is_some() {
        } else if let Some(t) = pv_deep {
            oc.set_deep_time(t);
        } else if let Some(t) = pv_boot {
            oc.set_boot_time(t);
        } else {
            let was = oc.deep;
            if hold_deep || (self.busy_since >= 0.0 && now - self.busy_since >= 8.0) {
                oc.deepen();
            } else if !busy {
                oc.relax();
            }
            // am thanh theo dong bien (chi khi nut AM dang bat)
            if !was && oc.deep {
                super::sound::cue("advanced", s_on);
            } else if was && !oc.deep {
                super::sound::cue("relax", s_on);
            }
        }
        let moving = if pv_deep.is_some() || pv_boot.is_some() { oc.step(0.0, true) } else { oc.step(dt, true) };
        let acc = [self.tint[0] / 255.0, self.tint[1] / 255.0, self.tint[2] / 255.0];
        let u = oc.uniforms(r * ui.ctx().pixels_per_point(), true, acc);
        self.eye_flood = u.a[2];
        self.eye_gold = oc.style == DeepStyle::Original;
        if moving {
            // 60 khung/giay toi da, khong ve vo han
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(16));
        }
        // xem truoc: DCB_PREVIEW_FPS -> ghi so khung hinh / giay moi 5 giay (do hieu nang)
        if pv && std::env::var("DCB_PREVIEW_FPS").is_ok() {
            self.fps_n += 1;
            if self.fps_t0 < 0.0 {
                self.fps_t0 = now;
            } else if now - self.fps_t0 >= 5.0 {
                crate::paths::log_line("agentbot.log", &format!("HUD fps: {:.1} (mat {})", self.fps_n as f64 / (now - self.fps_t0), if moving { "dong" } else { "dung yen" }));
                self.fps_n = 0;
                self.fps_t0 = now;
            }
        }
        super::eye3d::paint(p, cen, r, full, u)
    }
    /// Mắt nhìn theo chuột qua lò xo (tắt dần, không nảy lâu). Chuột đứng yên -> đích đứng yên -> mắt dừng hẳn.
    /// Chuột ra ngoài HUD: giữ hướng nhìn cuối. Xem trước: DCB_PREVIEW_LOOK="x,y" (-1..1) đặt thẳng hướng nhìn.
    pub(super) fn eye_step(&mut self, ui: &egui::Ui, cen: Pos2, full: Rect) -> Vec2 {
        if let Some((x, y)) = std::env::var("DCB_PREVIEW_LOOK").ok().and_then(|v| {
            let (a, b) = v.split_once(',')?;
            Some((a.trim().parse::<f32>().ok()?, b.trim().parse::<f32>().ok()?))
        }) {
            self.eye = Vec2::new(x.clamp(-1.0, 1.0), y.clamp(-1.0, 1.0));
            self.eye_v = Vec2::ZERO;
            return self.eye;
        }
        if let Some(pp) = ui.input(|i| i.pointer.hover_pos()) {
            let tx = (pp.x - cen.x) / (full.width() * 0.32).max(1.0);
            let ty = (pp.y - cen.y) / (full.height() * 0.39).max(1.0);
            self.eye_tgt = Vec2::new(tx.clamp(-1.0, 1.0), ty.clamp(-1.0, 1.0));
        }
        if reduce_motion() {
            self.eye = self.eye_tgt;
            self.eye_v = Vec2::ZERO;
            return self.eye;
        }
        // lo xo tat dan: tan so rieng ~9 rad/s, he so tat 0.9 (gan nhu khong nay)
        let dt = ui.input(|i| i.stable_dt).min(0.05);
        let (w0, z) = (9.0f32, 0.9f32);
        let steps = 4;
        let h = dt / steps as f32;
        for _ in 0..steps {
            let acc = (self.eye_tgt - self.eye) * (w0 * w0) - self.eye_v * (2.0 * z * w0);
            self.eye_v += acc * h;
            self.eye += self.eye_v * h;
        }
        if (self.eye_tgt - self.eye).length() < 1e-4 && self.eye_v.length() < 1e-4 {
            self.eye = self.eye_tgt;
            self.eye_v = Vec2::ZERO;
        }
        self.eye
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_tilts_toward_center() {
        let r = Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(100.0, 200.0));
        // trai: canh phai (phia trong) ngan hon canh trai
        let l = panel_shape(r, -1.0, 8.0, 6.0);
        let (lmin, lmax) = (l.iter().filter(|q| q.x <= 0.1).map(|q| q.y).fold(f32::MAX, f32::min), l.iter().filter(|q| q.x <= 0.1).map(|q| q.y).fold(f32::MIN, f32::max));
        let (rmin, rmax) = (l.iter().filter(|q| q.x >= 99.9).map(|q| q.y).fold(f32::MAX, f32::min), l.iter().filter(|q| q.x >= 99.9).map(|q| q.y).fold(f32::MIN, f32::max));
        assert!(rmax - rmin < lmax - lmin);
        // phai: doi xung
        let rr = panel_shape(r, 1.0, 8.0, 6.0);
        let outer: Vec<f32> = rr.iter().filter(|q| q.x >= 99.9).map(|q| q.y).collect();
        let inner: Vec<f32> = rr.iter().filter(|q| q.x <= 0.1).map(|q| q.y).collect();
        let span = |v: &[f32]| v.iter().cloned().fold(f32::MIN, f32::max) - v.iter().cloned().fold(f32::MAX, f32::min);
        assert!(span(&inner) < span(&outer));
        // giua: khong nghieng
        assert_eq!(panel_shape(r, 0.0, 8.0, 6.0).len(), 6);
    }

    #[test]
    fn eye_spring_settles_and_stops() {
        let mut h = Hud::default();
        h.eye_tgt = Vec2::new(1.0, -0.5);
        for _ in 0..400 {
            let acc = (h.eye_tgt - h.eye) * 81.0 - h.eye_v * (2.0 * 0.9 * 9.0);
            h.eye_v += acc * 0.004;
            h.eye += h.eye_v * 0.004;
        }
        assert!((h.eye - h.eye_tgt).length() < 0.01);
    }
}
