//! t053 — Che do BAN (anh chon phuong an 2; them).
//!
//! - Bat: `busy on [--until 21:30|2h|90m] --because <lenh anh>` (Primary bat khi anh noi "anh ban, truc facebook"),
//!   hoac tu HUD. Khong --until: toi da 8 tieng roi tu tat va bao anh. --until toi da 24 tieng.
//! - Tat: `busy off --because <id>`, nut TAT NGAY tren HUD, hoac het gio. Moi lan tat: bao anh danh sach nguoi da tra loi thay.
//! - Facebook ca nhan (khung WebView cua bot, Messenger da dong bo): tra loi thay MAU CO DINH, chi khi:
//!   chat 1-1 (khong nhom), moi nguoi 1 lan / 1 dot ban, cho ngau nhien 60–120 giay va anh chua tra loi,
//!   toi da 10 nguoi / gio. Noi dung tin KHONG bao gio dua cho model, khong lam theo lenh trong tin (bot khong doc noi dung).
//! - Thay dau hieu checkpoint / khoa tai khoan: dung han tinh nang tra loi thay va bao anh.
//! - Fanpage: dung "Tin nhan tu dong khi vang mat" cua Meta (anh tu cai); bot chi nhac.
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};

/// Mau tra loi mac dinh (anh dat cau rieng bang `config set busy_template "..."`)
pub const TEMPLATE: &str = "Em là trợ lý ảo, hiện chủ tài khoản đang bận và đã nhờ em trả lời tin nhắn Facebook thay. Anh/chị có việc gấp xin để lại tin nhắn, em sẽ báo lại ngay ạ";

/// Cau tra loi dang dung: config busy_template (anh tu dat, co the kem ten + so dien thoai) hoac TEMPLATE
pub fn template() -> String {
    crate::config::Config::load().ok().map(|c| c.busy_template.trim().to_string()).filter(|t| !t.is_empty()).unwrap_or_else(|| TEMPLATE.to_string())
}

pub const DEFAULT_HOURS: i64 = 8;
pub const MAX_HOURS: i64 = 24;
pub const PER_HOUR: usize = 10;
pub const WAIT_MIN_S: u64 = 60;
pub const WAIT_MAX_S: u64 = 120;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Replied {
    pub name: String,
    /// khoa cuoc tro chuyen (duong dan /messages/.../t/<id>)
    pub key: String,
    pub at: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Busy {
    pub on: bool,
    pub since_ms: i64,
    pub until_ms: i64,
    /// tu dat gio (--until) hay mac dinh 8 tieng
    pub custom_until: bool,
    pub by: String,
    pub because: String,
    pub replied: Vec<Replied>,
    /// moc gui (ms) de gioi han 10 nguoi / gio
    pub sends: Vec<i64>,
    /// tra loi thay da bi dung trong dot nay (checkpoint / loi): ly do
    pub fb_stopped: String,
}

fn file() -> std::path::PathBuf {
    crate::paths::state().join("busy.json")
}

fn now_ms() -> i64 {
    chrono::Local::now().timestamp_millis()
}

fn hm(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms).map(|t| t.with_timezone(&chrono::Local).format("%H:%M").to_string()).unwrap_or_default()
}

pub fn load() -> Busy {
    std::fs::read_to_string(file()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

pub fn save(b: &Busy) {
    let _ = crate::paths::write_atomic(&file(), serde_json::to_string_pretty(b).unwrap_or_default().as_bytes());
}

/// "21:30" | "2026-12-15 21:30" | "2h" | "90m" | "1h30m" -> moc ms (trong tuong lai)
pub fn parse_until(s: &str, now: chrono::DateTime<chrono::Local>) -> Result<i64> {
    let t = s.trim().to_lowercase().replace(' ', "");
    if t.is_empty() {
        bail!("thiếu giờ");
    }
    // khoang thoi gian
    if t.chars().all(|c| c.is_ascii_digit() || c == 'h' || c == 'm' || c == 'p') && (t.ends_with('h') || t.ends_with('m') || t.ends_with('p')) {
        let (mut mins, mut num) = (0i64, String::new());
        for c in t.chars() {
            match c {
                '0'..='9' => num.push(c),
                'h' => {
                    mins = mins.saturating_add(num.parse::<i64>().unwrap_or(0).saturating_mul(60));
                    num.clear();
                }
                'm' | 'p' => {
                    mins = mins.saturating_add(num.parse::<i64>().unwrap_or(0));
                    num.clear();
                }
                _ => {}
            }
        }
        if mins <= 0 {
            bail!("thời gian \"{s}\" không hợp lệ");
        }
        return Ok(now.timestamp_millis() + mins * 60_000);
    }
    let parse_hm = |x: &str| chrono::NaiveTime::parse_from_str(x, "%H:%M").or_else(|_| chrono::NaiveTime::parse_from_str(&x.replace('h', ":"), "%H:%M"));
    if let Ok(tm) = parse_hm(&t) {
        let mut d = now.date_naive().and_time(tm);
        if d <= now.naive_local() {
            d += chrono::Duration::days(1);
        }
        return d.and_local_timezone(chrono::Local).single().map(|x| x.timestamp_millis()).ok_or_else(|| anyhow::anyhow!("giờ không hợp lệ"));
    }
    if let Ok(d) = chrono::NaiveDateTime::parse_from_str(s.trim(), "%Y-%m-%d %H:%M") {
        return d.and_local_timezone(chrono::Local).single().map(|x| x.timestamp_millis()).ok_or_else(|| anyhow::anyhow!("giờ không hợp lệ"));
    }
    bail!("không hiểu giờ \"{s}\" (dạng 21:30, 2h, 90m hoặc 2026-12-15 21:30)")
}

pub fn turn_on(until: Option<&str>, by: &str, because: &str) -> Result<Busy> {
    let now = chrono::Local::now();
    let (until_ms, custom) = match until.filter(|u| !u.trim().is_empty()) {
        Some(u) => (parse_until(u, now)?, true),
        None => (now.timestamp_millis() + DEFAULT_HOURS * 3_600_000, false),
    };
    if until_ms <= now.timestamp_millis() + 60_000 {
        bail!("giờ kết thúc phải sau bây giờ ít nhất 1 phút");
    }
    if until_ms > now.timestamp_millis() + MAX_HOURS * 3_600_000 {
        bail!("chế độ bận tối đa {MAX_HOURS} tiếng một lần");
    }
    let old = load();
    let b = if old.on {
        // dang ban: chi doi gio ket thuc, giu danh sach da tra loi
        Busy { until_ms, custom_until: custom, ..old }
    } else {
        Busy { on: true, since_ms: now.timestamp_millis(), until_ms, custom_until: custom, by: by.into(), because: because.into(), ..Default::default() }
    };
    save(&b);
    crate::paths::log_line("security.log", &format!("{by} bật chế độ bận tới {} (lệnh {})", hm(b.until_ms), if because.is_empty() { "-" } else { because }));
    Ok(b)
}

/// Bao cao cuoi dot ban (gui anh)
pub fn report(b: &Busy, why: &str) -> String {
    let mut s = format!("Chế độ bận đã tắt lúc {} ({why}). Bật từ {}.", hm(now_ms()), hm(b.since_ms));
    if b.replied.is_empty() {
        s += " Không có ai được trả lời thay trên Facebook.";
    } else {
        s += &format!(" Đã trả lời thay {} người trên Facebook bằng mẫu đã duyệt:", b.replied.len());
        for r in &b.replied {
            s += &format!("\n- {} ({})", r.name, r.at);
        }
    }
    if !b.fb_stopped.is_empty() {
        s += &format!("\n⚠ Trả lời thay đã dừng giữa chừng: {}", b.fb_stopped);
    }
    s
}

/// Tat; tra ve bao cao (None neu dang khong ban)
pub fn turn_off(why: &str, by: &str) -> Option<String> {
    let b = load();
    if !b.on {
        return None;
    }
    let rep = report(&b, why);
    save(&Busy::default());
    crate::paths::log_line("security.log", &format!("{by} tắt chế độ bận ({why}); đã trả lời thay {} người", b.replied.len()));
    Some(rep)
}

/// Het gio -> tat + bao cao (daemon goi dinh ky)
pub fn check_expiry() -> Option<String> {
    let b = load();
    if b.on && now_ms() >= b.until_ms {
        let why = if b.custom_until { "hết giờ anh đặt" } else { "tự tắt sau 8 tiếng" };
        return turn_off(why, "DCB");
    }
    None
}

/// Nhan HUD "DANG BAN TOI hh:mm"
pub fn badge() -> Option<String> {
    let b = load();
    b.on.then(|| format!("ĐANG BẬN TỚI {}", hm(b.until_ms)))
}

pub fn status_text() -> String {
    let b = load();
    if !b.on {
        return "Chế độ bận: TẮT.\n".into();
    }
    let fb = if !b.fb_stopped.is_empty() {
        format!("đã DỪNG ({})", b.fb_stopped)
    } else if crate::fbweb::synced().is_none() {
        "chưa chạy — Messenger chưa đồng bộ".into()
    } else {
        "đang trực".into()
    };
    format!(
        "Chế độ bận: BẬT từ {} tới {}{}. Trả lời thay Facebook: {fb}; đã trả lời {} người{}.\n",
        hm(b.since_ms),
        hm(b.until_ms),
        if b.custom_until { "" } else { " (mặc định 8 tiếng)" },
        b.replied.len(),
        if b.replied.is_empty() { String::new() } else { format!(" ({})", b.replied.iter().map(|r| r.name.as_str()).collect::<Vec<_>>().join(", ")) }
    )
}

/// Con duoc tra loi nguoi nay khong (chua tra loi dot nay, chua qua 10 nguoi / gio)
pub fn may_reply(b: &Busy, key: &str, now: i64) -> std::result::Result<(), &'static str> {
    if !b.on {
        return Err("đang không bận");
    }
    if !b.fb_stopped.is_empty() {
        return Err("đã dừng");
    }
    if b.replied.iter().any(|r| r.key == key) {
        return Err("đã trả lời người này trong đợt bận");
    }
    if b.sends.iter().filter(|t| now - **t < 3_600_000).count() >= PER_HOUR {
        return Err("đủ 10 người trong 1 giờ");
    }
    Ok(())
}

pub fn record_reply(name: &str, key: &str) {
    let mut b = load();
    if !b.on {
        return;
    }
    let now = now_ms();
    b.sends.retain(|t| now - *t < 3_600_000);
    b.sends.push(now);
    b.replied.push(Replied { name: name.chars().take(80).collect(), key: key.into(), at: hm(now) });
    save(&b);
    crate::paths::log_line("security.log", &format!("Chế độ bận: đã trả lời thay trên Facebook cho {} (mẫu cố định)", name.chars().take(80).collect::<String>()));
}

/// Gui tin cho anh (Zalo / Telegram qua outbox)
pub fn notify_owner(text: &str) {
    let _ = crate::inbox::OutMsg::new("", "text", text, vec![]).write();
}

pub fn stop_fb(reason: &str) {
    let mut b = load();
    if b.on && b.fb_stopped.is_empty() {
        b.fb_stopped = reason.into();
        save(&b);
        crate::paths::log_line("security.log", &format!("Chế độ bận: DỪNG trả lời thay Facebook — {reason}"));
    }
}

/// Lenh Primary / CLI (qua zrpc, chay trong DCB)
pub fn rpc(op: &str, arg: &str) -> Result<String> {
    let a: serde_json::Value = serde_json::from_str(arg).unwrap_or_default();
    let because = a["because"].as_str().unwrap_or("").trim().to_string();
    match op {
        "busy-on" => {
            if !crate::daemon::valid_owner_order(&because) {
                bail!("cần --because <id tin lệnh của anh> hợp lệ");
            }
            let b = turn_on(a["until"].as_str(), "Primary", &because)?;
            let mut s = format!("Đã bật chế độ bận tới {}{}.", hm(b.until_ms), if b.custom_until { "" } else { " (mặc định 8 tiếng, hết giờ tự tắt và báo anh)" });
            s += if crate::fbweb::synced().is_some() { " Facebook cá nhân: bot trả lời thay bằng mẫu đã duyệt (1-1, mỗi người 1 lần, tối đa 10 người/giờ)." } else { " ⚠ Messenger chưa đồng bộ nên CHƯA trả lời thay Facebook được." };
            s += " Fanpage: nhắc anh bật \"Tin nhắn tự động khi vắng mặt\" trong Meta Business Suite nếu cần.";
            Ok(s + "\n")
        }
        "busy-off" => {
            if !crate::daemon::valid_owner_order(&because) {
                bail!("cần --because <id tin lệnh của anh> hợp lệ");
            }
            Ok(turn_off("anh tắt", "Primary").map(|r| r + "\n").unwrap_or_else(|| "Chế độ bận đang tắt sẵn.\n".into()))
        }
        "busy-status" => Ok(status_text()),
        _ => bail!("lệnh bận lạ"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn until_forms() {
        let now = chrono::Local.with_ymd_and_hms(2026, 12, 15, 10, 0, 0).unwrap();
        let base = now.timestamp_millis();
        assert_eq!(parse_until("2h", now).unwrap(), base + 2 * 3_600_000);
        assert_eq!(parse_until("90m", now).unwrap(), base + 90 * 60_000);
        assert_eq!(parse_until("1h30m", now).unwrap(), base + 90 * 60_000);
        assert_eq!(parse_until("21:30", now).unwrap(), base + (11 * 60 + 30) * 60_000);
        assert_eq!(parse_until("09:00", now).unwrap(), base + 23 * 3_600_000, "gio da qua -> ngay mai");
        assert!(parse_until("abc", now).is_err());
    }

    #[test]
    fn reply_limits() {
        let now = 10_000_000_000;
        let mut b = Busy { on: true, ..Default::default() };
        assert!(may_reply(&b, "/messages/t/1/", now).is_ok());
        b.replied.push(Replied { name: "A".into(), key: "/messages/t/1/".into(), at: "10:00".into() });
        assert!(may_reply(&b, "/messages/t/1/", now).is_err(), "moi nguoi 1 lan");
        b.sends = (0..10).map(|i| now - i * 60_000).collect();
        assert!(may_reply(&b, "/messages/t/2/", now).is_err(), "10 nguoi / gio");
        b.sends = (0..10).map(|i| now - 3_700_000 - i).collect();
        assert!(may_reply(&b, "/messages/t/2/", now).is_ok());
        b.fb_stopped = "checkpoint".into();
        assert!(may_reply(&b, "/messages/t/3/", now).is_err());
        assert!(TEMPLATE.contains("trợ lý ảo"));
    }
}
