//! Google Drive qua plugin gdrive cua Antigravity (dang nhap do Antigravity giu, giong Gmail).
//! gdrive.exe chay rieng khong co dang nhap; chi khi chay BEN TRONG agy moi co quyen. DCB goi agy che do
//! khong hoi (-p) voi quyen PHIEN (--settings, khong luu vao settings.json cua agy) chi cho dung cac lenh
//! nguyen van can dung, --sandbox bat, ket qua ghi ra file trong thu muc tam (mo hinh khong doc noi dung).
//! Chi day file .7z da ma hoa (backup.rs bat buoc). Primary t049, 14/12/2026.

use anyhow::{Context, Result};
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

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, Default)]
pub struct Uploaded {
    pub id: String,
    pub size: Option<u64>,
    /// so ban cua job dang co tren Drive sau khi day (va sau khi bo ban cu)
    pub on_drive: usize,
    pub trashed: Vec<String>,
}

/// Danh sach quyen dang "role:type" (vd owner:user, reader:anyone)
pub fn permissions(v: &serde_json::Value) -> Vec<String> {
    let mut out = vec![];
    fn walk(v: &serde_json::Value, out: &mut Vec<String>) {
        match v {
            serde_json::Value::Object(m) => {
                if let (Some(r), Some(t)) = (m.get("role").and_then(|x| x.as_str()), m.get("type").and_then(|x| x.as_str())) {
                    out.push(format!("{r}:{t}"));
                }
                m.values().for_each(|x| walk(x, out));
            }
            serde_json::Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
            _ => {}
        }
    }
    walk(v, &mut out);
    out
}

/// Chi rieng chu file: dung 1 quyen owner:user
pub fn owner_only(perms: &[String]) -> bool {
    perms.len() == 1 && perms[0] == "owner:user"
}

/// Day 1 file thuong (lenh anh, `agentbot gdrive upload`): file da chep vao staging(), khong bo ban nao tren Drive.
/// Kiem: co trong thu muc, dung dung luong, quyen chi rieng chu file (khong ai khac / khong link cong khai).
/// t113 P2: phần chạy Antigravity nằm trong plugin `backup`, chạy ngay trong tiến trình gọi như trước.
pub fn upload_plain(file: &Path, folder: &str, progress: &dyn Fn(String)) -> Result<(Uploaded, Vec<String>)> {
    let f = file.display().to_string();
    let out = crate::plugins::invoke_here_progress("backup-engine", &["gdrive-plain", &f, folder], "gdrive-plain", progress)?;
    let v: serde_json::Value = serde_json::from_str(&out).context("plugin backup trả kết quả lạ")?;
    let up: Uploaded = serde_json::from_value(v["up"].clone()).context("plugin backup trả kết quả lạ")?;
    let perms: Vec<String> = serde_json::from_value(v["perms"].clone()).unwrap_or_default();
    Ok((up, perms))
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
    fn permission_rules() {
        let v: serde_json::Value = serde_json::from_str(r#"{"permissions":[{"id":"1","role":"owner","type":"user","emailAddress":"x"}]}"#).unwrap();
        assert!(owner_only(&permissions(&v)));
        let v: serde_json::Value = serde_json::from_str(r#"[{"role":"owner","type":"user"},{"role":"reader","type":"anyone"}]"#).unwrap();
        assert!(!owner_only(&permissions(&v)));
        assert!(!owner_only(&[]));
    }
}
