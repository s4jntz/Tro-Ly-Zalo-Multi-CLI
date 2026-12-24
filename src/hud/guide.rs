//! T137V2 con tro dan (ITACHI Lead/Spot, video 70-81 s): bot noi toi o nao tren HUD thi 1 dom sang
//! bay tu mat toi dung o do, o do sang len. Chi trong HUD cua chinh DCB (con tro vao app khac la T138).
//! Khop theo tieu de bang dang hien (khung HE THONG, O DIA, NHANH...), lay o vua duoc go toi trong cau tra loi.
use super::*;
use std::sync::Mutex;

/// tieu de + khung cua cac bang dang hien trong khung hinh nay (frame_r ghi vao)
static TITLES: Mutex<Vec<(String, Rect)>> = Mutex::new(Vec::new());

pub(super) fn note_title(title: &str, r: Rect) {
    let key = title.split(" · ").next().unwrap_or(title).trim().to_lowercase();
    if key.chars().count() >= 3 {
        TITLES.lock().unwrap_or_else(|e| e.into_inner()).push((key, r));
    }
}

/// khung cac bang dang hien (de mua chu tranh ra)
pub(super) fn panel_rects() -> Vec<Rect> {
    TITLES.lock().unwrap_or_else(|e| e.into_inner()).iter().map(|x| x.1).collect()
}

pub(super) fn clear_titles() {
    TITLES.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// o duoc nhac toi gan nhat trong phan cau da go (`typed` ky tu dau)
pub(super) fn pick(text: &str, typed: usize, titles: &[(String, Rect)]) -> Option<(String, Rect)> {
    let low = text.to_lowercase();
    let cut = low.char_indices().nth(typed).map_or(low.len(), |(i, _)| i);
    let seen = &low[..cut];
    titles.iter().filter_map(|(k, r)| seen.rfind(k.as_str()).map(|at| (at, k, r))).max_by_key(|(at, k, _)| (*at, k.len())).map(|(_, k, r)| (k.clone(), *r))
}

const FLY: f32 = 0.7;

impl Hud {
    pub(super) fn draw_guide(&mut self, ui: &egui::Ui, p: &egui::Painter, ty: Ty) {
        let titles = std::mem::take(&mut *TITLES.lock().unwrap_or_else(|e| e.into_inner()));
        let now = ui.input(|i| i.time);
        let prev = crate::gui::preview().then(|| std::env::var("DCB_PREVIEW_GUIDE").ok()).flatten();
        let (text, el) = match &prev {
            Some(t) => (t.clone(), std::env::var("DCB_PREVIEW_SUBT").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(30.0)),
            None => (self.sub_txt.clone(), (now - self.sub_t0) as f32),
        };
        // het noi qua 4 giay (sau khi go xong) thi thoi dan
        let n = text.chars().count();
        let done_at = n as f32 / super::eye::SUB_CPS;
        let fresh = prev.is_some() || (!text.is_empty() && el < done_at + 4.0 && crate::voice::state().last_at.is_some_and(|t| t.elapsed().as_secs_f32() < 12.0));
        let target = if fresh { pick(&text, (el * super::eye::SUB_CPS) as usize, &titles) } else { None };
        // xem truoc o thu 2: bay tu o truoc do (DCB_PREVIEW_GUIDE_FROM = tieu de o truoc)
        if let (Some(_), Some(f)) = (&prev, std::env::var("DCB_PREVIEW_GUIDE_FROM").ok()) {
            let fk = f.to_lowercase();
            if let Some((_, r)) = titles.iter().find(|(k, _)| *k == fk) {
                if self.guide_key.is_empty() {
                    self.guide_key = fk;
                    self.guide_pos = Pos2::new(r.left() + ty.pad() * 0.22, r.top() + ty.head_h() * 0.5);
                }
            }
        }
        let Some((key, rect)) = target else {
            self.guide_key.clear();
            return;
        };
        let eye = self.ring_c.unwrap_or(rect.center());
        let goal = Pos2::new(rect.left() + ty.pad() * 0.22, rect.top() + ty.head_h() * 0.5);
        if key != self.guide_key {
            self.guide_from = if self.guide_key.is_empty() { eye } else { self.guide_pos };
            self.guide_key = key;
            self.guide_t0 = now;
        }
        // xem truoc: dung thoi diem co dinh (khung hinh chup sau vai giay van dung pha bay)
        let fly_el = match &prev {
            Some(_) => std::env::var("DCB_PREVIEW_GUIDE_T").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(2.0),
            None => (now - self.guide_t0) as f32,
        };
        let u = (fly_el / FLY).clamp(0.0, 1.0);
        let k = u * u * (3.0 - 2.0 * u);
        // duong cong nhe (vong len tren) cho giong tay nguoi chi
        let mid = self.guide_from.lerp(goal, 0.5) - Vec2::new(0.0, self.guide_from.distance(goal) * 0.18);
        let pos = self.guide_from.lerp(mid, k).lerp(mid.lerp(goal, k), k);
        self.guide_pos = pos;
        let (r0, g0, b0) = accent();
        let acc = |a: u8| Color32::from_rgba_unmultiplied(r0, g0, b0, a);
        let t = now as f32;
        // vet sau dom sang
        if u < 1.0 {
            for i in 1..9 {
                let kk = (k - i as f32 * 0.035).max(0.0);
                let q = self.guide_from.lerp(mid, kk).lerp(mid.lerp(goal, kk), kk);
                p.circle_filled(q, ty.b * (0.32 - i as f32 * 0.03).max(0.06), acc((150 - i * 16) as u8));
            }
        }
        for (rr, a) in [(1.6, 28u8), (1.0, 60), (0.55, 140)] {
            p.circle_filled(pos, ty.b * rr * (1.0 + 0.12 * (t * 6.0).sin()), acc(a));
        }
        p.circle_filled(pos, ty.b * 0.22, Color32::from_rgba_unmultiplied(235, 248, 255, 240));
        if u >= 1.0 {
            // toi noi: vien o sang + 2 goc nhap nhay, toi dan khi noi xong
            let fade = if prev.is_some() { 1.0 } else { (1.0 - (el - done_at).max(0.0) / 4.0).clamp(0.0, 1.0) };
            let pulse = 0.65 + 0.35 * (t * 4.0).sin();
            let a = (200.0 * fade * pulse) as u8;
            let rr = rect.expand(ty.b * 0.25);
            p.rect_stroke(rr, ty.b * 0.3, Stroke::new(2.0, acc(a)), egui::StrokeKind::Outside);
            p.rect_filled(rr, ty.b * 0.3, acc((22.0 * fade) as u8));
            let c = ty.b * 1.2;
            for (o, dx, dy) in [(rr.left_top(), 1.0, 1.0), (rr.right_top(), -1.0, 1.0), (rr.left_bottom(), 1.0, -1.0), (rr.right_bottom(), -1.0, -1.0)] {
                p.line_segment([o, o + Vec2::new(c * dx, 0.0)], Stroke::new(3.0, acc((255.0 * fade) as u8)));
                p.line_segment([o, o + Vec2::new(0.0, c * dy)], Stroke::new(3.0, acc((255.0 * fade) as u8)));
            }
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_latest_typed_panel() {
        let r1 = Rect::from_min_size(Pos2::ZERO, Vec2::splat(10.0));
        let r2 = Rect::from_min_size(Pos2::new(50.0, 0.0), Vec2::splat(10.0));
        let ts = vec![("ổ đĩa".to_string(), r1), ("nhanh".to_string(), r2)];
        let s = "Ổ đĩa C còn 500 GB, anh xem thêm ô NHANH nhé";
        assert_eq!(pick(s, 10, &ts).map(|x| x.0), Some("ổ đĩa".into()));
        assert_eq!(pick(s, 200, &ts).map(|x| x.0), Some("nhanh".into()));
        assert!(pick(s, 2, &ts).is_none());
        assert!(pick("không nói tới ô nào", 99, &ts).is_none());
    }
}
