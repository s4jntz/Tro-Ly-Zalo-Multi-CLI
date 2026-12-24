//! Tách từ hud.rs (t113 P4: chia file lớn, không đổi hành vi).
#![allow(unused_imports)]
use super::*;

impl Hud {
    /// Tien do hien cua khung thu i (0..1)
    pub(super) fn rv_k(&self, i: usize) -> f32 {
        ((self.rv - i as f32 * RV_STEP) / RV_DUR).clamp(0.0, 1.0)
    }
    /// Painter cho khung thu i: khung ben trai truot tu ngoai mep trai vao, ben phai tu mep phai vao, khung giua mo dan.
    /// Vao: ease-out; ra: chay nguoc cung duong cong (thanh ease-in). Xong hoat canh -> ve thang, khong lop rieng.
    /// T137V5: bang tong quan sau khi xet an (nhom tat o thanh nut / ✕) + cho anh da keo; None = dang an
    pub(super) fn panel_at(&self, p: &egui::Painter, key: &str, r0: Rect, full: Rect, i: usize) -> Option<(egui::Painter, Rect)> {
        if !self.ctl.shown(key) {
            return None;
        }
        let r = self.ctl.place(key, r0, full);
        Some((self.rp(p, r, i), r))
    }

    /// T137V5: ve 1 bang may (TRANG THAI MAY / O DIA / NHAN XU LY) co an / keo / ✕
    #[allow(clippy::too_many_arguments)]
    pub(super) fn sysmon_panel(&mut self, ui: &egui::Ui, p: &egui::Painter, key: &'static str, r0: Rect, full: Rect, ty: Ty, d: &HudData) {
        let Some((pp, r)) = self.panel_at(p, key, r0, full, 6) else { return };
        match key {
            "machine" => super::sysmon::draw_machine(&pp, r, ty, d),
            "storage" => super::sysmon::draw_storage(&pp, r, ty, d),
            _ => super::sysmon::draw_cores(&pp, r, ty, d),
        }
        self.panel_chrome(ui, &pp, key, r, full, ty);
    }

    pub(super) fn rp(&self, p: &egui::Painter, r: Rect, i: usize) -> egui::Painter {
        let k = self.rv_k(i);
        if k >= 1.0 {
            return p.clone();
        }
        if k <= 0.0 {
            return p.with_clip_rect(Rect::NOTHING);
        }
        let e = ease(k);
        let full = p.clip_rect();
        let dx = r.center().x - full.center().x;
        let side = if dx < -full.width() * 0.04 { -1.0 } else if dx > full.width() * 0.04 { 1.0 } else { 0.0 };
        if side == 0.0 {
            let mut q = p.clone();
            q.multiply_opacity(e);
            return q;
        }
        let dist = if side < 0.0 { r.right() - full.left() } else { full.right() - r.left() } + 24.0;
        let parent = p.layer_id();
        let layer = egui::LayerId::new(parent.order, parent.id.with(("hud-slide", i)));
        let ctx = p.ctx().clone();
        ctx.set_sublayer(parent, layer);
        ctx.set_transform_layer(layer, egui::emath::TSTransform::from_translation(Vec2::new(side * dist * (1.0 - e), 0.0)));
        let mut q = egui::Painter::new(ctx, layer, full);
        q.multiply_opacity(0.4 + 0.6 * e);
        q
    }
    /// Boc hieu ung moi cho cac o `slots`
    pub(super) fn pick_slots(&mut self, slots: &[usize]) {
        let seed = fx_seed_now();
        let last: Vec<u8> = slots.iter().map(|&i| self.fx_kind[i]).collect();
        for (j, k) in fx_pick(&last, seed).into_iter().enumerate() {
            self.fx_kind[slots[j]] = k;
        }
        self.fx_seed = seed as u32;
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, pages: &[&str]) -> HudOut {
        // bo kiem bo cuc chi xet nhan cua khung hinh nay
        LABELS.lock().unwrap_or_else(|e| e.into_inner()).clear();
        super::inkcheck::clear();
        if !self.rain.showing() {
            super::draw::FRAME_TEXT.lock().unwrap_or_else(|e| e.into_inner()).clear();
        }
        super::guide::clear_titles();
        let full = ui.max_rect();
        let _ = ui.allocate_rect(full, Sense::click());
        if let Some(sp) = super::overlay::preview_spot() {
            // xem truoc mat tren desktop: nen thu + mat o dung cho (khong ve HUD)
            self.draw_overlay_preview(ui, full, sp);
            return HudOut { action: HudAction::None, work: None, fade: 0.0 };
        }
        let p = ui.painter_at(full);
        p.rect_filled(full, 0.0, Color32::BLACK);
        let t = ui.input(|i| i.time) as f32;
        let mut d = self.data.clone();
        // thanh bar chay dan toi so that (khong nhay cuc)
        {
            let kk = (ui.input(|i| i.stable_dt).min(0.1) * 4.0).min(1.0);
            let real = [d.cpu, d.ram, d.disk_d, d.disk_z.unwrap_or(0.0)];
            for j in 0..4 {
                self.shown[j] += (real[j] - self.shown[j]) * kk;
            }
            d.cpu = self.shown[0];
            d.ram = self.shown[1];
            d.disk_d = self.shown[2];
            if d.disk_z.is_some() {
                d.disk_z = Some(self.shown[3]);
            }
        }
        // chuyen mau muot (~0.4 giay) ve mau trang thai, khong nhap nhay
        let target = mood_color(d.mood, self.rgb_on);
        let k = (ui.input(|i| i.stable_dt).min(0.1) * 2.5).min(1.0);
        for (j, v) in [target.0, target.1, target.2].into_iter().enumerate() {
            self.tint[j] += (v as f32 - self.tint[j]) * k;
        }
        let px = |x: f32| x.round().clamp(0.0, 255.0) as u32;
        // T137: mat bien do (Sharingan) / vang (mat goc) -> ca HUD doi mau theo, ve lai thi tro ve
        let fl = self.eye_flood;
        super::fx2d::set_flood(fl);
        let red = if self.eye_gold { [255.0, 163.0, 38.0] } else { [255.0, 51.0, 51.0] };
        let mixc = |j: usize| self.tint[j] + (red[j] - self.tint[j]) * fl;
        ACC.store((px(mixc(0)) << 16) | (px(mixc(1)) << 8) | px(mixc(2)), std::sync::atomic::Ordering::Relaxed);
        // anh tai xong -> texture (RAM)
        while let Ok((u, img)) = self.pic_rx.try_recv() {
            if let Some(slot) = self.pics.get_mut(&u) {
                *slot = match img {
                    Some(ci) => Pic::Ready(ui.ctx().load_texture(format!("hud-pic-{}", pics_seq()), ci, egui::TextureOptions::LINEAR)),
                    None => Pic::Failed,
                };
            }
        }
        let (w, h) = (full.width(), full.height());
        let portrait = h > w * 1.05;
        // mot thang chu cho tat ca, tinh tu man hinh
        // anh muon chu nho lai (14/12/2026)
        let ty = Ty { b: if portrait { (w / 58.0).min(h / 108.0) } else { (h / 68.0).min(w / 112.0) }.max(10.0) };
        let m = (w.min(h) * 0.035).max(ty.b); // le an toan
        let gap = ty.b * 0.9;
        self.b_last = ty.b;
        let mut action = HudAction::None;
        let task_act: Option<(String, bool)> = None;
        let task_r: Option<Rect> = None;
        let mut quick: Option<(Quick, Rect)> = None;
        self.ring_r = None;
        // trang dang mo trong khu lam viec
        if matches!(self.open, Some(HudPanel::Page(i)) if i >= pages.len()) {
            self.open = None;
        }
        let sel = match self.open {
            Some(HudPanel::Page(i)) => Some(i),
            _ => None,
        };
        let opened = self.open.is_some();
        let mut toggle: Option<(HudPanel, Rect)> = None;
        let now = ui.input(|i| i.time);
        // tu an khung khi chuot roi HUD > 1.5 giay; khong an khi dang mo trang / o lenh / hop xac nhan / anh / dang go
        {
            if let Some(pp) = ui.input(|i| i.pointer.hover_pos()) {
                // dang an HUD ma chuot nam tren lich full: xem / bam lich, KHONG lam HUD hien lai (anh 15/12)
                if !self.rv_showing && self.cal_big_r.is_some_and(|(r, _, _)| r.contains(pp)) {
                    self.cal_touch = now;
                } else {
                    self.rv_seen = now;
                }
            }
            let keep = self.open.is_some() || self.confirm.is_some() || self.zoom.is_some() || ui.ctx().egui_wants_keyboard_input();
            // dang dong buong lai: cac khung tan (truot ra 2 mep)
            let show = (keep || now - self.rv_seen < RV_DELAY) && self.close_t0 == f64::MIN;
            if show && !self.rv_showing {
                // bat dau hien: tu an het va da qua 10 giay -> boc hieu ung moi cho tung o; khong thi chi mo dan
                self.fx_quick = self.rv > 0.0 || now - self.rv_zero_at < RV_QUICK || reduce_motion();
                if !self.fx_quick {
                    self.pick_slots(&[0, 1, 2, 3, 4, 5, 6, 7, 8]);
                }
            }
            self.rv_showing = show;
            let dt = ui.input(|i| i.stable_dt).min(0.1);
            let was = self.rv;
            self.rv = if show { (self.rv + dt).min(RV_MAX) } else { (self.rv - dt).max(0.0) };
            if was > 0.0 && self.rv <= 0.0 {
                self.rv_zero_at = now;
            }
            if std::env::var("DCB_PREVIEW_HUD_ONLY").is_ok() {
                // xem truoc: hien du, hoac DCB_PREVIEW_RV=<giay hoat canh> de chup giua chung
                self.rv = std::env::var("DCB_PREVIEW_RV").ok().and_then(|v| v.parse().ok()).unwrap_or(RV_MAX);
                if let Some(c) = std::env::var("DCB_PREVIEW_CLOSE").ok().and_then(|v| v.parse::<f32>().ok()) {
                    self.rv = (RV_MAX - c).max(0.0);
                }
                self.rv_showing = true;
                self.fx_quick = false;
                if let Some(f) = std::env::var("DCB_PREVIEW_FX").ok().and_then(|v| v.parse::<u8>().ok()) {
                    self.fx_kind = [f; 11];
                }
            }
        }
        // khu lam viec vua doi -> bat dau hoat canh bung (tu o vua bam) hoac thu ve
        if self.open != self.prev_open {
            if self.open.is_some() {
                self.anim_t0 = now;
                self.anim_from = self.origin_next.take();
                self.pick_slots(&[9]);
                CARD_SEED.store(fx_seed_now(), std::sync::atomic::Ordering::Relaxed);
            } else if let Some(lw) = self.last_work {
                self.closing = Some((lw, self.anim_from, now));
            }
            self.origin_next = None;
            self.leave_at = None;
            self.prev_open = self.open;
        }
        if ui.input(|i| i.pointer.any_click()) {
            if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
                self.ripples.push((pos, now));
                if self.sound_on {
                    play_tick();
                }
            }
        }
        let mut clicked: Option<usize> = None;
        let mut work_r: Option<Rect> = None;
        draw_grid(&p, full, ty, t);
        // t112: dev dang viet code -> mua ky tu lay tu code that, nam duoi cac vong tron
        let rain_k = self.rain.update(now);
        if rain_k > 0.0 {
            // T137V3: mua chu chi chay o nen trong (vung bang / chu / mat lay tu khung hinh truoc)
            let pad = ty.b * 0.6;
            self.rain.avoid = self.rain_avoid.iter().map(|r| r.expand(pad)).collect();
            // T137V4: tranh ca moi chu HUD cua khung hinh truoc (chip thoi tiet, o trang thai, phu de, dong DEV...)
            self.rain.avoid.extend(std::mem::take(&mut *super::draw::FRAME_TEXT.lock().unwrap_or_else(|e| e.into_inner())).into_iter().map(|r| r.expand(ty.b * 0.5)));
            self.rain.hole = self.rain_hole;
            self.rain.draw(&p, full, ty.b, accent(), reduce_motion());
        }
        if self.ctl.dim {
            // T137V5 NEN TOI: phu toi luoi nen + mua chu (bang, chu, mat ve sau nen khong bi toi)
            p.rect_filled(full, 0.0, Color32::from_black_alpha(170));
        }
        self.rain_extra.clear();
        // chu chay + huong dan, trong vung an toan
        // T137: thanh nut tron (dock) sat canh duoi, trong khung vien; dong huong dan ngay tren dock
        let dock_rad = ty.b * 1.35;
        let dock_h = dock_rad * 2.0 + ty.b * 2.1;
        let dock_y = full.bottom() - ty.b * 1.6 - dock_h;
        const BK: f32 = 0.78;
        let tb = Ty { b: ty.b * BK };
        // T137V5: 9 nut nhu ITACHI Dock: RA LENH · MIC · HE THONG · MAY · TAI KHOAN · SHARINGAN · DIEU KHIEN · AM · AN
        // hep man (man doc): o hep lai, chua cho 2 ben cho mat nho / vach am / nut DUNG NOI
        const N_DOCK: usize = 9;
        // man doc: nut DUNG NOI khong nam ben phai thanh (thay dong huong dan) -> chi chua cho vach am
        let side = if portrait { ty.b * 5.6 } else { ty.b * 11.0 };
        let step = (dock_rad * 4.6).min((full.width() - m * 2.0 - side * 2.0 - dock_rad * 1.6) / N_DOCK as f32);
        super::eye::DOCK_LW.with(|lw| lw.set(step - ty.b * 0.3));
        // T137V5B: 1 co chu cho ca 9 nhan, theo nhan dai nhat (moi trang thai cua nut), khe >= 1 chu;
        // "AN XUONG KHAY" lam nhan bi thu qua nho -> rut thanh "AN"
        const DOCK_LABELS: [&str; 16] = ["RA LỆNH", "THU GỌN", "MIC TẮT", "ĐANG NGHE", "ĐANG NÓI", "ĐANG NỐI MIC", "ĐANG NỐI LẠI", "MIC ĐÃ TẮT", "HỆ THỐNG", "MÁY", "TÀI KHOẢN", "FOCUS MODE", "ĐIỀU KHIỂN", "ÂM: BẬT", "ÂM: TẮT", "MIC KHOÁ"];
        let ls_base = super::eye::dock_label_size(&p, &DOCK_LABELS, step, ty);
        let ls_long = ls_base.min(super::eye::dock_label_size(&p, &["ẨN XUỐNG KHAY"], step, ty));
        let hide_lab = if ls_long >= ls_base * 0.95 { "ẨN XUỐNG KHAY" } else { "ẨN" };
        super::eye::DOCK_LS.with(|v| v.set(if hide_lab == "ẨN" { ls_base } else { ls_long }));
        let dock_w = step * N_DOCK as f32 + dock_rad * 1.6;
        let dock_r = Rect::from_min_size(Pos2::new(full.center().x - dock_w / 2.0, dock_y), Vec2::new(dock_w, dock_h));
        // mat nho (dang mo trang) nam ben trai thanh nut, ngoai vach am micro: (tam x, ban kinh mat)
        let mut small_eye: Option<(f32, f32)> = None;
        // hang DUNG NOI / GIONG duoi vong mat dang hien (thi khong can nut DUNG NOI o thanh nut)
        let mut ring_row = false;
        let mut hint_off = false;
        let hint_y = dock_y - ty.b * 0.9;
        // T137V4: hop chu noi chuyen (khi khong co phu de 2 ben mat: man doc / dang mo trang) co cho rieng,
        // cac bang dung truoc no -> khong phu len bang nua
        let vs0 = crate::voice::state();
        let v_recent = vs0.last_at.is_some_and(|a| a.elapsed() < Duration::from_secs(20));
        let v_rows = if (portrait || self.open.is_some()) && (vs0.mic_on || vs0.speaking || v_recent) && (!vs0.lines.is_empty() || !vs0.note.is_empty()) {
            vs0.lines.len().min(3) + usize::from(!vs0.note.is_empty())
        } else {
            0
        };
        let v_lh = ty.b * 1.35;
        // man doc: ca cot bang dung truoc hop; man ngang: chi vung trang giua (2 cot ben giu nguyen, khong bi ep)
        let v_res = if v_rows > 0 { v_lh * v_rows as f32 + ty.b * 1.6 } else { 0.0 };
        let bottom = hint_y - ty.b * 1.0 - if portrait { v_res } else { 0.0 };
        let bottom_mid = hint_y - ty.b * 1.0 - v_res;
        let mut v_span: Option<(f32, f32)> = None;
        let top = full.top() + m;
        let (l, rgt) = (full.left() + m, full.right() - m);
        let hint = if portrait {
            let cx = full.center().x;
            let cw = rgt - l;
            // T137V3: ten bot nam duoi duong lom cua khung (truoc: vien khung cat ngang chu F.R.I.D.A.Y)
            let notch_b = super::eye::bezel_geom(full, ty).0.top() + super::eye::bezel_geom(full, ty).2;
            let y = draw_title(&p, cx, top.max(notch_b + ty.b * 0.7), ty, &d, cw);
            let y = draw_clock(&p, cx, y + ty.b * 0.8, egui::Align::Center, ty, &d, cw);
            // vong ~40% chieu ngang, nhung nho lai neu phan ben duoi khong du cho (khong de nut de len khung lenh)
            // o trang: 2 hang chan (10 o -> 5 x 2, khong hang le; Primary chot 14/12 theo quy tac can chinh cua anh)
            let cols = pages.len().div_ceil(2).max(1);
            // o trang dung chung khoang cach gap -> 2 o = dung 1 cot cua luoi 2 cot ben duoi
            let g2 = gap;
            let chh = ty.b * 2.2;
            let pages_h = pages.len().div_ceil(cols) as f32 * (chh + g2) - g2 + gap * 1.5;
            let below = pages_h
                + sys_h(ty).max(tel_h(ty)) + gap
                + mail_h(ty).max(quick_h(ty)) + gap
                // T137V5: giu du cao cho O DIA / NHAN XU LY (truoc: hop chu noi chuyen hien -> 2 cot bi ep det)
                + super::sysmon::storage_h(ty).max(super::sysmon::cores_h(ty));
            // T137V5: o trang thai duoi mat cach hang o trang dung 1 khoang `gap` (truoc ~7 px)
            let pill_gap = (ty.b * 1.8 + gap).max(ty.b * 2.4);
            let room = (bottom - y - ty.b * 2.2 - pill_gap - below) / 2.03;
            let r = (w * 0.2).min(h * 0.115).min(room).max(w * 0.08);
            let cen = Pos2::new(cx, y + ty.b * 2.2 + r);
            // T137: mat nho hon vong cu 1 chut de thuoc ngam + dong trang thai nam trong cho cua vong
            let re = r * 0.78;
            self.rain_extra.push(Rect::from_min_max(full.min, Pos2::new(full.right(), cen.y - re * 1.3)));
            let look = self.eye_step(ui, cen, full);
            let ok3d = super::eye3d::gl_error().is_none();
            let (fc, fr, fa) = self.fly(ui, full, cen, re * eye_k());
            let mut pd = p.clone();
            pd.multiply_opacity(fa);
            draw_eye(&pd, cen, re, ty, t, &d, look, crate::voice::state().mic_on, !ok3d);
            if ok3d {
                self.eye3d(ui, &p, fc, fr, full, look, &d);
            }
            let mut sp = p.clone();
            sp.multiply_opacity(self.close_fade(now));
            let st_r = draw_eye_status(&sp, Pos2::new(cen.x, cen.y + re * 1.32), ty, &d, cw);
            self.ring_c = Some(cen);
            self.ring_r = Some(re);
            ink_dial(cen, re);
            // o trang: 2 hang ngay duoi vong
            let chw = (cw - g2 * (cols as f32 - 1.0)) / cols as f32;
            let y0 = (cen.y + r + ty.b * 2.4).max(st_r.bottom() + gap);
            let p0 = p.clone();
            if let Some((cr, _, hk)) = self.cal_big(&p0, Rect::from_min_max(Pos2::new(l, y0), Pos2::new(rgt, bottom)), ty, true) {
                // T137 man doc: duoi lich = TRANG THAI MAY | O DIA (2 cot), roi NHAN XU LY ca hang
                let mut q = p0.clone();
                q.multiply_opacity(hk);
                // hop chu noi chuyen dang hien: dung truoc no (bottom da tru cho hop)
                let yb = if v_rows > 0 { bottom } else { dock_y + dock_h - ty.b * 2.2 };
                let y1 = cr.bottom() + gap;
                let half = (cr.width() - gap) / 2.0;
                let top_h = super::sysmon::machine_h(ty).max(super::sysmon::storage_h(ty));
                if yb - y1 >= top_h {
                    super::sysmon::draw_machine(&q, Rect::from_min_size(Pos2::new(l, y1), Vec2::new(half, top_h)), ty, &d);
                    super::sysmon::draw_storage(&q, Rect::from_min_size(Pos2::new(l + half + gap, y1), Vec2::new(half, top_h)), ty, &d);
                    let y2 = y1 + top_h + gap;
                    let ch = (yb - y2).min(super::sysmon::cores_h(ty) * 1.6);
                    if ch >= super::sysmon::cores_h(ty) * 0.6 {
                        super::sysmon::draw_cores(&q, Rect::from_min_size(Pos2::new(l, y2), Vec2::new(cr.width(), ch)), ty, &d);
                    }
                }
            }
            let p = self.rp(&p0, Rect::from_min_max(Pos2::new(l, y0), Pos2::new(rgt, y0 + pages_h - gap * 1.5)), 0);
            for (i, name) in pages.iter().enumerate() {
                let (rw, cl) = (i / cols, i % cols);
                let rect = Rect::from_min_size(Pos2::new(l + cl as f32 * (chw + g2), y0 + rw as f32 * (chh + g2)), Vec2::new(chw, chh));
                let hit = ui.interact(rect, ui.scope_id().with(("hud-page", i)), Sense::click());
                p.rect_filled(rect, 4.0, dk(0.09, 200));
                let on = sel == Some(i);
                p.rect_stroke(rect, 4.0, Stroke::new(if on { 2.0 } else { 1.0 }, if hit.hovered() || on { white(230) } else { c(110) }), egui::StrokeKind::Inside);
                let ha = ui.ctx().animate_bool_with_time(hit.id, hit.hovered(), 0.18);
                if ha < 0.5 && !on {
                    fx_trace(&p, rect, t, i as f32 * 0.137);
                }
                fx_hover(&p, rect, ha, t, ty, true);
                put_shrink(&p, rect.center(), Align2::CENTER_CENTER, &name.to_uppercase(), ty.small(), if hit.hovered() || on { white(255) } else { c(225) }, ty.gap(), chw - ty.b);
                if hit.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    clicked = Some(i);
                    self.origin_next = Some(rect);
                }
            }
            let p = p0;
            let mut y = y0 + pages.len().div_ceil(cols) as f32 * (chh + g2) - g2 + gap * 1.5;
            if opened {
                // khu lam viec thay cho cac bang ben duoi; o trang phia tren van bam de chuyen trang
                work_r = Some(Rect::from_min_max(Pos2::new(l, y), Pos2::new(rgt, bottom)));
            } else {
            // hang 1: he thong | telemetry
            let pw = (cw - gap) / 2.0;
            let h1 = sys_h(ty).max(tel_h(ty));
            let (sr0, tl0) = (Rect::from_min_size(Pos2::new(l, y), Vec2::new(pw, h1)), Rect::from_min_size(Pos2::new(l + pw + gap, y), Vec2::new(pw, h1)));
            if let Some((pp, sr)) = self.panel_at(&p, "sys", sr0, full, 1) {
                let sen = draw_system(&pp, sr, ty, &d);
                if panel_hit(ui, sen, "sentry").clicked() {
                    self.confirm = Some((SENTRY_TOGGLE.into(), "CANH PHÒNG".into()));
                }
                self.panel_chrome(ui, &pp, "sys", sr, full, ty);
            }
            if let Some((pp, tl)) = self.panel_at(&p, "tel", tl0, full, 2) {
                draw_telemetry(&pp, tl, ty, &d);
                self.panel_chrome(ui, &pp, "tel", tl, full, ty);
            }
            y += h1 + gap;
            // hang 2 (cung luoi 2 cot voi hang 1): trai = mang xa hoi, phai = hang nut gon TASK/HISTORY/CAM/SENTRY
            // (anh 15/12: bo 2 bang LENH GAN DAY / VIEC DANG MO, bam nut moi bat ra; phan duoi de danh cho view khac)
            let h2 = mail_h(ty).max(quick_h(ty));
            let mr0 = Rect::from_min_size(Pos2::new(l, y), Vec2::new(pw, h2));
            if let Some((pm, mr)) = self.panel_at(&p, "mail", mr0, full, 4) {
                let mh = panel_hit(ui, mr, "mail");
                if let Some(i) = draw_social(&pm, ui, mr, ty, &d) {
                    if i == 1 && d.busy.is_some() {
                        // che do ban: hoi xac nhan roi tat ngay
                        self.confirm = Some((BUSY_OFF.into(), "CHẾ ĐỘ BẬN".into()));
                    } else if i == 1 && d.fb.0 == Some(true) && (d.msg == 0 || d.msg == 2) {
                        // Messenger: hoi anh co dong bo khong / mo trang Messenger de anh nhap PIN
                        *WEB_OPEN.lock().unwrap_or_else(|e| e.into_inner()) = Some(if d.msg == 0 { "fb-ask" } else { "fb-sync" }.into());
                        self.open = Some(HudPanel::Mail);
                        self.origin_next = Some(mr);
                    } else if i == 1 && d.fb.0 == Some(true) {
                        // Facebook: mo Messenger ngay trong HUD (goi thoai / video duoc) — anh 16/12
                        *WEB_OPEN.lock().unwrap_or_else(|e| e.into_inner()) = Some("fb-msg".into());
                        self.open = Some(HudPanel::Mail);
                        self.origin_next = Some(mr);
                    } else {
                        let a = match i {
                            1 => "fb-login",
                            _ if d.mail.authed == Some(false) => "gmail-login",
                            _ => "gmail",
                        };
                        *WEB_OPEN.lock().unwrap_or_else(|e| e.into_inner()) = Some(a.into());
                        self.open = Some(HudPanel::Mail);
                        self.origin_next = Some(mr);
                    }
                }
                panel_glow(&pm, mr, &mh, false, &mut toggle, HudPanel::Mail);
                self.panel_chrome(ui, &pm, "mail", mr, full, ty);
            }
            let qr0 = Rect::from_min_size(Pos2::new(l + pw + gap, y), Vec2::new(pw, h2));
            if let Some((pq, qr)) = self.panel_at(&p, "quick", qr0, full, 5) {
                if let Some(q) = draw_quick(&pq, ui, qr, ty, &d, self.open) {
                    quick = Some(q);
                }
                self.panel_chrome(ui, &pq, "quick", qr, full, ty);
            }
            // T137V3 man doc: nua duoi (truoc trong). Du cho: TRANG THAI MAY | O DIA roi NHAN XU LY;
            // it cho hon: O DIA | NHAN XU LY 1 hang, cao het phan con lai
            let y3 = y + h2 + gap;
            let room = bottom - y3;
            let (mh, sh, ch0) = (super::sysmon::machine_h(ty), super::sysmon::storage_h(ty), super::sysmon::cores_h(ty));
            if room >= mh.max(sh) + gap + ch0 * 0.6 {
                let top_h = mh.max(sh);
                let (a1, a2) = (Rect::from_min_size(Pos2::new(l, y3), Vec2::new(pw, top_h)), Rect::from_min_size(Pos2::new(l + pw + gap, y3), Vec2::new(pw, top_h)));
                self.sysmon_panel(ui, &p, "machine", a1, full, ty, &d);
                self.sysmon_panel(ui, &p, "storage", a2, full, ty, &d);
                let y4 = y3 + top_h + gap;
                let a3 = Rect::from_min_size(Pos2::new(l, y4), Vec2::new(cw, (bottom - y4).min(ch0 * 1.6)));
                self.sysmon_panel(ui, &p, "cores", a3, full, ty, &d);
            } else if room >= sh.max(ch0) * 0.85 {
                // T137V5: khong ve cot thap hon 85% chieu cao chuan (det thi khong doc duoc muc)
                let hh = room.min(sh.max(ch0) * 1.3);
                let (a1, a2) = (Rect::from_min_size(Pos2::new(l, y3), Vec2::new(pw, hh)), Rect::from_min_size(Pos2::new(l + pw + gap, y3), Vec2::new(pw, hh)));
                self.sysmon_panel(ui, &p, "storage", a1, full, ty, &d);
                self.sysmon_panel(ui, &p, "cores", a2, full, ty, &d);
            }
            }
            "BẤM GIỮA MẮT ĐỂ NÓI · ENTER ĐỂ RA LỆNH · ESC ĐỂ ẨN XUỐNG KHAY".to_string()
        } else {
            let colw = w * 0.22;
            // cot trai: he thong / trang / telemetry
            let s_h = sys_h(ty);
            let t_h = tel_h(ty);
            // luoi chung: 1 duong mep tren (row_top), 1 duong mep duoi (bottom), khoang cach deu = gap
            let (row_top, mid_top) = draw_header_eye(&p, full, l, rgt, colw, top, ty, &d);
            self.rain_extra.push(Rect::from_min_max(Pos2::new(l + colw, full.top()), Pos2::new(rgt - colw, mid_top)));
            let row_top = row_top + gap;
            // lich ban to luc an HUD: mo ra ngay duoi khoi ngay thang (cot trai), rong hon cot mot chut, van ngoai vong
            if let Some((cr, big, hk)) = self.cal_big(&p, Rect::from_min_max(Pos2::new(l, row_top), Pos2::new(l + colw * 1.1, bottom)), ty, false) {
                // o LUONG SU KIEN ben phai, doi xung lich (cung mep tren, cung rong, cung cao)
                let fr = Rect::from_min_max(Pos2::new(rgt - cr.width(), cr.top()), Pos2::new(rgt, cr.bottom()));
                self.draw_feed(&p, fr, big, hk);
                // T137: duoi lich = TRANG THAI MAY + NHAN XU LY; duoi luong su kien = O DIA (cung nhip hien voi lich)
                let mut q = p.clone();
                q.multiply_opacity(hk);
                let y0 = cr.bottom() + gap;
                // luc an HUD thanh nut duoi cung an: bang may duoc dung toi day thanh nut
                let bottom = if v_rows > 0 { bottom } else { dock_y + dock_h - ty.b * 2.2 };
                let mh = super::sysmon::machine_h(ty);
                if bottom - y0 >= mh {
                    let mr = Rect::from_min_size(Pos2::new(l, y0), Vec2::new(cr.width(), mh));
                    super::sysmon::draw_machine(&q, mr, ty, &d);
                    let ch = (bottom - mr.bottom() - gap).min(super::sysmon::cores_h(ty) * 1.1);
                    if ch >= super::sysmon::cores_h(ty) * 0.8 {
                        let crr = Rect::from_min_size(Pos2::new(l, mr.bottom() + gap), Vec2::new(cr.width(), ch));
                        super::sysmon::draw_cores(&q, crr, ty, &d);
                    }
                    let sh = (bottom - y0).min(super::sysmon::storage_h(ty) * 1.2);
                    if sh >= super::sysmon::storage_h(ty) * 0.8 {
                        let sr = Rect::from_min_size(Pos2::new(rgt - cr.width(), y0), Vec2::new(cr.width(), sh));
                        super::sysmon::draw_storage(&q, sr, ty, &d);
                    }
                }
            }
            let sr0 = Rect::from_min_size(Pos2::new(l, row_top), Vec2::new(colw, s_h));
            if let Some((pp, sr)) = self.panel_at(&p, "sys", sr0, full, 0) {
                let sen = draw_system(&pp, sr, ty, &d);
                if panel_hit(ui, sen, "sentry").clicked() {
                    self.confirm = Some((SENTRY_TOGGLE.into(), "CANH PHÒNG".into()));
                }
                self.panel_chrome(ui, &pp, "sys", sr, full, ty);
            }
            let tel0 = Rect::from_min_max(Pos2::new(l, bottom - t_h), Pos2::new(l + colw, bottom));
            if let Some((pp, tel)) = self.panel_at(&p, "tel", tel0, full, 2) {
                draw_telemetry(&pp, tel, ty, &d);
                self.panel_chrome(ui, &pp, "tel", tel, full, ty);
            }
            let pg0 = Rect::from_min_max(Pos2::new(l, row_top + s_h + gap), Pos2::new(l + colw, tel0.top() - gap));
            if pg0.height() > ty.panel_h(ty.row()) {
                let (pp, pg) = self.panel_at(&p, "pages", pg0, full, 1).unwrap_or_else(|| (p.clone(), pg0));
                let page_warn = std::mem::take(&mut self.page_warn);
                if let Some((i, rc)) = draw_pages(&pp, ui, pg, ty, pages, &page_warn, sel) {
                    clicked = Some(i);
                    self.origin_next = Some(rc);
                }
                self.page_warn = page_warn;
                self.panel_chrome(ui, &pp, "pages", pg, full, ty);
            }
            // cot phai: mang xa hoi / hang nut gon TASK · HISTORY · CAM · SENTRY (anh 15/12:
            // bo 2 bang LENH GAN DAY / VIEC DANG MO; phan con lai de danh cho view khac)
            let rx = rgt - colw;
            let y = row_top;
            let mr0 = Rect::from_min_size(Pos2::new(rx, y), Vec2::new(colw, mail_h(ty)));
            if let Some((pm, mr)) = self.panel_at(&p, "mail", mr0, full, 4) {
                let mh = panel_hit(ui, mr, "mail");
                if let Some(i) = draw_social(&pm, ui, mr, ty, &d) {
                    if i == 1 && d.busy.is_some() {
                        // che do ban: hoi xac nhan roi tat ngay
                        self.confirm = Some((BUSY_OFF.into(), "CHẾ ĐỘ BẬN".into()));
                    } else if i == 1 && d.fb.0 == Some(true) && (d.msg == 0 || d.msg == 2) {
                        // Messenger: hoi anh co dong bo khong / mo trang Messenger de anh nhap PIN
                        *WEB_OPEN.lock().unwrap_or_else(|e| e.into_inner()) = Some(if d.msg == 0 { "fb-ask" } else { "fb-sync" }.into());
                        self.open = Some(HudPanel::Mail);
                        self.origin_next = Some(mr);
                    } else if i == 1 && d.fb.0 == Some(true) {
                        // Facebook: mo Messenger ngay trong HUD (goi thoai / video duoc) — anh 16/12
                        *WEB_OPEN.lock().unwrap_or_else(|e| e.into_inner()) = Some("fb-msg".into());
                        self.open = Some(HudPanel::Mail);
                        self.origin_next = Some(mr);
                    } else {
                        let a = match i {
                            1 => "fb-login",
                            _ if d.mail.authed == Some(false) => "gmail-login",
                            _ => "gmail",
                        };
                        *WEB_OPEN.lock().unwrap_or_else(|e| e.into_inner()) = Some(a.into());
                        self.open = Some(HudPanel::Mail);
                        self.origin_next = Some(mr);
                    }
                }
                panel_glow(&pm, mr, &mh, self.open == Some(HudPanel::Mail), &mut toggle, HudPanel::Mail);
                self.panel_chrome(ui, &pm, "mail", mr, full, ty);
            }
            let y = y + mail_h(ty) + gap;
            let qr0 = Rect::from_min_size(Pos2::new(rx, y), Vec2::new(colw, quick_h(ty)));
            if let Some((pq, qr)) = self.panel_at(&p, "quick", qr0, full, 5) {
                if let Some(q) = draw_quick(&pq, ui, qr, ty, &d, self.open) {
                    quick = Some(q);
                }
                self.panel_chrome(ui, &pq, "quick", qr, full, ty);
            }
            // T137V2: nua duoi cot phai (truoc trong) = O DIA + NHAN XU LY kieu buong lai
            let y2 = qr0.bottom() + gap;
            let sh = super::sysmon::storage_h(ty);
            if bottom - y2 >= sh {
                let sr = Rect::from_min_size(Pos2::new(rx, y2), Vec2::new(colw, sh));
                self.sysmon_panel(ui, &p, "storage", sr, full, ty, &d);
                let y3 = sr.bottom() + gap;
                if bottom - y3 >= super::sysmon::cores_h(ty) * 0.6 {
                    let cr = Rect::from_min_max(Pos2::new(rx, y3), Pos2::new(rx + colw, bottom));
                    self.sysmon_panel(ui, &p, "cores", cr, full, ty, &d);
                }
            }
            // giua: ten + vong
            let ml = l + colw + gap;
            let mr = rx - gap;
            // T137V2: trang mo bat dau duoi o dong ho + dong ten (truoc: de len o dong ho)
            let area = Rect::from_min_max(Pos2::new(ml, mid_top + gap * 0.5), Pos2::new(mr, bottom_mid));
            v_span = Some((ml, mr));
            if opened {
                // khu lam viec o giua (thay vong tron), 2 cot ben van chay
                work_r = Some(area);
            }
            {
                // T137: mat giua (thuoc ngam 1.32r) + dong trang thai ngay duoi
                // T137V2 ne bang: mo trang -> mat nho lai, lui sang trai hang thanh nut (van liec theo chuot)
                let st_h = ty.b * 2.6;
                let ea = Rect::from_min_max(Pos2::new(ml, mid_top + ty.b * 0.8), Pos2::new(mr, bottom - st_h));
                let r0 = (ea.height() / 2.0 / 1.32).min(ea.width() / 2.0 / 1.8).max(ty.b * 4.0);
                let forced = crate::gui::preview().then(|| std::env::var("DCB_PREVIEW_DODGE").ok().and_then(|v| v.parse::<f32>().ok())).flatten();
                let dk = forced.unwrap_or_else(|| ui.ctx().animate_bool_with_time(ui.scope_id().with("hud-eye-dodge"), opened, 0.55));
                let dk = dk * dk * (3.0 - 2.0 * dk);
                let small_r = (dock_h * 0.5) / eye_k() / 1.02;
                // T137V5: thanh 9 nut rong hon -> mat nho dat ben trai thanh, chua cho vach am micro (truoc: de len nut RA LENH)
                let small_c = Pos2::new(dock_r.left() - ty.b * 4.9 - small_r * eye_k(), dock_y + dock_h * 0.5);
                if dk > 0.5 {
                    small_eye = Some((small_c.x, small_r * eye_k()));
                    super::inkcheck::ink("mat nho thanh nut", super::inkcheck::Ink::Ring(small_c, 0.0, small_r * eye_k() * 1.05));
                }
                let cen = ea.center().lerp(small_c, dk);
                let r = r0 + (small_r - r0) * dk;
                let look = self.eye_step(ui, cen, full);
                let ok3d = super::eye3d::gl_error().is_none();
                let (fc, fr, fa) = self.fly(ui, full, cen, r * eye_k());
                let mut pd = p.clone();
                pd.multiply_opacity(fa * (1.0 - dk));
                if dk < 0.999 {
                    draw_eye(&pd, cen, r, ty, t, &d, look, crate::voice::state().mic_on, !ok3d);
                }
                if ok3d {
                    self.eye3d(ui, &p, fc, fr, full, look, &d);
                } else if dk >= 0.999 {
                    draw_eye(&p, cen, r, ty, t, &d, look, crate::voice::state().mic_on, true);
                }
                if dk < 0.5 {
                    // bo kiem: vong mat ve truoc phu de (phu de co nen duc che len)
                    ink_dial(cen, r);
                    // phu de giong noi 2 ben mat (tranh lich to luc an HUD: rong hon cot 10%)
                    self.draw_subs(ui, &p, cen, r * eye_k() * 1.15, ml.max(l + colw * 1.1 + gap), mr.min(rgt - colw * 1.1 - gap), ty);
                    let mut sp = p.clone();
                    sp.multiply_opacity(self.close_fade(now) * (1.0 - dk * 2.0));
                    draw_eye_status(&sp, Pos2::new(cen.x, cen.y + r * 1.32 + ty.b * 0.2), ty, &d, ea.width());
                }
                self.ring_c = Some(cen);
                self.ring_r = Some(r);
            }
            "BẤM GIỮA MẮT ĐỂ NÓI · ENTER ĐỂ RA LỆNH · ESC ĐỂ ẨN XUỐNG KHAY".to_string()
        };
        // hang nut gon: TASK / HISTORY bat ra trong HUD; CAM / SENTRY ⚙ la cua so rieng; SENTRY ON/OFF hoi xac nhan
        if let Some((q, rc)) = quick {
            match q {
                Quick::Task => toggle = Some((HudPanel::Tasks, rc)),
                Quick::History => toggle = Some((HudPanel::Cmds, rc)),
                Quick::Sentry => self.confirm = Some((SENTRY_TOGGLE.into(), "CANH PHÒNG".into())),
                Quick::Primary => self.confirm = Some((PRIMARY_TOGGLE.into(), "PRIMARY".into())),
                Quick::Silence => {
                    crate::sentry_voice::silence("nút SENTRY trên HUD");
                }
                Quick::SentrySet => {
                    let kind = "sentry";
                    let r = if crate::gui::views::is_open(kind) { crate::gui::views::close(kind) } else { crate::gui::views::launch(kind, false) };
                    if let Err(e) = r {
                        self.send_err = Some(e.to_string());
                    }
                }
            }
        }
        // NUT NOI o tam vong tron (anh 15/12: "chuyen phan mic ve chinh giua"):
        // bam = bat/tat nghe (che do giu-de-noi: giu chuot). Thay nut MIC nho o duoi.
        let mut center_down = false;
        if let (Some(cen), Some(rr)) = (self.ring_c, self.ring_r) {
            let hr = rr * 0.42;
            // mat nho o thanh nut (dang mo trang): khong ve nhan / hang DUNG NOI duoi mat (se tran ra ngoai man);
            // nut MIC o thanh nut da bao trang thai
            let big = rr > ty.b * 6.0;
            let mrect = Rect::from_center_size(cen, Vec2::splat(hr * 2.0));
            let mhit = ui.interact(mrect, ui.scope_id().with("hud-mic-center"), Sense::click_and_drag());
            let inside = mhit.hover_pos().is_some_and(|q| q.distance(cen) <= hr);
            // nhan giu o giua mat + nut MIC o thanh duoi gop lai 1 trang thai (xu ly o thanh duoi)
            center_down = mhit.is_pointer_button_down_on() && mhit.interact_pointer_pos().is_some_and(|q| q.distance(cen) <= hr);
            let vs = crate::voice::state();
            let red = Color32::from_rgb(255, 72, 72);
            if vs.mic_on || vs.connecting || vs.reconnecting {
                // dang nghe: vong do nhip theo muc am + chu ro rang
                let pulse = 0.55 + 0.45 * (t * 4.0).sin().abs();
                let lv = (vs.level * 3.0).clamp(0.0, 1.0);
                p.circle_stroke(cen, hr * (1.0 + 0.08 * lv), Stroke::new(2.0 + 3.0 * lv, red.gamma_multiply(pulse)));
                p.circle_stroke(cen, hr * 1.12, Stroke::new(1.0, red.gamma_multiply(0.5)));
                super::inkcheck::ink("vach am quanh mat", super::inkcheck::Ink::Ring(cen, hr * 0.98, hr * 1.42));
                for k in 0..48 {
                    let a = k as f32 / 48.0 * std::f32::consts::TAU + t * 0.6;
                    let ph = ((t * 9.0 + k as f32 * 0.9).sin() * 0.5 + 0.5) * lv;
                    let (r0, r1) = (hr * 1.16, hr * (1.18 + 0.22 * ph));
                    let dv = Vec2::new(a.cos(), a.sin());
                    p.line_segment([cen + dv * r0, cen + dv * r1], Stroke::new(2.0, red.gamma_multiply(0.85)));
                }
                let tt = if vs.reconnecting || vs.connecting { "ĐANG NỐI MIC…" } else if vs.speaking { "ĐANG NÓI · BẤM ĐỂ TẮT" } else { "ĐANG NGHE · BẤM ĐỂ TẮT" };
                if big {
                    plate_label(&p, cen + Vec2::new(0.0, hr * 1.42 + ty.b * 0.4), tt, ty, red, rr * 2.0);
                }
                ui.ctx().request_repaint_after(Duration::from_millis(40));
            } else if inside && big {
                p.circle_stroke(cen, hr, Stroke::new(1.5, white(200)));
                plate_label(&p, cen + Vec2::new(0.0, hr * 1.42 + ty.b * 0.4), "🎤 BẤM ĐỂ NÓI", ty, white(230), rr * 2.0);
            }
            if inside {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            // nut DUNG NOI: chi hien khi bot dang noi (giu them 1,5 giay giua cac doan tieng); DCB_PREVIEW_SPEAKING = xem thu (dev)
            if vs.speaking || std::env::var_os("DCB_PREVIEW_SPEAKING").is_some() {
                self.spoke_at = ui.input(|i| i.time);
            }
            let tnow = ui.input(|i| i.time);
            let talking = tnow - self.spoke_at < 1.5;
            // hang giua: [-] DUNG NOI / GIONG x% [+] — hien khi phien giong dang mo hoac bot dang noi
            if big && (talking || vs.connected || vs.mic_on) {
                ring_row = talking;
                let rowc = cen + Vec2::new(0.0, hr * 1.42 + ty.b * 2.6);
                let mid_w = ty.b * 9.0;
                let vol = crate::voice::volume();
                if talking {
                    let sr = Rect::from_center_size(rowc, Vec2::new(mid_w, ty.b * 2.2));
                    if stop_pill(ui, &p, sr, t, &ty) {
                        crate::voice::hush("nút giữa HUD");
                        self.spoke_at = f64::MIN;
                    }
                    if tnow - self.vol_at < 2.0 {
                        plate_label(&p, rowc - Vec2::new(0.0, ty.b * 2.0), &format!("GIỌNG {vol}%"), ty, c(240), mid_w * 2.0);
                    }
                } else {
                    plate_label(&p, rowc, &format!("GIỌNG {vol}%"), ty, c(230), mid_w);
                }
                let rad = ty.b * 1.05;
                let dx = mid_w / 2.0 + ty.b * 0.5 + rad;
                if vol_btn(ui, &p, rowc - Vec2::new(dx, 0.0), rad, false) {
                    crate::voice::set_volume(vol.saturating_sub(10));
                    self.vol_at = tnow;
                }
                if vol_btn(ui, &p, rowc + Vec2::new(dx, 0.0), rad, true) {
                    crate::voice::set_volume(vol + 10);
                    self.vol_at = tnow;
                }
                if talking {
                    ui.ctx().request_repaint_after(Duration::from_millis(40));
                }
            }
        }
        let mut hint = hint;
        if let Some((id, done)) = task_act {
            if !done {
                self.mark_task(&id, false);
            } else if self.confirm.is_none() {
                // bam ✓ -> hoi xac nhan truoc (anh chon 14/12/2026)
                let label = d.task_ids.iter().position(|x| *x == id).and_then(|i| d.tasks.get(i)).map(|t| t.0.clone()).unwrap_or_else(|| id.clone());
                self.confirm = Some((id, label));
            }
        }
        let mut hint_c = c(150);
        // khu lam viec: khung + nut; noi dung do App ve vao `work`
        let mut work = None;
        let mut fade = 1.0f32;
        if let (Some(panel), Some(wr)) = (self.open, work_r) {
            let title = match panel {
                HudPanel::Page(i) => pages.get(i).map(|n| n.to_uppercase()).unwrap_or_default(),
                HudPanel::Tasks => "VIỆC ĐANG MỞ".into(),
                HudPanel::Cmds => "LỆNH GẦN ĐÂY".into(),
                HudPanel::Mail if WEB_FB_VIEW.load(std::sync::atomic::Ordering::Relaxed) => "MESSENGER".into(),
                HudPanel::Mail => "GMAIL".into(),
                HudPanel::Console => format!("RA LỆNH CHO {}", d.bot.to_uppercase()),
                HudPanel::Controls => "ĐIỀU KHIỂN".into(),
            };
            self.last_work = Some(wr);
            const GROW: f64 = 0.16;
            let k = ((now - self.anim_t0) / GROW) as f32;
            if k < 1.0 {
                // khung bung tu o vua bam ra vung lam viec; chua ve noi dung
                let from = self.anim_from.unwrap_or_else(|| Rect::from_center_size(wr.center(), wr.size() * 0.08));
                fx_frame(&p, lerp_rect(from, wr, ease(k)), 0.5 + 0.5 * ease(k), t, ty);
            } else {
                // hieu ung ngau nhien rieng cho moi lan mo trang (anh 14/12)
                let kind = if std::env::var("DCB_PREVIEW_HUD_ONLY").is_ok() { std::env::var("DCB_PREVIEW_FX").ok().and_then(|v| v.parse().ok()).unwrap_or(self.fx_kind[9]) } else { self.fx_kind[9] };
                let dk = ((now - self.anim_t0 - GROW) / RV_DUR as f64) as f32;
                let shown = if dk < 1.0 && kind == FX_DECODE { decode(&title, dk, t) } else { title.clone() };
                let (body, close) = draw_work(&p, ui, wr, &shown, ty);
                if dk < 1.0 {
                    fx_overlay(&fx_layer(ui.ctx()), wr.expand(2.0), dk, kind, self.fx_seed.wrapping_add(9));
                }
                fade = fx_alpha(kind, dk);
                if close {
                    self.open = None;
                } else {
                    work = Some((panel, body));
                }
                // Viec / Lenh mo rong: roi chuot khoi khung ~0.7 giay thi tu thu gon
                // (khung Gmail/Facebook khong tu thu gon: khung web giu chuot nen HUD tuong chuot da roi khung)
                if matches!(panel, HudPanel::Tasks | HudPanel::Cmds) {
                    let near = |r: Rect, q: Pos2| r.expand(ty.b * 0.6).contains(q);
                    let inside = ui.input(|i| i.pointer.hover_pos()).is_some_and(|q| near(wr, q) || self.anim_from.is_some_and(|o| near(o, q)));
                    match (inside, self.leave_at) {
                        (true, _) => self.leave_at = None,
                        (false, None) => self.leave_at = Some(now),
                        (false, Some(t0)) if now - t0 > 0.7 => {
                            self.open = None;
                            work = None;
                        }
                        _ => {}
                    }
                }
            }
            hint = match panel {
                HudPanel::Console => "GÕ LỆNH RỒI ENTER ĐỂ GỬI · SHIFT+ENTER XUỐNG DÒNG · ESC ĐỂ THU GỌN".into(),
                HudPanel::Controls => "XEM THỬ CHỈ LÀ HIỆU ỨNG · KÉO TIÊU ĐỀ BẢNG ĐỂ DỜI CHỖ · ✕ GÓC BẢNG ĐỂ ẨN · ESC ĐỂ ĐÓNG".into(),
                HudPanel::Page(_) => format!("ĐANG MỞ «{title}» TRONG HUD · BẤM Ô KHÁC ĐỂ CHUYỂN · ESC HOẶC ✕ ĐÓNG ĐỂ VỀ BẢNG TỔNG QUAN"),
                HudPanel::Mail if WEB_FB_VIEW.load(std::sync::atomic::Ordering::Relaxed) => "MESSENGER · ANH TỰ BẤM GỌI / NHẬN · BOT KHÔNG TỰ GỌI, KHÔNG TỰ NHẬN · ✕ ĐÓNG ĐỂ VỀ BẢNG TỔNG QUAN".into(),
                HudPanel::Mail => "HỘP THƯ GMAIL · CHỌN THƯ ĐỂ ĐỌC · BẤM ✕ ĐÓNG ĐỂ VỀ BẢNG TỔNG QUAN".into(),
                _ => "ĐANG XEM ĐẦY ĐỦ · RỜI CHUỘT KHỎI KHUNG ĐỂ TỰ THU GỌN · ESC HOẶC ✕ ĐÓNG".into(),
            };
            hint_c = white(220);
        }
        if let Some(i) = clicked {
            // bam o dang mo -> dong; o khac -> chuyen trang
            self.open = if sel == Some(i) { None } else { Some(HudPanel::Page(i)) };
        }
        if let Some((pn, rc)) = toggle {
            self.open = if self.open == Some(pn) { None } else { Some(pn) };
            self.origin_next = Some(rc);
        }
        // T137: thanh nut duoi (cung tu an, khung thu 7): RA LENH · MIC · AM · AN XUONG KHAY (dung cac nut HUD da co)
        let p0 = p.clone();
        let vs = crate::voice::state();
        let red = Color32::from_rgb(255, 72, 72);
        self.rain_extra.push(Rect::from_min_max(Pos2::new(dock_r.left() - ty.b * 2.0, dock_r.top() - ty.b * 2.6), Pos2::new(dock_r.right() + ty.b * 2.0, full.bottom())));
        let p = self.rp(&p0, dock_r.expand(ty.b * 2.0), 7);
        dock_frame(&p, dock_r, ty);
        let bx = |i: usize| Pos2::new(dock_r.left() + dock_rad * 0.8 + step * (i as f32 + 0.5), dock_r.top() + ty.b * 0.5 + dock_rad);
        // nut ra lenh - anh dan 14/12/2026: go lenh ngay tren HUD
        let con_on = self.open == Some(HudPanel::Console);
        // T137V2: thanh nut sang lan luot tu trai sang phai khi hien
        let k7 = self.rv_k(7);
        let pb = |i: usize| {
            let mut q = p.clone();
            q.multiply_opacity((k7 * 1.6 - i as f32 * 0.6 / N_DOCK as f32).clamp(0.0, 1.0));
            q
        };
        let h_cmd = dock_btn(&pb(0), ui, bx(0), dock_rad, 0, false, if con_on { "THU GỌN" } else { "RA LỆNH" }, con_on, None, ty, "console", false);
        let cmd_r = h_cmd.rect;
        let enter = self.zoom.is_none()
            && !matches!(self.open, Some(HudPanel::Page(_)) | Some(HudPanel::Console))
            && self.confirm.is_none()
            && ui.memory(|m| m.focused().is_none())
            && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if h_cmd.clicked() || enter {
            self.open = if self.open == Some(HudPanel::Console) { None } else { Some(HudPanel::Console) };
            self.origin_next = Some(cmd_r);
            self.focus_input = true;
            self.at = None;
            if self.open.is_none() {
                work = None;
            }
        }
        // nut MIC: noi chuyen bang giong Gemini (t051). Toggle: bam bat/tat; push-to-talk: giu chuot (gop voi giua mat)
        let mic_hot = (vs.mic_on || vs.connecting || vs.reconnecting).then_some(red);
        let vt = if vs.reconnecting { "ĐANG NỐI LẠI" } else if vs.connecting { "ĐANG NỐI MIC" } else if vs.mic_on && vs.speaking { "ĐANG NÓI" } else if vs.mic_on { "ĐANG NGHE" } else if vs.connected { "MIC ĐÃ TẮT" } else { "MIC TẮT" };
        // chua chon bo may giong noi trong Cai dat: nut MIC khoa (bam khong lam gi ma khong noi gi = loi)
        let mic_lock = !d.voice;
        // T141: nhan ngan (ban cu "MIC KHOA · CHUA BAT GIONG" de chu nut ben canh khi may chua co khoa giong)
        let vt = if mic_lock { "MIC KHOÁ" } else { vt };
        let h_mic = dock_btn_ex(&pb(1), ui, bx(1), dock_rad, 1, false, vt, false, if mic_lock { None } else { mic_hot }, ty, "mic", true, mic_lock);
        let down = center_down || h_mic.is_pointer_button_down_on();
        if down != self.mic_down {
            self.mic_down = down;
            crate::voice::hud_press(down);
        }
        if vs.mic_on {
            // vong do nhip theo muc am micro
            let pulse = 0.55 + 0.45 * (t * 5.0).sin().abs();
            let lv = (vs.level * 3.0).clamp(0.0, 1.0);
            // T137V5: vong dung TREN nhan duoi nut (truoc day cat ngang chu "DANG NGHE")
            let cut = bx(1).y + dock_rad + ty.b * 0.75 - ty.small() * 0.9 * 0.62 - 3.0;
            super::eye::arc_above(&p, bx(1), dock_rad * (1.3 + 0.2 * lv), cut, Stroke::new(1.6, red.gamma_multiply(pulse)), "vong do nut mic");
        }
        // T137V5: bat / tat nhom bang (nut sang = nhom dang hien), SHARINGAN giu tay, bang DIEU KHIEN
        for (k, (g, name, icon)) in super::controls::GROUPS.iter().enumerate() {
            let on = self.ctl.group_on(g);
            if dock_btn(&pb(2 + k), ui, bx(2 + k), dock_rad, *icon, false, name, on, None, ty, g, false).clicked() {
                self.ctl.toggle_group(g);
                super::sound::cue(if on { "dismiss" } else { "panel" }, self.sound_on);
            }
        }
        let deep_on = self.deep_hold || self.oc.deep;
        if dock_btn(&pb(5), ui, bx(5), dock_rad, 7, false, "FOCUS MODE", deep_on, None, ty, "deep", false).clicked() {
            self.deep_hold = !self.deep_hold;
        }
        let ctl_on = self.open == Some(HudPanel::Controls);
        let h_ctl = dock_btn(&pb(6), ui, bx(6), dock_rad, 8, false, "ĐIỀU KHIỂN", ctl_on, None, ty, "controls", false);
        if h_ctl.clicked() {
            self.open = if ctl_on { None } else { Some(HudPanel::Controls) };
            self.origin_next = Some(h_ctl.rect);
        }
        let h_snd = dock_btn(&pb(7), ui, bx(7), dock_rad, 2, !self.sound_on, if self.sound_on { "ÂM: BẬT" } else { "ÂM: TẮT" }, false, None, ty, "sound", false);
        if h_snd.clicked() {
            self.set_sound(!self.sound_on);
        }
        // nut thoat HUD ro rang
        if dock_btn(&pb(8), ui, bx(8), dock_rad, 3, false, hide_lab, false, None, ty, "exit", false).clicked() {
            action = HudAction::Exit;
        }
        // ben phai thanh: DUNG NOI (khi bot dang noi) + am luong giong (khi vong giua khong hien, dang mo trang)
        let small_mic = self.ring_r.is_none();
        let cy = dock_r.center().y;
        let mut lx = dock_r.right() + ty.b * 2.0;
        if vs.speaking {
            self.spoke_at = ui.input(|i| i.time);
        }
        let talking = ui.input(|i| i.time) - self.spoke_at < 1.5;
        // T137V5: da co nut DUNG NOI duoi vong mat thi khong ve them o day; man doc: nut thay cho dong huong dan
        if talking && !ring_row {
            let sw2 = tb.b * 8.0;
            let sr = if portrait {
                Rect::from_center_size(Pos2::new(full.center().x, hint_y), Vec2::new(sw2, tb.b * 1.7))
            } else {
                Rect::from_min_size(Pos2::new(lx, cy - tb.b * 0.85), Vec2::new(sw2, tb.b * 1.7))
            };
            if stop_pill(ui, &p, sr, t, &tb) {
                crate::voice::hush("nút trên HUD");
                self.spoke_at = f64::MIN;
            }
            if portrait {
                hint_off = true;
            } else {
                lx += sw2 + ty.b * 0.6;
            }
        }
        if small_mic && (vs.connected || vs.mic_on || talking) {
            let vol = crate::voice::volume();
            let rad = tb.b * 0.8;
            let x0 = lx + rad;
            if vol_btn(ui, &p, Pos2::new(x0, cy), rad, false) {
                crate::voice::set_volume(vol.saturating_sub(10));
            }
            let lab = format!("{vol}%");
            let lwid = text_w(&p, &lab, tb.small(), tb.gap()) + tb.b * 0.6;
            put(&p, Pos2::new(x0 + rad + lwid / 2.0, cy), Align2::CENTER_CENTER, &lab, tb.small(), c(220), tb.gap(), lwid);
            if vol_btn(ui, &p, Pos2::new(x0 + rad * 2.0 + lwid, cy), rad, true) {
                crate::voice::set_volume(vol + 10);
            }
        }
        if vs.mic_on {
            // song am: 7 vach ben trai thanh theo muc am micro
            let bx0 = dock_r.left() - ty.b * 4.4;
            for k in 0..7 {
                let ph = ((t * 9.0 + k as f32 * 1.3).sin() * 0.5 + 0.5) * 0.5 + 0.5;
                let hh = (vs.level * 3.0).clamp(0.08, 1.0) * ph * tb.b * 1.8;
                p.rect_filled(Rect::from_center_size(Pos2::new(bx0 + k as f32 * tb.b * 0.36, cy), Vec2::new(tb.b * 0.16, hh.max(2.0))), 1.0, red);
                super::inkcheck::ink("vach am thanh nut", super::inkcheck::Ink::Box(Rect::from_center_size(Pos2::new(bx0 + k as f32 * tb.b * 0.36, cy), Vec2::new(tb.b * 0.16, tb.b * 1.8))));
            }
        }
        if vs.mic_on || vs.speaking || vs.connecting {
            ui.ctx().request_repaint_after(Duration::from_millis(40));
        }
        // chu noi chuyen (transcription) + thong bao, hien khi dang noi hoac trong 20 giay sau
        if v_rows > 0 {
            let vs = &vs0;
            let n = vs.lines.len().min(3);
            let rows = v_rows;
            // man ngang: dung rong vung trang giua; man doc: rong ca cot (chu khong bi thu nho)
            let (bx0, bw2) = v_span.map(|(a, b)| (a, b - a)).unwrap_or((l, rgt - l));
            let lh = v_lh;
            // lop tren cung: khong bi trang dang mo ve de len
            let p = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("hud-voice-box")));
            let box_r = Rect::from_min_size(Pos2::new(bx0, hint_y - tb.b * 1.4 - lh * rows as f32 - ty.b * 0.9), Vec2::new(bw2, lh * rows as f32 + ty.b * 0.6));
            p.rect_filled(box_r, 4.0, dk(0.07, 255));
            p.rect_stroke(box_r, 4.0, Stroke::new(1.0, if vs.mic_on { red } else { c(120) }), egui::StrokeKind::Inside);
            let mut y = box_r.top() + ty.b * 0.3 + lh / 2.0;
            let maxw = bw2 - ty.b * 1.2;
            for (me, text) in vs.lines.iter().skip(vs.lines.len() - n) {
                let who = if *me { "ANH" } else { d.bot.as_str() };
                // dong dai: giu phan cuoi (moi nhat)
                let tail: String = { let cs: Vec<char> = text.chars().collect(); let k = cs.len().saturating_sub(140); cs[k..].iter().collect() };
                let line = format!("{}: {}", who.to_uppercase(), tail.trim());
                put_shrink(&p, Pos2::new(box_r.left() + ty.b * 0.6, y), Align2::LEFT_CENTER, &line, ty.b * 0.95, if *me { white(235) } else { c(235) }, 0.0, maxw);
                y += lh;
            }
            if !vs.note.is_empty() {
                put_shrink(&p, Pos2::new(box_r.left() + ty.b * 0.6, y), Align2::LEFT_CENTER, &vs.note, ty.b * 0.9, Color32::from_rgb(255, 176, 64), 0.0, maxw);
            }
        }
        let mut hint_w = (rgt - l) * 0.56;
        if let (Some(rc), Some(rr)) = (self.ring_c, self.ring_r) {
            let reach = rr * 0.42 * 1.45 + ty.b;
            if rr <= ty.b * 6.0 && (rc.y - hint_y).abs() < reach + ty.b {
                hint_w = hint_w.min(2.0 * ((full.center().x - rc.x).abs() - reach - ty.b).max(0.0));
            }
        }
        if !hint_off {
            put_shrink(&p, Pos2::new(full.center().x, hint_y), Align2::CENTER_CENTER, &hint, ty.small() * 0.85, hint_c.gamma_multiply(0.8), ty.gap() * 1.5, hint_w);
        }
        let p = p0;
        // dong chu chay o day: anh che xau, bo (15/12)
        if rain_k > 0.0 {
            // T137V4: dong DEV ben trai thanh nut (truoc nam tren vien day khung)
            let dev_r = small_eye.map(|(x, er)| x - er - ty.b).unwrap_or(dock_r.left() - ty.b * 5.4);
            let left = super::guide::panel_rects().iter().filter(|r| r.right() < dock_r.left() && r.bottom() > dock_r.top() - ty.b && r.top() < dock_r.bottom()).map(|r| r.right()).fold(l + ty.b * 3.5, f32::max) + ty.b;
            self.rain.draw_status(&p, Pos2::new(dev_r, dock_r.center().y), ty.small() * 0.85, accent(), dev_r - left);
        }
        // anh phong to (bam bat ky dau / Esc de dong)
        let mut esc_used = false;
        if let Some(u) = self.zoom.clone() {
            if let Some(Pic::Ready(t)) = self.pics.get(&u) {
                let hit = ui.interact(full, ui.scope_id().with("hud-zoom"), Sense::click());
                p.rect_filled(full, 0.0, Color32::from_black_alpha(215));
                let sz = t.resolution_vec2();
                let k = ((w * 0.86) / sz.x).min((h * 0.78) / sz.y);
                let r = Rect::from_center_size(full.center(), sz * k);
                p.image(t.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                glow_line(&p, vec![r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()], 1.0, 200);
                let cap = d.cmds.iter().find(|c| c.img.as_deref() == Some(u.as_str())).map(|c| format!("{} · {}  {}", c.time, c.chan, c.text)).unwrap_or_default();
                put(&p, Pos2::new(full.center().x, r.bottom() + ty.b * 1.2), Align2::CENTER_CENTER, &cap, ty.b, white(230), 0.0, w - 2.0 * m);
                put_shrink(&p, Pos2::new(full.center().x, r.top() - ty.b * 1.2), Align2::CENTER_CENTER, "BẤM BẤT KỲ ĐÂU HOẶC ESC ĐỂ ĐÓNG ẢNH", ty.small(), c(170), ty.gap() * 1.5, w - 2.0 * m);
                if hit.clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    self.zoom = None;
                    esc_used = true;
                }
            } else {
                self.zoom = None;
            }
        }
        if self.zoom.is_some() {
            work = None; // anh phong to dang phu len: khong ve trang de
        }
        // hop xac nhan dong viec: XAC NHAN / HUY, Enter = xac nhan, Esc = huy; chan bam vao moi thu phia sau
        if self.confirm.is_some() && self.confirm_t0 < 0.0 {
            self.confirm_t0 = now;
            self.pick_slots(&[10]);
        } else if self.confirm.is_none() {
            self.confirm_t0 = -1.0;
        }
        if let Some((id, label)) = self.confirm.clone() {
            let _block = ui.interact(full, ui.scope_id().with("hud-confirm-block"), Sense::click());
            let fp = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("hud-confirm")));
            fp.rect_filled(full, 0.0, Color32::from_black_alpha(150));
            let bw = (w * 0.3).max(ty.b * 28.0).min(w - 2.0 * m);
            let bh = ty.head_h() + ty.row() * 1.6 + ty.b * 3.4;
            // dat ngay tren khung VIEC DANG MO neu dang hien, khong thi giua man hinh
            let cen = task_r.map(|r| Pos2::new(r.center().x, r.top() - bh / 2.0 - gap)).unwrap_or(full.center());
            // max/min thay clamp: cua so qua nho (min > max) clamp se panic va sap DCB
            let cen = Pos2::new(cen.x.max(m + bw / 2.0).min(w - m - bw / 2.0), cen.y.max(m + bh / 2.0).min(h - m - bh / 2.0));
            let br = Rect::from_center_size(cen, Vec2::new(bw, bh));
            fp.rect_filled(br, 0.0, dk(0.07, 245));
            let is_busy = id == BUSY_OFF;
            let sen_on = d.sentry.is_some();
            let (title, ask) = if is_busy {
                ("TẮT CHẾ ĐỘ BẬN", "TẮT NGAY? BOT NGỪNG TRẢ LỜI THAY".to_string())
            } else if id == SENTRY_TOGGLE {
                if sen_on {
                    ("TẮT CANH PHÒNG", "TẮT CANH? EM SẼ BÁO ANH QUA ZALO".to_string())
                } else {
                    ("BẬT CANH PHÒNG", "BẬT CANH BẰNG WEBCAM? 15 GIÂY SAU BẮT ĐẦU".to_string())
                }
            } else if id == PRIMARY_TOGGLE {
                if d.primary_anti {
                    ("ĐỔI PRIMARY", "VỀ CLAUDE? EM SẼ ĐÁNH THỨC PHIÊN PRIMARY".to_string())
                } else {
                    ("ĐỔI PRIMARY", "SANG ANTIGRAVITY? TIN ĐANG CHỜ CHUYỂN CHO ANTIGRAVITY".to_string())
                }
            } else {
                ("XÁC NHẬN ĐÓNG VIỆC", format!("ĐÓNG {label}?"))
            };
            let inn = frame_r(&fp, br, title, false, ty, 0.0);
            put(&fp, Pos2::new(inn.left(), inn.top() + ty.row() * 0.5), Align2::LEFT_CENTER, &ask, ty.b, white(240), 0.0, inn.width());
            put(&fp, Pos2::new(inn.left(), inn.top() + ty.row() * 1.3), Align2::LEFT_CENTER, "ENTER = XÁC NHẬN · ESC = HUỶ", ty.small(), c(160), ty.gap(), inn.width());
            let by = inn.bottom() - ty.b * 1.1;
            let (no, nr) = hud_button(&fp, ui, Pos2::new(inn.right(), by), "HUỶ", ty, "confirm-no");
            let (yes, _) = hud_button(&fp, ui, Pos2::new(nr.left() - ty.b * 0.8, by), "XÁC NHẬN", ty, "confirm-yes");
            let ck = ((now - self.confirm_t0) / RV_DUR as f64) as f32;
            if ck < 1.0 {
                fx_overlay(&fp, br.expand(2.0), ck, self.fx_kind[10], self.fx_seed.wrapping_add(10));
                ui.ctx().request_repaint();
            }
            let (k_ok, k_no) = ui.input(|i| (i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape)));
            if yes || k_ok {
                self.confirm = None;
                if id == BUSY_OFF {
                    if !crate::gui::preview() {
                        if let Some(rep) = crate::busy::turn_off("anh tắt trên HUD", "Anh (HUD)") {
                            crate::busy::notify_owner(&rep);
                        }
                    }
                } else if id == SENTRY_TOGGLE {
                    if !crate::gui::preview() {
                        // bam tai may: luon bao anh qua Zalo (neu nguoi la tat canh, anh van biet)
                        if sen_on {
                            if let Some(rep) = crate::sentry::turn_off("nút trên máy (HUD)") {
                                crate::busy::notify_owner(&format!("Canh phòng: ĐÃ TẮT TỪ MÁY lúc {}. {rep}", chrono::Local::now().format("%H:%M")));
                            }
                        } else if crate::sentry::turn_on(false, "nút trên máy (HUD)", "hud").is_ok() {
                            crate::busy::notify_owner(&format!("Canh phòng: đã bật từ máy lúc {}. 15 giây nữa em bắt đầu canh bằng webcam.", chrono::Local::now().format("%H:%M")));
                        }
                    }
                } else if id == PRIMARY_TOGGLE {
                    if !crate::gui::preview() {
                        let to = if d.primary_anti { "claude" } else { "anti" };
                        let rep = crate::daemon::primary_command(to, "anh bấm trên HUD");
                        // bam tai may: bao anh qua Zalo nhu nut SENTRY
                        crate::busy::notify_owner(&format!("{rep} (bấm trên máy lúc {})", chrono::Local::now().format("%H:%M")));
                    }
                } else {
                    self.mark_task(&id, true);
                }
            } else if no || k_no {
                self.confirm = None;
            }
            esc_used |= k_no;
        }
        // cuoc goi Messenger dang do chuong: hop NHAN / TU CHOI kieu HUD. Khong tu nhan; Esc khong lam gi
        // (anh 16/12/2026)
        let ring = if crate::gui::preview() { std::env::var("DCB_PREVIEW_RING").ok().map(|w| (w, true)) } else { crate::fbweb::ring() };
        if ring.is_none() {
            self.ring_hide = None;
        }
        let ring = ring.filter(|r| self.ring_hide.as_deref() != Some(r.0.as_str()));
        if let Some((who, video)) = ring {
            crate::fbweb::RING_SEEN.store(true, std::sync::atomic::Ordering::SeqCst);
            let _block = ui.interact(full, ui.scope_id().with("hud-ring-block"), Sense::click());
            let fp = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("hud-ring")));
            fp.rect_filled(full, 0.0, Color32::from_black_alpha(150));
            let bw = (w * 0.32).max(ty.b * 30.0).min(w - 2.0 * m);
            let bh = ty.head_h() + ty.row() * 2.2 + ty.b * 3.4;
            let br = Rect::from_center_size(full.center(), Vec2::new(bw, bh));
            for k in 0..3 {
                let t = ((now * 0.7 + k as f64 / 3.0) % 1.0) as f32;
                fp.circle_stroke(br.center(), bh * 0.6 + t * bh * 0.9, Stroke::new(1.5, c((110.0 * (1.0 - t)) as u8)));
            }
            fp.rect_filled(br, 0.0, dk(0.07, 245));
            let inn = frame_r(&fp, br, if video { "CUỘC GỌI VIDEO ĐẾN · MESSENGER" } else { "CUỘC GỌI THOẠI ĐẾN · MESSENGER" }, false, ty, 0.0);
            put(&fp, Pos2::new(inn.left(), inn.top() + ty.row() * 0.6), Align2::LEFT_CENTER, &who.to_uppercase(), ty.b * 1.35, white(245), ty.gap(), inn.width());
            put(&fp, Pos2::new(inn.left(), inn.top() + ty.row() * 1.55), Align2::LEFT_CENTER, "BOT KHÔNG TỰ NHẬN · MIC / CAM CHỈ BẬT KHI ANH BẤM NHẬN · ESC = ẨN HỘP, KHÔNG TỪ CHỐI", ty.small(), c(160), ty.gap(), inn.width());
            let by = inn.bottom() - ty.b * 1.1;
            let (no, nr) = hud_button(&fp, ui, Pos2::new(inn.right(), by), "TỪ CHỐI", ty, "ring-no");
            let (yes, _) = hud_button(&fp, ui, Pos2::new(nr.left() - ty.b * 0.8, by), "NHẬN", ty, "ring-yes");
            if !crate::gui::preview() {
                if yes {
                    crate::fbweb::answer(true);
                    *WEB_OPEN.lock().unwrap_or_else(|e| e.into_inner()) = Some("fb-call".into());
                    self.open = Some(HudPanel::Mail);
                } else if no {
                    crate::fbweb::answer(false);
                }
            }
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.ring_hide = Some(who.clone());
            }
            esc_used = true;
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
        }
        // Esc khi bot dang noi: chi dung noi (khong dong trang / thoat HUD)
        if !esc_used && ui.input(|i| i.time) - self.spoke_at < 1.5 && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            crate::voice::hush("Esc trên HUD");
            self.spoke_at = f64::MIN;
            esc_used = true;
        }
        if !esc_used && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            // Esc: dang mo trang -> ve bang tong quan; dang o bang tong quan -> thoat HUD
            if self.open.is_some() {
                self.open = None;
                work = None;
            } else {
                action = HudAction::Exit;
            }
        }
        // khung thu ve cho cu + gon song diem bam: ve tren cung
        let fp = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("hud-fx")));
        // canh bao hologram (vd tu choi nguoi la): hien 3.5 giay, rung nhe, mo dan
        if let Some((txt, until)) = self.alert.clone() {
            let until = if until == 0.0 { now + 3.5 } else { until };
            self.alert = Some((txt.clone(), until));
            let left = (until - now) as f32;
            if left <= 0.0 {
                self.alert = None;
            } else {
                let a = (left / 0.6).min(1.0) * if ((now * 12.0) as i64) % 7 == 0 { 0.55 } else { 1.0 };
                let cen = self.ring_c.unwrap_or(full.center());
                let bw = (w * 0.62).min(ty.b * 40.0);
                let br = Rect::from_center_size(cen, Vec2::new(bw, ty.b * 4.2));
                fp.rect_filled(br, 0.0, Color32::from_rgba_unmultiplied(40, 6, 6, (170.0 * a) as u8));
                for k in 0..3 {
                    let rr = br.expand(k as f32 * 3.0);
                    fp.rect_stroke(rr, 0.0, Stroke::new(1.2, rgb(RED, ((200 - k * 60) as f32 * a) as u8)), egui::StrokeKind::Outside);
                }
                let jit = ((now * 37.0).sin() * 2.0) as f32;
                put_shrink(&fp, cen + Vec2::new(jit, -ty.b * 0.4), Align2::CENTER_CENTER, &txt, ty.head(), rgb(RED, (240.0 * a) as u8), ty.gap() * 2.0, bw - ty.b * 2.0);
                put_shrink(&fp, cen + Vec2::new(0.0, ty.b * 1.2), Align2::CENTER_CENTER, "CHỈ CHỦ BOT ĐƯỢC RA LỆNH", ty.small(), rgb(WARM, (220.0 * a) as u8), ty.gap() * 2.0, bw - ty.b * 2.0);
            }
        }
        // thong bao noi: co tra loi moi (12 giay, re chuot vao thi giu; bam = mo Bang lenh xem day du)
        if let Some((at, text, voice, until)) = self.reply_note.clone() {
            let until = if until == 0.0 { now + 12.0 } else { until };
            let bw = (w * 0.7).min(ty.b * 48.0);
            let br = Rect::from_min_size(Pos2::new(full.center().x - bw / 2.0, full.top() + ty.b * 2.0), Vec2::new(bw, ty.b * 7.2));
            let resp = ui.interact(br, ui.scope_id().with("hud-reply-note"), egui::Sense::click());
            let until = if resp.hovered() { until.max(now + 2.0) } else { until };
            self.reply_note = Some((at.clone(), text.clone(), voice, until));
            let left = (until - now) as f32;
            if resp.clicked() {
                self.reply_note = None;
                self.open = Some(HudPanel::Console);
                self.at = None; // lay ngay noi dung Bang lenh
            } else if left <= 0.0 {
                self.reply_note = None;
            } else {
                let a = (left / 0.6).min(1.0) * (now - (until - 12.0)).clamp(0.0, 0.25) as f32 * 4.0;
                fp.rect_filled(br, 0.0, Color32::from_rgba_unmultiplied(4, 12, 18, (248.0 * a) as u8));
                fp.rect_stroke(br, 0.0, Stroke::new(1.4, c((230.0 * a) as u8)), egui::StrokeKind::Inside);
                fp.rect_stroke(br.expand(3.0), 0.0, Stroke::new(1.0, c((90.0 * a) as u8)), egui::StrokeKind::Outside);
                let head = format!("{} TRẢ LỜI · {at}{}", self.data.bot.to_uppercase(), if voice { " · ĐÃ GỬI CẢ ZALO" } else { "" });
                let pad = ty.b * 1.0;
                put_shrink(&fp, br.left_top() + Vec2::new(pad, pad * 0.9), Align2::LEFT_TOP, &head, ty.small(), c((240.0 * a) as u8), ty.gap(), bw - pad * 2.0);
                // 2 dong noi dung (cat theo so ky tu vua khung), con lai "…"
                let per = ((bw - pad * 2.0) / (ty.small() * 0.56)).max(20.0) as usize;
                let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
                let mut lines: Vec<String> = vec![String::new()];
                for wd in flat.split(' ') {
                    let cur = lines.last_mut().unwrap();
                    if !cur.is_empty() && cur.chars().count() + 1 + wd.chars().count() > per {
                        if lines.len() == 2 {
                            lines[1].push('…');
                            break;
                        }
                        lines.push(String::new());
                    }
                    let cur = lines.last_mut().unwrap();
                    if !cur.is_empty() {
                        cur.push(' ');
                    }
                    cur.push_str(wd);
                }
                for (i, l) in lines.iter().enumerate() {
                    put_shrink(&fp, br.left_top() + Vec2::new(pad, pad * 0.9 + ty.b * (1.7 + 1.45 * i as f32)), Align2::LEFT_TOP, l, ty.small(), white((235.0 * a) as u8), 0.0, bw - pad * 2.0);
                }
                put_shrink(&fp, br.right_bottom() - Vec2::new(pad, pad * 0.6), Align2::RIGHT_BOTTOM, "BẤM ĐỂ XEM ĐẦY ĐỦ", ty.small() * 0.85, rgb(WARM, (200.0 * a) as u8), ty.gap(), bw - pad * 2.0);
            }
        }
        if let Some((a, b, t0)) = self.closing {
            let k = ((now - t0) / 0.24) as f32;
            if k >= 1.0 || self.open.is_some() {
                self.closing = None;
            } else {
                let to = b.unwrap_or_else(|| Rect::from_center_size(a.center(), a.size() * 0.08));
                fx_frame(&fp, lerp_rect(a, to, ease(k)), 1.0 - k, t, ty);
            }
        }
        self.ripples.retain(|r| now - r.1 < 0.5);
        for (pos, t0) in &self.ripples {
            let k = ((now - t0) / 0.5) as f32;
            let e = ease(k);
            fp.circle_stroke(*pos, ty.b * (0.4 + 2.6 * e), Stroke::new(2.2 * (1.0 - k) + 0.4, c(((1.0 - k) * 230.0) as u8)));
            fp.circle_stroke(*pos, ty.b * (0.2 + 1.5 * e), Stroke::new(1.0, white(((1.0 - k) * 170.0) as u8)));
        }
        if let Some((r, big, rows)) = self.cal_big_r {
            let q = ui.painter().with_clip_rect(Rect::NOTHING);
            let a = draw_schedule(&q, Some(&*ui), r, big, &self.data, self.cal_ym, self.cal_sel, rows);
            if let Some(a) = a {
                self.cal_touch = now;
                self.cal_act(a);
            }
        }
        if self.open.is_none() {
            self.last_work = None;
        }
        ui.ctx().request_repaint_after(Duration::from_millis(if self.ripples.is_empty() && self.closing.is_none() && now - self.anim_t0 > 1.0 { 33 } else { 16 }));
        // T137V3: vung tranh mua chu cho khung hinh sau
        let mut av = super::guide::panel_rects();
        av.append(&mut self.rain_extra);
        if let Some(w) = work_r {
            av.push(w);
        }
        self.rain_avoid = av;
        self.rain_hole = self.ring_c.zip(self.ring_r).map(|(c, r)| (c, r * 1.22));
        // T137V2 con tro dan: dom sang bay toi o bot dang noi toi (ve tren cung)
        let gp = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("hud-guide")));
        self.draw_guide(ui, &gp, ty);
        // T137V2 dong buong lai: khung tan, mat thu ve giua day roi moi an xuong khay
        if matches!(action, HudAction::Exit) && self.close_t0 == f64::MIN && !reduce_motion() && !crate::gui::preview() {
            self.close_t0 = now;
            super::sound::cue("dismiss", self.sound_on);
            action = HudAction::None;
        }
        if self.close_t0 != f64::MIN {
            if now - self.close_t0 >= super::eye::CLOSE_S as f64 {
                self.close_t0 = f64::MIN;
                action = HudAction::Exit;
            } else {
                ui.ctx().request_repaint();
            }
        }
        HudOut { action, work, fade }
    }
}

/// Vung bam cua 1 khung tren bang tong quan (dang ky truoc khi ve noi dung de anh thumbnail ben trong van bam duoc)
pub(super) fn panel_hit(ui: &egui::Ui, r: Rect, id: &str) -> egui::Response {
    ui.interact(r, ui.scope_id().with(("hud-panel", id)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Vien sang khi re chuot / dang mo; bam -> bat/tat khung mo rong
pub(super) fn panel_glow(p: &egui::Painter, r: Rect, h: &egui::Response, on: bool, toggle: &mut Option<(HudPanel, Rect)>, pn: HudPanel) {
    if on {
        p.rect_stroke(r.shrink(2.0), 0.0, Stroke::new(1.5, white(210)), egui::StrokeKind::Inside);
    }
    let a = h.ctx.animate_bool_with_time(h.id, h.hovered(), 0.2);
    fx_hover(p, r.shrink(4.0), a, h.ctx.input(|i| i.time) as f32, Ty { b: (r.width() / 22.0).clamp(10.0, 30.0) }, false);
    if h.clicked() {
        *toggle = Some((pn, r));
    }
}

pub(super) fn task_status(s: &str) -> &str {
    match s {
        "moi" => "MỚI",
        "dang_lam" => "ĐANG LÀM",
        "cho_anh" => "CHỜ ANH",
        "" => "",
        x => x,
    }
}

/// T137V3: chu ngay tren vong mat (DANG NGHE, GIONG x%) co tam nen toi rieng -> vach am thanh khong de len chu
fn plate_label(p: &egui::Painter, at: Pos2, text: &str, ty: Ty, col: Color32, max_w: f32) {
    let w = (text_w(p, text, ty.small(), ty.gap() * 1.5) + ty.b * 1.6).min(max_w + ty.b * 1.6);
    let h = ty.small() * 1.9;
    let r = Rect::from_center_size(at, Vec2::new(w, h));
    p.rect_filled(r.expand(ty.b * 0.3), h * 0.5, Color32::from_black_alpha(150));
    super::inkcheck::plate(r);
    p.rect_filled(r, h * 0.5, Color32::from_rgba_unmultiplied(2, 6, 10, 235));
    p.rect_stroke(r, h * 0.5, Stroke::new(1.0, col.gamma_multiply(0.55)), egui::StrokeKind::Inside);
    put(p, at, Align2::CENTER_CENTER, text, ty.small(), col, ty.gap() * 1.5, max_w);
}

/// T137V4 bo kiem: vong mat (vanh + vach chu thap + goc ngam) la net co the de chu
fn ink_dial(cen: Pos2, r: f32) {
    use super::inkcheck::{ink, Ink};
    if !super::inkcheck::on() {
        return;
    }
    ink("vong mat", Ink::Ring(cen, r * 0.3, r * 1.06));
    for dv in [Vec2::new(0.0, -1.0), Vec2::new(0.0, 1.0), Vec2::new(-1.0, 0.0), Vec2::new(1.0, 0.0)] {
        ink("vach chu thap quanh mat", Ink::Line(cen + dv * (r * 1.04), cen + dv * (r * 1.28 + 3.0), 5.0));
        if dv.y == 0.0 {
            ink("vach ngang quanh mat", Ink::Line(cen + dv * (r * 1.36), cen + dv * (r * 1.75), 2.0));
        }
    }
}
