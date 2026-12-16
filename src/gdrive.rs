//! Google Drive qua plugin gdrive cua Antigravity (dang nhap do Antigravity giu, giong Gmail).
//! gdrive.exe chay rieng khong co dang nhap; chi khi chay BEN TRONG agy moi co quyen. DCB goi agy che do
//! khong hoi (-p) voi quyen PHIEN (--settings, khong luu vao settings.json cua agy) chi cho dung cac lenh
//! nguyen van can dung, --sandbox bat, ket qua ghi ra file trong thu muc tam (mo hinh khong doc noi dung).
//! Chi day file .7z da ma hoa (backup.rs bat buoc). Primary t049, 14/12/2026.

use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};

use crate::paths;

pub fn exe() -> PathBuf {
    PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default()).join(".gemini").join("antigravity-cli").join("plugin_bin").join("gdrive").join("gdrive.exe")
}

/// Thu muc tam: file .7z dat o day truoc khi day (agy --sandbox chi cho doc trong thu muc lam viec)
pub fn staging() -> PathBuf {
    paths::data().join("gdrive-up")
}

/// Ten thu muc / file chi gom chu, so, - _ . (de dua nguyen van vao lenh, khong can nhay)
pub fn safe_name(s: &str) -> bool {
    !s.is_empty() && s.len() <= 80 && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) && !s.starts_with('-') && !s.starts_with('.')
}

/// Chay agy voi dung cac lenh `cmds` (moi lenh ghi ket qua ra file trong `dir`). Tra ve log cua agy (khong co noi dung file).
fn agy_run(dir: &Path, cmds: &[String], timeout: &str) -> Result<String> {
    let agy = crate::agents::agy_path().ok_or_else(|| anyhow::anyhow!("chưa có Antigravity (agy) trên máy"))?;
    anyhow::ensure!(exe().is_file(), "Antigravity chưa có plugin gdrive");
    let allow: Vec<String> = cmds.iter().map(|c| format!("command({c})")).collect();
    let settings = serde_json::json!({ "permissions": { "allow": allow } });
    let sf = dir.join("agy-session-settings.json");
    std::fs::write(&sf, settings.to_string())?;
    let list = cmds.iter().enumerate().map(|(i, c)| format!("Command {}: {c}", i + 1)).collect::<Vec<_>>().join("   ");
    let prompt = format!(
        "Run these {} shell commands in order, each exactly verbatim, and nothing else. {list}   Do not open, read, list or upload any other file. Do not read the output files. Reply with only the word DONE.",
        cmds.len()
    );
    use crate::os::CommandExt;
    let out = std::process::Command::new(agy)
        .current_dir(dir)
        .args(["-p", &prompt, "--settings"])
        .arg(&sf)
        .args(["--sandbox", "--effort", "low", "--print-timeout", timeout, "--output-format", "stream-json"])
        .creation_flags(0x0800_0000)
        .stdin(std::process::Stdio::null())
        .output()
        .context("không chạy được agy")?;
    let _ = std::fs::remove_file(&sf);
    Ok(String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr))
}

/// Doc file JSON (PowerShell co the ghi UTF-16)
fn read_json(p: &Path) -> Option<serde_json::Value> {
    let b = match std::fs::read(p) {
        Ok(b) => b,
        Err(_) => {
            crate::paths::log_line("backup.log", &format!("gdrive: agy không tạo file {}", p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()));
            return None;
        }
    };
    let t = if b.len() >= 2 && b[0] == 0xFF && b[1] == 0xFE {
        let u: Vec<u16> = b[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        String::from_utf16_lossy(&u)
    } else {
        String::from_utf8_lossy(b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&b)).to_string()
    };
    let t = t.trim();
    // co the co dong chu truoc / sau JSON: lay gia tri JSON dau tien
    let i = t.find(['{', '[']).unwrap_or(0);
    let r = serde_json::Deserializer::from_str(&t[i..]).into_iter::<serde_json::Value>().next();
    match r {
        Some(Ok(v)) => Some(v),
        other => {
            // chan doan: chi kich thuoc + loi doc, khong ghi noi dung
            let e = match other {
                Some(Err(e)) => e.to_string(),
                _ => "trống".into(),
            };
            // file ngan khong phai JSON = thong bao loi cua gdrive (khong phai noi dung file) -> ghi de biet loi gi
            let msg = if b.len() < 1024 { format!(": {}", t.replace(['\r', '\n'], " ").chars().take(400).collect::<String>()) } else { String::new() };
            crate::paths::log_line("backup.log", &format!("gdrive: {} {} byte, không đọc được JSON ({e}){msg}", p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), b.len()));
            None
        }
    }
}

fn read_text(p: &Path) -> String {
    let b = std::fs::read(p).unwrap_or_default();
    if b.len() >= 2 && b[0] == 0xFF && b[1] == 0xFE {
        let u: Vec<u16> = b[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        String::from_utf16_lossy(&u)
    } else {
        String::from_utf8_lossy(&b).to_string()
    }
}

/// Ket qua day dang chu: "Uploaded: <ten> (ID: <id>)"
pub fn uploaded_text(t: &str, name: &str) -> Option<Item> {
    let line = t.lines().find(|l| l.contains("Uploaded") && l.contains(name))?;
    let id = line.split("ID:").nth(1)?.trim().trim_end_matches(')').trim().to_string();
    safe_name(&id).then(|| Item { id, name: name.into(), size: None, folder: false })
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub id: String,
    pub name: String,
    pub size: Option<u64>,
    pub folder: bool,
}

/// Gom moi object co "id" + "name" trong JSON (khong phu thuoc dang ket qua cu the cua gdrive)
pub fn items(v: &serde_json::Value) -> Vec<Item> {
    let mut out = vec![];
    fn walk(v: &serde_json::Value, out: &mut Vec<Item>) {
        match v {
            serde_json::Value::Object(m) => {
                if let (Some(id), Some(name)) = (m.get("id").and_then(|x| x.as_str()), m.get("name").and_then(|x| x.as_str())) {
                    let size = m.get("size").and_then(|s| s.as_u64().or_else(|| s.as_str().and_then(|x| x.parse().ok())));
                    let mt = m.get("mimeType").or_else(|| m.get("mime_type")).and_then(|x| x.as_str()).unwrap_or("");
                    out.push(Item { id: id.into(), name: name.into(), size, folder: mt.ends_with(".folder") });
                }
                for x in m.values() {
                    walk(x, out);
                }
            }
            serde_json::Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
            _ => {}
        }
    }
    walk(v, &mut out);
    out
}

fn auth_problem(log: &str) -> Option<String> {
    let l = log.to_lowercase();
    if l.contains("needs authentication") || l.contains("no credentials found") || l.contains("not logged in") || l.contains("sign in") || l.contains("invalid_grant") {
        return Some("Antigravity chưa đăng nhập Google Drive (hoặc hết hạn) — cần anh đăng nhập trong Antigravity".into());
    }
    if (l.contains("insufficient") && l.contains("scope")) || l.contains("permission denied") || l.contains("insufficientpermissions") {
        return Some("Google Drive từ chối quyền (thiếu quyền ghi?) — cần anh cấp quyền trong Antigravity".into());
    }
    if l.contains("quota") || l.contains("rate limit") {
        return Some("hết lượt dùng Antigravity / Drive, thử lại sau".into());
    }
    None
}

fn folder_cache() -> PathBuf {
    paths::state().join("gdrive-folder.json")
}

/// ID thu muc `name` o goc My Drive (dung lai lan truoc; chua co thi tim, khong thay thi tao)
fn folder_id(dir: &Path, name: &str, progress: &dyn Fn(String)) -> Result<String> {
    if let Some(v) = std::fs::read_to_string(folder_cache()).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()) {
        if v["name"].as_str() == Some(name) {
            if let Some(id) = v["id"].as_str().filter(|s| !s.is_empty()) {
                return Ok(id.to_string());
            }
        }
    }
    let ex = exe().display().to_string();
    progress(format!("đang tìm thư mục {name} trên Drive (qua Antigravity)…"));
    let f = dir.join("gd-folder.json");
    let _ = std::fs::remove_file(&f);
    let log = agy_run(dir, &[format!("{ex} readonly search --name-exact {name} --type folder --json > gd-folder.json")], "180s")?;
    let found = read_json(&f).map(|v| items(&v)).unwrap_or_default();
    let _ = std::fs::remove_file(&f);
    let id = match found.iter().find(|i| i.name == name) {
        Some(i) => i.id.clone(),
        None => {
            if let Some(p) = auth_problem(&log) {
                bail!("{p}");
            }
            progress(format!("đang tạo thư mục {name} trên Drive…"));
            let f = dir.join("gd-mkdir.json");
            let _ = std::fs::remove_file(&f);
            let log = agy_run(dir, &[format!("{ex} mutate mkdir {name} --json > gd-mkdir.json")], "180s")?;
            let made = read_json(&f).map(|v| items(&v)).unwrap_or_default();
            let _ = std::fs::remove_file(&f);
            match made.into_iter().next() {
                Some(i) => i.id,
                None => bail!("{}", auth_problem(&log).unwrap_or_else(|| format!("không tạo được thư mục {name} trên Drive"))),
            }
        }
    };
    let _ = std::fs::write(folder_cache(), serde_json::json!({ "name": name, "id": id }).to_string());
    Ok(id)
}

pub struct Uploaded {
    pub id: String,
    pub size: Option<u64>,
    /// so ban cua job dang co tren Drive sau khi day (va sau khi bo ban cu)
    pub on_drive: usize,
    pub trashed: Vec<String>,
}

/// Day `file` (nam trong staging()) len thu muc `folder` tren Drive, kiem lai bang cach liet ke thu muc,
/// roi chuyen ban cu cua job (`is_mine`) vao thung rac Drive (khoi phuc duoc 30 ngay) khi qua `keep` ban.
pub fn upload(file: &Path, folder: &str, keep: u32, is_mine: &dyn Fn(&str) -> bool, progress: &dyn Fn(String)) -> Result<Uploaded> {
    let dir = staging();
    anyhow::ensure!(file.parent() == Some(dir.as_path()), "file phải nằm trong {}", dir.display());
    let name = file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    anyhow::ensure!(safe_name(&name) && name.ends_with(".7z"), "chỉ đẩy file .7z đã mã hoá, tên an toàn: {name}");
    anyhow::ensure!(safe_name(folder), "tên thư mục Drive chỉ gồm chữ, số, - _ .: {folder}");
    let local = std::fs::metadata(file)?.len();
    let ex = exe().display().to_string();
    let mut fid = folder_id(&dir, folder, progress)?;
    let (fu, fl) = (dir.join("gd-up.json"), dir.join("gd-ls.json"));
    let mut tries = 0;
    let (up, list) = loop {
        tries += 1;
        let _ = std::fs::remove_file(&fu);
        let _ = std::fs::remove_file(&fl);
        progress(format!("đang đẩy {name} ({}) lên Drive qua Antigravity…", crate::backup::human_bytes(local)));
        let log = agy_run(
            &dir,
            &[format!("{ex} mutate upload {name} --parent {fid} --json > gd-up.json"), format!("{ex} readonly ls {fid} --max 200 --json > gd-ls.json")],
            "1800s",
        )?;
        let mut up = read_json(&fu).map(|v| items(&v)).unwrap_or_default();
        if up.is_empty() {
            if let Some(i) = uploaded_text(&read_text(&fu), &name) {
                up.push(i);
            }
        }
        let mut list = read_json(&fl).map(|v| items(&v)).unwrap_or_default();
        // da day xong nhung lenh liet ke chua ra ket qua -> liet ke lai rieng 1 lan
        if !up.is_empty() && !list.iter().any(|i| i.name == name) {
            let _ = std::fs::remove_file(&fl);
            let _ = agy_run(&dir, &[format!("{ex} readonly ls {fid} --max 200 --json > gd-ls.json")], "180s");
            list = read_json(&fl).map(|v| items(&v)).unwrap_or_default();
        }
        let _ = std::fs::remove_file(&fu);
        let _ = std::fs::remove_file(&fl);
        if up.iter().any(|i| i.name == name) || list.iter().any(|i| i.name == name) {
            break (up, list);
        }
        if !up.is_empty() {
            bail!("đã đẩy {name} lên Drive nhưng liệt kê lại thư mục {folder} không thấy — kiểm tay trên Drive");
        }
        if let Some(p) = auth_problem(&log) {
            bail!("{p}");
        }
        // thu muc nho san co the da bi xoa tren Drive: tim lai 1 lan
        if tries == 1 {
            let _ = std::fs::remove_file(folder_cache());
            fid = folder_id(&dir, folder, progress)?;
            continue;
        }
        crate::paths::log_line("backup.log", &format!("gdrive: đẩy {name} không thấy kết quả; agy: {}", log.chars().rev().take(400).collect::<String>().chars().rev().collect::<String>().replace('\n', " ")));
        bail!("Antigravity không đẩy được {name} lên Drive (xem logs\\backup.log)");
    };
    // kiem that: file phai co trong danh sach thu muc, dung dung luong
    let Some(got) = list.iter().find(|i| i.name == name).cloned() else {
        bail!("đã gọi đẩy nhưng liệt kê lại thư mục {folder} trên Drive không thấy {name}");
    };
    if let Some(s) = got.size {
        anyhow::ensure!(s == local, "{name} trên Drive {s} byte, trên máy {local} byte — không khớp");
    }
    let id = up.iter().find(|i| i.name == name).map(|i| i.id.clone()).unwrap_or(got.id.clone());
    // giu `keep` ban moi nhat (ten co ngay gio -> sap theo ten)
    let mut mine: Vec<Item> = list.iter().filter(|i| is_mine(&i.name)).cloned().collect();
    mine.sort_by(|a, b| b.name.cmp(&a.name));
    let mut trashed = vec![];
    if keep > 0 && mine.len() > keep as usize {
        let old: Vec<Item> = mine.split_off(keep as usize);
        let cmds: Vec<String> = old.iter().filter(|i| safe_name(&i.id)).enumerate().map(|(k, i)| format!("{ex} mutate trash {} --json > gd-trash-{k}.json", i.id)).collect();
        if !cmds.is_empty() {
            progress(format!("đang chuyển {} bản cũ vào thùng rác Drive…", cmds.len()));
            let _ = agy_run(&dir, &cmds, "300s");
            for (k, i) in old.iter().enumerate() {
                let f = dir.join(format!("gd-trash-{k}.json"));
                if f.exists() {
                    trashed.push(i.name.clone());
                }
                let _ = std::fs::remove_file(f);
            }
        }
    }
    Ok(Uploaded { id, size: got.size.or(Some(local)), on_drive: mine.len(), trashed })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_safe() {
        assert!(safe_name("DCB-SaoLuu"));
        assert!(safe_name("brain-app-20261214-200000.7z"));
        assert!(!safe_name("a b"));
        assert!(!safe_name("x;rm"));
        assert!(!safe_name("--parent"));
        assert!(!safe_name("..\\x"));
    }

    #[test]
    fn upload_plain_text() {
        let i = uploaded_text("Uploaded: a-20261214-202057.7z (ID: 1PZx_k-9)\r\n", "a-20261214-202057.7z").unwrap();
        assert_eq!(i.id, "1PZx_k-9");
        assert!(uploaded_text("Error: nope", "a.7z").is_none());
    }

    #[test]
    fn items_any_shape() {
        let v: serde_json::Value = serde_json::from_str(r#"{"files":[{"id":"A1","name":"x.7z","size":"12","mimeType":"application/x-7z"},{"id":"F","name":"DCB-SaoLuu","mimeType":"application/vnd.google-apps.folder"}]}"#).unwrap();
        let it = items(&v);
        assert_eq!(it.len(), 2);
        assert_eq!(it[0].size, Some(12));
        assert!(it[1].folder);
        let v: serde_json::Value = serde_json::from_str(r#"[{"id":"B","name":"y.7z","size":5}]"#).unwrap();
        assert_eq!(items(&v)[0].size, Some(5));
    }
}
