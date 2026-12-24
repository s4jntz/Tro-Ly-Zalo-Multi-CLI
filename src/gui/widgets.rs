//! Tách từ gui.rs (t113 P4: chia file lớn, không đổi hành vi).
#![allow(unused_imports)]
use super::*;

pub(super) fn dot(ok: bool) -> RichText {
    RichText::new("●").color(if ok { ok_c() } else { warn_c() })
}

pub(super) fn bold() -> egui::FontFamily {
    if skin() { hudf() } else { egui::FontFamily::Name("bold".into()) }
}
/// Font HUD (Bahnschrift, du dau tieng Viet)
pub(super) fn hudf() -> egui::FontFamily {
    egui::FontFamily::Name(tok::FONT.into())
}

/// Nen nut co mau: trong HUD thanh kinh mo (nhin thay luoi phia sau), vien sang cung mau
pub(super) fn bf(c: Color32) -> Color32 {
    if skin() { Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 60) } else { c }
}
pub(super) fn bs(c: Color32) -> egui::Stroke {
    if skin() { egui::Stroke::new(1.2, Color32::from_rgba_unmultiplied(c.r().saturating_add(60), c.g().saturating_add(60), c.b().saturating_add(60), 230)) } else { egui::Stroke::NONE }
}

/// Thu tu the trong trang dang ve + tuoi khu lam viec (giay) -> cac the dung len lech pha
pub(super) static CARD_IX: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
pub(super) static CARD_AGE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

thread_local! {
    /// Hang the dang ve canh nhau: (id, chieu cao trong muc tieu, cao tu nhien lon nhat khung nay)
    static CARD_ROW: std::cell::Cell<Option<(egui::Id, f32, f32)>> = const { std::cell::Cell::new(None) };
}
/// Bat dau 1 hang the canh nhau: cac the trong hang cung cao (anh: thang mep duoi, 14/12)
pub(super) fn row_begin(ui: &egui::Ui, salt: &str) {
    let id = egui::Id::unique(("card-row", salt));
    let h = ui.ctx().data(|d| d.get_temp::<f32>(id)).unwrap_or(0.0);
    CARD_ROW.with(|r| r.set(Some((id, h, 0.0))));
}
pub(super) fn row_end(ui: &egui::Ui) {
    if let Some((id, h, m)) = CARD_ROW.with(|r| r.take()) {
        ui.ctx().data_mut(|d| d.insert_temp(id, m));
        if (m - h).abs() > 0.5 {
            ui.ctx().request_repaint();
        }
    }
}

/// The kieu kinh HUD: nen mo, vien goc vat phat sang, tieu de nho in hoa + duong ke trang tri
pub(super) fn hud_card(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) -> egui::Response {
    let ix = CARD_IX.fetch_add(1, Ordering::Relaxed);
    let age = f64::from_bits(CARD_AGE.load(Ordering::Relaxed));
    // moi the 1 hieu ung ngau nhien rieng, lech pha nhe (anh 14/12)
    let k = ((age - ix as f64 * 0.05) / 0.32).clamp(0.0, 1.0) as f32;
    let resp = ui
        .scope(|ui| {
            ui.multiply_opacity(crate::hud::fx_alpha(crate::hud::card_kind(ix), k));
            egui::Frame::new().fill(tok::raised()).inner_margin(egui::Margin { left: fs(18.0) as i8, right: fs(18.0) as i8, top: fs(14.0) as i8, bottom: fs(16.0) as i8 }).show(ui, |ui| {
                ui.set_width(ui.available_width());
                if !title.is_empty() {
                    let r = ui.label(RichText::new(title.to_uppercase()).size(fs(13.0)).family(hudf()).extra_letter_spacing(2.4).color(tok::acc_text())).rect;
                    let (y, x0, x1) = (r.center().y, r.right() + 12.0, ui.max_rect().right());
                    if x1 > x0 + 20.0 {
                        let (ar, ag, ab) = crate::hud::accent();
                        ui.painter().line_segment([egui::pos2(x0, y), egui::pos2(x1 - 10.0, y)], egui::Stroke::new(1.0, hudc(ar, ag, ab, 70)));
                        ui.painter().rect_filled(egui::Rect::from_center_size(egui::pos2(x1 - 4.0, y), egui::vec2(fs(8.0), 2.0)), 0.0, hudc(ar, ag, ab, 230));
                    }
                    ui.add_space(8.0);
                }
                let top = ui.min_rect().top();
                add(ui);
                // trong 1 hang: ghi cao tu nhien, keo cao bang the cao nhat
                if let Some((id, h, m)) = CARD_ROW.with(|r| r.get()) {
                    let natural = ui.min_rect().bottom() - top;
                    CARD_ROW.with(|r| r.set(Some((id, h, m.max(natural)))));
                    // allocate_space tu cong them 1 khoang item_spacing.y
                    let pad = h - natural - ui.spacing().item_spacing.y;
                    if pad > 0.5 {
                        ui.allocate_space(egui::vec2(0.0, pad));
                    }
                }
            })
            .response
        })
        .inner;
    crate::hud::glass_edge(ui.painter(), resp.rect, 1.0);
    crate::hud::card_fx(ui.ctx(), ui.clip_rect(), resp.rect.expand(2.0), k, ix);
    if k < 1.0 {
        ui.ctx().request_repaint();
    }
    resp
}

/// Ty le chu/khoang cach cua trang mo trong HUD, tinh theo chieu ngan man (anh: can theo %, khong theo px,
/// 14/12/2026). 1.0 = HUD 1920x1080; ngoai HUD = 1.0.
pub(super) static PAGE_S: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x3f80_0000);
pub(super) fn fs(x: f32) -> f32 {
    x * f32::from_bits(PAGE_S.load(Ordering::Relaxed))
}
/// Cot nhan cua form: ~20% be rong khung cha (co gioi han theo ty le chu)
pub(super) fn label_w(ui: &egui::Ui) -> f32 {
    (ui.available_width() * 0.2).clamp(fs(64.0), fs(170.0))
}

/// Dong form: nhan 1 cot (~20% khung), o nhap 1 cot con lai (anh bat buoc can thang, 14/12/2026)
pub(super) fn frow(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui)) {
    let lw = label_w(ui);
    ui.horizontal_top(|ui| {
        let h = ui.spacing().interact_size.y;
        ui.allocate_ui_with_layout(egui::vec2(lw, h), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_size(egui::vec2(lw, h));
            ui.set_max_width(lw);
            ui.label(RichText::new(label).color(mute_c()));
        });
        add(ui);
    });
}

/// Hang 3 cot co dinh theo ty le: trai (cham + ten) | giua (trang thai, tu xuong dong) | phai (nut, cung rong, can phai).
/// Khong cot nao tran sang cot ben (anh: chu de nut, 14/12/2026).
pub(super) fn row3(ui: &mut egui::Ui, left: impl FnOnce(&mut egui::Ui), mid: impl FnOnce(&mut egui::Ui), right: impl FnOnce(&mut egui::Ui)) {
    let w = ui.available_width();
    let sp = ui.spacing().item_spacing.x;
    // max/min thay clamp: w = NaN luc cua so thu nho -> clamp panic
    let lw = (w * 0.24).max(fs(80.0).min(w * 0.4)).min(w * 0.4);
    let rw = (w * 0.28).max(fs(96.0).min(w * 0.4)).min(w * 0.4);
    let mw = (w - lw - rw - 2.0 * sp).max(1.0);
    let h = ui.spacing().interact_size.y;
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(egui::vec2(lw, h), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_width(lw);
            ui.set_max_width(lw);
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            left(ui);
        });
        ui.allocate_ui_with_layout(egui::vec2(mw, h), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_min_width(mw);
            ui.set_max_width(mw);
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            ui.add_space(((h - ui.text_style_height(&egui::TextStyle::Body)) / 2.0).max(0.0));
            mid(ui);
        });
        ui.allocate_ui_with_layout(egui::vec2(rw, h), egui::Layout::top_down(egui::Align::Max), |ui| {
            ui.set_min_width(rw);
            ui.set_max_width(rw);
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            right(ui);
        });
    });
}
/// Nut lap day cot (cac nut trong cung cot rong bang nhau), chu dai thi xuong dong
pub(super) fn wide_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let h = ui.spacing().interact_size.y;
    // chu canh giua; nhan dai qua thi xuong dong (khong tran, khong don sang phai)
    let w = ui.available_width();
    ui.add_sized([w, h], egui::Button::new(egui::RichText::new(text)).wrap_mode(egui::TextWrapMode::Wrap))
}

pub(super) fn card(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    if skin() {
        hud_card(ui, title, add);
        ui.add_space(14.0);
        return;
    }
    egui::Frame::new().fill(card_c()).stroke(egui::Stroke::new(1.0, border_c())).corner_radius(if skin() { 3.0 } else { 12.0 }).inner_margin(18.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        if !title.is_empty() {
            ui.label(RichText::new(title).size(fs(16.0)).family(bold()));
            ui.add_space(6.0);
        }
        add(ui);
    });
    ui.add_space(12.0);
}

/// Dong "da xong / san sang": trong HUD la cham phat sang + chu, ngoai HUD la "✓ chu"
pub(super) fn ok_line(ui: &mut egui::Ui, text: &str) {
    if skin() {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(fs(16.0), fs(16.0)), egui::Sense::hover());
            crate::hud::glow_dot(ui.painter(), r.center(), ok_c(), ui.input(|i| i.time));
            if !text.is_empty() {
                ui.label(RichText::new(text).color(ok_c()));
            }
        });
    } else {
        ui.label(RichText::new(if text.is_empty() { "✓".to_string() } else { format!("✓ {text}") }).color(ok_c()));
    }
}

pub(super) fn chip(ui: &mut egui::Ui, ok: bool, text: &str) {
    if skin() {
        // cham phat sang + chu nho cung mau
        let col = if ok { ok_c() } else { warn_c() };
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(fs(16.0), fs(16.0)), egui::Sense::hover());
            crate::hud::glow_dot(ui.painter(), r.center(), col, ui.input(|i| i.time));
            ui.label(RichText::new(text.to_uppercase()).color(col).small().extra_letter_spacing(1.2));
        });
        return;
    }
    egui::Frame::new().fill(chip_c(ok)).corner_radius(10.0).inner_margin(egui::Margin::symmetric(8, 2)).show(ui, |ui| {
        ui.label(RichText::new(text).color(if ok { ok_c() } else { warn_c() }).small());
    });
}

/// O trang thai o trang Tong quan; bam vao -> mo trang lien quan
/// Chi cho anh chup ngam: cuon trang xuong (DCB_PREVIEW_SCROLL=px). Chay that: giu nguyen, khong ep cuon.
pub(super) fn pv_sa(sa: egui::ScrollArea) -> egui::ScrollArea {
    match std::env::var("DCB_PREVIEW_SCROLL").ok().and_then(|v| v.parse::<f32>().ok()) {
        Some(y) if preview() => sa.vertical_scroll_offset(y),
        _ => sa,
    }
}

/// Hang tieu de o: trang thai ben phai giu nguyen, tieu de cat "…" trong phan con lai (khong de len nhau)
pub(super) fn tile_head(ui: &mut egui::Ui, title: RichText, ok: Option<bool>) {
    ui.horizontal(|ui| {
        let chip_w = if ok.is_some() { fs(118.0).min(ui.available_width() * 0.5) } else { 0.0 };
        let tw = (ui.available_width() - chip_w).max(fs(30.0));
        let h = ui.spacing().interact_size.y;
        ui.allocate_ui_with_layout(egui::vec2(tw, h), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_max_width(tw);
            let full = title.text().to_string();
            ui.add(egui::Label::new(title).truncate()).on_hover_text(full);
        });
        if let Some(ok) = ok {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| chip(ui, ok, if ok { "Ổn" } else { "Cần xem" }));
        }
    });
}

pub(super) fn tile(ui: &mut egui::Ui, title: &str, value: &str, ok: Option<bool>) -> bool {
    if skin() {
        let r = hud_card(ui, "", |ui| {
            tile_head(ui, RichText::new(title.to_uppercase()).small().extra_letter_spacing(1.6).color(mute_c()), ok);
            ui.add(egui::Label::new(RichText::new(value).size(fs(16.0)).family(bold()).color(tok::text())).truncate());
        });
        ui.add_space(10.0);
        return r.interact(egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
    }
    let r = egui::Frame::new().fill(card_c()).stroke(egui::Stroke::new(1.0, border_c())).corner_radius(12.0).inner_margin(16.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        tile_head(ui, RichText::new(title).color(mute_c()), ok);
        ui.add(egui::Label::new(RichText::new(value).size(fs(16.0)).family(bold())).truncate());
    });
    ui.add_space(10.0);
    r.response.interact(egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}
