//! Sao luu theo lich (tab "Sao lưu" trong app DCB) — anh yeu cau 14/12/2026.
//! - Moi "ban sao luu" (Job): nguon (Brain, thu muc app, ket bi mat, thu muc khac) -> noi luu
//!   (NAS, OneDrive, Google Drive, USB/o rieng nhan theo ma o, thu muc tren may), nen zip, giu N ban.
//! - Lich chay bang Task Scheduler: \AgentBot\SaoLuu-<id> chay `DCB.exe --backup-run <id>`
//!   (DCB.exe khong co cua so dong lenh -> khong bao gio hien gi len man hinh).
//! - Bi mat: KHONG BAO GIO chep data\secrets, data\zalo (file DPAPI). Ket vault.dcb da ma hoa bang
//!   mat khau anh giu nen duoc chep nguyen file.
//! - Khong xoa gi ngoai quy tac "giu N ban gan nhat" anh dat (chi xoa file .zip/.7z do chinh job tao).
//! - Mat khau file nen (anh chot 14/12/2026: "chi pass o file nen"): anh tu tao
//!   trong app DCB; ban sao luu ma hoa thanh .7z AES-256, an ca ten file, mo bang 7-Zip. Mat khau chi
//!   luu 1 ban DPAPI trong data\secrets (khong bao gio ra khoi may, khong ghi log/brain) de lich chay ngam
//!   ma hoa duoc. Khong co mat khau thi ban ma hoa BAO LOI, khong bao gio lang le nen khong mat khau.

use std::{
    collections::HashMap,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use crate::paths;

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
pub fn blog(line: &str) {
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

/// T143: ban sao luu Brain + app + ket vao USB / o rieng (nhan theo ma o), hang ngay, .7z mat khau san co
pub fn drive_job(name: &str, d: &DriveInfo, folder: &str, at: &str, keep: u32) -> Job {
    Job {
        id: new_id(),
        name: name.into(),
        enabled: true,
        brain: true,
        app: true,
        vault: true,
        extra: vec![],
        dest: Dest { kind: DestKind::Drive, path: folder.into(), serial: d.serial, label: if d.label.is_empty() { format!("{}:", d.letter) } else { d.label.clone() } },
        sched: Sched { kind: SchedKind::Daily, at: at.into(), day: 0, every: 6 },
        zip: true,
        keep,
        encrypt: true,
    }
}

/// O dung duoc lam noi luu USB: o that tren may (khong o mang), khong phai o he thong / o chua thu muc app
pub fn drive_ok_for_backup(d: &DriveInfo, app_root: &Path) -> Result<()> {
    anyhow::ensure!(!d.network, "{}: là ổ mạng, chọn USB / ổ cắm ngoài", d.letter);
    anyhow::ensure!(d.serial != 0, "{}: không đọc được mã ổ", d.letter);
    let app = app_root.to_string_lossy().chars().next().map(|c| c.to_ascii_uppercase());
    anyhow::ensure!(Some(d.letter.to_ascii_uppercase()) != app, "{}: là ổ đang chứa DCB — sao lưu phải ra ổ khác", d.letter);
    anyhow::ensure!(!d.letter.eq_ignore_ascii_case(&'C'), "C: là ổ Windows — chọn USB / ổ cắm ngoài");
    Ok(())
}

/// `agentbot backup-job add-drive`: tao (hoac tra ve ban co san cung o) + dat lich trong Task Scheduler
pub fn ensure_drive_job(letter: char, name: &str, folder: &str, at: &str, keep: u32) -> Result<(Job, bool)> {
    anyhow::ensure!(pass::is_set(), "chưa tạo mật khẩu file nén — mở HUD, trang SAO LƯU, mục \"Mật khẩu file nén\" để tạo");
    let d = drives().into_iter().find(|x| x.letter.eq_ignore_ascii_case(&letter)).ok_or_else(|| anyhow::anyhow!("không thấy ổ {letter}: — cắm USB vào rồi chạy lại"))?;
    drive_ok_for_backup(&d, &paths::root())?;
    let mut jobs = load_jobs();
    if let Some(j) = jobs.iter().find(|j| j.dest.kind == DestKind::Drive && j.dest.serial == d.serial) {
        return Ok((j.clone(), false));
    }
    let j = drive_job(name, &d, folder, at, keep);
    j.validate()?;
    jobs.push(j.clone());
    save_jobs(&jobs)?;
    register(&j)?;
    Ok((j, true))
}

/// T143: USB rut ra thi khong bao loi moi ngay. Dem tu lan co ban moi (hoac lan dau thay thieu);
/// qua 3 ngay chua co ban moi -> nhac anh DUNG 1 lan; co ban moi thi dem lai.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
pub struct UsbNag {
    pub since: i64,
    pub nagged: bool,
}

pub const USB_NAG_SECS: i64 = 3 * 86_400;

/// (trang thai moi, co nhac khong)
pub fn usb_nag_step(rec: Option<UsbNag>, now: i64, ok: bool) -> (UsbNag, bool) {
    if ok {
        return (UsbNag { since: now, nagged: false }, false);
    }
    let r = rec.unwrap_or(UsbNag { since: now, nagged: false });
    if !r.nagged && now - r.since > USB_NAG_SECS {
        return (UsbNag { since: r.since, nagged: true }, true);
    }
    (r, false)
}

fn usb_nag_file() -> PathBuf {
    paths::state().join("usb-nhac.json")
}

fn usb_nag_update(id: &str, ok: bool) -> bool {
    let mut all: HashMap<String, UsbNag> = std::fs::read(usb_nag_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let (r, nag) = usb_nag_step(all.get(id).copied(), chrono::Local::now().timestamp(), ok);
    all.insert(id.to_string(), r);
    let _ = paths::write_atomic(&usb_nag_file(), serde_json::to_string(&all).unwrap_or_default().as_bytes());
    nag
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

pub fn set_status(id: &str, st: &Status) {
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

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Dung luong con trong cua o chua `p` (duong dan phai ton tai)
pub fn free_space(p: &Path) -> Option<(u64, u64)> {
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let w = wide(&p.display().to_string());
    let (mut avail, mut total, mut tf) = (0u64, 0u64, 0u64);
    let ok = unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut avail, &mut total, &mut tf) };
    (ok != 0).then_some((avail, total))
}

/// Cac o dia dang co (o cung, USB, o mang). Bo o CD va o khong doc duoc.
/// O mang (vd Z:\\ gan NAS). GetDriveTypeW khong cham vao o nen khong treo.
pub fn is_network_root(root: &str) -> bool {
    use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
    let w = wide(root);
    // SAFETY: chuoi UTF-16 ket thuc 0
    unsafe { GetDriveTypeW(w.as_ptr()) == 4 }
}

/// T143: o USB cua ban sao luu (DestKind::Drive) dang cam, vd "H:\\". Doc tu bo dem; het han (30s) thi
/// do lai o luong rieng (drives() co the treo vai giay khi o mang rot) — khong bao gio chan HUD.
pub fn usb_backup_root_cached() -> Option<String> {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;
    static CACHE: Mutex<Option<(std::time::Instant, Option<String>)>> = Mutex::new(None);
    static BUSY: AtomicBool = AtomicBool::new(false);
    let cur = CACHE.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let stale = cur.as_ref().is_none_or(|(t, _)| t.elapsed() > std::time::Duration::from_secs(30));
    if stale && !BUSY.swap(true, Ordering::SeqCst) {
        std::thread::spawn(|| {
            let serials: Vec<u32> = load_jobs().into_iter().filter(|j| j.enabled && j.dest.kind == DestKind::Drive && j.dest.serial != 0).map(|j| j.dest.serial).collect();
            let found = if serials.is_empty() { None } else { drives().into_iter().find(|d| serials.contains(&d.serial)).map(|d| format!("{}:\\", d.letter)) };
            *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = Some((std::time::Instant::now(), found));
            BUSY.store(false, Ordering::SeqCst);
        });
    }
    cur.and_then(|(_, v)| v)
}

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
    /// t113 P2: plugin backup (chạy trong tiến trình gọi) cần để mã hoá; không bao giờ ghi log / gửi ra ngoài
    pub fn get() -> Result<String> {
        anyhow::ensure!(is_set(), "chưa tạo mật khẩu file nén — mở HUD, trang SAO LƯU, mục \"Mật khẩu file nén\" để tạo");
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
/// t113 P2: phần chạy nằm trong plugin `backup`; chạy ngay trong tiến trình gọi (như trước), không giới hạn 30 phút.
pub fn run(id: &str, progress: &dyn Fn(String)) -> Result<Status> {
    let out = crate::plugins::invoke_here_progress("backup-engine", &["run", id], &format!("backup-{id}"), progress)?;
    let st: Status = serde_json::from_str(&out).context("plugin backup trả kết quả lạ")?;
    Ok(st)
}


/// `DCB.exe --backup-run <id>` (Task Scheduler): chay, loi thi bao anh qua Zalo
pub fn run_scheduled(id: &str) {
    let job = load_jobs().into_iter().find(|j| j.id == id);
    // T143: noi luu USB / o rieng chua cam -> im lang ghi log, qua 3 ngay chua co ban moi thi nhac 1 lan
    if let Some(j) = job.as_ref().filter(|j| j.dest.kind == DestKind::Drive) {
        if dest_root(&j.dest).is_err() {
            paths::log_line("agentbot.log", &format!("Sao lưu \"{}\": ổ {} chưa cắm, bỏ lượt này", j.name, j.dest.label));
            if usb_nag_update(id, false) {
                let _ = crate::inbox::OutMsg::new("", "text", &format!("Đã hơn 3 ngày chưa có bản sao lưu mới vào ổ \"{}\" (\"{}\"): anh cắm USB vào máy, DCB tự sao lưu ở lượt kế tiếp.", j.dest.label, j.name), vec![]).write();
            }
            return;
        }
    }
    let r = run(id, &|_| {});
    if job.as_ref().is_some_and(|j| j.dest.kind == DestKind::Drive) && r.as_ref().is_ok_and(|s| s.ok) {
        usb_nag_update(id, true);
    }
    if let Err(e) = r {
        let name = load_jobs().into_iter().find(|j| j.id == id).map(|j| j.name).unwrap_or_else(|| id.to_string());
        if e.to_string() != "bản sao lưu này đang chạy" {
            let _ = crate::inbox::OutMsg::new("", "text", &format!("Sao lưu theo lịch \"{name}\" bị lỗi: {e:#}. Mở HUD, trang SAO LƯU để xem / chạy lại."), vec![]).write();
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
    fn archive_password_rules() {
        assert!(pass::validate_new("ngắn", "ngắn").is_err());
        assert!(pass::validate_new(" có cách đầu", " có cách đầu").is_err());
        assert!(pass::validate_new("đủ dài 12345", "đủ dài 1234").is_err());
        assert!(pass::validate_new("đủ dài 12345", "đủ dài 12345").is_ok());
    }

}

#[cfg(test)]
mod t143_usb_tests {
    use super::*;

    fn usb(letter: char, network: bool, serial: u32) -> DriveInfo {
        DriveInfo { letter, label: "UnionSine".into(), serial, removable: true, network, free: 1, total: 2 }
    }

    #[test]
    fn drive_job_is_daily_encrypted_keep7() {
        let j = drive_job("Brain app vao USB", &usb('H', false, 1234), "DCB-SaoLuu", "03:00", 7);
        assert!(j.brain && j.app && j.vault && j.zip && j.encrypt && j.enabled);
        assert_eq!((j.dest.kind, j.dest.serial, j.dest.label.as_str(), j.dest.path.as_str()), (DestKind::Drive, 1234, "UnionSine", "DCB-SaoLuu"));
        assert_eq!((j.sched.kind, j.sched.at.as_str(), j.keep), (SchedKind::Daily, "03:00", 7));
        assert!(j.validate().is_ok());
    }

    #[test]
    fn drive_rules() {
        let app = Path::new(r"D:\TroLy");
        assert!(drive_ok_for_backup(&usb('H', false, 1), app).is_ok());
        assert!(drive_ok_for_backup(&usb('Z', true, 1), app).is_err(), "ổ mạng");
        assert!(drive_ok_for_backup(&usb('D', false, 1), app).is_err(), "cùng ổ với app");
        assert!(drive_ok_for_backup(&usb('C', false, 1), app).is_err(), "ổ Windows");
        assert!(drive_ok_for_backup(&usb('H', false, 0), app).is_err(), "không có mã ổ");
    }

    #[test]
    fn usb_missing_nags_once_after_3_days() {
        let day = 86_400;
        let (r, n) = usb_nag_step(None, 0, false);
        assert!(!n);
        let (r, n) = usb_nag_step(Some(r), 2 * day, false);
        assert!(!n, "chưa quá 3 ngày");
        let (r, n) = usb_nag_step(Some(r), 3 * day + 1, false);
        assert!(n, "quá 3 ngày: nhắc");
        let (r, n) = usb_nag_step(Some(r), 9 * day, false);
        assert!(!n, "chỉ nhắc 1 lần");
        let (r, n) = usb_nag_step(Some(r), 10 * day, true);
        assert!(!n && !r.nagged && r.since == 10 * day, "có bản mới: đếm lại");
        let (_, n) = usb_nag_step(Some(r), 13 * day + 1, false);
        assert!(n, "lại quá 3 ngày từ bản mới: nhắc lần nữa");
    }
}
