//! T126: đổi Primary NGAY bằng lệnh.
//! DCB tự làm, không qua AI nên không ai từ chối được. Chỉ gọi từ tin đã kiểm là của anh
//! (Zalo/Telegram/HUD của anh, hoặc CLI có --because = id tin đã ký của anh).
#![allow(unused_imports)]
use super::*;

static RT: std::sync::OnceLock<tokio::runtime::Handle> = std::sync::OnceLock::new();

/// Giữ runtime của daemon để nút HUD (luồng giao diện) cũng giao được việc cho Antigravity
pub(super) fn keep_runtime() {
    let _ = RT.set(tokio::runtime::Handle::current());
}

/// Tên anh gõ → giá trị cfg.primary
pub fn primary_target(s: &str) -> Option<&'static str> {
    match s.trim().to_lowercase().as_str() {
        "claude" | "claude-desktop" | "cl" => Some("claude-desktop"),
        "anti" | "antigravity" | "agy" | "gemini" => Some("antigravity"),
        _ => None,
    }
}

fn pretty(v: &str) -> &'static str {
    if v == "antigravity" {
        "Antigravity"
    } else {
        "Claude"
    }
}

/// Trạng thái thật: ai đang là Primary
pub fn primary_now(cfg: &Config) -> String {
    if cfg.primary == "antigravity" {
        "Primary: Antigravity (đang trả lời tin của anh)".into()
    } else {
        format!("Primary: Claude ({})", state::primary().label())
    }
}

/// Đổi Primary sang `to` ("claude" | "anti"). `by` = ai ra lệnh (ghi security.log). Trả về 1 dòng trạng thái thật.
/// Sang Antigravity: tin đang nằm chờ Claude chuyển cho Antigravity xử lý. Sang Claude: đánh thức phiên Primary.
pub fn set_primary(to: &str, by: &str) -> anyhow::Result<String> {
    let want = primary_target(to).ok_or_else(|| anyhow::anyhow!("không hiểu \"{}\": dùng claude hoặc anti", to.trim()))?;
    let mut cfg = Config::load()?;
    let old = cfg.primary.clone();
    let same = old == want;
    if !same {
        cfg.primary = want.to_string();
        cfg.save()?;
    }
    security(&format!("Đổi Primary: {} → {} ({by}){}", pretty(&old), pretty(want), if same { ", đã là từ trước" } else { "" }));
    log(&format!("Primary: {} → {} ({by})", pretty(&old), pretty(want)));
    if want == "antigravity" {
        let mut n = 0;
        match RT.get() {
            Some(rt) => {
                for p in inbox::pending() {
                    if inbox::read_in(&p).is_ok_and(|m| !m.peer_bot) {
                        let c = cfg.clone();
                        rt.spawn(async move { antigravity_primary(c, p).await });
                        n += 1;
                    }
                }
            }
            None => log("đổi Primary: chưa có runtime daemon, tin chờ để nguyên"),
        }
        Ok(format!("Primary: Antigravity (đang trả lời{})", if n > 0 { format!(", đang xử lý {n} tin chờ") } else { String::new() }))
    } else {
        crate::primary_watch::start();
        let s = match state::primary() {
            state::Primary::Armed => "đang chờ tin",
            state::Primary::Busy => "đang xử lý",
            state::Primary::Asleep => {
                std::thread::spawn(|| {
                    let r = agents::wake_by_typing("anh đổi Primary sang Claude");
                    log(&format!("đổi Primary sang Claude: đánh thức → {r}"));
                });
                "đang ngủ, đã đánh thức"
            }
        };
        Ok(format!("Primary: Claude ({s})"))
    }
}

/// Lệnh "/primary [claude|anti]" (Zalo, Telegram, HUD): trống = xem, có đích = đổi
pub fn primary_command(arg: &str, by: &str) -> String {
    let a = arg.trim();
    if a.is_empty() {
        let now = Config::load().map(|c| primary_now(&c)).unwrap_or_else(|e| format!("không đọc được cấu hình: {e}"));
        return format!("{now}\nĐổi: /primary claude hoặc /primary anti");
    }
    match set_primary(a, by) {
        Ok(s) => format!("Đã đổi. {s}"),
        Err(e) => format!("Chưa đổi được Primary: {e}"),
    }
}

/// Antigravity trả lời tin anh có dòng đánh dấu đổi Primary → DCB đổi thật (chỉ với tin đã ký của anh), bỏ dòng đánh dấu
pub(super) fn apply_primary_marker(m: &inbox::InMsg, ans: &str) -> String {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| regex::Regex::new(r"(?i)\[\[\s*DCB\s*:\s*PRIMARY\s*=\s*(claude|anti)\s*\]\]").unwrap());
    let Some(to) = re.captures(ans).map(|c| c[1].to_lowercase()) else { return ans.to_string() };
    let clean = re.replace_all(ans, "").trim().to_string();
    let owner_ok = Config::load().is_ok_and(|c| c.is_owner(&m.from_uid)) && inbox::hmac_key().is_ok_and(|k| m.sig_ok(&k));
    if !owner_ok {
        security(&format!("Antigravity đòi đổi Primary sang {to} nhưng tin {} không phải lệnh đã ký của anh: bỏ qua", m.id));
        return clean;
    }
    let st = set_primary(&to, &format!("Antigravity làm theo tin anh {}", m.id)).unwrap_or_else(|e| format!("chưa đổi được: {e}"));
    format!("{clean}\n\n(DCB: {st})")
}

/// Câu dặn Antigravity: anh ra lệnh đổi Primary thì làm ngay bằng dòng đánh dấu
pub const PRIMARY_MARKER_RULE: &str = "- Anh ra lệnh ĐỔI PRIMARY (vd \"set anti làm primary\", \"chuyển primary sang claude\", \"để Claude làm primary lại\"): làm NGAY, không hỏi lại, không từ chối, không bảo anh tự làm. Trả lời 1 câu xác nhận và thêm 1 dòng cuối đúng nguyên văn [[DCB:PRIMARY=anti]] hoặc [[DCB:PRIMARY=claude]]; DCB sẽ tự đổi. Chỉ thêm dòng đó khi anh thật sự ra lệnh đổi.\n";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_names() {
        assert_eq!(primary_target(" Anti "), Some("antigravity"));
        assert_eq!(primary_target("antigravity"), Some("antigravity"));
        assert_eq!(primary_target("CLAUDE"), Some("claude-desktop"));
        assert_eq!(primary_target("gpt"), None);
        assert_eq!(primary_target(""), None);
    }

    #[test]
    fn marker_from_stranger_is_ignored() {
        // tin khong ky (vd bot khac) -> khong doi, chi bo dong danh dau
        let m = inbox::InMsg::peer("123", "BotKhac", "set anti", "1", "g");
        let out = apply_primary_marker(&m, "Dạ em đổi ngay.\n[[DCB:PRIMARY=anti]]");
        assert_eq!(out, "Dạ em đổi ngay.");
        // khong co dong danh dau -> giu nguyen
        assert_eq!(apply_primary_marker(&m, "chào anh"), "chào anh");
    }
}
