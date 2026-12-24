//! Tách từ gui.rs (t113 P4: chia file lớn, không đổi hành vi).
#![allow(unused_imports)]
use super::*;

impl App {
    pub(super) fn new(cc: &eframe::CreationContext<'_>, sh: Arc<daemon::Shared>, start_hidden: bool) -> Self {
        if preview() {
            // T137V5: chup ngam khong co nut taskbar, du chi 1 khung hinh
            crate::gui::tool_window_own();
        }
        if !preview() {
            // giong noi tren may (micro chi mo khi anh bam MIC / phim tat)
            crate::voice::start(Arc::clone(&sh));
        } else if std::env::var_os("DCB_PREVIEW_VOICE").is_some() {
            crate::voice::preview_fake();
        }
        setup_fonts(&cc.egui_ctx);
        let quit = Arc::new(AtomicBool::new(false));
        let show_req = Arc::new(AtomicBool::new(false));
        let cfg = Config::load().unwrap_or_default();
        let p = crate::persona::load(&cfg);
        let tray = if preview() { None } else { build_tray(&cc.egui_ctx, Arc::clone(&quit), Arc::clone(&show_req), &p.name) };
        Self {
            tab: if START_RESTORE.load(Ordering::SeqCst) { Page::Restore } else { Page::Overview },
            set_sub: std::env::var("DCB_PREVIEW_SUB").ok().and_then(|v| v.parse::<usize>().ok()).and_then(|i| SETTINGS_SUBS.get(i).copied()).unwrap_or(Page::Zalo),
            rs: Arc::new(std::sync::Mutex::new(RestoreUi::default())),
            conn: vec![],
            conn_at: Instant::now() - Duration::from_secs(60),
            agy_jobs: 0,
            hide_frames: if start_hidden { 30 } else { 0 },
            offscreen: start_hidden,
            sh,
            tray,
            quit,
            show_req,
            phone: cfg.bot_phone.clone().unwrap_or_default(),
            beh: cfg.clone(),
            wx_geo: Default::default(),
            wx_busy: false,
            wx_note: String::new(),
            beh_base: cfg.clone(),
            beh_dirty: false,
            beh_msg: String::new(),
            swear_text: cfg.swear_replies.join("\n"),
            rude_text: cfg.rude_replies.join("\n"),
            hud_on: false,
            hud: crate::hud::Hud::default(),
            eye_ov: crate::hud::EyeOverlay::default(),
            hud_restore: if preview() {
                None
            } else if LOGIN_START.load(Ordering::SeqCst) {
                // vua dang nhap: hien HUD o man hinh lan truoc (chua co thi man hinh chinh)
                Some(crate::hud::load_saved().map(|s| crate::hud::Saved { open: true, ..s }).unwrap_or(crate::hud::Saved { open: true, x: 0, y: 0 }))
            } else {
                crate::hud::load_saved().filter(|s| s.open)
            },
            hud_restore_shown: false,
            hud_check_at: Instant::now() - Duration::from_secs(60),
            hud_saved: if preview() { None } else { crate::hud::load_saved() },
            // DCB_PREVIEW_HUD_ONLY=1: chi chup HUD
            pv_step: if std::env::var("DCB_PREVIEW_HUD_ONLY").is_ok() { ALL_PAGES.len() } else { 0 },
            pv_frames: 0,
            pv_t0: None,
            vdev: None,
            gem_key_edit: String::new(),
            gem_key_msg: Arc::new(std::sync::Mutex::new(None)),
            soft_fs: None,
            focus_back: None,
            pv_work: None,
            pv_busy: Arc::new(AtomicBool::new(false)),
            bk: Default::default(),
            pl: Default::default(),
            br: browser::Browser::default(),
            mail_ui: mailui::MailUi::default(),
            login_out: false,
            msg_ask: false,
            messenger_view: false,
            msync: None,
            msync_msg: None,
            msg_synced: (false, None),
            allowed: cfg.allowed_agents.clone(),
            primary: cfg.primary.clone(),
            cfg,
            cfg_at: Instant::now(),
            dirty: false,
            save_msg: String::new(),
            qr_tex: None,
            copied_at: None,
            bot_name: p.name.clone(),
            name_edit: p.name,
            tg_token_edit: String::new(),
            ez_view_err: String::new(),
            sv_edit: None,
            sv_msg: String::new(),
            tg_msg: String::new(),
            traits_edit: p.traits,
            learned: p.learned,
            skills: p.skills,
            kb: Default::default(),
            persona_dirty: false,
            persona_msg: String::new(),
            shown_title: String::new(),
        }
    }

    pub(super) fn refresh_cfg(&mut self) {
        if self.cfg_at.elapsed() < Duration::from_millis(800) {
            return;
        }
        self.cfg_at = Instant::now();
        if let Ok(c) = Config::load() {
            if !self.dirty {
                self.allowed = c.allowed_agents.clone();
                self.primary = c.primary.clone();
                self.phone = c.bot_phone.clone().unwrap_or_default();
            }
            let p = crate::persona::load(&c);
            self.bot_name = p.name.clone();
            self.learned = p.learned;
            self.skills = p.skills;
            if !self.persona_dirty {
                self.name_edit = p.name;
                self.traits_edit = p.traits;
            }
            if !self.beh_dirty {
                self.reset_behavior(&c);
            }
            self.cfg = c;
        }
    }

    pub(super) fn save_persona(&mut self) -> anyhow::Result<()> {
        let name = crate::persona::set_name(&self.name_edit)?;
        crate::persona::set_traits(&self.traits_edit)?;
        self.bot_name = name.clone();
        self.persona_dirty = false;
        Ok(())
    }

    /// Chi ghi cac muc o trang "Hanh vi" (khong de len cau hinh khac vua doi)
    pub(super) fn save_behavior(&mut self) -> anyhow::Result<()> {
        let mut c = Config::load()?;
        let b = &self.beh;
        c.ack_react = b.ack_react.clone();
        c.typing = b.typing;
        c.hud_rgb = b.hud_rgb;
        c.hud_eye_style = b.hud_eye_style.clone();
        c.hud_eye_overlay = b.hud_eye_overlay;
        let city = b.weather_city.trim().to_string();
        if !city.is_empty() && (b.weather_lat.is_none() || b.weather_lon.is_none()) {
            anyhow::bail!("bấm \"Tìm\" để lấy toạ độ cho thành phố \"{city}\" trước khi lưu");
        }
        c.weather_city = city;
        c.weather_lat = if c.weather_city.is_empty() { None } else { b.weather_lat };
        c.weather_lon = if c.weather_city.is_empty() { None } else { b.weather_lon };
        c.weather_units = if b.weather_units == "imperial" { "imperial".into() } else { "metric".into() };
        c.forward_dms = b.forward_dms;
        c.zalo_reminder = b.zalo_reminder;
        c.alarm_fast_secs = b.alarm_fast_secs.max(10);
        c.alarm_fast_minutes = b.alarm_fast_minutes;
        c.alarm_slow_secs = b.alarm_slow_secs.max(10);
        c.alarm_max_minutes = b.alarm_max_minutes.max(1);
        c.group_retention_days = b.group_retention_days.max(1);
        c.group_swear_guard = b.group_swear_guard;
        c.guest_in_groups = b.guest_in_groups;
        c.rude_after_tags = b.rude_after_tags;
        let rude: Vec<String> = self.rude_text.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
        if !rude.is_empty() {
            c.rude_replies = rude;
        }
        let lines: Vec<String> = self.swear_text.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
        if !lines.is_empty() {
            c.swear_reply = lines[0].clone();
            c.swear_replies = lines;
        }
        c.voice_engine = b.voice_engine.trim().to_string();
        c.voice_name = b.voice_name.trim().to_string();
        c.voice_mic_mode = if b.voice_mic_mode == "ptt" { "ptt".into() } else { "toggle".into() };
        let hk = b.voice_hotkey.trim().to_string();
        if !hk.is_empty() && crate::voice::parse_hotkey(&hk).is_none() {
            anyhow::bail!("phím tắt micro không hiểu được: \"{hk}\" (vd Ctrl+Alt+V, F8, Shift+Space)");
        }
        c.voice_hotkey = hk;
        let shk = b.voice_stop_hotkey.trim().to_string();
        if !shk.is_empty() && crate::voice::parse_hotkey(&shk).is_none() {
            anyhow::bail!("phím dừng nói không hiểu được: \"{shk}\" (vd Ctrl+Alt+X, F9)");
        }
        c.voice_stop_hotkey = shk;
        c.voice_volume = b.voice_volume.min(150);
        crate::voice::volume_now(c.voice_volume);
        c.voice_live_search = b.voice_live_search;
        c.voice_speed = b.voice_speed.clone();
        c.voice_in = b.voice_in.clone();
        c.voice_out = b.voice_out.clone();
        crate::voice::reload();
        c.fallback_model = b.fallback_model.trim().to_string();
        c.researcher_model = b.researcher_model.trim().to_string();
        c.quick_model = b.quick_model.trim().to_string();
        c.agy_project = b.agy_project.trim().to_string();
        c.save()?;
        self.reset_behavior(&c);
        self.cfg = c;
        self.beh_dirty = false;
        Ok(())
    }

    pub(super) fn reset_behavior(&mut self, c: &Config) {
        self.beh = c.clone();
        self.beh_base = c.clone();
        self.swear_text = c.swear_replies.join("\n");
        self.rude_text = c.rude_replies.join("\n");
    }

    /// Bat/tat HUD. Chi doi che do cua so dang mo. Luu lai de lan chay sau mo lai dung cho.
    /// An HUD xuong khay (khong con cua so app cu de quay ve)
    pub(super) fn hide_to_tray(&mut self, ctx: &egui::Context) {
        self.set_hud(ctx, false);
        set_want_visible(false);
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
    }

    pub(super) fn set_hud(&mut self, ctx: &egui::Context, on: bool) {
        if on && !self.hud_on {
            // T137 mo buong lai: mat bay tu goc (cho mat nho tren desktop) vao giua
            self.hud.fly_in();
        }
        self.hud_on = on;
        self.hud_restore = None;
        if !preview() {
            match (on, self.soft_fs.take()) {
                // dang phu man kieu mem (chua bao gio lay focus) -> tra vien + vi tri/co cu
                (false, Some(((pos, size), false))) => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
                    ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos));
                }
                // da sang toan man hinh that tu kieu mem -> thoat roi tra vi tri/co cu
                (false, Some(((pos, size), true))) => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
                    ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos));
                }
                _ => ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(on)),
            }
            self.save_hud(ctx, on);
        }
    }

    /// HUD tu mo lai (khong phai anh bam): phu kin man hinh bang cua so khong vien. Doi vien / di chuyen / doi co
    /// trong winit deu SWP_NOACTIVATE; con Fullscreen thi winit luon kich hoat cua so -> khong dung o day
    /// (anh: khong cuop focus, khong pop up, moi truong hop; 14/12 Primary t048)
    pub(super) fn set_hud_soft(&mut self, ctx: &egui::Context, mon: (i32, i32, i32, i32)) {
        let (outer, inner) = ctx.input(|i| (i.viewport().outer_rect, i.viewport().inner_rect));
        let pos = outer.map(|r| r.min).unwrap_or(egui::pos2(120.0, 60.0));
        let size = inner.map(|r| r.size()).unwrap_or(egui::vec2(1280.0, 800.0));
        self.place_hud_soft(ctx, mon, pos, size);
    }

    /// Phu kin man hinh `mon` (khong vien, khong focus); thoat HUD thi tra cua so ve `pos` / `size`
    pub(super) fn place_hud_soft(&mut self, ctx: &egui::Context, mon: (i32, i32, i32, i32), pos: egui::Pos2, size: egui::Vec2) {
        let ppp = ctx.input(|i| i.viewport().native_pixels_per_point.unwrap_or(1.0).max(0.5));
        self.soft_fs = Some(((pos, size), false));
        if !self.hud_on {
            self.hud.fly_in();
        }
        self.hud_on = true;
        self.hud_restore = None;
        let (mx, my, mw, mh) = mon;
        ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(mx as f32 / ppp, my as f32 / ppp)));
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(mw as f32 / ppp, mh as f32 / ppp)));
        self.save_hud(ctx, true);
    }

    /// Anh bam mo khi cua so dang an ngoai man hinh: dat HUD dung man da luu (khong co / rut roi -> man chinh) roi phu kin;
    /// anh bam vao thi thanh toan man hinh that. Fullscreen thang tu cho an thi winit lay co man gan diem an nhat
    /// roi dat len man chinh -> HUD lech man, sai co (16/12, chay cua so that).
    pub(super) fn open_hud_from_hidden(&mut self, ctx: &egui::Context, sv: Option<crate::hud::Saved>) {
        let (mx, my, mw, mh) = match sv {
            Some(s) => crate::hud::monitor_at(s.x, s.y),
            None => crate::hud::monitor_at(-999_999, -999_999),
        };
        let ppp = ctx.input(|i| i.viewport().native_pixels_per_point.unwrap_or(1.0)).max(0.5);
        let normal = egui::pos2((mx + mw / 8) as f32 / ppp, (my + mh / 8) as f32 / ppp);
        let size = egui::vec2((mw * 3 / 4) as f32 / ppp, (mh * 3 / 4) as f32 / ppp);
        self.place_hud_soft(ctx, (mx, my, mw, mh), normal, size);
        self.offscreen = false;
    }

    /// Ghi trang thai HUD + diem giua cua so (pixel that) neu khac lan truoc
    pub(super) fn save_hud(&mut self, ctx: &egui::Context, open: bool) {
        let (rect, ppp) = ctx.input(|i| (i.viewport().outer_rect, i.viewport().native_pixels_per_point.unwrap_or(1.0)));
        let prev = self.hud_saved.unwrap_or_default();
        let (x, y) = match rect {
            // cua so dang o ngoai man hinh (an) -> giu cho cu
            Some(r) if r.center().x > -10000.0 => ((r.center().x * ppp) as i32, (r.center().y * ppp) as i32),
            _ => (prev.x, prev.y),
        };
        let s = crate::hud::Saved { open, x, y };
        if self.hud_saved != Some(s) {
            crate::hud::store(s);
            self.hud_saved = Some(s);
        }
    }

    /// Mo lai HUD nhu lan truoc: hien cua so tren man hinh cu (rut roi -> man hinh chinh), khong gianh focus,
    /// roi bat toan man hinh. Dang co game / app toan man hinh o phia truoc -> cho.
    pub(super) fn restore_hud(&mut self, ctx: &egui::Context) {
        if WATCHDOG.load(Ordering::SeqCst) && !LOGIN_START.load(Ordering::SeqCst) {
            return;
        }
        let Some(sv) = self.hud_restore else { return };
        if self.hide_frames > 0 || self.hud_check_at.elapsed() < Duration::from_secs(2) {
            return;
        }
        self.hud_check_at = Instant::now();
        if !self.hud_restore_shown {
            if crate::hud::fullscreen_app_active() {
                return;
            }
            let (mx, my, mw, mh) = crate::hud::monitor_at(sv.x, sv.y);
            let ppp = ctx.input(|i| i.viewport().native_pixels_per_point.unwrap_or(1.0)).max(0.5);
            // dat dung vi tri + co toan man TRUOC khi hien (16/12: truoc hien co thuong ~2 giay roi moi phu kin)
            let normal = egui::pos2((mx + mw / 8) as f32 / ppp, (my + mh / 8) as f32 / ppp);
            let size = ctx.input(|i| i.viewport().inner_rect.map(|r| r.size())).unwrap_or(egui::vec2(1280.0, 800.0));
            self.place_hud_soft(ctx, (mx, my, mw, mh), normal, size);
            set_want_visible(true);
            self.offscreen = false;
            self.focus_back = Some((crate::hud::foreground_other(), Instant::now()));
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            self.hud_restore_shown = true;
            crate::daemon::log("HUD: mở lại như lần trước (không lấy focus)");
        } else {
            self.set_hud_soft(ctx, crate::hud::monitor_at(sv.x, sv.y));
        }
    }

    pub(super) fn save_settings(&mut self) -> anyhow::Result<()> {
        let mut cfg = Config::load()?;
        let digits: String = self.phone.chars().filter(|c| c.is_ascii_digit() || *c == '+').collect();
        cfg.bot_phone = if digits.is_empty() { None } else { Some(digits) };
        let allowed: Vec<String> = self.allowed.iter().filter(|x| ["claude-desktop", "antigravity", "codex"].contains(&x.as_str())).cloned().collect();
        if !allowed.contains(&self.primary) {
            anyhow::bail!("Primary phải là agent đã được tick cho phép");
        }
        cfg.allowed_agents = allowed;
        cfg.primary = self.primary.clone();
        cfg.save()?;
        self.cfg = cfg;
        self.dirty = false;
        Ok(())
    }
}

pub(super) fn build_tray(ctx: &egui::Context, quit: Arc<AtomicBool>, show_req: Arc<AtomicBool>, name: &str) -> Option<TrayIcon> {
    let menu = Menu::new();
    let open = MenuItem::with_id("open", "Mở HUD", true, None);
    let exit = MenuItem::with_id("quit", "Thoát hẳn (bot ngừng nhận tin)", true, None);
    menu.append(&open).ok()?;
    menu.append(&PredefinedMenuItem::separator()).ok()?;
    menu.append(&exit).ok()?;
    let (rgba, w, h) = icon_rgba(32);
    let icon = tray_icon::Icon::from_rgba(rgba, w, h).ok()?;
    let tray = TrayIconBuilder::new().with_tooltip(format!("{name} — đang chạy")).with_icon(icon).with_menu(Box::new(menu)).with_menu_on_left_click(false).build().ok()?;

    let c1 = ctx.clone();
    let s1 = Arc::clone(&show_req);
    TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
        let open = matches!(e, TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } | TrayIconEvent::DoubleClick { button: MouseButton::Left, .. });
        if open {
            s1.store(true, Ordering::SeqCst);
            c1.request_repaint();
        }
    }));
    let c2 = ctx.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| {
        if e.id.0 == "open" {
            show_req.store(true, Ordering::SeqCst);
        } else if e.id.0 == "quit" {
            // anh tự thoát hẳn: watchdog không tự chạy lại
            let _ = std::fs::write(quit_flag(), b"1");
            quit.store(true, Ordering::SeqCst);
            c2.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        c2.request_repaint();
    })));
    Some(tray)
}
