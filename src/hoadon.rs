//! T128: DCB tự gửi hoá đơn cho khách qua Zalo (tắt mặc định).
//! Nguồn việc: web app Google Apps Script của anh (file Code.gs, hàm api_):
//!   ?api=cho-gui → {ok, viec:[{ma, sdt, tenKhach, hoaDon, loiNhan}]}
//!   ?api=pdf&ma=… → {ok, ten, b64}
//!   ?api=da-gui&ma=…&ketQua=ok|loi&loi=… → đánh dấu trên sheet
//! Luật: chỉ gửi đúng SĐT trong việc, chỉ lời nhắn + PDF (không nhắn gì khác), tối đa N tin/giờ,
//! mỗi máy 1 lần (nhớ ở data\state\hoa-don\book.json, kể cả khi script chưa kịp ghi "đã gửi"),
//! ghi security.log từng lần. URL ở module cấu hình hoa-don-macbook.toml; key trong két (DPAPI), không bao giờ in ra.

use anyhow::{anyhow, bail, Context, Result};
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use crate::{config::Config, paths, zalo::session::Session};

/// daemon chạy thử (dry-run): không gọi Zalo, ghi dryrun-sent.log
pub static DRY: AtomicBool = AtomicBool::new(false);

fn dir() -> PathBuf {
    paths::state().join("hoa-don")
}
fn book_file() -> PathBuf {
    dir().join("book.json")
}
pub fn key_file() -> PathBuf {
    paths::secrets().join("hoa-don-key.bin")
}

/// Key của web app (két DPAPI). Không in ra, không ghi log.
fn key() -> Option<String> {
    crate::secret::read(&key_file()).ok().and_then(|b| String::from_utf8(b).ok()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

pub fn set_key(k: &str) -> Result<()> {
    let k = k.trim();
    if k.len() < 8 || k.chars().any(char::is_whitespace) {
        bail!("key phải liền một chuỗi, ít nhất 8 ký tự");
    }
    std::fs::create_dir_all(paths::secrets())?;
    crate::secret::write(&key_file(), k.as_bytes())?;
    paths::log_line("security.log", "Hoá đơn Macbook: đã đặt key web app mới (cất trong két)");
    Ok(())
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
struct Entry {
    at: String,
    /// "dang-gui" (đang gửi dở) | "da-gui" | "loi"
    st: String,
    /// script đã ghi kết quả lên sheet
    reported: bool,
    why: String,
}

#[derive(Serialize, Deserialize, Default)]
struct Book {
    sent: BTreeMap<String, Entry>,
    /// giờ gửi (unix giây) trong 1 giờ gần nhất
    hour: Vec<i64>,
    last_poll: String,
    last_result: String,
    pending: usize,
    /// đã báo anh lỗi gọi script (chỉ báo 1 lần tới khi gọi lại được)
    #[serde(default)]
    down_told: bool,
}

impl Book {
    fn load() -> Book {
        std::fs::read(book_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    fn save(&self) {
        let _ = std::fs::create_dir_all(dir());
        if let Ok(b) = serde_json::to_vec_pretty(self) {
            let _ = paths::write_atomic(&book_file(), &b);
        }
    }
    fn mark(&mut self, ma: &str, st: &str, why: &str) {
        self.sent.insert(ma.to_string(), Entry { at: now(), st: st.into(), reported: false, why: why.into() });
        self.save();
    }
}

fn now() -> String {
    chrono::Local::now().format("%d/%m %H:%M:%S").to_string()
}

/// SĐT Việt Nam → dạng 84… cho Zalo. 0912345678 / 84912345678 / +84 912 345 678 / 912345678 (mất số 0 ở sheet)
pub fn norm_phone(s: &str) -> Option<String> {
    let d: String = s.chars().filter(char::is_ascii_digit).collect();
    match d.len() {
        10 if d.starts_with('0') => Some(format!("84{}", &d[1..])),
        11 if d.starts_with("84") => Some(d),
        9 if !d.starts_with('0') => Some(format!("84{d}")),
        _ => None,
    }
}

/// 0912***678 (log)
fn mask(p84: &str) -> String {
    let local = format!("0{}", p84.strip_prefix("84").unwrap_or(p84));
    let n = local.chars().count();
    if n < 7 {
        return "***".into();
    }
    // T142 A10a: cat theo ky tu (chuoi la khong lam sap)
    let head: String = local.chars().take(4).collect();
    let tail: String = local.chars().skip(n - 3).collect();
    format!("{head}***{tail}")
}

fn sval(v: &Value, k: &str) -> String {
    match v.get(k) {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Null) | None => String::new(),
        Some(o) => o.to_string(),
    }
}

fn http() -> &'static reqwest::Client {
    static C: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    // script.google.com trả 302 sang googleusercontent: reqwest tự theo (tối đa 10 lần)
    C.get_or_init(|| reqwest::Client::builder().connect_timeout(Duration::from_secs(15)).timeout(Duration::from_secs(90)).build().expect("http client"))
}

/// Gọi web app. Lỗi KHÔNG chứa URL (URL có key).
async fn api(url: &str, key: &str, params: &[(&str, &str)]) -> Result<Value> {
    let mut u = url::Url::parse(url.trim()).map_err(|_| anyhow!("URL web app không hợp lệ"))?;
    {
        let mut q = u.query_pairs_mut();
        for (k, v) in params {
            q.append_pair(k, v);
        }
        q.append_pair("key", key);
    }
    let r = http().get(u).send().await.map_err(|e| anyhow!("không gọi được web app: {}", e.without_url()))?;
    if !r.status().is_success() {
        bail!("web app trả HTTP {}", r.status().as_u16());
    }
    let v: Value = r.json().await.map_err(|_| anyhow!("web app không trả JSON (sai URL, hoặc web app chưa deploy quyền \"Bất kỳ ai\")"))?;
    if v.get("ok").and_then(Value::as_bool) != Some(true) {
        bail!("web app báo lỗi: {}", sval(&v, "loi"));
    }
    Ok(v)
}

/// Nơi gửi: Zalo thật, hoặc chạy thử (dry-run) ghi dryrun-sent.log
pub enum Out {
    Zalo(Arc<Session>),
    Dry,
}

impl Out {
    async fn find(&self, p84: &str) -> Result<(String, String)> {
        match self {
            Out::Zalo(s) => s.find_user(p84).await,
            Out::Dry => {
                // sandbox: dry-phones.json {"84…": "uid"}; không có = như Zalo không tìm thấy
                let m: BTreeMap<String, String> = std::fs::read(dir().join("dry-phones.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
                m.get(p84).map(|u| (u.clone(), "Khách (giả)".to_string())).ok_or_else(|| anyhow!("Zalo không tìm thấy nick nào của số này (giả lập)"))
            }
        }
    }
    async fn text(&self, uid: &str, t: &str) -> Result<()> {
        match self {
            Out::Zalo(s) => s.send_text(uid, t).await.map(|_| ()),
            Out::Dry => {
                paths::log_line("dryrun-sent.log", &format!("→ {uid} [hoá đơn: lời nhắn] {}", t.replace('\n', " ⏎ ")));
                Ok(())
            }
        }
    }
    async fn file(&self, uid: &str, f: &Path) -> Result<()> {
        match self {
            Out::Zalo(s) => s.send_file(uid, false, f).await,
            Out::Dry => {
                let n = std::fs::metadata(f).map(|m| m.len()).unwrap_or(0);
                paths::log_line("dryrun-sent.log", &format!("→ {uid} [hoá đơn: file] {} ({n} byte)", f.file_name().and_then(|x| x.to_str()).unwrap_or("?")));
                Ok(())
            }
        }
    }
}

/// Tên file an toàn (không thư mục), luôn .pdf
fn safe_name(ten: &str, ma: &str) -> String {
    let base: String = ten.chars().filter(|c| !matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') && !c.is_control()).collect();
    let base = base.trim().trim_matches('.').to_string();
    let base = if base.is_empty() { format!("Hoa-don-{ma}") } else { base.chars().take(120).collect() };
    if base.to_lowercase().ends_with(".pdf") {
        base
    } else {
        format!("{base}.pdf")
    }
}

fn tmp_pdf(name: &str, bytes: &[u8]) -> Result<PathBuf> {
    let d = dir().join("tmp").join(format!("{}", chrono::Local::now().timestamp_millis()));
    std::fs::create_dir_all(&d)?;
    let f = d.join(name);
    std::fs::write(&f, bytes)?;
    Ok(f)
}

fn drop_tmp(f: &Path) {
    let _ = std::fs::remove_file(f);
    if let Some(p) = f.parent() {
        let _ = std::fs::remove_dir(p);
    }
}

static LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Gửi 1 hoá đơn. Lỗi trước bước gửi lời nhắn = khách chưa nhận gì.
async fn send_one(out: &Out, url: &str, key: &str, b: &mut Book, ma: &str, it: &Value) -> Result<(String, String)> {
    let p84 = norm_phone(&sval(it, "sdt")).ok_or_else(|| anyhow!("SĐT khách không hợp lệ"))?;
    let msg = sval(it, "loiNhan");
    if msg.is_empty() {
        bail!("script không có lời nhắn cho máy này");
    }
    let msg: String = msg.chars().take(2000).collect();
    // tải PDF trước: lỗi thì chưa gửi gì cho khách
    let pdf = api(url, key, &[("api", "pdf"), ("ma", ma)]).await.context("lấy file hoá đơn")?;
    let bytes = base64::engine::general_purpose::STANDARD.decode(sval(&pdf, "b64").as_bytes()).map_err(|_| anyhow!("file hoá đơn hỏng (base64)"))?;
    if !bytes.starts_with(b"%PDF") {
        bail!("file hoá đơn không phải PDF");
    }
    if bytes.len() > 25 * 1024 * 1024 {
        bail!("file hoá đơn quá 25 MB");
    }
    let (uid, zname) = out.find(&p84).await.context("tìm Zalo theo SĐT")?;
    let f = tmp_pdf(&safe_name(&sval(&pdf, "ten"), ma), &bytes)?;
    // tu day khach co the da nhan: ghi "dang-gui" truoc, DCB dung giua chung thi lan sau khong gui lai
    b.mark(ma, "dang-gui", "");
    let r = async {
        out.text(&uid, &msg).await.context("gửi lời nhắn")?;
        out.file(&uid, &f).await.context("đã gửi lời nhắn nhưng lỗi gửi file PDF")
    }
    .await;
    drop_tmp(&f);
    r.map(|_| (uid, zname))
}

/// 1 vòng: hỏi script việc chờ gửi rồi gửi. `force`: chạy cả khi module đang tắt (lệnh chay của anh).
pub async fn tick(out: Out, force: bool) -> Result<String> {
    let cfg = Config::load()?;
    if !cfg.invoice_enabled && !force {
        return Ok("đang tắt".into());
    }
    let url = cfg.invoice_url.trim().to_string();
    if url.is_empty() {
        bail!("chưa có URL web app (agentbot.exe hoa-don bat --url …)");
    }
    let key = key().ok_or_else(|| anyhow!("chưa có key web app (agentbot.exe hoa-don key)"))?;
    let Ok(_g) = LOCK.try_lock() else { return Ok("vòng trước chưa xong".into()) };
    let mut b = Book::load();
    b.last_poll = now();
    let v = match api(&url, &key, &[("api", "cho-gui")]).await {
        Ok(v) => v,
        Err(e) => {
            b.last_result = format!("lỗi: {e:#}");
            if !b.down_told {
                b.down_told = true;
                crate::daemon::log(&format!("Hoá đơn Macbook: không gọi được web app: {e:#}"));
                crate::busy::notify_owner(&format!("Hoá đơn Macbook: em chưa gọi được web app quản lý bán hàng ({e:#}). Em vẫn thử lại mỗi {} phút, gọi lại được sẽ tự gửi tiếp.", cfg.invoice_poll_minutes.max(1)));
            }
            b.save();
            return Err(e);
        }
    };
    b.down_told = false;
    let viec = v.get("viec").and_then(Value::as_array).cloned().unwrap_or_default();
    b.pending = viec.len();
    let (mut sent, mut failed) = (0, 0);
    let max = cfg.invoice_max_per_hour.max(1) as usize;
    let mut capped = false;
    for it in &viec {
        let ma = sval(it, "ma");
        if ma.is_empty() {
            continue;
        }
        let khach = sval(it, "tenKhach");
        let sdt = sval(it, "sdt");
        match b.sent.get(&ma).cloned() {
            Some(e) if e.st == "da-gui" => {
                report(&url, &key, &mut b, &ma, true, "").await;
                continue;
            }
            Some(e) if e.st == "dang-gui" => {
                // lan truoc dung giua luc gui: khong gui lai (khach co the da nhan)
                let why = "DCB dừng giữa lúc gửi, không chắc khách đã nhận; anh xem Zalo của nick bot trước khi đặt lại \"Chờ gửi\"";
                b.mark(&ma, "loi", why);
                fail_notice(&ma, &khach, &sdt, why);
                report(&url, &key, &mut b, &ma, false, why).await;
                failed += 1;
                continue;
            }
            Some(e) if e.st == "loi" && !e.reported => {
                report(&url, &key, &mut b, &ma, false, &e.why).await;
                continue;
            }
            // loi da ghi len sheet ma script lai bao "Chờ gửi" = anh dat lai de gui lai
            _ => {}
        }
        let cut = chrono::Local::now().timestamp() - 3600;
        b.hour.retain(|t| *t > cut);
        if b.hour.len() >= max {
            capped = true;
            break;
        }
        match send_one(&out, &url, &key, &mut b, &ma, it).await {
            Ok((uid, zname)) => {
                b.hour.push(chrono::Local::now().timestamp());
                b.mark(&ma, "da-gui", "");
                paths::log_line("security.log", &format!("Hoá đơn {ma} → khách \"{khach}\" ({}) Zalo uid {uid} \"{zname}\": đã gửi lời nhắn + PDF", mask(&norm_phone(&sdt).unwrap_or_default())));
                report(&url, &key, &mut b, &ma, true, "").await;
                sent += 1;
            }
            Err(e) => {
                let why = format!("{e:#}");
                b.mark(&ma, "loi", &why);
                paths::log_line("security.log", &format!("Hoá đơn {ma} → khách \"{khach}\" ({}): CHƯA gửi được: {why}", mask(&norm_phone(&sdt).unwrap_or(sdt.clone()))));
                fail_notice(&ma, &khach, &sdt, &why);
                report(&url, &key, &mut b, &ma, false, &why).await;
                failed += 1;
            }
        }
    }
    b.last_result = format!(
        "{} việc chờ; gửi {sent}, lỗi {failed}{}",
        viec.len(),
        if capped { format!("; đủ {max} tin/giờ, phần còn lại chờ vòng sau") } else { String::new() }
    );
    b.save();
    if sent + failed > 0 || capped {
        crate::daemon::log(&format!("Hoá đơn Macbook: {}", b.last_result));
    }
    Ok(b.last_result.clone())
}

fn fail_notice(ma: &str, khach: &str, sdt: &str, why: &str) {
    crate::busy::notify_owner(&format!(
        "Chưa gửi được hoá đơn {ma} cho khách {} ({}): {why}.\nSheet ghi \"Lỗi gửi\". Sửa xong anh đặt lại \"Chờ gửi\" là em gửi lại.",
        if khach.is_empty() { "(chưa có tên)" } else { khach },
        if sdt.is_empty() { "chưa có SĐT" } else { sdt }
    ));
}

/// Ghi kết quả lên sheet. "không thấy dòng chờ gửi" = sheet đã đổi trạng thái rồi: coi như xong.
async fn report(url: &str, key: &str, b: &mut Book, ma: &str, ok: bool, why: &str) {
    let why: String = why.chars().take(180).collect();
    let r = api(url, key, &[("api", "da-gui"), ("ma", ma), ("ketQua", if ok { "ok" } else { "loi" }), ("loi", &why)]).await;
    let done = match &r {
        Ok(_) => true,
        Err(e) => e.to_string().contains("không thấy dòng chờ gửi"),
    };
    if let Some(e) = b.sent.get_mut(ma) {
        e.reported = done;
    }
    if let Err(e) = r.as_ref().map(|_| ()).or_else(|e| if done { Ok(()) } else { Err(e) }) {
        crate::daemon::log(&format!("Hoá đơn {ma}: chưa ghi được kết quả lên sheet ({e:#}), vòng sau ghi lại"));
    }
    b.save();
}

/// Gửi thử 1 hoá đơn mẫu, CHỈ cho Zalo của anh (số tìm ra phải là nick chính của anh).
pub async fn thu(out: Out, sdt: &str) -> Result<String> {
    let cfg = Config::load()?;
    let owner = cfg.owner_uid.clone().ok_or_else(|| anyhow!("chưa ghép nick chính của anh"))?;
    let p84 = norm_phone(sdt).ok_or_else(|| anyhow!("SĐT không hợp lệ"))?;
    let (uid, _) = out.find(&p84).await.context("tìm Zalo theo SĐT")?;
    if uid != owner && !cfg.is_owner(&uid) {
        paths::log_line("security.log", &format!("Hoá đơn: lệnh gửi thử tới {} bị từ chối (không phải Zalo của anh)", mask(&p84)));
        bail!("số này không phải Zalo của anh: gửi thử chỉ gửi cho anh");
    }
    let f = tmp_pdf("Hoa-don-mau-MB-TEST.pdf", &sample_pdf())?;
    let msg = format!("[Gửi thử hoá đơn, {}] Cảm ơn anh/chị đã mua Macbook tại cửa hàng. Đây là tin MẪU để anh xem khách sẽ nhận gì: lời nhắn này + file PDF hoá đơn.", now());
    let r = async {
        out.text(&uid, &msg).await.context("gửi lời nhắn")?;
        out.file(&uid, &f).await.context("gửi file PDF")
    }
    .await;
    drop_tmp(&f);
    r?;
    paths::log_line("security.log", &format!("Hoá đơn: đã gửi thử hoá đơn mẫu cho anh ({})", mask(&p84)));
    Ok("Đã gửi thử 1 hoá đơn mẫu (lời nhắn + PDF) cho Zalo của anh.".into())
}

/// PDF 1 trang "HOA DON MAU" (đủ chuẩn để Zalo / trình xem mở được)
pub fn sample_pdf() -> Vec<u8> {
    let content = "BT /F1 22 Tf 72 760 Td (HOA DON MAU - DCB T128) Tj ET\nBT /F1 12 Tf 72 730 Td (Day la file thu, khong phai hoa don that.) Tj ET\n";
    let objs = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>".to_string(),
        format!("<< /Length {} >>\nstream\n{content}endstream", content.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
    ];
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offs = vec![];
    for (i, o) in objs.iter().enumerate() {
        offs.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for o in offs {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).as_bytes());
    out
}

/// Tình trạng cho lệnh `hoa-don status` (không in URL đầy đủ, không in key)
pub fn status() -> String {
    let cfg = Config::load().ok();
    let b = Book::load();
    let host = cfg.as_ref().and_then(|c| url::Url::parse(c.invoice_url.trim()).ok()).and_then(|u| u.host_str().map(str::to_string));
    let count = |st: &str| b.sent.values().filter(|e| e.st == st).count();
    let mut s = format!(
        "Gửi hoá đơn Macbook: {}\nWeb app: {}\nKey: {}\nHỏi mỗi {} phút, tối đa {} tin/giờ\nLần hỏi cuối: {}\nKết quả: {}\nChờ gửi (lần hỏi cuối): {}\nĐã gửi: {} máy · lỗi: {} · gửi trong 1 giờ qua: {}",
        if cfg.as_ref().is_some_and(|c| c.invoice_enabled) { "ĐANG BẬT" } else { "đang tắt" },
        host.unwrap_or_else(|| "chưa đặt".into()),
        if key().is_some() { "đã cất trong két" } else { "chưa có" },
        cfg.as_ref().map(|c| c.invoice_poll_minutes).unwrap_or(2),
        cfg.as_ref().map(|c| c.invoice_max_per_hour).unwrap_or(20),
        if b.last_poll.is_empty() { "chưa" } else { &b.last_poll },
        if b.last_result.is_empty() { "-" } else { &b.last_result },
        b.pending,
        count("da-gui"),
        count("loi"),
        b.hour.iter().filter(|t| **t > chrono::Local::now().timestamp() - 3600).count(),
    );
    let errs: Vec<String> = b.sent.iter().filter(|(_, e)| e.st == "loi").rev().take(5).map(|(m, e)| format!("  {m} ({}): {}", e.at, e.why)).collect();
    if !errs.is_empty() {
        s.push_str("\nLỗi gần đây:\n");
        s.push_str(&errs.join("\n"));
    }
    s.push('\n');
    s
}

/// Lệnh từ CLI qua daemon: hoa-don-thu {sdt, because} · hoa-don-chay {because}. Cần id tin anh đã ký.
pub async fn rpc(op: &str, arg: &str, s: Option<Arc<Session>>) -> Result<String> {
    let a: Value = serde_json::from_str(arg)?;
    let because = sval(&a, "because");
    if !crate::daemon::valid_owner_order(&because) {
        bail!("không có lệnh hợp lệ của anh (because={because})");
    }
    let out = if DRY.load(Ordering::SeqCst) { Out::Dry } else { Out::Zalo(s.ok_or_else(|| anyhow!("Zalo chưa kết nối"))?) };
    let r = match op {
        "hoa-don-thu" => thu(out, &sval(&a, "sdt")).await?,
        "hoa-don-chay" => tick(out, true).await?,
        _ => bail!("lệnh hoá đơn không hỗ trợ: {op}"),
    };
    Ok(format!("{r}\n"))
}

/// Daemon: tới hạn thì chạy 1 vòng (vòng chính gọi mỗi 30 giây)
pub fn due(last: &mut Option<std::time::Instant>) -> bool {
    let Ok(cfg) = Config::load() else { return false };
    if !cfg.invoice_enabled || cfg.invoice_url.trim().is_empty() {
        return false;
    }
    let every = Duration::from_secs(cfg.invoice_poll_minutes.clamp(1, 1440) as u64 * 60);
    if last.is_some_and(|t| t.elapsed() < every) {
        return false;
    }
    *last = Some(std::time::Instant::now());
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn t142_mask_by_chars() {
        assert_eq!(mask("84912345678"), "0912***678");
        assert_eq!(mask("84áéíóúýđ"), "0áéí***úýđ");
        assert_eq!(mask("84"), "***");
    }

    #[test]
    fn phone() {
        assert_eq!(norm_phone("0912345678").as_deref(), Some("84912345678"));
        assert_eq!(norm_phone("+84 912 345 678").as_deref(), Some("84912345678"));
        assert_eq!(norm_phone("912345678").as_deref(), Some("84912345678"));
        assert_eq!(norm_phone("12345"), None);
        assert_eq!(norm_phone("0123"), None);
        assert_eq!(mask("84912345678"), "0912***678");
    }

    #[test]
    fn names() {
        assert_eq!(safe_name("..\\..\\x/y.pdf", "MB-1"), "xy.pdf");
        assert_eq!(safe_name("", "MB-1"), "Hoa-don-MB-1.pdf");
        assert_eq!(safe_name("Hoa don MB-0001", "MB-0001"), "Hoa don MB-0001.pdf");
    }

    #[test]
    fn pdf_ok() {
        let p = sample_pdf();
        assert!(p.starts_with(b"%PDF-1.4"));
        let s = String::from_utf8(p).unwrap();
        let x: usize = s.rsplit("startxref\n").next().unwrap().lines().next().unwrap().parse().unwrap();
        assert!(s[x..].starts_with("xref"));
        // offset obj 1 dung
        let o1: usize = s[x..].lines().nth(3).unwrap()[..10].parse().unwrap();
        assert!(s[o1..].starts_with("1 0 obj"));
    }
}
