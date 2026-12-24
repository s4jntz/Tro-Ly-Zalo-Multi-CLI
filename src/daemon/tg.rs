//! Tách từ daemon.rs (t113 P4: chia file lớn, không đổi hành vi).
#![allow(unused_imports)]
use super::*;

/// Kenh du phong Telegram: long polling getUpdates (chi khi anh da nhap token)
pub(super) async fn telegram_loop(sh: Arc<Shared>) {
    let mut backoff = 5u64;
    let mut known: Option<String> = None;
    loop {
        let Some(tok) = telegram::token() else {
            if known.take().is_some() || telegram::status().state.is_empty() {
                telegram::set_status("Chưa có token", "");
            }
            tokio::time::sleep(Duration::from_secs(5)).await;
            continue;
        };
        if known.as_deref() != Some(tok.as_str()) {
            match telegram::get_me(&tok).await {
                Ok(u) => {
                    log(&format!("Telegram: đã kết nối bot @{u}"));
                    telegram::set_status("Đã kết nối", &u);
                    known = Some(tok.clone());
                    backoff = 5;
                }
                Err(e) => {
                    let m = format!("Telegram: không kết nối được ({e})");
                    log(&m);
                    telegram::set_status(&m, "");
                    tokio::time::sleep(Duration::from_secs(backoff)).await;
                    backoff = (backoff * 2).min(120);
                    continue;
                }
            }
        }
        match telegram::get_updates(&tok, telegram::offset_load(), 50).await {
            Ok(ups) => {
                backoff = 5;
                if telegram::status().state != "Đã kết nối" {
                    // het loi -> ghi ro da noi lai (truoc chi doi trang thai, nhat ky khong co dong nao)
                    log("Telegram: đã kết nối lại (nhận tin bình thường)");
                    telegram::set_status("Đã kết nối", "");
                }
                for u in ups {
                    if let Some(id) = u["update_id"].as_i64() {
                        telegram::offset_save(id + 1);
                    }
                    handle_tg(&sh, &tok, &u["message"]).await;
                }
            }
            Err(e) => {
                let m = format!("Telegram: mất kết nối ({e})");
                log(&m);
                telegram::set_status(&m, "");
                if e.to_string().contains("Unauthorized") {
                    known = None;
                }
                tokio::time::sleep(Duration::from_secs(backoff)).await;
                backoff = (backoff * 2).min(60);
            }
        }
    }
}

pub(super) async fn handle_tg(sh: &Arc<Shared>, tok: &str, msg: &serde_json::Value) {
    if msg.is_null() {
        return;
    }
    let Ok(mut cfg) = Config::load() else { return };
    let from = msg["from"]["id"].as_i64().unwrap_or(0);
    let chat = msg["chat"]["id"].as_i64().unwrap_or(0);
    let uname = msg["from"]["username"].as_str().unwrap_or("");
    let who = [msg["from"]["first_name"].as_str().unwrap_or(""), msg["from"]["last_name"].as_str().unwrap_or("")].join(" ").trim().to_string();
    let text = telegram::message_text(msg);
    // chi chat rieng voi bot; group/kenh Telegram: bo qua
    if msg["chat"]["type"].as_str() != Some("private") || from == 0 || msg["from"]["is_bot"].as_bool() == Some(true) {
        security(&format!("Telegram: bỏ qua tin không phải chat riêng (chat {chat}, user {from})"));
        return;
    }
    if cfg.telegram_owner_id != Some(from) {
        if let Some((code, _)) = telegram::current_pair() {
            if telegram::matches_pair(&text, &code) {
                if cfg.telegram_owner_id.is_some() {
                    security(&format!("Telegram: user {from} (@{uname}) gửi đúng mã ghép nhưng đã có tài khoản Telegram của anh — từ chối"));
                    return;
                }
                if cfg.owner_uid.is_none() {
                    let _ = telegram::send_text(tok, chat, "Bot chưa ghép nick Zalo chính của anh. Ghép Zalo trước rồi mới ghép Telegram.").await;
                    return;
                }
                cfg.telegram_owner_id = Some(from);
                cfg.telegram_owner_name = Some(if uname.is_empty() { who.clone() } else { format!("{who} (@{uname})") });
                let _ = cfg.save();
                telegram::clear_pair();
                security(&format!("Đã ghép Telegram của anh: user {from} ({who} @{uname})"));
                let name = crate::persona::load(&cfg).name;
                let _ = telegram::send_text(tok, chat, &format!("Đã ghép tài khoản Telegram này với {name}. Đây là kênh dự phòng: khi Zalo lỗi anh nhắn ở đây, em trả lời ở đây. Tài khoản Telegram khác nhắn bot sẽ bị bỏ qua.")).await;
                notify_owner(&format!("Đã ghép Telegram ({who}) làm kênh dự phòng."));
                return;
            }
            if telegram::looks_like_pair_try(&text) {
                let n = telegram::pair_wrong();
                security(&format!("Telegram: user {from} ({who} @{uname}) gõ sai mã ghép (lần {n})"));
                let reply = if n >= 5 {
                    "Sai mã 5 lần, mã đã bị huỷ. Tạo mã mới trong app DCB.".to_string()
                } else {
                    format!("Mã chưa đúng. Gửi: /start và đủ 6 số đang hiện trong app DCB (còn {} lần thử).", 5 - n)
                };
                let _ = telegram::send_text(tok, chat, &reply).await;
                return;
            }
        }
        security(&format!("Telegram: bỏ qua tin từ user không phải anh: {from} ({who} @{uname})"));
        return;
    }
    // tin cua anh
    let Some(owner) = cfg.owner_uid.clone() else { return };
    let t = text.trim();
    if t == "/start" || t == "/help" {
        let _ = telegram::send_text(tok, chat, "Kênh dự phòng của bot. Nhắn bình thường như trên Zalo, Primary sẽ trả lời ở đây. /primary — xem / đổi Primary (/primary claude | /primary anti). Các lệnh /groups, /ten… vẫn dùng trên Zalo.").await;
        return;
    }
    // T126: doi Primary - DCB tu lam, khong qua AI
    if let Some(arg) = t.strip_prefix("/primary").filter(|r| r.is_empty() || r.starts_with(char::is_whitespace)) {
        let rep = primary_command(arg, "anh nhắn Telegram /primary");
        let _ = telegram::send_text(tok, chat, &rep).await;
        return;
    }
    let acked = scheduler::ack_all(&cfg);
    if !acked.is_empty() {
        let _ = telegram::send_text(tok, chat, &format!("Đã tắt báo thức: {}", acked.iter().map(|s| s.title.as_str()).collect::<Vec<_>>().join(", "))).await;
    }
    let key = match inbox::hmac_key() {
        Ok(k) => k,
        Err(e) => {
            log(&format!("không có khoá HMAC: {e}"));
            return;
        }
    };
    let name = cfg.owner_name.clone().unwrap_or_else(|| "anh".into());
    let m = inbox::InMsg::signed_channel(&key, &owner, &name, &text, "telegram");
    let tg_mid = msg["message_id"].as_i64().unwrap_or(0);
    telegram::record_chat(&m.id, chat, tg_mid);
    let path = match m.write() {
        Ok(p) => p,
        Err(e) => {
            log(&format!("ghi inbox lỗi: {e}"));
            return;
        }
    };
    log("anh nhắn qua Telegram");
    // bao anh "da nhan" giong Zalo: tha reaction ngay + "dang soan tin" (gui lai moi 5 giay toi khi tra loi)
    let icon = cfg.ack_react.trim().to_string();
    if !icon.is_empty() && icon != "off" && tg_mid != 0 {
        let tok2 = tok.to_string();
        tokio::spawn(async move {
            let first = telegram::reaction_emoji(&icon).unwrap_or("👍");
            match telegram::set_reaction(&tok2, chat, tg_mid, first).await {
                Ok(()) => log(&format!("Telegram: đã tự thả reaction {first}")),
                Err(e) if first != "👍" => match telegram::set_reaction(&tok2, chat, tg_mid, "👍").await {
                    Ok(()) => log(&format!("Telegram: {first} bị từ chối ({e}), đã thả 👍")),
                    Err(e2) => log(&format!("Telegram: tự thả reaction lỗi: {e2}")),
                },
                Err(e) => log(&format!("Telegram: tự thả reaction lỗi: {e}")),
            }
        });
    }
    if cfg.typing {
        crate::typing::start(&telegram::typing_key(chat), false, 120);
    }
    let tok2 = tok.to_string();
    tokio::spawn(async move { telegram::send_typing(&tok2, chat).await });
    wake_primary(sh, &cfg, path);
}

/// Gui 1 tin outbox qua Telegram. Ok(true) = xong (ke ca loai Telegram khong ho tro: bo qua)
pub(super) async fn send_tg(tok: &str, chat: i64, m: &inbox::OutMsg) -> anyhow::Result<()> {
    match m.kind.as_str() {
        "sticker" => Ok(()),
        "react" => {
            let Some((c, mid)) = telegram::message_for(&m.reply_to) else {
                log(&format!("Telegram: không biết tin gốc của {} để thả reaction — bỏ qua", m.reply_to));
                return Ok(());
            };
            let e = telegram::reaction_emoji(&m.text).ok_or_else(|| anyhow::anyhow!("reaction không hỗ trợ trên Telegram: {}", m.text))?;
            telegram::set_reaction(tok, if c != 0 { c } else { chat }, mid, e).await
        }
        "image" | "file" => telegram::send_document(tok, chat, std::path::Path::new(m.options.first().map(String::as_str).unwrap_or("")), &m.text).await,
        "voice" => telegram::send_text(tok, chat, &m.text).await,
        _ => telegram::send_text(tok, chat, &m.render()).await,
    }
}

/// So lan gui Telegram loi lien tiep cua 1 file outbox
pub(super) fn tg_fail(p: &std::path::Path, reset: bool) -> u32 {
    use std::sync::{Mutex, OnceLock};
    static M: OnceLock<Mutex<HashMap<PathBuf, u32>>> = OnceLock::new();
    let mut m = M.get_or_init(|| Mutex::new(HashMap::new())).lock().unwrap_or_else(|e| e.into_inner());
    if reset {
        m.remove(p);
        return 0;
    }
    let n = m.entry(p.to_path_buf()).or_insert(0);
    *n += 1;
    *n
}

/// Antigravity tra loi tam khi Primary Claude ngu. Neu Primary vua day va lay tin truoc thi thoi.
pub(super) async fn fallback(cfg: Config, path: PathBuf) {
    // tin bot khac (T125): chi Primary doc, Antigravity khong tra loi thay
    if inbox::read_in(&path).is_ok_and(|m| m.peer_bot) {
        return;
    }
    let Some(claimed) = inbox::claim(&path, &paths::inbox_fallback()) else { return };
    let Ok(m) = inbox::read_in(&claimed) else { return };
    // tin nguoi nha (T128): tra loi tam bang loi le phep, khong brain, khong marker doi Primary
    if m.from_family {
        let Some(f) = cfg.family(&m.from_uid).cloned() else { return };
        let ans = agents::family_answer(&cfg, &f, &m.text, true).await;
        let _ = std::fs::write(claimed.with_extension("answer.txt"), &ans);
        let _ = inbox::OutMsg::new(&m.id, "text", &ans, vec![]).write();
        return;
    }
    let ans = agents::fallback_answer(&cfg, &m.text, &m.quote_block()).await;
    let ans = apply_primary_marker(&m, &ans);
    let _ = std::fs::write(claimed.with_extension("answer.txt"), &ans);
    let _ = inbox::OutMsg::new(&m.id, "text", &ans, vec![]).write();
}

/// Primary = Antigravity (tuy chon): tra loi truc tiep, che do chi doc.
pub(super) async fn antigravity_primary(cfg: Config, path: PathBuf) {
    if inbox::read_in(&path).is_ok_and(|m| m.peer_bot) {
        return;
    }
    let Some(claimed) = inbox::claim(&path, &paths::inbox_processed()) else { return };
    let Ok(m) = inbox::read_in(&claimed) else { return };
    if m.from_family {
        let Some(f) = cfg.family(&m.from_uid).cloned() else { return };
        let ans = agents::family_answer(&cfg, &f, &m.text, false).await;
        let _ = inbox::OutMsg::new(&m.id, "text", &ans, vec![]).write();
        return;
    }
    let prompt = format!(
        "{}Bạn là Primary của AgentBot (chế độ Antigravity, chỉ đọc). Trả lời anh chủ bằng tiếng Việt, ngắn gọn. \
Việc cần ghi/xoá/tải/chạy lệnh: nói rõ cần Claude Desktop làm Primary. Câu hỏi cần anh chọn: viết \"Anh chọn phương án nào\" và liệt kê 1. 2. …\n\
{}Tin của anh:\n<<<\n{}\n>>>{}",
        brain::context_block(&cfg),
        PRIMARY_MARKER_RULE,
        inbox::defang(&m.text),
        m.quote_block()
    );
    let ans = agents::agy(&prompt, &cfg.researcher_model, &paths::agents().join("primary"), "plan", Duration::from_secs(600))
        .await
        .unwrap_or_else(|e| format!("Em gặp lỗi khi xử lý: {e}"));
    let ans = apply_primary_marker(&m, &ans);
    brain::joblog(&cfg, "primary (Antigravity)", "Zalo", &m.text, &ans);
    let _ = inbox::OutMsg::new(&m.id, "text", &ans, vec![]).write();
}
