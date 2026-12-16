//! Nhac dai (nag): hen gio tag nguoi trong group, cu N giay gui lai toi khi ho tra loi.
//! Anh yeu cau 15/12/2026: "mai nho sang 8h tag anh Tu ... Tag toi khi nao anh ay
//! tra loi anh hoac tra loi em thi thoi khong nuong tay".
//! - Chay trong DCB (moi 10 giay, cung nhip voi lich hen), ke ca khi Primary ngu; luu file, may khoi dong lai van giu.
//! - Dung khi: 1 nguoi duoc tag nhan bat ky tin nao trong group (hoac nhan rieng cho nick bot) sau lan gui dau,
//!   het --max-minutes, `nag cancel`, hoac anh bao dung (Primary goi cancel).
//! - Chi tao theo tin lenh cua chinh anh (--because); moi lan gui ghi security.log.
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Nag {
    pub id: String,
    pub group_id: String,
    #[serde(default)]
    pub group_name: String,
    /// (uid, ten hien thi) nguoi duoc tag
    pub mentions: Vec<(String, String)>,
    pub text: String,
    /// moc bat dau (ms)
    pub at_ms: i64,
    pub every_secs: u64,
    pub max_minutes: u64,
    pub because: String,
    #[serde(default)]
    pub started_ms: Option<i64>,
    #[serde(default)]
    pub last_ms: Option<i64>,
    #[serde(default)]
    pub sent: u32,
    /// "cho" | "dang" | "xong"
    pub state: String,
    #[serde(default)]
    pub end: String,
    /// moi lan nhac gui them tin thoai (giong Gemini doc noi dung), anh chon 15/12/2026
    #[serde(default)]
    pub voice: bool,
}

fn voice_dir() -> PathBuf {
    crate::paths::state().join("nag-voice")
}

/// File giong da doc san cua lich (doc 1 lan, dung lai moi lan nhac)
pub fn voice_file(id: &str) -> Option<PathBuf> {
    std::fs::read_dir(voice_dir()).ok()?.flatten().map(|e| e.path()).find(|p| p.file_stem().and_then(|s| s.to_str()) == Some(id) && p.metadata().map(|m| m.len() > 1000).unwrap_or(false))
}

/// Doc noi dung thanh giong (Gemini) va cat vao nag-voice/<id>.<duoi>
pub fn prepare_voice(n: &Nag) -> Result<PathBuf> {
    if let Some(p) = voice_file(&n.id) {
        return Ok(p);
    }
    let cfg = crate::config::Config::load()?;
    let f = crate::tts::synth_full(&cfg, &n.text, None, None)?;
    std::fs::create_dir_all(voice_dir())?;
    let ext = f.extension().and_then(|e| e.to_str()).unwrap_or("wav").to_string();
    let dst = voice_dir().join(format!("{}.{ext}", n.id));
    std::fs::copy(&f, &dst)?;
    let _ = std::fs::remove_file(&f);
    Ok(dst)
}

/// Bat / tat tin thoai cho 1 lich
pub fn set_voice(id: &str, on: bool) -> Result<Nag> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut v = load();
    let Some(n) = v.iter_mut().find(|n| n.id == id.trim()) else { bail!("không có lịch nhắc {id}") };
    if n.state == "xong" {
        bail!("lịch {id} đã dừng ({})", n.end);
    }
    n.voice = on;
    let out = n.clone();
    save(&v)?;
    crate::paths::log_line("security.log", &format!("Nhắc dai: {} {} tin thoại", out.id, if on { "bật" } else { "tắt" }));
    Ok(out)
}

fn file() -> PathBuf {
    crate::paths::state().join("nags.json")
}

pub fn load() -> Vec<Nag> {
    std::fs::read_to_string(file()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn save(v: &[Nag]) -> Result<()> {
    crate::paths::write_atomic(&file(), serde_json::to_string_pretty(v)?.as_bytes())?;
    Ok(())
}

static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn hm(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms).map(|t| t.with_timezone(&chrono::Local).format("%d/%m %H:%M").to_string()).unwrap_or_default()
}

pub fn describe(n: &Nag) -> String {
    let who = n.mentions.iter().map(|m| m.1.as_str()).collect::<Vec<_>>().join(", ");
    let st = match n.state.as_str() {
        "cho" => format!("chờ tới {}", hm(n.at_ms)),
        "dang" => format!("đang nhắc, đã gửi {} lần (lần cuối {})", n.sent, n.last_ms.map(hm).unwrap_or_default()),
        _ => format!("đã dừng: {}", n.end),
    };
    let voice = if !n.voice {
        String::new()
    } else if voice_file(&n.id).is_some() {
        " · kèm tin thoại (đã đọc sẵn)".into()
    } else {
        " · kèm tin thoại (chưa đọc sẵn, sẽ đọc lúc gửi)".into()
    };
    format!("{} · group {} · tag {} · mỗi {} giây, tối đa {} phút{voice} · {} · \"{}\"", n.id, if n.group_name.is_empty() { &n.group_id } else { &n.group_name }, who, n.every_secs, n.max_minutes, st, n.text)
}

/// Tao lich nhac (CLI, Primary goi). Kiem lenh anh, group duoc phep, ten nguoi duoc tag.
pub fn add(group: &str, mentions: &[String], text: &str, at: &str, every: u64, max_minutes: u64, because: &str) -> Result<Nag> {
    crate::primary_cli::owner_order(because)?;
    let cfg = crate::config::Config::load()?;
    if text.trim().is_empty() {
        bail!("cần --text");
    }
    if mentions.is_empty() {
        bail!("cần ít nhất 1 --mention <uid hoặc tên>");
    }
    let g = crate::groups::resolve(&cfg, group);
    let ga = match g.as_slice() {
        [g] => (*g).clone(),
        [] => bail!("không thấy group \"{group}\" trong danh sách group anh cho bot vào"),
        many => bail!("\"{group}\" khớp {} group — dùng id", many.len()),
    };
    let at = crate::scheduler::parse_when(at)?;
    if at < chrono::Local::now() - chrono::Duration::minutes(1) {
        bail!("giờ bắt đầu {} đã qua", at.format("%d/%m %H:%M"));
    }
    let who = crate::primary_cli::resolve_group_mentions(&ga.id, mentions)?;
    let n = Nag {
        id: format!("n{}", chrono::Local::now().format("%m%d%H%M%S")),
        group_id: ga.id.clone(),
        group_name: ga.name.clone(),
        mentions: who,
        text: text.trim().to_string(),
        at_ms: at.timestamp_millis(),
        every_secs: every.max(60),
        max_minutes: max_minutes.clamp(1, 24 * 60),
        because: because.trim().to_string(),
        state: "cho".into(),
        ..Default::default()
    };
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut v = load();
    v.push(n.clone());
    save(&v)?;
    crate::paths::log_line("security.log", &format!("Nhắc dai: tạo {} theo tin anh {}", describe(&n), n.because));
    Ok(n)
}

pub fn cancel(id: &str, by: &str) -> Result<Nag> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut v = load();
    let Some(n) = v.iter_mut().find(|n| n.id == id.trim()) else { bail!("không có lịch nhắc {id}") };
    if n.state == "xong" {
        bail!("lịch {id} đã dừng trước đó ({})", n.end);
    }
    n.state = "xong".into();
    n.end = format!("huỷ bởi {by} lúc {}", chrono::Local::now().format("%H:%M"));
    let out = n.clone();
    save(&v)?;
    crate::paths::log_line("security.log", &format!("Nhắc dai: {} {}", out.id, out.end));
    Ok(out)
}

/// Viec DCB can lam sau 1 nhip
pub enum Act {
    /// (gid, mentions, text) gui vao group
    Send(String, Vec<(String, String)>, String),
    /// (gid, id lich, noi dung doc) tin thoai sau tin chu
    Voice(String, String, String),
    /// bao anh
    Tell(String),
}

/// Nguoi duoc tag da nhan gi sau `since` (group hoac nhan rieng cho bot): (ten, gio, chu)
fn replied(n: &Nag, since: i64) -> Option<(String, i64, String)> {
    let now = chrono::Local::now().timestamp_millis();
    let uids: Vec<&str> = n.mentions.iter().map(|m| m.0.as_str()).collect();
    let mut threads = vec![n.group_id.clone()];
    threads.extend(uids.iter().map(|u| crate::groups::dm_key(u)));
    for t in threads {
        if let Ok(ms) = crate::groups::read(&t, since + 1, now + 60_000, 500) {
            if let Some(m) = ms.iter().filter(|m| uids.contains(&m.from_uid.as_str())).min_by_key(|m| m.ts_ms) {
                let name = n.mentions.iter().find(|x| x.0 == m.from_uid).map(|x| x.1.clone()).unwrap_or_else(|| m.from_name.clone());
                return Some((name, m.ts_ms, m.text.chars().take(120).collect()));
            }
        }
    }
    None
}

/// Nhip 10 giay cua DCB
pub fn tick(now_ms: i64) -> Vec<Act> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut v = load();
    let mut acts = vec![];
    let mut changed = false;
    for n in v.iter_mut().filter(|n| n.state != "xong") {
        if now_ms < n.at_ms {
            continue;
        }
        if let Some(st) = n.started_ms {
            if let Some((who, ts, text)) = replied(n, st) {
                n.state = "xong".into();
                n.end = format!("{who} đã trả lời lúc {}", hm(ts));
                acts.push(Act::Tell(format!("Nhắc dai {}: {who} đã trả lời lúc {} trong group {}: \"{text}\". Em dừng tag (đã gửi {} lần).", n.id, hm(ts), n.group_name, n.sent)));
                changed = true;
                continue;
            }
        }
        if now_ms - n.at_ms > n.max_minutes as i64 * 60_000 {
            n.state = "xong".into();
            n.end = format!("hết {} phút, chưa ai trả lời", n.max_minutes);
            acts.push(Act::Tell(format!("Nhắc dai {}: hết {} phút mà {} chưa trả lời. Em đã tag {} lần và dừng.", n.id, n.max_minutes, n.mentions.iter().map(|m| m.1.as_str()).collect::<Vec<_>>().join(", "), n.sent)));
            changed = true;
            continue;
        }
        if n.last_ms.is_none_or(|l| now_ms - l >= n.every_secs as i64 * 1000) {
            n.sent += 1;
            n.last_ms = Some(now_ms);
            if n.started_ms.is_none() {
                n.started_ms = Some(now_ms);
                n.state = "dang".into();
            }
            let text = if n.sent == 1 { n.text.clone() } else { format!("{} (nhắc lần {})", n.text, n.sent) };
            crate::paths::log_line("security.log", &format!("Nhắc dai {}: gửi lần {} vào group {} tag {} (lệnh anh {})", n.id, n.sent, n.group_name, n.mentions.iter().map(|m| format!("{} ({})", m.1, m.0)).collect::<Vec<_>>().join(", "), n.because));
            acts.push(Act::Send(n.group_id.clone(), n.mentions.clone(), text));
            if n.voice {
                acts.push(Act::Voice(n.group_id.clone(), n.id.clone(), n.text.clone()));
            }
            changed = true;
        }
    }
    if changed {
        let _ = save(&v);
    }
    acts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describe_states() {
        let mut n = Nag { id: "n1".into(), group_id: "g".into(), group_name: "Nhóm Thử".into(), mentions: vec![("1".into(), "Tú".into())], text: "lấy ảnh".into(), at_ms: 0, every_secs: 300, max_minutes: 60, state: "cho".into(), ..Default::default() };
        assert!(describe(&n).contains("chờ tới"));
        n.state = "xong".into();
        n.end = "Tú đã trả lời".into();
        assert!(describe(&n).contains("đã dừng: Tú đã trả lời"));
    }
}
