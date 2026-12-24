//! t113 P0 — bộ nạp plugin DLL (anh chọn DLL 19/12/2026).
//!
//! `<thư mục app>\plugins\<tên>\<tên>.dll` = bản dev thả vào. Lõi chép sang `plugins\<tên>\ban\<băm>\<tên>.dll` rồi nạp
//! bản chép (file thả vào không bị khoá → thay nóng được). Mỗi plugin có 1 luồng riêng; mọi hàm của DLL
//! (init, call, stop) chạy trên luồng đó, lõi chờ có giới hạn thời gian. Quá giờ → TREO: tắt, không dỡ DLL
//! (luồng còn kẹt trong DLL), để nguyên tới lần khởi động lại DCB.
//!
//! An toàn khi DLL lỗi bộ nhớ thật (không bắt được): trước khi nạp/selftest ghi `state\plugin-dang-nap.json`,
//! và trước MỖI lệnh ghi `state\plugin-dang-goi-<tên>.json` (nhật ký: plugin, bản, lệnh, giờ). DCB khởi động lại
//! (watchdog `DCB.exe --watchdog`) mà còn dấu → bản đó vừa làm sập DCB → bỏ bản đó, quay về bản trước, báo anh.
//! Văng / treo 2 lần trong 10 phút → KHOÁ plugin, chờ dev thả bản sửa (anh 19/12).
//!
//! Kiểm định trước khi nạp (anh 19/12 19:43: "hoạt động bình thường không bị reload mới cho nạp"):
//! bản mới chạy thử trong TIẾN TRÌNH RIÊNG `agentbot.exe plugin-check` (nạp, ABI + manifest, selftest, gọi từng lệnh
//! không tham số, chạy ngâm 30 giây, đo bộ nhớ, dừng + dỡ) với lõi giả (nhắn anh / HUD chỉ ghi lại, kv trong hộp cát).
//! Chỉ bản ĐẠT mới chép vào DCB; KHÔNG ĐẠT → không nạp, báo HUD + Zalo: plugin, bản, bước, lỗi.
use anyhow::{anyhow, bail, Result};
use dcb_plugin_sdk::{Host, Manifest, ABI_VERSION, SDK_SIG};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::ffi::{c_char, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::paths;

const INIT_SECS: u64 = 20;
/// chạy ngâm khi kiểm định (giây); DCB_PLUGIN_SOAK đổi được khi chạy test
const SOAK_SECS: u64 = 30;
/// bộ nhớ tiến trình kiểm định tăng quá mức này trong lúc ngâm → rò bộ nhớ
const MEM_LIMIT_MB: f64 = 256.0;
/// văng / treo 2 lần trong khoảng này → khoá plugin
const LOCK_WINDOW_MS: i64 = 600_000;

fn soak_secs() -> u64 {
    std::env::var("DCB_PLUGIN_SOAK").ok().and_then(|v| v.parse().ok()).unwrap_or(SOAK_SECS)
}
const STOP_SECS: u64 = 10;
const MAX_TIMEOUT: u64 = 1800;

pub fn root() -> PathBuf {
    paths::root().join("plugins")
}

fn plog(text: &str) {
    paths::log_line("agentbot.log", &format!("PLUGIN | {text}"));
}

fn sec(text: &str) {
    paths::log_line("security.log", &format!("plugin: {text}"));
}

// ───────────── trạng thái lưu đĩa ─────────────

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Ban {
    pub hash: String,
    pub version: String,
    pub at: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct Saved {
    #[serde(default = "yes")]
    enabled: bool,
    #[serde(default)]
    current: String,
    #[serde(default)]
    history: Vec<Ban>,
    /// bản bị loại (lỗi selftest, làm sập DCB, anh quay về bản cũ): không tự nạp lại
    #[serde(default)]
    bad: Vec<String>,
    /// kết quả kiểm định từng bản (mới nhất cuối, giữ 10)
    #[serde(default)]
    checks: Vec<Check>,
    /// lần văng DCB / treo do plugin (giữ 10)
    #[serde(default)]
    incidents: Vec<Incident>,
    /// khác rỗng = KHOÁ (lý do): không tự nạp gì, chờ dev thả bản sửa hoặc `plugins unlock`
    #[serde(default)]
    locked: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Check {
    pub hash: String,
    pub version: String,
    pub ok: bool,
    /// bước dừng lại (hoặc "xong")
    pub step: String,
    pub reason: String,
    pub at: String,
    pub secs: u64,
    pub mem_mb: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Incident {
    pub hash: String,
    pub version: String,
    /// "sập" | "treo"
    pub kind: String,
    /// lúc đang làm gì
    pub when: String,
    pub at: String,
    pub at_ms: i64,
}

fn yes() -> bool {
    true
}

impl Default for Saved {
    fn default() -> Self {
        Saved { enabled: true, current: String::new(), history: vec![], bad: vec![], checks: vec![], incidents: vec![], locked: String::new() }
    }
}

fn saved_path(name: &str) -> PathBuf {
    root().join(name).join("state.json")
}

fn load_saved(name: &str) -> Saved {
    std::fs::read(saved_path(name)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn store_saved(name: &str, s: &Saved) {
    let _ = paths::write_atomic(&saved_path(name), &serde_json::to_vec_pretty(s).unwrap_or_default());
}

fn ban_dll(name: &str, hash: &str) -> PathBuf {
    root().join(name).join("ban").join(hash).join(format!("{name}.dll"))
}

pub fn hash_file(p: &Path) -> Result<String> {
    use sha2::{Digest, Sha256};
    let b = std::fs::read(p)?;
    let h = Sha256::digest(&b);
    Ok(h.iter().take(8).map(|x| format!("{x:02x}")).collect())
}

// ───────────── nạp DLL ─────────────

type FAbi = unsafe extern "C" fn() -> u32;
type FMan = unsafe extern "C" fn() -> *mut c_char;
type FInit = unsafe extern "C" fn(*const Host) -> i32;
type FCall = unsafe extern "C" fn(*const c_char) -> *mut c_char;
type FStop = unsafe extern "C" fn();
type FFree = unsafe extern "C" fn(*mut c_char);

#[derive(Clone, Copy)]
struct Fns {
    init: FInit,
    call: FCall,
    stop: FStop,
    free: FFree,
}

/// Plugin nào đang gọi lõi + quyền đã khai (Box giữ cố định tới khi dỡ)
struct Ctx {
    name: String,
    perms: Vec<String>,
}

enum Job {
    Init(usize, mpsc::Sender<i32>),
    Call(String, mpsc::Sender<String>),
    Stop(mpsc::Sender<()>),
}

struct Live {
    tx: mpsc::Sender<Job>,
    thread: Option<std::thread::JoinHandle<()>>,
    /// giu DLL nap (luong plugin cung giu 1 ban)
    _lib: Arc<libloading::Library>,
    host: *mut Host,
    ctx: *mut Ctx,
    hash: String,
    man: Manifest,
    at: chrono::DateTime<chrono::Local>,
    /// 1 lenh 1 luc: luong plugin chay lan luot, khong khoa thi lenh xep hang bi tinh gio tu luc xep (bao TREO oan)
    /// va 2 lenh dung chung 1 file dau "dang goi" (lenh xong truoc xoa dau cua lenh dang chay)
    calls: Arc<Mutex<()>>,
}
// con trỏ host/ctx chỉ lõi giữ, plugin đọc qua Host; Library là Send+Sync
unsafe impl Send for Live {}

unsafe fn take_str(p: *mut c_char, free: FFree) -> String {
    if p.is_null() {
        return String::new();
    }
    let s = CStr::from_ptr(p).to_string_lossy().into_owned();
    free(p);
    s
}

fn worker(fns: Fns, lib: Arc<libloading::Library>, rx: mpsc::Receiver<Job>) {
    let _keep = lib; // DLL còn nạp chừng nào luồng còn chạy
    for job in rx {
        match job {
            Job::Init(host, reply) => {
                let rc = unsafe { (fns.init)(host as *const Host) };
                let _ = reply.send(rc);
            }
            Job::Call(req, reply) => {
                let out = match CString::new(req) {
                    Ok(c) => unsafe { take_str((fns.call)(c.as_ptr()), fns.free) },
                    Err(_) => json!({"ok": false, "err": "yêu cầu có ký tự 0"}).to_string(),
                };
                let _ = reply.send(out);
            }
            Job::Stop(ack) => {
                unsafe { (fns.stop)() };
                let _ = ack.send(());
                break;
            }
        }
    }
}

/// Mở DLL, kiểm ABI + manifest, init trên luồng riêng
fn open(path: &Path, expect: Option<&str>) -> Result<Live> {
    let lib = unsafe { libloading::Library::new(path) }.map_err(|e| anyhow!("không nạp được DLL: {e}"))?;
    let (abi, man, fns) = unsafe {
        let abi: FAbi = *lib.get::<FAbi>(b"dcb_abi\0").map_err(|_| anyhow!("DLL không phải plugin DCB (thiếu dcb_abi)"))?;
        let v = abi();
        if v != ABI_VERSION {
            bail!("DLL dùng ABI {v}, lõi cần ABI {ABI_VERSION}: build lại plugin bằng SDK hiện tại");
        }
        let get = |n: &[u8]| lib.get::<*const c_void>(n).map(|s| *s).map_err(|_| anyhow!("DLL thiếu hàm {}", String::from_utf8_lossy(&n[..n.len() - 1])));
        let man: FMan = std::mem::transmute(get(b"dcb_manifest\0")?);
        let fns = Fns {
            init: std::mem::transmute::<*const c_void, FInit>(get(b"dcb_init\0")?),
            call: std::mem::transmute::<*const c_void, FCall>(get(b"dcb_call\0")?),
            stop: std::mem::transmute::<*const c_void, FStop>(get(b"dcb_stop\0")?),
            free: std::mem::transmute::<*const c_void, FFree>(get(b"dcb_free\0")?),
        };
        (v, take_str(man(), fns.free), fns)
    };
    let _ = abi;
    let man: Manifest = serde_json::from_str(&man).map_err(|e| anyhow!("manifest sai: {e}"))?;
    if man.sdk != SDK_SIG {
        bail!("DLL không build bằng SDK của dev (sdk = \"{}\")", man.sdk);
    }
    if man.name.is_empty() || !man.name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        bail!("tên plugin không hợp lệ: \"{}\"", man.name);
    }
    if let Some(e) = expect {
        if man.name != e {
            bail!("DLL khai tên \"{}\" nhưng nằm trong thư mục \"{e}\"", man.name);
        }
    }
    if let Some(p) = man.perms.iter().find(|p| !["hud.event", "zalo.owner", "kv", "log"].contains(&p.as_str())) {
        bail!("manifest xin quyền lõi không có: {p}");
    }
    let ctx = Box::into_raw(Box::new(Ctx { name: man.name.clone(), perms: man.perms.clone() }));
    let host = Box::into_raw(Box::new(Host { abi: ABI_VERSION, ctx: ctx as *const c_void, call: host_call, free: host_free }));
    let lib = Arc::new(lib);
    let (tx, rx) = mpsc::channel();
    let l2 = lib.clone();
    let thread = std::thread::Builder::new().name(format!("plugin-{}", man.name)).spawn(move || worker(fns, l2, rx))?;
    let mut live = Live { tx, thread: Some(thread), _lib: lib, host, ctx, hash: String::new(), man, at: chrono::Local::now(), calls: Arc::new(Mutex::new(())) };
    let (rtx, rrx) = mpsc::channel();
    live.tx.send(Job::Init(host as usize, rtx)).map_err(|_| anyhow!("luồng plugin chết"))?;
    match rrx.recv_timeout(Duration::from_secs(INIT_SECS)) {
        Ok(0) => Ok(live),
        Ok(rc) => {
            close(&mut live);
            bail!("plugin init lỗi (mã {rc})")
        }
        Err(_) => {
            leak(live);
            bail!("plugin init quá {INIT_SECS} giây (TREO)")
        }
    }
}

/// Dừng luồng rồi mới dỡ DLL. Luồng không dừng kịp → để nguyên (không FreeLibrary)
fn close(live: &mut Live) -> bool {
    let (atx, arx) = mpsc::channel();
    let ok = live.tx.send(Job::Stop(atx)).is_ok() && arx.recv_timeout(Duration::from_secs(STOP_SECS)).is_ok();
    if ok {
        if let Some(t) = live.thread.take() {
            let _ = t.join();
        }
        unsafe {
            drop(Box::from_raw(live.host));
            drop(Box::from_raw(live.ctx));
        }
        live.host = std::ptr::null_mut();
        live.ctx = std::ptr::null_mut();
    }
    ok
}

/// Luồng kẹt trong DLL: giữ DLL + Host sống mãi (dỡ là sập)
fn leak(live: Live) {
    std::mem::forget(live);
}

fn unload(mut live: Live) {
    if close(&mut live) {
        drop(live); // Arc<Library> cuối cùng → FreeLibrary
    } else {
        plog(&format!("{} dừng không kịp: giữ DLL tới lần khởi động lại DCB", live.man.name));
        leak(live);
    }
}

// ───────────── lõi phục vụ plugin (Host.call) ─────────────

fn reply(r: Result<String>) -> *mut c_char {
    let v = match r {
        Ok(s) => json!({"ok": true, "out": s}),
        Err(e) => json!({"ok": false, "err": e.to_string()}),
    };
    CString::new(v.to_string().replace('\0', "")).map(|c| c.into_raw()).unwrap_or(std::ptr::null_mut())
}

unsafe extern "C" fn host_free(s: *mut c_char) {
    if !s.is_null() {
        drop(CString::from_raw(s));
    }
}

unsafe extern "C" fn host_call(ctx: *const c_void, req: *const c_char) -> *mut c_char {
    let r = std::panic::catch_unwind(|| {
        if ctx.is_null() || req.is_null() {
            return reply(Err(anyhow!("thiếu ctx/yêu cầu")));
        }
        let c = &*(ctx as *const Ctx);
        let v: Value = match serde_json::from_str(&CStr::from_ptr(req).to_string_lossy()) {
            Ok(v) => v,
            Err(e) => return reply(Err(anyhow!("yêu cầu JSON sai: {e}"))),
        };
        reply(serve(c, &v))
    });
    r.unwrap_or_else(|_| reply(Err(anyhow!("lõi lỗi khi phục vụ plugin"))))
}

fn text_of(v: &Value) -> Result<String> {
    let t = v["text"].as_str().unwrap_or("").trim();
    if t.is_empty() {
        bail!("thiếu text");
    }
    Ok(t.chars().take(2000).collect())
}

fn serve(c: &Ctx, v: &Value) -> Result<String> {
    let op = v["op"].as_str().unwrap_or("");
    let need = match op {
        "log" => None,
        "hud.event" => Some("hud.event"),
        "zalo.owner" => Some("zalo.owner"),
        "kv.get" | "kv.set" => Some("kv"),
        _ => bail!("lõi không có lệnh \"{op}\""),
    };
    if let Some(p) = need {
        if !c.perms.iter().any(|x| x == p) {
            sec(&format!("{} gọi \"{op}\" nhưng không khai quyền {p} → từ chối", c.name));
            bail!("plugin {} không khai quyền {p}", c.name);
        }
    }
    if let Some(d) = CHECK_DIR.get() {
        // tiến trình kiểm định: không nhắn ai, không ghi log DCB, kv trong hộp cát
        return match op {
            "kv.get" | "kv.set" => kv_op(&d.join("kv.json"), op, v),
            _ => {
                let t = text_of(v).unwrap_or_default();
                let line = format!("{} {op}: {}\n", chrono::Local::now().format("%H:%M:%S"), t.chars().take(300).collect::<String>());
                let _ = std::fs::OpenOptions::new().create(true).append(true).open(d.join("ghi.txt")).and_then(|mut f| std::io::Write::write_all(&mut f, line.as_bytes()));
                Ok(if op == "zalo.owner" { "(kiểm định: không gửi)".into() } else { String::new() })
            }
        };
    }
    match op {
        "log" => {
            plog(&format!("{}: {}", c.name, text_of(v)?));
            Ok(String::new())
        }
        "hud.event" => {
            plog(&format!("{} · {}", c.name, text_of(v)?));
            Ok(String::new())
        }
        "zalo.owner" => {
            let t = text_of(v)?;
            sec(&format!("{} nhắn anh: {}", c.name, t.chars().take(120).collect::<String>()));
            crate::busy::notify_owner(&format!("[{}] {t}", c.name));
            Ok("đã xếp gửi".into())
        }
        "kv.get" | "kv.set" => kv_op(&root().join(&c.name).join("data").join("kv.json"), op, v),
        _ => unreachable!(),
    }
}

/// Hộp cát của tiến trình kiểm định (chỉ đặt trong `agentbot.exe plugin-check`)
static CHECK_DIR: OnceLock<PathBuf> = OnceLock::new();

fn kv_op(f: &Path, op: &str, v: &Value) -> Result<String> {
    let key = v["key"].as_str().unwrap_or("");
    if key.is_empty() || key.len() > 80 {
        bail!("key rỗng hoặc quá dài");
    }
    let mut m: BTreeMap<String, String> = std::fs::read(f).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    if op == "kv.get" {
        return Ok(m.get(key).cloned().unwrap_or_default());
    }
    let val = v["val"].as_str().unwrap_or("");
    if val.len() > 100_000 {
        bail!("giá trị quá 100 KB");
    }
    m.insert(key.into(), val.into());
    std::fs::create_dir_all(f.parent().unwrap())?;
    paths::write_atomic(f, &serde_json::to_vec_pretty(&m)?)?;
    Ok(String::new())
}

// ───────────── sổ plugin ─────────────

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
pub enum St {
    /// đã nạp, chạy bình thường
    Loaded,
    Error,
    Off,
    Hung,
    /// chưa có bản nào
    Empty,
    /// văng / treo 2 lần trong 10 phút: chờ dev
    Locked,
}

impl St {
    pub fn label(self) -> &'static str {
        match self {
            St::Loaded => "ĐÃ NẠP",
            St::Error => "LỖI",
            St::Off => "TẮT",
            St::Hung => "TREO",
            St::Empty => "CHƯA CÓ BẢN",
            St::Locked => "KHOÁ",
        }
    }
}

struct Entry {
    saved: Saved,
    live: Option<Live>,
    st: St,
    err: String,
    /// đã thử nạp bản `current` lúc khởi động (lỗi thì không thử lại mỗi 5 giây)
    tried: String,
    /// đang kiểm định bản mới (mã băm)
    checking: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Info {
    pub name: String,
    pub version: String,
    pub st: St,
    pub err: String,
    pub hash: String,
    pub commands: Vec<String>,
    pub perms: Vec<String>,
    pub about: String,
    pub service: bool,
    pub enabled: bool,
    pub loaded_at: String,
    /// có bản cũ để quay về
    pub prev: Option<String>,
    /// khác rỗng = KHOÁ (lý do)
    pub locked: String,
    /// đang kiểm định bản mới (mã băm)
    pub checking: String,
    /// kiểm định gần nhất (mới nhất trước, tối đa 5)
    pub checks: Vec<Check>,
    /// lần văng / treo (mới nhất trước, tối đa 5)
    pub incidents: Vec<Incident>,
}

fn reg() -> &'static Mutex<BTreeMap<String, Entry>> {
    static R: OnceLock<Mutex<BTreeMap<String, Entry>>> = OnceLock::new();
    R.get_or_init(|| Mutex::new(BTreeMap::new()))
}

/// Chỉ 1 việc nạp/dỡ chạy một lúc (quét nền, CLI, trang PLUGIN)
fn op_lock() -> std::sync::MutexGuard<'static, ()> {
    static L: Mutex<()> = Mutex::new(());
    L.lock().unwrap_or_else(|e| e.into_inner())
}

fn lock() -> std::sync::MutexGuard<'static, BTreeMap<String, Entry>> {
    reg().lock().unwrap_or_else(|e| e.into_inner())
}

fn entry<'a>(m: &'a mut BTreeMap<String, Entry>, name: &str) -> &'a mut Entry {
    m.entry(name.to_string()).or_insert_with(|| {
        let saved = load_saved(name);
        let st = if !saved.locked.is_empty() { St::Locked } else if !saved.enabled { St::Off } else if saved.current.is_empty() { St::Empty } else { St::Error };
        Entry { saved, live: None, st, err: String::new(), tried: String::new(), checking: String::new() }
    })
}

fn prev_of(name: &str, s: &Saved) -> Option<Ban> {
    s.history.iter().rev().find(|b| b.hash != s.current && !s.bad.contains(&b.hash) && ban_dll(name, &b.hash).is_file()).cloned()
}

pub fn list() -> Vec<Info> {
    let mut m = lock();
    for name in dirs() {
        entry(&mut m, &name);
    }
    m.iter()
        .map(|(name, e)| {
            let man = e.live.as_ref().map(|l| l.man.clone());
            let cur = e.saved.history.iter().rev().find(|b| b.hash == e.saved.current);
            Info {
                name: name.clone(),
                version: man.as_ref().map(|m| m.version.clone()).or_else(|| cur.map(|b| b.version.clone())).unwrap_or_default(),
                st: e.st,
                err: e.err.clone(),
                hash: e.saved.current.clone(),
                commands: man.as_ref().map(|m| m.commands.clone()).unwrap_or_default(),
                perms: man.as_ref().map(|m| m.perms.clone()).unwrap_or_default(),
                about: man.as_ref().map(|m| m.about.clone()).unwrap_or_default(),
                service: man.as_ref().is_some_and(|m| m.service),
                enabled: e.saved.enabled,
                loaded_at: e.live.as_ref().map(|l| l.at.format("%d/%m %H:%M").to_string()).unwrap_or_default(),
                prev: prev_of(name, &e.saved).map(|b| {
                    // cùng số phiên bản với bản đang chạy: thêm mã băm để anh phân biệt
                    if cur.is_some_and(|c| c.version == b.version) { format!("{} · {}", b.version, &b.hash[..6.min(b.hash.len())]) } else { b.version }
                }),
                locked: e.saved.locked.clone(),
                checking: e.checking.clone(),
                checks: e.saved.checks.iter().rev().take(5).cloned().collect(),
                incidents: e.saved.incidents.iter().rev().take(5).cloned().collect(),
            }
        })
        .collect()
}

fn dirs() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(root())
        .map(|it| it.flatten().filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| !n.starts_with('_') && !n.starts_with('.')).collect())
        .unwrap_or_default();
    v.sort();
    v
}

fn marker_load() -> PathBuf {
    paths::state().join("plugin-dang-nap.json")
}

fn marker_call(name: &str) -> PathBuf {
    paths::state().join(format!("plugin-dang-goi-{name}.json"))
}

/// Nạp 1 bản (đã nằm trong ban\<hash>) thay cho bản đang chạy. Lỗi → giữ bản cũ, loại bản mới.
fn activate(name: &str, hash: &str, why: &str) -> Result<String> {
    let dll = ban_dll(name, hash);
    if !dll.is_file() {
        bail!("không thấy bản {hash} của {name}");
    }
    // T142 B6: file co the bi trao giua luc kiem dinh va luc nap: kiem lai ma bam ngay truoc khi nap
    let now = hash_file(&dll)?;
    if now != hash {
        sec(&format!("plugin {name}: file bản {hash} đã bị đổi (mã băm hiện {now}) → không nạp"));
        bail!("file bản {hash} của {name} đã bị đổi sau khi kiểm định, không nạp");
    }
    let _ = paths::write_atomic(&marker_load(), json!({"name": name, "hash": hash}).to_string().as_bytes());
    let r = (|| -> Result<Live> {
        let mut live = open(&dll, Some(name))?;
        live.hash = hash.to_string();
        let to = Duration::from_secs(20);
        match call_live(&live, &json!({"cmd": "__selftest", "args": []}).to_string(), to) {
            Ok(v) if v["ok"].as_bool() == Some(true) => Ok(live),
            Ok(v) => {
                unload(live);
                bail!("selftest lỗi: {}", v["err"].as_str().unwrap_or("?"))
            }
            Err(e) => {
                leak(live);
                bail!("selftest: {e}")
            }
        }
    })();
    let _ = std::fs::remove_file(marker_load());
    let mut m = lock();
    let e = entry(&mut m, name);
    match r {
        Ok(live) => {
            let ver = live.man.version.clone();
            let old = e.live.take();
            e.live = Some(live);
            e.st = St::Loaded;
            e.err.clear();
            e.tried = hash.to_string();
            if !e.saved.history.iter().any(|b| b.hash == hash) {
                e.saved.history.push(Ban { hash: hash.into(), version: ver.clone(), at: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string() });
                if e.saved.history.len() > 10 {
                    e.saved.history.remove(0);
                }
            }
            let changed = e.saved.current != hash;
            e.saved.current = hash.to_string();
            store_saved(name, &e.saved);
            drop(m);
            if let Some(o) = old {
                unload(o);
            }
            let msg = format!("{name} {ver} đã nạp ({why})");
            if changed || why != "khởi động" {
                plog(&msg);
            }
            Ok(msg)
        }
        Err(err) => {
            if !e.saved.bad.contains(&hash.to_string()) {
                e.saved.bad.push(hash.to_string());
            }
            e.tried = hash.to_string();
            store_saved(name, &e.saved);
            let keep = e.live.as_ref().map(|l| l.man.version.clone());
            if keep.is_none() {
                e.st = St::Error;
            }
            e.err = format!("bản {hash}: {err}");
            drop(m);
            let msg = match keep {
                Some(v) => format!("{name}: bản mới lỗi ({err}), vẫn chạy bản {v}"),
                None => format!("{name}: nạp lỗi ({err})"),
            };
            plog(&format!("lỗi · {msg}"));
            if why != "khởi động" {
                crate::busy::notify_owner(&format!("Plugin {msg}"));
            }
            Err(anyhow!(msg))
        }
    }
}

/// Bản dev thả vào plugins\<tên>\<tên>.dll → chép sang ban\<hash>\ → KIỂM ĐỊNH trong tiến trình riêng → ĐẠT mới nạp
fn install_drop(name: &str, src: &Path, hash: &str) -> Result<String> {
    let dst = ban_dll(name, hash);
    if !dst.is_file() {
        std::fs::create_dir_all(dst.parent().unwrap())?;
        std::fs::copy(src, &dst)?;
    }
    {
        let mut m = lock();
        entry(&mut m, name).checking = hash.to_string();
    }
    plog(&format!("{name}: đang kiểm định bản mới {} (chạy thử {} giây trong tiến trình riêng)", &hash[..6.min(hash.len())], soak_secs()));
    let ck = verify(name, hash);
    let mut m = lock();
    let e = entry(&mut m, name);
    e.checking.clear();
    e.saved.checks.push(ck.clone());
    if e.saved.checks.len() > 10 {
        e.saved.checks.remove(0);
    }
    if !ck.ok {
        if !e.saved.bad.contains(&hash.to_string()) {
            e.saved.bad.push(hash.to_string());
        }
        e.tried = hash.to_string();
        e.err = format!("bản {} kiểm định KHÔNG ĐẠT ở bước {}: {}", ck.version, ck.step, ck.reason);
        if e.live.is_none() && e.saved.locked.is_empty() {
            e.st = St::Error;
        }
        let keep = e.live.as_ref().map(|l| l.man.version.clone());
        store_saved(name, &e.saved);
        drop(m);
        let msg = format!(
            "Plugin {name} {}: kiểm định KHÔNG ĐẠT, KHÔNG nạp. Bước: {}. Lỗi: {}.{}",
            ck.version,
            ck.step,
            ck.reason,
            keep.map(|v| format!(" DCB vẫn chạy bản {v}.")).unwrap_or_default()
        );
        plog(&format!("lỗi · {msg}"));
        sec(&msg);
        crate::busy::notify_owner(&msg);
        bail!("{msg}");
    }
    store_saved(name, &e.saved);
    drop(m);
    plog(&format!("{name} {}: kiểm định ĐẠT ({} giây, bộ nhớ +{:.0} MB)", ck.version, ck.secs, ck.mem_mb));
    let r = activate(name, hash, "bản mới, đã kiểm định")?;
    let mut m = lock();
    let e = entry(&mut m, name);
    if !e.saved.locked.is_empty() {
        e.saved.locked.clear();
        store_saved(name, &e.saved);
        drop(m);
        sec(&format!("{name}: mở khoá — bản sửa {} đã kiểm định ĐẠT", ck.version));
    }
    Ok(r)
}

fn check_exe() -> PathBuf {
    std::env::var_os("DCB_PLUGIN_CHECK_EXE").map(PathBuf::from).unwrap_or_else(|| std::env::current_exe().unwrap_or_default().with_file_name("agentbot.exe"))
}

/// Chạy `agentbot.exe plugin-check` (ẩn, không cửa sổ) và đọc kết quả. Tiến trình con chết = DLL làm sập.
fn verify(name: &str, hash: &str) -> Check {
    use std::os::windows::process::CommandExt;
    let t0 = Instant::now();
    let dir = paths::state().join("plugin-kiem").join(format!("{name}-{hash}"));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    let out = dir.join("ket-qua.json");
    let mut ck = Check { hash: hash.into(), version: "?".into(), at: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(), ..Default::default() };
    let child = std::process::Command::new(check_exe())
        .args(["plugin-check", "--name", name, "--dll"])
        .arg(ban_dll(name, hash))
        .arg("--out")
        .arg(&out)
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    let mut child = match child {
        Ok(c) => c,
        Err(e) => {
            ck.step = "mở tiến trình kiểm định".into();
            ck.reason = format!("không chạy được {}: {e}", check_exe().display());
            return ck;
        }
    };
    let deadline = Duration::from_secs(soak_secs() + 240);
    let code = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st.code(),
            Ok(None) if t0.elapsed() > deadline => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(200)),
            Err(_) => break None,
        }
    };
    ck.secs = t0.elapsed().as_secs();
    let v: Value = std::fs::read(&out).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
    ck.version = v["version"].as_str().filter(|s| !s.is_empty()).unwrap_or("?").to_string();
    ck.step = v["step"].as_str().unwrap_or("khởi động tiến trình kiểm định").to_string();
    ck.mem_mb = v["mem_mb"].as_f64().unwrap_or(0.0);
    if v["done"].as_bool() == Some(true) {
        ck.ok = v["ok"].as_bool() == Some(true);
        ck.reason = v["reason"].as_str().unwrap_or("").to_string();
    } else {
        ck.ok = false;
        ck.reason = match code {
            None => format!("quá {} giây không xong (TREO) — đã dừng tiến trình kiểm định", deadline.as_secs()),
            Some(c) => format!("DLL làm SẬP tiến trình kiểm định (mã thoát 0x{:08X})", c as u32),
        };
    }
    let _ = std::fs::remove_dir_all(dir.join("hop-cat"));
    ck
}

fn mem_mb() -> f64 {
    use windows_sys::Win32::System::{ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS}, Threading::GetCurrentProcess};
    let mut c: PROCESS_MEMORY_COUNTERS = unsafe { std::mem::zeroed() };
    c.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    // SAFETY: c đủ kích thước, handle tiến trình hiện tại
    if unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) } != 0 {
        c.WorkingSetSize as f64 / 1_048_576.0
    } else {
        0.0
    }
}

/// Tiến trình con `agentbot.exe plugin-check`: chạy thử 1 DLL, ghi tiến độ + kết quả ra `out`. Trả mã thoát.
pub fn check_child(dll: &Path, name: &str, out: &Path) -> i32 {
    let sandbox = out.parent().unwrap_or(Path::new(".")).join("hop-cat");
    let _ = std::fs::create_dir_all(&sandbox);
    let _ = CHECK_DIR.set(sandbox);
    let t0 = Instant::now();
    let write = |step: &str, version: &str, done: Option<(bool, &str)>, mem: f64| {
        let v = json!({"step": step, "version": version, "done": done.is_some(), "ok": done.map(|d| d.0), "reason": done.map(|d| d.1), "mem_mb": mem, "secs": t0.elapsed().as_secs()});
        let _ = paths::write_atomic(out, v.to_string().as_bytes());
    };
    let fail = |step: &str, version: &str, why: &str, mem: f64| {
        write(step, version, Some((false, why)), mem);
        2
    };
    let step = "nạp DLL, kiểm ABI + manifest";
    write(step, "", None, 0.0);
    let live = match open(dll, Some(name)) {
        Ok(l) => l,
        Err(e) => return fail(step, "", &e.to_string(), 0.0),
    };
    let version = live.man.version.clone();
    let to = Duration::from_secs(match live.man.timeout_secs {
        0 => 60,
        x => x.min(120),
    });
    let ok_call = |live: &Live, cmd: &str, step: &str| -> std::result::Result<(), String> {
        write(step, &live.man.version, None, 0.0);
        match call_live(live, &json!({"cmd": cmd, "args": []}).to_string(), if cmd == "__selftest" { Duration::from_secs(20) } else { to }) {
            Err(e) => Err(e.to_string()),
            Ok(v) if v["panic"].as_bool() == Some(true) => Err(format!("panic: {}", v["err"].as_str().unwrap_or("?"))),
            Ok(v) if cmd == "__selftest" && v["ok"].as_bool() != Some(true) => Err(format!("selftest báo lỗi: {}", v["err"].as_str().unwrap_or("?"))),
            Ok(_) => Ok(()),
        }
    };
    if let Err(e) = ok_call(&live, "__selftest", "selftest") {
        leak(live);
        return fail("selftest", &version, &e, 0.0);
    }
    for c in live.man.commands.clone() {
        let st = format!("gọi lệnh \"{c}\" (không tham số)");
        if let Err(e) = ok_call(&live, &c, &st) {
            leak(live);
            return fail(&st, &version, &e, 0.0);
        }
    }
    // chạy ngâm: selftest mỗi 2 giây, đo bộ nhớ
    let soak = soak_secs();
    let st = format!("chạy ngâm {soak} giây");
    let mem0 = mem_mb();
    let ts = Instant::now();
    let mut n = 0;
    while ts.elapsed() < Duration::from_secs(soak) {
        n += 1;
        if let Err(e) = ok_call(&live, "__selftest", &st) {
            leak(live);
            return fail(&st, &version, &format!("lần {n}: {e}"), mem_mb() - mem0);
        }
        let grow = mem_mb() - mem0;
        if grow > MEM_LIMIT_MB {
            leak(live);
            return fail(&st, &version, &format!("bộ nhớ tăng {grow:.0} MB (giới hạn {MEM_LIMIT_MB:.0} MB): rò bộ nhớ"), grow);
        }
        std::thread::sleep(Duration::from_secs(2));
    }
    let grow = mem_mb() - mem0;
    let st = "dừng + dỡ DLL";
    write(st, &version, None, grow);
    let mut live = live;
    if !close(&mut live) {
        leak(live);
        return fail(st, &version, &format!("plugin không dừng trong {STOP_SECS} giây"), grow);
    }
    drop(live);
    write("xong", &version, Some((true, "")), grow);
    0
}

/// Quét 1 lượt: bản mới thả vào, và nạp bản hiện hành lúc khởi động
pub fn scan() {
    let _g = op_lock();
    for name in dirs() {
        let (enabled, current, bad, has_live, st, tried, locked) = {
            let mut m = lock();
            let e = entry(&mut m, &name);
            (e.saved.enabled, e.saved.current.clone(), e.saved.bad.clone(), e.live.is_some(), e.st, e.tried.clone(), !e.saved.locked.is_empty())
        };
        if !enabled || st == St::Hung {
            continue;
        }
        if locked {
            // KHOÁ: không tự nạp lại bản nào; chỉ bản dev mới thả vào (khác mọi bản đã có) được kiểm định
            let drop_dll = root().join(&name).join(format!("{name}.dll"));
            if let Ok(h) = hash_file(&drop_dll) {
                let known = { lock().get(&name).is_some_and(|e| e.saved.history.iter().any(|b| b.hash == h)) };
                if h != current && !bad.contains(&h) && tried != h && !known {
                    let _ = install_drop(&name, &drop_dll, &h);
                }
            }
            continue;
        }
        let drop_dll = root().join(&name).join(format!("{name}.dll"));
        if drop_dll.is_file() {
            if let Ok(h) = hash_file(&drop_dll) {
                if h != current && !bad.contains(&h) && tried != h {
                    let _ = install_drop(&name, &drop_dll, &h);
                    continue;
                }
            }
        }
        if !has_live && !current.is_empty() && tried != current {
            let _ = activate(&name, &current, "khởi động");
        }
    }
}

/// Ghi 1 lần văng / treo; 2 lần trong 10 phút → KHOÁ. Trả về true nếu vừa khoá.
fn add_incident(s: &mut Saved, hash: &str, kind: &str, when: &str) -> bool {
    let now = chrono::Local::now();
    let version = s.history.iter().find(|b| b.hash == hash).map(|b| b.version.clone()).unwrap_or_else(|| "?".into());
    s.incidents.push(Incident { hash: hash.into(), version, kind: kind.into(), when: when.into(), at: now.format("%Y-%m-%d %H:%M:%S").to_string(), at_ms: now.timestamp_millis() });
    if s.incidents.len() > 10 {
        s.incidents.remove(0);
    }
    let recent = s.incidents.iter().filter(|x| now.timestamp_millis() - x.at_ms <= LOCK_WINDOW_MS).count();
    if recent >= 2 && s.locked.is_empty() {
        s.locked = format!("văng / treo {recent} lần trong 10 phút (lần cuối {} lúc {}): chờ dev sửa", kind, now.format("%H:%M"));
        return true;
    }
    false
}

/// DCB thoát êm (anh bấm Thoát hẳn / Windows tắt): xoá dấu "đang gọi" để lần sau không đổ cho plugin
pub fn clear_call_markers() {
    if let Ok(it) = std::fs::read_dir(paths::state()) {
        for e in it.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.starts_with("plugin-dang-goi-") && n.ends_with(".json") {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}

/// DCB vừa khởi động: còn dấu đang nạp / đang gọi → DLL đó làm sập DCB lần trước
pub fn recover() {
    // dev đang cài (system-busy.txt mới < 10 phút): DCB bị dừng từ ngoài, không phải plugin làm sập
    let installing = std::fs::metadata(paths::state().join("system-busy.txt")).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|e| e.as_secs() < 600);
    let mut hits: Vec<(String, String, String)> = vec![];
    if let Ok(b) = std::fs::read(marker_load()) {
        if let Ok(v) = serde_json::from_slice::<Value>(&b) {
            hits.push((v["name"].as_str().unwrap_or("").into(), v["hash"].as_str().unwrap_or("").into(), "lúc đang nạp".into()));
        }
        let _ = std::fs::remove_file(marker_load());
    }
    if let Ok(it) = std::fs::read_dir(paths::state()) {
        for e in it.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.starts_with("plugin-dang-goi-") && n.ends_with(".json") {
                if let Ok(v) = std::fs::read(e.path()).map_err(anyhow::Error::from).and_then(|b| Ok(serde_json::from_slice::<Value>(&b)?)) {
                    let cmd = v["cmd"].as_str().unwrap_or("");
                    let at = v["at"].as_str().unwrap_or("");
                    let when = if cmd.is_empty() { "lúc đang chạy lệnh".to_string() } else { format!("lúc đang chạy lệnh \"{cmd}\"{}", if at.is_empty() { String::new() } else { format!(" ({at})") }) };
                    hits.push((v["name"].as_str().unwrap_or("").into(), v["hash"].as_str().unwrap_or("").into(), when));
                }
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    for (name, hash, when) in hits {
        if name.is_empty() || hash.is_empty() || name.starts_with('_') {
            continue;
        }
        if installing {
            plog(&format!("{name}: DCB dừng {when} trong lúc đang cài bản mới → không tính là plugin làm sập"));
            continue;
        }
        let mut s = load_saved(&name);
        let ver0 = s.history.iter().find(|b| b.hash == hash).map(|b| b.version.clone()).unwrap_or_default();
        if !s.bad.contains(&hash) {
            s.bad.push(hash.clone());
        }
        let back = if s.current == hash {
            let p = prev_of(&name, &s);
            s.current = p.as_ref().map(|b| b.hash.clone()).unwrap_or_default();
            p
        } else {
            None
        };
        // cùng số phiên bản: kèm mã băm để phân biệt
        let same = back.as_ref().is_some_and(|b| b.version == ver0);
        let tag = |v: &str, h: &str| if same || v.is_empty() { format!("{} · {}", if v.is_empty() { "?" } else { v }, &h[..6.min(h.len())]) } else { v.to_string() };
        let ver = tag(&ver0, &hash);
        let back = back.map(|b| tag(&b.version, &b.hash));
        let locked = add_incident(&mut s, &hash, "sập", &when);
        store_saved(&name, &s);
        if let Some(e) = lock().get_mut(&name) {
            e.saved = s.clone();
            e.tried.clear();
            if locked {
                e.st = St::Locked;
            }
        }
        let mut msg = format!(
            "DCB vừa văng do plugin {name} {ver} ({when}). Watchdog đã chạy lại DCB, em đã tắt bản {ver}{}",
            back.map(|v| format!(", đã quay lại bản {v}")).unwrap_or_else(|| " (chưa có bản cũ để quay về)".into())
        );
        if locked {
            msg.push_str(&format!(". Plugin {name} văng 2 lần trong 10 phút nên đã KHOÁ, chờ dev sửa"));
        }
        sec(&msg);
        plog(&format!("lỗi · {msg}"));
        crate::busy::notify_owner(&format!("{msg}."));
    }
}

/// Tiến trình này là DCB (bộ nạp plugin chạy ở đây)
static IN_DCB: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Số thứ tự bản sao DLL khi chạy plugin tại chỗ trong DCB
static RUN_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// Lượt phục hồi + nạp plugin đầu tiên sau khi DCB khởi động đã xong
static READY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Gọi lệnh plugin từ bất cứ đâu: trong DCB thì gọi thẳng, ở `agentbot.exe` thì nhờ DCB qua zrpc.
/// Lõi dùng hàm này thay cho mã tính năng đã chuyển ra plugin (t113 P1).
pub fn invoke(cmd: &str, args: &[&str]) -> Result<String> {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    if IN_DCB.load(std::sync::atomic::Ordering::SeqCst) {
        // DCB vừa khởi động: chờ lượt nạp plugin đầu tiên (tối đa 20 giây) để HUD không phải đợi lượt thử lại
        let t0 = std::time::Instant::now();
        while !READY.load(std::sync::atomic::Ordering::SeqCst) && t0.elapsed() < Duration::from_secs(20) {
            std::thread::sleep(Duration::from_millis(200));
        }
        return run(cmd, &args);
    }
    if crate::daemon::running_instance().is_none() {
        // DCB không chạy (vd hook phiên Claude lúc máy vừa bật): nạp bản đang dùng ngay trong tiến trình này
        return invoke_local(cmd, &args, None);
    }
    let out = crate::zrpc::call_wait("plugin-run", &json!({"cmd": cmd, "args": args}).to_string(), MAX_TIMEOUT + 60)?;
    match out.strip_prefix("Lỗi: ") {
        Some(e) => bail!("{}", e.trim()),
        None => Ok(out),
    }
}

/// Việc dài chỉ CLI dùng (sửa ảnh nhiều lượt, cắt khung video tải về): chạy plugin ngay trong tiến trình
/// agentbot.exe này như trước khi tách plugin — không chiếm luồng plugin của DCB, không bị giới hạn 30 phút,
/// DLL có lỗi cũng không kéo sập DCB.
pub fn invoke_here(cmd: &str, args: &[&str]) -> Result<String> {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    invoke_local(cmd, &args, Some(Duration::from_secs(6 * 3600)))
}

/// Bản DLL đang dùng (đã qua kiểm định, đang bật, không khoá) của mọi plugin: (tên, đường dẫn).
/// restore::backup chép vào bộ cài trên NAS để cài lại Win vẫn có đủ tính năng.
pub fn approved_dlls() -> Vec<(String, PathBuf)> {
    dirs()
        .into_iter()
        .filter_map(|name| {
            let s = load_saved(&name);
            let p = ban_dll(&name, &s.current);
            (s.enabled && !s.current.is_empty() && s.locked.is_empty() && p.is_file()).then_some((name, p))
        })
        .collect()
}

/// Như invoke_here, kèm dòng tiến độ: plugin ghi từng dòng vào state\plugin-progress-<key>.txt
/// (progress_writer), tiến trình gọi đọc dòng mới mỗi 0,25 giây và chuyển cho `progress`.
pub fn invoke_here_progress(cmd: &str, args: &[&str], key: &str, progress: &dyn Fn(String)) -> Result<String> {
    let f = progress_file(key);
    let _ = std::fs::remove_file(&f);
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let c = cmd.to_string();
    let h = std::thread::spawn(move || invoke_local(&c, &args, Some(Duration::from_secs(6 * 3600))));
    let mut seen = 0usize;
    let pump = |seen: &mut usize| {
        if let Ok(t) = std::fs::read_to_string(&f) {
            let lines: Vec<&str> = t.lines().collect();
            for l in lines.iter().skip(*seen) {
                progress(l.to_string());
            }
            *seen = lines.len();
        }
    };
    while !h.is_finished() {
        pump(&mut seen);
        std::thread::sleep(Duration::from_millis(250));
    }
    pump(&mut seen);
    let _ = std::fs::remove_file(&f);
    h.join().map_err(|_| anyhow!("plugin {cmd} văng"))?
}

fn progress_file(key: &str) -> PathBuf {
    let k: String = key.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
    crate::paths::state().join(format!("plugin-progress-{k}.txt"))
}

/// Cho plugin: ghi 1 dòng tiến độ (thêm vào cuối file) để invoke_here_progress chuyển cho người gọi
pub fn progress_writer(key: &str) -> impl Fn(String) {
    let f = progress_file(key);
    move |line: String| {
        use std::io::Write;
        if let Ok(mut h) = std::fs::OpenOptions::new().create(true).append(true).open(&f) {
            let _ = writeln!(h, "{}", line.replace(['\r', '\n'], " "));
        }
    }
}

/// Nạp bản plugin DCB đang dùng (đã qua kiểm định, không khoá, không phải plugin thường trực)
/// vào tiến trình agentbot.exe này, chạy 1 lệnh rồi dỡ.
fn invoke_local(cmd: &str, args: &[String], limit: Option<Duration>) -> Result<String> {
    for name in dirs() {
        let s = load_saved(&name);
        if !s.enabled || s.current.is_empty() || !s.locked.is_empty() {
            continue;
        }
        let src = ban_dll(&name, &s.current);
        // Trong DCB, bộ nạp có thể đang giữ đúng file DLL này: nạp lại cùng file sẽ dùng chung module (chung ô
        // plugin) và đè lên bản đang chạy. Nên trong DCB nạp từ 1 bản sao riêng, xong thì bỏ bản sao.
        let copy = if IN_DCB.load(std::sync::atomic::Ordering::SeqCst) {
            let d = crate::paths::state().join("plugin-run");
            let _ = std::fs::create_dir_all(&d);
            let n = RUN_SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let c = d.join(format!("{name}-{}-{n}.dll", std::process::id()));
            if std::fs::copy(&src, &c).is_err() {
                continue;
            }
            Some(c)
        } else {
            None
        };
        let drop_copy = |c: &Option<PathBuf>| {
            if let Some(c) = c {
                let _ = std::fs::remove_file(c);
            }
        };
        let Ok(live) = open(copy.as_deref().unwrap_or(&src), Some(&name)) else {
            drop_copy(&copy);
            continue;
        };
        if live.man.service || !live.man.commands.iter().any(|c| c == cmd) {
            unload(live);
            drop_copy(&copy);
            continue;
        }
        let to = limit.unwrap_or(Duration::from_secs(match live.man.timeout_secs {
            0 => 60,
            x => x.min(MAX_TIMEOUT),
        }));
        let r = call_live(&live, &json!({"cmd": cmd, "args": args}).to_string(), to);
        match r {
            Ok(v) => {
                unload(live);
                drop_copy(&copy);
                return if v["ok"].as_bool() == Some(true) { Ok(v["out"].as_str().unwrap_or("").to_string()) } else { Err(anyhow!("{}", v["err"].as_str().unwrap_or("plugin báo lỗi"))) };
            }
            Err(e) => {
                leak(live);
                return Err(e);
            }
        }
    }
    bail!("không có plugin nào nhận lệnh \"{cmd}\" (chưa có bản đã qua kiểm định trong {})", root().display())
}

/// Chạy nền trong DCB: phục hồi sau sập, nạp, rồi quét mỗi 5 giây
pub fn start() {
    IN_DCB.store(true, std::sync::atomic::Ordering::SeqCst);
    let _ = std::fs::create_dir_all(root());
    let _ = std::thread::Builder::new().name("plugins".into()).spawn(|| {
        recover();
        loop {
            scan();
            READY.store(true, std::sync::atomic::Ordering::SeqCst);
            std::thread::sleep(Duration::from_secs(5));
        }
    });
}

fn call_live(live: &Live, req: &str, to: Duration) -> Result<Value> {
    let (rtx, rrx) = mpsc::channel();
    live.tx.send(Job::Call(req.to_string(), rtx)).map_err(|_| anyhow!("luồng plugin đã dừng"))?;
    let s = rrx.recv_timeout(to).map_err(|e| match e {
        mpsc::RecvTimeoutError::Timeout => anyhow!("quá {} giây không trả lời (TREO)", to.as_secs()),
        mpsc::RecvTimeoutError::Disconnected => anyhow!("luồng plugin đã dừng"),
    })?;
    serde_json::from_str(&s).map_err(|e| anyhow!("plugin trả JSON sai: {e}"))
}

/// Chạy lệnh của plugin (CLI `agentbot.exe <lệnh> ...`)
pub fn run(cmd: &str, args: &[String]) -> Result<String> {
    let (name, tx, to, hash, at, calls) = {
        let m = lock();
        let Some((name, e)) = m.iter().find(|(_, e)| e.live.as_ref().is_some_and(|l| l.man.commands.iter().any(|c| c == cmd))) else {
            let off = m.iter().find(|(_, e)| e.live.is_none() && e.st != St::Empty).map(|(n, e)| format!(" (plugin {n} đang {})", e.st.label())).unwrap_or_default();
            bail!("không có plugin nào nhận lệnh \"{cmd}\"{off}");
        };
        let l = e.live.as_ref().unwrap();
        let t = match l.man.timeout_secs {
            0 => 60,
            x => x.min(MAX_TIMEOUT),
        };
        (name.clone(), l.tx.clone(), Duration::from_secs(t), l.hash.clone(), l.at, Arc::clone(&l.calls))
    };
    let _one = calls.lock().unwrap_or_else(|e| e.into_inner());
    // cho toi luot: ban plugin luc xep hang van con nap? (lenh truoc treo / vua nap lai -> khong goi vao ban cu)
    if !lock().get(&name).and_then(|e| e.live.as_ref()).is_some_and(|l| l.hash == hash && l.at == at) {
        bail!("plugin {name} vừa dừng hoặc nạp lại, thử lại lệnh \"{cmd}\"");
    }
    let req = json!({"cmd": cmd, "args": args}).to_string();
    // nhật ký: DCB văng giữa chừng → lần khởi động sau biết đúng plugin + lệnh
    let _ = paths::write_atomic(&marker_call(&name), json!({"name": name, "hash": hash, "cmd": cmd, "at": chrono::Local::now().format("%H:%M:%S").to_string()}).to_string().as_bytes());
    let (rtx, rrx) = mpsc::channel();
    let r = tx.send(Job::Call(req, rtx)).map_err(|_| anyhow!("luồng plugin đã dừng")).and_then(|_| {
        // chi het gio moi la TREO; luong da dung (dung/nap lai chen truoc) khong phai treo
        rrx.recv_timeout(to).map_err(|e| match e {
            mpsc::RecvTimeoutError::Timeout => anyhow!("TREO"),
            mpsc::RecvTimeoutError::Disconnected => anyhow!("luồng plugin đã dừng"),
        })
    });
    if !matches!(&r, Err(e) if e.to_string() == "TREO") {
        let _ = std::fs::remove_file(marker_call(&name));
    }
    match r {
        Ok(s) => {
            let v: Value = serde_json::from_str(&s).map_err(|e| anyhow!("plugin trả JSON sai: {e}"))?;
            if v["panic"].as_bool() == Some(true) {
                plog(&format!("lỗi · {name}: {}", v["err"].as_str().unwrap_or("panic")));
            }
            if v["ok"].as_bool() == Some(true) {
                Ok(v["out"].as_str().unwrap_or("").to_string())
            } else {
                bail!("{}", v["err"].as_str().unwrap_or("plugin báo lỗi"))
            }
        }
        Err(e) if e.to_string() == "TREO" => {
            let mut m = lock();
            let en = entry(&mut m, &name);
            // chi bo dung ban dang treo, khong dung vao ban moi vua nap thay
            if en.live.as_ref().is_some_and(|l| l.hash == hash && l.at == at) {
                if let Some(l) = en.live.take() {
                    leak(l);
                }
            }
            en.st = St::Hung;
            en.err = format!("lệnh {cmd} chạy quá {} giây", to.as_secs());
            let locked = add_incident(&mut en.saved, &hash, "treo", &format!("lệnh \"{cmd}\" quá {} giây", to.as_secs()));
            store_saved(&name, &en.saved);
            drop(m);
            // treo không phải sập: bỏ dấu để lần khởi động sau không tính thêm 1 lần sập
            let _ = std::fs::remove_file(marker_call(&name));
            plog(&format!("lỗi · {name} TREO: lệnh {cmd} quá {} giây, đã tắt plugin (DLL giữ tới lần khởi động lại DCB)", to.as_secs()));
            if locked {
                let msg = format!("Plugin {name} văng / treo 2 lần trong 10 phút nên đã KHOÁ, chờ dev sửa.");
                sec(&msg);
                crate::busy::notify_owner(&msg);
            }
            bail!("plugin {name} không trả lời sau {} giây: đã tắt (TREO)", to.as_secs())
        }
        Err(e) => Err(e),
    }
}

/// Bật / Tắt / Nạp lại / Quay bản cũ
pub fn act(action: &str, name: &str) -> Result<String> {
    let _g = op_lock();
    if !root().join(name).is_dir() {
        bail!("không có plugin \"{name}\"");
    }
    if matches!(action, "enable" | "reload" | "rollback") {
        let l = { entry(&mut lock(), name).saved.locked.clone() };
        if !l.is_empty() {
            bail!("plugin {name} đang KHOÁ ({l}). Dev thả bản sửa (tự kiểm định), hoặc `plugins unlock {name}` / nút Mở khoá");
        }
    }
    match action {
        "unlock" => {
            let mut m = lock();
            let e = entry(&mut m, name);
            if e.saved.locked.is_empty() {
                return Ok(format!("Plugin {name} không bị khoá."));
            }
            e.saved.locked.clear();
            e.tried.clear();
            if e.st == St::Locked {
                e.st = if e.saved.current.is_empty() { St::Empty } else { St::Error };
            }
            store_saved(name, &e.saved);
            drop(m);
            sec(&format!("mở khoá plugin {name} (tay)"));
            plog(&format!("{name} đã mở khoá"));
            Ok(format!("Đã mở khoá {name}; lần quét tới sẽ nạp lại bản hiện hành."))
        }
        "disable" => {
            let old = {
                let mut m = lock();
                let e = entry(&mut m, name);
                e.saved.enabled = false;
                store_saved(name, &e.saved);
                e.st = St::Off;
                e.live.take()
            };
            if let Some(l) = old {
                unload(l);
            }
            plog(&format!("{name} đã tắt"));
            Ok(format!("Đã tắt plugin {name}."))
        }
        "enable" | "reload" => {
            let (cur, old) = {
                let mut m = lock();
                let e = entry(&mut m, name);
                e.saved.enabled = true;
                store_saved(name, &e.saved);
                if e.st == St::Hung && action == "reload" {
                    bail!("plugin {name} đang TREO: khởi động lại DCB rồi mới nạp lại được");
                }
                (e.saved.current.clone(), if action == "reload" { e.live.take() } else { None })
            };
            if let Some(l) = old {
                unload(l);
            }
            if cur.is_empty() {
                return Ok(format!("Đã bật {name}; chưa có bản nào để nạp."));
            }
            if action == "enable" && lock().get(name).is_some_and(|e| e.live.is_some()) {
                return Ok(format!("Plugin {name} đang chạy."));
            }
            activate(name, &cur, if action == "reload" { "nạp lại" } else { "bật" })
        }
        "rollback" => {
            let (prev, cur) = {
                let mut m = lock();
                let e = entry(&mut m, name);
                (prev_of(name, &e.saved).ok_or_else(|| anyhow!("{name} không có bản cũ để quay về"))?, e.saved.current.clone())
            };
            let r = activate(name, &prev.hash, "quay bản cũ")?;
            let mut m = lock();
            let e = entry(&mut m, name);
            if !cur.is_empty() && !e.saved.bad.contains(&cur) {
                e.saved.bad.push(cur.clone());
            }
            store_saved(name, &e.saved);
            sec(&format!("quay {name} về bản {} (bỏ bản {cur})", prev.version));
            Ok(r)
        }
        _ => bail!("lệnh lạ: {action} (enable | disable | reload | rollback | unlock)"),
    }
}

/// Đường dẫn DLL nằm trong nơi dev build ra / thư mục plugins
/// T142 B6: so sanh duong dan THAT (canonicalize, giai `..` va lien ket) theo tung thanh phan, khong so chuoi
/// (truoc day "plugins-gia\\x.dll" hay "plugins\\..\\..\\x.dll" cung lot).
pub fn trusted_place(p: &Path) -> bool {
    let Ok(p) = p.canonicalize() else { return false };
    [root(), crate::devrain::code_dir().join("target")].iter().filter_map(|r| r.canonicalize().ok()).any(|r| p.starts_with(&r))
}

/// T142 B6: doc manifest (ten plugin) trong TIEN TRINH RIENG `agentbot.exe plugin-check --manifest-only`:
/// DLL la khong chay code (DllMain, ham khoi tao) trong tien trinh DCB truoc khi duoc kiem dinh.
fn manifest_in_child(dll: &Path, hash: &str) -> Result<String> {
    use std::os::windows::process::CommandExt;
    let dir = paths::state().join("plugin-kiem").join(format!("_ten-{hash}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    let out = dir.join("ket-qua.json");
    let mut child = std::process::Command::new(check_exe())
        .args(["plugin-check", "--manifest-only", "--name", "_kiem", "--dll"])
        .arg(dll)
        .arg("--out")
        .arg(&out)
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| anyhow!("không chạy được {}: {e}", check_exe().display()))?;
    let t0 = Instant::now();
    let code = loop {
        match child.try_wait()? {
            Some(st) => break st.code(),
            None if t0.elapsed() > Duration::from_secs(30) => {
                let _ = child.kill();
                let _ = child.wait();
                bail!("đọc manifest quá 30 giây (DLL treo)");
            }
            None => std::thread::sleep(Duration::from_millis(100)),
        }
    };
    let v: Value = std::fs::read(&out).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
    let _ = std::fs::remove_dir_all(&dir);
    match v["name"].as_str() {
        Some(n) if code == Some(0) && !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') => Ok(n.to_string()),
        _ => bail!("{}", v["reason"].as_str().unwrap_or("DLL làm sập tiến trình đọc manifest")),
    }
}

/// Tien trinh con `plugin-check --manifest-only`: nap DLL trong hop cat, ghi ten + phien ban roi thoat (khong goi lenh nao)
pub fn manifest_child(dll: &Path, out: &Path) -> i32 {
    let sandbox = out.parent().unwrap_or(Path::new(".")).join("hop-cat");
    let _ = std::fs::create_dir_all(&sandbox);
    let _ = CHECK_DIR.set(sandbox);
    match open(dll, None) {
        Ok(live) => {
            let _ = paths::write_atomic(out, json!({"name": live.man.name, "version": live.man.version}).to_string().as_bytes());
            0
        }
        Err(e) => {
            let _ = paths::write_atomic(out, json!({"reason": e.to_string()}).to_string().as_bytes());
            2
        }
    }
}

/// Nạp file DLL bất kỳ (trang PLUGIN / `plugins load`). Ngoài thư mục plugins / build của dev phải `confirmed`.
pub fn load_file(path: &Path, confirmed: bool) -> Result<String> {
    if !path.is_file() || !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("dll")) {
        bail!("cần đường dẫn tới 1 file .dll");
    }
    if !trusted_place(path) && !confirmed {
        bail!("CẦN_XÁC_NHẬN: file nằm ngoài thư mục plugins của app và ngoài thư mục build của dev");
    }
    let hash = hash_file(path)?;
    // đọc manifest từ 1 bản chép tạm (file gốc không bị khoá), dỡ ngay
    let tmp = root().join("_kiem").join(&hash).join("p.dll");
    std::fs::create_dir_all(tmp.parent().unwrap())?;
    std::fs::copy(path, &tmp)?;
    let name = manifest_in_child(&tmp, &hash);
    let name = name?;
    let _ = std::fs::remove_dir_all(root().join("_kiem").join(&hash));
    sec(&format!("nạp file {} (sha256 đầu {hash}) làm plugin {name}{}", path.display(), if trusted_place(path) { "" } else { " — anh xác nhận nạp từ ngoài" }));
    let dir = root().join(&name);
    std::fs::create_dir_all(&dir)?;
    std::fs::copy(path, dir.join(format!("{name}.dll")))?;
    {
        let mut m = lock();
        let e = entry(&mut m, &name);
        e.saved.bad.retain(|h| *h != hash); // anh chủ động nạp lại bản này
        e.saved.enabled = true;
        e.tried.clear();
        store_saved(&name, &e.saved);
    }
    let _g = op_lock();
    install_drop(&name, &dir.join(format!("{name}.dll")), &hash)
}

/// zrpc: plugin-list / plugin-run / plugin-act / plugin-load
pub fn rpc(op: &str, arg: &str) -> String {
    let r = (|| -> Result<String> {
        match op {
            "plugin-list" => Ok(serde_json::to_string(&list())?),
            "plugin-run" => {
                let v: Value = serde_json::from_str(arg)?;
                let args: Vec<String> = v["args"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
                run(v["cmd"].as_str().unwrap_or(""), &args)
            }
            "plugin-act" => {
                let v: Value = serde_json::from_str(arg)?;
                act(v["action"].as_str().unwrap_or(""), v["name"].as_str().unwrap_or(""))
            }
            "plugin-load" => {
                let v: Value = serde_json::from_str(arg)?;
                load_file(Path::new(v["path"].as_str().unwrap_or("")), v["yes"].as_bool() == Some(true))
            }
            _ => bail!("lệnh plugin lạ: {op}"),
        }
    })();
    match r {
        Ok(s) => s,
        Err(e) => format!("Lỗi: {e:#}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chạy plugin tại chỗ TRONG DCB (nút trên HUD) trong khi bộ nạp đang giữ đúng DLL đó:
    /// bản chạy tại chỗ phải dùng bản sao riêng, bản của bộ nạp vẫn chạy tiếp, bản sao được xoá.
    /// AGENTBOT_HOME=<nhà thử có plugins\backup + job t113a> cargo test --release --lib plugins::tests::in_dcb_local_copy -- --ignored --nocapture
    #[test]
    #[ignore]
    fn in_dcb_local_copy() {
        assert!(std::env::var("AGENTBOT_HOME").unwrap_or_default().contains("scratchpad"), "chỉ chạy trong nhà thử");
        let s = load_saved("backup");
        let held = open(&ban_dll("backup", &s.current), Some("backup")).unwrap();
        let ask = |l: &Live| call_live(l, &json!({"cmd": "backup-engine", "args": ["?"]}).to_string(), Duration::from_secs(20)).unwrap();
        assert_eq!(ask(&held)["ok"], true);
        IN_DCB.store(true, std::sync::atomic::Ordering::SeqCst);
        let lines = std::sync::Mutex::new(vec![]);
        let out = invoke_here_progress("backup-engine", &["run", "t113a"], "backup-t113a", &|l| lines.lock().unwrap_or_else(|e| e.into_inner()).push(l)).unwrap();
        println!("{out}\n{:?}", lines.lock().unwrap_or_else(|e| e.into_inner()));
        assert!(out.contains("\"ok\":true"));
        assert!(!lines.lock().unwrap_or_else(|e| e.into_inner()).is_empty());
        assert_eq!(ask(&held)["ok"], true, "bản của bộ nạp phải còn chạy");
        let left: Vec<_> = std::fs::read_dir(crate::paths::state().join("plugin-run")).unwrap().flatten().collect();
        assert!(left.is_empty(), "bản sao DLL phải được xoá: {left:?}");
        unload(held);
    }
    #[test]
    fn perms_enforced() {
        let c = Ctx { name: "t".into(), perms: vec!["kv".into()] };
        assert!(serve(&c, &json!({"op": "zalo.owner", "text": "x"})).is_err());
        assert!(serve(&c, &json!({"op": "hud.event", "text": "x"})).is_err());
        assert!(serve(&c, &json!({"op": "xoa-het"})).is_err());
    }
    #[test]
    fn st_labels() {
        assert_eq!(St::Hung.label(), "TREO");
        let ok = root().join("a").join("a.dll");
        std::fs::create_dir_all(ok.parent().unwrap()).unwrap();
        std::fs::write(&ok, b"x").unwrap();
        assert!(trusted_place(&ok));
        assert!(!trusted_place(Path::new("C:\\Users\\x\\Downloads\\a.dll")));
        // T142 B6: thu muc ten giong (plugins-gia) va ".." khong duoc tinh la trong thu muc plugins
        let fake = PathBuf::from(format!("{}-gia", root().display())).join("a.dll");
        std::fs::create_dir_all(fake.parent().unwrap()).unwrap();
        std::fs::write(&fake, b"x").unwrap();
        assert!(!trusted_place(&fake), "{}", fake.display());
        let up = root().join("a").join("..").join("..").join(fake.strip_prefix(root().parent().unwrap()).unwrap());
        assert!(!trusted_place(&up), "{}", up.display());
        let _ = std::fs::remove_dir_all(fake.parent().unwrap());
    }
}
