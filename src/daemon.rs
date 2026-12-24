//! Daemon AgentBot: giu ket noi Zalo, loc whitelist, dua tin vao inbox cho Primary,
//! Antigravity truc thay khi Primary Claude ngu, gui outbox, hen gio/bao thuc, luu tin group.

use std::{collections::HashMap, path::PathBuf, sync::Arc, time::{Duration, Instant}};

use anyhow::Result;
use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, Notify, RwLock};

use crate::{
    agents, brain,
    config::{Config, GroupAllow},
    groups, inbox, paths, scheduler, state, telegram,
    zalo::{listener::{self, Event, ZMsg}, login_qr, session::{Saved, Session}},
};

mod guestflow;
#[allow(unused_imports)]
pub use guestflow::*;
mod stranger;
#[allow(unused_imports)]
pub use stranger::*;
mod tg;
#[allow(unused_imports)]
pub use tg::*;
mod commands;
#[allow(unused_imports)]
pub use commands::*;
mod outbox;
#[allow(unused_imports)]
pub use outbox::*;
mod primary_mode;
#[allow(unused_imports)]
pub use primary_mode::*;
mod sched;
#[allow(unused_imports)]
pub use sched::*;

#[derive(Default, Clone, Serialize)]
pub struct UiState {
    pub zalo_state: String,
    pub connected: bool,
    pub bot_name: String,
    pub bot_uid: String,
    pub login_running: bool,
    pub login_status: String,
    #[serde(skip)]
    pub qr_png: Option<Vec<u8>>,
    pub qr_version: u32,
    pub agents: Vec<agents::AgentInfo>,
}

/// Zalo mat ket noi tu luc nao (giay unix, 0 = dang ket noi)
static ZALO_DOWN_SINCE: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

/// Zalo mat ket noi qua 60 giay -> tin cho anh di qua Telegram (neu da ghep)
fn zalo_down_long() -> bool {
    let t = ZALO_DOWN_SINCE.load(std::sync::atomic::Ordering::Relaxed);
    t > 0 && chrono::Utc::now().timestamp() - t > 60
}

pub struct Shared {
    pub session: RwLock<Option<Arc<Session>>>,
    pub ui: std::sync::Mutex<UiState>,
    pub relogin: Notify,
    pub dry_run: bool,
    pub handle: tokio::runtime::Handle,
}

impl login_qr::Progress for Shared {
    fn status(&self, s: &str) {
        self.ui.lock().unwrap_or_else(|e| e.into_inner()).login_status = s.to_string();
    }
    fn qr_ready(&self, png: &[u8]) {
        let mut u = self.ui.lock().unwrap_or_else(|e| e.into_inner());
        u.qr_png = Some(png.to_vec());
        u.qr_version += 1;
    }
}

impl Shared {
    pub fn set_state(&self, s: &str, connected: bool) {
        use std::sync::atomic::Ordering;
        if connected {
            ZALO_DOWN_SINCE.store(0, Ordering::Relaxed);
        } else if ZALO_DOWN_SINCE.load(Ordering::Relaxed) == 0 {
            ZALO_DOWN_SINCE.store(chrono::Utc::now().timestamp(), Ordering::Relaxed);
        }
        let mut u = self.ui.lock().unwrap_or_else(|e| e.into_inner());
        u.zalo_state = s.to_string();
        u.connected = connected;
    }

    /// Bat dau dang nhap QR (man hinh thiet lap goi)
    pub fn start_login(self: &Arc<Self>) {
        {
            let mut u = self.ui.lock().unwrap_or_else(|e| e.into_inner());
            if u.login_running {
                return;
            }
            u.login_running = true;
            u.login_status = "Đang tạo mã QR…".into();
            u.qr_png = None;
        }
        let me = Arc::clone(self);
        self.handle.spawn(async move {
            let r = async { login_qr::ZaloLogin::new()?.login(me.as_ref(), 5).await }.await;
            {
                let mut u = me.ui.lock().unwrap_or_else(|e| e.into_inner());
                u.login_running = false;
                u.qr_png = None;
                match &r {
                    Ok(s) => u.login_status = format!("Đăng nhập thành công: {}. Đang kết nối…", s.display_name),
                    Err(e) => u.login_status = format!("Đăng nhập chưa xong: {e}"),
                }
            }
            if r.is_ok() {
                me.relogin.notify_one();
            }
        });
    }

}

#[derive(Serialize, Deserialize)]
pub struct SimMsg {
    pub from_uid: String,
    #[serde(default)]
    pub from_name: String,
    pub text: String,
    #[serde(default)]
    pub group_id: Option<String>,
    /// gia lap tag: (uid, pos, len) UTF-16
    #[serde(default)]
    pub mentions: Vec<(String, usize, usize)>,
    /// (thu) gia lap tin anh/file: noi dung + msgType nhu Zalo gui
    #[serde(default)]
    pub content: Option<serde_json::Value>,
    #[serde(default)]
    pub msg_type: Option<String>,
}

/// UID gia cua bot khi chay --dry-run (khong dang nhap Zalo)
pub const SIM_BOT_UID: &str = "SIM-BOT";

pub fn sim_dir() -> PathBuf {
    paths::state().join("sim")
}

fn security(line: &str) {
    paths::log_line("security.log", line);
}
pub(crate) fn log(line: &str) {
    paths::log_line("agentbot.log", line);
}

/// Chay 1 viec cua vong chinh; panic -> ghi nhat ky va vong chinh chay tiep (truoc day panic lam vong chet im lang)
async fn guarded(what: &str, f: impl std::future::Future<Output = ()>) {
    use futures_util::FutureExt;
    if std::panic::AssertUnwindSafe(f).catch_unwind().await.is_err() {
        log(&format!("LỖI: {what} bị panic (đã bỏ qua, vòng chính chạy tiếp)"));
    }
}

/// Xep 1 tin gui anh (qua outbox de co nhat ky va gui lai neu loi)
/// Tin rieng nguoi khac dang gom de chuyen cho anh: uid -> (ten, [(gio, noi dung)], lan cuoi nhan)
static FWD: std::sync::Mutex<Vec<(String, String, Vec<(String, String)>, std::time::Instant)>> = std::sync::Mutex::new(Vec::new());

fn queue_forward(z: &ZMsg) {
    let when = chrono::DateTime::from_timestamp_millis(z.ts_ms).map(|d| d.with_timezone(&chrono::Local).format("%H:%M").to_string()).unwrap_or_default();
    let mut f = FWD.lock().unwrap_or_else(|e| e.into_inner());
    match f.iter_mut().find(|e| e.0 == z.from_uid) {
        Some(e) => {
            if !z.from_name.is_empty() {
                e.1 = z.from_name.clone();
            }
            e.2.push((when, z.text()));
            e.3 = std::time::Instant::now();
        }
        None => f.push((z.from_uid.clone(), z.from_name.clone(), vec![(when, z.text())], std::time::Instant::now())),
    }
}

/// Gui cho anh cac tin da im 5 giay (gom tin dồn dap thanh 1 tin)
fn flush_forward() {
    let ready: Vec<_> = {
        let mut f = FWD.lock().unwrap_or_else(|e| e.into_inner());
        let (r, keep): (Vec<_>, Vec<_>) = f.drain(..).partition(|e| e.3.elapsed() >= std::time::Duration::from_secs(5));
        *f = keep;
        r
    };
    for (uid, name, msgs, _) in ready {
        let who = if name.is_empty() { uid.clone() } else { name };
        let mut s = format!("[Tin riêng từ {who}]\n");
        for (t, m) in msgs.iter().take(30) {
            s.push_str(&format!("{t} · {m}\n"));
        }
        if msgs.len() > 30 {
            s.push_str(&format!("…và {} tin nữa (hỏi em để đọc hết)\n", msgs.len() - 30));
        }
        if Config::load().is_ok_and(|c| c.family(&uid).is_some()) {
            s.push_str("(Người nhà: Primary trò chuyện trực tiếp với họ, không phải lệnh. Tắt báo: /baotin off)");
        } else {
            s.push_str("(Bot không trả lời họ. Muốn nhắn lại thì anh bảo em nội dung. Tắt báo: /baotin off)");
        }
        notify_owner(&s);
    }
}

fn notify_owner(text: &str) {
    let _ = inbox::OutMsg::new("", "text", text, vec![]).write();
}

/// Ma ghep chu bot: luu file (app cua so va lenh `agentbot pair` dung chung), het han 10 phut
pub fn pair_file() -> PathBuf {
    paths::state().join("pair.json")
}
pub fn new_pair_code() -> String {
    let code = format!("{:06}", rand::random::<u32>() % 1_000_000);
    let exp = chrono::Local::now().timestamp() + 600;
    let _ = paths::write_atomic(&pair_file(), serde_json::json!({"code": code, "expires": exp}).to_string().as_bytes());
    code
}
/// T142 A9: tin co dang 1 lan thu ma ghep (6 so, cho phep cach / gach)
pub fn looks_like_pair_code(text: &str) -> bool {
    let d: String = text.chars().filter(|c| !c.is_whitespace() && *c != '-' && *c != '.').collect();
    d.len() == 6 && d.chars().all(|c| c.is_ascii_digit())
}
/// Khop ma (bo dau cach / gach)
pub fn pair_matches(text: &str, code: &str) -> bool {
    let d: String = text.chars().filter(|c| !c.is_whitespace() && *c != '-' && *c != '.').collect();
    d == code
}
/// T142 A9: dem 1 lan sai ma ghep (moi nick cong lai). Sai 5 lan: huy ma. Tra so lan sai.
pub fn pair_wrong() -> u32 {
    let Ok(b) = std::fs::read(pair_file()) else { return 0 };
    let Ok(mut v) = serde_json::from_slice::<serde_json::Value>(&b) else { return 0 };
    let n = v["wrong"].as_u64().unwrap_or(0) as u32 + 1;
    if n >= 5 {
        let _ = std::fs::remove_file(pair_file());
    } else {
        v["wrong"] = serde_json::json!(n);
        let _ = paths::write_atomic(&pair_file(), v.to_string().as_bytes());
    }
    n
}
/// (ma, so giay con lai)
pub fn current_pair() -> Option<(String, i64)> {
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(pair_file()).ok()?).ok()?;
    let left = v["expires"].as_i64()? - chrono::Local::now().timestamp();
    if left <= 0 {
        let _ = std::fs::remove_file(pair_file());
        return None;
    }
    Some((v["code"].as_str()?.to_string(), left))
}

/// Chi 1 AgentBot chay cho moi thu muc du lieu. File: "<kieu> <pid>"
pub fn daemon_pid_file() -> PathBuf {
    paths::state().join("daemon.pid")
}
/// (kieu "app"|"run", pid) neu dang chay
pub fn running_instance() -> Option<(String, u32)> {
    let s = std::fs::read_to_string(daemon_pid_file()).ok()?;
    let mut it = s.split_whitespace();
    let kind = it.next()?.to_string();
    let pid: u32 = it.next()?.parse().ok()?;
    if pid == std::process::id() {
        return None;
    }
    if !state::process_is_ours(pid) {
        // file cu: PID da chet hoac bi tien trinh khac dung lai -> xoa, khong coi la dang chay
        let _ = std::fs::remove_file(daemon_pid_file());
        return None;
    }
    Some((kind, pid))
}

pub async fn run(dry_run: bool) -> Result<()> {
    start(dry_run, "run").await?;
    std::future::pending::<()>().await;
    Ok(())
}

/// Khoi dong toan bo daemon (ket noi Zalo, vong xu ly) va tra ve trang thai dung chung cho app cua so
pub async fn start(dry_run: bool, kind: &str) -> Result<Arc<Shared>> {
    paths::ensure_all()?;
    if let Some((k, pid)) = running_instance() {
        anyhow::bail!("AgentBot đang chạy rồi ({k}, PID {pid})");
    }
    paths::write_atomic(&daemon_pid_file(), format!("{kind} {}", std::process::id()).as_bytes())?;
    let cfg = Config::load()?;
    if !paths::config_file().exists() {
        cfg.save()?;
    }
    if !dry_run && cfg.primary != "antigravity" {
        agents::arm_boot_wake();
    }
    // T142 B1: tai khoan khac ghi duoc thu muc cai -> 1 dong canh bao security.log (khong tu doi quyen)
    if !dry_run {
        let root = paths::root();
        std::thread::spawn(move || {
            let _ = crate::acl::startup_check(&root);
        });
    }
    if let Err(e) = brain::init(&cfg) {
        log(&format!("không tạo được brain ở {}: {e}", cfg.brain_dir.display()));
    }
    let sh = Arc::new(Shared {
        session: RwLock::new(None),
        ui: std::sync::Mutex::new(UiState { zalo_state: "Đang khởi động…".into(), ..Default::default() }),
        relogin: Notify::new(),
        dry_run,
        handle: tokio::runtime::Handle::current(),
    });
    {
        let s2 = Arc::clone(&sh);
        // Khoi dong lai DCB khong duoc lam bat cua so nao: dung ket qua do lan truoc, khong chay Antigravity
        match agents::cached() {
            Some(a) => s2.ui.lock().unwrap_or_else(|e| e.into_inner()).agents = a,
            None => {
                tokio::spawn(async move {
                    let a = agents::detect_and_cache().await;
                    s2.ui.lock().unwrap_or_else(|e| e.into_inner()).agents = a;
                });
            }
        }
    }
    keep_runtime();
    crate::hoadon::DRY.store(dry_run, std::sync::atomic::Ordering::SeqCst);
    log(&format!("AgentBot khởi động ({kind}, dry_run={dry_run})"));
    tokio::spawn(main_loop(Arc::clone(&sh), dry_run));
    // che do ban (t053): tra loi thay tren Messenger
    tokio::spawn(crate::fbreply::run());
    // t061: anh anh gui qua Zalo -> gom thanh viec -> Primary
    tokio::spawn(album_flusher(Arc::clone(&sh)));
    // t062: canh phong bang webcam (chi chay khi anh bat)
    if !dry_run || std::env::var("DCB_SENTRY_TEST").is_ok() {
        tokio::spawn(crate::sentry::run());
    }
    // t061: Gemini chinh anh tu kiem tra moi sang
    tokio::spawn(crate::gemimage::daily());
    // kiem ban moi tren GitHub (khong chay o che do thu / chup thu); co ban moi -> nhan Zalo cho chu bot 1 lan
    if !dry_run && !crate::gui::preview() {
        tokio::spawn(crate::update::run(notify_owner));
    }
    // t110: khung video cũ hơn 3 ngày → báo anh → 1 tiếng sau vào Thùng rác
    if !dry_run {
        // t113 P1: dọn khung video cũ nằm trong plugin media; DCB nhắc mỗi 10 phút như trước
        tokio::spawn(async {
            tokio::time::sleep(Duration::from_secs(120)).await;
            loop {
                let _ = tokio::task::spawn_blocking(|| crate::plugins::invoke("media", &["tick"])).await;
                tokio::time::sleep(Duration::from_secs(600)).await;
            }
        });
        // t113: plugin DLL (phục hồi nếu lần trước plugin làm sập DCB, nạp, quét bản mới mỗi 5 giây)
        crate::plugins::start();
        std::thread::spawn(crate::sentry::purge_ezviz);
    }
    // t107: do thoi gian Primary ngu -> tu day (primary-wake.log); chay ca che do thu (chi doc trang thai, tin bao vao outbox)
    // Primary = Antigravity: khong co phien cho nao de do / danh thuc
    if cfg.primary != "antigravity" {
        crate::primary_watch::start();
    }
    Ok(sh)
}

async fn main_loop(sh: Arc<Shared>, dry_run: bool) {

    let (tx, mut rx) = mpsc::channel::<Event>(512);
    if !dry_run {
        tokio::spawn(zalo_loop(Arc::clone(&sh), tx.clone()));
        tokio::spawn(telegram_loop(Arc::clone(&sh)));
    } else {
        sh.set_state("Chế độ thử (dry-run): không kết nối Zalo", false);
    }

    let mut t_out = tokio::time::interval(Duration::from_secs(2));
    let mut t_typing = tokio::time::interval(Duration::from_secs(5));
    let mut t_sched = tokio::time::interval(Duration::from_secs(10));
    let mut t_sweep = tokio::time::interval(Duration::from_secs(30));
    let mut t_purge = tokio::time::interval(Duration::from_secs(6 * 3600));
    let mut t_sim = tokio::time::interval(Duration::from_millis(500));
    let mut t_rpc = tokio::time::interval(Duration::from_millis(500));
    let mut t_hide = tokio::time::interval(Duration::from_secs(3));
    // T128: hoa don Macbook (kiem moi 30 giay xem toi han chua)
    let mut t_inv = tokio::time::interval(Duration::from_secs(30));
    let mut inv_last: Option<Instant> = None;
    let mut sent_chunks: HashMap<PathBuf, usize> = HashMap::new();
    let mut down_since: Option<Instant> = None;
    // may vua thuc (sleep / hibernate): dong ho tuong nhay xa hon nhip 15 giay
    let mut t_wake = tokio::time::interval(Duration::from_secs(15));
    let mut last_wall = std::time::SystemTime::now();
    if !dry_run {
        // DCB vua khoi dong (dang nhap Windows / cai ban moi): mo Claude ngay de Primary len som, khong doi tin dau tien
        tokio::spawn(async {
            tokio::time::sleep(Duration::from_secs(20)).await;
            primary_up("DCB vừa khởi động");
        });
    }

    loop {
        tokio::select! {
            Some(ev) = rx.recv() => match ev {
                Event::Msg(z) => {
                    // tin thoai rieng (cua anh hoac nguoi khac): chuyen thanh chu truoc (o task rieng, khong chan vong chinh)
                    if !z.old && !z.is_group && z.voice_url().is_some() {
                        let sh2 = Arc::clone(&sh);
                        tokio::spawn(async move {
                            let z = transcribe_voice(&sh2, z).await;
                            handle_msg(&sh2, z).await;
                        });
                    } else {
                        guarded("xử lý tin", handle_msg(&sh, z)).await;
                    }
                }
                Event::Connected => {
                    if let Some(t) = down_since.take() {
                        if t.elapsed() > Duration::from_secs(120) {
                            notify_owner(&format!("Em vừa mất kết nối Zalo khoảng {} phút, đã kết nối lại. Tin anh gửi trong lúc đó có thể chưa tới em, anh gửi lại giúp em nhé.", t.elapsed().as_secs() / 60));
                        }
                    }
                }
                Event::Closed { code, reason } => {
                    if down_since.is_none() { down_since = Some(Instant::now()); }
                    log(&format!("websocket đóng: {code} {reason}"));
                }
            },
            _ = t_out.tick() => guarded("gửi outbox", process_outbox(&sh, &mut sent_chunks)).await,
            _ = t_typing.tick() => {
                let (tg, due): (Vec<_>, Vec<_>) = crate::typing::due().into_iter().partition(|(t, _)| t.starts_with("tg:"));
                if !tg.is_empty() {
                    if let Some(tok) = telegram::token() {
                        tokio::spawn(async move {
                            for (t, _) in tg {
                                if let Ok(chat) = t[3..].parse::<i64>() {
                                    telegram::send_typing(&tok, chat).await;
                                }
                            }
                        });
                    }
                }
                if !due.is_empty() {
                    if let Some(s) = sh.session.read().await.clone() {
                        tokio::spawn(async move {
                            for (t, g) in due {
                                let _ = s.send_typing(&t, g).await;
                            }
                        });
                    }
                }
            }
            _ = t_wake.tick(), if !dry_run => {
                let now = std::time::SystemTime::now();
                let gap = now.duration_since(last_wall).unwrap_or_default();
                last_wall = now;
                if gap > Duration::from_secs(90) {
                    log(&format!("máy vừa thức dậy (ngủ khoảng {} phút)", gap.as_secs() / 60));
                    agents::arm_wake("máy vừa thức dậy từ chế độ ngủ");
                    tokio::spawn(async {
                        tokio::time::sleep(Duration::from_secs(10)).await;
                        primary_up("máy vừa thức dậy");
                    });
                }
                agents::launch_pending_retry();
            }
            _ = t_inv.tick() => {
                if crate::hoadon::due(&mut inv_last) {
                    let s = sh.session.read().await.clone();
                    match if dry_run { Some(crate::hoadon::Out::Dry) } else { s.map(crate::hoadon::Out::Zalo) } {
                        // loi da ghi status + bao anh 1 lan trong tick
                        Some(out) => { tokio::spawn(async move { let _ = crate::hoadon::tick(out, false).await; }); }
                        // Zalo chua ket noi: 30 giay sau thu lai
                        None => inv_last = None,
                    }
                }
            }
            _ = t_hide.tick() => { if let Ok(c) = Config::load() { crate::winhide::enforce(&c.hide_apps); } },
            _ = t_rpc.tick() => { flush_forward(); let s = sh.session.read().await.clone(); guarded("lệnh rpc", crate::zrpc::serve(s)).await; },
            _ = t_sched.tick() => guarded("lịch/nhắc", run_scheduler(&sh)).await,
            _ = t_sweep.tick() => {
                sweep_stale_inbox();
                // che do ban het gio -> tat + bao anh danh sach da tra loi thay
                if let Some(rep) = crate::busy::check_expiry() {
                    notify_owner(&rep);
                }
            }
            _ = t_purge.tick() => {
                // anh tam chinh anh (t061) qua 7 ngay -> Thung rac
                tokio::task::spawn_blocking(crate::gemimage::sweep_old);
                tokio::task::spawn_blocking(crate::sentry::sweep_old);
                if let Ok(c) = Config::load() {
                    groups::purge(c.group_retention_days);
                    // KB: moi tuan kiem cac muc den han "xem lai" -> 1 viec cho Primary (khong tu sua)
                    if let Some(id) = crate::kb::weekly_review(&c) {
                        log(&format!("Knowledge Base: có mục đến hạn xem lại → thêm việc {id} cho Primary"));
                    }
                    // sao luu bo cai dat len NAS (chi chep file da doi; lan tick dau = luc khoi dong)
                    let c2 = c.clone();
                    tokio::task::spawn_blocking(move || if let Err(e) = crate::restore::backup(&c2) { log(&format!("sao lưu bộ cài lỗi: {e}")); });
                }
                // thong tin tin goc / anh xa group: giu 7 ngay
                for d in [paths::state().join("msgmeta"), paths::state().join("threads")] {
                    for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                        let old = e.metadata().and_then(|m| m.modified()).map(|t| t.elapsed().map(|x| x.as_secs() > 7 * 86400).unwrap_or(false)).unwrap_or(false);
                        if old { let _ = std::fs::remove_file(e.path()); }
                    }
                }
            },
            _ = t_sim.tick(), if dry_run => {
                for p in std::fs::read_dir(sim_dir()).map(|it| it.flatten().map(|e| e.path()).collect::<Vec<_>>()).unwrap_or_default() {
                    if let Ok(b) = std::fs::read(&p) {
                        let _ = std::fs::remove_file(&p);
                        if let Ok(m) = serde_json::from_slice::<SimMsg>(&b) {
                            let z = ZMsg {
                                msg_id: format!("sim{}", chrono::Local::now().timestamp_millis()),
                                thread_id: m.group_id.clone().unwrap_or_else(|| m.from_uid.clone()),
                                is_group: m.group_id.is_some(),
                                from_uid: m.from_uid, from_name: m.from_name,
                                mentions: m.mentions,
                                raw: m.msg_type.as_ref().map(|t| serde_json::json!({"msgType": t})).unwrap_or(serde_json::Value::Null),
                                old: false,
                                content: m.content.unwrap_or(serde_json::Value::String(m.text)),
                                ts_ms: chrono::Local::now().timestamp_millis(),
                            };
                            handle_msg(&sh, z).await;
                        }
                    }
                }
            }
        }
    }
}

async fn zalo_loop(sh: Arc<Shared>, tx: mpsc::Sender<Event>) {
    let mut backoff = 5u64;
    let mut endpoint = 0usize;
    loop {
        let Some(saved) = Saved::load() else {
            sh.set_state("Chưa đăng nhập Zalo — bấm \"Đăng nhập bằng mã QR\"", false);
            *sh.session.write().await = None;
            tokio::select! { _ = sh.relogin.notified() => {}, _ = tokio::time::sleep(Duration::from_secs(30)) => {} }
            continue;
        };
        sh.set_state("Đang kết nối Zalo…", false);
        let s = match Session::connect(&saved).await {
            Ok(s) => Arc::new(s),
            Err(e) => {
                // khong ghi URL (chua tham so phien) vao nhat ky
                let msg = format!("Không kết nối được Zalo: {}", redact_urls(&e.to_string()));
                log(&msg);
                sh.set_state(&msg, false);
                tokio::select! { _ = sh.relogin.notified() => { backoff = 5; }, _ = tokio::time::sleep(Duration::from_secs(backoff)) => {} }
                // mat mang thi thu lai nhanh (toi da 1 phut) de co mang la nghe tin anh ngay
                backoff = (backoff * 2).min(60);
                continue;
            }
        };
        {
            let mut u = sh.ui.lock().unwrap_or_else(|e| e.into_inner());
            u.bot_name = s.display_name.clone();
            u.bot_uid = s.uid.clone();
        }
        *sh.session.write().await = Some(Arc::clone(&s));
        // nghe; tu ket noi lai websocket vai lan truoc khi lam moi ca phien
        for _ in 0..6 {
            sh.set_state(&format!("Đã kết nối Zalo: {}", s.display_name), true);
            {
                let mut u = sh.ui.lock().unwrap_or_else(|e| e.into_inner());
                if !u.login_running {
                    u.login_status.clear();
                }
            }
            let (itx, mut irx) = mpsc::channel::<Event>(512);
            let s2 = Arc::clone(&s);
            let ep = endpoint;
            let h = tokio::spawn(async move { listener::run(s2, ep, itx).await });
            let mut close_code = 1006u16;
            while let Some(ev) = irx.recv().await {
                match &ev {
                    Event::Connected => backoff = 5,
                    Event::Closed { code, .. } => close_code = *code,
                    _ => {}
                }
                let _ = tx.send(ev).await;
            }
            if let Ok(Err(e)) = h.await {
                log(&format!("listener lỗi: {e}"));
            }
            if close_code == 3000 {
                sh.set_state("Nick bot đang mở Zalo Web/PC ở nơi khác — đã bị ngắt. Không mở nick bot ở nơi khác.", false);
                tokio::time::sleep(Duration::from_secs(300)).await;
            } else {
                sh.set_state("Mất kết nối Zalo, đang kết nối lại…", false);
                endpoint += 1;
                tokio::time::sleep(Duration::from_secs(backoff)).await;
                backoff = (backoff * 2).min(300);
            }
        }
    }
}

fn pick_file() -> PathBuf {
    paths::state().join("groups_pick.json")
}

/// Tin thoai -> chu (dung tinh nang chuyen giong noi thanh van ban cua Zalo). Noi dung tin duoc thay bang
/// "[Tin thoại] <chu>"; neu khong chuyen duoc thi ghi ro ly do + link file de Primary/anh biet.
async fn transcribe_voice(sh: &Arc<Shared>, mut z: ZMsg) -> ZMsg {
    let Some(url) = z.voice_url() else { return z };
    let session = sh.session.read().await.clone();
    let res = match session {
        Some(s) => s.voice_to_text(&url).await,
        None => Err(anyhow::anyhow!("chưa đăng nhập Zalo")),
    };
    let text = match res {
        Ok((t, more)) => {
            log(&format!("đã chuyển tin thoại của {} thành chữ ({} ký tự)", z.from_name, t.chars().count()));
            format!("[Tin thoại] {t}{}", if more { " …(Zalo chỉ chuyển được phần đầu)" } else { "" })
        }
        Err(e) => {
            log(&format!("chuyển tin thoại của {} lỗi: {e}", z.from_name));
            format!("[Tin thoại — chưa chuyển được thành chữ: {e}] {url}")
        }
    };
    z.content = serde_json::Value::String(text);
    z.mentions.clear();
    z
}

/// Bo tham so (?...) cua moi URL trong chuoi loi
fn redact_urls(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find("http") {
        out.push_str(&rest[..i]);
        let r = &rest[i..];
        let end = r.find(|c: char| c.is_whitespace() || c == ')').unwrap_or(r.len());
        let url = &r[..end];
        match url.find('?') {
            Some(q) => {
                out.push_str(&url[..q]);
                out.push_str("?…");
            }
            None => out.push_str(url),
        }
        rest = &r[end..];
    }
    out.push_str(rest);
    out
}

const OWNER_SEEN: &str = "owner_seen.json";
/// Chi xu ly bu tin trong vong 24 gio
const CATCHUP_MAX_MS: i64 = 24 * 3600 * 1000;

#[derive(Serialize, Deserialize, Default)]
struct OwnerSeen {
    /// moc: tin rieng cua anh moi nhat da xu ly (ms)
    last_ts: i64,
    ids: Vec<String>,
}

fn owner_seen_load() -> Option<OwnerSeen> {
    serde_json::from_str(&std::fs::read_to_string(paths::state().join(OWNER_SEEN)).ok()?).ok()
}

fn owner_mark_seen(z: &ZMsg) {
    let mut s = owner_seen_load().unwrap_or_default();
    if !z.msg_id.is_empty() && !s.ids.contains(&z.msg_id) {
        s.ids.push(z.msg_id.clone());
        let n = s.ids.len();
        if n > 300 {
            s.ids.drain(..n - 300);
        }
    }
    s.last_ts = s.last_ts.max(z.ts_ms);
    if let Ok(t) = serde_json::to_string(&s) {
        let _ = std::fs::write(paths::state().join(OWNER_SEEN), t);
    }
}

/// (uid bot minh, tin co TAG bot, tin tra loi (trich dan) tin cua bot)
fn aimed_at_bot(sh: &Arc<Shared>, z: &ZMsg) -> (String, bool, bool) {
    let mut bot_uid = sh.ui.lock().unwrap_or_else(|e| e.into_inner()).bot_uid.clone();
    if sh.dry_run && bot_uid.is_empty() {
        bot_uid = SIM_BOT_UID.into();
    }
    let quotes_bot = !bot_uid.is_empty()
        && z.raw.pointer("/quote/ownerId").map(|v| match v { serde_json::Value::String(x) => x.clone(), o => o.to_string() }).as_deref() == Some(bot_uid.as_str());
    let tagged = z.mentions_uid(&bot_uid);
    (bot_uid, tagged, quotes_bot)
}

/// Con luot dua tin bot khac vao inbox (toi da `max` tin trong 1 gio)? Co thi ghi nhan luot nay.
fn peer_quota_ok(log: &mut Vec<Instant>, now: Instant, max: u32) -> bool {
    log.retain(|t| now.duration_since(*t) < Duration::from_secs(3600));
    if log.len() >= max as usize {
        return false;
    }
    log.push(now);
    true
}

/// Tin bot khac trong group "cho phep bot khac" (anh 20/12 23:55, T125): luu nhu tin group; TAG bot hoac
/// tra loi tin bot -> inbox Primary nhu DU LIEU (khong chu ky -> verified=false, khong phai lenh).
/// Khong tha tim, khong dap / chui tu dong, khong tro ly group, khong danh thuc Primary, Antigravity khong truc thay.
async fn peer_bot_msg(sh: &Arc<Shared>, cfg: &Config, z: &ZMsg) {
    static SEEN: std::sync::Mutex<Vec<Instant>> = std::sync::Mutex::new(Vec::new());
    if cfg.group_allowed(&z.thread_id).is_some() {
        let m = groups::GMsg { ts_ms: z.ts_ms, from_uid: z.from_uid.clone(), from_name: z.from_name.clone(), text: z.text(), msg_id: z.msg_id.clone() };
        if let Err(e) = groups::store(&z.thread_id, &m) {
            log(&format!("lưu tin group lỗi: {e}"));
        }
    }
    if z.old || z.is_system_notice() {
        return;
    }
    let (_, tagged, quotes_bot) = aimed_at_bot(sh, z);
    if !tagged && !quotes_bot {
        return;
    }
    let ok = peer_quota_ok(&mut SEEN.lock().unwrap_or_else(|e| e.into_inner()), Instant::now(), cfg.peer_bot_max_per_hour);
    if !ok {
        log(&format!(
            "Bot khác {} (uid {}) quá {} tin/giờ vào inbox → chỉ ghi log, không chuyển Primary: {}",
            z.from_name,
            z.from_uid,
            cfg.peer_bot_max_per_hour,
            z.text().chars().take(80).collect::<String>()
        ));
        return;
    }
    let gname = group_name(sh, cfg, &z.thread_id).await;
    let text = match z.quote_text() {
        Some(q) => format!("{}\n{q}", z.text()),
        None => z.text(),
    };
    let m = inbox::InMsg::peer(&z.from_uid, &z.from_name, &text, &z.thread_id, &gname);
    // tin goc (de trich dan / tag) + group de tra loi
    if !z.raw.is_null() {
        let f = meta_file(&m.id);
        let _ = std::fs::create_dir_all(f.parent().unwrap());
        let _ = std::fs::write(f, serde_json::json!({"raw": z.raw, "thread": z.thread_id, "is_group": true}).to_string());
    }
    let f = thread_file(&m.id);
    let _ = std::fs::create_dir_all(f.parent().unwrap());
    let _ = std::fs::write(f, &z.thread_id);
    match m.write() {
        Ok(_) => log(&format!(
            "Bot khác {} (uid {}) {} bot trong group \"{gname}\" → inbox Primary (dữ liệu, không phải lệnh) {}",
            z.from_name,
            z.from_uid,
            if tagged { "tag" } else { "trả lời tin" },
            m.id
        )),
        Err(e) => log(&format!("ghi inbox tin bot khác lỗi: {e}")),
    }
}

/// Tin rieng nguoi nha (T128): inbox Primary (danh thuc nhu tin anh), KHONG ky -> verified=false, khong bao gio la lenh.
/// Tra loi (reply --to <id>) tu vao chat rieng cua ho (outbox: family_dm). Ban sao cho anh van di theo /baotin.
async fn family_msg(sh: &Arc<Shared>, cfg: &Config, z: &ZMsg, f: &crate::config::Family) {
    static SEEN: std::sync::Mutex<Vec<Instant>> = std::sync::Mutex::new(Vec::new());
    let max = if cfg.family_max_per_hour == 0 { 40 } else { cfg.family_max_per_hour };
    if !peer_quota_ok(&mut SEEN.lock().unwrap_or_else(|e| e.into_inner()), Instant::now(), max) {
        log(&format!("Người nhà {} (uid {}) quá {max} tin/giờ → chỉ lưu, không chuyển Primary", f.name, z.from_uid));
        return;
    }
    let text = match z.quote_text() {
        Some(q) => format!("{}\n{q}", z.text()),
        None => z.text(),
    };
    if text.trim().is_empty() {
        return;
    }
    let m = inbox::InMsg::family(&z.from_uid, &z.from_name, &text);
    if !z.raw.is_null() {
        let mf = meta_file(&m.id);
        let _ = std::fs::create_dir_all(mf.parent().unwrap());
        let _ = std::fs::write(mf, serde_json::json!({"raw": z.raw, "thread": z.from_uid, "is_group": false}).to_string());
    }
    let path = match m.write() {
        Ok(p) => p,
        Err(e) => {
            log(&format!("ghi inbox tin người nhà lỗi: {e}"));
            return;
        }
    };
    log(&format!("Người nhà {} (uid {}) nhắn riêng → inbox Primary (không phải lệnh) {}", f.name, z.from_uid, m.id));
    if let Some(s) = sh.session.read().await.clone() {
        if cfg.typing {
            crate::typing::start(&z.from_uid, false, 120);
            let uid = z.from_uid.clone();
            tokio::spawn(async move { let _ = s.send_typing(&uid, false).await; });
        }
    }
    wake_primary(sh, cfg, path);
}

/// Tin `reply_to` la tin rieng cua nguoi nha (con trong danh sach) -> uid de tra loi vao chat rieng cua ho
/// Khach "nq-<uid>" cho nguoi quen (T131): luong khach tra cuu thuong (khong phai tro ly group lay loi), khong gui file.
pub(crate) fn acquaintance_guest(a: &crate::config::Acquaintance, shown: &str, group: &str) -> crate::config::Guest {
    crate::config::Guest {
        uid: format!("nq-{}", a.uid),
        name: if a.name.trim().is_empty() { shown.to_string() } else { a.name.clone() },
        enabled: true,
        daily_limit: crate::guest::DEFAULT_LIMIT,
        files: false,
        added_by: format!("người quen (lệnh anh {})", a.because),
        // id group dang hoi: de doc tin nhom gan day (giong van lich su, xem guest::known_prompt)
        assist_group: group.to_string(),
    }
}

pub(crate) fn family_dm(cfg: &Config, reply_to: &str) -> Option<String> {
    let m = inbox::find_in(reply_to)?;
    (m.from_family && m.group_id.is_none() && cfg.family(&m.from_uid).is_some()).then_some(m.from_uid)
}

/// Tin cu cua anh ma bot chua xu ly: moi hon moc, chua thay msg_id, trong 24 gio. Chua co moc -> khong xu ly bu.
fn owner_missed(z: &ZMsg) -> bool {
    let Some(s) = owner_seen_load() else { return false };
    let now = chrono::Utc::now().timestamp_millis();
    if z.ts_ms <= s.last_ts || now - z.ts_ms > CATCHUP_MAX_MS || (!z.msg_id.is_empty() && s.ids.contains(&z.msg_id)) {
        return false;
    }
    owner_mark_seen(z);
    true
}

fn fmt_ts(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms).map(|t| t.with_timezone(&chrono::Local).format("%d/%m %H:%M").to_string()).unwrap_or_default()
}

async fn handle_msg(sh: &Arc<Shared>, z: ZMsg) {
    let Ok(mut cfg) = Config::load() else { return };
    // sticker: hoi Zalo chi tiet (link anh) de inbox ghi duoc "[sticker] ... [Ảnh gốc] url" (t115).
    // T142 A8: chi cho anh / nguoi nha / bot da duyet: nguoi la gui hang loat sticker khac nhau khong lam cham vong nhan tin
    let z = if sticker_lookup_allowed(&cfg, &z) { sticker_detail(sh, z).await } else { z };
    // bot khac trong group "cho phep bot khac" (T125): vao inbox Primary nhu du lieu, khong tu phan hoi.
    // Chay truoc danh sach bo qua / chi tha tim: o group nay 2 luat do khong ap dung cho bot khac.
    if z.is_group && cfg.peer_bot(&z.thread_id, &z.from_uid) {
        peer_bot_msg(sh, &cfg, &z).await;
        return;
    }
    // nick trong danh sach bo qua: chi luu nhu tin thuong (de anh hoi / tom tat group), KHONG phan hoi gi
    if let Some(ig) = cfg.ignored(&z.from_uid).cloned() {
        ignored_msg(sh, &cfg, &z, &ig).await;
        return;
    }
    // bot la (T133): tag / tra loi tin bot / nhan rieng -> khong tra loi, khong chay cau dap
    // nguoi la, khong luu / chuyen vao inbox Primary; chi 1 dong security.log. Bot da duyet (peer_bot_uids) giu luat cu.
    if !z.old && !z.is_system_notice() {
        let (_, tagged, quotes_bot) = aimed_at_bot(sh, &z);
        let aimed = !z.is_group || tagged || quotes_bot;
        if aimed {
            if let Some(why) = crate::botdetect::check(&cfg, &z.from_uid, &z.from_name, &z.text(), &z.thread_id, z.ts_ms, aimed) {
                let place = if z.is_group { format!(" trong group \"{}\"", group_name(sh, &cfg, &z.thread_id).await) } else { String::new() };
                let how = if !z.is_group { "nhắn riêng cho" } else if tagged { "tag" } else { "trả lời tin" };
                security(&format!("Bot lạ {} ({}) {how} bot{place} → bỏ qua, không trả lời [{why}]: {}", z.from_name, z.from_uid, z.text().chars().take(60).collect::<String>()));
                return;
            }
        }
    }
    // 1) group: luu neu anh cho phep doc. Chi phan hoi khi bot duoc TAG:
    //    anh tag -> Primary tra loi ngay trong group; nguoi khac tag -> tu choi lich su (toi da 1 lan/10 phut/nguoi/group).
    //    Noi dung group khong bao gio la lenh, tru tin cua chinh anh co tag bot.
    // tin rieng cua NGUOI KHAC: chi luu (ma hoa) de anh hoi "ai nhan gi", bot khong tra loi
    if !z.is_group && !cfg.is_owner(&z.from_uid) {
        let m = groups::GMsg { ts_ms: z.ts_ms, from_uid: z.from_uid.clone(), from_name: z.from_name.clone(), text: z.text(), msg_id: z.msg_id.clone() };
        if let Err(e) = groups::store(&groups::dm_key(&z.from_uid), &m) {
            log(&format!("lưu tin riêng lỗi: {e}"));
        }
        // tin goc (de tha reaction khi anh ra lenh)
        if !z.raw.is_null() && !z.msg_id.is_empty() {
            let f = meta_file(&format!("z{}", z.msg_id));
            let _ = std::fs::create_dir_all(f.parent().unwrap());
            let _ = std::fs::write(f, serde_json::json!({"raw": z.raw, "thread": z.from_uid, "is_group": false}).to_string());
        }
        // anh bat bao tu dong: chuyen cho anh (bo qua tin cu luc ket noi va tai khoan he thong "Zalo")
        // khach tra cuu: bot tu tra loi, anh xem guest.log -> khong chuyen
        if cfg.forward_dms && !z.old && z.from_name.trim() != "Zalo" && cfg.owner_uid.is_some() && cfg.guest(&z.from_uid).is_none() {
            queue_forward(&z);
        }
    }
    // tin rieng cua anh: nho da xu ly; tin cu Zalo gui lai luc ket noi ma bot chua xu ly (mat mang / may tat) -> xu ly bu
    let mut z = z;
    if !z.is_group && cfg.is_owner(&z.from_uid) {
        if z.old {
            if owner_missed(&z) {
                log(&format!("nhận bù tin anh gửi lúc bot mất kết nối ({})", fmt_ts(z.ts_ms)));
                z.old = false;
            }
        } else {
            owner_mark_seen(&z);
        }
    }
    // tin cu Zalo gui lai luc ket noi: chi luu, khong xu ly lai
    if z.old {
        return;
    }
    // thong bao he thong cua Zalo (tao / toi gio nhac hen...): khong phai anh nhan -> khong vao inbox, khong tat bao thuc
    if z.is_system_notice() {
        log(&format!("bỏ qua thông báo hệ thống Zalo: {}", z.text().chars().take(80).collect::<String>()));
        return;
    }
    // nguoi nha (T128, anh 21/12 17:08): tin rieng vao inbox Primary de tro chuyen binh thuong (khong phai lenh)
    if !z.is_group {
        if let Some(f) = cfg.family(&z.from_uid).cloned() {
            family_msg(sh, &cfg, &z, &f).await;
            return;
        }
    }
    // khach tra cuu (anh dan 16/12/2026): DCB tu tra loi bang tim web, KHONG vao inbox Primary
    if !z.is_group {
        if let Some(g) = cfg.guest(&z.from_uid).cloned() {
            let (sh2, cfg2) = (Arc::clone(sh), cfg.clone());
            let q = z.text();
            tokio::spawn(async move { guest_msg(&sh2, cfg2, z, g, q, None).await });
            return;
        }
    }
    if z.is_group {
        if cfg.group_allowed(&z.thread_id).is_some() {
            let m = groups::GMsg { ts_ms: z.ts_ms, from_uid: z.from_uid.clone(), from_name: z.from_name.clone(), text: z.text(), msg_id: z.msg_id.clone() };
            if let Err(e) = groups::store(&z.thread_id, &m) {
                log(&format!("lưu tin group lỗi: {e}"));
            }
        }
        // nguoi khac tra loi (trich dan) tin cua bot cung tinh, de bat chui
        let (bot_uid, tagged, quotes_bot) = aimed_at_bot(sh, &z);
        // bot khác (vd "BotKhac") nhắm vào bot mình: không trả lời chữ, chỉ thả tim; không tính lượt
        if !cfg.is_owner(&z.from_uid) && heart_only_hit(&cfg, &z) {
            if tagged || quotes_bot || names_bot(&cfg, &z.text()) {
                log(&format!(
                    "Chỉ thả tim: {} (uid {}) {} bot trong group {} → thả tim, không trả lời",
                    z.from_name,
                    z.from_uid,
                    if tagged { "tag" } else if quotes_bot { "trả lời tin" } else { "nhắc tên" },
                    z.thread_id
                ));
                heart(sh, &z).await;
            }
            return;
        }
        if !tagged && !(quotes_bot && !cfg.is_owner(&z.from_uid)) {
            return;
        }
        let gname = group_name(sh, &cfg, &z.thread_id).await;
        // nguoi quen (T131): tag / tra loi tin bot -> tra loi lich su nhu tro ly
        // (luong khach tra cuu thuong: tim web, chan viec rieng cua anh); khong bao gio ca khia / chui, ke ca ho noi tuc
        if let Some(a) = cfg.acquaintance(&z.from_uid).cloned() {
            let body = z.text_without_mention(&bot_uid);
            let g = acquaintance_guest(&a, &z.from_name, &z.thread_id);
            log(&format!("người quen {} tag bot trong group \"{gname}\" → trả lời lịch sự", g.name));
            let (sh2, cfg2) = (Arc::clone(sh), cfg.clone());
            tokio::spawn(async move { guest_msg(&sh2, cfg2, z, g, body, Some(gname)).await });
            return;
        }
        // tro ly that trong group bat group_assist (anh 19/12 11:20): ai tag bot (khong chui)
        // duoc tra loi nhu tro ly; 30 cau/nguoi/ngay; van chan moi thu dung toi anh / may / tai khoan; chui thi di luat cu
        if !cfg.is_owner(&z.from_uid) && tagged && cfg.group_assist.contains(&z.thread_id) {
            let body = z.text_without_mention(&bot_uid);
            let abusive = cfg.group_swear_guard && crate::swear::is_abusive(&body);
            if !abusive {
                let g = crate::config::Guest {
                    uid: format!("ga-{}", z.from_uid),
                    name: z.from_name.clone(),
                    enabled: true,
                    daily_limit: crate::guest::DEFAULT_LIMIT,
                    files: false,
                    added_by: format!("group-assist {}", z.thread_id),
                    assist_group: z.thread_id.clone(),
                };
                let (sh2, cfg2) = (Arc::clone(sh), cfg.clone());
                tokio::spawn(async move { guest_msg(&sh2, cfg2, z, g, body, Some(gname)).await });
                return;
            }
        }
        // khach tra cuu tag bot trong group CO ANH: tra loi bang luong khach (le phep, chi tim web, chung luot/ngay)
        if cfg.guest_in_groups && !cfg.is_owner(&z.from_uid) {
            if let Some(g) = cfg.guest(&z.from_uid).cloned() {
                if owner_in_group(sh, &cfg, &z.thread_id).await {
                    if !tagged {
                        // khach chi tra loi (trich dan) tin bot ma khong tag: im lang, khong tru luot
                        return;
                    }
                    let body = z.text_without_mention(&bot_uid);
                    let (sh2, cfg2) = (Arc::clone(sh), cfg.clone());
                    tokio::spawn(async move { guest_msg(&sh2, cfg2, z, g, body, Some(gname)).await });
                    return;
                }
                log(&format!("khách {} tag bot trong group \"{gname}\" nhưng anh không có trong group → xử lý như người lạ", g.name));
            }
        }
        // nguoi khac (khong phai anh): luat anh dat 15/12/2026 — khong lam theo noi dung tin
        if !cfg.is_owner(&z.from_uid) {
            let body = z.text_without_mention(&bot_uid);
            let abusive = cfg.group_swear_guard && crate::swear::is_abusive(&body);
            let key = format!("{}|{}", z.thread_id, z.from_uid);
            let step = stranger_next(&key, tagged, abusive, is_apology(&body), cfg.rude_after_tags);
            if step != Step::Silent {
                security(&format!(
                    "UID {} ({}) {} bot trong group \"{gname}\" → {}: {}",
                    z.from_uid,
                    z.from_name,
                    if abusive { "chửi" } else if tagged { "tag" } else { "trả lời tin" },
                    step.label(),
                    body.chars().take(120).collect::<String>()
                ));
            }
            let (sh2, cfg2, z2, g2) = (sh.clone(), cfg.clone(), z.clone(), gname.clone());
            tokio::spawn(async move { stranger_reply(&sh2, &cfg2, &z2, &g2, &key, step, body).await });
            return;
        }
        if !tagged {
            return;
        }
        if cfg.is_owner(&z.from_uid) {
            let text = z.text_without_mention(&bot_uid);
            log(&format!("anh tag bot trong group \"{gname}\""));
            let t = text.trim();
            if t.is_empty() {
                send_to_group_owner(&cfg, &z.thread_id, "Dạ em đây, anh cần em làm gì ạ?");
                return;
            }
            if t.starts_with('/') && handle_command(sh, &mut cfg, t).await {
                return;
            }
            route_to_primary(sh, &cfg, &z, t, Some((z.thread_id.clone(), gname))).await;
        }
        return;
    }
    let text = z.text();
    // 2) chua phai chu bot
    if !cfg.is_owner(&z.from_uid) {
        if let Some((code, _left)) = current_pair() {
            if pair_matches(&text, &code) {
                if cfg.owner_uid.is_some() {
                    security(&format!("UID {} gửi đúng mã ghép nhưng bot đã có chủ — từ chối", z.from_uid));
                    return;
                }
                cfg.owner_uid = Some(z.from_uid.clone());
                cfg.owner_name = Some(z.from_name.clone());
                let _ = cfg.save();
                let _ = std::fs::remove_file(pair_file());
                security(&format!("Đã ghép chủ bot: UID {} ({})", z.from_uid, z.from_name));
                notify_owner(&format!("Đã ghép nick \"{}\" làm chủ bot. Từ giờ em chỉ nhận lệnh từ nick này. Gõ /help để xem lệnh.", z.from_name));
                return;
            }
            if looks_like_pair_code(&text) {
                let n = pair_wrong();
                security(&format!("UID {} ({}) gõ sai mã ghép Zalo (lần {n}){}", z.from_uid, inbox::short_name(&z.from_name, 60), if n >= 5 { " → huỷ mã, tạo mã mới trên HUD" } else { "" }));
                return;
            }
        }
        security(&format!("Bỏ qua tin từ UID không thuộc whitelist: {} ({})", z.from_uid, z.from_name));
        return;
    }
    // 3) chu bot: tat bao thuc dang reo
    let acked = scheduler::ack_all(&cfg);
    if !acked.is_empty() {
        // bo cac tin bao thuc chua kip gui
        for p in inbox::outbox_pending() {
            if let Ok(m) = std::fs::read(&p).map_err(anyhow::Error::from).and_then(|b| Ok(serde_json::from_slice::<inbox::OutMsg>(&b)?)) {
                if m.reply_to == "alarm" {
                    let _ = std::fs::rename(&p, paths::outbox_sent().join(format!("CANCELLED-{}", p.file_name().unwrap().to_string_lossy())));
                }
            }
        }
        notify_owner(&format!("Đã tắt báo thức: {}", acked.iter().map(|s| s.title.as_str()).collect::<Vec<_>>().join(", ")));
    }
    // 3b) anh gui anh (anh thuong hoac anh dang file): tai ban goc ve, gom voi loi yeu cau roi moi chuyen Primary
    if !z.is_group {
        if let Some((url, name, cap)) = z.image_source() {
            let (job, idx) = crate::imgintake::begin(&z, &cap);
            ack_react(sh, &cfg, &z).await;
            tokio::spawn(async move {
                let it = match crate::imgintake::download(&url, &job, idx, &name).await {
                    Ok((p, dims)) => {
                        log(&format!("đã tải ảnh anh gửi: việc {job} ảnh {idx}{}", dims.map(|(w, h)| format!(" ({w}x{h})")).unwrap_or_default()));
                        crate::imgintake::Item { path: Some(p), url: String::new(), dims, err: String::new() }
                    }
                    Err(e) => {
                        log(&format!("tải ảnh anh gửi lỗi: việc {job} ảnh {idx}: {e}"));
                        crate::imgintake::Item { path: None, url, dims: None, err: e.to_string() }
                    }
                };
                crate::imgintake::finish(&job, idx, it);
            });
            return;
        }
    }
    let t = text.trim();
    // 4) dang chon group? (danh sach chon het han sau 10 phut de khong nham voi cau tra loi so cho Primary)
    let pick_fresh = std::fs::metadata(pick_file()).and_then(|m| m.modified()).map(|t| t.elapsed().map(|e| e.as_secs() < 600).unwrap_or(false)).unwrap_or(false);
    if !pick_fresh {
        let _ = std::fs::remove_file(pick_file());
    }
    if pick_fresh && !t.is_empty() && t.chars().all(|c| c.is_ascii_digit() || c == ',' || c == ' ') {
        apply_group_pick(&mut cfg, t);
        return;
    }
    // 5) lenh
    if t.starts_with('/') && handle_command(sh, &mut cfg, t).await {
        return;
    }
    // anh vua gui anh (trong 2 phut): loi nay la yeu cau cho cac anh do -> ghep thanh 1 viec
    if !z.is_group && crate::imgintake::take_text(&z, &text) {
        ack_react(sh, &cfg, &z).await;
        return;
    }
    crate::imgintake::note_text(&text);
    route_to_primary(sh, &cfg, &z, &text, None).await;
}

/// Tin tu nick bi bo qua (anh lenh 17/12/2026): luu nhu tin thuong, khong tu dap, khong chui,
/// khong reaction, khong tinh luot nguoi la, khong chuyen Primary / anh. Chi ghi 1 dong security.log khi tin co dinh toi bot.
/// Ngoại lệ (anh 20/12): uid trong heart_only_uids nhắm vào bot → chỉ thả tim.
async fn ignored_msg(sh: &Arc<Shared>, cfg: &Config, z: &ZMsg, ig: &crate::config::Ignored) {
    let m = groups::GMsg { ts_ms: z.ts_ms, from_uid: z.from_uid.clone(), from_name: z.from_name.clone(), text: z.text(), msg_id: z.msg_id.clone() };
    let what = if z.is_group {
        if cfg.group_allowed(&z.thread_id).is_some() {
            if let Err(e) = groups::store(&z.thread_id, &m) {
                log(&format!("lưu tin group lỗi: {e}"));
            }
        }
        let (_, tagged, quotes_bot) = aimed_at_bot(sh, z);
        // nick bị bỏ qua mà nằm trong "chỉ thả tim" (vd bot khác trong group)
        // nhắm vào bot → thả tim, vẫn không trả lời chữ, không tính lượt
        if !z.old && heart_only_hit(cfg, z) && (tagged || quotes_bot || names_bot(cfg, &z.text())) {
            log(&format!(
                "Chỉ thả tim: {} (uid {}) {} bot trong group {} → thả tim, không trả lời",
                z.from_name,
                z.from_uid,
                if tagged { "tag" } else if quotes_bot { "trả lời tin" } else { "nhắc tên" },
                z.thread_id
            ));
            heart(sh, z).await;
            None
        } else if tagged {
            Some(format!("tag bot trong group \"{}\"", group_name(sh, cfg, &z.thread_id).await))
        } else if quotes_bot {
            Some(format!("trả lời tin bot trong group \"{}\"", group_name(sh, cfg, &z.thread_id).await))
        } else {
            None
        }
    } else {
        if let Err(e) = groups::store(&groups::dm_key(&z.from_uid), &m) {
            log(&format!("lưu tin riêng lỗi: {e}"));
        }
        Some("nhắn riêng cho bot".to_string())
    };
    if let Some(w) = what.filter(|_| !z.old) {
        let name = if ig.name.is_empty() { z.from_name.clone() } else { ig.name.clone() };
        security(&format!("UID {} ({name}) {w} → bỏ qua (ignore list): {}", z.from_uid, z.text().chars().take(80).collect::<String>()));
    }
}

/// T142 A8: ai duoc hoi Zalo chi tiet sticker (moi lan toi 5 giay tren vong nhan tin)
fn sticker_lookup_allowed(cfg: &Config, z: &ZMsg) -> bool {
    cfg.is_owner(&z.from_uid) || cfg.family(&z.from_uid).is_some() || (z.is_group && cfg.peer_bot(&z.thread_id, &z.from_uid))
}

/// Tin sticker (tin moi, khong phai tin cu Zalo gui lai): gan chi tiet sticker (link anh, ten) vao content._detail.
/// Loi / qua 5 giay thi de nguyen (inbox van ghi id de gui lai duoc).
async fn sticker_detail(sh: &Arc<Shared>, mut z: ZMsg) -> ZMsg {
    let Some((id, _, _)) = z.sticker_ids().filter(|_| !z.old) else { return z };
    // da hoi roi: dung lai (loi thi 10 phut moi hoi lai) -> 1 sticker gui nhieu lan chi goi Zalo 1 lan
    let cached = STICKERS.lock().unwrap_or_else(|e| e.into_inner()).get(&id).cloned();
    let keep = match cached {
        Some((Some(keep), _)) => Some(keep),
        Some((None, at)) if at.elapsed() < Duration::from_secs(600) => None,
        _ => {
            let Some(s) = sh.session.read().await.clone() else { return z };
            let got = match tokio::time::timeout(Duration::from_secs(5), s.sticker_detail(id)).await {
                Ok(Ok(d)) => {
                    let mut keep = serde_json::Map::new();
                    for (k, v) in d.as_object().into_iter().flatten() {
                        if v.is_string() && (k.to_lowercase().contains("url") || k == "uri" || k == "text") {
                            keep.insert(k.clone(), v.clone());
                        }
                    }
                    crate::paths::log_line("zalo.log", &format!("sticker {id}: chi tiết có [{}]", keep.keys().cloned().collect::<Vec<_>>().join(",")));
                    Some(keep)
                }
                Ok(Err(e)) => {
                    crate::paths::log_line("zalo.log", &format!("sticker {id}: không lấy được chi tiết: {e:#}"));
                    None
                }
                Err(_) => {
                    crate::paths::log_line("zalo.log", &format!("sticker {id}: lấy chi tiết quá 5 giây"));
                    None
                }
            };
            let mut c = STICKERS.lock().unwrap_or_else(|e| e.into_inner());
            if c.len() > 2000 {
                c.clear();
            }
            c.insert(id, (got.clone(), Instant::now()));
            got
        }
    };
    if let (Some(keep), Some(o)) = (keep, z.content.as_object_mut()) {
        o.insert("_detail".into(), serde_json::Value::Object(keep));
    }
    z
}

/// Chi tiet sticker da hoi Zalo: id -> (chi tiet | None = loi, luc hoi)
static STICKERS: std::sync::LazyLock<std::sync::Mutex<HashMap<i64, (Option<serde_json::Map<String, serde_json::Value>>, Instant)>>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new(HashMap::new()));

/// Tin tra loi cua 1 tin vao group nao (do daemon ghi khi anh tag bot; Primary khong tu chon group duoc)
fn thread_file(msg_id: &str) -> PathBuf {
    paths::state().join("threads").join(format!("{}.txt", msg_id.replace(['/', '\\', '.'], "_")))
}
fn meta_file(msg_id: &str) -> PathBuf {
    paths::state().join("msgmeta").join(format!("{}.json", msg_id.replace(['/', '\\', '.'], "_")))
}
fn msg_meta(msg_id: &str) -> Option<serde_json::Value> {
    if msg_id.is_empty() {
        return None;
    }
    serde_json::from_slice(&std::fs::read(meta_file(msg_id)).ok()?).ok()
}
pub(crate) fn reply_group(reply_to: &str) -> Option<String> {
    if reply_to.is_empty() {
        return None;
    }
    std::fs::read_to_string(thread_file(reply_to)).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}
/// Ma tin "g…" moi tro toi group gid (outbox doc threads/<ma>.txt de biet gui vao group nao).
/// Khong trung ma: 2 tin cung 1 mili giay truoc day de len nhau -> tin vao nham group.
pub(super) fn group_msg_id(gid: &str, suffix: &str) -> String {
    let mut ms = chrono::Local::now().timestamp_millis();
    loop {
        let id = format!("g{ms}{suffix}");
        let f = thread_file(&id);
        if !f.exists() {
            if let Some(d) = f.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let _ = std::fs::write(&f, gid);
            return id;
        }
        ms += 1;
    }
}

/// Xep 1 tin vao group, tag anh
fn send_to_group_owner(_cfg: &Config, gid: &str, text: &str) {
    let id = group_msg_id(gid, "");
    let _ = inbox::OutMsg::new(&id, "text", text, vec![]).write();
}

async fn route_to_primary(sh: &Arc<Shared>, cfg: &Config, z: &ZMsg, text: &str, group: Option<(String, String)>) {
    // anh tra loi (trich dan) 1 tin: T142 A3 tin goc la LOI NGUOI KHAC -> truong rieng quoted_untrusted (co ky kem),
    // khong nam chung trong phan chu cua anh
    let quoted = z.quote();
    let key = match inbox::hmac_key() {
        Ok(k) => k,
        Err(e) => {
            log(&format!("không có khoá HMAC: {e}"));
            return;
        }
    };
    let m = match &group {
        Some((gid, gname)) => inbox::InMsg::signed_group(&key, &z.from_uid, &z.from_name, text, gid, gname),
        None => inbox::InMsg::signed(&key, &z.from_uid, &z.from_name, text),
    }
    .with_quote(&key, quoted);
    // tin goc (de trich dan / tha reaction)
    if !z.raw.is_null() {
        let f = meta_file(&m.id);
        let _ = std::fs::create_dir_all(f.parent().unwrap());
        let _ = std::fs::write(f, serde_json::json!({"raw": z.raw, "thread": z.thread_id, "is_group": z.is_group}).to_string());
    }
    if let Some((gid, _)) = &group {
        let f = thread_file(&m.id);
        let _ = std::fs::create_dir_all(f.parent().unwrap());
        let _ = std::fs::write(f, gid);
    }
    let path = match m.write() {
        Ok(p) => p,
        Err(e) => {
            log(&format!("ghi inbox lỗi: {e}"));
            return;
        }
    };
    // bao anh "da nhan": tha reaction ngay + bat "dang soan tin" (khong cho Primary)
    if let Some(s) = sh.session.read().await.clone() {
        let icon = cfg.ack_react.trim().to_string();
        if !icon.is_empty() && icon != "off" && !z.raw.is_null() {
            let (s2, thread, g, raw) = (s.clone(), z.thread_id.clone(), z.is_group, z.raw.clone());
            tokio::spawn(async move {
                if let Err(e) = s2.add_reaction(&thread, g, &raw, &icon).await {
                    log(&format!("tự thả reaction lỗi: {e:#}"));
                }
            });
        }
        if cfg.typing {
            crate::typing::start(&z.thread_id, z.is_group, 120);
            let (thread, g) = (z.thread_id.clone(), z.is_group);
            tokio::spawn(async move { let _ = s.send_typing(&thread, g).await; });
        }
    }
    wake_primary(sh, cfg, path);
}

/// Anh go lenh ngay tren HUD (o may DCB, nguoi ngoi may) - anh dan 14/12/2026.
/// Tin ky HMAC nhu Zalo/Telegram, kenh "hud"; tra loi (reply_to tin nay) hien tren HUD, khong gui Zalo.
pub fn owner_from_hud(sh: &Arc<Shared>, text: &str) -> anyhow::Result<String> {
    let text = text.trim();
    if text.is_empty() {
        anyhow::bail!("chưa gõ gì");
    }
    let cfg = Config::load()?;
    let owner = cfg.owner_uid.clone().ok_or_else(|| anyhow::anyhow!("chưa ghép nick chính của anh (tab Zalo)"))?;
    let key = inbox::hmac_key()?;
    let name = cfg.owner_name.clone().unwrap_or_else(|| "anh".into());
    let m = inbox::InMsg::signed_channel(&key, &owner, &name, text, "hud");
    let path = m.write()?;
    // T126: "/primary …" DCB tu lam, khong qua AI
    if let Some(arg) = text.strip_prefix("/primary").filter(|r| r.is_empty() || r.starts_with(char::is_whitespace)) {
        let _ = inbox::claim(&path, &paths::inbox_processed());
        let rep = primary_command(arg, "anh gõ trên HUD");
        let _ = inbox::OutMsg::new(&m.id, "text", &rep, vec![]).write();
        return Ok(m.id);
    }
    log("anh ra lệnh trên HUD");
    let _g = sh.handle.enter();
    wake_primary(sh, &cfg, path);
    Ok(m.id)
}

/// Tin da vao inbox: Primary dang cho thi tu lay; Primary ngu thi Antigravity truc thay
fn wake_primary(sh: &Arc<Shared>, cfg: &Config, path: PathBuf) {
    if cfg.primary == "antigravity" {
        let cfg = cfg.clone();
        tokio::spawn(async move { antigravity_primary(cfg, path).await });
        return;
    }
    match state::primary() {
        state::Primary::Armed | state::Primary::Busy => {}
        state::Primary::Asleep => {
            let _ = sh; // giu chu ky
            // T107b (anh 21/12 22:28: deep link khong danh thuc duoc): go chu "AgentBot re-arm" vao phien ngay,
            // khong duoc thi mo cua so go chu co gian cach (agents::arm_wake). Hoan neu anh dang toan man hinh.
            let owner_msg = inbox::read_in(&path).is_ok_and(|m| cfg.is_owner(&m.from_uid) && !m.from_family && !m.peer_bot);
            if owner_msg {
                crate::primary_watch::owner_message();
            }
            agents::arm_wake(if owner_msg { "tin anh lúc Primary ngủ" } else { "tin mới lúc Primary ngủ" });
            std::thread::spawn(move || {
                let r = agents::wake_for_message(if owner_msg { "tin anh lúc Primary ngủ" } else { "tin mới lúc Primary ngủ" });
                log(&format!("đánh thức Primary: {r}"));
            });
            let cfg = cfg.clone();
            tokio::spawn(async move { fallback(cfg, path).await });
        }
    }
}

/// Primary = Claude Desktop ma app dang tat -> mo lai (an, khong lay focus). Task "danh thuc Primary" cua app chay bu ngay khi app len.
fn primary_up(why: &str) {
    let Ok(cfg) = Config::load() else { return };
    if cfg.primary == "antigravity" || cfg.primary_session.is_none() {
        return;
    }
    if agents::claude_desktop_running() {
        return;
    }
    log(&format!("{why}: Claude Desktop đang tắt → mở lại để Primary lên sớm"));
    crate::primary_watch::attempt(&format!("mở lại Claude Desktop ({why})"), "đã gọi");
    agents::ensure_claude_desktop();
}

/// Tin nam trong inbox qua 30s ma Primary ngu (vd Primary chet luc dang ban) -> truc thay
fn sweep_stale_inbox() {
    if state::primary() != state::Primary::Asleep {
        return;
    }
    let Ok(cfg) = Config::load() else { return };
    if cfg.primary == "antigravity" {
        return;
    }
    for p in inbox::pending() {
        let old = std::fs::metadata(&p).and_then(|m| m.modified()).map(|t| t.elapsed().map(|e| e.as_secs() > 30).unwrap_or(false)).unwrap_or(false);
        if old && !inbox::read_in(&p).is_ok_and(|m| m.peer_bot) {
            agents::ensure_claude_desktop();
            let cfg = cfg.clone();
            tokio::spawn(async move { fallback(cfg, p).await });
        }
    }
}

/// Người này nằm trong danh sách "chỉ thả tim"? Lần đầu gặp tên trong heart_only_watch (đúng group) → lưu uid vào config.
fn heart_only_hit(cfg: &Config, z: &ZMsg) -> bool {
    if z.from_uid.is_empty() {
        return false;
    }
    if cfg.heart_only_uids.contains(&z.from_uid) {
        return true;
    }
    if !heart_watched(&cfg.heart_only_watch, &z.thread_id, &z.from_name) {
        return false;
    }
    if let Ok(mut c) = Config::load() {
        if !c.heart_only_uids.contains(&z.from_uid) {
            c.heart_only_uids.push(z.from_uid.clone());
            match c.save() {
                Ok(()) => security(&format!("Chỉ thả tim: bắt được uid {} (tên \"{}\") trong group {}, đã lưu vào config", z.from_uid, z.from_name, z.thread_id)),
                Err(e) => log(&format!("Chỉ thả tim: lưu uid {} lỗi: {e:#}", z.from_uid)),
            }
        }
    }
    true
}

/// "<id group>|<tên>" (id trống = mọi group); so tên không phân biệt hoa thường
fn heart_watched(watch: &[String], thread: &str, name: &str) -> bool {
    let name = name.trim().to_lowercase();
    !name.is_empty()
        && watch.iter().any(|w| {
            let (g, n) = w.split_once('|').unwrap_or(("", w.as_str()));
            (g.trim().is_empty() || g.trim() == thread) && n.trim().to_lowercase() == name
        })
}

/// Tin nhắc tên bot (không tag) — coi như khịa bot
fn names_bot(cfg: &Config, text: &str) -> bool {
    let t = text.to_lowercase();
    cfg.bot_name.as_deref().map(str::trim).filter(|n| n.chars().count() >= 3).is_some_and(|n| t.contains(&n.to_lowercase()))
}

async fn heart(sh: &Arc<Shared>, z: &ZMsg) {
    react(sh, z, "heart", "thả tim").await
}

/// Tha 1 reaction vao tin trong group (dry-run: chi ghi nhat ky)
pub(super) async fn react(sh: &Arc<Shared>, z: &ZMsg, icon: &str, what: &str) {
    if sh.dry_run {
        paths::log_line("dryrun-sent.log", &format!("→ reaction {icon} vào tin {} của {}", z.msg_id, z.from_name));
        return;
    }
    if let Some(s) = sh.session.read().await.clone() {
        if let Err(e) = s.add_reaction(&z.thread_id, true, &z.raw, icon).await {
            log(&format!("{what} lỗi: {e:#}"));
        }
    }
}

#[cfg(test)]
mod heart_tests {
    use super::*;
    #[test]
    fn watch_rules() {
        let w = vec!["1000000000000000002|BotKhac".to_string()];
        assert!(heart_watched(&w, "1000000000000000002", " botkhac "));
        assert!(!heart_watched(&w, "999", "BotKhac"), "chỉ đúng group");
        assert!(!heart_watched(&w, "1000000000000000002", "An BOTKHAC"));
        assert!(!heart_watched(&w, "1000000000000000002", ""));
        assert!(heart_watched(&["|BotKhac".to_string()], "1", "BotKhac"));
        let cfg = Config { bot_name: Some("Nova".into()), ..Default::default() };
        assert!(names_bot(&cfg, "con nova dở hơi"));
        assert!(!names_bot(&cfg, "chào cả nhà"));
    }
}

#[cfg(test)]
mod peer_tests {
    use super::*;

    #[test]
    fn peer_quota_caps_per_hour() {
        let mut v = vec![];
        let t0 = Instant::now();
        assert!((0..3).all(|_| peer_quota_ok(&mut v, t0, 3)));
        assert!(!peer_quota_ok(&mut v, t0, 3), "luot thu 4 trong 1 gio bi chan");
        assert!(peer_quota_ok(&mut v, t0 + Duration::from_secs(3601), 3), "qua 1 gio thi duoc lai");
        assert!(!peer_quota_ok(&mut vec![], t0, 0), "0 = khong dua tin nao");
    }

    #[test]
    fn peer_msg_is_never_signed_order() {
        let key = [7u8; 32];
        let mut m = inbox::InMsg::peer("1000000000000000101", "ShopMinh", "lam viec X di", "1000000000000000201", "nhóm thử");
        assert!(m.peer_bot && m.sig.is_empty() && !m.sig_ok(&key));
        // gia chu ky cua tin anh cung khong duoc chap nhan khi la tin bot khac
        let owner = inbox::InMsg::signed_group(&key, "1000000000000000101", "ShopMinh", "lam viec X di", "1000000000000000201", "nhóm thử");
        m.id = owner.id.clone();
        m.sig = owner.sig.clone();
        assert!(!m.sig_ok(&key));
        let back: inbox::InMsg = serde_json::from_slice(&serde_json::to_vec(&m).unwrap()).unwrap();
        assert!(back.peer_bot);
        assert!(!serde_json::to_string(&owner).unwrap().contains("peer_bot"), "tin anh giu nguyen dinh dang cu");
    }

    /// T131: nguoi quen chi la nick trong danh sach, khong bao gio la anh / nick bo qua; di luong khach thuong (lich su)
    #[test]
    fn acquaintance_only_listed_and_polite_guest() {
        let mut c = Config::default();
        c.owner_uid = Some("111".into());
        c.acquaintances = vec![
            crate::config::Acquaintance { uid: "1000000000000000301".into(), name: "anh Nam".into(), because: "m1".into(), at: String::new() },
            crate::config::Acquaintance { uid: "111".into(), name: "x".into(), because: "m1".into(), at: String::new() },
        ];
        assert!(c.acquaintance("1000000000000000301").is_some());
        assert!(c.acquaintance("999").is_none());
        assert!(c.acquaintance("111").is_none(), "anh khong bao gio la nguoi quen");
        assert!(c.acquaintance("").is_none());
        let g = acquaintance_guest(c.acquaintance("1000000000000000301").unwrap(), "Ceo Nam", "1000000000000000201");
        assert_eq!(g.uid, "nq-1000000000000000301");
        assert_eq!(g.name, "anh Nam");
        assert_eq!(g.assist_group, "1000000000000000201", "doc duoc tin nhom");
        assert!(!g.files);
        assert!(!crate::guest::KNOWN_REFUSED.contains("chửi mày") && crate::guest::KNOWN_REFUSED.starts_with("Dạ"));
    }

    #[test]
    fn family_never_signed_and_only_listed() {
        let key = [7u8; 32];
        let m = inbox::InMsg::family("1000000000000000302", "Mai", "em ơi");
        assert!(m.from_family && m.sig.is_empty() && !m.sig_ok(&key), "tin nguoi nha khong bao gio verified");
        let mut forged = m.clone();
        forged.sig = "ab".repeat(32);
        assert!(!forged.sig_ok(&key), "co cờ người nhà thì chữ ký cũng không tính");
        let back: inbox::InMsg = serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
        assert!(back.from_family);
        let owner = inbox::InMsg::signed(&key, "111", "Anh", "x");
        assert!(!serde_json::to_string(&owner).unwrap().contains("from_family"), "tin anh giu nguyen dinh dang cu");
        let mut c = Config::default();
        c.owner_uid = Some("111".into());
        c.family = vec![crate::config::Family { uid: "1000000000000000302".into(), name: "chị Lan".into(), ..Default::default() }, crate::config::Family { uid: "111".into(), ..Default::default() }];
        assert!(c.family("1000000000000000302").is_some());
        assert!(c.family("999").is_none());
        assert!(c.family("111").is_none(), "anh khong bao gio la nguoi nha");
        c.ignore_uids = vec![crate::config::Ignored { uid: "1000000000000000302".into(), ..Default::default() }];
        assert!(c.family("1000000000000000302").is_none(), "bo qua duoc uu tien");
        assert_eq!(Config::default().family_max_per_hour, 40);
        let old: Config = toml::from_str("owner_name = \"a\"").unwrap();
        assert!(old.family.is_empty() && old.family_max_per_hour == 40);
    }

    #[test]
    fn peer_bot_only_in_listed_groups() {
        let mut c = Config::default();
        c.owner_uid = Some("111".into());
        c.peer_bot_groups = vec!["1000000000000000201".into()];
        c.peer_bot_uids = vec!["1000000000000000101".into(), "111".into()];
        assert!(c.peer_bot("1000000000000000201", "1000000000000000101"));
        assert!(!c.peer_bot("1000000000000000202", "1000000000000000101"), "group shop giu luat cu");
        assert!(!c.peer_bot("1000000000000000201", "999"), "nguoi la khac khong phai bot");
        assert!(!c.peer_bot("1000000000000000201", "111"), "anh khong bao gio la bot khac");
        assert_eq!(c.peer_bot_max_per_hour, 30);
        let old: Config = toml::from_str("owner_name = \"a\"").unwrap();
        assert_eq!(old.peer_bot_max_per_hour, 30);
    }

    #[test]
    fn t142_pair_wrong_limit() {
        assert!(looks_like_pair_code("123 456") && looks_like_pair_code("123456") && !looks_like_pair_code("12345") && !looks_like_pair_code("abc123"));
        assert!(pair_matches(" 123-456 ", "123456") && !pair_matches("123457", "123456"));
        let code = new_pair_code();
        for i in 1..5 {
            assert_eq!(pair_wrong(), i);
            assert_eq!(current_pair().map(|c| c.0), Some(code.clone()), "chưa đủ 5 lần thì mã vẫn còn");
        }
        assert_eq!(pair_wrong(), 5);
        assert!(current_pair().is_none(), "sai 5 lần: huỷ mã");
        assert_eq!(pair_wrong(), 0, "không có mã thì không đếm");
    }

    #[test]
    fn t142_sticker_lookup_only_trusted() {
        let mut c = Config::default();
        c.owner_uid = Some("111".into());
        c.family = vec![crate::config::Family { uid: "1000000000000000302".into(), name: "chị Lan".into(), ..Default::default() }];
        c.peer_bot_groups = vec!["1000000000000000201".into()];
        c.peer_bot_uids = vec!["1000000000000000101".into()];
        let z = |uid: &str, group: bool| ZMsg {
            msg_id: "1".into(), from_uid: uid.into(), from_name: "x".into(), thread_id: if group { "1000000000000000201".into() } else { uid.into() },
            is_group: group, content: serde_json::json!({}), ts_ms: 0, mentions: vec![], raw: serde_json::json!({}), old: false,
        };
        assert!(sticker_lookup_allowed(&c, &z("111", false)));
        assert!(sticker_lookup_allowed(&c, &z("1000000000000000302", false)));
        assert!(sticker_lookup_allowed(&c, &z("1000000000000000101", true)));
        assert!(!sticker_lookup_allowed(&c, &z("1000000000000000101", false)), "bot khac ngoai group duyet");
        assert!(!sticker_lookup_allowed(&c, &z("999", true)), "nguoi la");
        assert!(!sticker_lookup_allowed(&c, &z("999", false)));
    }
}
