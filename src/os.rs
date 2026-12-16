//! Lop mong giua Windows va macOS / Linux.
//! - Windows: dung thang API Windows trong tung module (DPAPI, Thung rac, Media Foundation...).
//! - macOS / Linux: dung cac ham trong `portable` (chi std + lenh co san cua he dieu hanh).
//!   Module `portable` duoc bien dich tren MOI he dieu hanh de Windows cung kiem duoc kieu du lieu.

#[cfg(windows)]
pub use std::os::windows::process::CommandExt;

/// macOS / Linux khong co co tao tien trinh (an cua so) cua Windows: giu nguyen lenh.
#[cfg(not(windows))]
pub trait CommandExt {
    fn creation_flags(&mut self, flags: u32) -> &mut Self;
}
#[cfg(not(windows))]
impl CommandExt for std::process::Command {
    fn creation_flags(&mut self, _flags: u32) -> &mut Self {
        self
    }
}
#[cfg(not(windows))]
impl CommandExt for tokio::process::Command {
    fn creation_flags(&mut self, _flags: u32) -> &mut Self {
        self
    }
}

/// Dang co app toan man hinh (game, video...) -> khong mo cua so nao de khoi lam phien
pub fn fullscreen_app_active() -> bool {
    #[cfg(windows)]
    {
        crate::hud::fullscreen_app_active()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[allow(dead_code)]
pub mod portable {
    use anyhow::{anyhow, bail, Context, Result};
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};

    fn quiet(c: &mut Command) -> &mut Command {
        c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
    }

    fn output(c: &mut Command) -> Option<String> {
        let o = c.stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
        o.status.success().then(|| String::from_utf8_lossy(&o.stdout).trim().to_string())
    }

    // ---------- tien trinh ----------

    pub fn process_alive(pid: u32) -> bool {
        quiet(Command::new("kill").args(["-0", &pid.to_string()])).status().map(|s| s.success()).unwrap_or(false)
    }

    /// Duong dan / ten file chay cua tien trinh (rong neu khong doc duoc)
    pub fn process_name(pid: u32) -> String {
        output(Command::new("ps").args(["-p", &pid.to_string(), "-o", "comm="])).unwrap_or_default()
    }

    // ---------- Claude Desktop ----------

    pub fn claude_desktop_installed() -> bool {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        [PathBuf::from("/Applications/Claude.app"), home.join("Applications").join("Claude.app")].iter().any(|p| p.exists())
    }

    pub fn claude_desktop_running() -> bool {
        quiet(Command::new("pgrep").args(["-x", "Claude"])).status().map(|s| s.success()).unwrap_or(false)
    }

    /// Mo Claude Desktop (khong gianh focus: `open -g`)
    pub fn open_claude_desktop() {
        let _ = quiet(Command::new("open").args(["-g", "-a", "Claude"])).spawn();
    }

    // ---------- bi mat (thay cho DPAPI) ----------

    const MAGIC: &[u8; 4] = b"ABK1";
    const KEYCHAIN_SERVICE: &str = "AgentBot";
    const KEYCHAIN_ACCOUNT: &str = "master-key";

    fn key_from_hex(s: &str) -> Option<[u8; 32]> {
        let v = hex::decode(s.trim()).ok()?;
        (v.len() == 32).then(|| {
            let mut k = [0u8; 32];
            k.copy_from_slice(&v);
            k
        })
    }

    /// macOS: khoa chinh nam trong Keychain (service "AgentBot"). Khong co Keychain (Linux):
    /// file data/secrets/master.key chi chu so huu doc duoc.
    fn master_key() -> Result<[u8; 32]> {
        if cfg!(target_os = "macos") {
            let find = output(Command::new("security").args(["find-generic-password", "-s", KEYCHAIN_SERVICE, "-a", KEYCHAIN_ACCOUNT, "-w"]));
            if let Some(k) = find.as_deref().and_then(key_from_hex) {
                return Ok(k);
            }
            let k: [u8; 32] = rand::random();
            let ok = quiet(Command::new("security").args(["add-generic-password", "-U", "-s", KEYCHAIN_SERVICE, "-a", KEYCHAIN_ACCOUNT, "-w", &hex::encode(k)]))
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if !ok {
                bail!("không ghi được khoá vào Keychain");
            }
            return Ok(k);
        }
        let p = crate::paths::secrets().join("master.key");
        if let Ok(s) = std::fs::read_to_string(&p) {
            return key_from_hex(&s).ok_or_else(|| anyhow!("khoá {} hỏng", p.display()));
        }
        let k: [u8; 32] = rand::random();
        crate::paths::write_atomic(&p, hex::encode(k).as_bytes())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600)).with_context(|| format!("chmod {}", p.display()))?;
        }
        Ok(k)
    }

    pub fn protect(data: &[u8]) -> Result<Vec<u8>> {
        use aes_gcm::{aead::Aead, Aes256Gcm, KeyInit, Nonce};
        let c = Aes256Gcm::new_from_slice(&master_key()?).map_err(|_| anyhow!("khoá sai độ dài"))?;
        let nonce: [u8; 12] = rand::random();
        let ct = c.encrypt(Nonce::from_slice(&nonce), data).map_err(|_| anyhow!("mã hoá thất bại"))?;
        let mut out = Vec::with_capacity(4 + 12 + ct.len());
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&ct);
        Ok(out)
    }

    pub fn unprotect(data: &[u8]) -> Result<Vec<u8>> {
        use aes_gcm::{aead::Aead, Aes256Gcm, KeyInit, Nonce};
        if data.len() < 4 + 12 + 16 || &data[..4] != MAGIC {
            bail!("file bí mật không đúng định dạng (tạo trên máy khác / Windows?)");
        }
        let c = Aes256Gcm::new_from_slice(&master_key()?).map_err(|_| anyhow!("khoá sai độ dài"))?;
        c.decrypt(Nonce::from_slice(&data[4..16]), &data[16..]).map_err(|_| anyhow!("giải mã thất bại (khoá của máy / tài khoản khác?)"))
    }

    // ---------- thung rac ----------

    /// Chuyen vao Thung rac (macOS: ~/.Trash; Linux: ~/.local/share/Trash/files). Khong xoa vinh vien.
    pub fn to_trash(p: &Path) -> Result<()> {
        if !p.is_absolute() || !p.exists() {
            bail!("đường dẫn không hợp lệ");
        }
        let home = PathBuf::from(std::env::var_os("HOME").ok_or_else(|| anyhow!("không có HOME"))?);
        let trash = if cfg!(target_os = "macos") { home.join(".Trash") } else { home.join(".local").join("share").join("Trash").join("files") };
        std::fs::create_dir_all(&trash)?;
        let name = p.file_name().ok_or_else(|| anyhow!("không có tên file"))?.to_string_lossy().to_string();
        let mut dst = trash.join(&name);
        let mut i = 1;
        while dst.exists() {
            dst = trash.join(format!("{name} ({i})"));
            i += 1;
        }
        std::fs::rename(p, &dst).with_context(|| format!("không chuyển được vào Thùng rác: {}", p.display()))?;
        Ok(())
    }

    // ---------- o dia ----------

    /// (con trong, tong) cua o chua `p`, doc bang `df -Pk`
    pub fn free_space(p: &Path) -> Option<(u64, u64)> {
        let s = output(Command::new("df").arg("-Pk").arg(p))?;
        let line = s.lines().nth(1)?;
        let f: Vec<&str> = line.split_whitespace().collect();
        let total: u64 = f.get(1)?.parse().ok()?;
        let avail: u64 = f.get(3)?.parse().ok()?;
        Some((avail * 1024, total * 1024))
    }

    // ---------- am thanh ----------

    /// Phat file wav (khong cho xong). macOS: afplay; Linux: aplay.
    pub fn play_file(path: &Path) {
        let player = if cfg!(target_os = "macos") { "afplay" } else { "aplay" };
        let _ = quiet(Command::new(player).arg(path)).spawn();
    }

    pub fn stop_sound() {
        let player = if cfg!(target_os = "macos") { "afplay" } else { "aplay" };
        let _ = quiet(Command::new("pkill").args(["-x", player])).status();
    }

    pub fn beep() {
        use std::io::Write;
        let mut e = std::io::stderr();
        let _ = e.write_all(b"\x07");
        let _ = e.flush();
    }
}
