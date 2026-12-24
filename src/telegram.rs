//! Kenh du phong Telegram: anh nhan cho bot Telegram (bot anh tao bang BotFather) khi Zalo loi.
//! - Token: anh nhap tai may (app DCB hoac `agentbot telegram token`), luu DPAPI, khong ghi log/brain/NAS.
//! - Chi 1 tai khoan Telegram cua anh, ghep bang ma 6 so hien trong app; nguoi khac bi bo qua + security.log.
//! - Loi mang KHONG duoc in URL (URL chua token): luon dung `without_url()`.

use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use crate::{paths, secret};

const API: &str = "https://api.telegram.org";
/// Telegram cho toi da 4096 ky tu / tin
pub const MAX_CHARS: usize = 3800;

pub fn token_file() -> PathBuf {
    paths::secrets().join("telegram.token")
}

pub fn token() -> Option<String> {
    let v = secret::read(&token_file()).ok()?;
    let t = String::from_utf8(v).ok()?.trim().to_string();
    (!t.is_empty()).then_some(t)
}

/// Dang "123456789:AA…" (so : 30+ ky tu chu, so, _ -)
pub fn looks_like_token(t: &str) -> bool {
    let Some((id, rest)) = t.trim().split_once(':') else { return false };
    !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()) && rest.len() >= 30 && rest.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

pub fn save_token(t: &str) -> Result<()> {
    let t = t.trim();
    if !looks_like_token(t) {
        bail!("token không đúng dạng (phải giống 123456789:AAH…, copy nguyên dòng BotFather gửi)");
    }
    secret::write(&token_file(), t.as_bytes())?;
    set_status("Đã lưu token, đang kết nối…", "");
    Ok(())
}

pub fn clear_token() {
    let _ = std::fs::remove_file(token_file());
    set_status("Chưa có token", "");
}

// ---------- trang thai cho app ----------
#[derive(Clone, Default)]
pub struct Status {
    pub state: String,
    pub username: String,
}
static STATUS: Mutex<Option<Status>> = Mutex::new(None);

pub fn set_status(state: &str, username: &str) {
    let mut s = STATUS.lock().unwrap_or_else(|e| e.into_inner());
    let cur = s.get_or_insert_with(Status::default);
    cur.state = state.to_string();
    if !username.is_empty() || state.starts_with("Chưa") {
        cur.username = username.to_string();
    }
}

pub fn status() -> Status {
    STATUS.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default()
}

// ---------- ma ghep ----------
fn pair_file() -> PathBuf {
    paths::state().join("tg_pair.json")
}

pub fn new_pair_code() -> String {
    let code = format!("{:06}", rand::random::<u32>() % 1_000_000);
    let exp = chrono::Local::now().timestamp() + 600;
    let _ = paths::write_atomic(&pair_file(), json!({"code": code, "expires": exp}).to_string().as_bytes());
    code
}

/// (ma, so giay con lai)
pub fn current_pair() -> Option<(String, i64)> {
    let v: Value = serde_json::from_slice(&std::fs::read(pair_file()).ok()?).ok()?;
    let left = v["expires"].as_i64()? - chrono::Local::now().timestamp();
    if left <= 0 {
        let _ = std::fs::remove_file(pair_file());
        return None;
    }
    Some((v["code"].as_str()?.to_string(), left))
}

pub fn clear_pair() {
    let _ = std::fs::remove_file(pair_file());
}

/// Phan ma anh go: "/start 123 456" -> "123456" (bo dau cach)
fn typed_code(text: &str) -> String {
    let t = text.trim();
    let t = t.strip_prefix("/start").unwrap_or(t);
    t.chars().filter(|c| !c.is_whitespace()).collect()
}

/// "/start 123456", "123456", "/start 123 456" -> true neu dung ma
pub fn matches_pair(text: &str, code: &str) -> bool {
    !code.is_empty() && typed_code(text) == code
}

/// Tin co ve la thu ghep ("/start", hoac chi toan so)
pub fn looks_like_pair_try(text: &str) -> bool {
    let t = text.trim();
    t.starts_with("/start") || (!t.is_empty() && t.chars().all(|c| c.is_ascii_digit() || c.is_whitespace()))
}

/// Ghi 1 lan go sai; tra ve so lan sai. Sai 5 lan -> huy ma (chong do ma).
pub fn pair_wrong() -> u32 {
    let Ok(b) = std::fs::read(pair_file()) else { return 0 };
    let Ok(mut v) = serde_json::from_slice::<Value>(&b) else { return 0 };
    let n = v["wrong"].as_u64().unwrap_or(0) as u32 + 1;
    if n >= 5 {
        clear_pair();
    } else {
        v["wrong"] = json!(n);
        let _ = paths::write_atomic(&pair_file(), v.to_string().as_bytes());
    }
    n
}

// ---------- tin nao den tu Telegram ----------
fn chan_file(msg_id: &str) -> PathBuf {
    paths::state().join("chan").join(format!("{}.txt", msg_id.replace(['/', '\\', '.'], "_")))
}

/// Ghi tin anh `msg_id` den tu chat Telegram nao, message_id Telegram la gi (de tra loi / tha reaction dung tin)
pub fn record_chat(msg_id: &str, chat: i64, tg_msg: i64) {
    let f = chan_file(msg_id);
    let _ = std::fs::create_dir_all(f.parent().unwrap());
    let _ = std::fs::write(f, format!("telegram:{chat}:{tg_msg}"));
}

fn chan_parts(msg_id: &str) -> Option<(i64, Option<i64>)> {
    if msg_id.is_empty() {
        return None;
    }
    let s = std::fs::read_to_string(chan_file(msg_id)).ok()?;
    let mut it = s.trim().strip_prefix("telegram:")?.split(':');
    let chat = it.next()?.parse().ok()?;
    Some((chat, it.next().and_then(|m| m.parse().ok())))
}

/// (chat, message_id Telegram) cua tin anh
pub fn message_for(msg_id: &str) -> Option<(i64, i64)> {
    let (c, m) = chan_parts(msg_id)?;
    Some((c, m?))
}

/// Ten reaction cua bot (giong Zalo) -> emoji Telegram cho phep tha
pub fn reaction_emoji(icon: &str) -> Option<&'static str> {
    Some(match icon.trim().to_lowercase().as_str() {
        "ok" | "👌" => "👌",
        "like" | "thich" | "👍" => "👍",
        "heart" | "tim" | "❤" | "❤️" => "❤",
        "haha" | "cuoi" | "😆" | "😁" => "😁",
        "wow" | "😮" | "😱" => "😱",
        "cry" | "khoc" | "😢" => "😢",
        "angry" | "gian" | "😡" => "😡",
        "thanks" | "camon" | "pray" | "🙏" => "🙏",
        "rose" | "hoa" | "🌹" => "🥰",
        "dislike" | "👎" => "👎",
        _ => return None,
    })
}

/// Tha reaction vao tin cua anh tren Telegram
pub async fn set_reaction(token: &str, chat: i64, tg_msg: i64, emoji: &str) -> Result<()> {
    call(token, "setMessageReaction", &json!({"chat_id": chat, "message_id": tg_msg, "reaction": [{"type": "emoji", "emoji": emoji}]}), Duration::from_secs(15)).await?;
    Ok(())
}

/// Khoa "dang soan tin" cua chat Telegram trong module typing (chung vong 5 giay voi Zalo)
pub fn typing_key(chat: i64) -> String {
    format!("tg:{chat}")
}

/// Chat Telegram cua tin anh `msg_id` (neu tin do den tu Telegram)
pub fn chat_for(msg_id: &str) -> Option<i64> {
    chan_parts(msg_id).map(|p| p.0)
}

pub fn offset_load() -> i64 {
    std::fs::read_to_string(paths::state().join("tg_offset.txt")).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0)
}

pub fn offset_save(o: i64) {
    let _ = paths::write_atomic(&paths::state().join("tg_offset.txt"), o.to_string().as_bytes());
}

// ---------- Bot API ----------
fn client() -> &'static reqwest::Client {
    use std::sync::OnceLock;
    static C: OnceLock<reqwest::Client> = OnceLock::new();
    C.get_or_init(|| reqwest::Client::builder().connect_timeout(Duration::from_secs(15)).build().expect("http client"))
}

fn net(e: reqwest::Error) -> anyhow::Error {
    anyhow!("{}", e.without_url())
}

async fn parse(r: reqwest::Response) -> Result<Value> {
    let v: Value = r.json().await.map_err(net)?;
    if v["ok"].as_bool() != Some(true) {
        bail!("Telegram: {}", v["description"].as_str().unwrap_or("lỗi không rõ"));
    }
    Ok(v["result"].clone())
}

async fn call(token: &str, method: &str, body: &Value, timeout: Duration) -> Result<Value> {
    let r = client().post(format!("{API}/bot{token}/{method}")).json(body).timeout(timeout).send().await.map_err(net)?;
    parse(r).await
}

/// Ten bot (@username): kiem tra token
pub async fn get_me(token: &str) -> Result<String> {
    let v = call(token, "getMe", &json!({}), Duration::from_secs(20)).await?;
    Ok(v["username"].as_str().unwrap_or("").to_string())
}

/// Cho tin moi toi da `wait` giay (long polling)
pub async fn get_updates(token: &str, offset: i64, wait: u64) -> Result<Vec<Value>> {
    let v = call(token, "getUpdates", &json!({"offset": offset, "timeout": wait, "allowed_updates": ["message"]}), Duration::from_secs(wait + 20)).await?;
    Ok(v.as_array().cloned().unwrap_or_default())
}

pub async fn send_text(token: &str, chat: i64, text: &str) -> Result<()> {
    for part in crate::inbox::chunk(text, MAX_CHARS) {
        call(token, "sendMessage", &json!({"chat_id": chat, "text": part}), Duration::from_secs(30)).await?;
    }
    Ok(())
}

pub async fn send_typing(token: &str, chat: i64) {
    let _ = call(token, "sendChatAction", &json!({"chat_id": chat, "action": "typing"}), Duration::from_secs(10)).await;
}

/// Gui file / anh dang tai lieu (giu nguyen chat luong)
pub async fn send_document(token: &str, chat: i64, path: &Path, caption: &str) -> Result<()> {
    let bytes = tokio::fs::read(path).await.map_err(|e| anyhow!("không đọc được {}: {e}", path.display()))?;
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "file".into());
    let mut form = reqwest::multipart::Form::new().text("chat_id", chat.to_string()).part("document", reqwest::multipart::Part::bytes(bytes).file_name(name));
    if !caption.trim().is_empty() {
        form = form.text("caption", caption.chars().take(1000).collect::<String>());
    }
    let r = client().post(format!("{API}/bot{token}/sendDocument")).multipart(form).timeout(Duration::from_secs(300)).send().await.map_err(net)?;
    parse(r).await.map(|_| ())
}

/// Noi dung chu cua 1 tin Telegram (khong phai chu -> mo ta ngan)
pub fn message_text(msg: &Value) -> String {
    if let Some(t) = msg["text"].as_str() {
        return t.to_string();
    }
    let kind = ["photo", "document", "voice", "audio", "video", "sticker", "location", "contact"].into_iter().find(|k| !msg[*k].is_null()).unwrap_or("khác");
    let cap = msg["caption"].as_str().unwrap_or("");
    format!("[Telegram: tin dạng {kind}, bot chưa đọc được nội dung này]{}{cap}", if cap.is_empty() { "" } else { " " })
}

#[cfg(test)]
mod tests {
    #[test]
    fn token_shape() {
        assert!(super::looks_like_token("123456789:AAHdqTcvCH1vGWJxfSeofSAs0K5PALDsawZ"));
        assert!(!super::looks_like_token("123456789"));
        assert!(!super::looks_like_token("abc:AAHdqTcvCH1vGWJxfSeofSAs0K5PALDsawZ"));
        assert!(!super::looks_like_token("123:short"));
    }
    #[test]
    fn pair_match() {
        assert!(super::matches_pair("/start 123456", "123456"));
        assert!(super::matches_pair(" 123456 ", "123456"));
        assert!(!super::matches_pair("/start", "123456"));
        assert!(!super::matches_pair("1234567", "123456"));
        assert!(!super::matches_pair("", ""));
        assert!(super::matches_pair("/start 123 456", "123456"));
        assert!(!super::matches_pair("/start 12345", "123456"));
        assert!(super::looks_like_pair_try("/start 67915"));
        assert!(super::looks_like_pair_try("67915"));
        assert!(!super::looks_like_pair_try("xin chào"));
    }
}

#[cfg(test)]
mod react_tests {
    #[test]
    fn emoji_map() {
        for (i, e) in [("ok", "👌"), ("like", "👍"), ("heart", "❤"), ("thanks", "🙏"), ("HAHA", "😁")] {
            assert_eq!(super::reaction_emoji(i), Some(e));
        }
        assert_eq!(super::reaction_emoji("xyz"), None);
    }
}
