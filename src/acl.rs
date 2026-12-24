//! T142 B1: quyen thu muc cai DCB. Mac dinh o D:\ moi tai khoan dang nhap duoc may deu GHI duoc (Authenticated Users: M)
//! -> ai dang nhap may cung sua duoc exe / plugin / config. Khoa lai: chi tai khoan dang dung, SYSTEM, Administrators.
//! ACE rieng gan thang vao thu muc (vd SID capability cua app sandbox, chi quyen di qua) duoc giu nguyen.
use anyhow::{bail, Context, Result};
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};

const NO_WINDOW: u32 = 0x0800_0000;

/// SID tai khoan dang chay (whoami /user)
pub fn current_user_sid() -> Result<String> {
    let o = Command::new("whoami").args(["/user", "/fo", "csv", "/nh"]).creation_flags(NO_WINDOW).output().context("chạy whoami")?;
    let t = String::from_utf8_lossy(&o.stdout);
    let sid = t.trim().rsplit(',').next().unwrap_or("").trim().trim_matches('"').to_string();
    if !sid.starts_with("S-1-5-") {
        bail!("không đọc được SID tài khoản");
    }
    Ok(sid)
}

/// SDDL cua thu muc (icacls /save, khong can quyen admin)
pub fn sddl(dir: &Path) -> Result<String> {
    let tmp = std::env::temp_dir().join(format!("dcb-acl-{}-{}.txt", std::process::id(), rand::random::<u32>()));
    let st = Command::new("icacls").arg(dir).arg("/save").arg(&tmp).arg("/Q").creation_flags(NO_WINDOW).stdout(Stdio::null()).stderr(Stdio::null()).status().context("chạy icacls")?;
    let raw = std::fs::read(&tmp).unwrap_or_default();
    let _ = std::fs::remove_file(&tmp);
    if !st.success() || raw.len() < 4 {
        bail!("icacls không đọc được quyền của {}", dir.display());
    }
    // icacls /save ghi UTF-16LE: dong 1 ten, dong 2 SDDL
    let u: Vec<u16> = raw.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
    let t = String::from_utf16_lossy(&u);
    t.lines().map(|l| l.trim_start_matches('\u{feff}').trim()).find(|l| l.contains("D:") && l.contains('(')).map(String::from).context("không thấy SDDL")
}

/// ACE cho phep (A) trong phan DACL: (co, quyen, sid)
fn dacl_allow(sddl: &str) -> Vec<(String, String, String)> {
    let d = match sddl.find("D:") {
        Some(i) => &sddl[i + 2..],
        None => return vec![],
    };
    let d = d.split("S:").next().unwrap_or(d);
    d.split('(')
        .filter_map(|p| p.split(')').next())
        .filter_map(|ace| {
            let f: Vec<&str> = ace.split(';').collect();
            (f.len() >= 6 && f[0] == "A").then(|| (f[1].to_string(), f[2].to_string(), f[5].to_string()))
        })
        .collect()
}

fn writes(rights: &str) -> bool {
    if let Some(h) = rights.strip_prefix("0x").or_else(|| rights.strip_prefix("0X")) {
        let m = u32::from_str_radix(h, 16).unwrap_or(0);
        // ghi du lieu, ghi them, ghi thuoc tinh mo rong, xoa con, ghi thuoc tinh, xoa, doi quyen, doi chu, GENERIC_ALL/WRITE
        return m & (0x2 | 0x4 | 0x10 | 0x40 | 0x100 | 0x10000 | 0x40000 | 0x80000 | 0x1000_0000 | 0x4000_0000) != 0;
    }
    // ma 2 chu cua SDDL co nghia GHI tren file / thu muc
    let b = rights.as_bytes();
    b.chunks(2).any(|c| matches!(c, b"FA" | b"FW" | b"GA" | b"GW" | b"WD" | b"WO" | b"SD" | b"DC" | b"LC" | b"RP" | b"DT"))
}

/// Tai khoan KHAC (khong phai `me`, SYSTEM, Administrators, CREATOR OWNER) ghi duoc thu muc
pub fn foreign_writers_in(sddl: &str, me: &str) -> Vec<String> {
    let mut out: Vec<String> = dacl_allow(sddl)
        .into_iter()
        .filter(|(_, r, sid)| writes(r) && !matches!(sid.as_str(), "SY" | "BA" | "CO" | "OW" | "S-1-5-18" | "S-1-5-32-544" | "S-1-3-0") && sid != me)
        .map(|(_, _, sid)| match sid.as_str() {
            "AU" => "Authenticated Users".to_string(),
            "BU" => "Users".to_string(),
            "WD" => "Everyone".to_string(),
            "IU" => "Interactive".to_string(),
            o => o.to_string(),
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

pub fn foreign_writers(dir: &Path) -> Result<Vec<String>> {
    Ok(foreign_writers_in(&sddl(dir)?, &current_user_sid()?))
}

/// Khoa thu muc: bo ke thua tu o dia, chi tai khoan dang dung + SYSTEM + Administrators (toan quyen, ke thua xuong con).
/// ACE gan thang khac (vd capability app sandbox chi di qua) duoc giu.
pub fn protect(dir: &Path) -> Result<()> {
    let me = current_user_sid()?;
    let st = Command::new("icacls")
        .arg(dir)
        .args(["/grant:r", &format!("*{me}:(OI)(CI)F"), "*S-1-5-18:(OI)(CI)F", "*S-1-5-32-544:(OI)(CI)F", "/inheritance:r"])
        // nhom rong gan thang (Authenticated Users, Users, Everyone, Interactive): go luon
        .args(["/remove:g", "*S-1-5-11", "*S-1-5-32-545", "*S-1-1-0", "*S-1-5-4", "/Q"])
        .creation_flags(NO_WINDOW)
        .stdout(Stdio::null())
        .status()
        .context("chạy icacls")?;
    if !st.success() {
        bail!("icacls không khoá được {}", dir.display());
    }
    let left = foreign_writers(dir)?;
    if !left.is_empty() {
        bail!("vẫn còn tài khoản khác ghi được: {}", left.join(", "));
    }
    Ok(())
}

/// Luc khoi dong: canh bao (1 dong security.log) neu tai khoan khac ghi duoc thu muc cai. Tra danh sach.
pub fn startup_check(root: &Path) -> Vec<String> {
    match foreign_writers(root) {
        Ok(v) if !v.is_empty() => {
            crate::paths::log_line(
                "security.log",
                &format!("CẢNH BÁO: tài khoản khác ghi được thư mục cài {} ({}). Sửa: agentbot acl-lock (hoặc restore --install)", root.display(), v.join(", ")),
            );
            v
        }
        Ok(_) => vec![],
        Err(e) => {
            crate::paths::log_line("agentbot.log", &format!("không kiểm tra được quyền thư mục cài: {e}"));
            vec![]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const ME: &str = "S-1-5-21-1-2-3-1001";
    #[test]
    fn parse_default_drive_acl() {
        // thu muc app dat ngoai ho so nguoi dung (vd <o dia>:\<thu muc app>): ke thua tu goc o (Authenticated Users: M) + ACE capability chi di qua
        let s = "D:AI(A;;0x100020;;;S-1-15-3-1024-1-2-3)(A;ID;FA;;;BA)(A;OICIIOID;GA;;;BA)(A;ID;FA;;;SY)(A;OICIIOID;GA;;;SY)(A;ID;0x1301bf;;;AU)(A;OICIIOID;SDGXGWGR;;;AU)(A;ID;0x1200a9;;;BU)(A;OICIIOID;GXGR;;;BU)";
        assert_eq!(foreign_writers_in(s, ME), vec!["Authenticated Users".to_string()]);
        let locked = format!("D:PAI(A;;0x100020;;;S-1-15-3-1024-1-2-3)(A;OICI;FA;;;{ME})(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)");
        assert!(foreign_writers_in(&locked, ME).is_empty());
        assert_eq!(foreign_writers_in("D:(A;OICI;FA;;;WD)", ME), vec!["Everyone".to_string()]);
        assert!(foreign_writers_in("D:(A;OICI;0x1200a9;;;BU)", ME).is_empty(), "chỉ đọc thì không tính");
    }

    /// Thu that tren 1 thu muc tam (khong dung vao thu muc cai that)
    #[test]
    fn protect_temp_copy() {
        let d = std::env::temp_dir().join(format!("dcb-acl-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(d.join("con"));
        std::fs::write(d.join("con").join("a.txt"), b"x").unwrap();
        // gia lap o dia mac dinh: cho Authenticated Users sua
        let _ = Command::new("icacls").arg(&d).args(["/grant", "*S-1-5-11:(OI)(CI)M", "/Q"]).creation_flags(NO_WINDOW).status();
        assert!(!foreign_writers(&d).unwrap().is_empty());
        protect(&d).unwrap();
        assert!(foreign_writers(&d).unwrap().is_empty());
        assert!(foreign_writers(&d.join("con")).unwrap().is_empty(), "thư mục con theo cha");
        std::fs::write(d.join("con").join("b.txt"), b"y").expect("chính mình vẫn ghi được");
        let _ = std::fs::remove_dir_all(&d);
    }
}
