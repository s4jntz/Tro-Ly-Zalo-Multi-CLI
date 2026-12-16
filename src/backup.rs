//! Sao luu theo lich (tab "Sao lưu" trong app DCB) — anh yeu cau 14/12/2026.
//! - Moi "ban sao luu" (Job): nguon (Brain, thu muc app, ket bi mat, thu muc khac) -> noi luu
//!   (NAS, OneDrive, Google Drive, USB/o rieng nhan theo ma o, thu muc tren may), nen zip, giu N ban.
//! - Lich chay bang Task Scheduler: \AgentBot\SaoLuu-<id> chay `DCB.exe --backup-run <id>`
//!   (DCB.exe khong co cua so dong lenh -> khong bao gio hien gi len man hinh).
//! - Bi mat: KHONG BAO GIO chep data\secrets, data\zalo (file DPAPI). Ket vault.dcb da ma hoa bang
//!   mat khau anh giu nen duoc chep nguyen file.
//! - Khong xoa gi ngoai quy tac "giu N ban gan nhat" anh dat (chi xoa file .zip/.7z do chinh job tao).
//! - Mat khau file nen: anh tu tao
//!   trong app DCB; ban sao luu ma hoa thanh .7z AES-256, an ca ten file, mo bang 7-Zip. Mat khau chi
//!   luu 1 ban DPAPI trong data\secrets (khong bao gio ra khoi may, khong ghi log/brain) de lich chay ngam
//!   ma hoa duoc. Khong co mat khau thi ban ma hoa BAO LOI, khong bao gio lang le nen khong mat khau.

use std::{
    collections::HashMap,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    time::Instant,
};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use crate::{config::Config, paths};

const NO_WINDOW: u32 = 0x0800_0000;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum DestKind {
    #[default]
    Nas,
    OneDrive,
    GoogleDrive,
    /// USB / o cung rieng: nhan theo ma o (serial), doi ky tu o van dung
    Drive,
    Folder,
    /// Google Drive qua plugin gdrive cua Antigravity (khong can Google Drive for desktop). path = ten thu muc tren Drive
    GdriveAgy,
}

impl DestKind {
    pub const ALL: [DestKind; 6] = [DestKind::Nas, DestKind::OneDrive, DestKind::GoogleDrive, DestKind::GdriveAgy, DestKind::Drive, DestKind::Folder];
    pub fn label(self) -> &'static str {
        match self {
            DestKind::Nas => "NAS",
            DestKind::OneDrive => "OneDrive",
            DestKind::GoogleDrive => "Google Drive",
            DestKind::Drive => "USB / ổ riêng",
            DestKind::Folder => "Thư mục trên máy",
            DestKind::GdriveAgy => "Google Drive (qua Antigravity)",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Dest {
    pub kind: DestKind,
    /// NAS/OneDrive/Google Drive/Thu muc: duong dan day du. USB: thu muc con tren o do.
    pub path: String,
    /// USB / o rieng: ma o + nhan (de tim lai khi doi ky tu o)
    pub serial: u32,
    pub label: String,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum SchedKind {
    Manual,
    #[default]
    Daily,
    Weekly,
    Hours,
}

impl SchedKind {
    pub const ALL: [SchedKind; 4] = [SchedKind::Daily, SchedKind::Weekly, SchedKind::Hours, SchedKind::Manual];
    pub fn label(self) -> &'static str {
        match self {
            SchedKind::Daily => "Hằng ngày",
            SchedKind::Weekly => "Hằng tuần",
            SchedKind::Hours => "Mỗi N giờ",
            SchedKind::Manual => "Chỉ chạy tay",
        }
    }
}

pub const DAYS: [&str; 7] = ["Chủ nhật", "Thứ hai", "Thứ ba", "Thứ tư", "Thứ năm", "Thứ sáu", "Thứ bảy"];
const DAYS_EN: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Sched {
    pub kind: SchedKind,
    /// "HH:MM" (Mỗi N giờ: giờ bắt đầu)
    pub at: String,
    /// 0 = Chu nhat .. 6 = Thu bay
    pub day: u8,
    pub every: u32,
}

impl Default for Sched {
    fn default() -> Self {
        Sched { kind: SchedKind::Daily, at: "03:00".into(), day: 0, every: 6 }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Job {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub brain: bool,
    pub app: bool,
    pub vault: bool,
    /// thu muc / file khac
    pub extra: Vec<String>,
    pub dest: Dest,
    pub sched: Sched,
    /// nen thanh 1 file .zip theo ngay gio
    pub zip: bool,
    /// giu N file zip gan nhat (0 = giu het, khong xoa gi)
    pub keep: u32,
    /// khi nen: ma hoa thanh .7z bang mat khau file nen (mac dinh bat)
    pub encrypt: bool,
}

impl Default for Job {
    fn default() -> Self {
        Job {
            id: String::new(),
            name: "Brain + app".into(),
            enabled: true,
            brain: true,
            app: true,
            vault: true,
            extra: vec![],
            dest: default_dest(DestKind::Nas),
            sched: Sched::default(),
            zip: true,
            keep: 0,
            encrypt: true,
        }
    }
}

impl Job {
    pub fn sources_text(&self) -> String {
        let mut v = vec![];
        if self.brain {
            v.push("Brain".to_string());
        }
        if self.app {
            v.push("thư mục app".into());
        }
        if self.vault {
            v.push("két bí mật".into());
        }
        if !self.extra.is_empty() {
            v.push(format!("{} thư mục khác", self.extra.len()));
        }
        v.join(", ")
    }
    pub fn dest_text(&self) -> String {
        match self.dest.kind {
            DestKind::Drive => format!("{} \"{}\" \\{}", self.dest.kind.label(), self.dest.label, self.dest.path.trim_matches('\\')),
            DestKind::GdriveAgy => format!("{} — Drive:/{}", self.dest.kind.label(), self.dest.path.trim()),
            k => format!("{} — {}", k.label(), self.dest.path),
        }
    }
    pub fn sched_text(&self) -> String {
        let s = &self.sched;
        match s.kind {
            SchedKind::Manual => "chỉ chạy tay".into(),
            SchedKind::Daily => format!("hằng ngày {}", s.at),
            SchedKind::Weekly => format!("{} hằng tuần, {}", DAYS[s.day.min(6) as usize], s.at),
            SchedKind::Hours => format!("mỗi {} giờ (từ {})", s.every, s.at),
        }
    }
    pub fn keep_text(&self) -> String {
        if !self.zip {
            return "chép thẳng (không nén, không mã hoá, không xoá gì)".into();
        }
        let f = if self.encrypt { "nén .7z có mật khẩu" } else { "nén .zip không mật khẩu" };
        if self.keep == 0 {
            format!("{f}, giữ tất cả")
        } else {
            format!("{f}, giữ {} bản gần nhất", self.keep)
        }
    }
    /// Kiem tra truoc khi luu
    pub fn validate(&self) -> Result<()> {
        anyhow::ensure!(!self.name.trim().is_empty(), "chưa đặt tên");
        anyhow::ensure!(!slug(&self.name).is_empty(), "tên cần có chữ hoặc số");
        anyhow::ensure!(self.brain || self.app || self.vault || !self.extra.is_empty(), "chưa chọn sao lưu gì");
        if self.sched.kind != SchedKind::Manual {
            anyhow::ensure!(parse_hhmm(&self.sched.at).is_some(), "giờ phải dạng HH:MM, ví dụ 03:00");
        }
        if self.sched.kind == SchedKind::Hours {
            anyhow::ensure!((1..=24).contains(&self.sched.every), "mỗi N giờ: N từ 1 đến 24");
        }
        match self.dest.kind {
            DestKind::Drive => anyhow::ensure!(self.dest.serial != 0, "chưa chọn ổ USB / ổ riêng"),
            DestKind::GdriveAgy => {
                anyhow::ensure!(crate::gdrive::safe_name(self.dest.path.trim()), "tên thư mục trên Drive chỉ gồm chữ, số, - _ . (vd DCB-SaoLuu)");
                // khong bao gio day ban khong ma hoa len mang (co phien Zalo, token, ket)
                anyhow::ensure!(self.zip && self.encrypt, "Google Drive qua Antigravity chỉ nhận bản nén .7z có mật khẩu");
            }
            _ => {
                let p = Path::new(self.dest.path.trim());
                anyhow::ensure!(p.is_absolute(), "nơi lưu phải là đường dẫn đầy đủ, ví dụ Z:\\SaoLuu");
            }
        }
        for e in &self.extra {
            anyhow::ensure!(Path::new(e.trim()).is_absolute(), "thư mục khác phải là đường dẫn đầy đủ: {e}");
        }
        Ok(())
    }
}

pub fn parse_hhmm(s: &str) -> Option<(u32, u32)> {
    let (h, m) = s.trim().split_once(':')?;
    let (h, m) = (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?);
    (h < 24 && m < 60).then_some((h, m))
}

/// Ten -> chu khong dau, an toan cho ten file/thu muc
pub fn slug(name: &str) -> String {
    const MAP: [(&str, char); 7] = [
        ("àáạảãâầấậẩẫăằắặẳẵ", 'a'),
        ("èéẹẻẽêềếệểễ", 'e'),
        ("ìíịỉĩ", 'i'),
        ("òóọỏõôồốộổỗơờớợởỡ", 'o'),
        ("ùúụủũưừứựửữ", 'u'),
        ("ỳýỵỷỹ", 'y'),
        ("đ", 'd'),
    ];
    let mut out = String::new();
    for c in name.chars() {
        let lower: String = c.to_lowercase().collect();
        let up = c.is_uppercase();
        let base = MAP.iter().find(|(s, _)| s.contains(lower.as_str())).map(|x| x.1);
        let ch = match base {
            Some(b) => {
                if up {
                    b.to_ascii_uppercase()
                } else {
                    b
                }
            }
            None => c,
        };
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.trim_end_matches('-').chars().take(40).collect()
}

// ---------------------------------------------------------------- luu cau hinh / trang thai

fn jobs_file() -> PathBuf {
    paths::data().join("backup_jobs.json")
}
fn status_file() -> PathBuf {
    paths::state().join("backup_status.json")
}
fn blog(line: &str) {
    // unit test khong co thu muc thu rieng: khong ghi vao nhat ky that cua anh
    if cfg!(test) && std::env::var_os("AGENTBOT_HOME").is_none() {
        return;
    }
    paths::log_line("backup.log", line);
}

pub fn jobs_mtime() -> Option<std::time::SystemTime> {
    std::fs::metadata(jobs_file()).and_then(|m| m.modified()).ok()
}
pub fn load_jobs() -> Vec<Job> {
    std::fs::read(jobs_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn save_jobs(jobs: &[Job]) -> Result<()> {
    paths::write_atomic(&jobs_file(), serde_json::to_string_pretty(jobs)?.as_bytes())?;
    Ok(())
}

/// Them (hoac tra ve ban co san) ban sao luu Brain + app + ket len Google Drive qua Antigravity, chi chay tay
pub fn ensure_gdrive_job(name: &str, folder: &str, keep: u32) -> Result<Job> {
    let mut jobs = load_jobs();
    if let Some(j) = jobs.iter().find(|j| j.dest.kind == DestKind::GdriveAgy && j.dest.path.trim() == folder) {
        return Ok(j.clone());
    }
    let j = Job {
        id: new_id(),
        name: name.into(),
        dest: Dest { kind: DestKind::GdriveAgy, path: folder.into(), ..Default::default() },
        sched: Sched { kind: SchedKind::Manual, ..Default::default() },
        keep,
        ..Default::default()
    };
    j.validate()?;
    jobs.push(j.clone());
    save_jobs(&jobs)?;
    Ok(j)
}

pub fn new_id() -> String {
    format!("{}{:03}", chrono::Local::now().format("%Y%m%d%H%M%S"), rand::random::<u16>() % 1000)
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Status {
    /// "dd/MM HH:mm"
    pub at: String,
    pub ok: bool,
    pub msg: String,
    pub file: String,
    pub files: u64,
    pub bytes: u64,
    pub secs: u64,
}

pub fn load_status() -> HashMap<String, Status> {
    std::fs::read(status_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn set_status(id: &str, st: &Status) {
    let mut all = load_status();
    all.insert(id.to_string(), st.clone());
    if let Ok(s) = serde_json::to_string_pretty(&all) {
        let _ = paths::write_atomic(&status_file(), s.as_bytes());
    }
}

pub fn human_bytes(b: u64) -> String {
    let b = b as f64;
    if b >= 1e9 {
        format!("{:.1} GB", b / 1e9)
    } else if b >= 1e6 {
        format!("{:.1} MB", b / 1e6)
    } else if b >= 1e3 {
        format!("{:.0} KB", b / 1e3)
    } else {
        format!("{b:.0} B")
    }
}

// ---------------------------------------------------------------- noi luu

#[derive(Clone, Debug, PartialEq)]
pub struct DriveInfo {
    pub letter: char,
    pub label: String,
    pub serial: u32,
    pub removable: bool,
    pub network: bool,
    pub free: u64,
    pub total: u64,
}

use crate::os::CommandExt;

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Dung luong con trong cua o chua `p` (duong dan phai ton tai)
#[cfg(not(windows))]
pub fn free_space(p: &Path) -> Option<(u64, u64)> {
    crate::os::portable::free_space(p)
}

/// macOS / Linux: chua liet ke o (USB, o mang) — chon thu muc dich bang duong dan
#[cfg(not(windows))]
pub fn drives() -> Vec<DriveInfo> {
    vec![]
}

#[cfg(windows)]
pub fn free_space(p: &Path) -> Option<(u64, u64)> {
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let w = wide(&p.display().to_string());
    let (mut avail, mut total, mut tf) = (0u64, 0u64, 0u64);
    let ok = unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut avail, &mut total, &mut tf) };
    (ok != 0).then_some((avail, total))
}

/// Cac o dia dang co (o cung, USB, o mang). Bo o CD va o khong doc duoc.
#[cfg(windows)]
pub fn drives() -> Vec<DriveInfo> {
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW};
    let mask = unsafe { GetLogicalDrives() };
    let mut out = vec![];
    for i in 0..26u32 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let letter = (b'A' + i as u8) as char;
        let root = format!("{letter}:\\");
        let w = wide(&root);
        let t = unsafe { GetDriveTypeW(w.as_ptr()) };
        // 2 removable, 3 fixed, 4 remote
        if !(2..=4).contains(&t) {
            continue;
        }
        let mut name = [0u16; 261];
        let mut serial = 0u32;
        let (mut maxc, mut flags) = (0u32, 0u32);
        let ok = unsafe { GetVolumeInformationW(w.as_ptr(), name.as_mut_ptr(), name.len() as u32, &mut serial, &mut maxc, &mut flags, std::ptr::null_mut(), 0) };
        if ok == 0 {
            continue;
        }
        let n = name.iter().position(|&c| c == 0).unwrap_or(0);
        let (free, total) = free_space(Path::new(&root)).unwrap_or((0, 0));
        out.push(DriveInfo { letter, label: String::from_utf16_lossy(&name[..n]), serial, removable: t == 2, network: t == 4, free, total });
    }
    out
}

pub fn onedrive_dir() -> Option<PathBuf> {
    ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"].iter().filter_map(std::env::var_os).map(PathBuf::from).find(|p| p.is_dir())
}

/// Google Drive cho may tinh: o ao co nhan "Google Drive" (thu muc "My Drive"/"Drive của tôi")
pub fn gdrive_dir(drives: &[DriveInfo]) -> Option<PathBuf> {
    let subs = ["My Drive", "Drive của tôi"];
    for d in drives.iter().filter(|d| d.label.to_lowercase().contains("google drive")) {
        for s in subs {
            let p = PathBuf::from(format!("{}:\\{s}", d.letter));
            if p.is_dir() {
                return Some(p);
            }
        }
    }
    let home = PathBuf::from(std::env::var_os("USERPROFILE")?);
    ["My Drive", "Google Drive\\My Drive", "Google Drive"].iter().map(|s| home.join(s)).find(|p| p.is_dir())
}

pub fn default_dest(kind: DestKind) -> Dest {
    let path = match kind {
        DestKind::Nas => crate::config::Config::load().ok().and_then(|c| c.brain_dir.parent().map(|p| p.join("SaoLuu").display().to_string())).unwrap_or_default(),
        DestKind::OneDrive => onedrive_dir().map(|p| p.join("DCB-SaoLuu").display().to_string()).unwrap_or_default(),
        DestKind::GoogleDrive => gdrive_dir(&drives()).map(|p| p.join("DCB-SaoLuu").display().to_string()).unwrap_or_default(),
        DestKind::Drive => "DCB-SaoLuu".into(),
        DestKind::Folder => r"D:\DCB-SaoLuu".into(),
        DestKind::GdriveAgy => "DCB-SaoLuu".into(),
    };
    Dest { kind, path, serial: 0, label: String::new() }
}

/// Thu muc goc noi luu (USB: tim o theo ma o). Chua tao thu muc.
pub fn dest_root(d: &Dest) -> Result<PathBuf> {
    match d.kind {
        DestKind::Drive => {
            let Some(dr) = drives().into_iter().find(|x| x.serial == d.serial && d.serial != 0) else {
                bail!("không thấy ổ \"{}\" — cắm USB / ổ đó vào máy rồi chạy lại", d.label)
            };
            let sub = d.path.trim().trim_matches('\\');
            Ok(PathBuf::from(format!("{}:\\{}", dr.letter, sub)))
        }
        // thu muc tam tren may; run() day len Drive roi xoa
        DestKind::GdriveAgy => Ok(crate::gdrive::staging()),
        _ => {
            let p = PathBuf::from(d.path.trim());
            anyhow::ensure!(p.is_absolute(), "nơi lưu chưa đúng: \"{}\"", d.path);
            // goc o (Z:\, \\nas\share) phai ton tai
            let anc = p.ancestors().last().map(Path::to_path_buf).unwrap_or_default();
            let root_ok = p.ancestors().any(|a| a.is_dir());
            anyhow::ensure!(root_ok, "không vào được {} (NAS/ổ chưa kết nối?)", anc.display());
            Ok(p)
        }
    }
}

// ---------------------------------------------------------------- nguon

/// File bi mat KHONG BAO GIO duoc chep ra (DPAPI: phien Zalo, khoa, token Telegram)
fn secret_dirs() -> Vec<PathBuf> {
    vec![paths::data().join("secrets"), paths::data().join("zalo")]
}

fn under(p: &Path, dir: &Path) -> bool {
    let a = p.display().to_string().to_lowercase().replace('/', "\\");
    let b = dir.display().to_string().to_lowercase().replace('/', "\\");
    let b = b.trim_end_matches('\\');
    a == b || a.starts_with(&format!("{b}\\"))
}

/// Thu muc app: bo file build, ban cu, venv (tu cai lai duoc), bi mat
fn app_excludes() -> Vec<PathBuf> {
    let r = paths::root();
    let mut v: Vec<PathBuf> = [r"code\target", "test-home", "backup", r"tools\office-venv", r"data\gdrive-up"].iter().map(|x| r.join(x)).collect();
    v.extend(secret_dirs());
    v
}

fn skip_file(p: &Path) -> bool {
    let n = p.file_name().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
    n.ends_with(".pid") || n.ends_with(".lock") || n.contains(".tmp") || n.ends_with(".partial") || n == "thumbs.db" || n == "desktop.ini"
}

/// Liet ke file: (duong dan that, ten trong ban sao luu, kich thuoc)
fn walk(src: &Path, prefix: &str, excludes: &[PathBuf], out: &mut Vec<(PathBuf, String, u64)>, skipped: &mut Vec<String>) {
    if excludes.iter().any(|e| under(src, e)) {
        return;
    }
    let md = match std::fs::symlink_metadata(src) {
        Ok(m) => m,
        Err(e) => {
            skipped.push(format!("{} ({e})", src.display()));
            return;
        }
    };
    if md.file_type().is_symlink() {
        return;
    }
    if md.is_file() {
        if !skip_file(src) {
            out.push((src.to_path_buf(), prefix.to_string(), md.len()));
        }
        return;
    }
    let rd = match std::fs::read_dir(src) {
        Ok(r) => r,
        Err(e) => {
            skipped.push(format!("{} ({e})", src.display()));
            return;
        }
    };
    let mut ents: Vec<_> = rd.flatten().collect();
    ents.sort_by_key(|e| e.file_name());
    for e in ents {
        let name = e.file_name().to_string_lossy().to_string();
        walk(&e.path(), &format!("{prefix}/{name}"), excludes, out, skipped);
    }
}

pub struct Plan {
    pub files: Vec<(PathBuf, String, u64)>,
    pub skipped: Vec<String>,
    pub notes: Vec<String>,
}

pub fn plan(job: &Job, cfg: &Config, dest: Option<&Path>) -> Plan {
    let mut files = vec![];
    let mut skipped = vec![];
    let mut notes = vec![];
    let mut ex = secret_dirs();
    if let Some(d) = dest {
        ex.push(d.to_path_buf()); // khong sao luu chinh noi luu
    }
    if job.brain {
        if cfg.brain_dir.is_dir() {
            walk(&cfg.brain_dir, "brain", &ex, &mut files, &mut skipped);
        } else {
            notes.push(format!("không vào được Brain {}", cfg.brain_dir.display()));
        }
    }
    if job.app {
        let mut ex2 = app_excludes();
        ex2.extend(ex.iter().cloned());
        walk(&paths::root(), "app", &ex2, &mut files, &mut skipped);
    }
    if job.vault {
        let v = crate::vault::vault_path(cfg);
        match std::fs::metadata(&v) {
            Ok(m) => files.push((v, "ket-bi-mat/vault.dcb".into(), m.len())),
            Err(_) => notes.push("chưa có két vault.dcb (tạo bằng \"Sao lưu DCB trước khi cài Win\")".into()),
        }
    }
    for (i, e) in job.extra.iter().enumerate() {
        let p = PathBuf::from(e.trim());
        let name = p.file_name().map(|x| slug(&x.to_string_lossy())).filter(|s| !s.is_empty()).unwrap_or_else(|| format!("muc{}", i + 1));
        if p.exists() {
            walk(&p, &format!("khac/{}-{name}", i + 1), &ex, &mut files, &mut skipped);
        } else {
            notes.push(format!("không thấy {}", p.display()));
        }
    }
    Plan { files, skipped, notes }
}

// ---------------------------------------------------------------- chay

struct Lock(PathBuf);
impl Drop for Lock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn lock(id: &str) -> Result<Lock> {
    let p = paths::state().join(format!("backup-{id}.lock"));
    if let Ok(m) = std::fs::metadata(&p) {
        let old = m.modified().ok().and_then(|t| t.elapsed().ok()).map(|d| d.as_secs() > 6 * 3600).unwrap_or(true);
        if old {
            let _ = std::fs::remove_file(&p);
        }
    }
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&p).map_err(|_| anyhow::anyhow!("bản sao lưu này đang chạy"))?;
    let _ = write!(f, "{}", std::process::id());
    Ok(Lock(p))
}

fn zip_time(p: &Path) -> zip::DateTime {
    use chrono::{Datelike, Timelike};
    let t = std::fs::metadata(p).and_then(|m| m.modified()).ok().map(chrono::DateTime::<chrono::Local>::from);
    t.and_then(|t| zip::DateTime::from_date_and_time(t.year().clamp(1980, 2107) as u16, t.month() as u8, t.day() as u8, t.hour() as u8, t.minute() as u8, t.second() as u8).ok())
        .unwrap_or_default()
}

fn is_job_zip(name: &str, slug: &str) -> bool {
    // <slug>-YYYYMMDD-HHMMSS.zip | .7z
    let Some(rest) = name.strip_prefix(&format!("{slug}-")).and_then(|r| r.strip_suffix(".zip").or_else(|| r.strip_suffix(".7z"))) else { return false };
    rest.len() == 15 && rest.as_bytes()[8] == b'-' && rest.chars().enumerate().all(|(i, c)| if i == 8 { c == '-' } else { c.is_ascii_digit() })
}

/// Giu `keep` file zip moi nhat cua job trong `dir`; tra ve ten cac file da xoa
fn retention(dir: &Path, slug: &str, keep: u32) -> Vec<String> {
    if keep == 0 {
        return vec![];
    }
    let mut zips: Vec<String> = std::fs::read_dir(dir).map(|r| r.flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| is_job_zip(n, slug)).collect()).unwrap_or_default();
    zips.sort();
    zips.reverse();
    let mut gone = vec![];
    for n in zips.into_iter().skip(keep as usize) {
        match std::fs::remove_file(dir.join(&n)) {
            Ok(()) => {
                blog(&format!("giữ {keep} bản: đã xoá bản cũ {}", dir.join(&n).display()));
                gone.push(n);
            }
            Err(e) => blog(&format!("không xoá được bản cũ {n}: {e}")),
        }
    }
    gone
}

type FileList = [(PathBuf, String, u64)];

fn write_zip(files: &FileList, part: &Path, skipped: &mut Vec<String>, progress: &dyn Fn(String), manifest: &dyn Fn(u64, &[String]) -> String) -> Result<u64> {
    let f = std::fs::File::create(part).with_context(|| format!("không ghi được {}", part.display()))?;
    let mut z = zip::ZipWriter::new(std::io::BufWriter::new(f));
    let mut n = 0u64;
    let base = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (i, (src, name, size)) in files.iter().enumerate() {
        if i % 50 == 0 {
            progress(format!("đang nén {}/{} file…", i, files.len()));
        }
        let mut fh = match std::fs::File::open(src) {
            Ok(x) => x,
            Err(e) => {
                skipped.push(format!("{} ({e})", src.display()));
                continue;
            }
        };
        let o = base.last_modified_time(zip_time(src)).large_file(*size >= 0xFFFF_0000);
        z.start_file(name.as_str(), o)?;
        std::io::copy(&mut fh, &mut z).with_context(|| format!("đọc {} lỗi", src.display()))?;
        n += 1;
    }
    z.start_file("DCB-SaoLuu.txt", base)?;
    z.write_all(manifest(n, skipped).as_bytes())?;
    let mut w = z.finish()?;
    w.flush()?;
    w.get_ref().sync_all()?;
    Ok(n)
}

/// .7z: AES-256 + LZMA2, ma hoa ca phan ten file (header). Nen theo khoi (toi da 400 file / 128MB moi khoi)
/// de khong mo qua nhieu file cung luc. Mat khau chi nam trong bo nho, khong qua dong lenh.
fn write_7z(files: &FileList, part: &Path, pw: &str, skipped: &mut Vec<String>, progress: &dyn Fn(String), manifest: &dyn Fn(u64, &[String]) -> String) -> Result<u64> {
    use sevenz_rust2::{
        encoder_options::{AesEncoderOptions, Lzma2Options},
        ArchiveEntry, ArchiveWriter, Password, SourceReader,
    };
    anyhow::ensure!(!pw.is_empty(), "mật khẩu file nén trống");
    let f = std::fs::File::create(part).with_context(|| format!("không ghi được {}", part.display()))?;
    let mut w = ArchiveWriter::new(std::io::BufWriter::new(f)).map_err(|e| anyhow::anyhow!("tạo .7z lỗi: {e}"))?;
    w.set_content_methods(vec![AesEncoderOptions::new(Password::new(pw)).into(), Lzma2Options::from_level(5).into()]);
    w.set_encrypt_header(true);
    let mut n = 0u64;
    let mut i = 0usize;
    while i < files.len() {
        progress(format!("đang nén + mã hoá {}/{} file…", i, files.len()));
        let mut entries = vec![];
        let mut readers = vec![];
        let mut sz = 0u64;
        while i < files.len() && entries.len() < 400 && (entries.is_empty() || sz < 128 << 20) {
            let (src, name, size) = &files[i];
            i += 1;
            match std::fs::File::open(src) {
                Ok(fh) => {
                    entries.push(ArchiveEntry::from_path(src, name.clone()));
                    readers.push(SourceReader::new(fh));
                    sz += size;
                }
                Err(e) => skipped.push(format!("{} ({e})", src.display())),
            }
        }
        if entries.is_empty() {
            continue;
        }
        let k = entries.len() as u64;
        w.push_archive_entries(entries, readers).map_err(|e| anyhow::anyhow!("nén lỗi: {e}"))?;
        n += k;
    }
    let mut info = ArchiveEntry::new_file("DCB-SaoLuu.txt");
    info.last_modified_date = sevenz_rust2::NtTime::now();
    info.has_last_modified_date = true;
    w.push_archive_entry(info, Some(std::io::Cursor::new(manifest(n, skipped).into_bytes()))).map_err(|e| anyhow::anyhow!("nén lỗi: {e}"))?;
    let bw = w.finish().context("ghi .7z lỗi")?;
    let f = bw.into_inner().map_err(|e| e.into_error()).context("ghi .7z lỗi")?;
    f.sync_all()?;
    Ok(n)
}

/// Mo lai .7z bang mat khau, giai nen ra "hu khong" de kiem CRC tung file. Tra ve so muc.
fn verify_7z(part: &Path, pw: &str) -> Result<u64> {
    use sevenz_rust2::{ArchiveReader, Password};
    let mut r = ArchiveReader::open(part, Password::new(pw)).map_err(|e| anyhow::anyhow!("{e}"))?;
    let c = r.archive().files.iter().filter(|f| !f.is_directory).count() as u64;
    r.for_each_entries(|_, rd| {
        std::io::copy(rd, &mut std::io::sink())?;
        Ok(true)
    })
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    Ok(c)
}

/// Mat khau file nen: anh tu tao/doi trong app DCB. Chi 1 ban DPAPI (khoa theo tai khoan Windows nay)
/// o data\secrets\archive-pass.dpapi — thu muc nay khong bao gio duoc sao luu/chep ra ngoai.
pub mod pass {
    use super::*;

    pub const MIN_LEN: usize = 8;

    fn path() -> PathBuf {
        paths::secrets().join("archive-pass.dpapi")
    }
    pub fn is_set() -> bool {
        path().exists()
    }
    /// Thoi diem tao/doi gan nhat (dd/MM/yyyy HH:mm)
    pub fn set_at() -> Option<String> {
        let t = std::fs::metadata(path()).and_then(|m| m.modified()).ok()?;
        Some(chrono::DateTime::<chrono::Local>::from(t).format("%d/%m/%Y %H:%M").to_string())
    }
    pub(crate) fn get() -> Result<String> {
        anyhow::ensure!(is_set(), "chưa tạo mật khẩu file nén — mở app DCB, tab Sao lưu, mục \"Mật khẩu file nén\" để tạo");
        let v = crate::secret::read(&path()).context("không đọc được mật khẩu file nén (có thể đã cài lại Windows) — tạo lại trong tab Sao lưu")?;
        String::from_utf8(v).context("mật khẩu file nén hỏng")
    }
    fn same(a: &[u8], b: &[u8]) -> bool {
        a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
    }
    /// Kiem tra mat khau hien tai (chi so sanh trong bo nho)
    pub fn check(p: &str) -> bool {
        get().map(|g| same(g.as_bytes(), p.as_bytes())).unwrap_or(false)
    }
    /// Kiem tra mat khau moi truoc khi luu
    pub fn validate_new(new: &str, again: &str) -> Result<()> {
        anyhow::ensure!(new.chars().count() >= MIN_LEN, "mật khẩu cần ít nhất {MIN_LEN} ký tự");
        anyhow::ensure!(new.trim() == new, "không để dấu cách ở đầu hoặc cuối mật khẩu");
        anyhow::ensure!(new == again, "hai lần nhập mật khẩu mới không giống nhau");
        Ok(())
    }
    /// Khoi phuc sau cai Win: mat khau vua mo dung ket -> dat lam mat khau file nen (chi khi may chua co).
    pub fn adopt(pw: &str) -> Result<bool> {
        if is_set() {
            return Ok(false);
        }
        anyhow::ensure!(pw.chars().count() >= MIN_LEN, "mật khẩu ngắn hơn {MIN_LEN} ký tự");
        crate::secret::write(&path(), pw.as_bytes())?;
        anyhow::ensure!(check(pw), "lưu mật khẩu không thành công");
        paths::log_line("security.log", "Đã đặt lại mật khẩu file nén từ két vault.dcb khi khôi phục (lệnh tại máy).");
        Ok(true)
    }
    /// Tao (current = None) hoac doi (current = mat khau dang dung).
    pub fn set(current: Option<&str>, new: &str, again: &str) -> Result<()> {
        let changing = is_set();
        if changing {
            anyhow::ensure!(current.is_some_and(check), "mật khẩu hiện tại không đúng");
            anyhow::ensure!(current != Some(new), "mật khẩu mới trùng mật khẩu đang dùng");
        }
        validate_new(new, again)?;
        crate::secret::write(&path(), new.as_bytes())?;
        anyhow::ensure!(check(new), "lưu mật khẩu không thành công");
        let line = if changing { "Đã ĐỔI mật khẩu file nén sao lưu (trong app DCB). File cũ vẫn mở bằng mật khẩu cũ." } else { "Đã TẠO mật khẩu file nén sao lưu (trong app DCB)." };
        paths::log_line("security.log", line);
        blog(line);
        Ok(())
    }
}

/// Chay 1 ban sao luu. `progress` nhan dong trang thai ngan.
pub fn run(id: &str, progress: &dyn Fn(String)) -> Result<Status> {
    let job = load_jobs().into_iter().find(|j| j.id == id).ok_or_else(|| anyhow::anyhow!("không có bản sao lưu {id}"))?;
    let t0 = Instant::now();
    let at = chrono::Local::now();
    let res = (|| -> Result<Status> {
        let _l = lock(&job.id)?;
        let cfg = Config::load()?;
        let root = dest_root(&job.dest)?;
        let s = slug(&job.name);
        let to_drive = job.dest.kind == DestKind::GdriveAgy;
        if to_drive {
            anyhow::ensure!(job.zip && job.encrypt && pass::is_set(), "Google Drive qua Antigravity chỉ nhận bản .7z có mật khẩu — tạo mật khẩu file nén trước");
        }
        let dir = if to_drive { root.clone() } else { root.join(&s) };
        std::fs::create_dir_all(&dir).with_context(|| format!("không tạo được thư mục {}", dir.display()))?;
        // ket dung chung mat khau file nen: lam moi truoc khi chep (co phien Zalo/token moi nhat)
        let mut vault_note = None;
        if job.vault && pass::is_set() && !(cfg!(test) && std::env::var_os("AGENTBOT_HOME").is_none()) {
            progress("đang làm mới két vault.dcb…".into());
            vault_note = Some(match crate::vault::refresh_shared() {
                Ok(k) => format!("làm mới két ({k} mục)"),
                Err(e) => format!("không làm mới được két ({e:#}), chép bản đang có"),
            });
        }
        progress("đang liệt kê file…".into());
        let p = plan(&job, &cfg, Some(&root));
        anyhow::ensure!(!p.files.is_empty(), "không có file nào để sao lưu{}", if p.notes.is_empty() { String::new() } else { format!(" ({})", p.notes.join("; ")) });
        let total: u64 = p.files.iter().map(|f| f.2).sum();
        if let Some((free, _)) = free_space(&dir) {
            anyhow::ensure!(free > total + 50_000_000, "nơi lưu chỉ còn {} trống, cần khoảng {}", human_bytes(free), human_bytes(total));
        }
        let mut skipped = p.skipped.clone();
        let mut notes = p.notes.clone();
        notes.extend(vault_note);
        let encrypted = job.zip && job.encrypt;
        let manifest = |n: u64, skipped: &[String]| {
            format!(
                "Bản sao lưu DCB \"{}\"\r\nLúc: {}\r\nMáy: {}\r\nNguồn: {}\r\nSố file: {n}\r\nBỏ qua: {}\r\n{}\r\nKhông có file bí mật DPAPI (data\\secrets, data\\zalo). Két vault.dcb (nếu có) mã hoá bằng chính mật khẩu file nén.{}\r\n",
                job.name,
                at.format("%d/%m/%Y %H:%M:%S"),
                std::env::var("COMPUTERNAME").unwrap_or_default(),
                job.sources_text(),
                skipped.len(),
                skipped.iter().take(100).cloned().collect::<Vec<_>>().join("\r\n"),
                if encrypted { "\r\nFile .7z này mã hoá AES-256 (cả tên file) bằng mật khẩu file nén anh tạo trong app DCB." } else { "" }
            )
        };
        let (file, bytes, n) = if job.zip {
            let pw = if encrypted { Some(pass::get()?) } else { None };
            let ext = if pw.is_some() { "7z" } else { "zip" };
            let name = format!("{s}-{}.{ext}", at.format("%Y%m%d-%H%M%S"));
            let fin = dir.join(&name);
            let part = dir.join(format!("{name}.partial"));
            let r = match &pw {
                Some(pw) => write_7z(&p.files, &part, pw, &mut skipped, progress, &manifest),
                None => write_zip(&p.files, &part, &mut skipped, progress, &manifest),
            };
            let n = match r {
                Ok(n) => n,
                Err(e) => {
                    let _ = std::fs::remove_file(&part);
                    return Err(e);
                }
            };
            // kiem tra lai: mo lai file (giai ma bang mat khau neu co), doc het + kiem CRC
            progress(format!("đang kiểm tra file .{ext}…"));
            let check = match &pw {
                Some(pw) => verify_7z(&part, pw),
                None => zip::ZipArchive::new(std::fs::File::open(&part)?).map(|a| a.len() as u64).map_err(anyhow::Error::from),
            };
            match check {
                Ok(c) if c == n + 1 => {}
                Ok(c) => {
                    let _ = std::fs::remove_file(&part);
                    bail!("file .{ext} kiểm tra lại không khớp ({c} mục, cần {})", n + 1);
                }
                Err(e) => {
                    let _ = std::fs::remove_file(&part);
                    bail!("file .{ext} hỏng khi kiểm tra lại: {e:#}");
                }
            }
            std::fs::rename(&part, &fin)?;
            let b = std::fs::metadata(&fin).map(|m| m.len()).unwrap_or(0);
            if to_drive {
                let folder = job.dest.path.trim().to_string();
                let r = crate::gdrive::upload(&fin, &folder, job.keep, &|n: &str| is_job_zip(n, &s), progress);
                // ban tam tren may: xoa du day duoc hay khong (khong de .7z nam lai o thu muc tam)
                let _ = std::fs::remove_file(&fin);
                let up = r?;
                notes.push(format!("đã kiểm trên Drive ({} bản của bản sao lưu này đang có)", up.on_drive));
                if !up.trashed.is_empty() {
                    notes.push(format!("chuyển {} bản cũ vào thùng rác Drive theo quy tắc giữ {} bản", up.trashed.len(), job.keep));
                }
                (format!("Drive:/{folder}/{name}"), up.size.unwrap_or(b), n)
            } else {
                let gone = retention(&dir, &s, job.keep);
                if !gone.is_empty() {
                    notes.push(format!("xoá {} bản cũ theo quy tắc giữ {} bản", gone.len(), job.keep));
                }
                (fin.display().to_string(), b, n)
            }
        } else {
            // chep thang: chi chep file moi/doi, KHONG xoa gi o noi luu
            let mut n = 0u64;
            let mut b = 0u64;
            for (i, (src, name, size)) in p.files.iter().enumerate() {
                if i % 50 == 0 {
                    progress(format!("đang chép {}/{} file…", i, p.files.len()));
                }
                let dst = dir.join(name.replace('/', "\\"));
                let same = std::fs::metadata(&dst).ok().is_some_and(|d| d.len() == *size && std::fs::metadata(src).and_then(|s| s.modified()).ok() <= d.modified().ok());
                if same {
                    continue;
                }
                if let Some(pp) = dst.parent() {
                    std::fs::create_dir_all(pp)?;
                }
                match std::fs::copy(src, &dst) {
                    Ok(x) => {
                        n += 1;
                        b += x;
                    }
                    Err(e) => skipped.push(format!("{} ({e})", src.display())),
                }
            }
            notes.push(format!("chép {n} file mới/đổi trên tổng {}", p.files.len()));
            (dir.display().to_string(), b, n)
        };
        let mut msg = format!("{n} file, {}", human_bytes(bytes));
        if !skipped.is_empty() {
            msg.push_str(&format!("; bỏ qua {} file không đọc được", skipped.len()));
            for s in skipped.iter().take(20) {
                blog(&format!("  bỏ qua: {s}"));
            }
        }
        if !notes.is_empty() {
            msg.push_str(&format!("; {}", notes.join("; ")));
        }
        Ok(Status { at: at.format("%d/%m %H:%M").to_string(), ok: true, msg, file, files: n, bytes, secs: t0.elapsed().as_secs() })
    })();
    let st = match res {
        Ok(s) => s,
        Err(e) => Status { at: at.format("%d/%m %H:%M").to_string(), ok: false, msg: format!("{e:#}"), secs: t0.elapsed().as_secs(), ..Default::default() },
    };
    blog(&format!("\"{}\" ({}): {} — {}{}", job.name, job.id, if st.ok { "OK" } else { "LỖI" }, st.msg, if st.file.is_empty() { String::new() } else { format!(" → {}", st.file) }));
    // "dang chay" (bi khoa) thi khong ghi de trang thai lan truoc
    if st.ok || st.msg != "bản sao lưu này đang chạy" {
        set_status(&job.id, &st);
    }
    progress(String::new());
    if st.ok {
        Ok(st)
    } else {
        bail!("{}", st.msg)
    }
}

/// `DCB.exe --backup-run <id>` (Task Scheduler): chay, loi thi bao anh qua Zalo
pub fn run_scheduled(id: &str) {
    if let Err(e) = run(id, &|_| {}) {
        let name = load_jobs().into_iter().find(|j| j.id == id).map(|j| j.name).unwrap_or_else(|| id.to_string());
        if e.to_string() != "bản sao lưu này đang chạy" {
            let _ = crate::inbox::OutMsg::new("", "text", &format!("Sao lưu theo lịch \"{name}\" bị lỗi: {e:#}. Mở app DCB, tab Sao lưu để xem / chạy lại."), vec![]).write();
        }
    }
}

// ---------------------------------------------------------------- Task Scheduler

fn ps(script: &str) -> Result<String> {
    use base64::Engine;
    let utf16: Vec<u8> = script.encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
    let enc = base64::engine::general_purpose::STANDARD.encode(utf16);
    let o = Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-EncodedCommand", &enc]).creation_flags(NO_WINDOW).output().context("không chạy được PowerShell")?;
    let out = String::from_utf8_lossy(&o.stdout).trim().to_string();
    if !o.status.success() {
        let err = String::from_utf8_lossy(&o.stderr);
        let line = err.lines().find(|l| !l.trim().is_empty()).unwrap_or("lỗi không rõ").trim().to_string();
        bail!("{line}");
    }
    Ok(out)
}

fn q(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

pub const TASK_PATH: &str = r"\AgentBot\";
pub fn task_name(id: &str) -> String {
    format!("SaoLuu-{id}")
}

/// Tao / cap nhat lich chay cua job (tat hoac "chi chay tay" thi go lich)
pub fn register(job: &Job) -> Result<()> {
    if !job.enabled || job.sched.kind == SchedKind::Manual {
        return unregister(&job.id);
    }
    let exe = paths::root().join("DCB.exe");
    anyhow::ensure!(exe.exists(), "không thấy {}", exe.display());
    let s = &job.sched;
    let at = q(&s.at);
    let trig = match s.kind {
        SchedKind::Daily => format!("New-ScheduledTaskTrigger -Daily -At {at}"),
        SchedKind::Weekly => format!("New-ScheduledTaskTrigger -Weekly -DaysOfWeek {} -At {at}", DAYS_EN[s.day.min(6) as usize]),
        SchedKind::Hours => format!("New-ScheduledTaskTrigger -Once -At {at} -RepetitionInterval (New-TimeSpan -Hours {}) -RepetitionDuration (New-TimeSpan -Days 3650)", s.every.clamp(1, 24)),
        SchedKind::Manual => unreachable!(),
    };
    let script = format!(
        "$ErrorActionPreference='Stop'\n\
         $a = New-ScheduledTaskAction -Execute {} -Argument {} -WorkingDirectory {}\n\
         $t = {trig}\n\
         $s = New-ScheduledTaskSettingsSet -StartWhenAvailable -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit (New-TimeSpan -Hours 4) -MultipleInstances IgnoreNew\n\
         Register-ScheduledTask -TaskPath {} -TaskName {} -Action $a -Trigger $t -Settings $s -Description {} -Force | Out-Null\n\
         'ok'",
        q(&exe.display().to_string()),
        q(&format!("--backup-run {}", job.id)),
        q(&paths::root().display().to_string()),
        q(TASK_PATH),
        q(&task_name(&job.id)),
        q(&format!("DCB sao lưu \"{}\" ({}) — sửa trong app DCB, tab Sao lưu", job.name, job.sched_text())),
    );
    let out = ps(&script)?;
    anyhow::ensure!(out.ends_with("ok"), "Task Scheduler không xác nhận: {out}");
    blog(&format!("đặt lịch \"{}\": {} ({}{})", job.name, job.sched_text(), TASK_PATH, task_name(&job.id)));
    Ok(())
}

pub fn unregister(id: &str) -> Result<()> {
    let script = format!(
        "$t = Get-ScheduledTask -TaskPath {} -TaskName {} -ErrorAction SilentlyContinue\nif ($t) {{ Unregister-ScheduledTask -TaskPath {} -TaskName {} -Confirm:$false -ErrorAction Stop }}\n'ok'",
        q(TASK_PATH),
        q(&task_name(id)),
        q(TASK_PATH),
        q(&task_name(id))
    );
    ps(&script)?;
    Ok(())
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TaskInfo {
    pub state: String,
    pub next: String,
    pub last: String,
    pub result: i64,
}

impl TaskInfo {
    pub fn result_text(&self) -> String {
        match self.result {
            0 => "thành công".into(),
            0x41301 => "đang chạy".into(),
            0x41303 => "chưa chạy lần nào".into(),
            r if r as u32 == 0x800710E0 => "Windows từ chối chạy lúc đó (0x800710E0)".into(),
            r => format!("mã lỗi 0x{:08X}", r as u32),
        }
    }
}

/// Moi task trong \AgentBot\ : ten -> thong tin
pub fn tasks() -> HashMap<String, TaskInfo> {
    let script = "Get-ScheduledTask -TaskPath '\\AgentBot\\' -ErrorAction SilentlyContinue | ForEach-Object { $i = $_ | Get-ScheduledTaskInfo; \
        $n = if ($i.NextRunTime) { $i.NextRunTime.ToString('dd/MM HH:mm') } else { '' }; \
        $l = if ($i.LastRunTime -and $i.LastRunTime.Year -gt 2000) { $i.LastRunTime.ToString('dd/MM HH:mm') } else { '' }; \
        '{0}|{1}|{2}|{3}|{4}' -f $_.TaskName, $_.State, $n, $l, $i.LastTaskResult }";
    let mut m = HashMap::new();
    if let Ok(out) = ps(script) {
        for l in out.lines() {
            let p: Vec<&str> = l.trim().split('|').collect();
            if p.len() == 5 {
                m.insert(p[0].to_string(), TaskInfo { state: p[1].into(), next: p[2].into(), last: p[3].into(), result: p[4].trim().parse().unwrap_or(0) });
            }
        }
    }
    m
}

/// Chay ngay 1 task co san (vd DongBoNAS)
pub fn run_task(name: &str) -> Result<()> {
    ps(&format!("Start-ScheduledTask -TaskPath {} -TaskName {} -ErrorAction Stop\n'ok'", q(TASK_PATH), q(name)))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chay tay SAU KHI cai DCB.exe moi: dat lich that trong Task Scheduler, kich chay, doi ket qua, go sach.
    /// AGENTBOT_BK_OUT=<thu muc tam> cargo test --release --lib backup::tests::real_task_roundtrip -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real_task_roundtrip() {
        let out = std::env::var("AGENTBOT_BK_OUT").expect("AGENTBOT_BK_OUT");
        let before = std::fs::read(jobs_file()).ok();
        let mut j = Job { id: format!("test{}", rand::random::<u16>()), name: "DCB thu lich".into(), vault: false, app: false, keep: 1, ..Default::default() };
        j.dest = Dest { kind: DestKind::Folder, path: out.clone(), ..Default::default() };
        j.sched = Sched { kind: SchedKind::Daily, at: "04:44".into(), ..Default::default() };
        let mut all = load_jobs();
        all.push(j.clone());
        save_jobs(&all).unwrap();
        let r = (|| -> Result<Status> {
            register(&j)?;
            let t = tasks();
            let ti = t.get(&task_name(&j.id)).ok_or_else(|| anyhow::anyhow!("task chua co"))?;
            println!("task: {ti:?}");
            run_task(&task_name(&j.id))?;
            for _ in 0..120 {
                std::thread::sleep(std::time::Duration::from_millis(500));
                if let Some(s) = load_status().get(&j.id) {
                    return Ok(s.clone());
                }
            }
            bail!("het gio cho ket qua")
        })();
        let un = unregister(&j.id);
        match &before {
            Some(b) => paths::write_atomic(&jobs_file(), b).unwrap(),
            None => {
                let _ = std::fs::remove_file(jobs_file());
            }
        }
        let mut st = load_status();
        st.remove(&j.id);
        let _ = paths::write_atomic(&status_file(), serde_json::to_string_pretty(&st).unwrap().as_bytes());
        un.unwrap();
        let s = r.unwrap();
        println!("status: {s:?}");
        assert!(s.ok, "{}", s.msg);
        assert!(Path::new(&s.file).exists());
        assert!(!tasks().contains_key(&task_name(&j.id)), "task chua go");
    }

    /// cargo test --release --lib backup::tests::register_kinds -- --ignored --nocapture
    #[test]
    #[ignore]
    fn register_kinds() {
        for (k, day, every) in [(SchedKind::Weekly, 3u8, 6u32), (SchedKind::Hours, 0, 6)] {
            let j = Job { id: format!("kind{}", rand::random::<u16>()), name: "DCB thu kieu lich".into(), sched: Sched { kind: k, at: "04:44".into(), day, every }, ..Default::default() };
            register(&j).unwrap();
            let t = tasks().get(&task_name(&j.id)).cloned();
            let xml = Command::new("schtasks").args(["/Query", "/TN", &format!("{TASK_PATH}{}", task_name(&j.id)), "/XML"]).creation_flags(NO_WINDOW).output().unwrap();
            let xml = String::from_utf8_lossy(&xml.stdout).to_string();
            unregister(&j.id).unwrap();
            println!("{k:?}: {t:?}");
            for tag in ["<Interval>", "<Duration>", "<DaysOfWeek>", "<StartWhenAvailable>", "<DisallowStartIfOnBatteries>", "<Command>", "<Arguments>"] {
                if let Some(l) = xml.lines().find(|l| l.contains(tag)) {
                    println!("   {}", l.trim());
                }
            }
            assert!(t.is_some_and(|t| !t.next.is_empty()));
            assert!(!tasks().contains_key(&task_name(&j.id)));
        }
    }

    #[test]
    fn slug_and_zip_names() {
        assert_eq!(slug("Brain + app"), "Brain-app");
        assert_eq!(slug("Sao lưu Đầy đủ hằng ngày"), "Sao-luu-Day-du-hang-ngay");
        assert_eq!(slug("  ##  "), "");
        assert!(is_job_zip("Brain-app-20261214-153000.zip", "Brain-app"));
        assert!(!is_job_zip("Brain-app-20261214-153000.zip.partial", "Brain-app"));
        assert!(!is_job_zip("Brain-app-x-20261214-153000.zip", "Brain-app"));
        assert!(!is_job_zip("anh-tu-de.zip", "Brain-app"));
        assert_eq!(parse_hhmm("03:00"), Some((3, 0)));
        assert_eq!(parse_hhmm("24:00"), None);
    }

    #[test]
    fn excludes_secrets_and_build() {
        let r = paths::root();
        let ex = app_excludes();
        assert!(ex.iter().any(|e| under(&r.join(r"data\secrets\hmac.key"), e)));
        assert!(ex.iter().any(|e| under(&r.join(r"DATA\Zalo\session.bin"), e)));
        assert!(ex.iter().any(|e| under(&r.join(r"code\target\release\DCB.exe"), e)));
        assert!(!ex.iter().any(|e| under(&r.join(r"data\secretsX\a"), e)));
        assert!(!ex.iter().any(|e| under(&r.join(r"code\src\main.rs"), e)));
    }

    #[test]
    fn seven_zip_encrypted_roundtrip() {
        let d = std::env::temp_dir().join(format!("dcb-7z-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("src")).unwrap();
        let mut files = vec![];
        for (i, body) in ["xin chào", "", "bí mật ghi chú"].iter().enumerate() {
            let f = d.join("src").join(format!("f{i}.md"));
            std::fs::write(&f, body).unwrap();
            files.push((f, format!("brain/ghi-chú-{i}.md"), body.len() as u64));
        }
        files.push((d.join("src").join("khong-co.md"), "brain/khong-co.md".into(), 0));
        let part = d.join("a.7z.partial");
        let mut skipped = vec![];
        let pw = "Mật-khẩu thử 123";
        let n = write_7z(&files, &part, pw, &mut skipped, &|_| {}, &|n, _| format!("{n} file")).unwrap();
        assert_eq!(n, 3);
        assert_eq!(skipped.len(), 1);
        assert_eq!(verify_7z(&part, pw).unwrap(), 4);
        // sai mat khau: khong mo duoc, ten file cung bi an
        assert!(verify_7z(&part, "sai mật khẩu").is_err());
        let raw = std::fs::read(&part).unwrap();
        assert!(!raw.windows(5).any(|w| w == b"brain"));
        let txt: Vec<u16> = "brain".encode_utf16().collect();
        let le: Vec<u8> = txt.iter().flat_map(|c| c.to_le_bytes()).collect();
        assert!(!raw.windows(le.len()).any(|w| w == le.as_slice()));
        // doc dung noi dung
        let mut r = sevenz_rust2::ArchiveReader::open(&part, sevenz_rust2::Password::new(pw)).unwrap();
        let mut got = vec![];
        r.for_each_entries(|e, rd| {
            let mut b = String::new();
            rd.read_to_string(&mut b)?;
            got.push((e.name.clone(), b));
            Ok(true)
        })
        .unwrap();
        assert!(got.contains(&("brain/ghi-chú-2.md".to_string(), "bí mật ghi chú".to_string())));
        assert!(got.contains(&("brain/ghi-chú-1.md".to_string(), String::new())));
        assert!(got.contains(&("DCB-SaoLuu.txt".to_string(), "3 file".to_string())));
        assert!(is_job_zip("Brain-app-20261214-153000.7z", "Brain-app"));
        assert!(!is_job_zip("Brain-app-20261214-153000.7z.partial", "Brain-app"));
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// Chay that trong thu muc thu (AGENTBOT_HOME phai la thu muc scratch), mo lai bang 7-Zip that.
    #[test]
    #[ignore]
    fn sandbox_7z_job() {
        let home = std::env::var("AGENTBOT_HOME").expect("AGENTBOT_HOME");
        assert!(home.contains("scratchpad"), "chi chay trong thu muc thu");
        let out = std::env::var("AGENTBOT_BK_OUT").expect("AGENTBOT_BK_OUT");
        let src = std::path::PathBuf::from(&out).with_file_name("bk7src");
        std::fs::create_dir_all(src.join("sub")).unwrap();
        std::fs::write(src.join("ghi chú.md"), "nội dung bí mật").unwrap();
        std::fs::write(src.join("sub").join("b.txt"), vec![b'x'; 300_000]).unwrap();
        let _ = std::fs::remove_file(paths::secrets().join("archive-pass.dpapi"));
        let mut j = Job { id: "t7z".into(), name: "Thu 7z".into(), brain: false, app: false, vault: false, extra: vec![src.display().to_string()], keep: 2, ..Default::default() };
        j.dest = Dest { kind: DestKind::Folder, path: out.clone(), ..Default::default() };
        save_jobs(&[j.clone()]).unwrap();
        // chua co mat khau -> loi, khong tao file
        let e = run("t7z", &|_| {}).unwrap_err().to_string();
        assert!(e.contains("chưa tạo mật khẩu"), "{e}");
        assert!(!load_status()["t7z"].ok);
        assert_eq!(std::fs::read_dir(std::path::Path::new(&out).join("Thu-7z")).unwrap().count(), 0, "khong tao file khi thieu mat khau");
        pass::set(None, "Thử 7z mật khẩu", "Thử 7z mật khẩu").unwrap();
        assert!(pass::set(Some("sai"), "Khác hẳn 12345", "Khác hẳn 12345").is_err());
        for _ in 0..3 {
            let st = run("t7z", &|_| {}).unwrap();
            assert!(st.ok, "{}", st.msg);
            println!("{} | {}", st.file, st.msg);
            std::thread::sleep(std::time::Duration::from_millis(1100));
        }
        pass::set(Some("Thử 7z mật khẩu"), "Mật khẩu mới 2", "Mật khẩu mới 2").unwrap();
        let st = run("t7z", &|_| {}).unwrap();
        assert!(st.ok && st.file.ends_with(".7z"), "{}", st.msg);
        println!("LAST {}", st.file);
        let n = std::fs::read_dir(std::path::Path::new(&out).join("Thu-7z")).unwrap().count();
        assert_eq!(n, 2, "giu 2 ban");
    }

    /// Ket dung chung mat khau file nen — chay trong thu muc thu (ket ghi vao <thu muc thu>\setup)
    #[test]
    #[ignore]
    fn sandbox_shared_vault() {
        let home = std::env::var("AGENTBOT_HOME").expect("AGENTBOT_HOME");
        assert!(home.contains("scratchpad"), "chi chay trong thu muc thu");
        let cfg = Config::load().unwrap();
        let vp = crate::vault::vault_path(&cfg);
        assert!(vp.display().to_string().contains("scratchpad"), "ket phai nam trong thu muc thu: {}", vp.display());
        let out = std::env::var("AGENTBOT_BK_OUT").expect("AGENTBOT_BK_OUT");
        let _ = std::fs::remove_file(paths::secrets().join("archive-pass.dpapi"));
        let _ = std::fs::remove_file(&vp);
        assert!(crate::vault::refresh_shared().is_err(), "chua co mat khau thi khong tao ket");
        let (p1, p2) = ("Mật khẩu két chung 1", "Mật khẩu két chung 2");
        pass::set(None, p1, p1).unwrap();
        let k = crate::vault::refresh_shared().unwrap();
        println!("ket {} muc", k);
        assert!(crate::vault::import(p1, &vp, false).is_ok());
        pass::set(Some(p1), p2, p2).unwrap();
        crate::vault::refresh_shared().unwrap();
        assert!(crate::vault::import(p1, &vp, false).is_err(), "mat khau cu khong mo duoc ket moi");
        assert!(crate::vault::import(p2, &vp, false).is_ok());
        // gia lap cai lai Win: mat ban DPAPI -> mo ket bang mat khau -> lay lai mat khau file nen
        std::fs::remove_file(paths::secrets().join("archive-pass.dpapi")).unwrap();
        assert!(!pass::adopt("ngắn").unwrap_or(false));
        assert!(pass::adopt(p2).unwrap());
        assert!(!pass::adopt("khác hẳn 123456").unwrap(), "da co thi khong de");
        assert!(pass::check(p2));
        // ban sao luu co ket: ket duoc lam moi roi nam trong .7z
        let mut j = Job { id: "tvault".into(), name: "Thu ket".into(), brain: false, app: false, vault: true, ..Default::default() };
        j.dest = Dest { kind: DestKind::Folder, path: out.clone(), ..Default::default() };
        save_jobs(&[j]).unwrap();
        let st = run("tvault", &|_| {}).unwrap();
        println!("{} | {}", st.file, st.msg);
        assert!(st.msg.contains("làm mới két"), "{}", st.msg);
        let mut r = sevenz_rust2::ArchiveReader::open(&st.file, sevenz_rust2::Password::new(p2)).unwrap();
        let mut inner = vec![];
        r.for_each_entries(|e, rd| {
            if e.name == "ket-bi-mat/vault.dcb" {
                rd.read_to_end(&mut inner)?;
            }
            Ok(true)
        })
        .unwrap();
        assert!(!inner.is_empty());
        assert!(crate::vault::open(p2, &inner).is_ok(), "ket trong file nen mo bang cung mat khau");
        assert!(crate::vault::open(p1, &inner).is_err());
    }

    #[test]
    fn archive_password_rules() {
        assert!(pass::validate_new("ngắn", "ngắn").is_err());
        assert!(pass::validate_new(" có cách đầu", " có cách đầu").is_err());
        assert!(pass::validate_new("đủ dài 12345", "đủ dài 1234").is_err());
        assert!(pass::validate_new("đủ dài 12345", "đủ dài 12345").is_ok());
    }

    #[test]
    fn retention_only_touches_own_zips() {
        let d = std::env::temp_dir().join(format!("dcb-bk-{}", rand::random::<u32>()));
        std::fs::create_dir_all(&d).unwrap();
        for n in ["A-20261201-010000.zip", "A-20261202-010000.zip", "A-20261203-010000.zip", "A-20261204-010000.zip", "ghi-chu.txt", "B-20261201-010000.zip", "A-20261205-010000.zip.partial"] {
            std::fs::write(d.join(n), b"x").unwrap();
        }
        let gone = retention(&d, "A", 2);
        assert_eq!(gone, vec!["A-20261202-010000.zip".to_string(), "A-20261201-010000.zip".to_string()]);
        let left: Vec<String> = { let mut v: Vec<String> = std::fs::read_dir(&d).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect(); v.sort(); v };
        assert_eq!(left, vec!["A-20261203-010000.zip", "A-20261204-010000.zip", "A-20261205-010000.zip.partial", "B-20261201-010000.zip", "ghi-chu.txt"]);
        assert!(retention(&d, "A", 0).is_empty());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
