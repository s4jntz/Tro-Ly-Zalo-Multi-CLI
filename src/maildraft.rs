//! Thu nhap Gmail (dot C): bot chi SOAN, anh xem truoc roi moi gui.
//!
//! - Primary: `mail draft ... --because <lenh anh>` -> tao nhap (ma Dxxxx) + ban xem truoc de gui anh.
//! - Gui: `mail send Dxxxx --confirmed-by <tin anh>`: tin anh phai den SAU lan sua cuoi cua nhap,
//!   co ma nhap (hoac la nhap duy nhat dang cho + cau dong y), chua dung cho nhap khac. Sua nhap = phai xac nhan lai.
//! - HUD: anh bam GUI tren ban xem truoc = anh xac nhan.
//! - Nhap ky HMAC (khoa may) de file bi sua ngoai DCB thi khong gui. Gui xong / huy: xoa file nhap
//!   (khong giu noi dung thu lau hon can thiet); security.log ghi nguoi nhan + tieu de.
use anyhow::{bail, Context, Result};
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Draft {
    pub code: String,
    #[serde(default)]
    pub to: Vec<String>,
    #[serde(default)]
    pub cc: Vec<String>,
    #[serde(default)]
    pub subject: String,
    pub body: String,
    /// tra loi luong thu (ma hex) — nguoi nhan do Gmail dien, lay ve luc tao nhap
    #[serde(default)]
    pub reply: String,
    /// thu goc (de hien): nguoi gui | tieu de
    #[serde(default)]
    pub reply_of: String,
    /// "Primary" hoac "Anh (HUD)"
    pub by: String,
    #[serde(default)]
    pub because: String,
    pub created_ms: i64,
    /// lan sua cuoi (xac nhan phai den sau moc nay)
    pub updated_ms: i64,
    /// "wait" | "sending" | "uncertain"
    pub state: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub sig: String,
}

fn dir() -> PathBuf {
    crate::paths::state().join("drafts")
}

fn path(code: &str) -> PathBuf {
    dir().join(format!("{code}.json"))
}

fn now_ms() -> i64 {
    chrono::Local::now().timestamp_millis()
}

fn mac(d: &Draft) -> Result<String> {
    let key = crate::inbox::hmac_key()?;
    let mut m = <Hmac<Sha256> as Mac>::new_from_slice(&key).expect("hmac key");
    let parts = [d.code.as_str(), &d.to.join(","), &d.cc.join(","), &d.subject, &d.body, &d.reply, &d.by, &d.because, &d.updated_ms.to_string(), &d.state];
    for p in parts {
        m.update(&(p.len() as u64).to_le_bytes());
        m.update(p.as_bytes());
    }
    Ok(hex::encode(m.finalize().into_bytes()))
}

pub fn save(d: &mut Draft) -> Result<()> {
    std::fs::create_dir_all(dir())?;
    d.sig = mac(d)?;
    crate::paths::write_atomic(&path(&d.code), serde_json::to_string_pretty(d)?.as_bytes())?;
    Ok(())
}

pub fn load(code: &str) -> Result<Draft> {
    let code = norm_code(code)?;
    let p = path(&code);
    let s = std::fs::read_to_string(&p).with_context(|| format!("không có thư nháp {code} (đã gửi / đã huỷ?)"))?;
    let d: Draft = serde_json::from_str(&s)?;
    if d.sig != mac(&d)? {
        bail!("thư nháp {code} bị sửa ngoài DCB — không gửi. Soạn lại nháp mới.");
    }
    Ok(d)
}

pub fn norm_code(code: &str) -> Result<String> {
    let c = code.trim().to_uppercase();
    if c.len() == 5 && c.starts_with('D') && c[1..].chars().all(|x| x.is_ascii_digit()) {
        Ok(c)
    } else {
        bail!("mã nháp \"{}\" không đúng (dạng D1234)", code.trim())
    }
}

/// Nhap dang cho (moi nhat truoc)
pub fn pending() -> Vec<Draft> {
    let mut v: Vec<Draft> = std::fs::read_dir(dir())
        .map(|rd| rd.flatten().filter_map(|e| e.file_name().to_str().and_then(|n| n.strip_suffix(".json")).and_then(|c| load(c).ok())).collect())
        .unwrap_or_default();
    v.sort_by_key(|d| -d.updated_ms);
    v
}

pub fn remove(code: &str) {
    let _ = std::fs::remove_file(path(code));
}

fn new_code() -> String {
    for _ in 0..50 {
        let c = format!("D{:04}", 1000 + rand::random::<u16>() % 9000);
        if !path(&c).exists() {
            return c;
        }
    }
    format!("D{:04}", 1000 + rand::random::<u16>() % 9000)
}

pub fn is_email(s: &str) -> bool {
    let s = s.trim();
    let Some((u, d)) = s.split_once('@') else { return false };
    !u.is_empty()
        && u.len() <= 64
        && d.len() <= 255
        && d.contains('.')
        && !d.starts_with('.')
        && !d.ends_with('.')
        && s.chars().all(|c| c.is_ascii_alphanumeric() || "@._+-'".contains(c))
}

pub fn split_addrs(s: &str) -> Result<Vec<String>> {
    let mut out: Vec<String> = vec![];
    for a in s.split([',', ';', ' ', '\n']).map(|x| x.trim().trim_matches(['<', '>']).to_lowercase()).filter(|x| !x.is_empty()) {
        if !is_email(&a) {
            bail!("địa chỉ \"{a}\" không hợp lệ");
        }
        if !out.contains(&a) {
            out.push(a);
        }
    }
    Ok(out)
}

/// Kiem noi dung nhap truoc khi luu
pub fn check(d: &Draft) -> Result<()> {
    if d.reply.is_empty() && d.to.is_empty() {
        bail!("cần người nhận (--to)");
    }
    if d.to.len() + d.cc.len() > 20 {
        bail!("tối đa 20 người nhận một thư");
    }
    if d.subject.chars().count() > 250 {
        bail!("tiêu đề quá dài");
    }
    if d.body.trim().is_empty() {
        bail!("nội dung thư trống");
    }
    if d.body.chars().count() > 20_000 {
        bail!("nội dung quá dài (tối đa 20.000 ký tự)");
    }
    Ok(())
}

pub fn create(mut d: Draft) -> Result<Draft> {
    check(&d)?;
    d.code = new_code();
    d.created_ms = now_ms();
    d.updated_ms = d.created_ms;
    d.state = "wait".into();
    save(&mut d)?;
    Ok(d)
}

/// Sua nhap: moc sua moi -> xac nhan cu het hieu luc
pub fn update(mut d: Draft) -> Result<Draft> {
    check(&d)?;
    d.updated_ms = now_ms().max(d.updated_ms + 1);
    d.state = "wait".into();
    d.note.clear();
    save(&mut d)?;
    Ok(d)
}

/// Ban xem truoc gui anh (Primary chuyen nguyen van)
pub fn preview(d: &Draft) -> String {
    let mut s = format!("📧 THƯ NHÁP {} — chờ anh xác nhận\n", d.code);
    if !d.reply.is_empty() {
        s += &format!("Trả lời thư: {}\n", d.reply_of);
    }
    s += &format!("Tới: {}\n", if d.to.is_empty() { "(Gmail tự điền người nhận khi trả lời)".to_string() } else { d.to.join(", ") });
    if !d.cc.is_empty() {
        s += &format!("Cc: {}\n", d.cc.join(", "));
    }
    if d.reply.is_empty() {
        s += &format!("Tiêu đề: {}\n", if d.subject.is_empty() { "(không có tiêu đề)" } else { &d.subject });
    }
    s += &format!("———\n{}\n———\n", d.body.trim());
    s += &format!("Anh trả lời \"gửi {}\" để gửi (hoặc bấm GỬI trên HUD). Muốn sửa gì anh nói, em soạn lại và hỏi lại.", d.code);
    s
}

fn affirm(t: &str) -> bool {
    let t = t.to_lowercase();
    let neg = ["không gửi", "khong gui", "đừng", "dung gui", "huỷ", "hủy", "huy ", "chưa gửi", "khoan", "sửa", "đổi"];
    if neg.iter().any(|n| t.contains(n)) {
        return false;
    }
    if ["đồng ý", "dong y"].iter().any(|p| t.contains(p)) {
        return true;
    }
    t.split(|c: char| !c.is_alphanumeric()).any(|w| ["gửi", "gui", "ok", "oke", "okay", "send", "yes", "chốt", "được", "duoc", "1"].contains(&w))
}

/// Tin anh co dung la xac nhan nhap nay khong (sau ban xem truoc, co ma / hoac la nhap duy nhat + dong y)
pub fn confirms(d: &Draft, m: &crate::inbox::InMsg, others_waiting: usize) -> Result<()> {
    if m.ts <= d.updated_ms {
        bail!("tin {} của anh đến TRƯỚC bản nháp {} (hoặc trước lần sửa cuối) — cần anh xác nhận lại sau khi xem bản xem trước", m.id, d.code);
    }
    let t = m.text.to_uppercase();
    if t.contains(&d.code) {
        if !affirm(&m.text) {
            bail!("tin {} nhắc {} nhưng không phải câu đồng ý gửi", m.id, d.code);
        }
        return Ok(());
    }
    if others_waiting > 0 {
        bail!("đang có {} thư nháp chờ — tin xác nhận phải ghi mã {}", others_waiting + 1, d.code);
    }
    if !affirm(&m.text) {
        bail!("tin {} không phải câu đồng ý gửi", m.id);
    }
    Ok(())
}

/// Xac nhan da dung (moi tin anh chi xac nhan 1 nhap, 1 lan)
fn used_file() -> PathBuf {
    dir().join("used-confirm.txt")
}

pub fn confirm_used(id: &str) -> bool {
    std::fs::read_to_string(used_file()).map(|s| s.lines().any(|l| l.trim() == id)).unwrap_or(false)
}

pub fn mark_confirm_used(id: &str) {
    use std::io::Write;
    let _ = std::fs::create_dir_all(dir());
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(used_file()) {
        let _ = writeln!(f, "{id}");
    }
}

/// Doi so gui cho khung Gmail
pub fn compose_arg(d: &Draft, expect: &[String]) -> String {
    serde_json::json!({"to": d.to, "cc": d.cc, "subject": d.subject, "body": d.body, "reply": d.reply, "expect": expect}).to_string()
}

pub fn log_sent(d: &Draft, who: &str, confirm: &str, res: &str) {
    let to = if d.to.is_empty() { "(người gửi thư gốc)".to_string() } else { d.to.join(", ") };
    let cc = if d.cc.is_empty() { String::new() } else { format!(" cc {}", d.cc.join(", ")) };
    let subj = if d.reply.is_empty() { d.subject.clone() } else { format!("Trả lời: {}", d.reply_of) };
    crate::paths::log_line("security.log", &format!("{who} gửi thư Gmail {} tới {to}{cc} | {subj} (soạn bởi {}, lệnh {}, xác nhận {confirm}): {res}", d.code, d.by, if d.because.is_empty() { "-" } else { &d.because }));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(text: &str, ts: i64) -> crate::inbox::InMsg {
        crate::inbox::InMsg { id: "m1".into(), from_uid: "u".into(), from_name: "a".into(), text: text.into(), ts, sig: String::new(), group_id: None, group_name: None, channel: None, peer_bot: false, from_family: false, quoted_untrusted: None }
    }

    #[test]
    fn addrs() {
        assert_eq!(split_addrs("A@x.com, b@y.vn;a@x.com").unwrap(), vec!["a@x.com", "b@y.vn"]);
        assert!(split_addrs("khong phai dia chi").is_err());
        assert!(split_addrs("a@b").is_err());
        assert!(is_email("an.nguyen+1@example.com"));
    }

    #[test]
    fn confirm_rules() {
        let d = Draft { code: "D1234".into(), updated_ms: 100, ..Default::default() };
        assert!(confirms(&d, &msg("gửi D1234", 200), 0).is_ok());
        assert!(confirms(&d, &msg("ok gửi đi", 200), 0).is_ok());
        assert!(confirms(&d, &msg("ok gửi đi", 200), 1).is_err(), "nhieu nhap: phai co ma");
        assert!(confirms(&d, &msg("gửi D1234", 50), 0).is_err(), "tin truoc ban xem truoc");
        assert!(confirms(&d, &msg("khoan, đừng gửi D1234", 200), 0).is_err());
        assert!(confirms(&d, &msg("sửa lại D1234 rồi gửi", 200), 0).is_err());
        assert!(confirms(&d, &msg("hôm nay trời đẹp", 200), 0).is_err());
        assert!(confirms(&d, &msg("xem lại D1234", 200), 0).is_err(), "ma co so 1 khong phai cau dong y");
        assert_eq!(norm_code(" d1234 ").unwrap(), "D1234");
        assert!(norm_code("D12").is_err() && norm_code("../x").is_err());
    }
}

// ---------------- chay that (DCB) ----------------
use crate::mailbox;
use std::time::Duration;

/// Tao / sua nhap. Tra loi: mo khung tra loi (khong gui) de lay nguoi nhan Gmail tu dien -> hien trong ban xem truoc.
pub async fn make(mut d: Draft, edit: Option<String>) -> Result<Draft> {
    if let Some(code) = edit {
        let old = load(&code)?;
        if old.state == "sending" {
            bail!("thư {} đang gửi, không sửa được", old.code);
        }
        d.code = old.code;
        d.created_ms = old.created_ms;
        d.updated_ms = old.updated_ms;
        if d.reply.is_empty() {
            d.reply = old.reply.clone();
        }
        if d.to.is_empty() && d.reply.is_empty() {
            d.to = old.to;
        }
        if d.subject.is_empty() {
            d.subject = old.subject;
        }
        if d.body.trim().is_empty() {
            d.body = old.body;
        }
    }
    if !d.reply.is_empty() {
        let r = mailbox::seen(&d.reply).with_context(|| format!("chưa thấy thư {} — chạy `mail list` / `mail read` trước để lấy đúng mã", d.reply))?;
        d.reply_of = format!("{} <{}> — {}", r.from, r.email, r.subj);
        let mut probe = d.clone();
        probe.to.clear();
        let mut a: serde_json::Value = serde_json::from_str(&compose_arg(&probe, &[]))?;
        a["dry"] = true.into();
        let v = mailbox::call("compose", &a.to_string(), Duration::from_secs(38)).await?;
        d.to = v["to"].as_array().map(|x| x.iter().filter_map(|e| e.as_str()).map(|s| s.to_lowercase()).filter(|s| is_email(s)).collect()).unwrap_or_default();
        if d.to.is_empty() {
            bail!("không xác định được người nhận của thư trả lời — không tạo nháp");
        }
        d.cc.clear();
    }
    if d.code.is_empty() {
        create(d)
    } else {
        update(d)
    }
}

/// Bat dau gui: kiem xac nhan + chot trang thai "sending" (chong gui 2 lan)
pub fn begin_send(code: &str, who: &str, confirm_id: &str) -> Result<Draft> {
    let mut d = load(code)?;
    if d.state == "sending" {
        bail!("thư {} đang được gửi", d.code);
    }
    if who != "Anh (HUD)" {
        if !crate::daemon::valid_owner_order(confirm_id) {
            bail!("cần --confirmed-by <id tin anh xác nhận gửi {}>", d.code);
        }
        if confirm_id == d.because {
            bail!("tin lệnh soạn thư không thay cho xác nhận gửi — anh phải xác nhận SAU khi xem bản xem trước");
        }
        if confirm_used(confirm_id) {
            bail!("tin {confirm_id} đã dùng để xác nhận một lần gửi rồi");
        }
        let m = crate::primary_cli::owner_order(confirm_id)?;
        let others = pending().iter().filter(|x| x.code != d.code && x.updated_ms < m.ts).count();
        confirms(&d, &m, others)?;
        mark_confirm_used(confirm_id);
    }
    d.state = "sending".into();
    save(&mut d)?;
    Ok(d)
}

/// Ket thuc gui: thanh cong -> xoa nhap; loi truoc khi bam Gui -> nhap cho lai (can xac nhan moi);
/// loi sau khi bam Gui -> "chua chac" (anh xem muc Da gui truoc khi gui lai)
pub fn finish_send(mut d: Draft, who: &str, confirm: &str, res: std::result::Result<serde_json::Value, String>) -> std::result::Result<String, String> {
    match res {
        Ok(v) if v["sent"].as_bool() == Some(true) => {
            log_sent(&d, who, confirm, "ĐÃ GỬI");
            remove(&d.code);
            Ok(format!("Đã gửi thư {} tới {}.", d.code, d.to.join(", ")))
        }
        other => {
            let e = match other {
                Ok(v) => format!("kết quả lạ: {v}"),
                Err(e) => e,
            };
            let before_send = e.contains("KHÔNG gửi") || e.contains("không thấy") || e.contains("không mở được") || e.contains("không trả lời sau");
            d.state = if before_send { "wait".into() } else { "uncertain".into() };
            d.updated_ms = now_ms().max(d.updated_ms + 1);
            d.note = if before_send { format!("chưa gửi: {e}") } else { format!("CHƯA CHẮC đã gửi: {e} — xem mục Đã gửi trong Gmail trước khi gửi lại") };
            let _ = save(&mut d);
            log_sent(&d, who, confirm, &d.note.clone());
            Err(format!("Thư {}: {} (cần anh xác nhận lại nếu muốn gửi)", d.code, d.note))
        }
    }
}

pub async fn send(code: &str, who: &str, confirm_id: &str) -> Result<String> {
    let d = begin_send(code, who, confirm_id)?;
    let r = mailbox::call("compose", &compose_arg(&d, &d.to), Duration::from_secs(38)).await.map_err(|e| format!("{e:#}"));
    finish_send(d, who, confirm_id, r).map_err(|e| anyhow::anyhow!(e))
}

pub fn cancel(code: &str, who: &str, because: &str) -> Result<String> {
    let d = load(code)?;
    if d.state == "sending" {
        bail!("thư {} đang gửi, không huỷ được", d.code);
    }
    remove(&d.code);
    let subj = if d.reply.is_empty() { d.subject.clone() } else { format!("Trả lời: {}", d.reply_of) };
    crate::paths::log_line("security.log", &format!("{who} huỷ thư nháp {} tới {} | {subj}{}", d.code, d.to.join(", "), if because.is_empty() { String::new() } else { format!(" (lệnh {because})") }));
    Ok(format!("Đã huỷ thư nháp {}.", d.code))
}

/// Chay 1 viec async tu luong giao dien (HUD) tren luong rieng; ket qua lay bang `take`
pub type Job = std::sync::Arc<std::sync::Mutex<Option<std::result::Result<String, String>>>>;

pub fn spawn_job<F>(f: F) -> Job
where
    F: std::future::Future<Output = Result<String>> + Send + 'static,
{
    let slot: Job = Default::default();
    let s2 = slot.clone();
    std::thread::spawn(move || {
        let r = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string()).and_then(|rt| rt.block_on(f).map_err(|e| format!("{e:#}")));
        *s2.lock().unwrap_or_else(|e| e.into_inner()) = Some(r);
    });
    slot
}

pub fn take(j: &Job) -> Option<std::result::Result<String, String>> {
    j.lock().unwrap_or_else(|e| e.into_inner()).take()
}
