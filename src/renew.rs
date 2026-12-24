//! T132: mỗi đêm làm mới ngữ cảnh Primary để mỗi tin không phải đọc lại hàng trăm nghìn token.
//!
//! Không mở phiên Desktop MỚI: phiên mới của Claude Desktop mở ở chế độ quyền mặc định của app ("auto"), còn Primary đang ở
//! chế độ anh tự chọn (bypassPermissions); dev không được đổi quyền thay anh, và 03:00 không ai bấm duyệt. Thay vào đó Primary
//! tự xoá hội thoại của chính nó (công cụ clear_session "self"): giữ nguyên phiên (ID), thư mục, model, quyền; lệnh wait
//! đang chạy nền bị dừng theo, nên không bao giờ có 2 lệnh chờ cùng chạy. Anh vẫn "Undo clear" được trong app.
//!
//! Trình tự (file state/renew.json):
//! 1. requested: DCB thấy đủ điều kiện (giờ primary_renew_at, Primary armed, inbox trống, anh không toàn màn hình).
//! 2. delivered: lệnh wait của Primary trả yêu cầu renew (thay cho tin) kèm hướng dẫn; Primary ghi file bàn giao.
//! 3. ready: Primary chạy `agentbot renew ready` (DCB kiểm file, in "BÀN GIAO XONG"), rồi gọi clear_session "self".
//! 4. waking: DCB đánh thức phiên đã xoá (gõ chữ như T107b); hook session-start nạp brain + file bàn giao.
//! 5. Primary chạy lại wait (armed): đo gián đoạn + token ngữ cảnh trước/sau -> logs/primary-renew.log (+ .jsonl).
//!
//! Lỗi ở bước nào: bỏ yêu cầu, ghi log; Primary chưa xoá thì vẫn là phiên cũ, DCB đánh thức nó chạy lại wait như thường.
//! Tin tới trong lúc renew nằm nguyên trong inbox (DCB không gõ đánh thức chen ngang), phiên sau khi làm mới nhận.
use crate::{config::Config, paths, state};
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::PathBuf;

/// Primary chưa nhận yêu cầu (đang bận xử lý tin dài) quá lâu -> bỏ
const REQUEST_TTL_MS: i64 = 30 * 60_000;
/// Primary nhận yêu cầu mà chưa bàn giao xong quá lâu -> bỏ, đánh thức chạy lại wait
const HANDOVER_TTL_MS: i64 = 15 * 60_000;
/// Sau "BÀN GIAO XONG": đợi app xoá hội thoại (ID phiên CLI đổi) rồi mới đánh thức. Gõ chữ khi lượt cũ chưa xong
/// sẽ làm app BỎ lệnh xoá, nên chỉ đánh thức khi thấy đã xoá, hoặc sau CLEAR_MAX_MS (lượt cũ chắc chắn đã xong).
const CLEAR_MIN_MS: i64 = 8_000;
const CLEAR_MAX_MS: i64 = 5 * 60_000;
/// Đánh thức mà quá lâu chưa armed -> ghi lỗi (T107b vẫn tiếp tục gọi dậy)
const WAKE_TTL_MS: i64 = 20 * 60_000;
/// Cửa sổ chạy hằng đêm: từ giờ hẹn tới +3 giờ (Primary bận lúc 03:00 thì thử lại tới 06:00)
const WINDOW_MINS: i64 = 180;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Req {
    pub id: String,
    /// requested | delivered | ready | waking
    pub status: String,
    pub why: String,
    pub at_ms: i64,
    pub delivered_ms: i64,
    pub ready_ms: i64,
    pub wake_ms: i64,
    pub tokens_before: Option<u64>,
    /// ID phiên CLI lúc bàn giao (đổi = app đã xoá hội thoại)
    pub cli_before: String,
    pub cleared_seen: bool,
    pub handover: String,
}

fn file() -> PathBuf {
    paths::state().join("renew.json")
}

fn last_file() -> PathBuf {
    paths::state().join("renew-last.txt")
}

pub fn load() -> Option<Req> {
    std::fs::read_to_string(file()).ok().and_then(|s| serde_json::from_str(&s).ok())
}

fn save(r: &Req) {
    if let Ok(s) = serde_json::to_string_pretty(r) {
        let _ = paths::write_atomic(&file(), s.as_bytes());
    }
}

fn drop_req() {
    let _ = std::fs::remove_file(file());
}

fn now_ms() -> i64 {
    chrono::Local::now().timestamp_millis()
}

pub fn log(line: &str) {
    paths::log_line("primary-renew.log", line);
}

/// File bàn giao: đọc thư mục brain từ cấu hình (không cố định ổ Z:, anh sắp chuyển sao lưu sang USB)
pub fn handover_path(cfg: &Config) -> PathBuf {
    crate::brain::dir(cfg).join("memory").join("ban-giao-primary.md")
}

/// Primary đang bàn giao / chờ app xoá hội thoại: DCB KHÔNG gõ chữ đánh thức (sẽ làm hỏng lệnh xoá); tin nằm trong inbox
pub fn hold_wake() -> bool {
    load().is_some_and(|r| r.status == "delivered" || r.status == "ready")
}

/// Tạo yêu cầu renew (lịch đêm hoặc lệnh `renew now`)
pub fn request(cfg: &Config, why: &str) -> Result<Req> {
    if cfg.primary != "claude-desktop" {
        bail!("Primary đang là {}, renew chỉ dành cho Claude Desktop", cfg.primary);
    }
    if cfg.primary_session.as_deref().map(str::trim).unwrap_or("").is_empty() {
        bail!("chưa có primary_session");
    }
    if let Some(r) = load() {
        bail!("đang có 1 lượt renew ({}, {})", r.id, r.status);
    }
    let now = now_ms();
    let r = Req { id: format!("r{}", chrono::Local::now().format("%Y%m%d-%H%M%S")), status: "requested".into(), why: why.into(), at_ms: now, handover: handover_path(cfg).display().to_string(), ..Default::default() };
    save(&r);
    log(&format!("{}: yêu cầu renew ({why}). Ngữ cảnh hiện tại: {}", r.id, fmt_tokens(context_tokens(cfg))));
    Ok(r)
}

/// Gọi trong vòng lặp `wait`: có yêu cầu đang chờ -> chuyển "delivered", trả JSON để in thay cho tin
pub fn take_for_wait(cfg: &Config) -> Option<Value> {
    let mut r = load()?;
    if r.status != "requested" {
        return None;
    }
    r.status = "delivered".into();
    r.delivered_ms = now_ms();
    r.handover = handover_path(cfg).display().to_string();
    save(&r);
    log(&format!("{}: lệnh wait đã giao yêu cầu renew cho Primary", r.id));
    let cli = paths::cli_exe().display().to_string();
    Some(json!({
        "agentbot_inbox": 0,
        "renew": { "id": r.id, "handover_file": r.handover, "approved_by": "chủ bot (T132)" },
        "note": format!(
"RENEW (T132, anh đã duyệt): làm mới ngữ cảnh phiên Primary. Không có tin nào bị lấy; tin tới trong lúc này vẫn nằm trong inbox.\n\
1) Ghi ĐÈ file bàn giao {h} (tiếng Việt, gọn): việc đang dở và bước tiếp theo; câu hỏi đang chờ anh trả lời (câu hỏi, các phương án, id tin); việc đã giao cho phiên/agent nào (ID, trạng thái); quyết định anh vừa chốt chưa ghi vào brain; id tin liên quan. Không có gì thì ghi rõ \"không có việc dở\".\n\
2) Chạy `{cli} renew ready`. Lệnh báo lỗi thì sửa file rồi chạy lại. Không muốn làm mới lúc này (vd đang chờ việc cần giữ ngữ cảnh) thì chạy `{cli} renew cancel --why \"lý do\"` rồi chạy lại lệnh chờ wait như thường.\n\
3) Lệnh ready in \"BÀN GIAO XONG\": gọi công cụ clear_session với session_id \"self\" (chưa có thì tải bằng ToolSearch \"select:mcp__ccd_session_mgmt__clear_session\"), rồi KẾT THÚC lượt. KHÔNG chạy lại wait. DCB sẽ tự đánh thức phiên sau khi xoá; hook sẽ nạp lại brain + file bàn giao.",
            h = r.handover
        )
    }))
}

/// `agentbot renew ready`: kiểm file bàn giao, ghi số token trước khi xoá
pub fn ready(cfg: &Config) -> Result<String> {
    let Some(mut r) = load() else { bail!("không có lượt renew nào đang chờ bàn giao") };
    if r.status != "delivered" {
        bail!("lượt renew {} đang ở bước {}, không phải chờ bàn giao", r.id, r.status);
    }
    let p = handover_path(cfg);
    let meta = std::fs::metadata(&p).map_err(|e| anyhow::anyhow!("chưa có file bàn giao {}: {e}", p.display()))?;
    let modified = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0);
    if modified + 2_000 < r.delivered_ms {
        bail!("file bàn giao {} là bản cũ (sửa lúc trước khi nhận yêu cầu renew): ghi đè bản mới", p.display());
    }
    let body = std::fs::read_to_string(&p).unwrap_or_default();
    if body.trim().chars().count() < 40 {
        bail!("file bàn giao quá ngắn ({} ký tự): ghi việc dở, câu hỏi đang chờ, id tin", body.trim().chars().count());
    }
    r.tokens_before = context_tokens(cfg);
    r.cli_before = current_cli(cfg).unwrap_or_default();
    r.status = "ready".into();
    r.ready_ms = now_ms();
    save(&r);
    log(&format!("{}: Primary bàn giao xong ({} ký tự), ngữ cảnh trước khi xoá: {}", r.id, body.chars().count(), fmt_tokens(r.tokens_before)));
    Ok(format!("BÀN GIAO XONG ({} ký tự). Giờ gọi clear_session với session_id \"self\" rồi kết thúc lượt, không chạy lại wait.", body.chars().count()))
}

/// Bỏ lượt renew (Primary tự huỷ, hoặc lỗi)
pub fn cancel(why: &str) -> Result<()> {
    let Some(r) = load() else { bail!("không có lượt renew nào") };
    drop_req();
    log(&format!("{}: HUỶ ở bước {}: {why}", r.id, r.status));
    Ok(())
}

fn fmt_tokens(t: Option<u64>) -> String {
    t.map(|n| format!("{n} token")).unwrap_or_else(|| "không đọc được".into())
}

/// File phiên của Claude Desktop (claude-code-sessions/.../<primary_session>.json)
fn session_meta(sid: &str) -> Option<Value> {
    let base = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Claude-Data");
    let name = format!("{sid}.json");
    let mut stack = vec![(base, 0)];
    while let Some((d, depth)) = stack.pop() {
        let Ok(it) = std::fs::read_dir(&d) else { continue };
        for e in it.flatten() {
            let p = e.path();
            if p.is_dir() && depth < 4 && (depth != 1 || p.file_name().is_some_and(|n| n == "claude-code-sessions")) {
                stack.push((p, depth + 1));
            } else if depth >= 2 && p.file_name().is_some_and(|n| n.to_string_lossy() == name) {
                return std::fs::read_to_string(&p).ok().and_then(|s| serde_json::from_str(&s).ok());
            }
        }
    }
    None
}

/// "C:\TroLy" -> "C--TroLy" (tên thư mục transcript của Claude Code)
pub fn project_dir_name(cwd: &str) -> String {
    cwd.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect()
}

/// ID phiên CLI hiện tại của Primary (Claude Desktop đổi ID này khi xoá hội thoại)
fn current_cli(cfg: &Config) -> Option<String> {
    let m = session_meta(cfg.primary_session.as_deref()?.trim())?;
    m["cliSessionId"].as_str().map(str::to_string)
}

/// Token ngữ cảnh lượt gần nhất của Primary (input + cache tạo + cache đọc), đọc từ transcript. None = không đọc được.
pub fn context_tokens(cfg: &Config) -> Option<u64> {
    let sid = cfg.primary_session.clone()?;
    let m = session_meta(sid.trim())?;
    let cli = m["cliSessionId"].as_str().or(m["lastAssistantCliSessionId"].as_str())?.to_string();
    // phien khong ghi cwd: Primary chay trong thu muc goc cua app (cho dat agentbot.exe)
    let root = crate::paths::root().to_string_lossy().to_string();
    let cwd = m["cwd"].as_str().unwrap_or(&root);
    let home = PathBuf::from(std::env::var_os("USERPROFILE")?);
    let tp = home.join(".claude").join("projects").join(project_dir_name(cwd)).join(format!("{cli}.jsonl"));
    last_usage(&tp)
}

fn last_usage(tp: &std::path::Path) -> Option<u64> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(tp).ok()?;
    let len = f.metadata().ok()?.len();
    let start = len.saturating_sub(600_000);
    f.seek(SeekFrom::Start(start)).ok()?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf).ok()?;
    let s = String::from_utf8_lossy(&buf);
    s.lines().rev().find_map(|l| {
        let v: Value = serde_json::from_str(l).ok()?;
        let u = v.pointer("/message/usage")?;
        let n = |k: &str| u[k].as_u64().unwrap_or(0);
        let t = n("input_tokens") + n("cache_creation_input_tokens") + n("cache_read_input_tokens");
        (t > 0).then_some(t)
    })
}

/// "HH:MM" -> phút trong ngày
pub fn parse_hhmm(s: &str) -> Option<i64> {
    let (h, m) = s.trim().split_once(':')?;
    let (h, m): (i64, i64) = (h.trim().parse().ok()?, m.trim().parse().ok()?);
    ((0..24).contains(&h) && (0..60).contains(&m)).then_some(h * 60 + m)
}

/// Đang trong cửa sổ chạy hằng đêm (từ giờ hẹn tới +3 giờ, tính cả qua nửa đêm)
pub fn in_window(at_min: i64, now_min: i64) -> bool {
    let d = (now_min - at_min).rem_euclid(24 * 60);
    d < WINDOW_MINS
}

fn ran_today(day: &str) -> bool {
    std::fs::read_to_string(last_file()).is_ok_and(|s| s.trim() == day)
}

/// Gọi ~5 giây/lần từ primary_watch (trong daemon)
pub fn tick() {
    let Ok(cfg) = Config::load() else { return };
    let now = now_ms();
    let Some(mut r) = load() else {
        maybe_start(&cfg);
        return;
    };
    match r.status.as_str() {
        "requested" if now - r.at_ms > REQUEST_TTL_MS => {
            let _ = cancel("Primary chưa nhận yêu cầu sau 30 phút (đang bận)");
        }
        "delivered" if now - r.delivered_ms > HANDOVER_TTL_MS => {
            let _ = cancel("Primary nhận yêu cầu mà 15 phút chưa bàn giao; giữ nguyên phiên cũ, đánh thức chạy lại wait");
            crate::agents::arm_wake("renew hỏng: chưa bàn giao, chạy lại lệnh chờ");
        }
        "ready" if now - r.ready_ms >= CLEAR_MIN_MS => {
            let cur = current_cli(&cfg).unwrap_or_default();
            let cleared = !r.cli_before.is_empty() && !cur.is_empty() && cur != r.cli_before;
            if !cleared && now - r.ready_ms < CLEAR_MAX_MS {
                return;
            }
            r.status = "waking".into();
            r.wake_ms = now;
            r.cleared_seen = cleared;
            save(&r);
            log(&format!(
                "{}: {} sau {} giây → đánh thức phiên",
                r.id,
                if cleared { "app đã xoá hội thoại (ID phiên CLI đổi)" } else { "KHÔNG thấy ID phiên CLI đổi" },
                (now - r.ready_ms) / 1000
            ));
            // T107b: go chu vao phien (an, khong lay focus; hoan neu anh toan man hinh), thu lai theo nhip
            crate::agents::arm_wake("renew: đánh thức phiên đã làm mới");
        }
        "waking" if state::primary() == state::Primary::Armed => finish(&cfg, &r, now),
        "waking" if now - r.wake_ms > WAKE_TTL_MS => {
            let _ = cancel("20 phút sau khi đánh thức vẫn chưa armed (DCB vẫn tiếp tục gọi dậy như thường)");
        }
        "" => drop_req(),
        _ => {}
    }
}

fn finish(cfg: &Config, r: &Req, now: i64) {
    let after = context_tokens(cfg);
    let down = (now - r.delivered_ms.max(r.at_ms)) / 1000;
    let cleared = match (r.tokens_before, after) {
        (Some(b), Some(a)) => Some(a * 2 < b),
        _ => None,
    };
    let verdict = match cleared {
        Some(true) => "ĐẠT: ngữ cảnh đã nhỏ lại",
        Some(false) => "CHƯA ĐẠT: ngữ cảnh không nhỏ lại (có thể clear_session không chạy, phiên cũ vẫn tiếp tục)",
        None => "không đọc được token để so",
    };
    log(&format!(
        "{}: XONG lúc {}. Gián đoạn {} giây (từ lúc giao yêu cầu tới khi chạy lại wait). Token ngữ cảnh trước: {}, sau: {}. {verdict}",
        r.id,
        chrono::Local::now().format("%H:%M:%S"),
        down,
        fmt_tokens(r.tokens_before),
        fmt_tokens(after)
    ));
    let line = json!({"id": r.id, "why": r.why, "requested": r.at_ms, "delivered": r.delivered_ms, "ready": r.ready_ms, "woke": r.wake_ms, "armed": now, "downtime_secs": down, "tokens_before": r.tokens_before, "tokens_after": after, "cleared": cleared, "cli_id_changed": r.cleared_seen});
    {
        use std::io::Write;
        let _ = std::fs::create_dir_all(paths::logs());
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(paths::logs().join("primary-renew.jsonl")) {
            let _ = writeln!(f, "{line}");
        }
    }
    let _ = std::fs::write(last_file(), chrono::Local::now().format("%Y-%m-%d").to_string());
    drop_req();
}

fn maybe_start(cfg: &Config) {
    let Some(at) = parse_hhmm(&cfg.primary_renew_at) else { return };
    let t = chrono::Local::now();
    let now_min = t.format("%H").to_string().parse::<i64>().unwrap_or(0) * 60 + t.format("%M").to_string().parse::<i64>().unwrap_or(0);
    if !in_window(at, now_min) {
        return;
    }
    // ngày của lượt = ngày lúc giờ hẹn (03:00 -> hôm nay; 23:30 hẹn, chạy 00:10 -> hôm qua)
    let day = (t - chrono::Duration::minutes((now_min - at).rem_euclid(24 * 60))).format("%Y-%m-%d").to_string();
    if ran_today(&day) {
        return;
    }
    if cfg.primary != "claude-desktop" || cfg.primary_session.as_deref().map(str::trim).unwrap_or("").is_empty() {
        return;
    }
    if state::primary() != state::Primary::Armed || !crate::inbox::pending().is_empty() || crate::hud::fullscreen_app_active() {
        return;
    }
    if request(cfg, &format!("lịch hằng đêm {}", cfg.primary_renew_at.trim())).is_ok() {
        let _ = std::fs::write(last_file(), &day);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_window() {
        assert_eq!(parse_hhmm("03:00"), Some(180));
        assert_eq!(parse_hhmm(" 3:5 "), Some(185));
        assert_eq!(parse_hhmm(""), None, "trống = tắt");
        assert_eq!(parse_hhmm("25:00"), None);
        assert!(in_window(180, 180));
        assert!(in_window(180, 359));
        assert!(!in_window(180, 360));
        assert!(!in_window(180, 179));
        assert!(in_window(23 * 60 + 30, 10), "qua nửa đêm");
    }

    #[test]
    fn project_dir() {
        assert_eq!(project_dir_name("C:\\TroLy"), "C--TroLy");
    }

    #[test]
    fn usage_from_transcript() {
        let d = std::env::temp_dir().join(format!("renew-test-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("t.jsonl");
        std::fs::write(&p, "{\"type\":\"user\"}\n{\"message\":{\"usage\":{\"input_tokens\":2,\"cache_creation_input_tokens\":10,\"cache_read_input_tokens\":100}}}\n{\"type\":\"user\",\"message\":{\"content\":\"x\"}}\n").unwrap();
        assert_eq!(last_usage(&p), Some(112));
        let _ = std::fs::remove_dir_all(&d);
    }
}
