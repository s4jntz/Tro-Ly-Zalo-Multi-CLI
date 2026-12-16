//! Hop thu giua daemon va Primary.
//! - inbox: tin cua chu bot, co chu ky HMAC-SHA256 (khoa DPAPI). Primary chi tin tin co chu ky dung.
//! - outbox: tra loi / cau hoi danh so cua Primary, daemon gui qua Zalo.

use anyhow::Result;
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::path::PathBuf;

use crate::paths;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct InMsg {
    pub id: String,
    pub from_uid: String,
    #[serde(default)]
    pub from_name: String,
    pub text: String,
    /// thoi diem nhan (ms)
    pub ts: i64,
    pub sig: String,
    /// tin anh tag bot trong group: id + ten group (tra loi se vao group do)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_name: Option<String>,
    /// kenh anh nhan: None = Zalo, Some("telegram")
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct OutMsg {
    #[serde(default)]
    pub reply_to: String,
    /// "text" | "ask"
    #[serde(rename = "type")]
    pub kind: String,
    pub text: String,
    #[serde(default)]
    pub options: Vec<String>,
    pub ts: String,
    /// Gui cho NGUOI KHAC trong danh ba nick bot (uid hoac ten). Trong = gui anh.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub to_contact: String,
    /// id tin (da ky) cua anh ra lenh gui. Bat buoc khi to_contact khac rong.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub because: String,
    /// tra loi co trich dan tin goc (reply_to)
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub quote: bool,
    /// Tag that thanh vien group (anh ra lenh): [(uid, ten hien thi)]. Co thi khong tu tag anh.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mentions: Vec<(String, String)>,
}

fn mac(key: &[u8; 32], id: &str, from: &str, text: &str, group: Option<&str>, channel: Option<&str>) -> String {
    let mut m = <Hmac<Sha256> as Mac>::new_from_slice(key).expect("hmac key");
    m.update(format!("{id}|{from}|{text}").as_bytes());
    if let Some(g) = group {
        m.update(format!("|g:{g}").as_bytes());
    }
    if let Some(c) = channel {
        m.update(format!("|c:{c}").as_bytes());
    }
    hex::encode(m.finalize().into_bytes())
}

pub fn hmac_key() -> Result<[u8; 32]> {
    crate::secret::key32("hmac")
}

pub fn new_id() -> String {
    format!("m{}{:03}", chrono::Local::now().format("%Y%m%d%H%M%S%3f"), rand::random::<u16>() % 1000)
}

/// Che chuoi giong key / token trong tin den (anh lo dan key vao chat): khong luu, khong de ai doc / dung lai
pub fn redact_keys(t: &str) -> String {
    use std::sync::OnceLock;
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        regex::Regex::new(r"AIza[0-9A-Za-z_\-]{30,}|\b\d{8,10}:[A-Za-z0-9_\-]{30,}|\bsk-(?:ant-)?[A-Za-z0-9_\-]{20,}|\bya29\.[0-9A-Za-z_\-]{20,}|\bAQ\.[0-9A-Za-z_\-]{30,}").unwrap()
    });
    re.replace_all(t, "[đã che key]").into_owned()
}
/// Che moi chuoi trong 1 gia tri JSON
pub fn redact_value(v: &mut serde_json::Value) {
    match v {
        serde_json::Value::String(s) => {
            let r = redact_keys(s);
            if r != *s {
                *s = r;
            }
        }
        serde_json::Value::Array(a) => a.iter_mut().for_each(redact_value),
        serde_json::Value::Object(m) => m.values_mut().for_each(redact_value),
        _ => {}
    }
}

impl InMsg {
    pub fn signed(key: &[u8; 32], from_uid: &str, from_name: &str, text: &str) -> Self {
        let text = &redact_keys(text);
        let id = new_id();
        let sig = mac(key, &id, from_uid, text, None, None);
        Self { id, from_uid: from_uid.into(), from_name: from_name.into(), text: text.into(), ts: chrono::Local::now().timestamp_millis(), sig, group_id: None, group_name: None, channel: None }
    }
    /// Tin anh nhan qua kenh khac Zalo (vd "telegram"); from_uid van la UID Zalo cua anh (danh tinh chu bot)
    pub fn signed_channel(key: &[u8; 32], from_uid: &str, from_name: &str, text: &str, channel: &str) -> Self {
        let text = &redact_keys(text);
        let id = new_id();
        let sig = mac(key, &id, from_uid, text, None, Some(channel));
        Self { id, from_uid: from_uid.into(), from_name: from_name.into(), text: text.into(), ts: chrono::Local::now().timestamp_millis(), sig, group_id: None, group_name: None, channel: Some(channel.into()) }
    }
    pub fn signed_group(key: &[u8; 32], from_uid: &str, from_name: &str, text: &str, group_id: &str, group_name: &str) -> Self {
        let text = &redact_keys(text);
        let id = new_id();
        let sig = mac(key, &id, from_uid, text, Some(group_id), None);
        Self {
            id,
            from_uid: from_uid.into(),
            from_name: from_name.into(),
            text: text.into(),
            ts: chrono::Local::now().timestamp_millis(),
            sig,
            group_id: Some(group_id.into()),
            group_name: Some(group_name.into()),
            channel: None,
        }
    }
    pub fn sig_ok(&self, key: &[u8; 32]) -> bool {
        // so sanh thoi gian hang so
        let calc = mac(key, &self.id, &self.from_uid, &self.text, self.group_id.as_deref(), self.channel.as_deref());
        calc.len() == self.sig.len() && calc.bytes().zip(self.sig.bytes()).fold(0u8, |a, (x, y)| a | (x ^ y)) == 0
    }
    pub fn write(&self) -> Result<PathBuf> {
        let p = paths::inbox().join(format!("{}.json", self.id));
        paths::write_atomic(&p, &serde_json::to_vec_pretty(self)?)?;
        Ok(p)
    }
}

/// Tin trong inbox, cu nhat truoc.
pub fn pending() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(paths::inbox())
        .map(|it| it.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect())
        .unwrap_or_default();
    v.sort();
    v
}

/// Kenh cua tin co id (vd "telegram", "hud"); None = Zalo hoac khong tim thay
pub fn channel_of(id: &str) -> Option<String> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
        return None;
    }
    [paths::inbox(), paths::inbox_processed(), paths::inbox_fallback()]
        .iter()
        .map(|d| d.join(format!("{id}.json")))
        .find(|p| p.exists())
        .and_then(|p| read_in(&p).ok())
        .and_then(|m| m.channel)
}

pub fn read_in(p: &std::path::Path) -> Result<InMsg> {
    Ok(serde_json::from_slice(&std::fs::read(p)?)?)
}

/// Doi ten file sang thu muc khac. Tra false neu tien trinh khac da lay truoc (chong tranh chap).
pub fn claim(p: &std::path::Path, dir: &std::path::Path) -> Option<PathBuf> {
    let dest = dir.join(p.file_name()?);
    std::fs::create_dir_all(dir).ok()?;
    std::fs::rename(p, &dest).ok().map(|_| dest)
}

impl OutMsg {
    pub fn new(reply_to: &str, kind: &str, text: &str, options: Vec<String>) -> Self {
        Self { reply_to: reply_to.into(), kind: kind.into(), text: text.into(), options, ts: chrono::Local::now().to_rfc3339(), to_contact: String::new(), because: String::new(), quote: false, mentions: vec![] }
    }
    /// Noi dung that gui qua Zalo. Cau hoi: "Anh chon phuong an nao\n\n1. ...\n2. ..."
    pub fn render(&self) -> String {
        plain_text(&self.render_raw())
    }
    fn render_raw(&self) -> String {
        if self.kind == "ask" && !self.options.is_empty() {
            let mut s = self.text.trim_end().to_string();
            s.push_str("\n\n");
            for (i, o) in self.options.iter().enumerate() {
                s.push_str(&format!("{}. {}\n", i + 1, o.trim()));
            }
            s.trim_end().to_string()
        } else {
            self.text.clone()
        }
    }
    pub fn write(&self) -> Result<PathBuf> {
        let name = format!("{}-{:04}.json", chrono::Local::now().format("%Y%m%d-%H%M%S-%3f"), rand::random::<u16>() % 10000);
        let p = paths::outbox().join(name);
        paths::write_atomic(&p, &serde_json::to_vec_pretty(self)?)?;
        Ok(p)
    }
}

/// Zalo khong hien Markdown/LaTeX: bo **, __, `, $...$, tieu de #, giu noi dung.
pub fn plain_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for line in s.lines() {
        let l = line.trim_start_matches(|c| c == '#').trim_start();
        let l = if line.starts_with('#') { l } else { line };
        let l = l.replace("**", "").replace("__", "").replace('`', "");
        let l = l.strip_prefix("* ").map(|r| format!("- {r}")).unwrap_or(l);
        // LaTeX: $...$ -> noi dung, \times -> x, \approx -> ~
        // chi bo cap $...$ khi ben trong la cong thuc (co \\ ^ { _), giu nguyen "$100"
        let mut t = String::new();
        let mut rest = l.as_str();
        while let Some(i) = rest.find('$') {
            let after = &rest[i + 1..];
            match after.find('$') {
                Some(j) if after[..j].contains(|c| c == '\\' || c == '^' || c == '{' || c == '_') => {
                    t.push_str(&rest[..i]);
                    t.push_str(&after[..j]);
                    rest = &after[j + 1..];
                }
                _ => {
                    t.push_str(&rest[..=i]);
                    rest = after;
                }
            }
        }
        t.push_str(rest);
        let t = t.replace("\\times", "×").replace("\\approx", "≈").replace("\\frac", "").replace("\\cdot", "·").replace("\\le", "≤").replace("\\ge", "≥");
        out.push_str(&t);
        out.push('\n');
    }
    out.trim_end().to_string()
}

pub fn outbox_pending() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(paths::outbox())
        .map(|it| it.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect())
        .unwrap_or_default();
    v.sort();
    v
}

/// Cat tin dai thanh cac doan <= max ky tu, uu tien cat o cuoi dong / cuoi cau.
pub fn chunk(text: &str, max: usize) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max {
        return vec![text.to_string()];
    }
    let mut out = vec![];
    let mut start = 0;
    while start < chars.len() {
        let mut end = (start + max).min(chars.len());
        if end < chars.len() {
            let window = &chars[start..end];
            let cut = window.iter().rposition(|c| *c == '\n').filter(|i| *i > max / 2).or_else(|| window.iter().rposition(|c| *c == ' ').filter(|i| *i > max / 2));
            if let Some(i) = cut {
                end = start + i + 1;
            }
        }
        out.push(chars[start..end].iter().collect::<String>().trim().to_string());
        start = end;
    }
    out.retain(|s| !s.is_empty());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sign_verify() {
        let k = [7u8; 32];
        let m = InMsg::signed(&k, "123", "A", "xin chao");
        assert!(m.sig_ok(&k));
        let mut f = m.clone();
        f.text = "xoa het".into();
        assert!(!f.sig_ok(&k));
        let mut g = m.clone();
        g.from_uid = "999".into();
        assert!(!g.sig_ok(&k));
    }
    #[test]
    fn ask_render() {
        let o = OutMsg::new("x", "ask", "Anh chọn phương án nào", vec!["Ổ F".into(), "Ổ G".into()]);
        assert_eq!(o.render(), "Anh chọn phương án nào\n\n1. Ổ F\n2. Ổ G");
    }
    #[test]
    fn plain() {
        assert_eq!(plain_text("**37,78°C** anh ($(100 - 32) \\times 5 / 9 \\approx 37,78$)"), "37,78°C anh ((100 - 32) × 5 / 9 ≈ 37,78)");
        assert_eq!(plain_text("Giá $100 và $200"), "Giá $100 và $200");
        assert_eq!(plain_text("## Kết quả\n* ý một\n`code`"), "Kết quả\n- ý một\ncode");
    }
    #[test]
    fn chunking() {
        let t = "dòng một\n".repeat(400);
        let parts = chunk(&t, 2000);
        assert!(parts.len() >= 2);
        assert!(parts.iter().all(|p| p.chars().count() <= 2000));
        assert_eq!(parts.concat().replace('\n', ""), t.replace('\n', ""));
    }
}

#[cfg(test)]
mod redact_tests {
    #[test]
    fn keys_hidden() {
        let k = format!("AIza{}", "x1Y2".repeat(9));
        let t = format!("key đây {k} nhé");
        assert_eq!(super::redact_keys(&t), "key đây [đã che key] nhé");
        assert_eq!(super::redact_keys("123456789:AAH-abcdefghijklmnopqrstuvwxyz12345"), "[đã che key]");
        assert_eq!(super::redact_keys("gọi anh lúc 8:30 nhé, mã đơn 12345"), "gọi anh lúc 8:30 nhé, mã đơn 12345");
    }
}

#[cfg(test)]
mod channel_tests {
    #[test]
    fn channel_is_signed() {
        let k = [7u8; 32];
        let m = super::InMsg::signed_channel(&k, "OWNER", "Anh", "xin chào", "telegram");
        assert!(m.sig_ok(&k));
        let mut t = m.clone();
        t.channel = None;
        assert!(!t.sig_ok(&k), "bỏ kênh phải làm hỏng chữ ký");
        let z = super::InMsg::signed(&k, "OWNER", "Anh", "xin chào");
        assert!(z.sig_ok(&k) && z.channel.is_none());
    }

    /// Tin Telegram di dung duong that: ghi ra JSON (nhu daemon) -> doc lai (nhu wait) -> chu ky dung, con kenh
    #[test]
    fn telegram_roundtrip_json() {
        let k = [9u8; 32];
        let m = super::InMsg::signed_channel(&k, "1000000000000000001", "Nguyễn Văn An", "Thử Telegram: có dấu, \"ngoặc\" và\nxuống dòng", "telegram");
        let raw = serde_json::to_vec_pretty(&m).unwrap();
        let back: super::InMsg = serde_json::from_slice(&raw).unwrap();
        assert_eq!(back.channel.as_deref(), Some("telegram"));
        assert!(back.sig_ok(&k), "tin Telegram đọc lại phải đúng chữ ký");
        // ban wait cu (khong biet truong channel) se bo truong nay -> sai chu ky: day la loi 09:11 ngay 14/12
        let mut v: serde_json::Value = serde_json::from_slice(&raw).unwrap();
        v.as_object_mut().unwrap().remove("channel");
        let old: super::InMsg = serde_json::from_value(v).unwrap();
        assert!(!old.sig_ok(&k));
        // tin Zalo thuong: khong co truong channel trong file
        let z = super::InMsg::signed(&k, "1000000000000000001", "Nguyễn Văn An", "zalo");
        let zr = serde_json::to_string(&z).unwrap();
        assert!(!zr.contains("channel"));
        assert!(serde_json::from_str::<super::InMsg>(&zr).unwrap().sig_ok(&k));
    }

    /// Kiem tra 1 file tin that: AGENTBOT_CHECK_MSG=<duong dan> cargo test -- --ignored check_real_msg
    #[test]
    #[ignore]
    fn check_real_msg() {
        let p = std::env::var("AGENTBOT_CHECK_MSG").expect("AGENTBOT_CHECK_MSG");
        let m = super::read_in(std::path::Path::new(&p)).unwrap();
        let k = super::hmac_key().unwrap();
        assert!(m.sig_ok(&k), "chữ ký sai");
        println!("chu ky dung, kenh = {:?}", m.channel);
    }
}

#[cfg(test)]
mod hud_tests {
    /// Tao hoi thoai HUD mau trong sandbox (AGENTBOT_HOME o scratchpad) de xem truoc o ra lenh
    #[test]
    #[ignore]
    fn sandbox_hud_chat() {
        assert!(std::env::var("AGENTBOT_HOME").unwrap_or_default().contains("scratchpad"));
        let cfg = crate::config::Config::load().unwrap();
        let owner = cfg.owner_uid.clone().unwrap();
        let key = super::hmac_key().unwrap();
        let m = super::InMsg::signed_channel(&key, &owner, "Anh Test", "Kiểm tra giúp anh ổ D còn trống bao nhiêu", "hud");
        let p = m.write().unwrap();
        assert_eq!(super::channel_of(&m.id).as_deref(), Some("hud"));
        std::fs::create_dir_all(crate::paths::inbox_processed()).unwrap();
        std::fs::rename(&p, crate::paths::inbox_processed().join(p.file_name().unwrap())).unwrap();
        assert_eq!(super::channel_of(&m.id).as_deref(), Some("hud"));
        let o = serde_json::json!({"reply_to": m.id, "type": "text", "text": "Ổ D còn trống 412 GB / 931 GB (44%). Ổ Z (NAS) còn 2.1 TB.", "options": [], "ts": "x"});
        std::fs::create_dir_all(crate::paths::outbox_sent()).unwrap();
        std::fs::write(crate::paths::outbox_sent().join(format!("HUD-{}-r.json", m.id)), serde_json::to_vec(&o).unwrap()).unwrap();
        // tin Zalo thuong: khong phai HUD
        let z = super::InMsg::signed(&key, &owner, "Anh Test", "tin zalo");
        assert_eq!(super::channel_of(&z.id), None);
        let m2 = super::InMsg::signed_channel(&key, &owner, "Anh Test", "Nhắc anh 9h tối nay gọi điện cho mẹ", "hud");
        m2.write().unwrap();
        println!("hud ok {} {}", m.id, m2.id);
    }
}
