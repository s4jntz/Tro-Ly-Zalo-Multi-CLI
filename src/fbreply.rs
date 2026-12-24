//! t053 — Tra loi thay tren Messenger ca nhan khi anh BAN (xem crate::busy cho luat).
//!
//! Chay trong DCB (tokio), dieu khien khung Facebook AN qua crate::fbweb (fb.js + DevTools cua WebView2).
//! Moi 15 giay khi dang ban: quet danh sach Messenger (chi cau truc). Cuoc tro chuyen 1-1, CHUA DOC, tin cuoi
//! KHONG phai cua anh, vua toi (<= 5 phut) -> hen tra loi sau 60–120 giay ngau nhien. Toi hen: anh van chua tra loi,
//! con han muc (1 lan / nguoi / dot, 10 nguoi / gio) -> mo chat, kiem lai (1-1, tin cuoi khong phai anh, o soan trong),
//! go MAU CO DINH, kiem dung chu, Enter, kiem da gui. Sai bat ky buoc nao truoc Enter: xoa chu da go, bo qua nguoi do.
//! Khong xac nhan duoc sau Enter: ghi "chua chac", DUNG tinh nang va bao anh (khong gui lai).
//! Noi dung tin khong bao gio doc ra, khong dua cho model; bot khong lam theo lenh trong tin.
use crate::busy;
use crate::fbweb;
use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::Duration;

struct Eng {
    since: i64,
    /// key -> moc hen tra loi (ms)
    due: HashMap<String, i64>,
    /// key -> so lan thu that bai (toi da 2)
    fails: HashMap<String, u8>,
    warned: bool,
}

fn now_ms() -> i64 {
    chrono::Local::now().timestamp_millis()
}

fn log(s: &str) {
    crate::paths::log_line("agentbot.log", &format!("Chế độ bận: {s}"));
}

pub async fn run() {
    let mut e = Eng { since: 0, due: HashMap::new(), fails: HashMap::new(), warned: false };
    let mut iv = tokio::time::interval(Duration::from_secs(15));
    let mut was_on = false;
    loop {
        iv.tick().await;
        let b = busy::load();
        if was_on && !b.on {
            // het ban: dua khung Facebook ve trang chu (dem thong bao nhu cu)
            let _ = fbweb::call("nav", "/", Duration::from_secs(10)).await;
        }
        was_on = b.on && b.fb_stopped.is_empty();
        if !b.on {
            e.due.clear();
            e.fails.clear();
            e.since = 0;
            e.warned = false;
            continue;
        }
        if b.since_ms != e.since {
            e = Eng { since: b.since_ms, due: HashMap::new(), fails: HashMap::new(), warned: false };
        }
        if !b.fb_stopped.is_empty() {
            continue;
        }
        let cfg_ok = crate::config::Config::load().map(|c| c.messenger_sync == Some(true)).unwrap_or(false);
        if !cfg_ok || fbweb::synced().is_none() {
            if !e.warned {
                e.warned = true;
                log("Messenger chưa đồng bộ — chưa trả lời thay Facebook được");
            }
            continue;
        }
        if let Err(err) = tick(&mut e, &b).await {
            log(&format!("lỗi vòng quét: {err:#}"));
        }
    }
}

async fn call(op: &str, arg: Value, secs: u64) -> Result<Value> {
    fbweb::call(op, &arg.to_string(), Duration::from_secs(secs)).await
}

async fn tick(e: &mut Eng, b: &busy::Busy) -> Result<()> {
    let v = fbweb::call("scan", "", Duration::from_secs(25)).await?;
    if v["checkpoint"].as_bool() == Some(true) {
        stop("Facebook hiện dấu hiệu checkpoint / khoá tài khoản");
        return Ok(());
    }
    if v["pin"].as_bool() == Some(true) {
        fbweb::set_synced(false);
        stop("Messenger đòi nhập lại mã PIN — anh bấm ô FACEBOOK trên HUD để đồng bộ lại");
        return Ok(());
    }
    let path = v["path"].as_str().unwrap_or("");
    if path != "/messages/" && !path.starts_with("/messages/t/") && !path.starts_with("/messages/e2ee/t/") {
        fbweb::call("nav", "/messages/", Duration::from_secs(10)).await?;
        return Ok(());
    }
    let rows: Vec<Value> = v["rows"].as_array().cloned().unwrap_or_default();
    let now = now_ms();
    let row_of = |k: &str| rows.iter().find(|r| r["key"].as_str() == Some(k)).cloned();
    // anh tu tra loi roi -> bo hen
    e.due.retain(|k, _| match row_of(k) {
        Some(r) if r["you"].as_bool() == Some(true) => {
            log("anh đã tự trả lời một cuộc trò chuyện — bỏ hẹn trả lời thay");
            false
        }
        _ => true,
    });
    for r in &rows {
        let Some(k) = r["key"].as_str() else { continue };
        let cand = r["unread"].as_bool() == Some(true) && r["group"].as_bool() == Some(false) && r["you"].as_bool() == Some(false) && r["recent"].as_bool() == Some(true);
        if cand && !e.due.contains_key(k) && e.fails.get(k).copied().unwrap_or(0) < 2 && busy::may_reply(b, k, now).is_ok() {
            let wait = busy::WAIT_MIN_S + rand::random::<u64>() % (busy::WAIT_MAX_S - busy::WAIT_MIN_S + 1);
            e.due.insert(k.to_string(), now + wait as i64 * 1000);
        }
    }
    // toi hen: 1 nguoi / vong
    let Some(key) = e.due.iter().filter(|(_, t)| **t <= now).min_by_key(|(_, t)| **t).map(|(k, _)| k.clone()) else { return Ok(()) };
    let Some(r) = row_of(&key) else {
        // khong con trong danh sach dang hien: bo (khong mo bua)
        e.due.remove(&key);
        return Ok(());
    };
    if r["you"].as_bool() == Some(true) || r["group"].as_bool() == Some(true) {
        e.due.remove(&key);
        return Ok(());
    }
    match busy::may_reply(&busy::load(), &key, now) {
        Ok(()) => {}
        Err(w) if w.starts_with("đủ 10") => return Ok(()), // cho sang gio sau
        Err(_) => {
            e.due.remove(&key);
            return Ok(());
        }
    }
    e.due.remove(&key);
    fbweb::set_awake(90);
    let res = send_one(&key).await;
    fbweb::set_awake(0);
    match res {
        Ok(Sent::Yes(name)) => {
            busy::record_reply(&name, &key);
            log(&format!("đã trả lời thay {name}"));
        }
        Ok(Sent::Skip(why)) => {
            log(&format!("bỏ qua 1 cuộc trò chuyện: {why}"));
            if why.starts_with("NHOM") {
                *e.fails.entry(key.clone()).or_default() = 2;
            }
        }
        Ok(Sent::Unsure(name)) => {
            busy::record_reply(&format!("{name} (chưa xác nhận được đã gửi)"), &key);
            stop(&format!("gửi tin cho {name} nhưng không xác nhận được đã gửi — dừng để tránh gửi lặp"));
        }
        Err(err) => {
            *e.fails.entry(key.clone()).or_default() += 1;
            log(&format!("không trả lời thay được: {err:#}"));
        }
    }
    let _ = fbweb::call("nav", "/messages/", Duration::from_secs(10)).await;
    Ok(())
}

enum Sent {
    Yes(String),
    Skip(String),
    Unsure(String),
}

async fn cdp(m: &str, p: Value) -> Result<()> {
    call("cdp", json!({"m": m, "p": p}), 15).await.map(|_| ())
}

async fn send_one(key: &str) -> Result<Sent> {
    let k = json!({"key": key});
    call("open", k.clone(), 15).await?;
    tokio::time::sleep(Duration::from_secs(5)).await;
    let p = match call("prep", k.clone(), 15).await {
        Ok(p) => p,
        Err(err) => {
            let s = format!("{err:#}");
            if s.contains("ANH_DA_TRA_LOI") || s.contains("NHOM") || s.contains("CO_NHAP") {
                return Ok(Sent::Skip(s));
            }
            return Err(err);
        }
    };
    let name: String = p["name"].as_str().unwrap_or("").chars().take(80).collect();
    if name.is_empty() {
        bail!("không đọc được tên người nhận");
    }
    let tpl = busy::template();
    let tk = json!({"key": key, "tpl": tpl});
    cdp("Input.insertText", json!({"text": tpl})).await?;
    tokio::time::sleep(Duration::from_millis(1200)).await;
    let c = call("check", tk.clone(), 15).await?;
    if c["match"].as_bool() != Some(true) {
        clear(key).await;
        bail!("chữ trong ô soạn tin không khớp mẫu (đã xoá, không gửi)");
    }
    tokio::time::sleep(Duration::from_millis(600 + rand::random::<u64>() % 900)).await;
    enter().await?;
    tokio::time::sleep(Duration::from_secs(3)).await;
    for _ in 0..3 {
        let s = call("sent", tk.clone(), 15).await?;
        if s["sent"].as_bool() == Some(true) {
            return Ok(Sent::Yes(name));
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    let s = call("sent", tk.clone(), 15).await?;
    if s["empty"].as_bool() == Some(false) {
        // Enter khong gui: chu van nam trong o -> xoa, coi nhu chua gui
        clear(key).await;
        let after = call("sent", tk, 15).await.ok();
        if after.as_ref().and_then(|a| a["empty"].as_bool()) == Some(true) {
            bail!("bấm Enter nhưng tin chưa đi (đã xoá chữ, không gửi)");
        }
        stop("không xoá được chữ đã gõ trong ô soạn tin Messenger");
        bail!("không xoá được chữ đã gõ");
    }
    Ok(Sent::Unsure(name))
}

async fn enter() -> Result<()> {
    cdp("Input.dispatchKeyEvent", json!({"type": "keyDown", "key": "Enter", "code": "Enter", "windowsVirtualKeyCode": 13, "nativeVirtualKeyCode": 13, "text": "\r", "unmodifiedText": "\r"})).await?;
    cdp("Input.dispatchKeyEvent", json!({"type": "keyUp", "key": "Enter", "code": "Enter", "windowsVirtualKeyCode": 13, "nativeVirtualKeyCode": 13})).await
}

async fn clear(key: &str) {
    if call("selectall", json!({"key": key}), 10).await.is_ok() {
        let _ = cdp("Input.dispatchKeyEvent", json!({"type": "keyDown", "key": "Backspace", "code": "Backspace", "windowsVirtualKeyCode": 8, "nativeVirtualKeyCode": 8})).await;
        let _ = cdp("Input.dispatchKeyEvent", json!({"type": "keyUp", "key": "Backspace", "code": "Backspace", "windowsVirtualKeyCode": 8, "nativeVirtualKeyCode": 8})).await;
    }
}

fn stop(reason: &str) {
    let b = busy::load();
    if b.on && b.fb_stopped.is_empty() {
        busy::stop_fb(reason);
        busy::notify_owner(&format!("⚠ Chế độ bận: đã DỪNG trả lời thay trên Facebook — {reason}. Chế độ bận vẫn bật tới hết giờ."));
    }
}

/// (phien dev) thu go chu vao o dang focus cua khung Facebook ma khong gui: dung cho kiem tra DevTools
pub async fn dev_type_test(text: &str, enter_too: bool) -> Result<String> {
    fbweb::set_awake(60);
    let r = async {
        cdp("Input.insertText", json!({"text": text})).await?;
        if enter_too {
            tokio::time::sleep(Duration::from_millis(400)).await;
            enter().await?;
        }
        Ok::<_, anyhow::Error>("ok".to_string())
    }
    .await;
    fbweb::set_awake(0);
    r.map_err(|e| anyhow!("{e:#}"))
}
