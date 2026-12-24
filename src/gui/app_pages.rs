//! Tách từ gui.rs (t113 P4: chia file lớn, không đổi hành vi).
#![allow(unused_imports)]
use super::*;

impl App {
    /// --preview: mo lan luot tung trang TRONG HUD -> data/state/preview/hud-<n>.png (+ layout-check-<n>.txt),
    /// cuoi cung HUD khong mo trang -> hud.png (+ layout-check.txt); xong thi thoat.
    /// (App cu da bo 19/12: khong con chup kieu cua so app, anh tung thay anh app cu trong bao cao)
    pub(super) fn preview_step(&mut self, ctx: &egui::Context) {
        // DCB_PREVIEW_PACE: de HUD tu hen nhip ve nhu ban that (do CPU/GPU/FPS); mac dinh ve lien tuc cho nhanh chup
        if std::env::var("DCB_PREVIEW_PACE").is_err() {
            ctx.request_repaint();
        }
        if self.pv_busy.load(Ordering::SeqCst) {
            return;
        }
        let n = ALL_PAGES.len();
        if self.pv_step > n {
            // DCB_PREVIEW_HOLD=<giay>: giu ban xem truoc (ngoai man hinh) them de kiem khung web tai trang
            let hold = std::env::var("DCB_PREVIEW_HOLD").ok().and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
            if ctx.input(|i| i.time) < hold {
                return;
            }
            self.quit.store(true, Ordering::SeqCst);
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if !self.hud_on {
            self.hud_on = true;
            self.pv_frames = 0;
            return;
        }
        let hud_step = self.pv_step == n;
        let page = ALL_PAGES[self.pv_step % n];
        if self.pv_frames == 0 {
            self.pv_t0 = Some(std::time::Instant::now());
            if !hud_step {
                self.hud.open = Some(crate::hud::HudPanel::Page(self.pv_step));
            } else if self.pv_step > 0 && std::env::var("DCB_PREVIEW_HUD_ONLY").is_err() {
                self.hud.open = None;
            }
        }
        self.pv_frames += 1;
        // Sao luu: DCB_PREVIEW_BKEDIT=1 (hoac =drive / =gdrive) mo khung them ban sao luu de chup
        if page == Page::Backup && !hud_step && self.bk.preview_edit() {
            self.pv_frames = 1;
            return;
        }
        // HUD: cho anh tai xong (RAM); DCB_PREVIEW_ZOOM=1 chup luc dang phong to anh
        let settled = self.pv_t0.is_some_and(|t| t.elapsed() >= std::time::Duration::from_millis(2500));
        if !settled || self.pv_frames < if hud_step { std::env::var("DCB_PREVIEW_AT").ok().and_then(|v| v.parse().ok()).unwrap_or(240) } else if page == Page::Backup { 150 } else { 120 } {
            if hud_step && self.pv_frames == 200 && std::env::var("DCB_PREVIEW_ZOOM").is_ok() {
                self.hud.preview_zoom();
            }
            if hud_step && self.pv_frames == 200 {
                if std::env::var("DCB_PREVIEW_DONE").is_ok() {
                    self.hud.preview_done();
                }
                if let Some(i) = std::env::var("DCB_PREVIEW_SEL").ok().and_then(|v| v.parse().ok()) {
                    self.hud.preview_select(i);
                }
            }
            return;
        }
        let dir = paths::state().join("preview");
        let _ = std::fs::create_dir_all(&dir);
        let out = if hud_step { dir.join("hud.png") } else { dir.join(format!("hud-{}.png", self.pv_step + 1)) };
        // tu kiem bo cuc (anh 14/12): chu/nut/o trong trang khong chong nhau, khong tran khung
        // HUD khong mo trang: khung trang vua dong con ve vai khung hinh (hoat canh dong) -> khong lay vung cu de kiem
        let work = if hud_step && self.hud.open.is_none() { None } else { self.pv_work };
        let rep = layout_check(ctx, work);
        let _ = std::fs::write(if hud_step { dir.join("layout-check.txt") } else { dir.join(format!("layout-check-{}.txt", self.pv_step + 1)) }, rep);
        self.pv_work = None;
        let busy = Arc::clone(&self.pv_busy);
        busy.store(true, Ordering::SeqCst);
        let c2 = ctx.clone();
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |img| {
            let [w, h] = img.resolution();
            let raw: Vec<u8> = img.pixels().iter().flat_map(|p| p.to_array()).collect();
            let _ = image::save_buffer(&out, &raw, w as u32, h as u32, image::ExtendedColorType::Rgba8);
            busy.store(false, Ordering::SeqCst);
            c2.request_repaint();
        })));
        self.pv_step += 1;
        self.pv_frames = 0;
    }

    pub(super) fn page_overview(&mut self, ui: &mut egui::Ui, st: &daemon::UiState) {
        let tg = crate::telegram::status();
        let has_tok = crate::telegram::token_file().exists();
        let ps = state::primary();
        // NAS: chi kiem 5 giay/lan (HUD ve lai 30 lan/giay, khong do o mang moi khung hinh)
        let brain_ok = {
            static C: std::sync::Mutex<Option<(Instant, bool)>> = std::sync::Mutex::new(None);
            let mut c = C.lock().unwrap_or_else(|e| e.into_inner());
            match *c {
                Some((t, v)) if t.elapsed() < Duration::from_secs(5) => v,
                _ => {
                    let v = brain::available(&self.cfg);
                    *c = Some((Instant::now(), v));
                    v
                }
            }
        };
        let n_agents = st.agents.iter().filter(|a| a.ready && self.cfg.allowed_agents.contains(&a.id)).count();
        let owner = match (&self.cfg.owner_uid, &self.cfg.owner_name) {
            (Some(_), n) => n.clone().unwrap_or_else(|| "đã ghép".into()),
            _ => "Chưa ghép".into(),
        };
        let tg_txt = if !has_tok {
            "Chưa bật".to_string()
        } else if self.cfg.telegram_owner_id.is_none() {
            "Chưa ghép tài khoản".to_string()
        } else if tg.username.is_empty() {
            if tg.state.is_empty() { "Đang kết nối…".to_string() } else { tg.state.clone() }
        } else {
            format!("@{} · {}", tg.username, if tg.state.is_empty() { "đang kết nối…" } else { tg.state.as_str() })
        };
        let tiles: Vec<(Page, &str, String, Option<bool>)> = vec![
            (Page::Zalo, "Zalo", st.zalo_state.clone(), Some(st.connected)),
            (Page::Zalo, "Nick chính của anh", owner, Some(self.cfg.owner_uid.is_some())),
            (Page::Telegram, "Telegram (dự phòng)", tg_txt, if has_tok { Some(tg.state == "Đã kết nối" && self.cfg.telegram_owner_id.is_some()) } else { None }),
            (Page::Agents, "Primary", ps.label().to_string(), Some(ps != state::Primary::Asleep && self.cfg.primary_session.is_some())),
            (Page::Agents, "Agent được dùng", if st.agents.is_empty() { "Đang dò…".into() } else { format!("{n_agents} agent") }, Some(n_agents > 0)),
            (Page::Restore, "Brain", self.cfg.brain_dir.display().to_string(), Some(brain_ok)),
        ];
        let mut go = None;
        pv_sa(egui::ScrollArea::vertical().auto_shrink(false)).show(ui, |ui| {
            let cols = if ui.available_width() > 860.0 { 3 } else { 2 };
            for row in tiles.chunks(cols) {
                ui.columns(cols, |c| {
                    for (i, (p, t, v, ok)) in row.iter().enumerate() {
                        if tile(&mut c[i], t, v, *ok) {
                            go = Some(*p);
                        }
                    }
                });
            }
            ui.add_space(4.0);
            let mut todo: Vec<(bool, String, Page)> = vec![];
            if !st.connected {
                todo.push((true, "Đăng nhập Zalo cho nick bot".into(), Page::Zalo));
            }
            if self.cfg.owner_uid.is_none() {
                todo.push((true, "Ghép nick Zalo chính của anh (chỉ nick này ra lệnh được)".into(), Page::Zalo));
            }
            if self.cfg.primary_session.is_none() {
                todo.push((true, "Dựng phiên Primary trong Claude Desktop (1 lần)".into(), Page::Agents));
            } else if ps == state::Primary::Asleep {
                todo.push((false, "Primary đang ngủ. Task đánh thức sẽ gọi dậy trong vòng 1 giờ; tin đến lúc này Antigravity trực thay.".into(), Page::Agents));
            }
            if !brain_ok {
                todo.push((true, format!("Không truy cập được Brain ({}). Kiểm tra ổ chứa Brain (ổ mạng / USB).", self.cfg.brain_dir.display()), Page::Restore));
            }
            if has_tok && self.cfg.telegram_owner_id.is_none() {
                todo.push((true, "Ghép tài khoản Telegram của anh".into(), Page::Telegram));
            } else if !has_tok {
                todo.push((false, "Tuỳ chọn: bật kênh dự phòng Telegram cho lúc riêng Zalo lỗi".into(), Page::Telegram));
            }
            card(ui, "Việc cần làm", |ui| {
                if todo.iter().all(|t| !t.0) {
                    ok_line(ui, "Bot đã sẵn sàng. Anh ra lệnh qua Zalo như bình thường.");
                }
                for (need, text, p) in &todo {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(if *need { "●" } else { "○" }).color(if *need { warn_c() } else { mute_c() }));
                        ui.label(RichText::new(text).color(if *need { text_c() } else { mute_c() }));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Mở").clicked() {
                                go = Some(*p);
                            }
                        });
                    });
                }
            });
            card(ui, "Group bot được đọc", |ui| {
                if self.cfg.groups_allowed.is_empty() {
                    ui.label(RichText::new("Chưa có. Nhắn /groups cho bot trên Zalo để chọn.").color(mute_c()));
                } else {
                    ui.horizontal_wrapped(|ui| {
                        for g in &self.cfg.groups_allowed {
                            egui::Frame::new().fill(hover_c()).corner_radius(10.0).inner_margin(egui::Margin::symmetric(10, 4)).show(ui, |ui| {
                                ui.label(&g.name);
                            });
                        }
                    });
                    ui.label(RichText::new(format!("Lưu lịch sử {} ngày. Đổi danh sách: nhắn /groups cho bot.", self.cfg.group_retention_days)).color(mute_c()).small());
                }
            });
        });
        if let Some(p) = go {
            self.tab = p;
        }
    }

    pub(super) fn page_zalo(&mut self, ui: &mut egui::Ui, st: &daemon::UiState) {
        pv_sa(egui::ScrollArea::vertical().auto_shrink(false)).show(ui, |ui| {
            let wide = ui.available_width() > 860.0;
            if wide {
                row_begin(ui, "zalo");
                ui.columns(2, |cols| {
                    self.zalo_login_card(&mut cols[0], st);
                    self.zalo_owner_card(&mut cols[1]);
                });
                row_end(ui);
            } else {
                self.zalo_login_card(ui, st);
                self.zalo_owner_card(ui);
            }
        });
    }

    pub(super) fn zalo_login_card(&mut self, ui: &mut egui::Ui, st: &daemon::UiState) {
        card(ui, "Đăng nhập nick bot", |ui| {

                        ui.horizontal_wrapped(|ui| {
                            ui.label(dot(st.connected));
                            ui.label(&st.zalo_state);
                        });
                        let mut ch = false;
                        frow(ui, "Số nick bot", |ui| {
                            ch = ui.add(egui::TextEdit::singleline(&mut self.phone).hint_text("vd 09xxxxxxxx").desired_width(ui.available_width())).changed();
                        });
                        if ch {
                            self.dirty = true;
                        }
                        let label = if st.connected { "Đăng nhập lại bằng mã QR" } else { "Đăng nhập bằng mã QR" };
                        if ui.add_enabled(!st.login_running && !self.sh.dry_run, egui::Button::new(RichText::new(label).color(on_acc())).fill(bf(acc_c())).stroke(bs(acc_c()))).clicked() {
                            if self.dirty {
                                let _ = self.save_settings();
                            }
                            self.sh.start_login();
                        }
                        if !st.login_status.is_empty() {
                            let bad = st.login_status.starts_with("Đăng nhập chưa xong");
                            ui.label(RichText::new(&st.login_status).color(if bad { warn_c() } else { mute_c() }));
                        }
                        if let Some((_, tex)) = &self.qr_tex {
                            ui.add(egui::Image::new(egui::load::SizedTexture::new(tex.id(), [240.0, 240.0])));
                        }
                        ui.label(RichText::new("Mở app Zalo CỦA SỐ BOT trên điện thoại → Quét mã QR → bấm Xác nhận. Không mở nick bot trên Zalo Web/PC ở nơi khác (bot sẽ bị ngắt kết nối).").color(mute_c()).small());
        });
    }

    pub(super) fn zalo_owner_card(&mut self, ui: &mut egui::Ui) {
        card(ui, "Nick chính của anh (whitelist)", |ui| {

                        match (&self.cfg.owner_uid, &self.cfg.owner_name) {
                            (Some(uid), name) => {
                                ui.horizontal_wrapped(|ui| {
                                    ok_line(ui, "Đã ghép:");
                                    ui.label(name.clone().unwrap_or_default());
                                    ui.label(RichText::new(format!("(UID {uid})")).color(mute_c()).small());
                                });
                            }
                            _ => {
                                ui.label(RichText::new("Chưa ghép nick chính.").color(warn_c()));
                            }
                        }
                        if ui.add_enabled(self.cfg.owner_uid.is_none(), egui::Button::new("Tạo mã ghép 6 số")).clicked() {
                            daemon::new_pair_code();
                        }
                        if let Some((code, left)) = daemon::current_pair() {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(code.chars().map(|c| format!("{c} ")).collect::<String>()).monospace().size(fs(30.0)).strong());
                                ui.label(RichText::new(format!("còn {}:{:02}", left / 60, left % 60)).color(mute_c()));
                            });
                        }
                        ui.label(RichText::new("Dùng nick Zalo chính nhắn đúng mã này cho nick bot. Mã dùng 1 lần, hết hạn sau 10 phút. Nick khác nhắn bot sẽ bị bỏ qua hoàn toàn.").color(mute_c()).small());
        });
    }

    /// Luu lua chon dong bo Messenger
    pub(super) fn set_msg_choice(&mut self, on: bool) {
        self.cfg.messenger_sync = Some(on);
        let r = Config::load().and_then(|mut c| {
            c.messenger_sync = Some(on);
            c.save()
        });
        if let Err(e) = r {
            self.msync_msg = Some((format!("Chưa lưu được lựa chọn: {e}"), true));
        }
        crate::daemon::log(&format!("Messenger: anh chọn {}", if on { "ĐỒNG BỘ tin nhắn" } else { "KHÔNG đồng bộ (bot chỉ đọc thông báo)" }));
    }

    /// Mo trang Messenger trong khung Facebook de anh nhap PIN
    pub(super) fn start_msync(&mut self) {
        if self.br.state(1).logged_in != Some(true) && !preview() {
            self.msync_msg = Some(("Facebook của bot chưa đăng nhập — đăng nhập trước rồi đồng bộ.".into(), true));
            return;
        }
        self.msg_ask = false;
        self.msync_msg = None;
        self.br.want = true;
        self.br.login = Some(1);
        self.br.active = 1;
        self.br.fb_nav("/messages/");
        self.msync = Some(MSync { started: std::time::Instant::now(), req: None, last_req: None, hits: 0, st: None });
        crate::daemon::log("Messenger: mở trang Messenger để anh nhập PIN (bot không nhập / đọc PIN)");
    }

    pub(super) fn stop_msync(&mut self, msg: &str, err: bool) {
        if self.msync.take().is_some() {
            self.br.fb_nav("/");
            if self.br.login == Some(1) {
                self.br.login = None;
            }
            self.msync_msg = Some((msg.into(), err));
            crate::daemon::log(&format!("Messenger: {msg}"));
        }
    }

    /// Theo doi trang Messenger: o PIN con hien? danh sach tin nhan da hien? (moi 2.5 giay, chi dem)
    pub(super) fn msync_tick(&mut self) {
        let Some(m) = self.msync.as_mut() else { return };
        if preview() {
            return;
        }
        if self.br.login != Some(1) {
            return self.stop_msync("Đã đóng khung — chưa đồng bộ Messenger.", false);
        }
        if m.started.elapsed().as_secs() > 15 * 60 {
            return self.stop_msync("Quá 15 phút chưa thấy danh sách tin nhắn — đã dừng đồng bộ. Anh bấm ô FACEBOOK để thử lại.", true);
        }
        if let Some(id) = m.req {
            let Some(r) = crate::fbweb::result(id) else { return };
            m.req = None;
            let Ok(v) = r else { return };
            let s = crate::fbweb::status_from(&v);
            m.hits = if crate::fbweb::looks_synced(&s) { m.hits + 1 } else { 0 };
            let (cp, done) = (s.checkpoint, m.hits >= 2);
            m.st = Some(s);
            if cp {
                crate::paths::log_line("security.log", "Facebook: thấy dấu hiệu checkpoint / khoá tài khoản — dừng mọi tính năng Facebook");
                return self.stop_msync("Facebook báo kiểm tra bảo mật / khoá tài khoản — đã DỪNG. Anh xử lý trong trình duyệt của anh trước.", true);
            }
            if done {
                crate::fbweb::set_synced(true);
                self.msg_synced = (true, Some(std::time::Instant::now()));
                self.stop_msync("MESSENGER: ĐÃ ĐỒNG BỘ.", false)
            }
        } else if m.last_req.is_none_or(|t| t.elapsed().as_millis() >= 2500) {
            m.last_req = Some(std::time::Instant::now());
            m.req = Some(crate::fbweb::submit("status", ""));
        }
    }

    /// "Dong bo tin nhan Messenger?" — Co / Khong (doi lai trong Hanh vi bot)
    pub(super) fn msg_ask_ui(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        ui.label(RichText::new("ĐỒNG BỘ TIN NHẮN MESSENGER?").family(bold()).size(fs(17.0)).color(acc_c()));
        ui.add_space(6.0);
        ui.label(RichText::new("CÓ: khung Facebook của bot mở trang Messenger để anh tự nhập mã PIN (tài khoản không có PIN thì đồng bộ luôn). Bot không nhập, không đọc, không lưu PIN. Đồng bộ xong khung tự đóng.").color(text_c()));
        ui.add_space(4.0);
        ui.label(RichText::new("KHÔNG: bot chỉ đọc số thông báo Facebook, không mở Messenger.").color(text_c()));
        ui.add_space(4.0);
        ui.label(RichText::new("Đổi lại sau trong trang Hành vi bot → Mạng xã hội. Chế độ bận (bot trả lời thay anh trên Facebook) cần Messenger đã đồng bộ.").color(mute_c()).size(fs(12.5)));
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let fill = ui.visuals().selection.bg_fill;
            if ui.add(egui::Button::new(RichText::new("CÓ — ĐỒNG BỘ").family(bold()).color(on_acc())).fill(fill)).clicked() {
                self.set_msg_choice(true);
                self.start_msync();
            }
            if ui.button(RichText::new("KHÔNG").family(bold())).clicked() {
                self.set_msg_choice(false);
                self.msg_ask = false;
                self.msync_msg = Some(("Đã ghi: bot chỉ đọc thông báo Facebook.".into(), false));
            }
            if ui.button(RichText::new("ĐỂ SAU").family(bold())).clicked() {
                self.msg_ask = false;
            }
        });
        if let Some((m, err)) = &self.msync_msg {
            ui.add_space(6.0);
            ui.label(RichText::new(m).color(if *err { warn_c() } else { mute_c() }));
        }
    }

    /// Khung lon Gmail / Facebook (mo tu o GMAIL tren HUD; khong con trang rieng)
    /// Khung GMAIL tren HUD: hop thu kieu HUD; khung web Google / Facebook chi hien khi anh dang nhap cho bot
    pub(super) fn web_panel(&mut self, ui: &mut egui::Ui) {
        if self.msg_ask && self.br.login.is_none() {
            return self.msg_ask_ui(ui);
        }
        if self.br.login.is_none() {
            if let Some((m, err)) = self.msync_msg.clone() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(m).family(bold()).color(if err { warn_c() } else { acc_c() }));
                    if ui.small_button("✕").clicked() {
                        self.msync_msg = None;
                    }
                });
            }
            self.mail_ui.ui(ui, &mut self.br);
            if web_on() {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
            }
            return;
        }
        if self.messenger_view && self.msync.is_none() {
            return self.messenger_ui(ui);
        }
        let states = self.br.states.lock().unwrap_or_else(|e| e.into_inner()).clone();
        ui.horizontal_wrapped(|ui| {
            // khung Google (gweb) dung chung dang nhap Gmail: khong can o dang nhap rieng
            for (i, site) in browser::SITES.iter().enumerate().filter(|(_, s)| s.key != "gweb") {
                let st = states.get(i).cloned().unwrap_or_default();
                let badge = match (st.logged_in, st.unread) {
                    (Some(false), _) => " · chưa đăng nhập".to_string(),
                    (_, Some(n)) if n > 0 => format!(" · {n} chưa đọc"),
                    (_, Some(_)) => " · 0 chưa đọc".to_string(),
                    _ => String::new(),
                };
                if ui.selectable_label(self.br.active == i, RichText::new(format!("{}{badge}", site.name)).family(bold())).clicked() {
                    self.br.active = i;
                    self.br.login = Some(i);
                }
                ui.add_space(6.0);
            }
            ui.separator();
            if ui.button("⟳ Tải lại").clicked() {
                self.br.reload();
            }
            if ui.button("⌂ Về trang chính").clicked() {
                self.br.home();
            }
            if ui.button(RichText::new("✓ XONG — VỀ HỘP THƯ").family(bold())).clicked() {
                self.br.login = None;
                self.br.refresh_inbox();
            }
        });
        if let Some(m) = &self.msync {
            let st = match &m.st {
                Some(s) if s.pin => "Đang chờ anh nhập mã PIN…".to_string(),
                Some(s) if s.convs > 0 => format!("Đã thấy danh sách tin nhắn ({} cuộc trò chuyện) — đang xác nhận…", s.convs),
                _ => "Đang mở Messenger…".to_string(),
            };
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("ĐỒNG BỘ MESSENGER").family(bold()).color(acc_c()));
                ui.label(RichText::new(st).color(text_c()));
                if ui.button(RichText::new("HUỶ ĐỒNG BỘ").family(bold())).clicked() {
                    self.stop_msync("Anh huỷ đồng bộ Messenger.", false);
                }
            });
            ui.label(RichText::new("Anh tự nhập mã PIN Messenger trong khung dưới (bot KHÔNG nhập, không đọc, không lưu PIN). Thấy danh sách tin nhắn là bot tự đóng khung.").color(mute_c()).size(fs(12.0)));
        } else {
            ui.label(RichText::new("ĐĂNG NHẬP CHO BOT: anh tự đăng nhập trong khung này (bot không nhập mật khẩu, không đọc cookie / token). Đăng nhập xong khung tự đóng. Không tải file về máy.").color(mute_c()).size(fs(12.0)));
        }
        ui.add_space(6.0);
        let r = ui.available_rect_before_wrap();
        let r = egui::Rect::from_min_max(r.min, egui::pos2(r.max.x, r.max.y.max(r.min.y + 120.0)));
        ui.allocate_rect(r, egui::Sense::hover());
        ui.painter().rect_filled(r, 6.0, card_c());
        let msg = if let Some(e) = &self.br.err {
            e.clone()
        } else if preview() {
            "Khung Gmail / Facebook hiển thị ở đây".into()
        } else {
            "Đang mở trang…".into()
        };
        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, msg, egui::FontId::proportional(fs(14.0)), mute_c());
        if web_on() {
            self.br.want = true;
            if !self.hud.modal() {
                self.br.show_at(r.shrink(1.0));
            }
            // dem chua doc + vi tri khung theo kip khi doi kich thuoc
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(400));
        }
    }

    /// Messenger trong HUD (anh 16/12/2026): anh tu doc, nhan, goi trong khung.
    /// Bot KHONG tu nhan / tu goi, mic / cam chi cap khi anh dang nhin khung nay hoac vua bam NHAN.
    pub(super) fn messenger_ui(&mut self, ui: &mut egui::Ui) {
        let st = self.br.state(1);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("MESSENGER").family(bold()).color(acc_c()));
            if st.logged_in == Some(false) {
                ui.label(RichText::new("· Facebook của bot đang đăng xuất — anh tự đăng nhập trong khung").color(warn_c()));
            }
            ui.add_space(8.0);
            if ui.button("Tin nhắn").clicked() {
                crate::fbweb::submit("nav", "/messages/");
            }
            if ui.button("⟳ Tải lại").clicked() {
                self.br.active = 1;
                self.br.reload();
            }
        });
        ui.label(RichText::new("Gọi thoại / video: anh tự bấm gọi hoặc NHẬN. Mic / cam chỉ mở khi anh đang xem khung này hoặc vừa bấm NHẬN; bot không tự nhận, không tự gọi, không đăng nhập thay anh.").color(mute_c()).size(fs(12.0)));
        ui.add_space(6.0);
        let r = ui.available_rect_before_wrap();
        let r = egui::Rect::from_min_max(r.min, egui::pos2(r.max.x, r.max.y.max(r.min.y + 120.0)));
        ui.allocate_rect(r, egui::Sense::hover());
        ui.painter().rect_filled(r, 0.0, card_c());
        let msg = if let Some(e) = &self.br.err { e.clone() } else if preview() { "Khung Messenger hiển thị ở đây".into() } else { "Đang mở Messenger…".into() };
        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, msg, egui::FontId::proportional(fs(14.0)), mute_c());
        if web_on() {
            self.br.want = true;
            if !self.hud.modal() {
                self.br.show_at(r.shrink(1.0));
            }
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(400));
        }
    }

    pub(super) fn page_camera(&mut self, ui: &mut egui::Ui) {
        pv_sa(egui::ScrollArea::vertical().auto_shrink(false)).show(ui, |ui| {
            card(ui, "Canh phòng bằng webcam", |ui| {
                let s = crate::sentry::load();
                ui.horizontal_wrapped(|ui| {
                    ui.label(dot(s.on));
                    ui.label(if s.on {
                        format!("Đang canh từ {} · {} lần báo động{}", chrono::DateTime::from_timestamp_millis(s.since_ms).map(|t| t.with_timezone(&chrono::Local).format("%H:%M").to_string()).unwrap_or_default(), s.alerts.len(), if s.cam.is_empty() { String::new() } else { format!(" · {}", s.cam) })
                    } else {
                        "Đang tắt".to_string()
                    });
                });
                if !s.err.is_empty() && s.on {
                    ui.label(RichText::new(format!("⚠ {}", s.err)).color(warn_c()));
                }
                if ui.button(if s.on { "Tắt canh phòng" } else { "Bật canh phòng" }).clicked() && !preview() {
                    if s.on {
                        if let Some(rep) = crate::sentry::turn_off("nút trên máy (trang Canh phòng)") {
                            crate::busy::notify_owner(&format!("Canh phòng: ĐÃ TẮT TỪ MÁY lúc {}. {rep}", chrono::Local::now().format("%H:%M")));
                        }
                    } else if crate::sentry::turn_on(false, "nút trên máy (trang Canh phòng)", "app").is_ok() {
                        crate::busy::notify_owner(&format!("Canh phòng: đã bật từ máy lúc {}. 15 giây nữa em bắt đầu canh bằng webcam.", chrono::Local::now().format("%H:%M")));
                    }
                }
                ui.label(RichText::new("Có chuyển động: gửi ngay 3 ảnh + clip 10 giây về Zalo (Telegram dự phòng), lưu trên máy và chép lên NAS. Bật/tắt từ máy luôn báo anh qua Zalo. Anh nhắn \"bật canh phòng\" / \"tắt canh phòng\" cũng được.").color(mute_c()).small());
            });
            // giong canh bao (anh 15/12/2026)
            card(ui, "Giọng cảnh báo khi báo động", |ui| {
                if self.sv_edit.is_none() {
                    let c = Config::load().unwrap_or_default();
                    self.sv_edit = Some((c.sentry_voice, crate::sentry_voice::text(&c)));
                }
                let (on, txt) = self.sv_edit.as_mut().expect("sv_edit");
                ui.checkbox(on, "Có chuyển động thì loa máy đọc to câu dưới đây (đọc 3 lần, tối đa 30 giây)");
                ui.add(egui::TextEdit::multiline(txt).desired_rows(2).desired_width(f32::INFINITY));
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Lưu").clicked() && !preview() {
                        let (on, txt) = self.sv_edit.clone().expect("sv_edit");
                        self.sv_msg = match Config::load().and_then(|mut c| {
                            c.sentry_voice = on;
                            c.sentry_voice_text = if txt.trim() == crate::sentry_voice::DEFAULT_TEXT { String::new() } else { txt.trim().to_string() };
                            c.save()
                        }) {
                            Ok(()) => "Đã lưu. Đổi câu thì lần bật canh phòng tới em tạo lại giọng đọc.".into(),
                            Err(e) => format!("Lỗi lưu: {e:#}"),
                        };
                    }
                    if ui.button("Câu mặc định").clicked() {
                        if let Some(e) = self.sv_edit.as_mut() {
                            e.1 = crate::sentry_voice::DEFAULT_TEXT.into();
                        }
                    }
                    if ui.button("Nghe thử").on_hover_text("Đọc 1 lần câu đã lưu, giữ nguyên âm lượng").clicked() && !preview() {
                        crate::sentry_voice::test_play();
                        self.sv_msg = "Đang đọc thử (lần đầu cần vài giây để tạo giọng)…".into();
                    }
                    if crate::sentry_voice::is_speaking() && ui.button("Tắt giọng").clicked() {
                        crate::sentry_voice::silence("nút trên HUD (trang Canh phòng)");
                    }
                });
                if !self.sv_msg.is_empty() {
                    ui.label(RichText::new(&self.sv_msg).color(mute_c()).small());
                }
                ui.label(RichText::new("Chỉ cho canh phòng bằng webcam. Báo động thật: máy đang tắt tiếng thì tạm bật tiếng và chỉnh loa lên ít nhất 85%, đọc xong trả về như cũ. Tối thiểu 1 phút mới đọc lại. Tắt ngay: nút SENTRY trên HUD, nút TẮT GIỌNG trong cửa sổ canh phòng, hoặc tắt canh phòng.").color(mute_c()).small());
            });
            card(ui, "Cửa sổ xem", |ui| {
                ui.horizontal_wrapped(|ui| {
                    {
                        let (kind, lbl, tip) = ("sentry", "Mở cửa sổ canh phòng (webcam)", "Webcam trực tiếp + ô đang có chuyển động; canh phòng tắt thì chỉ xem, không báo động");
                        let open = crate::gui::views::is_open(kind);
                        if ui.add_enabled(!open, egui::Button::new(if open { format!("{lbl} (đang mở)") } else { lbl.to_string() })).on_hover_text(tip).clicked() && !preview() {
                            if let Err(e) = crate::gui::views::launch(kind, false) {
                                self.ez_view_err = e.to_string();
                            }
                        }
                    }
                });
                if !self.ez_view_err.is_empty() {
                    ui.label(RichText::new(&self.ez_view_err).color(warn_c()));
                }
                ui.label(RichText::new("Cửa sổ riêng, đóng là tắt webcam. Mở cửa sổ canh phòng là bật webcam (đèn webcam sáng).").color(mute_c()).small());
            });
        });
    }

    pub(super) fn page_telegram(&mut self, ui: &mut egui::Ui) {
        pv_sa(egui::ScrollArea::vertical().auto_shrink(false)).show(ui, |ui| {
            card(ui, "Kênh dự phòng Telegram", |ui| {

                        let st = crate::telegram::status();
                        let has_tok = crate::telegram::token_file().exists();
                        if has_tok {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(dot(st.state == "Đã kết nối"));
                                let bot = if st.username.is_empty() { String::new() } else { format!(" · bot @{}", st.username) };
                                ui.label(format!("{}{bot}", if st.state.is_empty() { "Đang kết nối…" } else { st.state.as_str() }));
                            });
                            const CONFIRM: &str = "Bấm \"Xoá token\" lần nữa để xác nhận. Xoá rồi Telegram ngừng nhận lệnh.";
                            if ui.small_button("Xoá token").clicked() {
                                if self.tg_msg == CONFIRM {
                                    crate::telegram::clear_token();
                                    self.tg_msg = "Đã xoá token.".into();
                                } else {
                                    self.tg_msg = CONFIRM.into();
                                }
                            }
                        } else {
                            ui.label(RichText::new("Chưa có token. Tạo bot bằng @BotFather trên Telegram rồi dán token vào đây.").color(mute_c()));
                            ui.horizontal(|ui| {
                                ui.add(egui::TextEdit::singleline(&mut self.tg_token_edit).password(true).hint_text("123456789:AA…").desired_width(fs(230.0)));
                                if ui.button("Lưu token").clicked() {
                                    match crate::telegram::save_token(&self.tg_token_edit) {
                                        Ok(()) => self.tg_msg = "Đã lưu token (mã hoá trên máy này).".into(),
                                        Err(e) => self.tg_msg = e.to_string(),
                                    }
                                    self.tg_token_edit.clear();
                                }
                            });
                        }
                        match (&self.cfg.telegram_owner_id, &self.cfg.telegram_owner_name) {
                            (Some(_), name) => {
                                ui.horizontal_wrapped(|ui| {
                                    ok_line(ui, "Đã ghép Telegram:");
                                    ui.label(name.clone().unwrap_or_default());
                                });
                            }
                            _ => {
                                let can = has_tok && self.cfg.owner_uid.is_some();
                                if ui.add_enabled(can, egui::Button::new("Tạo mã ghép Telegram")).clicked() {
                                    crate::telegram::new_pair_code();
                                }
                                if let Some((code, left)) = crate::telegram::current_pair() {
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(code.chars().map(|c| format!("{c} ")).collect::<String>()).monospace().size(fs(30.0)).strong());
                                        ui.label(RichText::new(format!("còn {}:{:02}", left / 60, left % 60)).color(mute_c()));
                                    });
                                    ui.label(RichText::new(format!("Trên Telegram mở bot{}, nhắn: /start {code}", if st.username.is_empty() { String::new() } else { format!(" @{}", st.username) })).color(mute_c()).small());
                                }
                            }
                        }
                        if !self.tg_msg.is_empty() {
                            ui.label(RichText::new(&self.tg_msg).color(mute_c()).small());
                        }
                        ui.label(RichText::new("Chỉ tài khoản Telegram đã ghép mới ra lệnh được. Mất Internet hoàn toàn thì Telegram cũng không dùng được — chỉ giúp khi riêng Zalo lỗi.").color(mute_c()).small());
            });
            let done = crate::telegram::token_file().exists() && self.cfg.telegram_owner_id.is_some();
            card(ui, if done { "" } else { "Cách bật" }, |ui| {
                let steps = |ui: &mut egui::Ui| for (i, t) in [
                    "Trên Telegram mở @BotFather, gửi /newbot, đặt tên và username kết thúc bằng \"bot\". BotFather gửi lại token.",
                    "Dán token vào ô ở trên rồi bấm Lưu token. Không gửi token qua chat cho ai.",
                    "Bấm Tạo mã ghép Telegram, rồi trên Telegram nhắn cho bot: /start và đủ 6 số.",
                    "Tạo lại két sao lưu (trang Sao lưu & khôi phục) để token có trong bản sao lưu.",
                ]
                .iter()
                .enumerate()
                {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(format!("{}.", i + 1)).family(bold()).color(acc_c()));
                        ui.label(*t);
                    });
                };
                if done {
                    ui.collapsing("Cách bật lại từ đầu", steps);
                } else {
                    steps(ui);
                }
            });
        });
    }

    pub(super) fn page_agents(&mut self, ui: &mut egui::Ui, st: &daemon::UiState) {
        pv_sa(egui::ScrollArea::vertical().auto_shrink(false)).show(ui, |ui| {
            card(ui, "Agent được dùng", |ui| {

                    ui.label(RichText::new("AgentBot dùng các app đã đăng nhập sẵn trong máy, không đăng nhập hộ. Tick để cho phép, chọn 1 agent làm Primary (nhận lệnh từ Zalo và tự giao việc).").color(mute_c()));
                    egui::Grid::new("agents").num_columns(4).spacing([24.0, 10.0]).striped(true).show(ui, |ui| {
                        ui.label(RichText::new("Cho phép").strong());
                        ui.label(RichText::new("Primary").strong());
                        ui.label(RichText::new("Agent").strong());
                        ui.label(RichText::new("Tình trạng").strong());
                        ui.end_row();
                        if st.agents.is_empty() {
                            ui.label(RichText::new("Đang dò…").color(mute_c()));
                            ui.end_row();
                        }
                        for a in &st.agents {
                            let mut on = self.allowed.contains(&a.id);
                            if ui.add_enabled(a.ready, egui::Checkbox::without_text(&mut on)).changed() {
                                self.dirty = true;
                                if on {
                                    self.allowed.push(a.id.clone());
                                } else {
                                    self.allowed.retain(|x| x != &a.id);
                                }
                            }
                            let can_primary = a.ready && a.id != "codex";
                            if ui.add_enabled(can_primary, egui::RadioButton::new(self.primary == a.id, "")).clicked() {
                                self.primary = a.id.clone();
                                self.dirty = true;
                                if !self.allowed.contains(&a.id) {
                                    self.allowed.push(a.id.clone());
                                }
                            }
                            ui.label(&a.name);
                            ui.label(RichText::new(&a.note).color(if a.ready { ok_c() } else { mute_c() }));
                            ui.end_row();
                        }
                    });
                    ui.horizontal(|ui| {
                        if ui.add(egui::Button::new(RichText::new("Lưu").color(on_acc())).fill(bf(acc_c())).stroke(bs(acc_c()))).clicked() {
                            self.save_msg = match self.save_settings() {
                                Ok(()) => "Đã lưu.".into(),
                                Err(e) => format!("Lỗi: {e}"),
                            };
                        }
                        if ui.button("Dò lại").clicked() {
                            let sh = Arc::clone(&self.sh);
                            self.sh.handle.spawn(async move {
                                let a = agents::detect_and_cache().await;
                                sh.ui.lock().unwrap_or_else(|e| e.into_inner()).agents = a;
                            });
                            self.dirty = false;
                        }
                        if self.dirty {
                            ui.label(RichText::new("Có thay đổi chưa lưu").color(warn_c()));
                        } else if !self.save_msg.is_empty() {
                            ui.label(RichText::new(&self.save_msg).color(mute_c()));
                        }
                    });
                    let ps = state::primary();
                    let sess = match &self.cfg.primary_session { Some(s) => format!(" · phiên {s}"), None => " · chưa dựng phiên Primary (xem mục bên dưới)".into() };
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Trạng thái Primary:").color(mute_c()));
                        ui.label(dot(ps != state::Primary::Asleep));
                        ui.label(format!("{}{sess}", ps.label()));
                    });
            });
            let sess = self.cfg.primary_session.clone();
            card(ui, "Dựng phiên Primary trong Claude Desktop (1 lần)", |ui| {
                let setup = |ui: &mut egui::Ui, me: &mut Self| {

                    ui.label("Mở Claude Desktop, tạo phiên mới, tự dán đoạn dưới rồi gửi. Phải là anh gõ trong app thì app mới lưu đúng quyền cho phiên Primary và task đánh thức.");
                    let text = setup_text(&me.cfg);
                    let mut t = text.as_str();
                    ui.add(egui::TextEdit::multiline(&mut t).font(egui::TextStyle::Monospace).desired_width(f32::INFINITY).desired_rows(6));
                    ui.horizontal(|ui| {
                        if ui.add(egui::Button::new(RichText::new("Sao chép đoạn thiết lập").color(on_acc())).fill(bf(acc_c())).stroke(bs(acc_c()))).clicked() {
                            ui.ctx().copy_text(text.clone());
                            me.copied_at = Some(Instant::now());
                        }
                        if me.copied_at.is_some_and(|t| t.elapsed() < Duration::from_secs(4)) {
                            ok_line(ui, "Đã sao chép — dán (Ctrl+V) vào phiên mới trong Claude Desktop");
                        }
                    });
                };
                match sess {
                    Some(id) => {
                        ui.horizontal_wrapped(|ui| {
                            ok_line(ui, "Đã dựng phiên Primary");
                            ui.label(RichText::new(id).color(mute_c()).small());
                        });
                        ui.collapsing("Dựng lại (khi cài lại máy hoặc phiên Primary bị xoá)", |ui| setup(ui, self));
                    }
                    None => setup(ui, self),
                }
            });
        });
    }

    pub(super) fn page_persona(&mut self, ui: &mut egui::Ui) {
        pv_sa(egui::ScrollArea::vertical().auto_shrink(false)).show(ui, |ui| {
            card(ui, "", |ui| {

                    ui.label(RichText::new("Đặt tên và tính cách tuỳ ý. Lưu trong brain (brain\\PERSONA.md), có trong bản sao lưu. Trên Zalo cũng đổi được: /ten <tên>, /tinhcach <mô tả>, hoặc nói kiểu \"từ giờ nói chuyện vui hơn\".").color(mute_c()));
                    let mut ch = false;
                    frow(ui, "Tên bot", |ui| {
                        ch |= ui.add(egui::TextEdit::singleline(&mut self.name_edit).hint_text("DCB").desired_width(ui.available_width())).changed();
                    });
                    frow(ui, "Tính cách", |ui| {
                        ch |= ui.add(egui::TextEdit::multiline(&mut self.traits_edit).hint_text("mỗi dòng một ý").desired_width(ui.available_width()).desired_rows(10)).changed();
                    });
                    if ch {
                        self.persona_dirty = true;
                    }
                    frow(ui, "", |ui| {
                        if ui.add(egui::Button::new(RichText::new("Lưu tên và tính cách").color(on_acc())).fill(bf(acc_c())).stroke(bs(acc_c()))).clicked() {
                            self.persona_msg = match self.save_persona() {
                                Ok(()) => "Đã lưu.".into(),
                                Err(e) => format!("Lỗi: {e}"),
                            };
                        }
                        if ui.button("Về mặc định").clicked() {
                            let _ = crate::persona::reset_traits();
                            self.persona_dirty = false;
                            self.cfg_at = Instant::now() - Duration::from_secs(5);
                            self.persona_msg = "Đã về tính cách mặc định.".into();
                        }
                        if self.persona_dirty {
                            ui.label(RichText::new("Có thay đổi chưa lưu").color(warn_c()));
                        } else if !self.persona_msg.is_empty() {
                            ui.label(RichText::new(&self.persona_msg).color(mute_c()));
                        }
                    });
            });
            card(ui, "Kỹ năng đã luyện", |ui| {
                ui.label(RichText::new("Việc bot đã làm thành thạo. Bot tự ghi thêm khi luyện được việc mới; anh muốn sửa thì nhắn bot trên Zalo.").color(mute_c()));
                ui.add_space(4.0);
                if self.skills.is_empty() {
                    ui.label(RichText::new("(chưa có)").color(mute_c()));
                }
                for l in self.skills.lines().filter(|l| !l.trim().is_empty()) {
                    let l = l.trim().trim_start_matches('-').trim();
                    let (topic, rest) = match l.find([':', '—']) {
                        Some(i) => (&l[..i], l[i..].trim_start_matches([':', '—']).trim()),
                        None => (l, ""),
                    };
                    ui.horizontal_wrapped(|ui| {
                        ok_line(ui, "");
                        ui.label(RichText::new(topic.trim()).family(bold()));
                        if !rest.is_empty() {
                            ui.label(RichText::new(rest).color(mute_c()));
                        }
                    });
                }
            });
            card(ui, "Bot đã học được anh thích", |ui| {
                if self.learned.is_empty() {
                    ui.label(RichText::new("(chưa có)").color(mute_c()));
                } else {
                    ui.label(RichText::new(&self.learned).color(mute_c()));
                }
            });
        });
    }

    pub(super) fn page_behavior(&mut self, ui: &mut egui::Ui) {
        let base = &self.beh_base;
        self.beh_dirty = serde_json::to_string(&self.beh).ok() != serde_json::to_string(base).ok() || self.swear_text != base.swear_replies.join("\n") || self.rude_text != base.rude_replies.join("\n");
        ui.horizontal(|ui| {
            if ui.add_enabled(self.beh_dirty, egui::Button::new(RichText::new("Lưu thay đổi").color(on_acc())).fill(bf(acc_c())).stroke(bs(acc_c()))).clicked() {
                self.beh_msg = match self.save_behavior() {
                    Ok(()) => "✓ Đã lưu. Bot dùng cài đặt mới ngay.".into(),
                    Err(e) => format!("Lỗi: {e}"),
                };
            }
            if ui.add_enabled(self.beh_dirty, egui::Button::new("Huỷ thay đổi")).clicked() {
                let c = self.beh_base.clone();
                self.reset_behavior(&c);
                self.beh_msg.clear();
            }
            if self.beh_dirty {
                ui.label(RichText::new("Có thay đổi chưa lưu").color(warn_c()));
            } else if !self.beh_msg.is_empty() {
                ui.label(RichText::new(&self.beh_msg).color(mute_c()));
            }
        });
        ui.add_space(8.0);
        let mut msg_choice: Option<bool> = None;
        pv_sa(egui::ScrollArea::vertical().auto_shrink(false)).show(ui, |ui| {
            let b = &mut self.beh;
            card(ui, "Phản hồi tin của anh", |ui| {
                ui.horizontal(|ui| {
                    ui.label("Thả reaction ngay khi nhận tin");
                    let reacts = [("off", "Tắt"), ("ok", "OK"), ("like", "Thích"), ("heart", "Tim"), ("haha", "Haha"), ("thanks", "Cảm ơn")];
                    let cur = reacts.iter().find(|r| r.0 == b.ack_react).map(|r| r.1).unwrap_or(b.ack_react.as_str()).to_string();
                    egui::ComboBox::from_id_salt("ack").selected_text(cur).show_ui(ui, |ui| {
                        for (v, l) in reacts {
                            ui.selectable_value(&mut b.ack_react, v.to_string(), l);
                        }
                    });
                });
                ui.checkbox(&mut b.typing, "Hiện \"đang soạn tin…\" khi Primary đang xử lý");
                ui.checkbox(&mut b.forward_dms, "Chuyển cho anh tin riêng người khác nhắn cho nick bot");
                ui.checkbox(&mut b.zalo_reminder, "Tạo thêm \"Nhắc hẹn\" của Zalo cho mỗi lịch (báo thức bằng tin nhắn vẫn chạy)");
            });
            card(ui, "Màu HUD", |ui| {
                ui.checkbox(&mut b.hud_rgb, "Lúc rảnh: màu HUD tự chuyển dần theo vòng RGB (chậm, không chớp)");
                ui.label(RichText::new("Tắt thì lúc rảnh HUD giữ màu xanh. Khi đang làm việc HUD luôn đỏ, việc hệ thống (sao lưu…) luôn vàng — toàn bộ HUD đổi theo.").color(mute_c()).small());
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    // T137V5B: doi ten Sharingan -> FOCUS MODE; khoa luu giu nguyen
                    ui.label("FOCUS MODE (mắt khi làm việc lâu):");
                    for (v, t) in [("sharingan", "Đỏ"), ("goc", "Vàng"), ("tat", "Tắt")] {
                        let on = crate::hud::oculus::DeepStyle::parse(&b.hud_eye_style).key() == v;
                        if ui.selectable_label(on, t).clicked() {
                            b.hud_eye_style = v.to_string();
                        }
                    }
                });
                ui.label(RichText::new("Lúc thường mắt luôn xanh. Chỉ khi có việc chạy từ 8 giây trở lên mắt mới vào FOCUS MODE; xong việc tự về xanh. Nút FOCUS MODE ở thanh dưới HUD giữ chế độ này.").color(mute_c()).small());
                ui.checkbox(&mut b.hud_eye_overlay, "Mắt sống trên desktop (góc phải dưới; ra giữa khi nghe / làm việc / nói)");
                ui.label(RichText::new("Không lấy focus, chuột bấm xuyên qua, tự ẩn khi có game / phim toàn màn hình. Bấm vào mắt để mở HUD.").color(mute_c()).small());
            });
            card(ui, "Thời tiết trên HUD", |ui| {
                if let Some(r) = self.wx_geo.lock().unwrap_or_else(|e| e.into_inner()).take() {
                    self.wx_busy = false;
                    match r {
                        Ok(p) => {
                            self.wx_note = format!("✓ {}{} · {:.4}, {:.4}", p.name, if p.region.is_empty() { String::new() } else { format!(" ({})", p.region) }, p.lat, p.lon);
                            b.weather_city = p.name;
                            b.weather_lat = Some(p.lat);
                            b.weather_lon = Some(p.lon);
                        }
                        Err(e) => self.wx_note = format!("Lỗi: {e}"),
                    }
                }
                if self.wx_busy {
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
                }
                ui.label(RichText::new("Hiện ở góc trên HUD (Open-Meteo, miễn phí). Nhập tên thành phố rồi bấm Tìm để lấy toạ độ. Để trống thì HUD ghi \"chưa chọn thành phố\" và không lấy thời tiết.").color(mute_c()));
                frow(ui, "Thành phố", |ui| {
                    let bw = 64.0;
                    let w = (ui.available_width() - 2.0 * (bw + ui.spacing().item_spacing.x)).max(120.0);
                    if ui.add(egui::TextEdit::singleline(&mut b.weather_city).hint_text("vd Hà Nội, Đà Nẵng, Tokyo").desired_width(w)).changed() {
                        b.weather_lat = None;
                        b.weather_lon = None;
                    }
                    let can = !self.wx_busy && !b.weather_city.trim().is_empty();
                    if ui.add_enabled(can, egui::Button::new(if self.wx_busy { "Đang tìm…" } else { "Tìm" }).min_size(egui::vec2(bw, 0.0))).clicked() {
                        self.wx_busy = true;
                        self.wx_note.clear();
                        let slot = Arc::clone(&self.wx_geo);
                        let name = b.weather_city.clone();
                        std::thread::spawn(move || {
                            let r = wx_geocode(&name);
                            *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(r);
                        });
                    }
                    if ui.add(egui::Button::new("Tắt").min_size(egui::vec2(bw, 0.0))).clicked() {
                        b.weather_city.clear();
                        b.weather_lat = None;
                        b.weather_lon = None;
                        self.wx_note.clear();
                    }
                });
                frow(ui, "Toạ độ", |ui| {
                    let t = match (b.weather_lat, b.weather_lon) {
                        (Some(a), Some(o)) => format!("{a:.4}, {o:.4}"),
                        _ if b.weather_city.trim().is_empty() => "—".to_string(),
                        _ => "chưa có — bấm Tìm".to_string(),
                    };
                    ui.label(t);
                });
                frow(ui, "Đơn vị", |ui| {
                    ui.radio_value(&mut b.weather_units, "metric".to_string(), "°C, km/h");
                    ui.radio_value(&mut b.weather_units, "imperial".to_string(), "°F, mph");
                });
                if !self.wx_note.is_empty() {
                    frow(ui, "", |ui| {
                        ui.label(RichText::new(&self.wx_note).color(mute_c()));
                    });
                }
            });
            card(ui, "Mạng xã hội", |ui| {
                let cur = self.cfg.messenger_sync;
                let mut on = cur == Some(true);
                if ui.checkbox(&mut on, "Đồng bộ tin nhắn Messenger trong khung Facebook của bot").changed() {
                    msg_choice = Some(on);
                }
                let st = match (cur, crate::fbweb::synced()) {
                    (None, _) => "Chưa chọn — HUD sẽ hỏi khi anh bấm ô FACEBOOK.".to_string(),
                    (Some(false), _) => "Tắt: bot chỉ đọc số thông báo Facebook.".to_string(),
                    (Some(true), Some(at)) => format!("MESSENGER: ĐÃ ĐỒNG BỘ (lúc {at})."),
                    (Some(true), None) => "Bật nhưng chưa đồng bộ — bấm ô FACEBOOK trên HUD để anh nhập PIN.".to_string(),
                };
                ui.label(RichText::new(st).color(mute_c()));
            });
            card(ui, "Báo thức", |ui| {
                ui.label(RichText::new("Khi đến giờ hẹn, bot nhắn liên tục cho tới khi anh trả lời.").color(mute_c()));
                egui::Grid::new("alarm").num_columns(2).spacing([16.0, 10.0]).show(ui, |ui| {
                    ui.label("Giai đoạn đầu: nhắn mỗi");
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut b.alarm_fast_secs).range(10..=3600).suffix(" giây"));
                        ui.label("trong");
                        ui.add(egui::DragValue::new(&mut b.alarm_fast_minutes).range(0..=240).suffix(" phút"));
                    });
                    ui.end_row();
                    ui.label("Sau đó: nhắn mỗi");
                    ui.add(egui::DragValue::new(&mut b.alarm_slow_secs).range(10..=3600).suffix(" giây"));
                    ui.end_row();
                    ui.label("Dừng hẳn sau");
                    ui.add(egui::DragValue::new(&mut b.alarm_max_minutes).range(1..=1440).suffix(" phút"));
                    ui.end_row();
                });
            });
            card(ui, "Trong group", |ui| {
                ui.horizontal(|ui| {
                    ui.label("Giữ lịch sử group để tóm tắt");
                    ui.add(egui::DragValue::new(&mut b.group_retention_days).range(1..=365).suffix(" ngày"));
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label("Người lạ tag bot từ lần thứ");
                    ui.add(egui::DragValue::new(&mut b.rude_after_tags).range(0..=50));
                    ui.label(RichText::new("(trong 30 phút) thì bot chửi. 0 = không bao giờ chửi.").color(mute_c()));
                });
                ui.label(RichText::new("Câu chửi (mỗi dòng 1 câu, chọn ngẫu nhiên; {bot} = tên bot, {owner} = tên anh)").color(mute_c()).small());
                ui.add(egui::TextEdit::multiline(&mut self.rude_text).desired_width(f32::INFINITY).desired_rows(4));
                ui.add_space(4.0);
                ui.checkbox(&mut b.guest_in_groups, "Khách tra cứu tag bot trong group có anh: bot trả lời ngay trong group (chỉ tìm web, trừ chung lượt/ngày của khách)");
                ui.add_space(4.0);
                ui.checkbox(&mut b.group_swear_guard, "Người khác chửi bot trong group: thả reaction giận và trích dẫn nhắc nói năng đàng hoàng");
                ui.label(RichText::new("Câu đáp khi bị chửi (mỗi dòng 1 câu, mỗi lần chọn NGẪU NHIÊN 1 câu chưa dùng với người đó; dùng hết thì chỉ thả reaction, 30 phút sau làm lại). {bot} {owner} {owner_short}").color(mute_c()).small());
                ui.add(egui::TextEdit::multiline(&mut self.swear_text).desired_width(f32::INFINITY).desired_rows(4));
            });
            if self.vdev.as_ref().is_none_or(|v| v.2.elapsed() > Duration::from_secs(10)) {
                self.vdev = Some((crate::voice::input_devices(), crate::voice::output_devices(), Instant::now()));
            }
            let (ins, outs) = self.vdev.as_ref().map(|v| (v.0.clone(), v.1.clone())).unwrap_or_default();
            card(ui, "Giọng nói (Gemini)", |ui| {
                ui.label(RichText::new("Bot chỉ nói bằng giọng Gemini: tin thoại Zalo và nói chuyện trực tiếp trên máy (nút MIC trên HUD hoặc phím tắt). Gemini lỗi / hết hạn mức miễn phí thì gửi chữ thay. Gói miễn phí: Google được dùng nội dung để cải thiện sản phẩm — đừng nói mật khẩu hay chuyện riêng qua giọng.").color(mute_c()));
                frow(ui, "Giọng nói", |ui| {
                    let engines = [("", "Tắt"), ("gemini", "Giọng Gemini")];
                    let cur = engines.iter().find(|e| e.0 == b.voice_engine.trim()).map(|e| e.1).unwrap_or("Tắt").to_string();
                    egui::ComboBox::from_id_salt("voice").width(ui.available_width()).selected_text(cur).show_ui(ui, |ui| {
                        for (v, l) in engines {
                            ui.selectable_value(&mut b.voice_engine, v.to_string(), l);
                        }
                    });
                });
                frow(ui, "Giọng", |ui| {
                    let cur = if b.voice_name.trim().is_empty() { format!("{} (mặc định)", crate::voice::DEFAULT_VOICE) } else { b.voice_name.clone() };
                    egui::ComboBox::from_id_salt("voice-name").width(ui.available_width()).selected_text(cur).show_ui(ui, |ui| {
                        ui.selectable_value(&mut b.voice_name, String::new(), format!("{} (mặc định)", crate::voice::DEFAULT_VOICE));
                        for (n, d) in crate::voice::VOICES {
                            ui.selectable_value(&mut b.voice_name, n.to_string(), format!("{n} — {d}"));
                        }
                    });
                });
                frow(ui, "Tốc độ nói", |ui| {
                    let cur = crate::voice::SPEEDS.iter().find(|s| s.0 == b.voice_speed).map(|s| s.1).unwrap_or("Nhanh");
                    egui::ComboBox::from_id_salt("voice-speed").width(ui.available_width()).selected_text(cur).show_ui(ui, |ui| {
                        for (code, name, _, _) in crate::voice::SPEEDS {
                            ui.selectable_value(&mut b.voice_speed, code.to_string(), name);
                        }
                    });
                });
                frow(ui, "Micro", |ui| {
                    egui::ComboBox::from_id_salt("voice-mode").width(ui.available_width()).selected_text(if b.voice_mic_mode == "ptt" { "Giữ để nói (push-to-talk)" } else { "Bấm bật / bấm tắt (toggle)" }).show_ui(ui, |ui| {
                        ui.selectable_value(&mut b.voice_mic_mode, "toggle".to_string(), "Bấm bật / bấm tắt (toggle)");
                        ui.selectable_value(&mut b.voice_mic_mode, "ptt".to_string(), "Giữ để nói (push-to-talk)");
                    });
                });
                frow(ui, "Tra Google", |ui| {
                    ui.checkbox(&mut b.voice_live_search, "Cho giọng nói tra Google Search (gói miễn phí không cho — chỉ bật khi có gói trả phí)");
                });
                frow(ui, "Phím tắt", |ui| {
                    ui.add(egui::TextEdit::singleline(&mut b.voice_hotkey).hint_text(format!("{} (dùng được cả khi đang ở app khác)", crate::voice::DEFAULT_HOTKEY)).desired_width(ui.available_width()));
                });
                frow(ui, "Âm lượng giọng", |ui| {
                    ui.add(egui::Slider::new(&mut b.voice_volume, 0..=150).suffix("%").text("chỉ giọng bot, không đổi âm lượng Windows"));
                });
                frow(ui, "Phím dừng nói", |ui| {
                    ui.add(egui::TextEdit::singleline(&mut b.voice_stop_hotkey).hint_text(format!("{} (bot im ngay, việc nền vẫn chạy; Esc khi HUD đang trước)", crate::voice::DEFAULT_STOP_HOTKEY)).desired_width(ui.available_width()));
                });
                for (label, list, val) in [("Đầu vào (micro)", &ins, &mut b.voice_in), ("Đầu ra (loa)", &outs, &mut b.voice_out)] {
                    frow(ui, label, |ui| {
                        let missing = !val.is_empty() && !list.contains(val);
                        let cur = if val.is_empty() { "Mặc định của Windows".to_string() } else if missing { format!("{val} (đã rút — đang dùng mặc định)") } else { val.clone() };
                        egui::ComboBox::from_id_salt(("voice-dev", label)).width(ui.available_width()).selected_text(cur).show_ui(ui, |ui| {
                            ui.selectable_value(val, String::new(), "Mặc định của Windows");
                            for d in list {
                                ui.selectable_value(val, d.clone(), d);
                            }
                        });
                    });
                }
                let km = Arc::clone(&self.gem_key_msg);
                let set_msg = move |m: Option<(bool, String)>| *km.lock().unwrap_or_else(|e| e.into_inner()) = m;
                frow(ui, "Key Gemini", |ui| {
                    if crate::voice::has_key() {
                        ui.label(RichText::new("đã có (mã hoá trên máy)").color(ok_c()));
                        if ui.button("Kiểm lại").clicked() {
                            set_msg(Some((true, "Đang kiểm key với Google…".into())));
                            let (sm, c) = (set_msg.clone(), ui.ctx().clone());
                            std::thread::spawn(move || {
                                sm(Some(match crate::voice::check_key() {
                                    Ok(()) => (true, "✓ Key hợp lệ".into()),
                                    Err(e) => (false, format!("{e:#}")),
                                }));
                                c.request_repaint();
                            });
                        }
                        if ui.button("Xoá key").clicked() {
                            crate::voice::remove_key();
                            crate::voice::reload();
                            set_msg(Some((true, "Đã xoá key".into())));
                        }
                    } else {
                        let w = (ui.available_width() - fs(90.0)).max(fs(80.0));
                        let r = ui.add(egui::TextEdit::singleline(&mut self.gem_key_edit).password(true).hint_text("dán key từ aistudio.google.com").desired_width(w));
                        if r.changed() {
                            set_msg(None);
                        }
                        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if ui.button("Lưu key").clicked() || enter {
                            match crate::voice::save_key(&self.gem_key_edit) {
                                Ok(()) => {
                                    // chi xoa o khi da luu; roi kiem voi Google o nen
                                    self.gem_key_edit.clear();
                                    crate::voice::reload();
                                    set_msg(Some((true, "Đã lưu key — đang kiểm với Google…".into())));
                                    let (sm, c) = (set_msg.clone(), ui.ctx().clone());
                                    std::thread::spawn(move || {
                                        sm(Some(match crate::voice::check_key() {
                                            Ok(()) => (true, "✓ Đã lưu, key hợp lệ".into()),
                                            Err(e) => (false, format!("Đã lưu nhưng {e:#}")),
                                        }));
                                        c.request_repaint();
                                    });
                                }
                                Err(e) => set_msg(Some((false, format!("Chưa lưu: {e:#}")))),
                            }
                        }
                    }
                });
                if let Some((ok, m)) = self.gem_key_msg.lock().unwrap_or_else(|e| e.into_inner()).clone() {
                    if ok {
                        ok_line(ui, &m);
                    } else {
                        ui.label(RichText::new(m).color(warn_c()));
                    }
                }
                let n = crate::voice::state().note;
                if !n.is_empty() {
                    ui.label(RichText::new(n).color(warn_c()).small());
                }
            });
            card(ui, "Antigravity", |ui| {
                ui.label(RichText::new("Model Antigravity dùng cho từng vai trò. Để đúng tên model trong agy.").color(mute_c()));
                // cung cot nhan / o nhap voi the Giong noi (frow)
                for (label, val, hint) in [
                    ("Trực thay khi Primary ngủ", &mut b.fallback_model, ""),
                    ("Tra cứu / nghiên cứu", &mut b.researcher_model, ""),
                    ("Việc nhanh", &mut b.quick_model, ""),
                    ("Dự án (agy --project)", &mut b.agy_project, "để trống = không gắn dự án"),
                ] {
                    frow(ui, label, |ui| {
                        ui.add(egui::TextEdit::singleline(val).hint_text(hint).desired_width(ui.available_width()));
                    });
                }
            });
        });
        if let Some(on) = msg_choice {
            self.set_msg_choice(on);
            if on && crate::fbweb::synced().is_none() {
                self.msg_ask = false;
            }
        }
    }
}
