//! Vi tri file cua AgentBot.
//! Khong dung %LOCALAPPDATA%: khi chay tu app dang MSIX (vd Claude Desktop) thu muc do bi ao hoa,
//! chuong trinh khac khong thay. Thu tu: bien AGENTBOT_HOME (vd D:\TroLy) > thu muc chua file dang chay
//! neu trong do co data\config.toml (cai o o khac van chay dung) > %USERPROFILE%\AgentBot.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub fn root() -> PathBuf {
    if let Some(p) = std::env::var_os("AGENTBOT_HOME").filter(|p| !p.is_empty()) {
        return PathBuf::from(p);
    }
    static FALLBACK: OnceLock<PathBuf> = OnceLock::new();
    FALLBACK
        .get_or_init(|| {
            let exe_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf));
            let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from);
            pick_root(exe_dir.as_deref(), home)
        })
        .clone()
}

/// Thu muc chua exe la thu muc app neu co data\config.toml; khong thi <home>\AgentBot
fn pick_root(exe_dir: Option<&Path>, home: Option<PathBuf>) -> PathBuf {
    if let Some(d) = exe_dir.filter(|d| d.join("data").join("config.toml").is_file()) {
        return d.to_path_buf();
    }
    home.unwrap_or_else(|| PathBuf::from(".")).join("AgentBot")
}

#[cfg(test)]
mod root_tests {
    #[test]
    fn exe_dir_with_config_wins() {
        let t = std::env::temp_dir().join(format!("root-{}", rand::random::<u32>()));
        let home = std::env::temp_dir().join("home-x");
        assert_eq!(super::pick_root(Some(&t), Some(home.clone())), home.join("AgentBot"), "chưa có config → về home");
        std::fs::create_dir_all(t.join("data")).unwrap();
        std::fs::write(t.join("data").join("config.toml"), "").unwrap();
        assert_eq!(super::pick_root(Some(&t), Some(home)), t);
        let _ = std::fs::remove_dir_all(&t);
    }
}

/// Duong dan lenh agentbot (cung thu muc voi file dang chay; khong co thi trong thu muc app)
pub fn cli_exe() -> PathBuf {
    let name = format!("agentbot{}", std::env::consts::EXE_SUFFIX);
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join(&name)))
        .filter(|p| p.exists())
        .unwrap_or_else(|| root().join(name))
}
pub fn data() -> PathBuf {
    root().join("data")
}
pub fn inbox() -> PathBuf {
    data().join("inbox")
}
pub fn inbox_processed() -> PathBuf {
    inbox().join("processed")
}
pub fn inbox_fallback() -> PathBuf {
    inbox().join("fallback")
}
pub fn outbox() -> PathBuf {
    data().join("outbox")
}
pub fn outbox_sent() -> PathBuf {
    outbox().join("sent")
}
pub fn state() -> PathBuf {
    data().join("state")
}
pub fn secrets() -> PathBuf {
    data().join("secrets")
}
pub fn zalo() -> PathBuf {
    data().join("zalo")
}
pub fn groups() -> PathBuf {
    data().join("groups")
}
pub fn logs() -> PathBuf {
    data().join("logs")
}
pub fn agents() -> PathBuf {
    root().join("agents")
}
pub fn config_file() -> PathBuf {
    data().join("config.toml")
}

pub fn ensure_all() -> std::io::Result<()> {
    for d in [inbox(), inbox_processed(), inbox_fallback(), outbox(), outbox_sent(), state(), secrets(), zalo(), groups(), logs(), agents()] {
        std::fs::create_dir_all(d)?;
    }
    Ok(())
}

/// Moi panic (luong nao cung vay) ghi 1 dong vao agentbot.log, roi xu ly nhu mac dinh
pub fn log_panics() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let th = std::thread::current();
        log_line("agentbot.log", &format!("PANIC (luồng {}): {info}", th.name().unwrap_or("?")));
        prev(info);
    }));
}

/// Ghi file nguyen tu: ghi file tam roi doi ten (nguoi doc khong bao gio thay file do dang).
pub fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p)?;
    }
    // ten tam rieng cho tung lan ghi: 2 luong cung ghi 1 file khong dung chung file tam
    let tmp = path.with_extension(format!("tmp{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

/// Ghi them 1 dong vao log (UTF-8).
pub fn log_line(file: &str, line: &str) {
    use std::io::Write;
    // cargo test khong tro toi nha thu (AGENTBOT_HOME): khong ghi vao nhat ky that cua anh
    if cfg!(test) && std::env::var_os("AGENTBOT_HOME").is_none() {
        return;
    }
    let _ = std::fs::create_dir_all(logs());
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(logs().join(file)) {
        // T142 A10b: 1 su kien = 1 dong (chu nguoi khac co xuong dong khong gia duoc dong log moi)
        let line = line.replace("\r\n", " ⏎ ").replace(['\r', '\n', '\u{2028}', '\u{2029}'], " ⏎ ");
        let _ = writeln!(f, "{} {}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"), line);
    }
}

#[cfg(test)]
mod t142_log_tests {
    #[test]
    fn log_line_is_one_line() {
        if std::env::var_os("AGENTBOT_HOME").is_none() {
            return;
        }
        let f = "t142-log-test.log";
        let _ = std::fs::remove_file(super::logs().join(f));
        super::log_line(f, "a\r\n2026-01-01 00:00:00 GIẢ DÒNG\nb\u{2028}c");
        let t = std::fs::read_to_string(super::logs().join(f)).unwrap();
        assert_eq!(t.lines().count(), 1, "{t}");
        assert!(t.contains("GIẢ DÒNG"));
    }
}
