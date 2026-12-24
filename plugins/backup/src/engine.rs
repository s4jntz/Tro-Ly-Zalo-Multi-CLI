//! Bộ chạy sao lưu (t113 P2, chuyển nguyên từ src/backup.rs của lõi): liệt kê nguồn, nén zip / 7z AES-256,
//! kiểm lại, giữ N bản, đẩy lên Google Drive qua Antigravity. Cấu hình, lịch, mật khẩu vẫn ở lõi (agentbot::backup).

use std::{
    io::Write,
    path::{Path, PathBuf},
    time::Instant,
};

use anyhow::{bail, Context, Result};

use agentbot::backup::*;
use agentbot::{config::Config, paths};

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
/// T143: brain (muc rieng "brain"), SaoLuu (noi luu mac dinh canh brain), setup (bo cai sinh lai duoc), ban build
fn app_excludes() -> Vec<PathBuf> {
    let r = paths::root();
    // data\webview: ho so khung web (cookie dang nhap gan DPAPI, khong dung duoc o may khac; file bi khoa khi DCB chay)
    let mut v: Vec<PathBuf> = [r"code\target", "test-home", "backup", r"tools\office-venv", r"data\gdrive-up", r"data\webview", r"data\tmp", "SaoLuu", "setup"].iter().map(|x| r.join(x)).collect();
    // thu muc ma nguon dat trong thu muc app (co Cargo.toml): bo thu muc build target
    if let Ok(rd) = std::fs::read_dir(&r) {
        for e in rd.flatten() {
            if e.path().join("Cargo.toml").is_file() {
                v.push(e.path().join("target"));
            }
        }
    }
    v.extend(secret_dirs());
    if let Ok(c) = agentbot::config::Config::load() {
        v.push(c.brain_dir);
    }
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
        let v = agentbot::vault::vault_path(cfg);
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
            vault_note = Some(match agentbot::vault::refresh_shared() {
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
                let r = crate::drive::upload(&fin, &folder, job.keep, &|n: &str| is_job_zip(n, &s), progress);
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

#[cfg(test)]
mod tests {
    use super::*;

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
        // T143: brain nam trong thu muc app -> khong chep 2 lan; khong chep noi luu / bo cai / ban build
        let src = r.join("ma-nguon-thu");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("Cargo.toml"), b"[package]").unwrap();
        let ex = app_excludes();
        for f in [r"SaoLuu\x.7z", r"setup\DCB.exe", r"ma-nguon-thu\target\release\DCB.exe", r"data\webview\EBWebView\Default\Cookies"] {
            assert!(ex.iter().any(|e| under(&r.join(f), e)), "{f}");
        }
        assert!(!ex.iter().any(|e| under(&r.join(r"ma-nguon-thu\src\main.rs"), e)));
        let _ = std::fs::remove_dir_all(&src);
        if let Ok(c) = agentbot::config::Config::load() {
            assert!(ex.iter().any(|e| under(&c.brain_dir.join("PRIMARY.md"), e)));
        }
        assert!(!ex.iter().any(|e| under(&r.join(r"sentry\clip.mp4"), e)));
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
        let vp = agentbot::vault::vault_path(&cfg);
        assert!(vp.display().to_string().contains("scratchpad"), "ket phai nam trong thu muc thu: {}", vp.display());
        let out = std::env::var("AGENTBOT_BK_OUT").expect("AGENTBOT_BK_OUT");
        let _ = std::fs::remove_file(paths::secrets().join("archive-pass.dpapi"));
        let _ = std::fs::remove_file(&vp);
        assert!(agentbot::vault::refresh_shared().is_err(), "chua co mat khau thi khong tao ket");
        let (p1, p2) = ("Mật khẩu két chung 1", "Mật khẩu két chung 2");
        pass::set(None, p1, p1).unwrap();
        let k = agentbot::vault::refresh_shared().unwrap();
        println!("ket {} muc", k);
        assert!(agentbot::vault::import(p1, &vp, false).is_ok());
        pass::set(Some(p1), p2, p2).unwrap();
        agentbot::vault::refresh_shared().unwrap();
        assert!(agentbot::vault::import(p1, &vp, false).is_err(), "mat khau cu khong mo duoc ket moi");
        assert!(agentbot::vault::import(p2, &vp, false).is_ok());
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
        assert!(agentbot::vault::open(p2, &inner).is_ok(), "ket trong file nen mo bang cung mat khau");
        assert!(agentbot::vault::open(p1, &inner).is_err());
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
