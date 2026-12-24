//! T133: tắt phản hồi các bot lạ, trừ những bot chủ đã duyệt.
//! Zalo KHÔNG đánh dấu nick nào là bot (bot chạy bằng nick cá nhân, hồ sơ như người thường), nên nhận ra bằng dấu hiệu:
//! - tên hiển thị có chữ "bot" (một từ, hoặc từ kết thúc bằng "bot" như "DCBot"), "chatbot", "assistant", "trợ lý ai";
//! - tin tự xưng là bot / trợ lý AI ("em là bot", "tôi là trợ lý ảo"...);
//! - trả lời / tag bot mình bằng tin dài (≥ 150 ký tự) chỉ trong 8 giây sau tin của bot mình ở cùng chat (người gõ không kịp).
//!
//! Nick đã bị nhận ra được nhớ trong state/bot-la.json; tin sau của nó không cần dấu hiệu nữa.
//! Không bao giờ áp cho: anh, người nhà, người quen, khách, bot đã duyệt (cfg.peer_bot_uids).
use crate::config::Config;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Mutex;

pub const FAST_MS: i64 = 8_000;
pub const FAST_CHARS: usize = 150;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Flagged {
    pub name: String,
    pub why: String,
    pub at: String,
}

fn file() -> std::path::PathBuf {
    crate::paths::state().join("bot-la.json")
}

pub fn load() -> HashMap<String, Flagged> {
    std::fs::read_to_string(file()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn save(m: &HashMap<String, Flagged>) {
    if let Ok(s) = serde_json::to_string_pretty(m) {
        let _ = crate::paths::write_atomic(&file(), s.as_bytes());
    }
}

pub fn remember(uid: &str, name: &str, why: &str) {
    let mut m = load();
    m.entry(uid.to_string()).or_insert_with(|| Flagged { name: name.to_string(), why: why.to_string(), at: chrono::Local::now().format("%Y-%m-%d %H:%M").to_string() });
    save(&m);
}

/// Bỏ nick khỏi danh sách bot lạ đã nhận ra. true = có bỏ.
pub fn forget(uid: &str) -> bool {
    let mut m = load();
    let had = m.remove(uid).is_some();
    if had {
        save(&m);
    }
    had
}

static LAST_SELF: Mutex<Option<HashMap<String, i64>>> = Mutex::new(None);

/// Ghi lúc bot mình vừa gửi tin vào chat `thread` (gọi từ listener khi thấy tin của chính bot).
pub fn note_self(thread: &str, ts_ms: i64) {
    if thread.is_empty() || ts_ms <= 0 {
        return;
    }
    let mut g = LAST_SELF.lock().unwrap_or_else(|e| e.into_inner());
    let m = g.get_or_insert_with(HashMap::new);
    let e = m.entry(thread.to_string()).or_insert(0);
    *e = (*e).max(ts_ms);
}

fn last_self(thread: &str) -> Option<i64> {
    LAST_SELF.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(thread).copied())
}

fn words(s: &str) -> Vec<String> {
    crate::swear::strip(&s.to_lowercase()).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect()
}

/// Tên hiển thị trông như bot
pub fn name_signal(name: &str) -> bool {
    // "bot" so tren chu CON DAU ("Bốt" la ten / giay, khong phai bot); cum "tro ly ai" so sau khi bo dau
    let low = name.to_lowercase();
    let w: Vec<&str> = low.split(|c: char| !c.is_alphanumeric()).filter(|x| !x.is_empty()).collect();
    let j = format!(" {} ", words(name).join(" "));
    w.iter().any(|x| *x == "bot" || (x.len() > 3 && x.ends_with("bot")) || *x == "chatbot" || *x == "assistant")
        || [" tro ly ai ", " ai agent ", " tro ly ao "].iter().any(|p| j.contains(p))
}

/// Tin tự xưng là bot / trợ lý AI
pub fn text_signal(text: &str) -> bool {
    let j = format!(" {} ", words(text).join(" "));
    const ME: &[&str] = &["toi", "em", "minh", "tao", "tui"];
    const WHAT: &[&str] = &["bot", "chatbot", "tro ly ai", "tro ly ao", "ai agent", "mot ai", "mo hinh ai", "agent ai"];
    ME.iter().any(|me| WHAT.iter().any(|w| j.contains(&format!(" {me} la {w} ")) || j.contains(&format!(" {me} chi la {w} "))))
        || j.contains(" as an ai ")
        || j.contains(" i am a bot ")
        || j.contains(" i m a bot ")
}

/// Tin dài tới quá nhanh sau tin bot mình (chỉ xét khi tin nhắm vào bot)
pub fn fast_signal(text_chars: usize, msg_ts: i64, last_self_ts: Option<i64>) -> bool {
    text_chars >= FAST_CHARS && last_self_ts.is_some_and(|t| msg_ts >= t && msg_ts - t <= FAST_MS)
}

/// Nick này có được miễn xét bot không (anh, người nhà, người quen, khách đang bật, bot đã duyệt)
pub fn exempt(cfg: &Config, uid: &str) -> bool {
    uid.is_empty()
        || cfg.is_owner(uid)
        || cfg.family(uid).is_some()
        || cfg.acquaintance(uid).is_some()
        || cfg.guest(uid).is_some()
        || cfg.peer_bot_uids.iter().any(|u| u == uid)
}

/// Lý do coi nick là bot lạ (None = không phải). Nick đã nhớ thì trả lý do cũ; mới nhận ra thì nhớ lại.
pub fn check(cfg: &Config, uid: &str, name: &str, text: &str, thread: &str, msg_ts: i64, aimed: bool) -> Option<String> {
    if exempt(cfg, uid) {
        return None;
    }
    if let Some(f) = load().get(uid) {
        return Some(format!("đã nhận ra từ {} ({})", f.at, f.why));
    }
    let why = if name_signal(name) {
        "tên có chữ bot / trợ lý AI"
    } else if text_signal(text) {
        "tin tự xưng là bot / trợ lý AI"
    } else if aimed && fast_signal(text.chars().count(), msg_ts, last_self(thread)) {
        "trả lời tin dài quá nhanh sau tin bot (máy viết)"
    } else {
        return None;
    };
    remember(uid, name, why);
    Some(why.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signals() {
        assert!(name_signal("ShopMinh Bot"));
        assert!(name_signal("DCBot"));
        assert!(name_signal("Trợ lý AI Shop"));
        assert!(!name_signal("Bốt Lan"), "Bốt có dấu không phải bot");
        assert!(!name_signal("Ceo Nam"));
        assert!(!name_signal("ShopMinh"));
    }

    #[test]
    fn text_and_fast() {
        assert!(text_signal("Chào anh, em là bot hỗ trợ của ShopMinh"));
        assert!(text_signal("Tôi là trợ lý AI của shop"));
        assert!(text_signal("As an AI, I cannot"));
        assert!(!text_signal("bot này lỗi à em"));
        assert!(!text_signal("anh Hùng có con bot xịn ghê"));
        assert!(fast_signal(200, 10_000, Some(5_000)));
        assert!(!fast_signal(200, 20_000, Some(5_000)), "quá 8 giây");
        assert!(!fast_signal(100, 6_000, Some(5_000)), "tin ngắn");
        assert!(!fast_signal(200, 6_000, None));
    }

    #[test]
    fn exempt_people() {
        let mut c = Config::default();
        c.owner_uid = Some("111".into());
        c.peer_bot_uids = vec!["1000000000000000101".into()];
        assert!(exempt(&c, "111"));
        assert!(exempt(&c, "1000000000000000101"));
        assert!(!exempt(&c, "999"));
    }
}
