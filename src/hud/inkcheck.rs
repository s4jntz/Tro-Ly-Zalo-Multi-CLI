//! T137V4 (anh 24/12 09:02 "Text vẫn đè quá"): bộ kiểm chữ bị đè / bị cắt, CHỈ chạy ở bản xem trước (--preview).
//! Mỗi khung hình ghi lại: vị trí mọi chữ HUD vẽ ra, các nét vẽ có thể đè lên chữ (hạt mưa chữ, vạch âm thanh,
//! vòng mắt, viền khung, thanh đèn, viền bảng) và các tấm nền đục (chữ nằm trên tấm nền thì nét vẽ phía sau không tính).
//! Bản chạy thật không ghi gì (một phép so bool mỗi lần gọi).
use eframe::egui::{Pos2, Rect};
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Copy, Debug)]
pub enum Ink {
    /// hộp (hạt mưa chữ, ...)
    Box(Rect),
    /// vành khuyên tâm, bán kính trong, bán kính ngoài
    Ring(Pos2, f32, f32),
    /// đoạn thẳng a-b, bề rộng nhìn thấy (kể cả quầng)
    Line(Pos2, Pos2, f32),
}

#[derive(Default)]
struct Reg {
    seq: u32,
    texts: Vec<(u32, String, Rect, Rect)>,
    inks: Vec<(u32, &'static str, Ink)>,
    plates: Vec<(u32, Rect)>,
    /// T137V5B: mieng nen / mieng che ve de len (dau nhay dong ho...) — ve SAU chu ma lan vao chu = loi
    covers: Vec<(u32, Rect)>,
}

static REG: Mutex<Reg> = Mutex::new(Reg { seq: 0, texts: Vec::new(), inks: Vec::new(), plates: Vec::new(), covers: Vec::new() });

pub fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::args().any(|a| a == "--preview"))
}

fn with<R>(f: impl FnOnce(&mut Reg) -> R) -> R {
    let mut g = REG.lock().unwrap_or_else(|e| e.into_inner());
    g.seq += 1;
    f(&mut g)
}

/// chữ vừa vẽ: `r` = khung chữ, `clip` = vùng vẽ của painter (chữ tràn ra ngoài = bị cắt)
pub fn text(s: &str, r: Rect, clip: Rect) {
    if !on() || !r.is_positive() || s.trim().is_empty() || !clip.intersects(r) {
        return;
    }
    with(|g| {
        let n = g.seq;
        g.texts.push((n, s.chars().take(40).collect(), r, clip));
    });
}

pub fn ink(name: &'static str, i: Ink) {
    if on() {
        with(|g| {
            let n = g.seq;
            g.inks.push((n, name, i));
        });
    }
}

/// đường gấp khúc (đóng hoặc mở) → các đoạn thẳng
pub fn ink_path(name: &'static str, pts: &[Pos2], w: f32) {
    if on() {
        for s in pts.windows(2) {
            ink(name, Ink::Line(s[0], s[1], w));
        }
    }
}

/// tấm nền đục: nét vẽ TRƯỚC nó và nằm dưới nó bị che
pub fn plate(r: Rect) {
    if on() {
        with(|g| {
            let n = g.seq;
            g.plates.push((n, r));
        });
    }
}

/// mieng che (hinh dac / ban dac ve de len): chu ve TRUOC no ma bi no lan vao = bi che mat 1 phan
pub fn cover(r: Rect) {
    if on() {
        with(|g| {
            let n = g.seq;
            g.covers.push((n, r));
        });
    }
}

/// chu bi mieng che / tam nen ve SAU no de len (vd. chan dau ":" dong ho bang o mau nen)
fn cover_hits(texts: &[(u32, String, Rect, Rect)], covers: &[(u32, Rect)]) -> Vec<String> {
    let mut out = vec![];
    for (ts, s, r, _) in texts {
        let gb = glyph_box(*r);
        for (cs, cr) in covers {
            let x = cr.intersect(gb);
            if *cs > *ts && x.is_positive() && x.width() > 1.0 && x.height() > 1.0 {
                out.push(format!("MIENG CHE DE CHU «{s}» (o {:.0},{:.0} {:.0}x{:.0} ve sau chu)", cr.left(), cr.top(), cr.width(), cr.height()));
                break;
            }
        }
    }
    out
}

pub fn clear() {
    if on() {
        *REG.lock().unwrap_or_else(|e| e.into_inner()) = Reg::default();
    }
}

fn rect_dist(r: Rect, q: Pos2) -> f32 {
    let dx = (r.left() - q.x).max(q.x - r.right()).max(0.0);
    let dy = (r.top() - q.y).max(q.y - r.bottom()).max(0.0);
    (dx * dx + dy * dy).sqrt()
}

fn seg_dist(a: Pos2, b: Pos2, q: Pos2) -> f32 {
    let ab = b - a;
    let t = if ab.length_sq() > 0.0 { ((q - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0) } else { 0.0 };
    (a + ab * t).distance(q)
}

/// khoảng cách giữa đoạn a-b và hộp r (0 = cắt nhau)
fn seg_rect(a: Pos2, b: Pos2, r: Rect) -> f32 {
    if r.contains(a) || r.contains(b) {
        return 0.0;
    }
    // đoạn cắt 1 cạnh của hộp?
    let edges = [(r.left_top(), r.right_top()), (r.right_top(), r.right_bottom()), (r.right_bottom(), r.left_bottom()), (r.left_bottom(), r.left_top())];
    let cross = |p1: Pos2, p2: Pos2, p3: Pos2, p4: Pos2| {
        let d = |a: Pos2, b: Pos2, c: Pos2| (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
        let (d1, d2, d3, d4) = (d(p3, p4, p1), d(p3, p4, p2), d(p1, p2, p3), d(p1, p2, p4));
        (d1 * d2 < 0.0) && (d3 * d4 < 0.0)
    };
    if edges.iter().any(|&(e0, e1)| cross(a, b, e0, e1)) {
        return 0.0;
    }
    let mut m = rect_dist(r, a).min(rect_dist(r, b));
    for (e0, _) in edges {
        m = m.min(seg_dist(a, b, e0));
    }
    m
}

/// chạm nhau? trả về true nếu nét `i` lấn vào khung chữ `t`
fn hits(i: &Ink, t: Rect) -> bool {
    match *i {
        Ink::Box(b) => {
            let x = b.intersect(t);
            x.is_positive() && x.width() > 1.0 && x.height() > 1.0
        }
        Ink::Ring(c, r0, r1) => {
            let dmin = rect_dist(t, c);
            let dmax = [t.left_top(), t.right_top(), t.left_bottom(), t.right_bottom()].iter().map(|q| q.distance(c)).fold(0.0, f32::max);
            dmin <= r1 && dmax >= r0
        }
        Ink::Line(a, b, w) => seg_rect(a, b, t) < w * 0.5,
    }
}

/// khung chữ "thật" (bỏ phần đệm dòng trên/dưới của galley)
fn glyph_box(r: Rect) -> Rect {
    let h = r.height();
    Rect::from_min_max(Pos2::new(r.left() + 0.5, r.top() + h * 0.14), Pos2::new(r.right() - 0.5, r.bottom() - h * 0.12))
}

/// báo cáo khung hình cuối: mỗi dòng 1 lỗi (đã gộp theo chữ + loại nét)
pub fn report() -> Vec<String> {
    let g = REG.lock().unwrap_or_else(|e| e.into_inner());
    let mut out = vec![];
    // 1. chữ bị cắt (tràn khỏi vùng vẽ)
    for (_, s, r, clip) in &g.texts {
        if !clip.expand(1.0).contains_rect(*r) && clip.intersects(*r) {
            out.push(format!("CHU BI CAT «{s}» (tran {:.0}px)", (clip.left() - r.left()).max(r.right() - clip.right()).max(clip.top() - r.top()).max(r.bottom() - clip.bottom())));
        }
    }
    // 2. chữ đè chữ
    for (i, (_, sa, a, _)) in g.texts.iter().enumerate() {
        let ga = glyph_box(*a);
        for (_, sb, b, _) in &g.texts[i + 1..] {
            if sa == sb && (a.min - b.min).length() < 3.0 {
                continue; // vẽ 2 lớp cùng chữ (bóng/quầng)
            }
            let x = ga.intersect(glyph_box(*b));
            if x.is_positive() && x.width() > 1.5 && x.height() > 1.5 {
                out.push(format!("CHU DE CHU «{sa}» vs «{sb}» ({:.0}x{:.0})", x.width(), x.height()));
            }
        }
    }
    // 3. nét vẽ đè chữ (trừ khi có tấm nền đục vẽ sau nét và trước chữ, che chỗ đó)
    let mut seen: std::collections::BTreeMap<(String, &'static str), (usize, String)> = Default::default();
    for (ts, s, r, _) in &g.texts {
        let gb = glyph_box(*r);
        for (is, name, i) in &g.inks {
            if !hits(i, gb) {
                continue;
            }
            let covered = g.plates.iter().any(|(ps, pr)| *ps > *is && *ps < *ts && pr.expand(1.0).contains_rect(gb));
            if !covered {
                let e = seen.entry((s.clone(), *name)).or_insert((0, String::new()));
                if e.0 == 0 {
                    let gi = match i {
                        Ink::Box(b) => format!("hop {:.0},{:.0} {:.0}x{:.0}", b.left(), b.top(), b.width(), b.height()),
                        Ink::Ring(c, r0, r1) => format!("vanh tam {:.0},{:.0} r {:.0}..{:.0}", c.x, c.y, r0, r1),
                        Ink::Line(a, b, w) => format!("net {:.0},{:.0}->{:.0},{:.0} rong {:.1}", a.x, a.y, b.x, b.y, w),
                    };
                    e.1 = format!("chu {:.0},{:.0} {:.0}x{:.0} / {gi}", gb.left(), gb.top(), gb.width(), gb.height());
                }
                e.0 += 1;
            }
        }
    }
    for ((s, name), (n, at)) in seen {
        out.push(format!("NET DE CHU «{s}» bi {name} de ({n} cho) [{at}]"));
    }
    // 4. mieng che / tam nen ve SAU chu de len chu
    let mut all: Vec<(u32, Rect)> = g.covers.clone();
    all.extend(g.plates.iter().copied());
    out.extend(cover_hits(&g.texts, &all));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Vec2;
    #[test]
    fn ring_and_line_hits() {
        let t = Rect::from_min_size(Pos2::new(100.0, 100.0), Vec2::new(50.0, 10.0));
        assert!(hits(&Ink::Ring(Pos2::new(0.0, 0.0), 140.0, 150.0), t));
        assert!(!hits(&Ink::Ring(Pos2::new(0.0, 0.0), 10.0, 100.0), t));
        assert!(hits(&Ink::Line(Pos2::new(90.0, 105.0), Pos2::new(200.0, 105.0), 2.0), t));
        assert!(!hits(&Ink::Line(Pos2::new(90.0, 130.0), Pos2::new(200.0, 130.0), 4.0), t));
        assert!(hits(&Ink::Line(Pos2::new(90.0, 113.0), Pos2::new(200.0, 113.0), 8.0), t));
    }

    #[test]
    fn cover_after_text_is_caught() {
        // T137V5B: o mau nen dat giua "11:29" ve sau chu -> che cham tren dau ":"
        let t = Rect::from_min_size(Pos2::new(100.0, 100.0), Vec2::new(200.0, 80.0));
        let texts = vec![(5u32, "11:29".to_string(), t, t.expand(50.0))];
        let blink = Rect::from_center_size(t.center(), Vec2::new(8.0, 32.0));
        assert_eq!(cover_hits(&texts, &[(6, blink)]).len(), 1);
        // tam nen ve TRUOC chu (nen cua chu) khong tinh
        assert!(cover_hits(&texts, &[(4, t.expand(4.0))]).is_empty());
        // o xa chu khong tinh
        assert!(cover_hits(&texts, &[(6, Rect::from_min_size(Pos2::new(400.0, 100.0), Vec2::new(20.0, 20.0)))]).is_empty());
    }
}
