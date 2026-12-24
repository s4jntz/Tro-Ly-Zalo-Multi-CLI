//! Tách từ gui.rs (t113 P4: chia file lớn, không đổi hành vi).
#![allow(unused_imports)]
use super::*;

impl App {
    /// Noi dung 1 trang — dung chung cho cua so app va khu lam viec trong HUD
    pub(super) fn page_body(&mut self, ui: &mut egui::Ui, page: Page, st: &daemon::UiState) {
        if is_sub(page) {
            self.set_sub = page;
            return self.page_settings(ui, st);
        }
        match page {
            Page::Overview => self.page_overview(ui, st),
            Page::Settings => self.page_settings(ui, st),
            Page::Zalo => self.page_zalo(ui, st),
            Page::Telegram => self.page_telegram(ui),
            Page::Agents => self.page_agents(ui, st),
            Page::Persona => self.page_persona(ui),
            Page::Knowledge => self.page_kb(ui),
            Page::Behavior => self.page_behavior(ui),
            Page::Windows => self.connections_ui(ui),
            Page::Camera => self.page_camera(ui),
            Page::Backup => self.page_backup(ui),
            Page::Restore => self.restore_ui(ui),
            Page::Plugins => self.page_plugins(ui),
        }
    }

    /// Co cham canh bao cho 1 trang / tab con (thieu buoc thiet lap)
    pub(super) fn page_warn(&mut self, p: Page, st: &daemon::UiState) -> bool {
        let has_tok = crate::telegram::token_file().exists();
        match p {
            Page::Zalo => !st.connected || self.cfg.owner_uid.is_none(),
            Page::Telegram => has_tok && self.cfg.telegram_owner_id.is_none(),
            Page::Agents => self.cfg.primary_session.is_none(),
            Page::Backup => self.bk.any_failed(),
            Page::Plugins => self.pl.any_failed(),
            Page::Settings => SETTINGS_SUBS.iter().any(|s| self.page_warn(*s, st)),
            _ => false,
        }
    }

    /// Trang "Cai dat bot": hang tab con + noi dung trang cu tuong ung
    pub(super) fn page_settings(&mut self, ui: &mut egui::Ui, st: &daemon::UiState) {
        if !is_sub(self.set_sub) {
            self.set_sub = Page::Zalo;
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for p in SETTINGS_SUBS {
                let warn = self.page_warn(p, st);
                let txt = if warn { format!("{}  ●", p.label()) } else { p.label().to_string() };
                let on = self.set_sub == p;
                if skin() {
                    // tab kieu HUD: chu in hoa gian, muc dang chon = vien + vach accent duoi (khong to dac)
                    let rt = RichText::new(txt.to_uppercase()).family(hudf()).extra_letter_spacing(1.8).color(if on { tok::text() } else { tok::mute() });
                    let r = ui.add(egui::Button::new(rt).fill(if on { tok::active() } else { Color32::TRANSPARENT }).stroke(egui::Stroke::new(1.0, if on { tok::line(220) } else { tok::line(60) })).corner_radius(1.0));
                    if on {
                        ui.painter().rect_filled(egui::Rect::from_min_max(egui::pos2(r.rect.left(), r.rect.bottom() - 2.0), r.rect.right_bottom()), 0.0, tok::acc());
                    }
                    if r.on_hover_text(p.subtitle()).clicked() {
                        self.set_sub = p;
                    }
                    continue;
                }
                let mut rt = RichText::new(txt);
                if on {
                    rt = rt.family(bold());
                }
                if ui.add(egui::Button::selectable(on, rt)).on_hover_text(p.subtitle()).clicked() {
                    self.set_sub = p;
                }
            }
        });
        ui.add_space(4.0);
        ui.separator();
        ui.label(RichText::new(self.set_sub.subtitle()).color(mute_c()));
        ui.add_space(8.0);
        let sub = self.set_sub;
        ui.push_id(("settings-sub", sub.label()), |ui| match sub {
            Page::Zalo => self.page_zalo(ui, st),
            Page::Telegram => self.page_telegram(ui),
            Page::Agents => self.page_agents(ui, st),
            Page::Persona => self.page_persona(ui),
            Page::Behavior => self.page_behavior(ui),
            Page::Windows => self.connections_ui(ui),
            _ => {}
        });
    }

    pub(super) fn restore_job(&self, ctx: &egui::Context, mode: u8) {
        let rs = Arc::clone(&self.rs);
        {
            let mut r = rs.lock().unwrap_or_else(|e| e.into_inner());
            if r.busy {
                return;
            }
            r.busy = true;
            r.started = true;
            if mode != 0 {
                r.log.clear();
            }
        }
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let cfg = Config::load().unwrap_or_default();
            let mut push = |l: String| {
                rs.lock().unwrap_or_else(|e| e.into_inner()).log.push(l);
                ctx.request_repaint();
            };
            let items = match mode {
                1 => crate::restore::install(&cfg, &mut push),
                2 => {
                    match crate::restore::backup(&cfg) {
                        Ok(d) => push(format!("✓ đã sao lưu vào {}", d.display())),
                        Err(e) => push(format!("✗ sao lưu lỗi: {e}")),
                    }
                    crate::restore::check(&cfg)
                }
                _ => crate::restore::check(&cfg),
            };
            let mut r = rs.lock().unwrap_or_else(|e| e.into_inner());
            r.items = items;
            r.busy = false;
            ctx.request_repaint();
        });
    }

    /// Tab "Khoi phuc": 1 click cai lai moi thu sau khi cai lai Windows / chuyen may
    pub(super) fn restore_ui(&mut self, ui: &mut egui::Ui) {
        if !self.rs.lock().unwrap_or_else(|e| e.into_inner()).started {
            self.restore_job(ui.ctx(), 0);
        }
        let (items, log, busy) = {
            let r = self.rs.lock().unwrap_or_else(|e| e.into_inner());
            (r.items.clone(), r.log.clone(), r.busy)
        };
        pv_sa(egui::ScrollArea::vertical().auto_shrink(false)).show(ui, |ui| {
            card(ui, "Khôi phục môi trường (cài lại Windows / chuyển máy)", |ui| {
                ui.label(RichText::new("Kiểm tra và tự cài những gì còn thiếu: Python, bộ công cụ Office, Git, Claude Desktop, Antigravity, agy, cấu hình Primary, tự chạy DCB. Chạy lại bao nhiêu lần cũng được, không xoá hay ghi đè dữ liệu đã có. Bộ cài đặt được sao lưu tự động lên NAS (thư mục setup, có KhoiPhuc.cmd để chép app về máy mới).").color(mute_c()));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(!busy, |ui| {
                        if ui.add(egui::Button::new(RichText::new("Khôi phục tất cả (1 click)").color(on_acc())).fill(bf(acc_c())).stroke(bs(acc_c()))).clicked() {
                            self.restore_job(ui.ctx(), 1);
                        }
                        if ui.button("Kiểm tra lại").clicked() {
                            self.restore_job(ui.ctx(), 0);
                        }
                        if ui.button("Sao lưu lên NAS ngay").clicked() {
                            self.restore_job(ui.ctx(), 2);
                        }
                    });
                });
                if busy {
                    ui.horizontal_wrapped(|ui| {
                        ui.spinner();
                        ui.label(RichText::new("đang chạy… (cài phần mềm có thể mất vài phút, Windows có thể hỏi quyền)").color(mute_c()));
                    });
                }
                ui.add_space(8.0);
                for it in &items {
                    use crate::restore::State;
                    let (mark, col) = match it.state {
                        State::Ok => ("✓", ok_c()),
                        State::Missing => ("✗", warn_c()),
                        State::Manual => ("☞", acc_c()),
                        State::Optional => ("·", mute_c()),
                    };
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(mark).color(col).size(fs(16.0)));
                        ui.label(RichText::new(it.name).family(egui::FontFamily::Name("bold".into())));
                        let d = match it.state {
                            State::Manual => format!("anh làm: {}", it.detail),
                            State::Missing => format!("thiếu — {}", it.detail),
                            _ => it.detail.clone(),
                        };
                        ui.label(RichText::new(d).color(if it.state == State::Ok || it.state == State::Optional { mute_c() } else { col }));
                    });
                }
                if !log.is_empty() {
                    ui.add_space(8.0);
                    ui.separator();
                    for l in &log {
                        ui.label(RichText::new(l).monospace().small());
                    }
                }
            });
        });
    }

    /// Tab "Ket noi": agent nao dang noi voi bot, an/hien cua so cua chung
    pub(super) fn connections_ui(&mut self, ui: &mut egui::Ui) {
        if self.conn_at.elapsed() > Duration::from_secs(2) {
            self.conn = crate::winhide::status();
            self.agy_jobs = crate::winhide::agy_jobs();
            self.conn_at = Instant::now();
        }
        let primary = match crate::state::primary() {
            crate::state::Primary::Armed => "đang thức chờ tin",
            crate::state::Primary::Busy => "đang xử lý việc",
            crate::state::Primary::Asleep => "đang ngủ (Antigravity trực thay)",
        };
        pv_sa(egui::ScrollArea::vertical().auto_shrink(false)).show(ui, |ui| {
            card(ui, "Agent đang kết nối với bot", |ui| {
                ui.label(RichText::new("Ẩn cửa sổ app agent khỏi màn hình, thanh taskbar và Alt+Tab để khỏi chuyển nhầm khi đang chơi game. App vẫn chạy ngầm và nhận việc bình thường. Bấm \"Hiện cửa sổ\" khi cần mở. Thoát hẳn DCB thì các cửa sổ tự hiện lại.").color(mute_c()));
                ui.add_space(8.0);
                let rows = self.conn.clone();
                for (id, name, running, vis, hid) in rows {
                    let hidden_on = self.cfg.hide_apps.iter().any(|a| a == id);
                    let mut st = if !running { "chưa chạy".to_string() } else if hidden_on { format!("đã ẩn ({hid} cửa sổ)") } else { format!("đang hiện ({vis} cửa sổ)") };
                    if id == "claude-desktop" && running {
                        st.push_str(&format!(" · Primary {primary}"));
                    }
                    if id == "antigravity" && self.agy_jobs > 0 {
                        st.push_str(&format!(" · {} việc đang chạy", self.agy_jobs));
                    }
                    let mut click = false;
                    row3(
                        ui,
                        |ui| {
                            let col = if running { ok_c() } else { mute_c() };
                            let (r, _) = ui.allocate_exact_size(egui::vec2(fs(16.0), fs(16.0)), egui::Sense::hover());
                            if skin() {
                                crate::hud::glow_dot(ui.painter(), r.center(), col, ui.input(|i| i.time));
                            } else {
                                ui.painter().circle_filled(r.center(), fs(4.0), col);
                            }
                            ui.label(RichText::new(name).family(bold()));
                        },
                        |ui| {
                            ui.label(RichText::new(&st).color(mute_c()));
                        },
                        |ui| {
                            // nhan ngan cho vua o (anh 16/12: chu bi chat); giai thich day du khi re chuot
                            click = wide_button(ui, if hidden_on { "Hiện cửa sổ" } else { "Ẩn cửa sổ" })
                                .on_hover_text(if hidden_on { "Hiện lại cửa sổ agent trên màn hình và Alt+Tab" } else { "Ẩn cửa sổ agent khỏi màn hình và Alt+Tab (agent vẫn chạy ngầm)" })
                                .clicked();
                        },
                    );
                    if click {
                        if let Ok(mut c) = Config::load() {
                            if hidden_on {
                                c.hide_apps.retain(|a| a != id);
                                let _ = c.save();
                                crate::winhide::restore(Some(id));
                            } else {
                                c.hide_apps.push(id.to_string());
                                let _ = c.save();
                                crate::winhide::enforce(&c.hide_apps);
                            }
                            self.cfg = c;
                            self.conn_at = Instant::now() - Duration::from_secs(60);
                        }
                    }
                    ui.add_space(fs(4.0));
                }
                row3(
                    ui,
                    |ui| {
                        let (r, _) = ui.allocate_exact_size(egui::vec2(fs(16.0), fs(16.0)), egui::Sense::hover());
                        ui.painter().circle_stroke(r.center(), fs(4.0), egui::Stroke::new(1.0, mute_c()));
                        ui.label(RichText::new("Codex").family(bold()));
                    },
                    |ui| {
                        ui.label(RichText::new("chưa cài — tính sau").color(mute_c()));
                    },
                    |_| {},
                );
            });
        });
    }
}
