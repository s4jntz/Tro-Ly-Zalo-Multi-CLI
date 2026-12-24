//! Knowledge Base (brain/knowledge) — anh yeu cau 14/12/2026 (,
//! duyet = phuong an 2).
//! t113 P1 (20/12/2026): kho KB nằm trong plugin kb (DLL, lệnh `kb-store`). File này chỉ còn kiểu dữ liệu,
//! phần nạp tri thức trên HUD và các hàm gọi plugin (cùng tên, cùng chữ ký như trước).
//! - KB chinh: knowledge/*.md ; muc rieng tu: knowledge/rieng/*.md ; cho duyet: knowledge/_cho-duyet/*.md
//! - Sua: ban cu vao _history/ ; xoa / bo: chuyen vao _history/ (khong xoa vinh vien) ; moi thay doi ghi _log.md
use crate::config::Config;
use anyhow::{anyhow, Context, Result};
use std::path::PathBuf;

pub const PENDING: &str = "_cho-duyet";
pub const HISTORY: &str = "_history";
pub const PRIVATE: &str = "rieng";

pub fn dir(cfg: &Config) -> PathBuf {
    crate::brain::dir(cfg).join("knowledge")
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Entry {
    /// duong dan tuong doi trong knowledge, dau '/', vd "apple.md", "rieng/gia-net.md", "_cho-duyet/x.md"
    pub rel: String,
    pub desc: String,
    pub source: String,
    pub checked: String,
    pub trust: String,
    pub review: String,
    pub private: bool,
    pub pending: bool,
    /// da toi / qua ngay "xem lai"
    pub due: bool,
}

impl Entry {
    pub fn name(&self) -> &str {
        self.rel.rsplit('/').next().unwrap_or(&self.rel).trim_end_matches(".md")
    }
}

fn store(args: &[&str]) -> Result<String> {
    let mut v = vec!["kb-store"];
    v.extend_from_slice(args);
    crate::plugins::invoke(v[0], &v[1..]).map_err(|e| anyhow!("Knowledge Base (plugin kb): {e:#}"))
}

/// Tat ca muc: KB chinh + rieng + cho duyet (sap xep theo ten). Plugin lỗi → rỗng (ghi log)
pub fn list(_cfg: &Config) -> Vec<Entry> {
    match store(&["list"]).and_then(|s| serde_json::from_str(&s).context("plugin kb trả JSON sai")) {
        Ok(v) => v,
        Err(e) => {
            crate::paths::log_line("agentbot.log", &format!("{e:#}"));
            vec![]
        }
    }
}

pub fn read(_cfg: &Config, rel: &str) -> Result<String> {
    store(&["read", rel])
}

/// Luu (tao moi hoac sua). Sua: ban cu vao _history. Ghi _log.md.
pub fn save(_cfg: &Config, rel: &str, text: &str, who: &str, why: &str) -> Result<()> {
    store(&["save", rel, who, why, text]).map(|_| ())
}

/// Xoa = chuyen vao _history (khong xoa vinh vien)
pub fn delete(_cfg: &Config, rel: &str, who: &str, why: &str) -> Result<()> {
    store(&["delete", rel, who, why]).map(|_| ())
}

/// Duyet: _cho-duyet/x.md -> x.md (neu da co x.md thi ban cu vao _history)
pub fn approve(_cfg: &Config, rel: &str, who: &str) -> Result<String> {
    store(&["approve", rel, who])
}

/// Bo: _cho-duyet/x.md -> _history (giu lai de tra cuu)
pub fn reject(_cfg: &Config, rel: &str, who: &str, why: &str) -> Result<()> {
    store(&["reject", rel, who, why]).map(|_| ())
}

/// Muc luc cho dau phien Primary (ngan gon). Plugin lỗi → rỗng (ghi log)
pub fn index(_cfg: &Config) -> String {
    store(&["index"]).unwrap_or_else(|e| {
        crate::paths::log_line("agentbot.log", &format!("{e:#}"));
        String::new()
    })
}

/// Kiem lai dinh ky (moi tuan 1 lan): co muc den han "xem lai" thi them 1 viec cho Primary. Tra ve id viec.
pub fn weekly_review(_cfg: &Config) -> Option<String> {
    store(&["weekly"]).ok().filter(|s| !s.trim().is_empty())
}

/// Tien trinh 1 lan nap tri thuc (doc _log.md + tra loi "KB LỖI")
pub fn intake_state(_cfg: &Config, id: &str, replies: &[String]) -> IntakeState {
    let r = serde_json::to_string(replies).unwrap_or_else(|_| "[]".into());
    store(&["state", id, &r]).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(IntakeState::Fetching)
}

/// Noi dung _log.md (de tinh tien trinh)
pub fn log_text(_cfg: &Config) -> String {
    store(&["log"]).unwrap_or_default()
}

/// Tra loi cua bot cho cac tin nap (outbox + outbox/sent HUD-*), theo id tin
pub fn replies_for(ids: &[String]) -> std::collections::HashMap<String, Vec<String>> {
    if ids.is_empty() {
        return Default::default();
    }
    let j = serde_json::to_string(ids).unwrap_or_else(|_| "[]".into());
    store(&["replies", &j]).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

// ---------------------------------------------------------------------------------------------
// NAP TRI THUC (anh yeu cau 14/12/2026): anh dan link web / GitHub / YouTube
// hoac go doan van tren HUD -> 1 tin kenh "hud" cho Primary. Primary lay ve, tom tat, `kb add` kem
// --because <id tin> (doan van anh day = --direct). Tien trinh doc tu _log.md + tra loi "KB LỖI: ...".

/// Loai nguon nap
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Auto,
    Web,
    Github,
    Youtube,
    Teach,
}

impl Kind {
    pub const ALL: [Kind; 5] = [Kind::Auto, Kind::Web, Kind::Github, Kind::Youtube, Kind::Teach];
    pub fn label(self) -> &'static str {
        match self {
            Kind::Auto => "Tự nhận",
            Kind::Web => "Trang web",
            Kind::Github => "GitHub",
            Kind::Youtube => "YouTube",
            Kind::Teach => "Anh dạy (đoạn văn)",
        }
    }
    /// ten trong tin gui Primary
    pub fn tag(self) -> &'static str {
        match self {
            Kind::Auto | Kind::Web => "web",
            Kind::Github => "github",
            Kind::Youtube => "youtube",
            Kind::Teach => "anh-day",
        }
    }
    pub fn from_tag(t: &str) -> Kind {
        match t {
            "github" => Kind::Github,
            "youtube" => Kind::Youtube,
            "anh-day" => Kind::Teach,
            _ => Kind::Web,
        }
    }
}

/// Tu nhan loai tu noi dung anh dan
pub fn detect(s: &str) -> Kind {
    let t = s.trim();
    let first = t.split_whitespace().next().unwrap_or("").to_lowercase();
    let is_url = first.starts_with("http://") || first.starts_with("https://") || first.starts_with("www.");
    if !is_url || t.lines().count() > 1 && t.split_whitespace().count() > 3 {
        return Kind::Teach;
    }
    let host = first.trim_start_matches("https://").trim_start_matches("http://").trim_start_matches("www.").split(['/', '?', '#']).next().unwrap_or("").to_string();
    if host == "github.com" || host.ends_with(".github.com") || host == "raw.githubusercontent.com" {
        Kind::Github
    } else if host == "youtube.com" || host.ends_with(".youtube.com") || host == "youtu.be" {
        Kind::Youtube
    } else {
        Kind::Web
    }
}

/// Noi dung tin kenh "hud" gui Primary. Dong 1 co dinh de Primary nhan ra:
/// `KB nạp · loại: <web|github|youtube|anh-day> · riêng tư: <có|không>` ; tu dong 2 = link hoac doan van.
pub fn intake_text(kind: Kind, private: bool, content: &str) -> String {
    format!("KB nạp · loại: {} · riêng tư: {}\n{}", kind.tag(), if private { "có" } else { "không" }, content.trim())
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Intake {
    pub id: String,
    pub kind: String,
    pub private: bool,
    pub src: String,
    pub ts: i64,
}

fn intake_file() -> PathBuf {
    crate::paths::state().join("kb-intake.jsonl")
}

/// Ghi lai 1 lan nap (giu 50 lan gan nhat)
pub fn intake_record(id: &str, kind: Kind, private: bool, content: &str) -> Result<()> {
    let mut v = intakes(50);
    v.reverse();
    let src: String = content.trim().chars().take(300).collect();
    v.push(Intake { id: id.to_string(), kind: kind.tag().to_string(), private, src, ts: chrono::Local::now().timestamp() });
    let start = v.len().saturating_sub(50);
    let body: String = v[start..].iter().filter_map(|i| serde_json::to_string(i).ok()).map(|l| l + "\n").collect();
    std::fs::write(intake_file(), body).context("ghi kb-intake.jsonl")
}

/// Cac lan nap, moi nhat truoc
pub fn intakes(n: usize) -> Vec<Intake> {
    let Ok(t) = std::fs::read_to_string(intake_file()) else { return vec![] };
    let mut v: Vec<Intake> = t.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    v.reverse();
    v.truncate(n);
    v
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum IntakeState {
    /// Primary chua ghi gi
    Fetching,
    /// da vao _cho-duyet, cho anh duyet
    Pending(String),
    /// da vao KB chinh (anh day truc tiep hoac anh da duyet)
    InKb(String),
    /// anh bo
    Rejected(String),
    /// Primary tra loi "KB LỖI: <ly do>"
    Failed(String),
}

#[cfg(test)]
mod intake_tests {
    use super::*;

    #[test]
    fn detect_kinds() {
        assert_eq!(detect("https://github.com/RFS-ADRENO/zca-js"), Kind::Github);
        assert_eq!(detect("https://raw.githubusercontent.com/a/b/main/README.md"), Kind::Github);
        assert_eq!(detect("https://youtu.be/abc"), Kind::Youtube);
        assert_eq!(detect("https://www.youtube.com/watch?v=x"), Kind::Youtube);
        assert_eq!(detect("https://vnexpress.net/abc"), Kind::Web);
        assert_eq!(detect("www.apple.com/vn"), Kind::Web);
        assert_eq!(detect("Mật khẩu wifi nhà là trên tủ lạnh"), Kind::Teach);
        assert_eq!(detect("https://github.com/x/y\nghi nhớ cái này giúp anh nhé thật kỹ"), Kind::Teach);
        assert!(intake_text(Kind::Github, true, " https://github.com/x/y ").starts_with("KB nạp · loại: github · riêng tư: có\nhttps://github.com/x/y"));
    }
}
