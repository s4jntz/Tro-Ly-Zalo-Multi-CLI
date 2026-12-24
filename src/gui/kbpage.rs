//! Trang KNOWLEDGE BASE (anh yeu cau 14/12/2026)
//! Xem, loc, them, sua (ban cu -> _history), xoa (-> _history, khong xoa vinh vien), CHO DUYET (Duyet / Bo).
//! Chi anh ngoi tai may moi thao tac duoc o day; moi thay doi ghi _log.md.
use super::{acc_c, bf, bs, card, frow, fs, label_w, mute_c, ok_c, warn_c, App};
use crate::kb;
use eframe::egui::{self, RichText};
use std::time::{Duration, Instant};

const WHO: &str = "anh (HUD tại máy)";

#[derive(Default)]
pub struct KbUi {
    list: Vec<kb::Entry>,
    at: Option<Instant>,
    filter: String,
    /// muc dang mo (rel), noi dung dang sua, noi dung goc
    open: Option<String>,
    text: String,
    orig: String,
    why: String,
    /// o NAP TRI THUC
    in_text: String,
    in_kind: Option<kb::Kind>,
    in_private: bool,
    /// tien trinh cac lan nap gan day
    intakes: Vec<(kb::Intake, kb::IntakeState)>,
    /// rel cho xac nhan xoa / bo
    confirm: Option<String>,
    msg: String,
}

impl KbUi {
    fn reload(&mut self, cfg: &crate::config::Config) {
        self.list = kb::list(cfg);
        let v = kb::intakes(8);
        let ids: Vec<String> = v.iter().map(|i| i.id.clone()).collect();
        let replies = kb::replies_for(&ids);
        self.intakes = v.into_iter().map(|i| {
            let st = kb::intake_state(cfg, &i.id, replies.get(&i.id).map(|x| x.as_slice()).unwrap_or(&[]));
            (i, st)
        }).collect();
        self.at = Some(Instant::now());
    }
    fn open(&mut self, cfg: &crate::config::Config, rel: &str) {
        match kb::read(cfg, rel) {
            Ok(t) => {
                self.open = Some(rel.to_string());
                self.text = t.clone();
                self.orig = t;
                self.why.clear();
                self.confirm = None;
            }
            Err(e) => self.msg = format!("Không mở được {rel}: {e}"),
        }
    }
}

fn meta_line(e: &kb::Entry) -> String {
    let f = |k: &str, v: &str| if v.is_empty() { format!("{k}: —") } else { format!("{k}: {v}") };
    [f("nguồn", &e.source), f("kiểm lúc", &e.checked), f("tin cậy", &e.trust), f("xem lại", &e.review)].join(" · ")
}

impl App {
    pub(super) fn page_kb(&mut self, ui: &mut egui::Ui) {
        let cfg = self.cfg.clone();
        let sh = self.sh.clone();
        let bot = self.bot_name.clone();
        let k = &mut self.kb;
        if k.at.is_none_or(|t| t.elapsed() > Duration::from_secs(5)) {
            k.reload(&cfg);
        }
        if !kb::dir(&cfg).is_dir() {
            card(ui, "", |ui| {
                ui.label(RichText::new(format!("Chưa thấy thư mục Knowledge Base: {} (NAS chưa kết nối?)", kb::dir(&cfg).display())).color(warn_c()));
            });
            return;
        }
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            // ---- dang mo 1 muc: trinh sua
            if let Some(rel) = k.open.clone() {
                let pending = rel.starts_with(&format!("{}/", kb::PENDING));
                card(ui, &format!("{}{}", rel, if rel.starts_with(&format!("{}/", kb::PRIVATE)) { "  · RIÊNG TƯ" } else { "" }), |ui| {
                    if pending {
                        ui.label(RichText::new("Mục CHỜ DUYỆT: em hoặc Antigravity tự tìm, chưa vào KB chính.").color(warn_c()));
                    }
                    ui.add(egui::TextEdit::multiline(&mut k.text).font(egui::TextStyle::Monospace).desired_width(f32::INFINITY).desired_rows(18));
                    frow(ui, "Lý do sửa", |ui| {
                        ui.add(egui::TextEdit::singleline(&mut k.why).hint_text("vd: cập nhật giá tháng 12").desired_width(ui.available_width()));
                    });
                    let dirty = k.text != k.orig;
                    ui.horizontal(|ui| {
                        if ui.add_enabled(dirty, egui::Button::new(RichText::new("Lưu").color(super::on_acc())).fill(bf(acc_c())).stroke(bs(acc_c()))).clicked() {
                            k.msg = match kb::save(&cfg, &rel, &k.text, WHO, &k.why) {
                                Ok(()) => {
                                    k.orig = k.text.clone();
                                    k.at = None;
                                    "Đã lưu (bản cũ giữ trong _history, đã ghi _log.md).".into()
                                }
                                Err(e) => format!("Lỗi: {e}"),
                            };
                        }
                        if pending && ui.add(egui::Button::new(RichText::new("✓ Duyệt").color(super::on_acc())).fill(bf(ok_c())).stroke(bs(ok_c()))).clicked() {
                            if dirty {
                                let _ = kb::save(&cfg, &rel, &k.text, WHO, "sửa trước khi duyệt");
                            }
                            k.msg = match kb::approve(&cfg, &rel, WHO) {
                                Ok(n) => {
                                    k.open = None;
                                    k.at = None;
                                    format!("Đã duyệt → {n}")
                                }
                                Err(e) => format!("Lỗi: {e}"),
                            };
                        }
                        if ui.button("Đóng").clicked() {
                            k.open = None;
                            k.confirm = None;
                        }
                        if k.confirm.as_deref() == Some(rel.as_str()) {
                            ui.label(RichText::new(if pending { "Bỏ mục này?" } else { "Xoá mục này? (chuyển vào _history, không mất hẳn)" }).color(warn_c()));
                            if ui.button(RichText::new("Có").color(warn_c())).clicked() {
                                let r = if pending { kb::reject(&cfg, &rel, WHO, &k.why) } else { kb::delete(&cfg, &rel, WHO, &k.why) };
                                k.msg = match r {
                                    Ok(()) => format!("Đã {} {rel} (giữ trong _history).", if pending { "bỏ" } else { "xoá" }),
                                    Err(e) => format!("Lỗi: {e}"),
                                };
                                k.open = None;
                                k.confirm = None;
                                k.at = None;
                            }
                            if ui.button("Không").clicked() {
                                k.confirm = None;
                            }
                        } else if ui.button(RichText::new(if pending { "Bỏ" } else { "Xoá" }).color(warn_c())).clicked() {
                            k.confirm = Some(rel.clone());
                        }
                        if dirty {
                            ui.label(RichText::new("Có thay đổi chưa lưu").color(warn_c()));
                        }
                    });
                    if !k.msg.is_empty() {
                        ui.label(RichText::new(&k.msg).color(mute_c()));
                    }
                });
                return;
            }

            let main = k.list.iter().filter(|e| !e.pending).count();
            let pend: Vec<kb::Entry> = k.list.iter().filter(|e| e.pending).cloned().collect();
            let due = k.list.iter().filter(|e| e.due && !e.pending).count();
            // 3 buoc ngan thay doan quy tac dai (anh: kho hieu, 14/12)
            card(ui, "", |ui| {
                ui.columns(3, |cols| {
                    for (i, (n, t)) in [("1", "Dán link hoặc gõ điều muốn dạy"), ("2", "__BOT__ đọc và tóm tắt"), ("3", "Anh duyệt")].iter().enumerate() {
                        let t = t.replace("__BOT__", &bot);
                        // 3 cot bang nhau, chu tu xuong dong trong cot (anh: chu buoc 1 de buoc 2)
                        cols[i].horizontal_top(|ui| {
                            ui.label(RichText::new(*n).size(fs(26.0)).color(acc_c()));
                            ui.add(egui::Label::new(RichText::new(t.to_uppercase()).small().extra_letter_spacing(1.2)).wrap());
                        });
                    }
                });
                ui.add_space(4.0);
                ui.label(RichText::new(format!("{main} mục · {} chờ duyệt · {due} đến hạn xem lại · mục RIÊNG TƯ không bao giờ nêu trong group", pend.len())).small().color(mute_c()));
                if !k.msg.is_empty() {
                    ui.label(RichText::new(&k.msg).color(mute_c()));
                }
            });

            // ---- NAP TRI THUC: link web / GitHub / YouTube hoac doan van anh day
            card(ui, "Nạp tri thức", |ui| {
                let auto = kb::detect(&k.in_text);
                let kind = k.in_kind.unwrap_or(auto);
                frow(ui, "Nội dung", |ui| {
                    ui.add(egui::TextEdit::multiline(&mut k.in_text).hint_text("Dán link trang web, GitHub (repo public), YouTube… hoặc gõ điều anh muốn dạy").desired_rows(3).desired_width(ui.available_width()));
                });
                frow(ui, "Loại", |ui| {
                    let shown = match k.in_kind {
                        None if k.in_text.trim().is_empty() => "Tự nhận".to_string(),
                        None => format!("Tự nhận: {}", auto.label()),
                        Some(x) => x.label().to_string(),
                    };
                    egui::ComboBox::from_id_salt("kb-in-kind").width(ui.available_width()).selected_text(shown).show_ui(ui, |ui| {
                        for x in kb::Kind::ALL {
                            let v = if x == kb::Kind::Auto { None } else { Some(x) };
                            ui.selectable_value(&mut k.in_kind, v, x.label());
                        }
                    });
                });
                frow(ui, "Riêng tư", |ui| {
                    ui.checkbox(&mut k.in_private, "Không bao giờ nêu trong group");
                });
                frow(ui, "", |ui| {
                    let ok = !k.in_text.trim().is_empty();
                    if ui.add_enabled(ok, egui::Button::new(RichText::new("Nạp kiến thức").color(super::on_acc())).fill(bf(acc_c())).stroke(bs(acc_c())).min_size(egui::vec2(fs(120.0), 0.0))).clicked() {
                        let kind = if kind == kb::Kind::Auto { kb::Kind::Web } else { kind };
                        let text = kb::intake_text(kind, k.in_private, &k.in_text);
                        k.msg = match crate::daemon::owner_from_hud(&sh, &text) {
                            Ok(id) => {
                                let _ = kb::intake_record(&id, kind, k.in_private, &k.in_text);
                                k.in_text.clear();
                                k.in_kind = None;
                                k.in_private = false;
                                k.at = None;
                                format!("Đã gửi {bot} nạp. Theo dõi ở khung Tiến trình nạp.")
                            }
                            Err(e) => format!("Chưa gửi được: {e}"),
                        };
                    }
                    if kind == kb::Kind::Github {
                        ui.label(RichText::new("Repo riêng tư chưa hỗ trợ (máy chưa có gh) — sẽ báo lỗi.").small().color(mute_c()));
                    }
                });
            });

            // ---- tien trinh nap
            if !k.intakes.is_empty() {
                card(ui, "Tiến trình nạp", |ui| {
                    // hang co dinh: trang thai | loai | noi dung (gian) | gio — cot thang hang
                    for (it, st) in &k.intakes {
                        let (label, col, note) = match st {
                            kb::IntakeState::Fetching => ("ĐANG LẤY", acc_c(), String::new()),
                            kb::IntakeState::Pending(r) => ("CHỜ DUYỆT", warn_c(), r.clone()),
                            kb::IntakeState::InKb(r) => ("ĐÃ VÀO KB", ok_c(), r.clone()),
                            kb::IntakeState::Rejected(r) => ("ĐÃ BỎ", mute_c(), r.clone()),
                            kb::IntakeState::Failed(why) => ("LỖI", super::err_c(), why.clone()),
                        };
                        let h = ui.spacing().interact_size.y;
                        let row_w = ui.available_width();
                        let lw = label_w(ui);
                        let kw = (row_w * 0.16).max(fs(60.0));
                        let cell = |ui: &mut egui::Ui, w: f32, add: &mut dyn FnMut(&mut egui::Ui)| {
                            ui.allocate_ui_with_layout(egui::vec2(w, h), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                ui.set_min_size(egui::vec2(w, h));
                                ui.set_max_width(w);
                                add(ui);
                            });
                        };
                        ui.horizontal_top(|ui| {
                            cell(ui, lw, &mut |ui| {
                                let (r, _) = ui.allocate_exact_size(egui::vec2(fs(16.0), fs(16.0)), egui::Sense::hover());
                                crate::hud::glow_dot(ui.painter(), r.center(), col, ui.input(|i| i.time));
                                ui.label(RichText::new(label).small().strong().color(col).extra_letter_spacing(1.2));
                            });
                            cell(ui, kw, &mut |ui| {
                                ui.label(RichText::new(kb::Kind::from_tag(&it.kind).label().to_uppercase()).small().color(mute_c()));
                            });
                            let tw = fs(96.0).min(row_w * 0.18);
                            let mid = (ui.available_width() - tw - ui.spacing().item_spacing.x).max(80.0);
                            ui.allocate_ui_with_layout(egui::vec2(mid, h), egui::Layout::top_down(egui::Align::Min), |ui| {
                                ui.set_min_width(mid);
                                ui.set_max_width(mid);
                                ui.add_space(3.0);
                                let first = it.src.lines().next().unwrap_or("").to_string();
                                ui.add(egui::Label::new(RichText::new(if it.private { format!("{first}  · RIÊNG TƯ") } else { first })).truncate());
                                if !note.is_empty() {
                                    ui.add(egui::Label::new(RichText::new(note.as_str()).small().color(col)).wrap());
                                }
                            });
                            ui.allocate_ui_with_layout(egui::vec2(tw, h), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.set_min_size(egui::vec2(tw, h));
                                ui.label(RichText::new(chrono::DateTime::from_timestamp(it.ts, 0).map(|d| d.with_timezone(&chrono::Local).format("%H:%M %d/%m").to_string()).unwrap_or_default()).small().color(mute_c()));
                            });
                        });
                        ui.add_space(2.0);
                    }
                });
            }

            // ---- CHO DUYET (bat buoc, anh chot phuong an 2)
            card(ui, &format!("Chờ duyệt ({})", pend.len()), |ui| {
                if pend.is_empty() {
                    ui.label(RichText::new("(không có mục chờ duyệt)").color(mute_c()));
                }
                for e in &pend {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(e.name()).strong().color(acc_c()));
                        if !e.desc.is_empty() {
                            ui.label(&e.desc);
                        }
                    });
                    ui.label(RichText::new(meta_line(e)).small().color(mute_c()));
                    ui.horizontal(|ui| {
                        if ui.add(egui::Button::new(RichText::new("✓ Duyệt").color(super::on_acc())).fill(bf(ok_c())).stroke(bs(ok_c()))).clicked() {
                            k.msg = match kb::approve(&cfg, &e.rel, WHO) {
                                Ok(n) => format!("Đã duyệt → {n}"),
                                Err(er) => format!("Lỗi: {er}"),
                            };
                            k.at = None;
                        }
                        if ui.button("Xem / sửa").clicked() {
                            let rel = e.rel.clone();
                            k.open(&cfg, &rel);
                        }
                        if k.confirm.as_deref() == Some(e.rel.as_str()) {
                            ui.label(RichText::new("Bỏ mục này?").color(warn_c()));
                            if ui.button(RichText::new("Có").color(warn_c())).clicked() {
                                k.msg = match kb::reject(&cfg, &e.rel, WHO, "") {
                                    Ok(()) => format!("Đã bỏ {} (giữ trong _history).", e.rel),
                                    Err(er) => format!("Lỗi: {er}"),
                                };
                                k.confirm = None;
                                k.at = None;
                            }
                            if ui.button("Không").clicked() {
                                k.confirm = None;
                            }
                        } else if ui.button(RichText::new("Bỏ").color(warn_c())).clicked() {
                            k.confirm = Some(e.rel.clone());
                        }
                    });
                    ui.separator();
                }
            });

            // ---- KB chinh + loc theo chu de
            card(ui, &format!("Knowledge Base ({main})"), |ui| {
                frow(ui, "Lọc", |ui| {
                    let clear = !k.filter.is_empty();
                    ui.add(egui::TextEdit::singleline(&mut k.filter).hint_text("tên hoặc mô tả").desired_width(ui.available_width() - if clear { 40.0 } else { 0.0 }));
                    if clear && ui.button("×").clicked() {
                        k.filter.clear();
                    }
                });
                ui.add_space(4.0);
                let q = k.filter.trim().to_lowercase();
                let mut shown = 0;
                let items: Vec<kb::Entry> = k.list.iter().filter(|e| !e.pending).filter(|e| q.is_empty() || e.rel.to_lowercase().contains(&q) || e.desc.to_lowercase().contains(&q)).cloned().collect();
                for e in &items {
                    shown += 1;
                    ui.horizontal_wrapped(|ui| {
                        if ui.link(RichText::new(e.name()).strong().color(acc_c())).clicked() {
                            k.open(&cfg, &e.rel);
                        }
                        if e.private {
                            ui.label(RichText::new("RIÊNG TƯ").small().strong().color(warn_c()));
                        }
                        if e.due {
                            ui.label(RichText::new("ĐẾN HẠN XEM LẠI").small().strong().color(warn_c()));
                        }
                        if !e.desc.is_empty() {
                            ui.label(&e.desc);
                        }
                    });
                    ui.label(RichText::new(meta_line(e)).small().color(mute_c()));
                    ui.add_space(2.0);
                }
                if shown == 0 {
                    ui.label(RichText::new(if q.is_empty() { "(chưa có mục nào)" } else { "(không có mục khớp)" }).color(mute_c()));
                }
            });
        });
    }
}
