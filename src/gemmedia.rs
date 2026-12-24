//! t110 — xem video / nghe âm thanh THẬT bằng Gemini web trong khung ẩn của DCB (online, không cài model về máy).
//! Lệnh anh 19/12: 18:36 (xem/nghe thật), 18:38 (làm mọi thứ online).
//!
//! CLI (agentbot.exe gemini-video / gemini-audio) chuẩn bị file: tải link (yt-dlp/Zalo) vào thư mục tạm, cắt đoạn
//! --from/--to, âm thanh → mp4 hình tĩnh (Gemini web chỉ có ô nhận ảnh/video), video quá nặng → 480p.
//! Rồi gửi zrpc "gem-media" → `rpc` (trong DCB): trang Gemini mới + trò chuyện tạm thời → gắn file bằng DevTools →
//! gõ câu hỏi → Gửi → (hộp "Lời nhắc" xác nhận quyền nội dung: chỉ bấm Đồng ý khi anh đã cho phép) → đọc câu trả lời.
use crate::gemimage::{attach_with, fatal, fresh, js, type_prompt, FATAL};
use crate::gemweb;
use anyhow::{anyhow, bail, Result};
use serde::Deserialize;
use serde_json::Value;
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[derive(Deserialize, Default)]
pub struct Args {
    /// file đã chuẩn bị (đường dẫn tuyệt đối, mp4/webm/mov...)
    pub file: String,
    pub prompt: String,
    /// anh đã cho phép bấm Đồng ý hộp nhắc (CLI đã kiểm --because là tin anh)
    #[serde(default)]
    pub accept: bool,
    #[serde(default)]
    pub because: String,
}

pub const MAX_BYTES: u64 = 2000 * 1024 * 1024;

const RULES: &str = "Trả lời bằng tiếng Việt. Mốc thời gian ghi dạng [mm:ss] tính từ đầu tệp. Chỉ nêu những gì thật sự thấy hoặc nghe được trong tệp; chỗ nào không chắc thì ghi rõ là không chắc. Nếu không xem/nghe được tệp thì nói thẳng, không đoán.";

pub const ASK_VIDEO: &str = "Xem kỹ video này (cả hình và tiếng). Liệt kê theo thứ tự thời gian mọi thứ xuất hiện hoặc thay đổi đáng chú ý: người, con vật, đồ vật, chữ trên màn hình, giao diện/menu/chỉ số (nếu là quay màn hình). Mỗi dòng: [mm:ss] mô tả ngắn. Sau đó tóm tắt lời nói/thuyết minh (nếu có).";

pub const ASK_AUDIO: &str = "Nghe kỹ tệp âm thanh này (hình chỉ là nền đen, bỏ qua). Nếu có lời nói hoặc lời hát: chép lại lời theo mốc [mm:ss]. Nếu là nhạc: thể loại, nhịp ước lượng (BPM), tông/giọng, nhạc cụ, giọng hát, cấu trúc đoạn theo mốc giờ (intro, verse, điệp khúc...), và nhận xét chất lượng thu/mix/master (độ to, độ rõ, dải trầm/cao, chỗ bị méo nếu có).";

pub fn build_prompt(ask: &str, default: &str) -> String {
    let a = ask.trim();
    format!("{}\n\n{RULES}", if a.is_empty() { default } else { a })
}

/// Bấm Gửi (nút có thể khoá vài giây khi tệp vừa tải lên)
async fn press_send() -> Result<()> {
    let t = Instant::now();
    loop {
        match js("send", "", 20).await {
            Ok(_) => return Ok(()),
            Err(e) if e.to_string().contains("NUT_GUI_KHOA") && t.elapsed() < Duration::from_secs(60) => tokio::time::sleep(Duration::from_secs(2)).await,
            Err(e) => bail!("không bấm được Gửi trong Gemini ({e})"),
        }
    }
}

/// Sau khi Gửi: xử lý hộp "Lời nhắc" nếu hiện. Ok(true) = đã bấm Đồng ý (cần gửi lại nếu Gemini chưa nhận)
async fn handle_notice(a: &Args) -> Result<bool> {
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(6) {
        let n = js("notice", "", 20).await.unwrap_or_default();
        if n["present"].as_bool() == Some(true) {
            let text = n["text"].as_str().unwrap_or("").to_string();
            if a.accept {
                let r = js("notice-ok", "", 20).await?;
                crate::paths::log_line("security.log", &format!("Gemini: bấm Đồng ý hộp nhắc quyền nội dung theo lệnh anh ({}): \"{}\"", a.because, text.chars().take(200).collect::<String>()));
                if r["present"].as_bool() == Some(true) {
                    bail!("bấm Đồng ý rồi mà hộp nhắc của Gemini vẫn còn");
                }
                return Ok(true);
            }
            let _ = js("notice-cancel", "", 20).await;
            let _ = js("clear", "", 20).await;
            return Err(fatal(format!(
                "Gemini hỏi xác nhận trước khi nhận tệp: \"{}\". Cần anh đồng ý một lần; có lệnh của anh thì chạy lại kèm --accept-notice --because <id tin anh>.",
                text.trim_end_matches("Huỷ Đồng ý").trim().chars().take(260).collect::<String>()
            )));
        }
        tokio::time::sleep(Duration::from_millis(800)).await;
    }
    Ok(false)
}

fn clean_answer(t: &str) -> String {
    let t = t.trim();
    let t = t.strip_prefix("Gemini đã nói").or_else(|| t.strip_prefix("Gemini said")).unwrap_or(t);
    t.trim().to_string()
}

async fn attempt(a: &Args, file: &PathBuf) -> Result<String> {
    let before = fresh().await?;
    let att0 = js("att", "", 20).await?["att"].as_u64().unwrap_or(0);
    let mb = std::fs::metadata(file).map(|m| m.len() / 1048576).unwrap_or(0);
    attach_with("markvid", std::slice::from_ref(file), att0, (120 + mb * 3).min(1800)).await?;
    type_prompt(&a.prompt).await?;
    press_send().await?;
    let accepted = handle_notice(a).await?;
    // cho Gemini nhận câu hỏi
    let t = Instant::now();
    let mut resent = false;
    loop {
        tokio::time::sleep(Duration::from_secs(2)).await;
        if js("state", "", 20).await?["n"].as_u64().unwrap_or(0) > before {
            break;
        }
        if accepted && !resent && t.elapsed() > Duration::from_secs(12) {
            resent = true;
            press_send().await?;
            continue;
        }
        if t.elapsed() > Duration::from_secs(60) {
            bail!("Gemini chưa nhận câu hỏi sau 60 giây");
        }
    }
    // cho tra loi xong: het "dang lam" + chu dung yen 3 lan lien
    let t = Instant::now();
    let (mut same, mut prev) = (0, String::new());
    loop {
        tokio::time::sleep(Duration::from_secs(4)).await;
        let st: Value = js("state", "", 20).await?;
        let working = st["working"].as_bool() == Some(true);
        let key = st["text"].as_str().unwrap_or("").to_string();
        same = if key == prev { same + 1 } else { 0 };
        prev = key;
        if !working && same >= 3 && !prev.trim().is_empty() {
            break;
        }
        if t.elapsed() > Duration::from_secs(1200) {
            bail!("Gemini xử lý quá 20 phút chưa trả lời xong");
        }
    }
    let full = js("lasttext", "", 30).await?;
    let ans = clean_answer(full["text"].as_str().unwrap_or(""));
    if ans.is_empty() {
        bail!("Gemini trả lời rỗng");
    }
    let l = ans.to_lowercase();
    if ans.chars().count() < 400 && ["giới hạn", "hạn mức", "limit", "quota", "thử lại sau", "try again later"].iter().any(|k| l.contains(k)) {
        return Err(fatal(format!("Gemini báo giới hạn: \"{}\"", ans.chars().take(300).collect::<String>())));
    }
    Ok(ans)
}

/// zrpc "gem-media" (trong DCB)
pub async fn rpc(arg: &str) -> Result<String> {
    let a: Args = serde_json::from_str(arg).map_err(|e| anyhow!("tham số sai: {e}"))?;
    let file = PathBuf::from(&a.file);
    if !file.is_absolute() || !file.is_file() {
        bail!("không thấy tệp {}", a.file);
    }
    if std::fs::metadata(&file)?.len() > MAX_BYTES {
        bail!("tệp quá 2 GB");
    }
    if a.prompt.trim().is_empty() || a.prompt.chars().count() > 6000 {
        bail!("câu hỏi rỗng hoặc quá dài (tối đa 6000 ký tự)");
    }
    let mut cur = crate::gemimage::lock().lock().await;
    *cur = None; // cuộc Gemini đang mở cho chỉnh ảnh không còn dùng tiếp được
    gemweb::set_awake(1800);
    let t = Instant::now();
    let mut r = attempt(&a, &file).await;
    if let Err(e) = &r {
        if !e.to_string().starts_with(FATAL) {
            crate::paths::log_line("agentbot.log", &format!("Gemini xem/nghe tệp: lỗi tạm ({e}), thử lại từ đầu"));
            r = attempt(&a, &file).await;
        }
    }
    let _ = js("clear", "", 20).await;
    gemweb::set_awake(0);
    match &r {
        Ok(s) => crate::paths::log_line("agentbot.log", &format!("Gemini xem/nghe tệp xong ({} giây, {} ký tự)", t.elapsed().as_secs(), s.chars().count())),
        Err(e) => crate::paths::log_line("agentbot.log", &format!("Gemini xem/nghe tệp lỗi: {}", e.to_string().trim_start_matches(FATAL))),
    }
    r.map_err(|e| anyhow!("{}", e.to_string().trim_start_matches(FATAL)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prompt_and_answer() {
        assert!(build_prompt("", ASK_VIDEO).starts_with("Xem kỹ video") && build_prompt("", ASK_VIDEO).contains("[mm:ss]"));
        assert!(build_prompt("liệt kê con vật", ASK_VIDEO).starts_with("liệt kê con vật\n\nTrả lời bằng tiếng Việt"));
        assert_eq!(clean_answer("Gemini đã nói\n\nCó 3 con hổ"), "Có 3 con hổ");
        assert_eq!(clean_answer("  xin chào "), "xin chào");
    }
}
