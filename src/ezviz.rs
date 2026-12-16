//! t062 — Camera Ezviz qua pyezvizapi 2.9.1.
//! Tai khoan + mat khau anh tu nhap trong app DCB, luu DPAPI (data\secrets\ezviz.json), co trong ket sao luu.
//! Mat khau chi truyen qua stdin cho tools\ezviz\dcb_ezviz.py, khong bao gio ra log / doi so dong lenh.
//! Ma xac minh tren tem cam: TUY CHON. Anh bi ma hoa ma khong co ma -> bao anh tat "ma hoa hinh anh" trong app Ezviz.
use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{Read, Write};
use crate::os::CommandExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const NO_WINDOW: u32 = 0x0800_0000;
pub const ENCRYPT_HINT: &str = "cam đang bật mã hoá hình ảnh, anh tắt trong app Ezviz > cài đặt cam";

#[derive(Serialize, Deserialize, Default, Clone)]
pub struct Creds {
    pub account: String,
    pub password: String,
    /// dinh danh may cai dat (32 hex), tao 1 lan truoc lan dang nhap dau, giu mai
    pub feature_code: String,
    #[serde(default)]
    pub token: Value,
    /// ma xac minh tren tem cam (tuy chon)
    #[serde(default)]
    pub verify_code: String,
    /// 1 = SMS, 3 = email (0 = mac dinh cua thu vien: email)
    #[serde(default)]
    pub mfa_channel: u8,
    /// da dang nhap thanh cong it nhat 1 lan
    #[serde(default)]
    pub ok: bool,
}

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
pub struct Cam {
    pub serial: String,
    pub name: String,
    pub online: bool,
    pub defence: bool,
    pub encrypted: bool,
    #[serde(default)]
    pub last_alarm_time: Option<String>,
    #[serde(default)]
    pub last_alarm_type: Option<String>,
    /// so kenh Ezviz bao (cam 2 mat = 2); null/khong co = 1
    #[serde(default)]
    pub channels: Option<Value>,
}

impl Cam {
    /// So goc xem: cau hinh `ezviz_dual` (danh sach serial, phay) uu tien, khong thi theo so kenh Ezviz bao
    pub fn views(&self, dual_cfg: &str) -> u32 {
        if dual_cfg.split([',', ' ']).any(|s| !s.is_empty() && s.eq_ignore_ascii_case(&self.serial)) {
            return 2;
        }
        let n = match &self.channels {
            Some(Value::Number(n)) => n.as_u64().unwrap_or(1),
            Some(Value::String(s)) => s.trim().parse().unwrap_or(1),
            _ => 1,
        };
        n.clamp(1, 4) as u32
    }
}

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
pub struct Alarm {
    pub id: String,
    #[serde(default)]
    pub time: Value,
    /// moc goc (epoch giay hoac mili giay) - uu tien hon `time`
    #[serde(default)]
    pub time_ms: Value,
    #[serde(default)]
    pub r#type: Value,
    #[serde(default)]
    pub pic: String,
    #[serde(default)]
    pub encrypted: bool,
}

static LOCK: Mutex<()> = Mutex::new(());

fn file() -> PathBuf {
    crate::paths::secrets().join("ezviz.json")
}
pub fn dir() -> PathBuf {
    crate::paths::root().join("tools").join("ezviz")
}
fn py() -> PathBuf {
    dir().join("venv").join("Scripts").join("python.exe")
}
pub fn installed() -> bool {
    py().exists() && dir().join("dcb_ezviz.py").exists()
}
pub fn load() -> Option<Creds> {
    let raw = crate::secret::read(&file()).ok()?;
    serde_json::from_slice(&raw).ok()
}
fn save(c: &Creds) -> Result<()> {
    crate::secret::write(&file(), &serde_json::to_vec(c)?)
}
/// Da co tai khoan dang nhap duoc
pub fn configured() -> bool {
    installed() && load().is_some_and(|c| c.ok)
}
/// Xoa tai khoan Ezviz khoi may (anh bam tren DCB)
pub fn forget() {
    let _ = std::fs::remove_file(file());
    crate::paths::log_line("security.log", "Ezviz: anh xoá tài khoản khỏi DCB");
}

/// Goi cau noi Python (chay an, khong cua so). Token moi duoc luu lai ngay.
fn call(c: &Creds, op: &str, extra: Value, secs: u64) -> Result<Value> {
    anyhow::ensure!(installed(), "chưa cài bộ Ezviz (tools\\ezviz)");
    let mut req = json!({
        "op": op,
        "account": c.account,
        "password": c.password,
        "feature_code": c.feature_code,
        "token": if c.token.is_object() { c.token.clone() } else { Value::Null },
        "verify_code": c.verify_code,
        "mfa_channel": if c.mfa_channel == 0 { Value::Null } else { json!(c.mfa_channel) },
    });
    if let (Some(m), Some(e)) = (req.as_object_mut(), extra.as_object()) {
        for (k, v) in e {
            m.insert(k.clone(), v.clone());
        }
    }
    let mut child = std::process::Command::new(py())
        .args(["-I", "dcb_ezviz.py"])
        .current_dir(dir())
        .env("PYTHONIOENCODING", "utf-8")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .creation_flags(NO_WINDOW)
        .spawn()
        .context("không chạy được Python của bộ Ezviz")?;
    child.stdin.take().ok_or_else(|| anyhow!("stdin"))?.write_all(&serde_json::to_vec(&req)?)?;
    drop(req);
    let mut so = child.stdout.take().ok_or_else(|| anyhow!("stdout"))?;
    let reader = std::thread::spawn(move || {
        let mut s = Vec::new();
        let _ = so.read_to_end(&mut s);
        s
    });
    let t = Instant::now();
    loop {
        if child.try_wait()?.is_some() {
            break;
        }
        if t.elapsed() > Duration::from_secs(secs) {
            let _ = child.kill();
            bail!("Ezviz không trả lời sau {secs} giây");
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let out = reader.join().unwrap_or_default();
    let v: Value = serde_json::from_slice(&out).map_err(|_| anyhow!("bộ Ezviz trả kết quả lạ"))?;
    if v["token"].is_object() {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(mut cur) = load() {
            if cur.account == c.account {
                cur.token = v["token"].clone();
                let _ = save(&cur);
            }
        }
    }
    Ok(v)
}

/// Loi de hieu cho anh
pub fn explain(v: &Value) -> String {
    let r = v["reason"].as_str().unwrap_or("");
    match r {
        "incorrect_username" | "incorrect_password" | "incorrect_credentials" => "sai tài khoản hoặc mật khẩu Ezviz. Nếu tài khoản này đăng nhập bằng Google/Apple/Facebook thì không dùng được: tạo tài khoản Ezviz phụ bằng email + mật khẩu và chia sẻ cam sang".into(),
        "verification_required" => "Ezviz cần mã xác minh (SMS/email) — nhập mã trên app DCB, trang Camera".into(),
        "verification_incorrect" => "mã xác minh sai".into(),
        "verification_expired" => "mã xác minh đã hết hạn, bấm gửi lại mã".into(),
        "verification_rate_limited" => "Ezviz tạm chặn gửi mã vì gửi nhiều quá, đợi một lúc rồi thử lại".into(),
        "verification_attempts_exceeded" => "nhập sai mã quá số lần cho phép, đợi rồi thử lại sau".into(),
        "account_locked" => match v["lock_minutes"].as_i64() {
            Some(m) => format!("tài khoản Ezviz bị khoá tạm {m} phút"),
            None => "tài khoản Ezviz đang bị khoá tạm".into(),
        },
        "captcha_required" | "captcha_incorrect" => "Ezviz đòi nhập mã hình (captcha) — anh đăng nhập 1 lần trong app Ezviz trên điện thoại rồi thử lại sau ít phút".into(),
        "terminal_limit" => "tài khoản Ezviz đủ số thiết bị đăng nhập, vào app Ezviz > Bảo mật > Thiết bị đăng nhập để gỡ bớt".into(),
        "verification_phone_unavailable" => "tài khoản chưa có số điện thoại nhận mã, chọn nhận mã qua email".into(),
        "clock_incorrect" => "giờ trên máy tính bị lệch, chỉnh lại giờ Windows".into(),
        "encrypted" => ENCRYPT_HINT.into(),
        _ => {
            let m = v["msg"].as_str().unwrap_or("lỗi");
            if r.is_empty() { m.to_string() } else { format!("{m} ({r})") }
        }
    }
}

fn need_creds() -> Result<Creds> {
    let c = load().ok_or_else(|| anyhow!("chưa có tài khoản Ezviz: anh nhập trên app DCB, trang Camera"))?;
    anyhow::ensure!(c.ok, "tài khoản Ezviz chưa đăng nhập xong: anh hoàn tất trên app DCB, trang Camera");
    Ok(c)
}

fn checked(v: Value) -> Result<Value> {
    if v["ok"].as_bool() == Some(true) {
        Ok(v)
    } else {
        if v["need_code"].as_bool() == Some(true) {
            mark_need_login();
        }
        bail!("{}", explain(&v))
    }
}

// ---------------- dang nhap (GUI) ----------------

/// Trang thai dang nhap cho trang Camera: (dang chay, cau bao, dang cho ma)
static LOGIN_BUSY: AtomicBool = AtomicBool::new(false);
static LOGIN_MSG: Mutex<(String, bool)> = Mutex::new((String::new(), false));
pub fn login_state() -> (bool, String, bool) {
    let m = LOGIN_MSG.lock().unwrap_or_else(|e| e.into_inner()).clone();
    (LOGIN_BUSY.load(Ordering::SeqCst), m.0, m.1)
}
fn set_msg(s: &str, wait_code: bool) {
    *LOGIN_MSG.lock().unwrap_or_else(|e| e.into_inner()) = (s.into(), wait_code);
}
fn mark_need_login() {
    if let Some(mut c) = load() {
        if c.ok {
            c.ok = false;
            let _ = save(&c);
            crate::busy::notify_owner("Ezviz cần đăng nhập lại (có thể phải nhập mã xác minh): anh mở app DCB, trang Camera.");
        }
    }
}

/// Bat dau dang nhap (chay nen). account/password rong = dung cai da luu (vd khi nhap ma).
pub fn start_login(account: &str, password: &str, code: &str, channel: u8, verify_code: &str) {
    if LOGIN_BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    let (account, password, code, verify_code) = (account.trim().to_string(), password.to_string(), code.trim().to_string(), verify_code.trim().to_string());
    std::thread::spawn(move || {
        set_msg("Đang đăng nhập Ezviz…", false);
        let r = (|| -> Result<(String, bool)> {
            let mut c = {
                let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
                let mut c = load().unwrap_or_default();
                if !account.is_empty() && account != c.account {
                    // tai khoan moi: bo token cu, giu dinh danh may
                    c.account = account.clone();
                    c.token = Value::Null;
                    c.ok = false;
                }
                if !password.is_empty() {
                    c.password = password.clone();
                }
                if c.feature_code.len() != 32 {
                    c.feature_code = (0..16).map(|_| format!("{:02x}", rand::random::<u8>())).collect();
                }
                c.mfa_channel = channel;
                c.verify_code = verify_code.clone();
                anyhow::ensure!(!c.account.is_empty() && !c.password.is_empty(), "nhập tài khoản và mật khẩu Ezviz");
                save(&c)?;
                c
            };
            let v = call(&c, "login", json!({ "code": if code.is_empty() { Value::Null } else { json!(code) } }), 90)?;
            if v["ok"].as_bool() == Some(true) {
                // nha khoa TRUOC khi goi list(): call() cung lay LOCK (std Mutex khong vao lai duoc)
                // -> truoc 15/12 giu khoa o day lam luong dang nhap treo vinh vien ("Dang dang nhap Ezviz..." quay mai)
                {
                    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(mut cur) = load() {
                        cur.ok = true;
                        save(&cur)?;
                        c = cur;
                    }
                }
                crate::paths::log_line("security.log", &format!("Ezviz: anh đăng nhập tài khoản {} trên DCB", mask(&c.account)));
                let n = list().map(|v| v.len()).unwrap_or(0);
                return Ok((format!("Đã đăng nhập Ezviz. Thấy {n} camera."), false));
            }
            if v["need_code"].as_bool() == Some(true) {
                let via = if c.mfa_channel == 1 { "SMS" } else { "email" };
                let sent = if v["code_sent"].as_bool() == Some(true) { format!("Ezviz đã gửi mã qua {via}.") } else { "Ezviz cần mã xác minh.".to_string() };
                return Ok((format!("{sent} Nhập mã vào ô bên dưới rồi bấm Xác nhận mã."), true));
            }
            bail!("{}", explain(&v))
        })();
        match r {
            Ok((m, wait)) => set_msg(&m, wait),
            Err(e) => set_msg(&format!("Chưa đăng nhập được: {e}"), false),
        }
        LOGIN_BUSY.store(false, Ordering::SeqCst);
    });
}

/// "abc@gmail.com" -> "ab…@gmail.com" (log khong ghi day du tai khoan)
fn mask(s: &str) -> String {
    let (a, b) = s.split_once('@').unwrap_or((s, ""));
    let head: String = a.chars().take(2).collect();
    if b.is_empty() { format!("{head}…") } else { format!("{head}…@{b}") }
}
pub fn account_masked() -> Option<String> {
    load().map(|c| mask(&c.account))
}

// ---------------- lenh ----------------

pub fn list() -> Result<Vec<Cam>> {
    let c = need_creds()?;
    let v = checked(call(&c, "list", json!({}), 120)?)?;
    Ok(serde_json::from_value(v["cams"].clone()).unwrap_or_default())
}

pub fn alarms(serial: &str, limit: u32) -> Result<Vec<Alarm>> {
    let c = need_creds()?;
    let v = checked(call(&c, "alarms", json!({"serial": serial, "limit": limit}), 60)?)?;
    Ok(serde_json::from_value(v["alarms"].clone()).unwrap_or_default())
}

/// Tai anh (bao dong / chup) ve `out`. Err voi ENCRYPT_HINT neu bi ma hoa.
pub fn image(serial: &str, url: &str, out: &std::path::Path) -> Result<()> {
    let c = need_creds()?;
    if let Some(d) = out.parent() {
        std::fs::create_dir_all(d)?;
    }
    checked(call(&c, "image", json!({"serial": serial, "url": url, "out": out}), 90)?)?;
    anyhow::ensure!(out.exists(), "không lưu được ảnh");
    Ok(())
}

pub fn snap(serial: &str, out: &std::path::Path) -> Result<()> {
    let c = need_creds()?;
    if let Some(d) = out.parent() {
        std::fs::create_dir_all(d)?;
    }
    checked(call(&c, "snap", json!({"serial": serial, "out": out}), 120)?)?;
    anyhow::ensure!(out.exists(), "không lưu được ảnh");
    Ok(())
}

/// Chup 1 goc (kenh) cua cam ve `out` (cua so cam: ghi de, khong luu kho)
pub fn snap_ch(serial: &str, channel: u32, out: &std::path::Path) -> Result<()> {
    let c = need_creds()?;
    if let Some(d) = out.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = out.with_extension("part.jpg");
    let _ = std::fs::remove_file(&tmp);
    checked(call(&c, "snap", json!({"serial": serial, "channel": channel, "out": tmp}), 120)?)?;
    anyhow::ensure!(tmp.exists(), "không lưu được ảnh");
    std::fs::rename(&tmp, out)?;
    Ok(())
}

pub fn defence(serial: &str, on: bool) -> Result<bool> {
    let c = need_creds()?;
    let v = checked(call(&c, "defence", json!({"serial": serial, "enable": on}), 60)?)?;
    Ok(v["done"].as_bool() == Some(true))
}

/// Chon cam theo ten (khong phan biet hoa thuong, chua chuoi) hoac serial
pub fn pick<'a>(cams: &'a [Cam], q: &str) -> Result<&'a Cam> {
    let ql = q.trim().to_lowercase();
    if let Some(c) = cams.iter().find(|c| c.serial.eq_ignore_ascii_case(q.trim())) {
        return Ok(c);
    }
    let hits: Vec<&Cam> = cams.iter().filter(|c| c.name.to_lowercase().contains(&ql)).collect();
    match hits.len() {
        1 => Ok(hits[0]),
        0 => bail!("không thấy cam \"{q}\" (có: {})", cams.iter().map(|c| c.name.as_str()).collect::<Vec<_>>().join(", ")),
        _ => bail!("có {} cam khớp \"{q}\" ({}), ghi rõ hơn", hits.len(), hits.iter().map(|c| c.name.as_str()).collect::<Vec<_>>().join(", ")),
    }
}

pub fn snap_path(serial: &str) -> PathBuf {
    let now = chrono::Local::now();
    crate::sentry::local_dir().join(now.format("%Y-%m-%d").to_string()).join(format!("ezviz-{serial}-{}.jpg", now.format("%H%M%S")))
}

/// Gio bao dong theo gio may tu moc epoch (chuoi "alarmStartTimeStr" cua Ezviz co khi la 12 tieng, khong AM/PM)
pub fn alarm_local_time(a: &Alarm) -> Option<String> {
    let n = match &a.time_ms {
        Value::Number(n) => n.as_f64()?,
        Value::String(s) => s.trim().parse::<f64>().ok()?,
        _ => return None,
    };
    let ms = if n > 1e12 { n as i64 } else { (n * 1000.0) as i64 };
    chrono::DateTime::from_timestamp_millis(ms).map(|t| t.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M:%S").to_string())
}

pub fn alarm_text(a: &Alarm) -> String {
    let s = |v: &Value| match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        o => o.to_string(),
    };
    let k = s(&a.r#type);
    let t = alarm_local_time(a).unwrap_or_else(|| s(&a.time));
    format!("{}{}", if k.is_empty() || k == "NoAlarm" { "báo động".to_string() } else { k }, if t.is_empty() { String::new() } else { format!(" lúc {t}") })
}

// ---------------- canh cung sentry ----------------

static WATCHING: AtomicBool = AtomicBool::new(false);
/// lan canh Ezviz gan nhat bi loi: cho 5 phut moi thu lai (khong goi Ezviz lien tuc)
static WATCH_FAIL: Mutex<Option<Instant>> = Mutex::new(None);

fn prev_file() -> PathBuf {
    crate::paths::state().join("ezviz-prev-defence.json")
}

/// Khi bat canh phong: bat canh tren cac cam dang tat, nho trang thai cu; moi 30 giay lay bao dong moi.
/// Khi tat canh phong: tra cam ve trang thai cu.
pub fn start_watch(on_alert: fn(&str, Option<&std::path::Path>)) {
    if WATCHING.load(Ordering::SeqCst) || WATCH_FAIL.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|t| t.elapsed() < Duration::from_secs(300)) || !configured() {
        return;
    }
    if WATCHING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        let r = watch(on_alert);
        if let Err(e) = r {
            let first = WATCH_FAIL.lock().unwrap_or_else(|e| e.into_inner()).replace(Instant::now()).is_none();
            crate::paths::log_line("agentbot.log", &format!("Ezviz canh phòng: {e}"));
            if first {
                crate::busy::notify_owner(&format!("Canh phòng: chưa canh được camera Ezviz ({e}). Webcam vẫn canh bình thường; 5 phút nữa em thử lại."));
            }
        } else {
            *WATCH_FAIL.lock().unwrap_or_else(|e| e.into_inner()) = None;
        }
        restore_defence();
        WATCHING.store(false, Ordering::SeqCst);
    });
}

fn watch(on_alert: fn(&str, Option<&std::path::Path>)) -> Result<()> {
    let cams = list()?;
    // nho trang thai cu (chi lan dau; neu DCB khoi dong lai giua chung thi giu file cu)
    if !prev_file().exists() {
        let prev: std::collections::BTreeMap<String, bool> = cams.iter().map(|c| (c.serial.clone(), c.defence)).collect();
        crate::paths::write_atomic(&prev_file(), serde_json::to_string(&prev)?.as_bytes())?;
    }
    for c in cams.iter().filter(|c| c.online && !c.defence) {
        match defence(&c.serial, true) {
            Ok(_) => crate::paths::log_line("agentbot.log", &format!("Ezviz: bật canh trên cam {}", c.name)),
            Err(e) => crate::paths::log_line("agentbot.log", &format!("Ezviz: không bật canh được cam {}: {e}", c.name)),
        }
    }
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    for c in &cams {
        for a in alarms(&c.serial, 10).unwrap_or_default() {
            seen.insert(a.id);
        }
    }
    let mut last_sent: std::collections::HashMap<String, Instant> = Default::default();
    let mut told_encrypt = false;
    let mut fails = 0u32;
    crate::paths::log_line("agentbot.log", &format!("Ezviz canh phòng: theo dõi {} cam, 30 giây/lần", cams.len()));
    while crate::sentry::is_on() {
        for _ in 0..30 {
            if !crate::sentry::is_on() {
                return Ok(());
            }
            std::thread::sleep(Duration::from_secs(1));
        }
        for c in &cams {
            let list = match alarms(&c.serial, 5) {
                Ok(l) => {
                    fails = 0;
                    l
                }
                Err(e) => {
                    fails += 1;
                    if fails == 10 {
                        crate::busy::notify_owner(&format!("Canh phòng: không lấy được báo động từ Ezviz ({e}). Em vẫn thử tiếp."));
                    }
                    continue;
                }
            };
            for a in list.into_iter().rev() {
                if a.id.is_empty() || !seen.insert(a.id.clone()) {
                    continue;
                }
                if last_sent.get(&c.serial).is_some_and(|t| t.elapsed() < Duration::from_secs(60)) {
                    continue;
                }
                last_sent.insert(c.serial.clone(), Instant::now());
                let text = format!("CẢNH BÁO canh phòng: camera Ezviz \"{}\" {}.", c.name, alarm_text(&a));
                let mut path = None;
                if !a.pic.is_empty() {
                    let p = crate::sentry::local_dir().join(chrono::Local::now().format("%Y-%m-%d").to_string()).join(format!("ezviz-{}-{}.jpg", c.serial, chrono::Local::now().format("%H%M%S")));
                    match image(&c.serial, &a.pic, &p) {
                        Ok(()) => path = Some(p),
                        Err(e) => {
                            let es = e.to_string();
                            if es.contains(ENCRYPT_HINT) && !told_encrypt {
                                told_encrypt = true;
                                crate::busy::notify_owner(&format!("Ảnh báo động của cam \"{}\" bị mã hoá: {ENCRYPT_HINT} (hoặc nhập mã xác minh trên tem cam ở app DCB, trang Camera).", c.name));
                            }
                        }
                    }
                }
                on_alert(&text, path.as_deref());
            }
        }
    }
    Ok(())
}

/// DCB khoi dong lai khi canh phong da tat: con file trang thai cu thi tra cam ve
pub fn restore_if_pending() {
    if prev_file().exists() && configured() && !WATCHING.load(Ordering::SeqCst) {
        restore_defence();
    }
}

/// Tra cam ve trang thai canh truoc khi bat canh phong
fn restore_defence() {
    let Ok(s) = std::fs::read_to_string(prev_file()) else { return };
    let prev: std::collections::BTreeMap<String, bool> = serde_json::from_str(&s).unwrap_or_default();
    let mut ok = true;
    for (serial, was) in prev.iter().filter(|(_, w)| !**w) {
        if let Err(e) = defence(serial, *was) {
            ok = false;
            crate::paths::log_line("agentbot.log", &format!("Ezviz: chưa trả được cam {serial} về trạng thái cũ: {e}"));
        }
    }
    if ok {
        let _ = std::fs::remove_file(prev_file());
        crate::paths::log_line("agentbot.log", "Ezviz: đã trả các cam về trạng thái canh trước đó");
    } else {
        crate::busy::notify_owner("Canh phòng đã tắt nhưng em chưa trả được 1 số cam Ezviz về trạng thái cũ (vẫn đang bật canh trên cam). Anh tắt trong app Ezviz nếu cần.");
    }
}

/// Trang thai cho Primary / HUD
pub fn status_text() -> String {
    if !installed() {
        return "Ezviz: chưa cài bộ công cụ.\n".into();
    }
    match load() {
        None => "Ezviz: chưa có tài khoản (anh nhập trên app DCB, trang Camera).\n".into(),
        Some(c) if !c.ok => format!("Ezviz: tài khoản {} chưa đăng nhập xong (cần hoàn tất trên app DCB, trang Camera).\n", mask(&c.account)),
        Some(c) => format!("Ezviz: đã đăng nhập {}{}{}.\n", mask(&c.account), if c.verify_code.is_empty() { "" } else { ", có mã xác minh cam" }, if WATCHING.load(Ordering::SeqCst) { ", đang canh cùng canh phòng" } else { "" }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers() {
        assert_eq!(mask("nguoidung@gmail.com"), "ng…@gmail.com");
        assert_eq!(mask("0968"), "09…");
        let cams = vec![
            Cam { serial: "BA1".into(), name: "Cổng trước".into(), ..Default::default() },
            Cam { serial: "BA2".into(), name: "Phòng khách".into(), ..Default::default() },
        ];
        assert_eq!(pick(&cams, "cổng").unwrap().serial, "BA1");
        assert_eq!(pick(&cams, "ba2").unwrap().serial, "BA2");
        assert!(pick(&cams, "bếp").is_err());
        assert!(explain(&json!({"reason": "encrypted"})).contains("mã hoá hình ảnh"));
        let a = Alarm { id: "1".into(), time: json!("2026-12-15 10:00:00"), r#type: json!("Phát hiện người"), ..Default::default() };
        assert_eq!(alarm_text(&a), "Phát hiện người lúc 2026-12-15 10:00:00");
    }

    /// Chay that cau noi Python (khong mang, khong tai khoan): cargo test --lib bridge -- --ignored
    #[test]
    #[ignore]
    fn bridge() {
        let c = Creds { password: "khong-duoc-lo".into(), ..Default::default() };
        let v = call(&c, "xx", json!({}), 60).unwrap();
        assert_eq!(v["reason"], "bad_op");
        assert!(!v.to_string().contains("khong-duoc-lo"));
        let v = call(&Creds::default(), "list", json!({}), 60).unwrap();
        assert_eq!(v["ok"], false);
        assert!(v["msg"].as_str().unwrap().contains("Login"));
    }
}
