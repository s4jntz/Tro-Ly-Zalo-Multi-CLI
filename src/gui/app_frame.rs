//! Tách từ gui.rs (t113 P4: chia file lớn, không đổi hành vi).
#![allow(unused_imports)]
use super::*;

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        // T137: mat song tren desktop (cua so rieng, xuyen chuot, khong lay focus)
        crate::hud::set_eye_overlay_hidden(!self.cfg.hud_eye_overlay);
        if self.eye_ov.frame(ctx, self.hud_on, crate::hud::oculus::DeepStyle::parse(&self.cfg.hud_eye_style)) {
            self.show_req.store(true, Ordering::SeqCst);
        }
        // (thu nghiem) DCB_TICKLOG=1: ghi nhip vong cap nhat de kiem app con chay khi an xuong khay
        if std::env::var("DCB_TICKLOG").as_deref() == Ok("1") {
            static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let n = N.fetch_add(1, Ordering::Relaxed);
            if n.is_multiple_of(20) {
                let _ = std::fs::write(crate::paths::state().join("ticks.txt"), format!("{n} {}", chrono::Local::now().format("%H:%M:%S")));
            }
        }
        if preview() && std::env::var("DCB_PREVIEW_MAIL").is_ok() {
            // ban xem truoc: thu mau de kiem bo cuc o GMAIL / dong FACEBOOK
            self.mail_ui.preview_sample();
            let it = |f: &str, t: &str| (f.to_string(), t.to_string(), String::new());
            *crate::hud::WEB_MAIL.lock().unwrap_or_else(|e| e.into_inner()) = Some(crate::hud::MailInfo {
                checked: true,
                plugin: true,
                authed: Some(true),
                unread: "12".into(),
                items: vec![it("Ngân hàng ABC", "Sao kê tài khoản tháng 12/2026 — vui lòng kiểm tra"), it("Google", "Cảnh báo bảo mật: đăng nhập mới trên Windows"), it("Shopee", "Đơn hàng #2612 đang được giao")],
                snips: vec!["Kính gửi Quý khách, sao kê tháng 12 đã sẵn sàng…".into(); 3],
                links: vec![String::new(); 3],
                at: "22:50".into(),
                err: String::new(),
            });
            *crate::hud::WEB_FB.lock().unwrap_or_else(|e| e.into_inner()) = (Some(true), Some(3));
            let m = std::env::var("DCB_PREVIEW_MSG").ok().and_then(|x| x.parse().ok()).unwrap_or(3u8);
            crate::hud::WEB_MSG.store(m, Ordering::Relaxed);
            match std::env::var("DCB_PREVIEW_MAILPANE").unwrap_or_default().as_str() {
                "ask" => self.msg_ask = true,
                "msync" if self.msync.is_none() => {
                    self.br.login = Some(1);
                    self.br.active = 1;
                    self.msync = Some(MSync { started: std::time::Instant::now(), req: None, last_req: None, hits: 0, st: Some(crate::fbweb::Status { path: "/messages/".into(), pin: true, convs: 0, checkpoint: false }) });
                }
                _ => {}
            }
        }
        if web_on() {
            // khung trinh duyet: dat vi tri theo trang dang ve o khung hinh truoc; trang dong / hop xac nhan -> an
            if !self.br.want && !self.br.created() && browser::profile_dir().exists() && ctx.input(|i| i.time) > 20.0 {
                self.br.want = true; // anh da tung dang nhap: mo ngam de dem chua doc
            }
            // o MANG XA HOI: "gmail" = hop thu kieu HUD; "gmail-login" / "fb-login" = hien khung web de anh dang nhap cho bot
            // kiem thu cua phien dev (khong bao gio dat khi chay that): DCB_TEST_WEBOPEN=fb-login|fb-msg -> mo khung Facebook tren HUD 1 lan
            {
                static TEST_OPEN: AtomicBool = AtomicBool::new(false);
                if ctx.input(|i| i.time) > 8.0 && !TEST_OPEN.swap(true, Ordering::Relaxed) {
                    if let Ok(a) = std::env::var("DCB_TEST_WEBOPEN") {
                        *crate::hud::WEB_OPEN.lock().unwrap_or_else(|e| e.into_inner()) = Some(a);
                        self.hud.open = Some(crate::hud::HudPanel::Mail);
                    }
                }
            }
            if let Some(a) = crate::hud::WEB_OPEN.lock().unwrap_or_else(|e| e.into_inner()).take() {
                self.br.want = true;
                self.login_out = false;
                self.msg_ask = a == "fb-ask";
                self.messenger_view = a == "fb-msg" || a == "fb-call";
                self.br.login = match a.as_str() {
                    "gmail-login" => Some(0),
                    "fb-login" | "fb-msg" | "fb-call" => Some(1),
                    _ => None,
                };
                // o FACEBOOK: mo trang tin nhan (dang goi thi giu trang cuoc goi)
                if a == "fb-msg" && !crate::fbweb::CALL_PAGE.load(Ordering::SeqCst) {
                    crate::fbweb::submit("nav", "/messages/");
                }
                if a == "fb-sync" {
                    self.start_msync();
                }
            }
            // trang cuoc goi Messenger vua mo (anh nhan / tu bam goi): HUD dang mo thi hien khung Messenger
            if crate::fbweb::CALL_PAGE.swap(false, Ordering::SeqCst) && self.hud_on {
                self.hud.open = Some(crate::hud::HudPanel::Mail);
                self.br.login = Some(1);
                self.messenger_view = true;
            }
            // khung web chi hien khi khung GMAIL dang mo tren HUD
            if self.hud.open != Some(crate::hud::HudPanel::Mail) {
                self.br.login = None;
            }
            if self.br.login != Some(1) {
                self.messenger_view = false;
            }
            crate::hud::WEB_FB_VIEW.store(self.messenger_view, Ordering::Relaxed);
            if let Some(i) = self.br.login {
                match self.br.state(i).logged_in {
                    Some(false) => self.login_out = true,
                    // vua dang nhap xong -> dong khung web, ve hop thu
                    Some(true) if self.login_out => {
                        self.br.login = None;
                        self.login_out = false;
                        self.br.refresh_inbox();
                        crate::daemon::log(&format!("Trình duyệt: anh đã đăng nhập {} cho bot", browser::SITES[i].name));
                        // vua dang nhap Facebook: hoi anh co dong bo Messenger khong (neu chua chon)
                        if i == 1 && self.cfg.messenger_sync.is_none() {
                            self.msg_ask = true;
                        }
                    }
                    _ => {}
                }
            }
            self.msync_tick();
            self.br.sync(frame, ctx.pixels_per_point());
            // o GMAIL + dong FACEBOOK tren HUD lay tu khung web
            let g = self.br.state(0);
            let wm = self.br.mail.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let logged = g.logged_in == Some(true);
            let mi = crate::hud::MailInfo {
                checked: self.br.created(),
                plugin: true,
                authed: match g.logged_in {
                    Some(true) if wm.at.is_empty() => None,
                    x => x,
                },
                unread: wm.full.or(g.unread).filter(|_| logged).map(|n| n.to_string()).unwrap_or_default(),
                items: wm.rows.iter().map(|m| (m.from.clone(), m.subj.clone(), m.date.clone())).collect(),
                snips: wm.rows.iter().map(|m| m.snip.clone()).collect(),
                links: vec![],
                at: wm.at.clone(),
                // ban tin + danh sach tren trang deu khong doc duoc: bao ro, khong noi "khong co thu"
                err: if wm.full.is_none() && wm.rows.is_empty() && !wm.err.is_empty() { "chưa đọc được danh sách thư".into() } else { String::new() },
            };
            *crate::hud::WEB_MAIL.lock().unwrap_or_else(|e| e.into_inner()) = Some(mi);
            let f = self.br.state(1);
            *crate::hud::WEB_FB.lock().unwrap_or_else(|e| e.into_inner()) = (f.logged_in, f.unread);
            if self.msg_synced.1.is_none_or(|t| t.elapsed().as_secs() >= 5) {
                self.msg_synced = (crate::fbweb::synced().is_some(), Some(std::time::Instant::now()));
            }
            let m = match (self.cfg.messenger_sync, self.msg_synced.0) {
                (None, _) => 0,
                (Some(false), _) => 1,
                (Some(true), false) => 2,
                (Some(true), true) => 3,
            };
            crate::hud::WEB_MSG.store(m, Ordering::Relaxed);
        }
        // Dong cua so = thu xuong khay (tru khi chon Thoat)
        if ctx.input(|i| i.viewport().close_requested()) && !self.quit.load(Ordering::SeqCst) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if self.hud_on {
                self.set_hud(ctx, false);
            }
            set_want_visible(false);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
        let flag = show_flag();
        let from_flag = flag.exists() && std::fs::remove_file(&flag).is_ok();
        let want_show = self.show_req.swap(false, Ordering::SeqCst) || from_flag;
        if want_show {
            self.hide_frames = 0;
            set_want_visible(true);
            // anh tu mo (khay / shortcut / DCB.exe) trong luc HUD con cho game toan man hinh thoat de tu mo lai:
            // bo cho, mo HUD ngay. Khong thi cua so hien ra o trang thai khong-HUD, khong ve gi -> den xi (16/12 12:34).
            if let Some(sv) = self.hud_restore.take() {
                crate::daemon::log("HUD: anh tự mở trong lúc đang chờ game thoát → mở HUD ngay");
                if !preview() {
                    self.open_hud_from_hidden(ctx, Some(sv));
                }
            }
        }
        if self.hide_frames > 0 {
            self.hide_frames -= 1;
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
        // Bo han cua so app cu (anh chot 14/12/2026): cua so hien ra = HUD.
        // Khay, mo DCB.exe, shortcut, KhoiPhuc.cmd (--restore) deu vao HUD; dang khoi phuc vi tri HUD cu thi de restore_hud lo.
        if !preview() && !self.hud_on && self.hud_restore.is_none() && self.hide_frames == 0 && WANT_VISIBLE.load(Ordering::SeqCst) {
            if START_RESTORE.swap(false, Ordering::SeqCst) {
                if let Some(j) = ALL_PAGES.iter().position(|x| *x == Page::Restore) {
                    self.hud.open = Some(crate::hud::HudPanel::Page(j));
                }
            }
            if self.offscreen {
                let sv = self.hud_saved;
                self.open_hud_from_hidden(ctx, sv);
            } else {
                self.set_hud(ctx, true);
            }
        }
        if want_show {
            if self.offscreen {
                self.offscreen = false;
                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(120.0, 60.0)));
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        // HUD dang phu man kieu mem: anh bam vao (cua so co focus) -> chuyen sang toan man hinh that (de tren taskbar)
        if let Some((prev, false)) = self.soft_fs {
            if self.hud_on && ctx.input(|i| i.viewport().focused == Some(true)) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
                ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(true));
                self.soft_fs = Some((prev, true));
            }
        }
        if let Some((prev, t)) = self.focus_back {
            // 6 giay dau sau khi mo lai: Windows trao focus cho HUD thi tra ve ngay (anh dang choi game, cam pop up)
            if t.elapsed() > Duration::from_secs(6) {
                self.focus_back = None;
            } else {
                if crate::hud::give_focus_back(prev) {
                    crate::daemon::log("HUD: mở lại không giành focus (đã trả về cửa sổ anh đang dùng)");
                }
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }
        if !preview() {
            self.restore_hud(ctx);
            // HUD dang mo: nho man hinh dang dung (anh co the keo sang man khac)
            if self.hud_on && self.hud_check_at.elapsed() > Duration::from_secs(2) {
                self.hud_check_at = Instant::now();
                self.save_hud(ctx, true);
            }
        }
        // tu cap nhat trang thai, va de phat hien yeu cau "hien cua so" khi dang an
        ctx.request_repaint_after(Duration::from_millis(500));
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.refresh_cfg();
        let st = self.sh.ui.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let ctx = ui.ctx().clone();
        if self.shown_title != self.bot_name {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(self.bot_name.clone()));
            if let Some(t) = &self.tray {
                let _ = t.set_tooltip(Some(format!("{} — đang chạy", self.bot_name)));
            }
            self.shown_title = self.bot_name.clone();
        }

        // QR -> texture (chi tai lai khi ma doi)
        if st.login_running {
            if let Some(png) = &st.qr_png {
                if self.qr_tex.as_ref().map(|(v, _)| *v) != Some(st.qr_version) {
                    if let Ok(img) = image::load_from_memory_with_format(png, image::ImageFormat::Png) {
                        let rgba = img.to_rgba8();
                        let ci = egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw());
                        self.qr_tex = Some((st.qr_version, ctx.load_texture("qr", ci, egui::TextureOptions::NEAREST)));
                    }
                }
            }
        } else {
            self.qr_tex = None;
        }

        // (app cu da bo 19/12: khong con che do sang/toi; trang luon ve bang mau HUD)

        // ---- HUD toan man hinh (chi khi anh bam nut / F11 luc cua so dang mo)
        if ctx.input(|i| i.key_pressed(egui::Key::F11)) && self.hud_on {
            self.hide_to_tray(&ctx);
        }
        if self.hud_on {
            self.hud.refresh(&self.cfg, &st, &self.bot_name);
            let labels: Vec<&str> = ALL_PAGES.iter().map(|p| p.label()).collect();
            // cham canh bao canh ten trang (truoc chi co o menu app cu): thieu buoc thiet lap / sao luu loi / plugin loi
            self.hud.page_warn = ALL_PAGES.iter().map(|p| self.page_warn(*p, &st)).collect();
            let st2 = st.clone();
            let act = egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(Color32::BLACK))
                .show(ui, |ui| {
                    let out = self.hud.ui(ui, &labels);
                    // trang mo trong HUD: ve dung trang cua app (lam duoc het viec nhu app), khoac mau HUD
                    if let Some((panel, rect)) = out.work {
                        HUD_SKIN.store(true, Ordering::Relaxed);
                        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::top_down(egui::Align::Min)));
                        child.set_clip_rect(rect);
                        child.style_mut().visuals = hud_visuals();
                        // ty le theo man (anh: can theo %, 14/12): chu + khoang cach co theo chieu ngan HUD
                        let ps = (self.hud.base() / 15.9).clamp(0.8, 1.8);
                        PAGE_S.store(ps.to_bits(), Ordering::Relaxed);
                        {
                            let st = child.style_mut();
                            for f in st.text_styles.values_mut() {
                                f.size *= ps;
                                // cung font voi cac khung HUD (truoc 16/12 la Segoe UI -> lech kieu chu)
                                if f.family != egui::FontFamily::Monospace {
                                    f.family = hudf();
                                }
                            }
                            // chu thua hon, nut rong hon (anh: chu day dac, 14/12/2026)
                            st.spacing.item_spacing = egui::vec2(10.0, 9.0) * ps;
                            // hover / doi trang thai ~160 ms; giam chuyen dong (Windows) hoac dang choi game: khong hoat canh
                            st.animation_time = if crate::hud::reduce_motion() { 0.0 } else { 0.16 };
                            st.spacing.button_padding = egui::vec2(14.0, 6.0) * ps;
                            st.spacing.interact_size = egui::vec2(40.0, 26.0) * ps;
                            st.spacing.icon_width *= ps;
                            st.spacing.icon_width_inner *= ps;
                            st.spacing.icon_spacing *= ps;
                        }
                        self.pv_work = Some(rect);
                        // khong boi chon chu mo ta; thanh cuon dac, luon thay khi trang dai hon khung (khong "cut" noi dung)
                        child.style_mut().interaction.selectable_labels = false;
                        child.style_mut().spacing.scroll = egui::style::ScrollStyle::solid();
                        child.style_mut().spacing.scroll.bar_width = 8.0;
                        CARD_IX.store(0, Ordering::Relaxed);
                        CARD_AGE.store(if preview() { 99.0f64 } else { self.hud.work_age(ctx.input(|i| i.time)) }.to_bits(), Ordering::Relaxed);
                        child.set_opacity(out.fade);
                        if self.hud.modal() {
                            child.disable(); // hop xac nhan dang mo: khong bam duoc gi phia sau
                        }
                        if panel == crate::hud::HudPanel::Mail {
                            self.web_panel(&mut child);
                        } else if let crate::hud::HudPanel::Page(i) = panel {
                        let pg = ALL_PAGES[i];
                        child.label(RichText::new(pg.subtitle()).color(mute_c()));
                        child.add_space(8.0);
                        // nut trong trang chuyen sang trang khac (vd "Mở" o Tong quan) -> chuyen ngay trong HUD
                        let tab0 = self.tab;
                        self.page_body(&mut child, pg, &st2);
                        if self.tab != tab0 {
                            if is_sub(self.tab) {
                                self.set_sub = self.tab;
                                self.tab = Page::Settings;
                            }
                            if let Some(j) = ALL_PAGES.iter().position(|x| *x == self.tab) {
                                self.hud.open = Some(crate::hud::HudPanel::Page(j));
                            }
                            self.tab = tab0;
                        }
                        } else if let Some(text) = self.hud.panel_ui(&mut child, panel) {
                            // o ra lenh: tin cua anh (nguoi ngoi may), kenh "hud"
                            let res = daemon::owner_from_hud(&self.sh, &text);
                            self.hud.sent(&text, res);
                        }
                        HUD_SKIN.store(false, Ordering::Relaxed);
                        PAGE_S.store(1.0f32.to_bits(), Ordering::Relaxed);
                    }
                    out.action
                })
                .inner;
            match act {
                // khong con cua so app cu: thoat HUD = an xuong khay (bot van chay)
                crate::hud::HudAction::Exit => self.hide_to_tray(&ctx),
                crate::hud::HudAction::None => {}
            }
            if preview() {
                self.preview_step(&ctx);
            }
            return;
        }

        // App cu da bo han (anh 19/12/2026 "Bo luon app cu di"): ngoai HUD cua so an, khong ve gi
        if preview() {
            self.preview_step(&ctx);
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // thoat han DCB: hien lai cac app da an (khong gianh focus) de anh khong "mat" app
        crate::winhide::restore(None);
        let _ = std::fs::remove_file(daemon::daemon_pid_file());
    }
}
