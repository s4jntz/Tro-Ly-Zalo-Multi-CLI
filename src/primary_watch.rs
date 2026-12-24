//! t107 (anh 19/12/2026 21:58: "Đặt timer trước khi đóng để đo lúc đóng và tự dậy là bao lâu"):
//! do thoi gian Primary "chet" (khong con lenh cho) toi luc tu day (chay lai lenh cho / nhan tin).
//! - logs/primary-wake.log: moi dong 1 su kien (ngu, moi lan danh thuc + cach, day lai)
//! - logs/primary-wake-do.jsonl: moi lan do 1 dong (cho `agentbot.exe wake-primary --stats`)
//! - day lai sau khi DCB da phai danh thuc (hoac Claude Desktop tung tat) -> nhan anh 1 tin Zalo so do
//!   (tat: state/wake-report.off). Tin dang cho trong inbox khong bi dong toi.
use std::path::PathBuf;
use std::time::Duration;

use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};

use crate::state::{self, Primary};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Episode {
    /// luc phat hien ngu (ms)
    pub since_ms: i64,
    pub reason: String,
    /// (ms, cach, ket qua)
    pub attempts: Vec<(i64, String, String)>,
    /// Claude Desktop co luc tat trong luc ngu
    pub desktop_down: bool,
    /// Luc anh nhan tin (Zalo / Telegram / HUD) trong luc Primary ngu (ms)
    #[serde(default)]
    pub owner_msgs: Vec<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Measure {
    pub since_ms: i64,
    pub woke_ms: i64,
    pub secs: i64,
    pub reason: String,
    pub how: String,
    pub attempts: usize,
    pub desktop_down: bool,
    /// "dcb" (DCB go chu) | "anh" (anh goi day) | "khong-ro"
    #[serde(default)]
    pub woke_by: String,
}

fn ep_file() -> PathBuf {
    crate::paths::state().join("primary-sleep.json")
}
fn do_file() -> PathBuf {
    crate::paths::logs().join("primary-wake-do.jsonl")
}
pub fn report_off_file() -> PathBuf {
    crate::paths::state().join("wake-report.off")
}

fn ev(line: &str) {
    crate::paths::log_line("primary-wake.log", line);
}

fn load_ep() -> Option<Episode> {
    serde_json::from_slice(&std::fs::read(ep_file()).ok()?).ok()
}
fn save_ep(e: &Episode) {
    if let Ok(b) = serde_json::to_vec(e) {
        let _ = crate::paths::write_atomic(&ep_file(), &b);
    }
}

fn hms(ms: i64) -> String {
    DateTime::from_timestamp_millis(ms).map(|t| t.with_timezone(&Local).format("%H:%M:%S").to_string()).unwrap_or_default()
}

pub fn dur(secs: i64) -> String {
    let (h, m, s) = (secs / 3600, secs % 3600 / 60, secs % 60);
    match (h, m) {
        (0, 0) => format!("{s} giây"),
        (0, _) => format!("{m} phút {s} giây"),
        _ => format!("{h} giờ {m} phút {s} giây"),
    }
}

/// DCB / lenh wake-primary vua thu danh thuc Primary (`how`: cach, `result`: ket qua). Chi ghi khi Primary dang ngu.
pub fn attempt(how: &str, result: &str) {
    ev(&format!("ĐÁNH THỨC: {how} → {result}"));
    if let Some(mut e) = load_ep() {
        e.attempts.push((Local::now().timestamp_millis(), how.to_string(), result.to_string()));
        save_ep(&e);
    }
}

/// Anh vua nhan tin luc Primary ngu (de bao do ghi dung "anh goi day")
pub fn owner_message() {
    if let Some(mut e) = load_ep() {
        e.owner_msgs.push(Local::now().timestamp_millis());
        save_ep(&e);
    }
}

/// Ai goi Primary day (T107b, Primary 21/12 22:30): ("dcb" | "anh" | "khong-ro", cau giai thich).
/// Deep link KHONG tinh (chi mo phien). DCB chi duoc ghi khi lan go chu thanh cong gan nhat cach luc day <= 2 phut.
/// O nhap co chu (anh go) hoac anh nhan tin luc ngu ma DCB chua go duoc -> "anh goi day". Khong bao gio ghi "tu day".
fn who_woke(e: &Episode, woke_ms: i64) -> (&'static str, String) {
    let sent = e.attempts.iter().rev().find(|a| a.2.starts_with("đã gửi chữ"));
    if let Some(a) = sent.filter(|a| woke_ms - a.0 <= 120_000) {
        return ("dcb", format!("DCB gõ chữ vào phiên lúc {}", hms(a.0)));
    }
    if let Some(a) = e.attempts.iter().find(|a| a.2.contains("ô nhập đang có chữ")) {
        return ("anh", format!("anh gọi dậy (ô nhập phiên Primary có chữ anh gõ lúc {})", hms(a.0)));
    }
    if let Some(t) = e.owner_msgs.first() {
        return ("anh", format!("anh gọi dậy (anh nhắn lúc {}, DCB chưa gõ được chữ)", hms(*t)));
    }
    ("khong-ro", "không rõ (không phải do DCB gõ chữ; có thể Primary tự chạy lại lệnh chờ hoặc task của app)".into())
}

/// Tom tat cac lan DCB thu
fn tries_text(e: &Episode) -> String {
    let typed: Vec<&(i64, String, String)> = e.attempts.iter().filter(|a| a.1.starts_with("DCB gõ chữ") || a.1.starts_with("tự dậy nhờ")).collect();
    if typed.is_empty() {
        return "DCB chưa gõ chữ lần nào".into();
    }
    let last = typed.last().unwrap();
    format!("DCB gõ chữ {} lần, lần cuối {}: {}", typed.len(), hms(last.0), last.2)
}

/// Goi moi ~5 giay trong daemon: so trang thai Primary voi lan truoc, ghi su kien, do khi day lai.
fn tick(prev: &mut Option<Primary>) {
    let st = state::primary();
    let now = Local::now().timestamp_millis();
    let was = *prev;
    *prev = Some(st);
    match (was, st) {
        // lan dau sau khi DCB chay: dang ngu ma chua co phien do -> bat dau do tu bay gio
        (None, Primary::Asleep) => {
            if load_ep().is_none() {
                save_ep(&Episode { since_ms: now, reason: "DCB vừa chạy, Primary chưa có lệnh chờ".into(), ..Default::default() });
                ev("NGỦ: DCB vừa chạy, Primary chưa có lệnh chờ");
            }
        }
        (Some(Primary::Armed), Primary::Asleep) | (Some(Primary::Busy), Primary::Asleep) => {
            let reason = if was == Some(Primary::Armed) { "lệnh chờ wait không còn chạy" } else { "nhận tin quá 3 phút chưa chạy lại lệnh chờ" };
            save_ep(&Episode { since_ms: now, reason: reason.into(), ..Default::default() });
            ev(&format!("NGỦ: {reason}"));
            // T107b: lenh cho chet (vd may di ngu, cai ban moi) -> mo cua so go chu danh thuc
            crate::agents::arm_wake(reason);
        }
        (Some(Primary::Asleep), Primary::Armed | Primary::Busy) | (None, Primary::Armed | Primary::Busy) => {
            if let Some(e) = load_ep() {
                let _ = std::fs::remove_file(ep_file());
                let secs = (now - e.since_ms) / 1000;
                let (by, how) = who_woke(&e, now);
                let tries = tries_text(&e);
                let what = if st == Primary::Armed { "chạy lại lệnh chờ" } else { "nhận tin đang chờ" };
                ev(&format!("DẬY: {what} sau {} (ngủ từ {}; {how}; {tries})", dur(secs), hms(e.since_ms)));
                let m = Measure { since_ms: e.since_ms, woke_ms: now, secs, reason: e.reason.clone(), how: how.clone(), attempts: e.attempts.len(), desktop_down: e.desktop_down, woke_by: by.into() };
                if let Ok(l) = serde_json::to_string(&m) {
                    use std::io::Write;
                    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(do_file()) {
                        let _ = writeln!(f, "{l}");
                    }
                }
                // chi bao anh khi Primary that su "chet" (DCB phai danh thuc / Claude Desktop tung tat), khong bao khi Primary chi xu ly tin lau
                let dead = e.desktop_down || !e.attempts.is_empty();
                if dead && secs >= 30 && !report_off_file().exists() {
                    let mut t = format!("đo t107: Primary ngủ lúc {} ({}), dậy lúc {}, mất {}. Ai gọi dậy: {how}. {tries}.", hms(e.since_ms), e.reason, hms(now), dur(secs));
                    if e.desktop_down {
                        t.push_str(" Trong lúc ngủ có lúc Claude Desktop tắt.");
                    }
                    crate::busy::notify_owner(&t);
                }
            }
        }
        _ => {}
    }
    if st == Primary::Asleep {
        if let Some(mut e) = load_ep() {
            if !e.desktop_down && !crate::agents::claude_desktop_running() {
                e.desktop_down = true;
                save_ep(&e);
                ev("Claude Desktop đang tắt (Primary không thể tự dậy cho tới khi app chạy lại)");
            }
        }
    }
}

pub fn start() {
    // goi lai khi anh doi Primary sang Claude (T126): chi 1 luong do
    static ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if ON.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        let mut prev = None;
        loop {
            tick(&mut prev);
            crate::renew::tick();
            std::thread::sleep(Duration::from_secs(5));
        }
    });
}

/// Cac lan do gan nhat (moi nhat cuoi)
pub fn stats(n: usize) -> Vec<Measure> {
    let t = std::fs::read_to_string(do_file()).unwrap_or_default();
    let v: Vec<Measure> = t.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    v[v.len().saturating_sub(n)..].to_vec()
}

/// Phien ngu dang do (neu co)
pub fn current() -> Option<Episode> {
    load_ep()
}

pub fn fmt_ms(ms: i64) -> String {
    DateTime::from_timestamp_millis(ms).map(|t| t.with_timezone(&Local).format("%d/%m %H:%M:%S").to_string()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ep(attempts: Vec<(i64, &str, &str)>, owner: Vec<i64>) -> Episode {
        Episode { since_ms: 0, reason: "x".into(), attempts: attempts.into_iter().map(|(t, h, r)| (t, h.to_string(), r.to_string())).collect(), desktop_down: false, owner_msgs: owner }
    }

    #[test]
    fn who_woke_never_says_self_and_ignores_deep_link() {
        // dem 21/12 22:27: deep link + o nhap co chu anh go -> anh goi day
        let e = ep(vec![(23_000, "mở phiên Primary bằng deep link (tin anh lúc Primary ngủ)", "đã mở phiên Primary"), (61_000, "DCB gõ chữ vào phiên (máy vừa khởi động, lần 1/10)", "lỗi: không gửi chữ vì ô nhập đang có chữ: \"Wake u\"")], vec![20_000]);
        assert_eq!(who_woke(&e, 77_000).0, "anh");
        // DCB go chu thanh cong roi day trong 2 phut -> dcb
        let e = ep(vec![(10_000, "DCB gõ chữ vào phiên (x)", "lỗi: chưa gõ được chữ (NO-PROMPT)"), (60_000, "DCB gõ chữ vào phiên (x)", "đã gửi chữ vào phiên Primary")], vec![]);
        assert_eq!(who_woke(&e, 80_000).0, "dcb");
        // go chu qua lau truoc khi day -> khong tinh DCB
        assert_eq!(who_woke(&e, 60_000 + 600_000).0, "khong-ro");
        // chi deep link, anh co nhan tin -> anh goi day
        let e = ep(vec![(5_000, "mở phiên Primary bằng deep link (tin anh lúc Primary ngủ)", "đã mở phiên Primary")], vec![4_000]);
        assert_eq!(who_woke(&e, 50_000).0, "anh");
        // khong ai lam gi -> khong ro
        let e = ep(vec![], vec![]);
        let (by, t) = who_woke(&e, 50_000);
        assert_eq!(by, "khong-ro");
        assert!(!t.contains("tự dậy"));
    }

    #[test]
    fn old_episode_file_still_loads() {
        let e: Episode = serde_json::from_str(r#"{"since_ms":1,"reason":"r","attempts":[],"desktop_down":false}"#).unwrap();
        assert!(e.owner_msgs.is_empty());
        let m: Measure = serde_json::from_str(r#"{"since_ms":1,"woke_ms":2,"secs":1,"reason":"r","how":"h","attempts":0,"desktop_down":false}"#).unwrap();
        assert!(m.woke_by.is_empty());
    }
}
