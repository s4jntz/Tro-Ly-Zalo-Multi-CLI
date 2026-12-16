//! Kiem ban moi tren GitHub Releases.
//! Chi goi GET .../releases/latest, khong dang nhap, khong gui du lieu nguoi dung
//! (User-Agent chung, khong kem ten may / ten nguoi / cau hinh).
//! Khong tu tai, khong tu cai: chi bao tren HUD (va Zalo neu bat `update_notify_zalo`).

use crate::{config::Config, paths};
use serde::{Deserialize, Serialize};
use std::{path::Path, time::Duration};

pub const API_BASE: &str = "https://api.github.com";
/// Kiem lai sau moi khoang nay
pub const EVERY_SECS: i64 = 6 * 3600;
/// Khoi dong lai lien tuc thi khong goi lai trong khoang nay (giu xa gioi han 60 luot/gio cua GitHub)
pub const MIN_GAP_SECS: i64 = 15 * 60;
const USER_AGENT: &str = "TroLy-update-check";
const NOTES_MAX: usize = 4000;

pub fn current() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// "v0.0.2" / "0.0.2" / "0.1" / "1.2.3-beta" -> (maj, min, patch); khac -> None
pub fn parse_ver(s: &str) -> Option<(u64, u64, u64)> {
    let s = s.trim().trim_start_matches(['v', 'V']);
    let core = s.split(['-', '+']).next()?;
    let mut it = core.split('.');
    let a = it.next()?.parse().ok()?;
    let b = it.next().unwrap_or("0").parse().ok()?;
    let c = it.next().unwrap_or("0").parse().ok()?;
    if it.next().is_some() {
        return None;
    }
    Some((a, b, c))
}

/// `latest` moi hon `cur`? Khong doc duoc so phien ban -> false (khong bao nham)
pub fn is_newer(latest: &str, cur: &str) -> bool {
    matches!((parse_ver(latest), parse_ver(cur)), (Some(l), Some(c)) if l > c)
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Release {
    pub tag: String,
    pub name: String,
    /// trang Release tren github.com
    pub url: String,
    pub notes: String,
    pub published: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    /// repo cua ket qua dang luu (doi update_repo -> bo ket qua cu)
    pub repo: String,
    /// unix giay cua lan goi gan nhat (ke ca loi)
    pub checked_at: i64,
    pub latest: Option<Release>,
    /// loi lan gan nhat ("" = on)
    pub error: String,
    /// tag anh da bam "An" tren HUD
    pub dismissed: String,
    /// tag da nhan Zalo bao
    pub notified: String,
}

fn state_file() -> std::path::PathBuf {
    paths::state().join("update.json")
}
pub fn load() -> State {
    load_at(&state_file())
}
pub fn save(s: &State) {
    save_at(&state_file(), s)
}
fn load_at(f: &Path) -> State {
    std::fs::read(f).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}
fn save_at(f: &Path, s: &State) {
    if let Ok(b) = serde_json::to_vec_pretty(s) {
        let _ = paths::write_atomic(f, &b);
    }
}

/// "owner/name" hop le (chu, so, - _ .)
pub fn valid_repo(r: &str) -> bool {
    let mut it = r.split('/');
    let ok = |p: Option<&str>| p.is_some_and(|p| !p.is_empty() && p.len() <= 100 && p.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) && p != "." && p != "..");
    ok(it.next()) && ok(it.next()) && it.next().is_none()
}

fn cut(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(n).collect::<String>())
    }
}

/// Doc JSON cua GitHub thanh Release; trang phai nam tren github.com
pub fn parse_release(v: &serde_json::Value) -> Result<Release, String> {
    let tag = v["tag_name"].as_str().unwrap_or("").trim().to_string();
    if parse_ver(&tag).is_none() {
        return Err(format!("tag phát hành không đọc được: {tag:?}"));
    }
    let url = v["html_url"].as_str().unwrap_or("").to_string();
    if !url.starts_with("https://github.com/") {
        return Err("địa chỉ trang phát hành không hợp lệ".into());
    }
    Ok(Release {
        name: v["name"].as_str().filter(|s| !s.trim().is_empty()).unwrap_or(&tag).trim().to_string(),
        tag,
        url,
        notes: cut(v["body"].as_str().unwrap_or("").trim(), NOTES_MAX),
        published: v["published_at"].as_str().unwrap_or("").chars().take(10).collect(),
    })
}

/// Goi GitHub (api_base de test voi may chu gia)
pub async fn fetch(api_base: &str, repo: &str) -> Result<Release, String> {
    if !valid_repo(repo) {
        return Err(format!("update_repo không hợp lệ: {repo:?} (dạng chủ/tên-repo)"));
    }
    let c = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent(USER_AGENT)
        .build()
        .map_err(|e| e.to_string())?;
    let r = c
        .get(format!("{api_base}/repos/{repo}/releases/latest"))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| if e.is_timeout() { "hết thời gian chờ GitHub".to_string() } else { "không kết nối được GitHub".to_string() })?;
    match r.status().as_u16() {
        200 => {}
        404 => return Err("repo chưa có bản phát hành nào".into()),
        403 | 429 => return Err("GitHub đang giới hạn lượt gọi, sẽ thử lại sau".into()),
        s => return Err(format!("GitHub trả lỗi {s}")),
    }
    let v: serde_json::Value = r.json().await.map_err(|_| "GitHub trả dữ liệu không đọc được".to_string())?;
    parse_release(&v)
}

/// Kiem ngay, ghi ket qua vao state. Ok(Some) = co ban moi hon ban dang chay.
pub async fn check_now(cfg: &Config) -> Result<Option<Release>, String> {
    check_with(API_BASE, cfg, &state_file()).await
}
async fn check_with(api_base: &str, cfg: &Config, file: &Path) -> Result<Option<Release>, String> {
    let repo = cfg.update_repo.trim();
    let mut st = load_at(file);
    if st.repo != repo {
        st = State { repo: repo.to_string(), ..Default::default() };
    }
    st.checked_at = chrono::Local::now().timestamp();
    let r = fetch(api_base, repo).await;
    match &r {
        Ok(rel) => {
            st.latest = Some(rel.clone());
            st.error.clear();
        }
        Err(e) => st.error = e.clone(),
    }
    save_at(file, &st);
    r.map(|rel| is_newer(&rel.tag, current()).then_some(rel))
}

/// Ban moi da biet (tu lan kiem truoc), khong goi mang
pub fn known_newer(st: &State) -> Option<Release> {
    st.latest.clone().filter(|r| is_newer(&r.tag, current()))
}

/// Ban moi can hien tren HUD (anh chua bam An)
pub fn for_hud(cfg: &Config) -> Option<Release> {
    hud_pick(cfg, &load())
}
fn hud_pick(cfg: &Config, st: &State) -> Option<Release> {
    if !cfg.update_check {
        return None;
    }
    if st.repo != cfg.update_repo.trim() {
        return None;
    }
    known_newer(st).filter(|r| r.tag != st.dismissed)
}

pub fn dismiss(tag: &str) {
    dismiss_at(&state_file(), tag)
}
fn dismiss_at(f: &Path, tag: &str) {
    let mut st = load_at(f);
    st.dismissed = tag.to_string();
    save_at(f, &st);
}

/// Den luc kiem chua (khoi dong: >= MIN_GAP tu lan truoc; sau do moi EVERY)
pub fn due(st: &State, now: i64, startup: bool) -> bool {
    let gap = now - st.checked_at;
    st.checked_at <= 0 || gap < 0 || gap >= if startup { MIN_GAP_SECS } else { EVERY_SECS }
}

/// Tin Zalo 1 lan cho moi phien ban
pub fn zalo_text(r: &Release) -> String {
    format!(
        "Có bản mới {} (đang chạy v{}). Xem ghi chú: {}\nCập nhật: git pull rồi build lại theo README, mục \"Cập nhật\". Bot không tự tải hay tự cài.",
        r.tag,
        current(),
        r.url
    )
}

/// Vong nen trong daemon: kiem luc khoi dong roi moi 6 gio. Loi (mat mang, gioi han luot) -> im lang, lan sau thu lai.
pub async fn run(notify: fn(&str)) {
    let mut startup = true;
    loop {
        if let Ok(cfg) = Config::load() {
            if cfg.update_check && due(&load(), chrono::Local::now().timestamp(), startup) {
                if let Ok(Some(rel)) = check_now(&cfg).await {
                    let mut st = load();
                    if cfg.update_notify_zalo && st.notified != rel.tag {
                        notify(&zalo_text(&rel));
                        st.notified = rel.tag.clone();
                        save(&st);
                    }
                }
            }
        }
        startup = false;
        tokio::time::sleep(Duration::from_secs(30 * 60)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    #[test]
    fn versions() {
        assert_eq!(parse_ver("v0.0.2"), Some((0, 0, 2)));
        assert_eq!(parse_ver("1.2"), Some((1, 2, 0)));
        assert_eq!(parse_ver("v1.2.3-beta.1"), Some((1, 2, 3)));
        assert_eq!(parse_ver("ban-moi"), None);
        assert_eq!(parse_ver("1.2.3.4"), None);
        assert!(is_newer("v0.0.3", "0.0.2"));
        assert!(is_newer("v0.1.0", "0.0.9"));
        assert!(!is_newer("v0.0.2", "0.0.2"));
        assert!(!is_newer("v0.0.1", "0.0.2"));
        assert!(!is_newer("latest", "0.0.2"));
    }

    #[test]
    fn repo_names() {
        assert!(valid_repo("s4jntz/Tro-Ly-Zalo-Multi-CLI"));
        assert!(!valid_repo("s4jntz"));
        assert!(!valid_repo("a/b/c"));
        assert!(!valid_repo("../x"));
        assert!(!valid_repo("a/b?x=1"));
    }

    #[test]
    fn release_json() {
        let v = serde_json::json!({"tag_name": "v0.0.3", "name": "", "html_url": "https://github.com/a/b/releases/tag/v0.0.3", "body": "x", "published_at": "2026-12-20T01:02:03Z"});
        let r = parse_release(&v).unwrap();
        assert_eq!((r.tag.as_str(), r.name.as_str(), r.published.as_str()), ("v0.0.3", "v0.0.3", "2026-12-20"));
        let bad = serde_json::json!({"tag_name": "v0.0.3", "html_url": "https://evil.example/x"});
        assert!(parse_release(&bad).is_err());
    }

    #[test]
    fn due_rules() {
        let st = State { checked_at: 1000, ..Default::default() };
        assert!(!due(&st, 1000 + 60, true));
        assert!(due(&st, 1000 + MIN_GAP_SECS, true));
        assert!(!due(&st, 1000 + MIN_GAP_SECS, false));
        assert!(due(&st, 1000 + EVERY_SECS, false));
        assert!(due(&State::default(), 5, true));
    }

    /// May chu gia tra 1 phan hoi cho moi ket noi
    fn fake(status: &str, body: &str) -> String {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        let resp = format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        std::thread::spawn(move || {
            for s in l.incoming().take(1) {
                let mut s = s.unwrap();
                let mut buf = [0u8; 4096];
                let _ = s.read(&mut buf);
                let _ = s.write_all(resp.as_bytes());
            }
        });
        format!("http://{addr}")
    }

    fn rt() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap()
    }

    /// Luong day du qua may chu gia: co ban moi -> HUD bao; An -> het bao; loi sau do -> giu im lang
    #[test]
    fn check_flow() {
        let dir = std::env::temp_dir().join(format!("troly-upd-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("update.json");
        let rt = rt();
        let cfg = Config::default();
        let hud = |c: &Config| hud_pick(c, &load_at(&f));
        let ok = fake("200 OK", r#"{"tag_name":"v9.9.9","html_url":"https://github.com/a/b/releases/tag/v9.9.9","body":"","published_at":""}"#);
        assert_eq!(rt.block_on(check_with(&ok, &cfg, &f)).unwrap().unwrap().tag, "v9.9.9");
        assert_eq!(hud(&cfg).unwrap().tag, "v9.9.9");
        assert!(hud(&Config { update_check: false, ..cfg.clone() }).is_none());
        assert!(hud(&Config { update_repo: "khac/repo".into(), ..cfg.clone() }).is_none());
        dismiss_at(&f, "v9.9.9");
        assert!(hud(&cfg).is_none());
        let limited = fake("429 Too Many Requests", "{}");
        assert!(rt.block_on(check_with(&limited, &cfg, &f)).is_err());
        let st = load_at(&f);
        assert_eq!(st.latest.map(|r| r.tag).as_deref(), Some("v9.9.9"));
        assert!(st.error.contains("giới hạn") && hud(&cfg).is_none());
        let same = fake("200 OK", &format!(r#"{{"tag_name":"v{}","html_url":"https://github.com/a/b/releases/tag/x"}}"#, current()));
        assert!(rt.block_on(check_with(&same, &cfg, &f)).unwrap().is_none());
        // doi repo: bo ket qua cu cua repo truoc
        let other = Config { update_repo: "khac/repo".into(), ..cfg.clone() };
        let down = fake("500 Internal Server Error", "x");
        assert!(rt.block_on(check_with(&down, &other, &f)).is_err());
        assert!(load_at(&f).latest.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn fetch_cases() {
        let rt = rt();
        let ok = fake("200 OK", r#"{"tag_name":"v9.9.9","name":"v9.9.9","html_url":"https://github.com/a/b/releases/tag/v9.9.9","body":"ghi chu","published_at":"2026-12-20T00:00:00Z"}"#);
        assert_eq!(rt.block_on(fetch(&ok, "a/b")).unwrap().tag, "v9.9.9");
        let limited = fake("403 Forbidden", r#"{"message":"API rate limit exceeded"}"#);
        assert!(rt.block_on(fetch(&limited, "a/b")).unwrap_err().contains("giới hạn"));
        let limited = fake("429 Too Many Requests", "{}");
        assert!(rt.block_on(fetch(&limited, "a/b")).unwrap_err().contains("giới hạn"));
        let none = fake("404 Not Found", "{}");
        assert!(rt.block_on(fetch(&none, "a/b")).unwrap_err().contains("chưa có"));
        let broken = fake("500 Internal Server Error", "x");
        assert!(rt.block_on(fetch(&broken, "a/b")).unwrap_err().contains("500"));
        let junk = fake("200 OK", "khong phai json");
        assert!(rt.block_on(fetch(&junk, "a/b")).is_err());
        // khong co mang: cong dong, ket noi bi tu choi
        let closed = { let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap(); let a = l.local_addr().unwrap(); drop(l); format!("http://{a}") };
        assert!(rt.block_on(fetch(&closed, "a/b")).unwrap_err().contains("không kết nối"));
        assert!(rt.block_on(fetch(&ok, "khong-hop-le")).is_err());
    }
}
