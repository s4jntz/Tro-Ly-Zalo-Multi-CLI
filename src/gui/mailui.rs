//! Hop thu Gmail ve kieu HUD (anh 14/12: "tra loi hay gi thi cung hien thi theo style hud cua minh").
//! Danh sach ben trai (cham chua doc, nguoi gui, gio, tieu de, doan dau), noi dung thu ben phai.
//! Du lieu lay qua khung Gmail an (crate::mailbox); noi dung chi o bo nho, khong ghi file / log.
//! Dot A: doc. Dot B: chua doc / luu tru / Thung rac. Dot C: SOAN / TRA LOI -> XEM TRUOC -> anh bam GUI
//! (thu nhap: crate::maildraft; nhap cua Primary cung hien o day, anh bam GUI = anh xac nhan).

use std::collections::HashMap;

use eframe::egui::{self, Color32, RichText, Sense};

use super::browser::Browser;
use super::{acc_c, bold, border_c, card_c, fs, hover_c, mute_c, text_c, warn_c};
use crate::mailbox::{Row, Thread};
use crate::maildraft::{self, Draft, Job};

/// O nhap soan thu tren HUD
#[derive(Default, Clone)]
struct Form {
    /// tra loi luong thu (ma hex) — nguoi nhan do Gmail dien
    reply: String,
    reply_of: String,
    to: String,
    cc: String,
    subject: String,
    body: String,
    /// dang sua nhap nao (ma D1234)
    edit: String,
}

#[derive(Default, Clone)]
enum Pane {
    #[default]
    Read,
    Compose(Form),
    Drafts,
    Draft(Draft),
}

const FILTERS: [(&str, &str); 5] = [
    ("HỘP THƯ ĐẾN", ""),
    ("CHƯA ĐỌC", "in:inbox is:unread"),
    ("QUẢNG CÁO", "in:inbox category:promotions"),
    ("MẠNG XÃ HỘI", "in:inbox category:social"),
    ("CẬP NHẬT", "in:inbox category:updates"),
];
/// bo loc "ket qua tim"
const SEARCH: usize = FILTERS.len();

#[derive(Default)]
pub struct MailUi {
    filter: usize,
    search: String,
    /// danh sach cua bo loc khac Hop thu den: (cau tim, cac dong)
    rows: Option<(String, Vec<Row>)>,
    list_req: Option<(u64, String)>,
    list_err: String,
    sel: Option<Row>,
    /// luong thu da mo (chi trong bo nho)
    threads: HashMap<String, Thread>,
    read_req: Option<(u64, String)>,
    read_err: Option<(String, String)>,
    /// ban xem truoc: du lieu mau
    sample: Option<Vec<Row>>,
    /// thao tac anh bam tren HUD dang chay: (ma yeu cau, ma thu, thao tac)
    act_req: Option<(u64, String, String)>,
    /// ket qua thao tac gan nhat (chu, loi?)
    act_msg: Option<(String, bool)>,
    /// vua sua thu: lay lai danh sach
    pending_refresh: bool,
    /// Thung rac: bam lan 1 -> hoi lai (ma thu, luc bam)
    trash_arm: Option<(String, std::time::Instant)>,
    /// khung ben phai: doc thu / soan / danh sach nhap / 1 nhap
    pane: Pane,
    /// viec soan / gui dang chay: (loai, ket qua)
    job: Option<(&'static str, Job)>,
    job_msg: Option<(String, bool)>,
    drafts: Vec<Draft>,
    drafts_at: Option<std::time::Instant>,
    /// gui lai thu "chua chac da gui": bam 2 lan
    resend_arm: Option<std::time::Instant>,
}

fn key(r: &Row) -> String {
    if r.id.is_empty() { r.tid.clone() } else { r.id.clone() }
}

/// Nut hanh dong chinh: nen dac mau chon (cung kieu tab dang chon), chu trang — khong bi trong nhu nut tat
fn primary_btn(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let fill = ui.visuals().selection.bg_fill;
    ui.add(egui::Button::new(RichText::new(text).family(bold()).color(super::on_acc())).fill(fill))
}

/// 1 dong chu cat "…" cho vua `w`
fn line(ui: &egui::Ui, text: &str, size: f32, fam: egui::FontFamily, color: Color32, w: f32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::single_section(text.to_string(), egui::TextFormat { font_id: egui::FontId::new(size, fam), color, ..Default::default() });
    job.wrap.max_width = w.max(10.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    ui.painter().layout_job(job)
}

impl MailUi {
    fn query(&self) -> String {
        if self.filter == SEARCH { self.search.split_whitespace().collect::<Vec<_>>().join(" ") } else { FILTERS[self.filter].1.to_string() }
    }

    fn load(&mut self) {
        let q = self.query();
        if q.is_empty() || self.sample.is_some() {
            return; // Hop thu den: lay tu ban cap nhat dinh ky cua khung Gmail
        }
        self.list_err.clear();
        self.list_req = Some((crate::mailbox::submit("list", &q), q));
    }

    fn open(&mut self, r: &Row) {
        self.sel = Some(r.clone());
        self.read_err = None;
        let k = key(r);
        if self.threads.contains_key(&k) || self.sample.is_some() {
            return;
        }
        let arg = serde_json::json!({"id": r.id, "tid": r.tid}).to_string();
        self.read_req = Some((crate::mailbox::submit("read", &arg), k));
    }

    fn act(&mut self, r: &Row, what: &str) {
        if self.act_req.is_some() || self.sample.is_some() {
            return;
        }
        let arg = serde_json::json!({"id": r.id, "do": what}).to_string();
        self.act_msg = None;
        self.act_req = Some((crate::mailbox::submit("act", &arg), r.id.clone(), what.to_string()));
    }

    fn refresh_drafts(&mut self, force: bool) {
        if self.sample.is_some() {
            return;
        }
        if force || self.drafts_at.is_none_or(|t| t.elapsed().as_secs() >= 2) {
            self.drafts = maildraft::pending();
            self.drafts_at = Some(std::time::Instant::now());
        }
    }

    fn poll_job(&mut self) {
        let Some((kind, j)) = &self.job else { return };
        let kind = *kind;
        let Some(r) = maildraft::take(j) else { return };
        self.job = None;
        self.refresh_drafts(true);
        match (kind, r) {
            ("make", Ok(code)) => {
                self.job_msg = None;
                self.pane = maildraft::load(&code).map(Pane::Draft).unwrap_or(Pane::Drafts);
            }
            ("send", Ok(m)) => {
                self.job_msg = Some((m, false));
                self.pane = Pane::Drafts;
                self.pending_refresh = true;
            }
            (_, Ok(m)) => {
                self.job_msg = Some((m, false));
                self.pane = Pane::Drafts;
            }
            (_, Err(e)) => {
                self.job_msg = Some((e, true));
                if let Pane::Draft(d) = &self.pane {
                    if let Ok(d2) = maildraft::load(&d.code) {
                        self.pane = Pane::Draft(d2);
                    }
                }
            }
        }
    }

    fn poll(&mut self) {
        self.poll_job();
        if let Some((id, tid, what)) = self.act_req.clone() {
            if let Some(r) = crate::mailbox::result(id) {
                self.act_req = None;
                let name = crate::mailbox::act_name(&what).unwrap_or("");
                match r {
                    Ok(_) => {
                        crate::mailbox::log_act("Anh (HUD)", &what, "", &tid, "", "xong");
                        self.act_msg = Some((format!("Đã {name}."), false));
                        if what == "archive" || what == "trash" {
                            if self.sel.as_ref().is_some_and(|s| s.id == tid) {
                                self.sel = None;
                            }
                            for list in [self.rows.as_mut().map(|x| &mut x.1), self.sample.as_mut()].into_iter().flatten() {
                                list.retain(|x| x.id != tid);
                            }
                        }
                        if what == "unread" {
                            if let Some(x) = self.rows.as_mut().and_then(|x| x.1.iter_mut().find(|x| x.id == tid)) {
                                x.unread = true;
                            }
                        }
                        self.pending_refresh = true;
                    }
                    Err(e) => {
                        crate::mailbox::log_act("Anh (HUD)", &what, "", &tid, "", &format!("lỗi: {e}"));
                        self.act_msg = Some((format!("Chưa {name} được: {e}"), true));
                    }
                }
            }
        }
        if let Some((id, q)) = self.list_req.clone() {
            if let Some(r) = crate::mailbox::result(id) {
                self.list_req = None;
                match r {
                    Ok(v) => {
                        let rows = crate::mailbox::rows_from(&v);
                        crate::mailbox::remember(&rows);
                        self.rows = Some((q, rows));
                    }
                    Err(e) => self.list_err = e,
                }
            }
        }
        if let Some((id, k)) = self.read_req.clone() {
            if let Some(r) = crate::mailbox::result(id) {
                self.read_req = None;
                match r {
                    Ok(v) => {
                        if self.threads.len() > 40 {
                            self.threads.clear();
                        }
                        self.threads.insert(k, crate::mailbox::thread_from(&v));
                    }
                    Err(e) => self.read_err = Some((k, e)),
                }
            }
        }
    }

    /// Ban xem truoc (bo kiem bo cuc): thu mau, mo san 1 thu
    pub fn preview_sample(&mut self) {
        if self.sample.is_some() {
            return;
        }
        let mk = |i: usize, f: &str, s: &str, sn: &str, d: &str, u: bool| Row { id: format!("18c2f0a1b2c3d4{i:02x}"), from: f.into(), email: "thu@vi-du.vn".into(), n: 1, subj: s.into(), snip: sn.into(), date: d.into(), unread: u, ..Default::default() };
        let rows = vec![
            mk(1, "Ngân hàng ABC", "Sao kê tài khoản tháng 12/2026", "Kính gửi Quý khách, sao kê tháng 12 đã sẵn sàng để xem trên ứng dụng…", "22:50", true),
            mk(2, "Google", "Cảnh báo bảo mật: đăng nhập mới trên Windows", "Chúng tôi phát hiện một lần đăng nhập mới vào Tài khoản Google của bạn", "21:14", true),
            mk(3, "Shopee", "Đơn hàng #2612 đang được giao", "Đơn hàng của bạn đã rời kho và sẽ đến trong hôm nay", "18:02", false),
            mk(4, "Chị Hoa", "Lịch họp tuần sau", "Anh xem giúp em lịch thứ Hai nhé, có gì báo em", "14 thg 12", false),
            mk(5, "GitHub", "[AgentBot] Bản build mới đã sẵn sàng với tiêu đề thật dài để thử cắt chữ", "Build #128 passed", "13 thg 12", false),
        ];
        let t = Thread {
            subj: rows[0].subj.clone(),
            msgs: vec![crate::mailbox::Part {
                from: "Ngân hàng ABC <thu@vi-du.vn>".into(),
                date: "14 thg 12, 2026 lúc 22:50".into(),
                to: "Tới: anh An".into(),
                body: "Kính gửi Quý khách,\n\nSao kê tài khoản tháng 12/2026 đã sẵn sàng. Quý khách vui lòng đăng nhập ứng dụng để xem chi tiết [1].\n\nTrân trọng,\nVietcombank".into(),
            }],
            links: vec!["https://example.com/".into()],
        };
        self.threads.insert(key(&rows[0]), t);
        self.sel = Some(rows[0].clone());
        self.sample = Some(rows);
        let d = Draft {
            code: "D4821".into(),
            to: vec!["hoa.nguyen@example.com".into()],
            subject: "Lịch họp tuần sau".into(),
            body: "Chào chị Hoa,\n\nAnh xem rồi, thứ Hai 9h ổn nhé. Có gì thay đổi chị báo anh.\n\nAn".into(),
            reply: "18c2f0a1b2c3d404".into(),
            reply_of: "Chị Hoa <hoa.nguyen@example.com> — Lịch họp tuần sau".into(),
            by: "Primary".into(),
            state: "wait".into(),
            ..Default::default()
        };
        self.drafts = vec![d.clone()];
        self.pane = match std::env::var("DCB_PREVIEW_MAILPANE").unwrap_or_default().as_str() {
            "compose" => Pane::Compose(Form { to: "hoa.nguyen@example.com".into(), subject: "Lịch họp tuần sau".into(), body: d.body.clone(), ..Default::default() }),
            "drafts" => Pane::Drafts,
            "draft" => Pane::Draft(d),
            _ => Pane::Read,
        };
    }

    fn start_make(&mut self, f: &Form) {
        if self.job.is_some() || self.sample.is_some() {
            return;
        }
        let d = (|| -> anyhow::Result<Draft> {
            Ok(Draft {
                to: if f.reply.is_empty() { maildraft::split_addrs(&f.to)? } else { vec![] },
                cc: if f.reply.is_empty() { maildraft::split_addrs(&f.cc)? } else { vec![] },
                subject: f.subject.trim().to_string(),
                body: f.body.clone(),
                reply: f.reply.clone(),
                by: "Anh (HUD)".into(),
                ..Default::default()
            })
        })();
        match d {
            Err(e) => self.job_msg = Some((format!("{e:#}"), true)),
            Ok(d) => {
                let edit = Some(f.edit.clone()).filter(|x| !x.is_empty());
                self.job_msg = None;
                self.job = Some(("make", maildraft::spawn_job(async move {
                    let d = maildraft::make(d, edit).await?;
                    crate::paths::log_line("security.log", &format!("Anh (HUD) soạn thư nháp {} tới {}", d.code, d.to.join(", ")));
                    Ok(d.code)
                })));
            }
        }
    }

    fn start_send(&mut self, code: &str) {
        if self.job.is_some() || self.sample.is_some() {
            return;
        }
        let code = code.to_string();
        self.job_msg = None;
        self.job = Some(("send", maildraft::spawn_job(async move { maildraft::send(&code, "Anh (HUD)", "").await })));
    }

    /// Khung soan thu
    fn compose_ui(&mut self, ui: &mut egui::Ui, mut f: Form) {
        let busy = self.job.is_some();
        let title = if !f.edit.is_empty() { format!("SỬA THƯ NHÁP {}", f.edit) } else if f.reply.is_empty() { "SOẠN THƯ MỚI".into() } else { "TRẢ LỜI THƯ".into() };
        ui.label(RichText::new(title).family(bold()).size(fs(15.0)).color(acc_c()));
        ui.add_space(4.0);
        let lw = fs(70.0);
        let fw = (ui.available_width() - lw - fs(8.0)).max(fs(80.0));
        let row = |ui: &mut egui::Ui, name: &str, v: &mut String, hint: &str| {
            ui.horizontal(|ui| {
                ui.add_sized([lw, fs(22.0)], egui::Label::new(RichText::new(name).family(bold()).size(fs(12.5)).color(mute_c())));
                ui.add(egui::TextEdit::singleline(v).hint_text(hint).desired_width(fw));
            });
        };
        if f.reply.is_empty() {
            row(ui, "TỚI", &mut f.to, "địa chỉ, cách nhau dấu phẩy");
            row(ui, "CC", &mut f.cc, "(không bắt buộc)");
            row(ui, "TIÊU ĐỀ", &mut f.subject, "");
        } else {
            ui.label(RichText::new(format!("Trả lời: {}", f.reply_of)).size(fs(12.5)).color(mute_c()));
            ui.label(RichText::new("Người nhận do Gmail điền; anh sẽ thấy trong bản xem trước.").size(fs(12.0)).color(mute_c()));
        }
        ui.add_space(4.0);
        let bh = (ui.available_height() - fs(60.0)).max(fs(80.0));
        egui::ScrollArea::vertical().id_salt("hud-mail-compose").max_height(bh).auto_shrink([false, true]).show(ui, |ui| {
            ui.add(egui::TextEdit::multiline(&mut f.body).hint_text("Nội dung thư").desired_width(ui.available_width() - 2.0).desired_rows(8));
        });
        ui.add_space(6.0);
        let mut next: Option<Pane> = None;
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled_ui(!busy, |ui| {
                if primary_btn(ui, "XEM TRƯỚC").on_hover_text("Tạo thư nháp và xem trước — chưa gửi").clicked() {
                    self.start_make(&f);
                }
                if ui.button(RichText::new("HUỶ").family(bold())).clicked() {
                    next = Some(if f.edit.is_empty() { Pane::Read } else { maildraft::load(&f.edit).map(Pane::Draft).unwrap_or(Pane::Drafts) });
                }
            });
            if busy {
                ui.spinner();
                ui.label(RichText::new(if f.reply.is_empty() { "Đang lưu nháp…" } else { "Đang hỏi Gmail người nhận…" }).size(fs(12.0)).color(mute_c()));
            } else if let Some((m, err)) = &self.job_msg {
                ui.label(RichText::new(m).size(fs(12.0)).color(if *err { warn_c() } else { mute_c() }));
            }
        });
        self.pane = next.unwrap_or(Pane::Compose(f));
    }

    /// Danh sach thu nhap cho gui
    fn drafts_ui(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new(format!("THƯ NHÁP CHỜ GỬI ({})", self.drafts.len())).family(bold()).size(fs(15.0)).color(acc_c()));
        if let Some((m, err)) = &self.job_msg {
            ui.label(RichText::new(m).size(fs(12.5)).color(if *err { warn_c() } else { mute_c() }));
        }
        ui.add_space(4.0);
        if self.drafts.is_empty() {
            ui.label(RichText::new("Không có thư nháp nào.").color(mute_c()));
            return;
        }
        let mut open: Option<Draft> = None;
        egui::ScrollArea::vertical().id_salt("hud-mail-drafts").auto_shrink([false, false]).show(ui, |ui| {
            let w = (ui.available_width() - 2.0).max(10.0);
            let (s1, s2) = (fs(14.0), fs(12.5));
            let rh = s1 * 1.45 + s2 * 1.45 + fs(10.0);
            for d in &self.drafts {
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, rh), Sense::click());
                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                if resp.hovered() {
                    ui.painter().rect_filled(rect.shrink(1.0), 3.0, hover_c());
                }
                let x0 = rect.left() + fs(8.0);
                let tw = rect.width() - fs(16.0);
                let tag = match d.state.as_str() {
                    "uncertain" => " · CHƯA CHẮC ĐÃ GỬI",
                    "sending" => " · ĐANG GỬI",
                    _ => "",
                };
                let g1 = line(ui, &format!("{} · {}{} · {}", d.code, if d.by == "Primary" { "bot soạn" } else { "anh soạn" }, tag, d.to.join(", ")), s1, bold(), text_c(), tw);
                ui.painter().galley(egui::pos2(x0, rect.top() + fs(5.0)), g1, text_c());
                let subj = if d.reply.is_empty() { d.subject.clone() } else { format!("Trả lời: {}", d.reply_of) };
                let g2 = line(ui, &subj, s2, egui::FontFamily::Proportional, mute_c(), tw);
                ui.painter().galley(egui::pos2(x0, rect.top() + fs(5.0) + s1 * 1.45), g2, mute_c());
                if resp.clicked() {
                    open = Some(d.clone());
                }
            }
        });
        if let Some(d) = open {
            self.job_msg = None;
            self.pane = Pane::Draft(d);
        }
    }

    /// 1 thu nhap: ban xem truoc + GUI / SUA / HUY
    fn draft_ui(&mut self, ui: &mut egui::Ui, d: Draft) {
        let busy = self.job.is_some();
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(format!("THƯ NHÁP {}", d.code)).family(bold()).size(fs(15.0)).color(acc_c()));
            ui.label(RichText::new(if d.by == "Primary" { "· bot soạn, chờ anh duyệt" } else { "· anh soạn" }).size(fs(12.5)).color(mute_c()));
        });
        let kv = |ui: &mut egui::Ui, k: &str, v: &str| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(k).family(bold()).size(fs(12.5)).color(mute_c()));
                ui.label(RichText::new(v).size(fs(13.0)).color(text_c()));
            });
        };
        if !d.reply.is_empty() {
            kv(ui, "TRẢ LỜI", &d.reply_of);
        }
        kv(ui, "TỚI", &d.to.join(", "));
        if !d.cc.is_empty() {
            kv(ui, "CC", &d.cc.join(", "));
        }
        if d.reply.is_empty() {
            kv(ui, "TIÊU ĐỀ", if d.subject.is_empty() { "(không có tiêu đề)" } else { &d.subject });
        }
        if !d.note.is_empty() {
            ui.label(RichText::new(&d.note).size(fs(12.5)).color(warn_c()));
        }
        ui.add_space(4.0);
        let mut act: Option<&str> = None;
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled_ui(!busy && d.state != "sending", |ui| {
                let uncertain = d.state == "uncertain";
                let armed = self.resend_arm.is_some_and(|t| t.elapsed().as_secs() < 5);
                let gl = if uncertain && armed { "BẤM LẦN NỮA ĐỂ GỬI LẠI" } else if uncertain { "GỬI LẠI" } else { "GỬI" };
                let hint = if uncertain { "Lần gửi trước chưa chắc đã đi — xem mục Đã gửi trong Gmail trước" } else { "Gửi thư này ngay" };
                if primary_btn(ui, gl).on_hover_text(hint).clicked() {
                    if uncertain && !armed {
                        self.resend_arm = Some(std::time::Instant::now());
                    } else {
                        self.resend_arm = None;
                        act = Some("send");
                    }
                }
                if ui.button(RichText::new("SỬA").family(bold())).clicked() {
                    act = Some("edit");
                }
                if ui.button(RichText::new("HUỶ NHÁP").family(bold()).color(warn_c())).clicked() {
                    act = Some("cancel");
                }
                if ui.button(RichText::new("← DANH SÁCH NHÁP").family(bold())).clicked() {
                    act = Some("list");
                }
            });
            if busy {
                ui.spinner();
                ui.label(RichText::new("Đang gửi…").size(fs(12.0)).color(mute_c()));
            } else if let Some((m, err)) = &self.job_msg {
                ui.label(RichText::new(m).size(fs(12.0)).color(if *err { warn_c() } else { mute_c() }));
            }
        });
        ui.add_space(4.0);
        ui.separator();
        egui::ScrollArea::vertical().id_salt(("hud-mail-draft", d.code.as_str())).auto_shrink([false, false]).show(ui, |ui| {
            ui.add(egui::Label::new(RichText::new(d.body.trim()).size(fs(14.0)).color(text_c())).selectable(true).wrap());
        });
        match act {
            Some("send") => self.start_send(&d.code),
            Some("edit") => {
                self.job_msg = None;
                self.pane = Pane::Compose(Form { reply: d.reply.clone(), reply_of: d.reply_of.clone(), to: d.to.join(", "), cc: d.cc.join(", "), subject: d.subject.clone(), body: d.body.clone(), edit: d.code.clone() });
            }
            Some("cancel") if self.sample.is_none() => {
                let r = maildraft::cancel(&d.code, "Anh (HUD)", "");
                self.job_msg = Some(match r {
                    Ok(m) => (m, false),
                    Err(e) => (format!("{e:#}"), true),
                });
                self.refresh_drafts(true);
                self.pane = Pane::Drafts;
            }
            Some("list") => {
                self.job_msg = None;
                self.pane = Pane::Drafts;
            }
            _ => {}
        }
    }

    /// Ve hop thu trong khung HUD. `br`: khung Gmail an (trang thai, danh sach Hop thu den, dang nhap cho bot)
    pub fn ui(&mut self, ui: &mut egui::Ui, br: &mut Browser) {
        self.poll();
        self.refresh_drafts(false);
        let st = br.state(0);
        let wm = br.mail.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let preview = self.sample.is_some();
        if std::mem::take(&mut self.pending_refresh) {
            br.refresh_inbox();
            self.load();
        }
        let logged = if preview { Some(true) } else { st.logged_in };
        // ---- thanh tren: bo loc, tim, lam moi
        ui.horizontal_wrapped(|ui| {
            for (i, (name, _)) in FILTERS.iter().enumerate() {
                if ui.selectable_label(self.filter == i, RichText::new(*name).family(bold()).size(fs(13.0))).clicked() && self.filter != i {
                    self.filter = i;
                    self.load();
                }
            }
            ui.separator();
            let te = ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Tìm thư kiểu Gmail (vd: from:bank sao kê)").desired_width(fs(240.0)));
            let enter = te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (ui.button(RichText::new("TÌM").family(bold())).clicked() || enter) && !self.search.trim().is_empty() {
                self.filter = SEARCH;
                self.load();
            }
            if ui.button(RichText::new("⟳ LÀM MỚI").family(bold())).clicked() {
                if self.query().is_empty() { br.refresh_inbox() } else { self.load() }
            }
            ui.separator();
            if primary_btn(ui, "✎ SOẠN THƯ").clicked() && self.job.is_none() {
                self.job_msg = None;
                self.pane = Pane::Compose(Form::default());
            }
            let nd = self.drafts.len();
            if nd > 0 && ui.selectable_label(matches!(self.pane, Pane::Drafts | Pane::Draft(_)), RichText::new(format!("NHÁP CHỜ GỬI ({nd})")).family(bold()).size(fs(13.0)).color(warn_c())).clicked() {
                self.job_msg = None;
                self.pane = Pane::Drafts;
            }
        });
        // ---- dong trang thai
        let unread = wm.full.or(st.unread);
        let status = match logged {
            Some(true) => format!(
                "{}{}{}",
                unread.map(|n| format!("{n} thư chưa đọc trong Hộp thư đến")).unwrap_or_else(|| "Đang lấy số thư…".into()),
                if wm.at.is_empty() { String::new() } else { format!(" · cập nhật {}", wm.at) },
                if self.filter == SEARCH { format!(" · kết quả tìm \"{}\"", self.query()) } else { String::new() }
            ),
            Some(false) => "Gmail của bot đang bị đăng xuất.".into(),
            None => "Đang mở Gmail ngầm…".into(),
        };
        ui.label(RichText::new(status).color(mute_c()).size(fs(12.5)));
        ui.add_space(6.0);
        if logged == Some(false) {
            ui.label(RichText::new("Anh đăng nhập Gmail một lần cho bot. Khung đăng nhập của Google chỉ hiện lúc này; bot không nhập mật khẩu, không đọc cookie / token.").color(text_c()));
            ui.add_space(6.0);
            if ui.button(RichText::new("ĐĂNG NHẬP GMAIL CHO BOT").family(bold()).color(acc_c())).clicked() {
                br.login = Some(0);
                br.want = true;
            }
            return;
        }
        if logged.is_none() {
            br.want = true;
            ui.spinner();
            return;
        }
        // ---- danh sach | noi dung
        let rows: Vec<Row> = if let Some(s) = &self.sample {
            s.clone()
        } else if self.query().is_empty() {
            wm.rows.clone()
        } else {
            self.rows.as_ref().filter(|(q, _)| *q == self.query()).map(|x| x.1.clone()).unwrap_or_default()
        };
        let full = ui.available_rect_before_wrap();
        let h = full.height().max(fs(160.0));
        let gap = fs(14.0);
        let lw = ((full.width() - gap) * 0.42).max(fs(220.0)).min(full.width() * 0.6);
        let left = egui::Rect::from_min_size(full.min, egui::vec2(lw, h));
        let right = egui::Rect::from_min_max(egui::pos2(left.right() + gap, full.top()), egui::pos2(full.right(), full.top() + h));
        ui.allocate_rect(egui::Rect::from_min_size(full.min, egui::vec2(full.width(), h)), Sense::hover());
        ui.painter().line_segment([egui::pos2(left.right() + gap * 0.5, full.top()), egui::pos2(left.right() + gap * 0.5, full.top() + h)], egui::Stroke::new(1.0, border_c()));
        let mut clicked: Option<Row> = None;
        let mut lui = ui.new_child(egui::UiBuilder::new().max_rect(left).layout(egui::Layout::top_down(egui::Align::Min)));
        lui.set_clip_rect(left.intersect(ui.clip_rect()));
        if self.list_req.is_some() && !self.query().is_empty() {
            lui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new("Đang lấy danh sách…").color(mute_c()));
            });
        } else if !self.list_err.is_empty() && !self.query().is_empty() {
            lui.label(RichText::new(format!("Chưa lấy được danh sách: {}", self.list_err)).color(warn_c()));
        } else if rows.is_empty() {
            let msg = if self.query().is_empty() && wm.at.is_empty() { "Đang lấy thư…" } else { "Không có thư nào." };
            lui.label(RichText::new(msg).color(mute_c()));
        } else {
            egui::ScrollArea::vertical().id_salt("hud-mail-list").auto_shrink([false, false]).show(&mut lui, |ui| {
                // hep hon vung cuon 2px: dong thu nam han trong vung cuon (bo kiem bo cuc)
                let w = (ui.available_width() - 2.0).max(10.0);
                let (s1, s2) = (fs(14.0), fs(12.5));
                let rh = s1 * 1.45 + s2 * 1.45 * 2.0 + fs(10.0);
                let sel = self.sel.as_ref().map(key);
                for r in &rows {
                    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, rh), Sense::click());
                    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                    if !ui.is_rect_visible(rect) {
                        continue;
                    }
                    let on = sel.as_deref() == Some(key(r).as_str());
                    let p = ui.painter();
                    if on || resp.hovered() {
                        p.rect_filled(rect.shrink(1.0), 3.0, if on { card_c() } else { hover_c() });
                    }
                    if on {
                        p.rect_stroke(rect.shrink(1.0), 3.0, egui::Stroke::new(1.2, acc_c()), egui::StrokeKind::Inside);
                    }
                    let x0 = rect.left() + fs(16.0);
                    let tw = rect.right() - fs(8.0) - x0;
                    let y1 = rect.top() + fs(5.0);
                    if r.unread {
                        p.circle_filled(egui::pos2(rect.left() + fs(7.0), y1 + s1 * 0.7), fs(3.5), acc_c());
                    }
                    let dg = line(ui, &r.date, s2, egui::FontFamily::Proportional, mute_c(), tw * 0.35);
                    p.galley(egui::pos2(rect.right() - fs(8.0) - dg.size().x, y1 + (s1 - s2) * 0.6), dg.clone(), mute_c());
                    let fam = if r.unread { bold() } else { egui::FontFamily::Proportional };
                    let who = if r.n > 1 { format!("{} ({})", r.from, r.n) } else { r.from.clone() };
                    let fg = line(ui, &who, s1, fam.clone(), text_c(), tw - dg.size().x - fs(10.0));
                    p.galley(egui::pos2(x0, y1), fg, text_c());
                    let sg = line(ui, &r.subj, s2, fam, if r.unread { text_c() } else { text_c().gamma_multiply(0.85) }, tw);
                    p.galley(egui::pos2(x0, y1 + s1 * 1.45), sg, text_c());
                    let ng = line(ui, &r.snip, s2, egui::FontFamily::Proportional, mute_c(), tw);
                    p.galley(egui::pos2(x0, y1 + s1 * 1.45 + s2 * 1.45), ng, mute_c());
                    if resp.clicked() {
                        clicked = Some(r.clone());
                    }
                }
            });
        }
        if let Some(r) = clicked {
            self.pane = Pane::Read;
            self.open(&r);
        }
        // ---- noi dung thu
        let mut rui = ui.new_child(egui::UiBuilder::new().max_rect(right).layout(egui::Layout::top_down(egui::Align::Min)));
        rui.set_clip_rect(right.intersect(ui.clip_rect()));
        if self.job.is_some() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
        }
        match self.pane.clone() {
            Pane::Compose(f) => return self.compose_ui(&mut rui, f),
            Pane::Drafts => return self.drafts_ui(&mut rui),
            Pane::Draft(d) => return self.draft_ui(&mut rui, d),
            Pane::Read => {}
        }
        let Some(r) = self.sel.clone() else {
            rui.label(RichText::new("Chọn một thư bên trái để đọc.").color(mute_c()));
            return;
        };
        let k = key(&r);
        rui.label(RichText::new(if r.subj.is_empty() { "(không có tiêu đề)" } else { &r.subj }).family(bold()).size(fs(17.0)).color(text_c()));
        // nut thao tac (anh bam = anh ra lenh; ghi security.log). Thung rac bam 2 lan. Khong co xoa vinh vien.
        let busy = self.act_req.is_some();
        let mut do_act: Option<&str> = None;
        rui.horizontal_wrapped(|ui| {
            ui.add_enabled_ui(!busy && !r.id.is_empty(), |ui| {
                if ui.add(egui::Button::new(RichText::new("↩ TRẢ LỜI").family(bold()).size(fs(12.0)).color(super::on_acc())).fill(ui.visuals().selection.bg_fill)).clicked() {
                    do_act = Some("reply");
                }
                if ui.button(RichText::new("ĐÁNH DẤU CHƯA ĐỌC").family(bold()).size(fs(12.0))).clicked() {
                    do_act = Some("unread");
                }
                let in_inbox = self.filter < SEARCH;
                if in_inbox {
                    if ui.button(RichText::new("LƯU TRỮ").family(bold()).size(fs(12.0))).on_hover_text("Bỏ khỏi Hộp thư đến, vẫn còn trong Tất cả thư").clicked() {
                        do_act = Some("archive");
                    }
                } else if ui.button(RichText::new("VỀ HỘP THƯ ĐẾN").family(bold()).size(fs(12.0))).clicked() {
                    do_act = Some("inbox");
                }
                let armed = self.trash_arm.as_ref().is_some_and(|(k2, t)| *k2 == k && t.elapsed().as_secs() < 5);
                let tl = if armed { "BẤM LẦN NỮA ĐỂ CHUYỂN VÀO THÙNG RÁC" } else { "THÙNG RÁC" };
                if ui.button(RichText::new(tl).family(bold()).size(fs(12.0)).color(warn_c())).on_hover_text("Chuyển vào Thùng rác (Gmail giữ 30 ngày, khôi phục được)").clicked() {
                    if armed {
                        self.trash_arm = None;
                        do_act = Some("trash");
                    } else {
                        self.trash_arm = Some((k.clone(), std::time::Instant::now()));
                    }
                }
            });
            if busy {
                ui.spinner();
            } else if let Some((m, err)) = &self.act_msg {
                ui.label(RichText::new(m).size(fs(12.0)).color(if *err { warn_c() } else { mute_c() }));
            }
        });
        match do_act {
            Some("reply") => {
                self.job_msg = None;
                self.pane = Pane::Compose(Form { reply: r.id.clone(), reply_of: format!("{} <{}> — {}", r.from, r.email, r.subj), ..Default::default() });
            }
            Some(w) => self.act(&r, w),
            None => {}
        }
        rui.add_space(4.0);
        if let Some(t) = self.threads.get(&k) {
            egui::ScrollArea::vertical().id_salt(("hud-mail-read", k.as_str())).auto_shrink([false, false]).show(&mut rui, |ui| {
                for (i, m) in t.msgs.iter().enumerate() {
                    if i > 0 {
                        ui.add_space(6.0);
                        ui.separator();
                    }
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(&m.from).family(bold()).color(acc_c()));
                        ui.label(RichText::new(&m.date).size(fs(12.0)).color(mute_c()));
                    });
                    if !m.to.is_empty() {
                        ui.label(RichText::new(&m.to).size(fs(12.0)).color(mute_c()));
                    }
                    ui.add_space(4.0);
                    ui.add(egui::Label::new(RichText::new(&m.body).color(text_c()).size(fs(14.0))).selectable(true).wrap());
                }
                if !t.links.is_empty() {
                    ui.add_space(8.0);
                    ui.separator();
                    ui.label(RichText::new(format!("LINK TRONG THƯ ({}) · mở bằng trình duyệt của anh", t.links.len())).family(bold()).size(fs(12.0)).color(mute_c()));
                    for (i, l) in t.links.iter().enumerate() {
                        let host = l.split("//").nth(1).and_then(|x| x.split(['/', '?', '#']).next()).unwrap_or(l);
                        ui.hyperlink_to(RichText::new(format!("[{}] {host}", i + 1)).size(fs(12.5)), l).on_hover_text(l);
                    }
                }
            });
        } else if self.read_err.as_ref().is_some_and(|e| e.0 == k) {
            let e = self.read_err.as_ref().map(|x| x.1.clone()).unwrap_or_default();
            rui.label(RichText::new(format!("Chưa mở được thư: {e}")).color(warn_c()));
            if rui.button(RichText::new("THỬ LẠI").family(bold())).clicked() {
                self.open(&r);
            }
        } else {
            rui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new("Đang mở thư…").color(mute_c()));
            });
            if self.read_req.is_none() {
                self.open(&r);
            }
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
        }
        if self.list_req.is_some() || self.read_req.is_some() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
        }
    }
}
