//! Trang "Plugin" trong app DCB / HUD (t113, anh 19/12/2026: "vẽ thêm plugin cho DCB load").
//! Danh sách plugin DLL + trạng thái (luôn có chữ), quyền đã khai; nút Bật/Tắt, Nạp lại, Quay bản cũ; ô nạp file DLL.
//! Mọi việc nạp/dỡ chạy ở luồng riêng (có thể vài giây), UI không đứng.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::*;
use crate::plugins::{self, Info, St};

#[derive(Default)]
pub(super) struct PlUi {
    list: Vec<Info>,
    at: Option<Instant>,
    path: String,
    /// đang chờ anh xác nhận nạp file ngoài thư mục an toàn
    confirm: bool,
    msg: Arc<Mutex<String>>,
    busy: Arc<std::sync::atomic::AtomicBool>,
}

impl PlUi {
    pub(super) fn any_failed(&self) -> bool {
        self.list.iter().any(|p| matches!(p.st, St::Error | St::Hung | St::Locked))
    }
    fn refresh(&mut self) {
        if self.at.is_none_or(|t| t.elapsed() > Duration::from_millis(900)) {
            self.list = plugins::list();
            self.at = Some(Instant::now());
        }
    }
    fn run(&mut self, ctx: &egui::Context, job: impl FnOnce() -> anyhow::Result<String> + Send + 'static) {
        if self.busy.swap(true, std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        *self.msg.lock().unwrap_or_else(|e| e.into_inner()) = "Đang xử lý…".into();
        let (msg, busy, c) = (self.msg.clone(), self.busy.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = job();
            *msg.lock().unwrap_or_else(|e| e.into_inner()) = match r {
                Ok(s) => format!("✓ {s}"),
                Err(e) => format!("✗ {e:#}"),
            };
            busy.store(false, std::sync::atomic::Ordering::SeqCst);
            c.request_repaint();
        });
        self.at = None;
    }
}

/// "2026-12-19 20:14:56" → "19/12 20:14"
fn short_at(a: &str) -> String {
    chrono::NaiveDateTime::parse_from_str(a, "%Y-%m-%d %H:%M:%S").map(|t| t.format("%d/%m %H:%M").to_string()).unwrap_or_else(|_| a.to_string())
}

fn st_color(st: St) -> Color32 {
    match st {
        St::Loaded => ok_c(),
        St::Off | St::Empty => mute_c(),
        St::Error | St::Hung | St::Locked => err_c(),
    }
}

impl App {
    pub(super) fn page_plugins(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.pl.refresh();
        let busy = self.pl.busy.load(std::sync::atomic::Ordering::SeqCst);
        if busy || self.pl.list.iter().any(|p| !p.checking.is_empty()) {
            ctx.request_repaint_after(Duration::from_millis(300));
        }
        let msg = self.pl.msg.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let mut act: Option<(&'static str, String)> = None;
        let mut load: Option<bool> = None;
        if self.pl.confirm && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.pl.confirm = false;
        }
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            card(ui, "Plugin đang có", |ui| {
                ui.label(RichText::new(format!("Mỗi tính năng là một DLL nạp thẳng vào DCB, cập nhật không cần khởi động lại. Dev thả bản mới vào {}\\<tên>\\: DCB chạy thử bản đó khoảng 30 giây trong tiến trình riêng (kiểm định), ĐẠT mới nạp; KHÔNG ĐẠT thì báo anh và bản cũ vẫn chạy. Plugin làm DCB văng / treo 2 lần trong 10 phút bị KHOÁ chờ dev sửa.", plugins::root().display()))
                    .color(mute_c()));
                ui.add_space(8.0);
                if !msg.is_empty() {
                    let col = if msg.starts_with('✗') { err_c() } else if msg.starts_with('✓') { ok_c() } else { mute_c() };
                    ui.add(egui::Label::new(RichText::new(&msg).color(col)).wrap());
                    ui.add_space(6.0);
                }
                if self.pl.list.is_empty() {
                    ui.label(RichText::new("Chưa có plugin nào.").color(mute_c()));
                }
                for p in &self.pl.list {
                    egui::Frame::new().fill(hover_c()).stroke(egui::Stroke::new(1.0, border_c())).corner_radius(if skin() { 2.0 } else { 8.0 }).inner_margin(12.0).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(&p.name).size(fs(15.0)).family(bold()).color(text_c()));
                            if !p.version.is_empty() {
                                ui.label(RichText::new(format!("v{}", p.version)).color(mute_c()));
                            }
                            ui.label(RichText::new(format!("● {}", p.st.label())).color(st_color(p.st)).family(bold()));
                            if p.service {
                                ui.label(RichText::new("THƯỜNG TRỰC").color(mute_c()));
                            }
                            if !p.loaded_at.is_empty() {
                                ui.label(RichText::new(format!("nạp {}", p.loaded_at)).color(mute_c()));
                            }
                        });
                        if !p.about.is_empty() {
                            ui.label(RichText::new(&p.about).color(mute_c()));
                        }
                        if !p.commands.is_empty() || !p.perms.is_empty() {
                            ui.label(RichText::new(format!(
                                "Lệnh: {}   ·   Quyền: {}",
                                p.commands.iter().map(|c| format!("agentbot.exe {c}")).collect::<Vec<_>>().join(", "),
                                if p.perms.is_empty() { "không".to_string() } else { p.perms.join(", ") }
                            ))
                            .color(text_c()));
                        }
                        if !p.checking.is_empty() {
                            ui.label(RichText::new(format!("◌ Đang kiểm định bản mới {} trong tiến trình riêng…", &p.checking[..6.min(p.checking.len())])).color(warn_c()).family(bold()));
                        }
                        if !p.locked.is_empty() {
                            ui.add(egui::Label::new(RichText::new(format!("KHOÁ: {}. Dev thả bản sửa thì tự kiểm định và mở khoá.", p.locked)).color(err_c()).family(bold())).wrap());
                        }
                        if !p.err.is_empty() {
                            ui.add(egui::Label::new(RichText::new(format!("Lỗi: {}", p.err)).color(err_c())).wrap());
                        }
                        if !p.checks.is_empty() {
                            ui.add_space(4.0);
                            ui.label(RichText::new("Kiểm định").color(mute_c()).family(bold()));
                            for c in p.checks.iter().take(3) {
                                let t = if c.ok {
                                    format!("{} · v{} · ĐẠT · {} giây, bộ nhớ +{:.0} MB", short_at(&c.at), c.version, c.secs, c.mem_mb)
                                } else {
                                    format!("{} · v{} · LỖI ở bước {}: {}", short_at(&c.at), c.version, c.step, c.reason)
                                };
                                ui.add(egui::Label::new(RichText::new(t).color(if c.ok { ok_c() } else { err_c() })).wrap());
                            }
                        }
                        if !p.incidents.is_empty() {
                            ui.add_space(4.0);
                            ui.label(RichText::new("Văng / treo").color(mute_c()).family(bold()));
                            for c in p.incidents.iter().take(3) {
                                let k = if c.kind == "treo" { "TREO" } else { "VĂNG DCB" };
                                ui.add(egui::Label::new(RichText::new(format!("{} · v{} · {k} · {}", short_at(&c.at), c.version, c.when)).color(err_c())).wrap());
                            }
                        }
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            let on = p.enabled && p.st != St::Off;
                            if ui.add_enabled(!busy, egui::Button::new(if on { "Tắt" } else { "Bật" })).clicked() {
                                act = Some((if on { "disable" } else { "enable" }, p.name.clone()));
                            }
                            if ui.add_enabled(!busy && on && p.st != St::Hung && !p.hash.is_empty(), egui::Button::new("Nạp lại")).clicked() {
                                act = Some(("reload", p.name.clone()));
                            }
                            let rb = match &p.prev {
                                Some(v) => format!("Quay về bản {v}"),
                                None => "Quay bản cũ".into(),
                            };
                            if ui.add_enabled(!busy && p.prev.is_some() && p.locked.is_empty(), egui::Button::new(rb)).on_disabled_hover_text("Chưa có bản cũ / đang khoá").clicked() {
                                act = Some(("rollback", p.name.clone()));
                            }
                            if !p.locked.is_empty() && ui.add_enabled(!busy, egui::Button::new("Mở khoá")).on_hover_text("Cho DCB nạp lại bản hiện hành (chỉ khi dev đã kiểm)").clicked() {
                                act = Some(("unlock", p.name.clone()));
                            }
                        });
                    });
                    ui.add_space(8.0);
                }
            });
            card(ui, "Nạp plugin", |ui| {
                ui.label(RichText::new("Dán đường dẫn file .dll do dev build (thường ở <mã nguồn>\\target\\release). Chỉ nhận DLL đúng giao diện và chữ ký SDK của dev; mã băm file được ghi vào nhật ký bảo vệ.").color(mute_c()));
                ui.add_space(6.0);
                frow(ui, "File DLL", |ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.pl.path).hint_text("...\\target\\release\\hello.dll").desired_width(f32::INFINITY));
                });
                ui.add_space(6.0);
                if self.pl.confirm {
                    egui::Frame::new().stroke(egui::Stroke::new(1.0, warn_c())).inner_margin(10.0).corner_radius(if skin() { 2.0 } else { 8.0 }).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add(egui::Label::new(RichText::new("File này nằm ngoài thư mục plugins và ngoài thư mục build của dev. DLL nạp vào DCB chạy chung quyền với bot: chỉ nạp file anh chắc chắn do dev build.").color(warn_c())).wrap());
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if ui.add_enabled(!busy, egui::Button::new(RichText::new("Vẫn nạp").color(err_c()))).clicked() {
                                load = Some(true);
                            }
                            if ui.button("Huỷ (Esc)").clicked() {
                                self.pl.confirm = false;
                            }
                        });
                    });
                } else {
                    let ok = !busy && !self.pl.path.trim().is_empty();
                    if ui.add_enabled(ok, egui::Button::new(RichText::new("Nạp").color(on_acc())).fill(acc_c())).clicked() {
                        load = Some(false);
                    }
                }
            });
        });
        if let Some((a, n)) = act {
            self.pl.run(&ctx, move || plugins::act(a, &n));
        }
        if let Some(yes) = load {
            let p = std::path::PathBuf::from(self.pl.path.trim().trim_matches('"'));
            if !yes && p.is_file() && !plugins::trusted_place(&p) {
                self.pl.confirm = true;
            } else {
                self.pl.confirm = false;
                self.pl.run(&ctx, move || plugins::load_file(&p, yes));
            }
        }
    }
}
