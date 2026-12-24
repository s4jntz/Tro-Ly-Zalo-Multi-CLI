//! Ten va tinh cach cua bot: brain/PERSONA.md tren NAS (song qua cai lai Windows).
//! - "Tên:" dong dau: ten bot (mac dinh DEFAULT_NAME), anh doi tuy y.
//! - "## Tính cách": anh dat (app, Zalo /tinhcach, hoac noi voi Primary).
//! - "## Học từ anh": Primary tu ghi dan cach anh thich duoc noi chuyen.
//! - "## Kỹ năng đã luyện": viec bot da lam thanh thao (Primary ghi bang `persona skill`).
//! - Muc "## ..." khac (anh tu them tay) duoc giu nguyen khi luu.
//! Ten cung duoc luu trong config.toml de dung khi NAS mat ket noi.

use anyhow::{bail, Result};

use crate::{brain, config::Config};

pub const DEFAULT_NAME: &str = "DCB";

const TRAITS_H: &str = "## Tính cách";
const LEARN_H: &str = "## Học từ anh";
const SKILL_H: &str = "## Kỹ năng đã luyện";
const KNOWN: [&str; 3] = [TRAITS_H, LEARN_H, SKILL_H];

const DEFAULT_TRAITS: &str = "- Trợ lý riêng của anh: xưng \"em\", gọi \"anh\", lễ phép nhưng thân thiện, không khách sáo.\n- Trả lời ngắn gọn, đi thẳng vào việc; việc gì chưa chắc thì nói rõ là chưa chắc.\n- Chủ động báo kết quả, không để anh phải hỏi lại.";

pub struct Persona {
    pub name: String,
    pub traits: String,
    pub learned: String,
    /// moi dong 1 ky nang ("- ...")
    pub skills: String,
    /// cac muc "## ..." khac trong file (giu nguyen khi luu)
    pub extra: String,
}

pub fn file(cfg: &Config) -> std::path::PathBuf {
    brain::dir(cfg).join("PERSONA.md")
}

fn render(p: &Persona) -> String {
    let or_none = |s: &str| if s.trim().is_empty() { "- (chưa có)".to_string() } else { s.trim().to_string() };
    let mut out = format!(
        "# PERSONA.md — tên và tính cách của bot\n\nTên: {}\n\n{TRAITS_H}\n{}\n\n{LEARN_H}\n{}\n\n{SKILL_H}\n{}\n",
        p.name.trim(),
        p.traits.trim(),
        or_none(&p.learned),
        or_none(&p.skills)
    );
    if !p.extra.trim().is_empty() {
        out.push('\n');
        out.push_str(p.extra.trim());
        out.push('\n');
    }
    out
}

/// Cac muc "## ..." khong thuoc 3 muc da biet (nguyen van, ke ca tieu de)
fn extra_sections(text: &str) -> String {
    let mut out: Vec<String> = vec![];
    let mut keep = false;
    for l in text.lines() {
        if l.starts_with("## ") {
            keep = !KNOWN.iter().any(|h| l.trim() == *h);
        }
        if keep {
            out.push(l.to_string());
        }
    }
    out.join("\n").trim().to_string()
}

fn none_to_empty(s: String) -> String {
    if s == "- (chưa có)" { String::new() } else { s }
}

fn section(text: &str, head: &str) -> String {
    let Some(i) = text.find(head) else { return String::new() };
    let rest = &text[i + head.len()..];
    let end = rest.find("\n## ").unwrap_or(rest.len());
    rest[..end].trim().to_string()
}

pub fn load(cfg: &Config) -> Persona {
    let fallback_name = cfg.bot_name.clone().unwrap_or_else(|| DEFAULT_NAME.into());
    let Ok(t) = std::fs::read_to_string(file(cfg)) else {
        return Persona { name: fallback_name, traits: DEFAULT_TRAITS.into(), learned: String::new(), skills: String::new(), extra: String::new() };
    };
    let name = t.lines().find_map(|l| l.strip_prefix("Tên:").map(|n| n.trim().to_string())).filter(|n| !n.is_empty()).unwrap_or(fallback_name);
    let traits = section(&t, TRAITS_H);
    Persona {
        name,
        traits: if traits.is_empty() { DEFAULT_TRAITS.into() } else { traits },
        learned: none_to_empty(section(&t, LEARN_H)),
        skills: none_to_empty(section(&t, SKILL_H)),
        extra: extra_sections(&t),
    }
}

fn save(cfg: &Config, p: &Persona) -> Result<()> {
    std::fs::create_dir_all(brain::dir(cfg))?;
    crate::paths::write_atomic(&file(cfg), render(p).as_bytes())?;
    Ok(())
}

/// Tao PERSONA.md neu chua co
pub fn init(cfg: &Config) -> Result<()> {
    if !file(cfg).exists() {
        save(cfg, &load(cfg))?;
    }
    Ok(())
}

pub fn set_name(name: &str) -> Result<String> {
    let name: String = name.trim().trim_matches('"').chars().filter(|c| !c.is_control()).collect();
    if name.is_empty() || name.chars().count() > 40 {
        bail!("tên bot phải từ 1 đến 40 ký tự");
    }
    let mut cfg = Config::load()?;
    let mut p = load(&cfg);
    p.name = name.clone();
    cfg.bot_name = Some(name.clone());
    cfg.save()?;
    save(&cfg, &p)?;
    Ok(name)
}

pub fn set_traits(text: &str) -> Result<()> {
    let t = text.trim();
    if t.is_empty() {
        bail!("tính cách đang trống");
    }
    if t.chars().count() > 3000 {
        bail!("tính cách dài quá (tối đa 3000 ký tự)");
    }
    let cfg = Config::load()?;
    let mut p = load(&cfg);
    p.traits = t.lines().map(|l| if l.trim_start().starts_with('-') || l.trim().is_empty() { l.to_string() } else { format!("- {}", l.trim()) }).collect::<Vec<_>>().join("\n");
    save(&cfg, &p)
}

/// Primary ghi them 1 dieu hoc duoc ve cach anh thich (giu toi da 40 dong moi nhat)
pub fn learn(line: &str) -> Result<()> {
    let l = line.trim().trim_start_matches('-').trim();
    if l.is_empty() {
        bail!("nội dung trống");
    }
    let cfg = Config::load()?;
    let mut p = load(&cfg);
    let mut lines: Vec<String> = p.learned.lines().filter(|x| !x.trim().is_empty()).map(str::to_string).collect();
    lines.push(format!("- {} ({})", l, chrono::Local::now().format("%d/%m/%Y")));
    if lines.len() > 40 {
        lines.drain(0..lines.len() - 40);
    }
    p.learned = lines.join("\n");
    save(&cfg, &p)
}

/// Primary ghi / cap nhat 1 ky nang. Cung chu de (phan truoc dau ":" hoac "—") thi thay dong cu. Toi da 60 dong.
pub fn skill(line: &str) -> Result<()> {
    let l = line.trim().trim_start_matches('-').trim();
    if l.is_empty() {
        bail!("nội dung trống");
    }
    if l.chars().count() > 400 {
        bail!("một kỹ năng tối đa 400 ký tự");
    }
    let key = |s: &str| s.trim().trim_start_matches('-').trim().split([':', '—']).next().unwrap_or("").trim().to_lowercase();
    let cfg = Config::load()?;
    let mut p = load(&cfg);
    let k = key(l);
    let mut lines: Vec<String> = p.skills.lines().filter(|x| !x.trim().is_empty()).map(str::to_string).collect();
    let new = format!("- {l}");
    match lines.iter().position(|x| !k.is_empty() && key(x) == k) {
        Some(i) => lines[i] = new,
        None => lines.push(new),
    }
    if lines.len() > 60 {
        lines.drain(0..lines.len() - 60);
    }
    p.skills = lines.join("\n");
    save(&cfg, &p)
}

/// Xoa 1 ky nang theo chu de (phan truoc dau ":")
pub fn skill_remove(topic: &str) -> Result<bool> {
    let t = topic.trim().to_lowercase();
    if t.is_empty() {
        anyhow::bail!("thiếu chủ đề kỹ năng cần xoá");
    }
    let cfg = Config::load()?;
    let mut p = load(&cfg);
    let before = p.skills.lines().count();
    p.skills = p.skills.lines().filter(|x| !x.trim().trim_start_matches('-').trim().to_lowercase().starts_with(&t)).collect::<Vec<_>>().join("\n");
    let removed = p.skills.lines().count() != before;
    if removed {
        save(&cfg, &p)?;
    }
    Ok(removed)
}

pub fn reset_traits() -> Result<()> {
    set_traits(DEFAULT_TRAITS)
}

/// Khoi ngan chen vao ngu canh moi agent
pub fn block(cfg: &Config) -> String {
    let p = load(cfg);
    let s = format!(
        "TÊN VÀ TÍNH CÁCH CỦA BOT (bắt buộc theo):\nTên bot: {} (khi cần xưng tên thì dùng tên này)\n{}\n{}{}",
        p.name,
        p.traits,
        if p.learned.is_empty() { String::new() } else { format!("Anh thích (bot đã học):\n{}\n", p.learned) },
        if p.skills.is_empty() { String::new() } else { format!("Kỹ năng đã luyện (dùng sổ tay trong brain/memory khi làm lại):\n{}\n", p.skills) }
    );
    // file PERSONA.md giu nguyen {brain}…; chi thay bang duong dan that khi dua cho agent
    crate::brain::expand(cfg, &s)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keeps_sections() {
        let t = "# PERSONA.md\n\nTên: Nova\n\n## Tính cách\n- vui\n\n## Học từ anh\n- (chưa có)\n\n## Kỹ năng đã luyện\n- Excel: tạo xlsx\n\n## Ghi chú riêng\n- giữ nguyên\n";
        let p = Persona { name: "Nova".into(), traits: section(t, TRAITS_H), learned: none_to_empty(section(t, LEARN_H)), skills: none_to_empty(section(t, SKILL_H)), extra: extra_sections(t) };
        assert_eq!(p.skills, "- Excel: tạo xlsx");
        assert!(p.learned.is_empty());
        assert_eq!(p.extra, "## Ghi chú riêng\n- giữ nguyên");
        let r = render(&p);
        assert!(r.contains("## Kỹ năng đã luyện\n- Excel: tạo xlsx") && r.contains("## Ghi chú riêng\n- giữ nguyên"));
        assert_eq!(extra_sections(&r), p.extra, "lưu lại không được nhân đôi mục lạ");
    }
}
