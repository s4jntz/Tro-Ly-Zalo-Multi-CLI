//! Tách từ hud.rs (t113 P4: chia file lớn, không đổi hành vi).
#![allow(unused_imports)]
use super::*;

impl Hud {
    /// Noi dung khu lam viec khong phai trang app (App goi, da khoac mau HUD).
    /// Tra ve chu anh vua bam gui o o ra lenh.
    /// Anh bam Done (done=true) / Hoan tac (false) tren HUD tai may. Tuong duong
    /// `agentbot.exe task update <id> --status xong --note "anh bấm Done trên HUD lúc HH:MM"`.
    pub(super) fn mark_task(&mut self, id: &str, done: bool) {
        if self.task_cool.is_some_and(|t| t.elapsed() < Duration::from_millis(800)) {
            return; // bam dup / bam lien tuc: bo qua
        }
        self.task_cool = Some(Instant::now());
        let Ok(cfg) = Config::load() else { return };
        let hm = Local::now().format("%H:%M").to_string();
        if done {
            let prev = self.data.task_items.iter().find(|t| t.id == id).map(|t| t.status.clone()).filter(|s| !s.is_empty()).unwrap_or_else(|| "dang_lam".into());
            match crate::memstore::task_update(&cfg, id, Some("xong"), &format!("anh bấm Done trên HUD lúc {hm}"), None) {
                Ok(_) => {
                    self.task_fx.insert(id.to_string(), (Instant::now(), prev));
                    paths::log_line("agentbot.log", &format!("anh bấm Done việc {id} trên HUD"));
                }
                Err(e) => paths::log_line("agentbot.log", &format!("bấm Done việc {id} lỗi: {e}")),
            }
        } else if let Some((_, prev)) = self.task_fx.remove(id) {
            match crate::memstore::task_update(&cfg, id, Some(&prev), &format!("anh hoàn tác Done trên HUD lúc {hm}"), None) {
                Ok(_) => paths::log_line("agentbot.log", &format!("anh hoàn tác Done việc {id} trên HUD")),
                Err(e) => paths::log_line("agentbot.log", &format!("hoàn tác việc {id} lỗi: {e}")),
            }
        }
        self.task_fx.retain(|_, (t0, _)| t0.elapsed() < Duration::from_secs(3600));
        self.at = None; // doc lai ngay
    }

    pub fn panel_ui(&mut self, ui: &mut egui::Ui, panel: HudPanel) -> Option<String> {
        let (acc, txt, mute, warm) = (c(255), white(240), c(170), rgb(WARM, 240));
        match panel {
            HudPanel::Page(_) => None,
            HudPanel::Controls => {
                self.controls_ui(ui);
                None
            }
            HudPanel::Tasks => {
                let mut act: Option<(String, bool)> = None;
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    if self.data.task_items.is_empty() {
                        ui.label(RichText::new("Không có việc đang mở.").color(mute));
                    }
                    for t in &self.data.task_items {
                        let undo = self.task_fx.get(&t.id).is_some_and(|(t0, _)| t0.elapsed().as_secs_f64() < UNDO_S);
                        ui.horizontal_wrapped(|ui| {
                            if !t.id.is_empty() {
                                if t.done {
                                    if undo && ui.button(RichText::new("↶ HOÀN TÁC").strong()).clicked() {
                                        act = Some((t.id.clone(), false));
                                    }
                                } else if ui.button(RichText::new("✓ DONE").strong().color(acc)).on_hover_text("Đánh dấu việc này đã xong (sẽ hỏi xác nhận)").clicked() {
                                    act = Some((t.id.clone(), true));
                                }
                                ui.label(RichText::new(&t.id).strong().color(if t.done { mute } else { acc }));
                            }
                            if t.done {
                                ui.label(RichText::new("XONG").strong().color(rgb((90, 235, 170), 220)));
                            } else {
                                ui.label(RichText::new(task_status(&t.status)).strong().color(if t.waiting { warm } else { acc }));
                            }
                            if !t.updated.is_empty() {
                                ui.label(RichText::new(format!("cập nhật {}", t.updated)).small().color(mute));
                            }
                        });
                        if t.done {
                            ui.label(RichText::new(&t.text).strikethrough().color(mute));
                        } else {
                            ui.label(RichText::new(&t.text).color(txt));
                        }
                        if !t.last.is_empty() && !t.done {
                            ui.label(RichText::new(format!("Mới nhất: {}", t.last)).small().color(mute));
                        }
                        ui.add_space(4.0);
                        ui.separator();
                    }
                });
                if let Some((id, done)) = act {
                    if !done {
                        self.mark_task(&id, false);
                    } else if self.confirm.is_none() {
                        let label = self.data.task_items.iter().find(|t| t.id == id).map(|t| format!("{} {}", t.id, short_title(&t.text))).unwrap_or_else(|| id.clone());
                        self.confirm = Some((id, label));
                    }
                }
                None
            }
            HudPanel::Cmds => {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    if self.data.cmds.is_empty() {
                        ui.label(RichText::new("Chưa có lệnh.").color(mute));
                    }
                    for cm in &self.data.cmds {
                        let (sl, sc) = match cm.status {
                            0 => ("CHỜ", acc),
                            1 => ("ĐANG XỬ LÝ", warm),
                            _ => ("ĐÃ TRẢ LỜI", mute),
                        };
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(&cm.time).color(acc));
                            ui.label(RichText::new(&cm.chan).small().color(mute));
                            ui.label(RichText::new(sl).strong().color(sc));
                            if cm.img.is_some() {
                                ui.label(RichText::new("[có ảnh]").small().color(mute));
                            }
                        });
                        ui.label(RichText::new(&cm.text).color(txt));
                        ui.add_space(4.0);
                        ui.separator();
                    }
                });
                None
            }
            HudPanel::Mail => {
                let m = self.data.mail.clone();
                let busy = MAIL_BUSY.load(std::sync::atomic::Ordering::SeqCst);
                ui.horizontal(|ui| {
                    if ui.add_enabled(!busy, egui::Button::new(RichText::new(if busy { "ĐANG LẤY THƯ…" } else { "LÀM MỚI" }).strong())).clicked() {
                        MAIL_REQ.store(true, std::sync::atomic::Ordering::SeqCst);
                        self.at = None;
                    }
                    let note = "chỉ lấy khi anh bấm LÀM MỚI (mỗi lần ~17 nghìn token Antigravity)";
                    ui.label(RichText::new(if m.at.is_empty() { note.to_string() } else { format!("lấy lần cuối lúc {} · {note}", m.at) }).small().color(mute));
                });
                ui.add_space(6.0);
                if busy {
                    ui.label(RichText::new("Đang lấy thư qua Antigravity (khoảng 20 giây)…").color(mute));
                } else if !m.checked {
                    ui.label(RichText::new("Chưa lấy thư. Bấm LÀM MỚI để lấy số thư chưa đọc và 5 tiêu đề mới nhất.").color(mute));
                } else if !m.plugin {
                    ui.label(RichText::new("Chưa thấy plugin Gmail của Antigravity hoặc lệnh agy.").color(warm));
                } else if m.authed == Some(false) {
                    ui.label(RichText::new("Antigravity chưa đăng nhập Gmail.").strong().color(warm));
                    ui.label(RichText::new("Mở app Antigravity, gõ /gmail, bấm Sign in trên thẻ plugin Gmail. DCB dùng chính đăng nhập đó, không có nút đăng nhập riêng và không đọc token.").color(txt));
                } else if !m.err.is_empty() {
                    ui.label(RichText::new(&m.err).color(warm));
                } else {
                    ui.label(RichText::new(format!("{} thư chưa đọc trong hộp đến", if m.unread.is_empty() { "0" } else { &m.unread })).strong().color(txt));
                    ui.add_space(4.0);
                    for (from, subj, date) in &m.items {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(from).strong().color(acc));
                            if !date.is_empty() {
                                ui.label(RichText::new(date).small().color(mute));
                            }
                        });
                        ui.label(RichText::new(subj).color(txt));
                        ui.add_space(4.0);
                        ui.separator();
                    }
                    ui.label(RichText::new(format!("Chỉ hiện người gửi và tiêu đề, nội dung thư không lưu trên máy. Muốn đọc, soạn hay trả lời: nhắn {} (thư gửi đi luôn chờ anh duyệt).", self.data.bot)).small().color(mute));
                }
                None
            }
            HudPanel::Console => {
                let bot = self.data.bot.clone();
                let owner = self.data.owner.clone();
                let busy = self.data.chat.last().is_some_and(|l| l.me);
                egui::ScrollArea::vertical().max_height((ui.available_height() - 120.0).max(60.0)).auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
                    if self.data.chat.is_empty() {
                        ui.label(RichText::new(format!("Gõ lệnh ở ô bên dưới. {bot} nhận như tin {owner} nhắn Zalo và trả lời ngay tại đây (lệnh gõ: không gửi Zalo; lệnh nói bằng giọng: đọc lên nếu phiên còn mở và gửi thêm bản qua Zalo).")).color(mute));
                    }
                    for l in &self.data.chat {
                        let who = if l.me { owner.to_uppercase() } else { bot.to_uppercase() };
                        ui.label(RichText::new(format!("{who} · {}", l.time)).small().strong().color(if l.me { mute } else { acc }));
                        ui.label(RichText::new(&l.text).color(txt));
                        ui.add_space(6.0);
                    }
                    if busy {
                        ui.label(RichText::new(format!("{bot} đang xử lý…")).italics().color(warm));
                    }
                });
                ui.add_space(6.0);
                let id = ui.make_persistent_id("hud-console-input");
                // Enter = gui, Shift+Enter = xuong dong
                let enter = ui.memory(|m| m.has_focus(id)) && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
                let r = ui.add(
                    egui::TextEdit::multiline(&mut self.input)
                        .id(id)
                        .desired_rows(2)
                        .desired_width(f32::INFINITY)
                        .hint_text("Gõ lệnh… (Enter gửi · Shift+Enter xuống dòng · không gõ mật khẩu ở đây)"),
                );
                if self.focus_input {
                    r.request_focus();
                    self.focus_input = false;
                }
                let mut send = None;
                ui.horizontal(|ui| {
                    let click = ui.button(RichText::new("GỬI").strong()).clicked();
                    if (click || enter) && !self.input.trim().is_empty() {
                        send = Some(std::mem::take(&mut self.input));
                    }
                    if let Some(e) = &self.send_err {
                        ui.label(RichText::new(e).color(warm));
                    }
                });
                send
            }
        }
    }
}
