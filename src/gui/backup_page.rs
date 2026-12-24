//! Tab "Sao lưu" trong app DCB (anh yeu cau 14/12/2026).
//! Moi viec cham (PowerShell Task Scheduler, nen zip, do o dia mang) chay o luong rieng, UI khong dung.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use super::*;
use crate::backup::{self, DestKind, DriveInfo, Job, SchedKind, Status, TaskInfo};

#[derive(Default)]
pub(super) struct BkUi {
    loaded: bool,
    jobs_mt: Option<std::time::SystemTime>,
    jobs: Vec<Job>,
    status: HashMap<String, Status>,
    status_at: Option<Instant>,
    tasks: Arc<Mutex<HashMap<String, TaskInfo>>>,
    tasks_busy: Arc<std::sync::atomic::AtomicBool>,
    tasks_loaded: Arc<std::sync::atomic::AtomicBool>,
    sync_ok: Option<(Instant, String)>,
    tasks_at: Option<Instant>,
    drives: Arc<Mutex<Vec<DriveInfo>>>,
    drives_at: Option<Instant>,
    onedrive: Option<String>,
    gdrive: Arc<Mutex<Option<String>>>,
    edit: Option<Job>,
    edit_new: bool,
    extra_text: String,
    edit_err: String,
    /// id -> dong tien do (dang chay)
    running: Arc<Mutex<HashMap<String, String>>>,
    msg: Arc<Mutex<String>>,
    del: Option<String>,
    sync_busy: Arc<std::sync::atomic::AtomicBool>,
    /// Mat khau file nen: o nhap (chi trong bo nho, xoa ngay sau khi luu/huy)
    pw_cur: String,
    pw_new: String,
    pw_again: String,
    pw_form: bool,
    pw_msg: Option<(bool, String)>,
    pw_set: Option<(Instant, bool, Option<String>)>,
    /// ket qua lam moi ket sau khi tao/doi mat khau (luong rieng)
    pw_vault: Arc<Mutex<Option<(bool, String)>>>,
}

/// Ghi de 0 roi xoa — khong de mat khau nam lai trong bo nho cua o nhap
fn wipe(s: &mut String) {
    // SAFETY: byte 0 la UTF-8 hop le
    unsafe { s.as_bytes_mut().fill(0) };
    s.clear();
}

enum Act {
    Run(String),
    Edit(Job),
    Toggle(String),
    AskDel(String),
    Del(String),
    NoDel,
}

impl BkUi {
    /// Che do xem truoc: mo khung them ban sao luu 1 lan. Tra ve true neu vua mo.
    pub(super) fn preview_edit(&mut self) -> bool {
        let Ok(v) = std::env::var("DCB_PREVIEW_BKEDIT") else { return false };
        if self.edit.is_some() {
            return false;
        }
        let mut j = Job::default();
        match v.as_str() {
            "drive" => j.dest = backup::default_dest(DestKind::Drive),
            "gdrive" => j.dest = backup::Dest { kind: DestKind::GoogleDrive, ..Default::default() },
            _ => {}
        }
        self.edit_new = true;
        self.edit = Some(j);
        true
    }

    /// Co ban sao luu nao lan gan nhat loi (cham do o menu trai)
    pub(super) fn any_failed(&mut self) -> bool {
        if self.status_at.is_none_or(|t| t.elapsed() > Duration::from_secs(10)) {
            self.status = backup::load_status();
            if !self.loaded {
                self.jobs = backup::load_jobs();
            }
            self.status_at = Some(Instant::now());
        }
        self.jobs.iter().any(|j| self.status.get(&j.id).is_some_and(|s| !s.ok)) || (self.jobs.iter().any(|j| j.enabled && j.zip && j.encrypt) && !self.pass_state().0)
    }

    /// (da tao?, luc tao/doi) — doc lai moi 5 giay
    fn pass_state(&mut self) -> (bool, Option<String>) {
        if self.pw_set.as_ref().is_none_or(|x| x.0.elapsed() > Duration::from_secs(5)) {
            self.pw_set = Some((Instant::now(), backup::pass::is_set(), backup::pass::set_at()));
        }
        let x = self.pw_set.as_ref().unwrap();
        (x.1, x.2.clone())
    }

    fn pass_card(&mut self, ui: &mut egui::Ui) {
        let (set, at) = self.pass_state();
        card(ui, "Mật khẩu file nén", |ui| {
            ui.label(RichText::new("Anh tự tạo mật khẩu này. Bản sao lưu bật mã hoá sẽ thành file .7z mã hoá AES-256, ẩn cả tên file bên trong. Mở bằng 7-Zip, nhập đúng mật khẩu này.").color(mute_c()));
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if set {
                    ui.label(RichText::new("✓").color(ok_c()));
                    ui.label(RichText::new(format!("Đã tạo{}", at.map(|a| format!(" (lần đổi gần nhất {a})")).unwrap_or_default())).color(ok_c()));
                } else {
                    ui.label(RichText::new("!").color(warn_c()));
                    ui.label(RichText::new("Chưa tạo. Bản sao lưu bật mã hoá sẽ báo lỗi, không bao giờ tự nén không mật khẩu.").color(warn_c()));
                }
            });
            if set && !self.pw_form
                && ui.button("Đổi mật khẩu").clicked() {
                    self.pw_form = true;
                    self.pw_msg = None;
                }
            if !set || self.pw_form {
                ui.add_space(6.0);
                egui::Grid::new("bk_pw").num_columns(2).min_col_width(label_w(ui)).spacing([12.0, 8.0]).show(ui, |ui| {
                    if set {
                        ui.label("Mật khẩu hiện tại");
                        ui.add(egui::TextEdit::singleline(&mut self.pw_cur).password(true).desired_width(fs(260.0)));
                        ui.end_row();
                    }
                    ui.label(if set { "Mật khẩu mới" } else { "Mật khẩu" });
                    ui.add(egui::TextEdit::singleline(&mut self.pw_new).password(true).desired_width(fs(260.0)).hint_text(format!("ít nhất {} ký tự", backup::pass::MIN_LEN)));
                    ui.end_row();
                    ui.label("Nhập lại");
                    ui.add(egui::TextEdit::singleline(&mut self.pw_again).password(true).desired_width(fs(260.0)));
                    ui.end_row();
                });
                ui.add_space(6.0);
                let mut done = false;
                ui.horizontal(|ui| {
                    if ui.add(egui::Button::new(RichText::new(if set { "Đổi mật khẩu" } else { "Tạo mật khẩu" }).color(super::on_acc())).fill(bf(acc_c())).stroke(bs(acc_c()))).clicked() {
                        let cur = if set { Some(self.pw_cur.as_str()) } else { None };
                        match backup::pass::set(cur, &self.pw_new, &self.pw_again) {
                            Ok(()) => {
                                self.pw_msg = Some((true, if set { "Đã đổi mật khẩu. Bản sao lưu và két từ giờ dùng mật khẩu mới; file cũ vẫn mở bằng mật khẩu cũ.".into() } else { "Đã tạo mật khẩu. Hãy ghi lại ở nơi an toàn.".into() }));
                                done = true;
                                // ket dung chung mat khau: ma hoa lai ngay bang mat khau moi
                                *self.pw_vault.lock().unwrap_or_else(|e| e.into_inner()) = Some((true, "Đang mã hoá lại két vault.dcb bằng mật khẩu mới…".into()));
                                let out = self.pw_vault.clone();
                                let c = ui.ctx().clone();
                                std::thread::spawn(move || {
                                    let r = match crate::vault::refresh_shared() {
                                        Ok(k) => (true, format!("Két vault.dcb trên NAS đã mã hoá lại bằng mật khẩu này ({k} mục).")),
                                        Err(e) => (false, format!("Chưa mã hoá lại được két: {e:#}. Lần sao lưu tới (có chọn két) sẽ thử lại.")),
                                    };
                                    *out.lock().unwrap_or_else(|e| e.into_inner()) = Some(r);
                                    c.request_repaint();
                                });
                            }
                            Err(e) => {
                                self.pw_msg = Some((false, format!("Chưa lưu: {e}")));
                                wipe(&mut self.pw_cur);
                            }
                        }
                    }
                    if set && ui.button("Huỷ").clicked() {
                        done = true;
                        self.pw_msg = None;
                    }
                });
                if done {
                    wipe(&mut self.pw_cur);
                    wipe(&mut self.pw_new);
                    wipe(&mut self.pw_again);
                    self.pw_form = false;
                    self.pw_set = None;
                }
            }
            if let Some((ok, m)) = &self.pw_msg {
                ui.label(RichText::new(m).color(if *ok { ok_c() } else { warn_c() }));
            }
            if let Some((ok, m)) = self.pw_vault.lock().unwrap_or_else(|e| e.into_inner()).clone() {
                ui.label(RichText::new(m).color(if ok { ok_c() } else { warn_c() }));
            }
            ui.add_space(6.0);
            for t in [
                "Quên mật khẩu là KHÔNG mở được các bản sao lưu đã mã hoá. Không ai khôi phục được, kể cả DCB. Hãy ghi lại ở nơi an toàn, ví dụ trình quản lý mật khẩu.",
                "Đây cũng là mật khẩu két vault.dcb (phiên Zalo, khoá, token Telegram…). Cài lại Windows: KhoiPhuc.cmd hỏi đúng mật khẩu này, mở được két là lịch sao lưu chạy tiếp, không phải tạo lại.",
                "Đổi mật khẩu chỉ áp dụng cho bản sao lưu mới. File cũ vẫn mở bằng mật khẩu cũ.",
                "DCB giữ 1 bản mật khẩu khoá bằng tài khoản Windows này (DPAPI), để lịch chạy ngầm mã hoá được. Bản đó không bao giờ được chép ra NAS hay gửi đi.",
                "Chỉ nhập mật khẩu trong cửa sổ này. Không bao giờ gửi mật khẩu qua Zalo hay Telegram, DCB cũng không bao giờ hỏi.",
            ] {
                ui.add(egui::Label::new(RichText::new(format!("• {t}")).color(mute_c()).small()).wrap());
            }
        });
    }

    fn refresh(&mut self, ctx: &egui::Context) {
        use std::sync::atomic::Ordering;
        if !self.loaded {
            self.jobs = backup::load_jobs();
            self.onedrive = backup::onedrive_dir().map(|p| p.display().to_string());
            self.loaded = true;
        }
        // file job doi tu ngoai (CLI / Primary) -> doc lai, khong giu ban cu trong bo nho
        let mt = backup::jobs_mtime();
        if mt != self.jobs_mt {
            self.jobs = backup::load_jobs();
            self.jobs_mt = mt;
        }
        if self.status_at.is_none_or(|t| t.elapsed() > Duration::from_secs(2)) {
            self.status = backup::load_status();
            self.status_at = Some(Instant::now());
        }
        if self.tasks_at.is_none_or(|t| t.elapsed() > Duration::from_secs(20)) && !self.tasks_busy.load(Ordering::SeqCst) {
            self.tasks_at = Some(Instant::now());
            self.reload_tasks(ctx);
        }
        let want_drives = self.edit.is_some();
        if want_drives && self.drives_at.is_none_or(|t| t.elapsed() > Duration::from_secs(5)) {
            self.drives_at = Some(Instant::now());
            let (d, g, c) = (Arc::clone(&self.drives), Arc::clone(&self.gdrive), ctx.clone());
            std::thread::spawn(move || {
                let v = backup::drives();
                *g.lock().unwrap_or_else(|e| e.into_inner()) = backup::gdrive_dir(&v).map(|p| p.display().to_string());
                *d.lock().unwrap_or_else(|e| e.into_inner()) = v;
                c.request_repaint();
            });
        }
        if !self.running.lock().unwrap_or_else(|e| e.into_inner()).is_empty() {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
    }

    fn reload_tasks(&self, ctx: &egui::Context) {
        use std::sync::atomic::Ordering;
        self.tasks_busy.store(true, Ordering::SeqCst);
        let (t, b, l, c) = (Arc::clone(&self.tasks), Arc::clone(&self.tasks_busy), Arc::clone(&self.tasks_loaded), ctx.clone());
        std::thread::spawn(move || {
            let m = backup::tasks();
            *t.lock().unwrap_or_else(|e| e.into_inner()) = m;
            b.store(false, Ordering::SeqCst);
            l.store(true, Ordering::SeqCst);
            c.request_repaint();
        });
    }

    fn set_msg(&self, m: impl Into<String>) {
        *self.msg.lock().unwrap_or_else(|e| e.into_inner()) = m.into();
    }

    /// Dat / go lich o luong rieng, xong thi bao + tai lai danh sach task
    fn register_bg(&mut self, ctx: &egui::Context, job: Job, ok_msg: String, then_run: bool) {
        let (msg, c) = (Arc::clone(&self.msg), ctx.clone());
        let running = Arc::clone(&self.running);
        self.tasks_at = Some(Instant::now() - Duration::from_secs(17)); // tai lai sau ~3 giay
        std::thread::spawn(move || {
            let r = backup::register(&job);
            *msg.lock().unwrap_or_else(|e| e.into_inner()) = match r {
                Ok(()) => ok_msg,
                Err(e) => format!("Đã lưu \"{}\" nhưng đặt lịch trong Task Scheduler lỗi: {e:#}", job.name),
            };
            c.request_repaint();
            if then_run {
                run_job(job, running, msg, c);
            }
        });
    }

    fn run_bg(&mut self, ctx: &egui::Context, job: Job) {
        if self.running.lock().unwrap_or_else(|e| e.into_inner()).contains_key(&job.id) {
            return;
        }
        self.running.lock().unwrap_or_else(|e| e.into_inner()).insert(job.id.clone(), "đang bắt đầu…".into());
        let (running, msg, c) = (Arc::clone(&self.running), Arc::clone(&self.msg), ctx.clone());
        std::thread::spawn(move || run_job(job, running, msg, c));
    }
}

fn run_job(job: Job, running: Arc<Mutex<HashMap<String, String>>>, msg: Arc<Mutex<String>>, c: egui::Context) {
    running.lock().unwrap_or_else(|e| e.into_inner()).insert(job.id.clone(), "đang bắt đầu…".into());
    let (r2, c2, id) = (Arc::clone(&running), c.clone(), job.id.clone());
    let res = backup::run(&job.id, &move |p: String| {
        if !p.is_empty() {
            r2.lock().unwrap_or_else(|e| e.into_inner()).insert(id.clone(), p);
            c2.request_repaint();
        }
    });
    running.lock().unwrap_or_else(|e| e.into_inner()).remove(&job.id);
    *msg.lock().unwrap_or_else(|e| e.into_inner()) = match res {
        Ok(s) => format!("✓ Sao lưu \"{}\" xong: {} → {}", job.name, s.msg, s.file),
        Err(e) => format!("✗ Sao lưu \"{}\" lỗi: {e:#}", job.name),
    };
    c.request_repaint();
}

/// Gio ket thuc lan dong bo NAS gan nhat (dong "Ended :" cuoi trong sync-nas.log)
fn last_sync_ok() -> String {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = std::fs::File::open(paths::logs().join("sync-nas.log")) else { return String::new() };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let _ = f.seek(SeekFrom::Start(len.saturating_sub(64 * 1024)));
    let mut buf = vec![];
    let _ = f.read_to_end(&mut buf);
    let t = String::from_utf8_lossy(&buf);
    let Some(l) = t.lines().rev().find(|l| l.trim_start().starts_with("Ended :")) else { return String::new() };
    let v = l.trim_start().trim_start_matches("Ended :").trim();
    // "Monday, December 14, 2026 12:56:50 PM"
    let v = v.split_once(", ").map(|x| x.1).unwrap_or(v);
    chrono::NaiveDateTime::parse_from_str(v, "%B %d, %Y %I:%M:%S %p").map(|d| d.format("%d/%m %H:%M").to_string()).unwrap_or_else(|_| v.to_string())
}

/// Dung luong trong cua o chua duong dan (dung danh sach o da do, khong cham o mang o luong UI)
fn free_of(path: &str, drives: &[DriveInfo]) -> Option<u64> {
    let mut ch = path.trim().chars();
    let l = ch.next()?.to_ascii_uppercase();
    (ch.next() == Some(':')).then_some(())?;
    drives.iter().find(|d| d.letter == l).map(|d| d.free)
}

fn job_row(ui: &mut egui::Ui, j: &Job, st: Option<&Status>, task: Option<&TaskInfo>, run: Option<&String>, del: bool) -> Option<Act> {
    let mut act = None;
    egui::Frame::new().stroke(egui::Stroke::new(1.0, border_c())).corner_radius(10.0).inner_margin(12.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        // cua so hep: nut xuong hang rieng, khong de len ten/nhan
        let narrow = ui.available_width() < 640.0;
        let buttons = |ui: &mut egui::Ui, act: &mut Option<Act>| {
            if del {
                if ui.button("Không").clicked() {
                    *act = Some(Act::NoDel);
                }
                if ui.add(egui::Button::new(RichText::new("Xoá lịch này").color(super::on_acc())).fill(bf(err_c())).stroke(bs(err_c()))).clicked() {
                    *act = Some(Act::Del(j.id.clone()));
                }
            } else {
                if ui.button("Xoá").clicked() {
                    *act = Some(Act::AskDel(j.id.clone()));
                }
                if ui.button(if j.enabled { "Tắt" } else { "Bật" }).clicked() {
                    *act = Some(Act::Toggle(j.id.clone()));
                }
                if ui.button("Sửa").clicked() {
                    *act = Some(Act::Edit(j.clone()));
                }
                if ui.add_enabled(run.is_none(), egui::Button::new(RichText::new("Chạy ngay").color(super::on_acc())).fill(bf(acc_c())).stroke(bs(acc_c()))).clicked() {
                    *act = Some(Act::Run(j.id.clone()));
                }
            }
        };
        ui.horizontal(|ui| {
            ui.add(egui::Label::new(RichText::new(&j.name).size(fs(15.0)).family(bold())).truncate());
            chip(ui, j.enabled, if j.enabled { "Đang bật" } else { "Đang tắt" });
            if !narrow {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| buttons(ui, &mut act));
            }
        });
        if narrow {
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| buttons(ui, &mut act));
            });
        }
        if del {
            ui.label(RichText::new("Xoá bản sao lưu này? Chỉ xoá cấu hình và lịch chạy, KHÔNG xoá file đã sao lưu.").color(warn_c()));
        }
        ui.label(RichText::new(format!("Sao lưu: {}   ·   Nơi lưu: {}", j.sources_text(), j.dest_text())).color(mute_c()));
        ui.label(RichText::new(format!("Lịch: {}   ·   {}", j.sched_text(), j.keep_text())).color(mute_c()));
        if j.zip && j.encrypt && !backup::pass::is_set() {
            ui.label(RichText::new("! Chưa tạo mật khẩu file nén: bản này sẽ báo lỗi khi chạy.").color(warn_c()));
        }
        if let Some(p) = run {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new(p).color(acc_c()));
            });
        }
        match st {
            Some(s) if s.ok => {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("✓").color(ok_c()));
                    ui.label(format!("Lần gần nhất {}{}: {}", s.at, if s.secs > 0 { format!(" ({} giây)", s.secs) } else { String::new() }, s.msg));
                });
                if !s.file.is_empty() {
                    ui.add(egui::Label::new(RichText::new(&s.file).monospace().small().color(mute_c())).truncate());
                }
            }
            Some(s) => {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("✗").color(warn_c()));
                    ui.label(RichText::new(format!("Lần gần nhất {} lỗi: {}", s.at, s.msg)).color(warn_c()));
                });
            }
            None => {
                ui.label(RichText::new("Chưa chạy lần nào.").color(mute_c()));
            }
        }
        if j.enabled && j.sched.kind != SchedKind::Manual {
            match task {
                Some(t) => {
                    let next = if t.next.is_empty() { "chưa rõ".to_string() } else { t.next.clone() };
                    ui.label(RichText::new(format!("Task Scheduler: lần tới {next}{}", if t.last.is_empty() { String::new() } else { format!(" · lần trước {} ({})", t.last, t.result_text()) })).color(mute_c()).small());
                }
                None => {
                    ui.label(RichText::new("Task Scheduler: chưa thấy lịch (bấm Sửa → Lưu để đặt lại)").color(warn_c()).small());
                }
            }
        }
    });
    ui.add_space(8.0);
    act
}

impl App {
    pub(super) fn page_backup(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.bk.refresh(&ctx);
        let msg = self.bk.msg.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let tasks = self.bk.tasks.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let running = self.bk.running.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let mut act: Option<Act> = None;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            card(ui, "Bản sao lưu theo lịch", |ui| {
                ui.label(RichText::new("Nén Brain, thư mục app và két bí mật thành file .7z có mật khẩu (hoặc .zip) đặt tên theo ngày giờ, rồi chép tới NAS, OneDrive, Google Drive hoặc USB. Lịch chạy bằng Task Scheduler của Windows: chạy ngầm, không hiện cửa sổ, kể cả khi app DCB đang tắt. File bí mật chưa mã hoá (phiên Zalo, khoá, token Telegram) không bao giờ được chép ra.").color(mute_c()));
                ui.add_space(8.0);
                if !msg.is_empty() {
                    let col = if msg.starts_with('✗') || msg.contains("lỗi") { warn_c() } else { ok_c() };
                    ui.add(egui::Label::new(RichText::new(&msg).color(col)).wrap());
                    ui.add_space(6.0);
                }
                if self.bk.jobs.is_empty() {
                    ui.label(RichText::new("Chưa có bản sao lưu nào.").color(mute_c()));
                    ui.add_space(6.0);
                }
                for j in &self.bk.jobs {
                    let del = self.bk.del.as_deref() == Some(j.id.as_str());
                    if let Some(a) = job_row(ui, j, self.bk.status.get(&j.id), tasks.get(&backup::task_name(&j.id)), running.get(&j.id), del) {
                        act = Some(a);
                    }
                }
                if ui.add_enabled(self.bk.edit.is_none(), egui::Button::new("+ Thêm bản sao lưu")).clicked() {
                    let mut j = Job::default();
                    if self.bk.jobs.iter().any(|x| x.name == j.name) {
                        j.name = format!("{} {}", j.name, self.bk.jobs.len() + 1);
                    }
                    self.bk.extra_text.clear();
                    self.bk.edit_err.clear();
                    self.bk.edit_new = true;
                    self.bk.edit = Some(j);
                    self.bk.drives_at = None;
                }
            });
            if self.bk.edit.is_some() {
                self.backup_editor(ui, &ctx);
            }
            self.bk.pass_card(ui);
            card(ui, "Có sẵn trên máy", |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Đồng bộ toàn bộ thư mục app lên NAS").family(bold()));
                    ui.label(RichText::new("(task DongBoNAS, mỗi 12 giờ; kèm bản dự phòng Brain về <thư mục app>-BrainBackup)").color(mute_c()));
                });
                match tasks.get("DongBoNAS") {
                    Some(t) => {
                        let ok = t.result == 0 || t.result == 0x41301;
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(if ok { "✓" } else { "!" }).color(if ok { ok_c() } else { warn_c() }));
                            ui.label(RichText::new(format!("Lần trước {} — {} · lần tới {}", if t.last.is_empty() { "chưa có" } else { &t.last }, t.result_text(), if t.next.is_empty() { "chưa rõ" } else { &t.next })).color(if ok { mute_c() } else { warn_c() }));
                        });
                    }
                    None => {
                        ui.label(RichText::new(if self.bk.tasks_loaded.load(std::sync::atomic::Ordering::SeqCst) { "Không thấy task DongBoNAS trong Task Scheduler." } else { "Đang đọc Task Scheduler…" }).color(mute_c()));
                    }
                }
                if self.bk.sync_ok.as_ref().is_none_or(|x| x.0.elapsed() > Duration::from_secs(30)) {
                    self.bk.sync_ok = Some((Instant::now(), last_sync_ok()));
                }
                if let Some((_, t)) = &self.bk.sync_ok {
                    if !t.is_empty() {
                        ui.label(RichText::new(format!("Lần đồng bộ xong gần nhất (theo nhật ký sync-nas.log): {t}")).color(mute_c()));
                    }
                }
                let busy = self.bk.sync_busy.load(std::sync::atomic::Ordering::SeqCst);
                if ui.add_enabled(!busy && tasks.contains_key("DongBoNAS"), egui::Button::new("Đồng bộ ngay")).clicked() {
                    self.bk.sync_busy.store(true, std::sync::atomic::Ordering::SeqCst);
                    let (b, m, c) = (Arc::clone(&self.bk.sync_busy), Arc::clone(&self.bk.msg), ctx.clone());
                    self.bk.tasks_at = Some(Instant::now() - Duration::from_secs(10));
                    std::thread::spawn(move || {
                        *m.lock().unwrap_or_else(|e| e.into_inner()) = match backup::run_task("DongBoNAS") {
                            Ok(()) => "✓ Đã chạy đồng bộ NAS (chạy ngầm, xem kết quả ở dòng DongBoNAS sau ít phút).".into(),
                            Err(e) => format!("✗ Không chạy được DongBoNAS: {e:#}"),
                        };
                        b.store(false, std::sync::atomic::Ordering::SeqCst);
                        c.request_repaint();
                    });
                }
                ui.add_space(10.0);
                ui.separator();
                ui.add_space(6.0);
                ui.label(RichText::new("Sao lưu trước khi cài lại Windows").family(bold()));
                ui.label(RichText::new("Lối tắt \"Sao lưu DCB trước khi cài Win\" trên Desktop: sao lưu bộ cài, công cụ lớn, tạo két bí mật (hỏi lại mật khẩu file nén, dùng chung cho két) rồi đồng bộ lên NAS. Cài Win xong chạy KhoiPhuc.cmd.").color(mute_c()));
                if ui.button("Mở tab Khôi phục").clicked() {
                    self.tab = Page::Restore;
                }
            });
        });
        let Some(a) = act else { return };
        // luon lam tren ban moi nhat tren o (Primary / lenh CLI co the vua sua backup_jobs.json)
        self.bk.jobs = backup::load_jobs();
        match a {
            Act::Run(id) => {
                if let Some(j) = self.bk.jobs.iter().find(|j| j.id == id).cloned() {
                    self.bk.set_msg("");
                    self.bk.run_bg(&ctx, j);
                }
            }
            Act::Edit(j) => {
                self.bk.extra_text = j.extra.join("\n");
                self.bk.edit_err.clear();
                self.bk.edit_new = false;
                self.bk.edit = Some(j);
                self.bk.drives_at = None;
            }
            Act::Toggle(id) => {
                let Some(j) = self.bk.jobs.iter_mut().find(|j| j.id == id) else { return };
                j.enabled = !j.enabled;
                let j = j.clone();
                match backup::save_jobs(&self.bk.jobs) {
                    Ok(()) => {
                        let m = if j.enabled { format!("✓ Đã bật \"{}\" ({})", j.name, j.sched_text()) } else { format!("✓ Đã tắt \"{}\" (gỡ lịch trong Task Scheduler)", j.name) };
                        self.bk.register_bg(&ctx, j, m, false);
                    }
                    Err(e) => self.bk.set_msg(format!("✗ Lưu cấu hình lỗi: {e:#}")),
                }
            }
            Act::AskDel(id) => self.bk.del = Some(id),
            Act::NoDel => self.bk.del = None,
            Act::Del(id) => {
                self.bk.del = None;
                let Some(pos) = self.bk.jobs.iter().position(|j| j.id == id) else { return };
                let j = self.bk.jobs.remove(pos);
                match backup::save_jobs(&self.bk.jobs) {
                    Ok(()) => {
                        let (m, c) = (Arc::clone(&self.bk.msg), ctx.clone());
                        self.bk.tasks_at = Some(Instant::now() - Duration::from_secs(17));
                        std::thread::spawn(move || {
                            *m.lock().unwrap_or_else(|e| e.into_inner()) = match backup::unregister(&j.id) {
                                Ok(()) => format!("✓ Đã xoá \"{}\" và lịch chạy của nó (file đã sao lưu vẫn còn nguyên).", j.name),
                                Err(e) => format!("Đã xoá \"{}\" nhưng gỡ lịch lỗi: {e:#}", j.name),
                            };
                            c.request_repaint();
                        });
                    }
                    Err(e) => {
                        self.bk.jobs.insert(pos, j);
                        self.bk.set_msg(format!("✗ Lưu cấu hình lỗi: {e:#}"));
                    }
                }
            }
        }
    }

    fn backup_editor(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let drives = self.bk.drives.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let gdrive = self.bk.gdrive.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let onedrive = self.bk.onedrive.clone();
        let vault = crate::vault::vault_path(&self.cfg);
        let vault_at = std::fs::metadata(&vault).and_then(|m| m.modified()).ok().map(|t| chrono::DateTime::<chrono::Local>::from(t).format("%d/%m/%Y %H:%M").to_string());
        let brain = self.cfg.brain_dir.display().to_string();
        let title = if self.bk.edit_new { "Thêm bản sao lưu" } else { "Sửa bản sao lưu" };
        let mut save: Option<bool> = None; // Some(chay thu ngay?)
        let mut cancel = false;
        let pass_set = self.bk.pass_state().0;
        let Some(e) = self.bk.edit.as_mut() else { return };
        let extra_text = &mut self.bk.extra_text;
        card(ui, title, |ui| {
            egui::Grid::new("bk_edit").num_columns(2).spacing([18.0, 12.0]).show(ui, |ui| {
                ui.label("Tên");
                ui.add(egui::TextEdit::singleline(&mut e.name).desired_width(fs(320.0)));
                ui.end_row();

                ui.label("Sao lưu gì");
                ui.vertical(|ui| {
                    ui.checkbox(&mut e.brain, "Brain (quan trọng nhất)");
                    ui.label(RichText::new(format!("    {brain}")).color(mute_c()).small());
                    ui.checkbox(&mut e.app, format!("Thư mục app {}", paths::root().display()));
                    ui.label(RichText::new("    bỏ file build, bản exe cũ, môi trường Python tự cài lại được, và mọi file bí mật").color(mute_c()).small());
                    ui.checkbox(&mut e.vault, "Két bí mật vault.dcb");
                    let v = match &vault_at {
                        Some(t) => format!("    mã hoá bằng mật khẩu file nén, tự làm mới mỗi lần sao lưu · lần gần nhất {t}"),
                        None => "    chưa có két — tự tạo khi sao lưu (cần mật khẩu file nén)".into(),
                    };
                    ui.label(RichText::new(v).color(mute_c()).small());
                });
                ui.end_row();

                ui.label("Thư mục khác");
                ui.vertical(|ui| {
                    ui.add(egui::TextEdit::multiline(extra_text).desired_width(fs(420.0)).desired_rows(2).hint_text("mỗi dòng 1 đường dẫn (không bắt buộc), ví dụ D:\\TaiLieu"));
                });
                ui.end_row();

                ui.label("Lưu vào");
                ui.horizontal_wrapped(|ui| {
                    for k in DestKind::ALL {
                        if ui.selectable_label(e.dest.kind == k, k.label()).clicked() && e.dest.kind != k {
                            e.dest = match k {
                                DestKind::GoogleDrive => backup::Dest { kind: k, path: gdrive.as_ref().map(|g| format!("{g}\\DCB-SaoLuu")).unwrap_or_default(), ..Default::default() },
                                DestKind::OneDrive => backup::Dest { kind: k, path: onedrive.as_ref().map(|g| format!("{g}\\DCB-SaoLuu")).unwrap_or_default(), ..Default::default() },
                                _ => backup::default_dest(k),
                            };
                            // Drive: mac dinh giu 1 ban (anh chot 14/12/2026)
                            if k == DestKind::GdriveAgy && (e.keep == 0 || e.keep > 1) {
                                e.keep = 1;
                            }
                        }
                    }
                });
                ui.end_row();

                ui.label("");
                ui.vertical(|ui| {
                    match e.dest.kind {
                        DestKind::Drive => {
                            let list: Vec<&DriveInfo> = drives.iter().filter(|d| !d.network && d.letter != 'C').collect();
                            if list.is_empty() {
                                ui.label(RichText::new("Đang dò ổ… (cắm USB / ổ cứng rời vào máy)").color(mute_c()));
                            }
                            for d in list {
                                let t = format!("{}:  {}  — trống {} / {}{}", d.letter, if d.label.is_empty() { "(không tên)" } else { &d.label }, backup::human_bytes(d.free), backup::human_bytes(d.total), if d.removable { "  · USB" } else { "" });
                                if ui.selectable_label(e.dest.serial == d.serial, t).clicked() {
                                    e.dest.serial = d.serial;
                                    e.dest.label = if d.label.is_empty() { format!("ổ {}:", d.letter) } else { d.label.clone() };
                                }
                            }
                            ui.label(RichText::new("Nhận ổ theo mã ổ: cắm vào cổng khác, đổi ký tự ổ vẫn đúng. Lúc đến lịch mà ổ chưa cắm thì báo lỗi qua Zalo.").color(mute_c()).small());
                            ui.horizontal(|ui| {
                                ui.label("Thư mục trên ổ");
                                ui.add(egui::TextEdit::singleline(&mut e.dest.path).desired_width(fs(240.0)));
                            });
                        }
                        k => {
                            if k == DestKind::OneDrive && onedrive.is_none() {
                                ui.label(RichText::new("Chưa thấy OneDrive trên máy. Đăng nhập OneDrive của Windows, hoặc nhập thư mục OneDrive bên dưới.").color(warn_c()));
                            }
                            if k == DestKind::GoogleDrive && gdrive.is_none() {
                                ui.label(RichText::new("Chưa thấy Google Drive cho máy tính. Cài và đăng nhập Google Drive for desktop, rồi chọn lại; hoặc nhập thư mục bên dưới.").color(warn_c()));
                            }
                            ui.add(egui::TextEdit::singleline(&mut e.dest.path).desired_width(fs(420.0)));
                            if k == DestKind::GdriveAgy {
                                ui.label(RichText::new("Tên thư mục trên Google Drive (chữ, số, - _ .). DCB nén .7z có mật khẩu rồi nhờ Antigravity (plugin gdrive, dùng đăng nhập Google của Antigravity) đẩy lên, liệt kê lại để kiểm, bản cũ quá số giữ vào thùng rác Drive. Không cần Google Drive for desktop; mô hình không đọc nội dung file.").color(mute_c()).small());
                                if !(e.zip && e.encrypt) {
                                    ui.label(RichText::new("Đích này chỉ nhận bản nén .7z có mật khẩu — bật nén + mã hoá.").color(warn_c()).small());
                                }
                            }
                            if matches!(k, DestKind::OneDrive | DestKind::GoogleDrive) {
                                ui.label(RichText::new("DCB chỉ chép file vào thư mục đồng bộ; OneDrive / Google Drive tự đẩy lên mạng. DCB không cần và không bao giờ hỏi mật khẩu tài khoản.").color(mute_c()).small());
                            }
                            if let Some(f) = free_of(&e.dest.path, &drives).filter(|_| k != DestKind::GdriveAgy) {
                                ui.label(RichText::new(format!("Ổ này còn trống {}", backup::human_bytes(f))).color(mute_c()).small());
                            }
                        }
                    }
                    if e.dest.kind != DestKind::GdriveAgy {
                        ui.label(RichText::new(format!("File lưu trong thư mục con \"{}\"", backup::slug(&e.name))).color(mute_c()).small());
                    }
                });
                ui.end_row();

                ui.label("Lịch");
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt("bk_sched").selected_text(e.sched.kind.label()).show_ui(ui, |ui| {
                        for k in SchedKind::ALL {
                            ui.selectable_value(&mut e.sched.kind, k, k.label());
                        }
                    });
                    match e.sched.kind {
                        SchedKind::Manual => {
                            ui.label(RichText::new("chỉ chạy khi bấm Chạy ngay").color(mute_c()));
                        }
                        SchedKind::Daily => {
                            ui.label("lúc");
                            ui.add(egui::TextEdit::singleline(&mut e.sched.at).desired_width(fs(64.0)));
                        }
                        SchedKind::Weekly => {
                            egui::ComboBox::from_id_salt("bk_day").selected_text(backup::DAYS[e.sched.day.min(6) as usize]).show_ui(ui, |ui| {
                                for (i, d) in backup::DAYS.iter().enumerate() {
                                    ui.selectable_value(&mut e.sched.day, i as u8, *d);
                                }
                            });
                            ui.label("lúc");
                            ui.add(egui::TextEdit::singleline(&mut e.sched.at).desired_width(fs(64.0)));
                        }
                        SchedKind::Hours => {
                            ui.label("mỗi");
                            ui.add(egui::DragValue::new(&mut e.sched.every).range(1..=24).suffix(" giờ"));
                            ui.label("bắt đầu lúc");
                            ui.add(egui::TextEdit::singleline(&mut e.sched.at).desired_width(fs(64.0)));
                        }
                    }
                });
                ui.end_row();

                ui.label("Dạng lưu");
                ui.vertical(|ui| {
                    let mut f = if !e.zip { 2 } else if e.encrypt { 0 } else { 1 };
                    ui.radio_value(&mut f, 0, "Nén .7z có mật khẩu (AES-256, ẩn cả tên file) — khuyên dùng");
                    ui.radio_value(&mut f, 1, "Nén .zip không mật khẩu");
                    ui.radio_value(&mut f, 2, "Chép thẳng thư mục (không nén, không mã hoá)");
                    (e.zip, e.encrypt) = match f {
                        0 => (true, true),
                        1 => (true, false),
                        _ => (false, e.encrypt),
                    };
                    if f == 0 && !pass_set {
                        ui.label(RichText::new("Chưa có mật khẩu file nén. Tạo ở mục \"Mật khẩu file nén\" bên dưới trước khi lưu.").color(warn_c()).small());
                    }
                    if f != 0 && (e.brain || e.vault) {
                        ui.label(RichText::new("Không mật khẩu: ai cầm được file là đọc được Brain (két vault.dcb vẫn có mật khẩu riêng).").color(warn_c()).small());
                    }
                    if e.zip {
                        ui.horizontal(|ui| {
                            ui.label("Giữ");
                            ui.add(egui::DragValue::new(&mut e.keep).range(0..=999));
                            ui.label("bản gần nhất");
                        });
                        ui.label(RichText::new("0 = giữ tất cả, không xoá bản nào. Chỉ xoá file .7z/.zip cũ do chính bản sao lưu này tạo ra.").color(mute_c()).small());
                    } else {
                        ui.label(RichText::new("Chép thẳng thư mục: chỉ chép file mới hoặc đã đổi, không xoá gì ở nơi lưu.").color(mute_c()).small());
                    }
                });
                ui.end_row();

                ui.label("");
                ui.checkbox(&mut e.enabled, "Bật lịch chạy");
                ui.end_row();
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.add(egui::Button::new(RichText::new("Lưu").color(super::on_acc())).fill(bf(acc_c())).stroke(bs(acc_c()))).clicked() {
                    save = Some(false);
                }
                if ui.button("Lưu và chạy thử ngay").clicked() {
                    save = Some(true);
                }
                if ui.button("Huỷ").clicked() {
                    cancel = true;
                }
            });
            if !self.bk.edit_err.is_empty() {
                ui.label(RichText::new(&self.bk.edit_err).color(warn_c()));
            }
        });
        if cancel {
            self.bk.edit = None;
            return;
        }
        let Some(run_now) = save else { return };
        let mut j = self.bk.edit.clone().unwrap();
        j.name = j.name.trim().to_string();
        j.sched.at = j.sched.at.trim().to_string();
        j.dest.path = j.dest.path.trim().to_string();
        j.extra = self.bk.extra_text.lines().map(|l| l.trim().trim_matches('"').to_string()).filter(|l| !l.is_empty()).collect();
        if let Err(err) = j.validate() {
            self.bk.edit_err = format!("Chưa lưu được: {err}");
            return;
        }
        if j.zip && j.encrypt && !backup::pass::is_set() {
            self.bk.edit_err = "Chưa lưu được: chưa tạo mật khẩu file nén (mục \"Mật khẩu file nén\" bên dưới)".into();
            return;
        }
        if self.bk.jobs.iter().any(|x| x.id != j.id && backup::slug(&x.name) == backup::slug(&j.name)) {
            self.bk.edit_err = "Chưa lưu được: đã có bản sao lưu cùng tên".into();
            return;
        }
        if j.id.is_empty() {
            j.id = backup::new_id();
        }
        let mut jobs = backup::load_jobs();
        match jobs.iter_mut().find(|x| x.id == j.id) {
            Some(x) => *x = j.clone(),
            None => jobs.push(j.clone()),
        }
        if let Err(err) = backup::save_jobs(&jobs) {
            self.bk.edit_err = format!("Lưu cấu hình lỗi: {err:#}");
            return;
        }
        self.bk.jobs = jobs;
        self.bk.edit = None;
        let m = if j.enabled && j.sched.kind != SchedKind::Manual { format!("✓ Đã lưu \"{}\" — lịch: {}", j.name, j.sched_text()) } else { format!("✓ Đã lưu \"{}\" (không chạy theo lịch)", j.name) };
        self.bk.set_msg(if run_now { format!("{m}. Đang chạy thử…") } else { m.clone() });
        if run_now {
            self.bk.running.lock().unwrap_or_else(|e| e.into_inner()).insert(j.id.clone(), "đang đặt lịch…".into());
        }
        self.bk.register_bg(ctx, j, if run_now { format!("{m}. Đang chạy thử…") } else { m }, run_now);
    }
}
