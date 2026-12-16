//! Vi tri file cua AgentBot.
//! Khong dung %LOCALAPPDATA%: khi chay tu app dang MSIX (vd Claude Desktop) thu muc do bi ao hoa,
//! chuong trinh khac khong thay. Mac dinh moi thu nam o %USERPROFILE%\AgentBot (macOS: ~/AgentBot);
//! doi bang bien AGENTBOT_HOME (vd D:\TroLy).

use std::path::PathBuf;

pub fn root() -> PathBuf {
    if let Some(p) = std::env::var_os("AGENTBOT_HOME").filter(|p| !p.is_empty()) {
        return PathBuf::from(p);
    }
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    home.join("AgentBot")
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

/// Ghi file nguyen tu: ghi file tam roi doi ten (nguoi doc khong bao gio thay file do dang).
pub fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p)?;
    }
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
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
        let _ = writeln!(f, "{} {}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"), line);
    }
}
