//! Két bí mật để cài lại Windows không phải đăng nhập lại Zalo (anh yêu cầu 13/12/2026).
//! Phiên Zalo + khoá (DPAPI, gắn với tài khoản Windows) được giải mã, gom cùng dữ liệu n8n và
//! cấu hình MCP của Antigravity (có token), rồi mã hoá bằng MẬT KHẨU ANH GIỮ:
//! Argon2id (64 MB, 3 vòng) -> khoá AES-256-GCM. File trên NAS không đọc được nếu không có mật khẩu.
//! Khôi phục: nhập mật khẩu, file được ghi lại và mã hoá DPAPI theo tài khoản Windows mới.
//! Từ 14/12/2026 (anh chốt): mật khẩu két = MẬT KHẨU FILE NÉN anh tự đặt trong
//! app DCB (tab Sao lưu). Tạo/đổi mật khẩu hoặc mỗi lần sao lưu có két thì két được làm mới bằng mật khẩu đó.

use std::path::{Path, PathBuf};

use aes_gcm::{aead::Aead, Aes256Gcm, KeyInit, Nonce};
use anyhow::{bail, Context, Result};
use base64::Engine;
use serde::{Deserialize, Serialize};

use crate::paths;

const MAGIC: &[u8] = b"DCBVAULT1";

#[derive(Serialize, Deserialize)]
struct Entry {
    /// "app" = trong thư mục app, "home" = trong C:\Users\<anh>
    root: String,
    rel: String,
    /// true: luc khoi phuc ma hoa lai bang DPAPI (phien Zalo, khoa)
    dpapi: bool,
    data: String,
}

#[derive(Serialize, Deserialize)]
struct Bundle {
    created: String,
    machine: String,
    entries: Vec<Entry>,
}

fn home() -> PathBuf {
    PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default())
}

fn root_dir(root: &str) -> PathBuf {
    if root == "home" { home() } else { paths::root() }
}

/// Noi luu ket tren NAS
pub fn vault_path(cfg: &crate::config::Config) -> PathBuf {
    crate::restore::setup_dir(cfg).join("vault.dcb")
}

/// Cac file dua vao ket: (root, rel, dpapi)
fn targets() -> Vec<(&'static str, String, bool)> {
    let mut v = vec![];
    // T142 B7: them key Gemini (giong noi / tra cuu khach) va key web app hoa don: truoc day cai lai may la mat
    for f in ["data\\zalo\\session.bin", "data\\secrets\\hmac.key", "data\\secrets\\groups.key", "data\\secrets\\telegram.token", "data\\secrets\\gemini.key", "data\\secrets\\hoa-don-key.bin"] {
        v.push(("app", f.to_string(), true));
    }
    // cau hinh MCP + config cua Antigravity (co token n8n)
    for f in [".gemini\\config\\mcp_config.json", ".gemini\\config\\config.json"] {
        v.push(("home", f.to_string(), false));
    }
    // du lieu n8n (tai khoan chu, workflow, khoa ma hoa credential)
    let n8n = home().join(".n8n");
    let mut stack = vec![n8n.clone()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                // node_modules cua node cong dong: cai lai duoc, bo qua cho nhe
                if e.file_name() != "node_modules" {
                    stack.push(p);
                }
            } else if let Ok(rel) = p.strip_prefix(home()) {
                v.push(("home", rel.display().to_string(), false));
            }
        }
    }
    v
}

fn derive(password: &str, salt: &[u8]) -> Result<[u8; 32]> {
    let params = argon2::Params::new(64 * 1024, 3, 1, Some(32)).map_err(|e| anyhow::anyhow!("{e}"))?;
    let a = argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params);
    let mut k = [0u8; 32];
    a.hash_password_into(password.as_bytes(), salt, &mut k).map_err(|e| anyhow::anyhow!("{e}"))?;
    Ok(k)
}

pub fn seal(password: &str, plain: &[u8]) -> Result<Vec<u8>> {
    let salt: [u8; 16] = rand::random();
    let nonce: [u8; 12] = rand::random();
    let key = derive(password, &salt)?;
    let c = Aes256Gcm::new_from_slice(&key)?.encrypt(Nonce::from_slice(&nonce), plain).map_err(|_| anyhow::anyhow!("mã hoá lỗi"))?;
    let mut out = MAGIC.to_vec();
    out.extend_from_slice(&salt);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&c);
    Ok(out)
}

pub fn open(password: &str, data: &[u8]) -> Result<Vec<u8>> {
    if data.len() < MAGIC.len() + 28 || &data[..MAGIC.len()] != MAGIC {
        bail!("file két không đúng định dạng");
    }
    let rest = &data[MAGIC.len()..];
    let (salt, rest) = rest.split_at(16);
    let (nonce, c) = rest.split_at(12);
    let key = derive(password, salt)?;
    Aes256Gcm::new_from_slice(&key)?.decrypt(Nonce::from_slice(nonce), c).map_err(|_| anyhow::anyhow!("sai mật khẩu (hoặc file két hỏng)"))
}

/// Gom bi mat, ma hoa bang mat khau, ghi ra `out`. Tra ve danh sach da gom.
pub fn export(password: &str, out: &Path) -> Result<Vec<String>> {
    anyhow::ensure!(password.chars().count() >= 8, "mật khẩu phải từ 8 ký tự");
    let mut entries = vec![];
    let mut names = vec![];
    for (root, rel, dpapi) in targets() {
        let p = root_dir(root).join(&rel);
        let Ok(raw) = std::fs::read(&p) else { continue };
        let data = if dpapi { crate::secret::unprotect(&raw).with_context(|| format!("giải mã {rel}"))? } else { raw };
        entries.push(Entry { root: root.into(), rel: rel.clone(), dpapi, data: base64::engine::general_purpose::STANDARD.encode(&data) });
        names.push(rel);
    }
    anyhow::ensure!(names.iter().any(|n| n.ends_with("session.bin")), "không có phiên Zalo để sao lưu (bot chưa đăng nhập?)");
    let b = Bundle { created: chrono::Local::now().format("%Y-%m-%d %H:%M").to_string(), machine: std::env::var("COMPUTERNAME").unwrap_or_default(), entries };
    let json = serde_json::to_vec(&b)?;
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    std::io::Write::write_all(&mut gz, &json)?;
    let sealed = seal(password, &gz.finish()?)?;
    if let Some(d) = out.parent() {
        std::fs::create_dir_all(d)?;
    }
    // ghi ban moi canh ban cu, mo thu dung roi moi thay: loi thi ket cu con nguyen
    let fresh = out.with_extension("dcb.new");
    paths::write_atomic(&fresh, &sealed)?;
    let check = unpack(password, &fresh)?;
    anyhow::ensure!(check.entries.len() == names.len(), "kiểm tra lại két không khớp");
    std::fs::rename(&fresh, out)?;
    Ok(names)
}

fn unpack(password: &str, f: &Path) -> Result<Bundle> {
    let plain = open(password, &std::fs::read(f).with_context(|| format!("không đọc được {}", f.display()))?)?;
    let mut s = Vec::new();
    std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(&plain[..]), &mut s)?;
    Ok(serde_json::from_slice(&s)?)
}

/// Giai ma ket va ghi lai cac file. `force`=false: khong ghi de file da co.
/// Tra ve (da ghi, bo qua vi da co, thoi diem tao ket).
pub fn import(password: &str, f: &Path, force: bool) -> Result<(Vec<String>, Vec<String>, String)> {
    let b = unpack(password, f)?;
    let (mut wrote, mut kept) = (vec![], vec![]);
    for e in b.entries {
        anyhow::ensure!(!e.rel.contains("..") && !Path::new(&e.rel).is_absolute(), "đường dẫn lạ trong két: {}", e.rel);
        let p = root_dir(&e.root).join(&e.rel);
        if p.exists() && !force {
            kept.push(e.rel);
            continue;
        }
        let data = base64::engine::general_purpose::STANDARD.decode(&e.data)?;
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d)?;
        }
        if e.dpapi { crate::secret::write(&p, &data)? } else { paths::write_atomic(&p, &data)? }
        wrote.push(e.rel);
    }
    Ok((wrote, kept, b.created))
}

/// Hoi mat khau tren cua so lenh (khong hien chu) — dung khi mo ket (khoi phuc)
pub fn ask_password(confirm: bool) -> Result<String> {
    let p = rpassword::prompt_password("Mật khẩu két = mật khẩu file nén anh đặt trong app DCB: ")?;
    if confirm {
        let q = rpassword::prompt_password("Nhập lại mật khẩu: ")?;
        anyhow::ensure!(p == q, "hai lần nhập không khớp");
    }
    Ok(p)
}

/// Tao ket bang tay (lenh may): bat anh go lai mat khau file nen de chac anh con nho truoc khi cai Win.
pub fn confirm_shared() -> Result<String> {
    use crate::backup::pass;
    anyhow::ensure!(pass::is_set(), "chưa có mật khẩu file nén. Mở HUD → Sao lưu → \"Mật khẩu file nén\" để tạo (két dùng chung mật khẩu này), rồi chạy lại");
    for lan in 1..=3 {
        let p = rpassword::prompt_password("Gõ lại mật khẩu file nén (đã đặt trong app DCB, dùng chung cho két) để chắc anh còn nhớ: ")?;
        if pass::check(&p) {
            return Ok(p);
        }
        println!("✗ không đúng mật khẩu file nén ({lan}/3)");
    }
    bail!("nhập sai 3 lần. Quên mật khẩu thì đổi trong app DCB (cần mật khẩu cũ) hoặc tạo lại sau khi xoá; két chưa được tạo")
}

/// Lam moi ket tren NAS bang mat khau file nen dang luu (khong hoi gi). Tra ve so muc.
pub fn refresh_shared() -> Result<usize> {
    let pw = crate::backup::pass::get()?;
    let cfg = crate::config::Config::load()?;
    let names = export(&pw, &vault_path(&cfg))?;
    Ok(names.len())
}

#[cfg(test)]
mod tests {
    /// Chay tay: cargo test --release --lib vault::tests::real_roundtrip -- --ignored
    /// Dung phien Zalo THAT (chep sang thu muc tam), khong dung vao thu muc app va khong ghi de file trong thu muc nguoi dung.
    #[test]
    #[ignore]
    fn real_roundtrip() {
        let real = crate::paths::root().join("data");
        let t1 = std::env::temp_dir().join(format!("vault-a-{}", rand::random::<u32>()));
        let t2 = std::env::temp_dir().join(format!("vault-b-{}", rand::random::<u32>()));
        for f in [r"zalo\session.bin", r"secrets\hmac.key", r"secrets\groups.key"] {
            let d = t1.join("data").join(f);
            std::fs::create_dir_all(d.parent().unwrap()).unwrap();
            std::fs::copy(real.join(f), &d).unwrap();
        }
        std::env::set_var("AGENTBOT_HOME", &t1);
        let out = t1.join("vault.dcb");
        let names = super::export("thu-nghiem-123", &out).unwrap();
        assert!(names.iter().any(|n| n.ends_with("session.bin")));
        assert!(super::import("sai-mat-khau", &out, false).is_err());
        std::env::set_var("AGENTBOT_HOME", &t2);
        let (wrote, kept, _) = super::import("thu-nghiem-123", &out, false).unwrap();
        // file trong thu muc nguoi dung da co -> giu nguyen, khong ghi de
        assert!(kept.iter().all(|k| k.starts_with(".gemini") || k.starts_with(".n8n")), "kept={kept:?}");
        assert_eq!(wrote.len(), 3, "wrote={wrote:?}");
        for f in [r"zalo\session.bin", r"secrets\hmac.key", r"secrets\groups.key"] {
            let a = crate::secret::read(&real.join(f)).unwrap();
            let b = crate::secret::read(&t2.join("data").join(f)).unwrap();
            assert_eq!(a, b, "{f}");
        }
        println!("ket {} byte, {} muc", std::fs::metadata(&out).unwrap().len(), names.len());
        let _ = std::fs::remove_dir_all(&t1);
        let _ = std::fs::remove_dir_all(&t2);
    }

    #[test]
    fn seal_open() {
        let s = super::seal("mat-khau-dai", b"xin chao").unwrap();
        assert_eq!(super::open("mat-khau-dai", &s).unwrap(), b"xin chao");
        assert!(super::open("sai-mat-khau", &s).is_err());
    }
}

#[cfg(test)]
mod t142_vault_tests {
    #[test]
    fn vault_keeps_all_keys() {
        let t: Vec<String> = super::targets().into_iter().filter(|x| x.0 == "app").map(|x| x.1).collect();
        for f in ["hmac.key", "groups.key", "telegram.token", "gemini.key", "hoa-don-key.bin", "session.bin"] {
            assert!(t.iter().any(|r| r.ends_with(f)), "{f}");
        }
        assert!(super::targets().iter().filter(|x| x.0 == "app").all(|x| x.2), "file trong data đều là DPAPI");
    }
}
