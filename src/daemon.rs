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
        self.ui.lock().unwrap().login_status = s.to_string();
    }
    fn qr_ready(&self, png: &[u8]) {
        let mut u = self.ui.lock().unwrap();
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
        let mut u = self.ui.lock().unwrap();
        u.zalo_state = s.to_string();
        u.connected = connected;
    }

    /// Bat dau dang nhap QR (man hinh thiet lap goi)
    pub fn start_login(self: &Arc<Self>) {
        {
            let mut u = self.ui.lock().unwrap();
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
                let mut u = me.ui.lock().unwrap();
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

    pub fn new_pair_code(&self) -> String {
        new_pair_code()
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

/// Xep 1 tin gui anh (qua outbox de co nhat ky va gui lai neu loi)
/// Tin rieng nguoi khac dang gom de chuyen cho anh: uid -> (ten, [(gio, noi dung)], lan cuoi nhan)
static FWD: std::sync::Mutex<Vec<(String, String, Vec<(String, String)>, std::time::Instant)>> = std::sync::Mutex::new(Vec::new());

fn queue_forward(z: &ZMsg) {
    let when = chrono::DateTime::from_timestamp_millis(z.ts_ms).map(|d| d.with_timezone(&chrono::Local).format("%H:%M").to_string()).unwrap_or_default();
    let mut f = FWD.lock().unwrap();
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
        let mut f = FWD.lock().unwrap();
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
        s.push_str("(Bot không trả lời họ. Muốn nhắn lại thì anh bảo em nội dung. Tắt báo: /baotin off)");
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
            Some(a) => s2.ui.lock().unwrap().agents = a,
            None => {
                tokio::spawn(async move {
                    let a = agents::detect_and_cache().await;
                    s2.ui.lock().unwrap().agents = a;
                });
            }
        }
    }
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
    // kiem ban moi tren GitHub (khong chay o che do thu / chup thu)
    if !dry_run && !crate::gui::preview() {
        tokio::spawn(crate::update::run(notify_owner));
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
                        handle_msg(&sh, z).await;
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
            _ = t_out.tick() => process_outbox(&sh, &mut sent_chunks).await,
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
                    tokio::spawn(async {
                        tokio::time::sleep(Duration::from_secs(10)).await;
                        primary_up("máy vừa thức dậy");
                    });
                }
                agents::launch_pending_retry();
            }
            _ = t_hide.tick() => { if let Ok(c) = Config::load() { crate::winhide::enforce(&c.hide_apps); } },
            _ = t_rpc.tick() => { flush_forward(); let s = sh.session.read().await.clone(); crate::zrpc::serve(s).await; },
            _ = t_sched.tick() => run_scheduler(&sh).await,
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
            let mut u = sh.ui.lock().unwrap();
            u.bot_name = s.display_name.clone();
            u.bot_uid = s.uid.clone();
        }
        *sh.session.write().await = Some(Arc::clone(&s));
        // nghe; tu ket noi lai websocket vai lan truoc khi lam moi ca phien
        for _ in 0..6 {
            sh.set_state(&format!("Đã kết nối Zalo: {}", s.display_name), true);
            {
                let mut u = sh.ui.lock().unwrap();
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
    // khach tra cuu: DCB tu tra loi bang tim web, KHONG vao inbox Primary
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
        let mut bot_uid = sh.ui.lock().unwrap().bot_uid.clone();
        if sh.dry_run && bot_uid.is_empty() {
            bot_uid = SIM_BOT_UID.into();
        }
        // nguoi khac tra loi (trich dan) tin cua bot cung tinh, de bat chui
        let quotes_bot = !bot_uid.is_empty()
            && z.raw.pointer("/quote/ownerId").map(|v| match v { serde_json::Value::String(x) => x.clone(), o => o.to_string() }).as_deref() == Some(bot_uid.as_str());
        let tagged = z.mentions_uid(&bot_uid);
        if !tagged && !(quotes_bot && !cfg.is_owner(&z.from_uid)) {
            return;
        }
        let gname = group_name(sh, &cfg, &z.thread_id).await;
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
            if text.trim() == code {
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

/// Tra loi khach tra cuu: chi tim web (Gemini + Google Search), khong cong cu may. Moi lan ghi security.log + guest.log.
/// `group` = ten group khi khach TAG bot trong group (tra loi trong group, trich dan + tag nguoi hoi); None = tin rieng.
async fn guest_msg(sh: &Arc<Shared>, cfg: Config, z: ZMsg, g: crate::config::Guest, q: String, group: Option<String>) {
    use crate::guest;
    let q = q.trim().to_string();
    let who = format!("Khách {} ({})", g.name, g.uid);
    let in_group = group.is_some();
    let thread = if in_group { z.thread_id.clone() } else { z.from_uid.clone() };
    let mut file: Option<PathBuf> = None;
    let (reply, outcome) = if in_group && q.is_empty() && z.image_source().is_none() {
        (guest::GROUP_HELLO.to_string(), "tag trống (không trừ lượt)".to_string())
    } else if q.is_empty() || z.image_source().is_some() {
        (guest::NON_TEXT.to_string(), "không phải chữ".to_string())
    } else if let Some(why) = guest::blocked(&cfg, &q) {
        (guest::block_reply(&cfg), format!("chặn: {why}"))
    } else if !guest::begin(&g.uid) {
        (guest::BUSY.to_string(), "đang bận câu trước".to_string())
    } else {
        let r = match guest::take_quota(&g) {
            Err(n) => (guest::limit_reply(n), format!("hết lượt ({n} câu hôm nay)")),
            Ok(n) => {
                if !sh.dry_run {
                    crate::typing::start(&thread, in_group, 60);
                    if let Some(s) = sh.session.read().await.clone() {
                        let t = thread.clone();
                        tokio::spawn(async move { let _ = s.send_typing(&t, in_group).await; });
                    }
                }
                let (c2, g2, q2) = (cfg.clone(), g.clone(), q.clone());
                let (res, steps) = tokio::task::spawn_blocking(move || guest::answer(&c2, &g2, &q2)).await.unwrap_or_else(|e| (Err(anyhow::anyhow!("{e}")), vec![]));
                log(&format!("trả lời khách {}: {}", g.name, steps.join(" | ")));
                match res {
                    Ok(a) => {
                        let mut text = a.text;
                        let mut out = format!("trả lời ({}, câu {n} hôm nay)", a.model);
                        if let Some(u) = a.file_url.filter(|_| g.files && guest::wants_file(&q)) {
                            let (uid, u2) = (g.uid.clone(), u.clone());
                            match tokio::task::spawn_blocking(move || guest::download(&uid, &u2)).await.unwrap_or_else(|e| Err(anyhow::anyhow!("{e}"))) {
                                Ok(p) => {
                                    out.push_str(&format!(" + gửi file {} (tải từ {})", p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), redact_urls(&u)));
                                    file = Some(p);
                                }
                                Err(e) => {
                                    out.push_str(&format!(" (không tải được file: {e})"));
                                    text.push_str(&format!("\n(Em không tải được file về: {e}. Anh mở link nguồn ở trên giúp em nhé.)"));
                                }
                            }
                        }
                        (text, out)
                    }
                    Err(e) => {
                        guest::refund(&g.uid);
                        (guest::FAILED.to_string(), format!("lỗi (không trừ lượt): {e}"))
                    }
                }
            }
        };
        guest::end(&g.uid);
        r
    };
    crate::typing::stop(&thread, in_group);
    let (how, outcome) = match &group {
        Some(gn) => (format!("tag bot trong group \"{gn}\""), format!("[group \"{gn}\"] {outcome}")),
        None => ("nhắn riêng".to_string(), outcome),
    };
    security(&format!("{who} {how}: {} → {outcome}", q.chars().take(120).collect::<String>()));
    guest::log(&g, &q, &outcome, &reply);
    // trong group: tag nguoi hoi o dau cau + trich dan tin cua ho
    let tag = format!("@{}", z.from_name);
    let gmsg = format!("{tag} {reply}");
    let tlen = tag.encode_utf16().count();
    if sh.dry_run {
        let fl = file.as_ref().map(|p| format!(" [file {}]", p.display())).unwrap_or_default();
        let line = if in_group { format!("→ group {} [trích dẫn] {gmsg}{fl}", z.thread_id) } else { format!("→ khách {} {reply}{fl}", g.uid) };
        paths::log_line("dryrun-sent.log", &line);
        return;
    }
    let Some(s) = sh.session.read().await.clone() else { return };
    let sent = if in_group {
        match s.send_quote(&thread, true, &gmsg, &z.raw, Some((&z.from_uid, tlen))).await {
            Ok(_) => Ok(()),
            Err(e) => {
                log(&format!("trích dẫn tin khách lỗi, gửi thường: {e:#}"));
                s.send_group(&thread, &gmsg, Some((&z.from_uid, tlen))).await.map(|_| ())
            }
        }
    } else {
        s.send_text(&thread, &reply).await.map(|_| ())
    };
    if let Err(e) = sent {
        log(&format!("gửi trả lời khách {} lỗi: {e:#}", g.name));
    }
    if let Some(p) = file {
        if let Err(e) = s.send_file(&thread, in_group, &p).await {
            log(&format!("gửi file cho khách {} lỗi: {e:#}", g.name));
        }
    }
}

/// Anh co trong group khong (giu ket qua 10 phut). Khong lay duoc thanh vien -> chi tin group anh da cho bot doc.
/// Che do thu (dry run): doc state/sim_group_members.json {gid: [uid,...]}; khong co group do -> coi nhu anh co mat.
async fn owner_in_group(sh: &Arc<Shared>, cfg: &Config, gid: &str) -> bool {
    static CACHE: std::sync::LazyLock<std::sync::Mutex<HashMap<String, (Instant, bool)>>> = std::sync::LazyLock::new(Default::default);
    let Some(owner) = cfg.owner_uid.clone() else { return false };
    if sh.dry_run {
        let sim: HashMap<String, Vec<String>> = std::fs::read_to_string(paths::state().join("sim_group_members.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        return sim.get(gid).is_none_or(|m| m.contains(&owner));
    }
    if let Some((t, v)) = CACHE.lock().unwrap().get(gid) {
        if t.elapsed() < Duration::from_secs(600) {
            return *v;
        }
    }
    let fetched = match sh.session.read().await.clone() {
        Some(s) => s.group_members(gid).await.map(|m| m.iter().any(|x| x.0 == owner)),
        None => Err(anyhow::anyhow!("chưa đăng nhập Zalo")),
    };
    match fetched {
        Ok(v) => {
            CACHE.lock().unwrap().insert(gid.to_string(), (Instant::now(), v));
            v
        }
        Err(e) => {
            log(&format!("không lấy được thành viên group {gid}: {e:#}"));
            cfg.group_allowed(gid).is_some()
        }
    }
}

/// Tha reaction "da nhan" vao tin cua anh (khong cho)
async fn ack_react(sh: &Arc<Shared>, cfg: &Config, z: &ZMsg) {
    let icon = cfg.ack_react.trim().to_string();
    if icon.is_empty() || icon == "off" || z.raw.is_null() {
        return;
    }
    if let Some(s) = sh.session.read().await.clone() {
        let (thread, g, raw) = (z.thread_id.clone(), z.is_group, z.raw.clone());
        tokio::spawn(async move {
            let _ = s.add_reaction(&thread, g, &raw, &icon).await;
        });
    }
}

/// Viec anh (anh + loi yeu cau) du dieu kien -> chuyen Primary 1 lan
async fn album_flusher(sh: Arc<Shared>) {
    loop {
        tokio::time::sleep(Duration::from_secs(1)).await;
        let Some(a) = crate::imgintake::take_ready() else { continue };
        let (Ok(cfg), Some(base)) = (Config::load(), a.base.clone()) else { continue };
        let text = crate::imgintake::compose(&a);
        log(&format!("chuyển Primary việc ảnh {} ({} ảnh)", a.job, a.items.len()));
        route_to_primary(&sh, &cfg, &base, &text, None).await;
    }
}

/// Ten group: tu danh sach anh cho doc, khong thi hoi Zalo (toi da 5 giay)
async fn group_name(sh: &Arc<Shared>, cfg: &Config, gid: &str) -> String {
    if let Some(g) = cfg.group_allowed(gid) {
        return g.name.clone();
    }
    if let Some(s) = sh.session.read().await.clone() {
        if let Ok(Ok(v)) = tokio::time::timeout(Duration::from_secs(5), s.group_names(&[gid.to_string()])).await {
            if let Some((_, n)) = v.into_iter().next() {
                return n;
            }
        }
    }
    gid.to_string()
}

/// Buoc dap nguoi la trong group:
/// tag lan 1..(rude_after-1) -> tu choi kheo (AI); tu lan rude_after hoac ho chui -> AI chui lai, ho tag / tra loi tin bot
/// thi chui tiep (khong gioi han luot); cach nhau toi thieu 5 giay (don dap trong 5 giay -> chi tha 😡);
/// dem rieng tung nguoi / group, 30 phut yen thi dem lai; ho xin loi -> thoi.
#[derive(PartialEq, Debug)]
enum Step {
    Silent,
    Polite(u32),
    Rude(u32),
    ReactOnly,
    Forgive,
}

impl Step {
    fn label(&self) -> String {
        match self {
            Step::Silent => "im".into(),
            Step::Polite(n) => format!("từ chối khéo (lần tag {n})"),
            Step::Rude(n) => format!("chửi lại (lượt {n})"),
            Step::ReactOnly => "chỉ thả 😡 (chưa đủ 5 giây)".into(),
            Step::Forgive => "họ xin lỗi → thôi, đếm lại từ đầu".into(),
        }
    }
}

struct Rec {
    last: std::time::Instant,
    tags: u32,
    rude: bool,
    rounds: u32,
    sent: Option<std::time::Instant>,
    said: Vec<String>,
}
type StrangerMap = HashMap<String, Rec>;

fn is_apology(t: &str) -> bool {
    let f = format!(" {} ", crate::swear::strip(t).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "));
    [" xin loi ", " sorry ", " sr ", " xl ", " sorri "].iter().any(|w| f.contains(w))
}

fn stranger_step(m: &mut StrangerMap, key: &str, tagged: bool, abusive: bool, apology: bool, rude_after: u32, now: std::time::Instant) -> Step {
    m.retain(|_, r| now.duration_since(r.last) < Duration::from_secs(1800));
    if apology && !abusive {
        return if m.remove(key).is_some() { Step::Forgive } else { Step::Silent };
    }
    let r = m.entry(key.to_string()).or_insert(Rec { last: now, tags: 0, rude: false, rounds: 0, sent: None, said: vec![] });
    r.last = now;
    if tagged {
        r.tags += 1;
    }
    if abusive || (rude_after > 0 && r.tags >= rude_after) {
        r.rude = true;
    }
    let fast = r.sent.is_some_and(|t| now.duration_since(t) < Duration::from_secs(5));
    if r.rude {
        if fast {
            return Step::ReactOnly;
        }
        r.sent = Some(now);
        r.rounds += 1;
        return Step::Rude(r.rounds);
    }
    if !tagged || fast {
        return Step::Silent;
    }
    r.sent = Some(now);
    Step::Polite(r.tags)
}

fn stranger_map() -> std::sync::MutexGuard<'static, StrangerMap> {
    use std::sync::{Mutex, OnceLock};
    static M: OnceLock<Mutex<StrangerMap>> = OnceLock::new();
    M.get_or_init(|| Mutex::new(HashMap::new())).lock().unwrap_or_else(|e| e.into_inner())
}

fn stranger_next(key: &str, tagged: bool, abusive: bool, apology: bool, rude_after: u32) -> Step {
    stranger_step(&mut stranger_map(), key, tagged, abusive, apology, rude_after, std::time::Instant::now())
}

async fn stranger_reply(sh: &Arc<Shared>, cfg: &Config, z: &ZMsg, gname: &str, key: &str, step: Step, body: String) {
    use crate::retort::Kind;
    let (kind, round) = match step {
        Step::Polite(n) => (Kind::Polite, n),
        Step::Rude(n) => (Kind::Rude, n),
        Step::ReactOnly => {
            angry(sh, z).await;
            return;
        }
        Step::Silent | Step::Forgive => return,
    };
    if kind == Kind::Rude {
        angry(sh, z).await;
    }
    let now = chrono::Local::now().timestamp_millis();
    let recent: Vec<String> = groups::read(&z.thread_id, now - 15 * 60_000, now + 60_000, 6)
        .unwrap_or_default()
        .into_iter()
        .filter(|m| if z.msg_id.is_empty() { m.ts_ms != z.ts_ms } else { m.msg_id != z.msg_id })
        .map(|m| format!("{}: {}", m.from_name, m.text.chars().take(150).collect::<String>()))
        .collect();
    let recent = recent[recent.len().saturating_sub(3)..].to_vec();
    let said = stranger_map().get(key).map(|r| r.said.clone()).unwrap_or_default();
    let ctx = crate::retort::Ctx { their_name: z.from_name.clone(), their_text: body, recent, round, said: said.clone() };
    let c2 = cfg.clone();
    let ai = tokio::task::spawn_blocking(move || {
        let (r, steps) = crate::retort::write_traced(&c2, kind, &ctx, Duration::from_secs(12));
        log(&format!("câu đáp người lạ: {}", steps.join(" | ")));
        r
    })
    .await;
    let bot = crate::persona::load(cfg).name;
    let owner = cfg.owner_name.clone().unwrap_or_else(|| "chủ của tôi".into());
    let short = owner.split_whitespace().last().unwrap_or(&owner).to_string();
    let (line, src) = match ai {
        Ok(Ok(l)) => (l, "AI".to_string()),
        other => {
            let why = match other {
                Ok(Err(e)) => e.to_string(),
                Err(e) => e.to_string(),
                _ => String::new(),
            };
            log(&format!("câu đáp người lạ: dùng câu soạn sẵn ({why})"));
            let line = match kind {
                Kind::Polite => format!("Xin lỗi, tôi là {bot} chỉ được thiết lập để hỗ trợ và phản hồi {owner}."),
                Kind::Rude => {
                    let pool: Vec<String> = cfg.rude_replies.iter().chain(cfg.swear_replies.iter()).cloned().filter(|l| !l.trim().is_empty()).collect();
                    let fresh: Vec<&String> = pool.iter().filter(|l| !said.contains(l)).collect();
                    let pick = if fresh.is_empty() { pool.get(rand::random::<usize>() % pool.len().max(1)) } else { Some(fresh[rand::random::<usize>() % fresh.len()]) };
                    pick.cloned().unwrap_or_else(|| cfg.swear_reply.clone())
                }
            };
            (line.replace("{bot}", &bot).replace("{owner_short}", &short).replace("{owner}", &owner), format!("câu soạn sẵn — {}", why.chars().take(80).collect::<String>()))
        }
    };
    if let Some(r) = stranger_map().get_mut(key) {
        r.said.push(line.clone());
        if r.said.len() > 8 {
            r.said.remove(0);
        }
    }
    security(&format!("Đáp {} ({}) trong group \"{gname}\" [{}, {src}]: {line}", z.from_name, z.from_uid, if kind == Kind::Rude { "chửi" } else { "từ chối" }));
    let tag = format!("@{}", z.from_name);
    let msg = format!("{tag} {line}");
    let len = tag.encode_utf16().count();
    if sh.dry_run {
        paths::log_line("dryrun-sent.log", &format!("→ group {} {}{}", z.thread_id, if kind == Kind::Rude { "[trích dẫn] " } else { "" }, msg));
        return;
    }
    let Some(s) = sh.session.read().await.clone() else { return };
    let r = if kind == Kind::Rude {
        match s.send_quote(&z.thread_id, true, &msg, &z.raw, Some((&z.from_uid, len))).await {
            Ok(_) => Ok(()),
            Err(e) => {
                log(&format!("trích dẫn tin lỗi, gửi thường: {e:#}"));
                s.send_group(&z.thread_id, &msg, Some((&z.from_uid, len))).await.map(|_| ())
            }
        }
    } else {
        s.send_group(&z.thread_id, &msg, Some((&z.from_uid, len))).await.map(|_| ())
    };
    if let Err(e) = r {
        log(&format!("gửi câu đáp người lạ vào group lỗi: {e:#}"));
    }
}

async fn angry(sh: &Arc<Shared>, z: &ZMsg) {
    if sh.dry_run {
        paths::log_line("dryrun-sent.log", &format!("→ reaction angry vào tin {} của {}", z.msg_id, z.from_name));
        return;
    }
    if let Some(s) = sh.session.read().await.clone() {
        if let Err(e) = s.add_reaction(&z.thread_id, true, &z.raw, "angry").await {
            log(&format!("thả reaction giận lỗi: {e:#}"));
        }
    }
}

/// "@Ten1 @Ten2 noi dung" + mentionInfo (uid, vi tri, do dai) tinh theo UTF-16 nhu Zalo
fn build_tags(who: &[(String, String)], text: &str) -> (String, Vec<(String, usize, usize)>) {
    let (mut head, mut tags) = (String::new(), vec![]);
    for (uid, name) in who {
        let t = format!("@{name}");
        tags.push((uid.clone(), head.encode_utf16().count(), t.encode_utf16().count()));
        head.push_str(&t);
        head.push(' ');
    }
    (format!("{head}{text}"), tags)
}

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
/// Xep 1 tin vao group, tag anh
fn send_to_group_owner(_cfg: &Config, gid: &str, text: &str) {
    let id = format!("g{}", chrono::Local::now().timestamp_millis());
    let _ = std::fs::create_dir_all(thread_file(&id).parent().unwrap());
    let _ = std::fs::write(thread_file(&id), gid);
    let _ = inbox::OutMsg::new(&id, "text", text, vec![]).write();
}

async fn route_to_primary(sh: &Arc<Shared>, cfg: &Config, z: &ZMsg, text: &str, group: Option<(String, String)>) {
    // anh tra loi (trich dan) 1 tin: kem noi dung + link anh goc cua tin do
    let with_quote;
    let text = match z.quote_text() {
        Some(q) => {
            with_quote = format!("{text}\n{q}");
            with_quote.as_str()
        }
        None => text,
    };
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
    };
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
            agents::ensure_claude_desktop();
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
    agents::ensure_claude_desktop();
}

/// Kenh du phong Telegram: long polling getUpdates (chi khi anh da nhap token)
async fn telegram_loop(sh: Arc<Shared>) {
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

async fn handle_tg(sh: &Arc<Shared>, tok: &str, msg: &serde_json::Value) {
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
        let _ = telegram::send_text(tok, chat, "Kênh dự phòng của bot. Nhắn bình thường như trên Zalo, Primary sẽ trả lời ở đây. Các lệnh /groups, /ten… vẫn dùng trên Zalo.").await;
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
async fn send_tg(tok: &str, chat: i64, m: &inbox::OutMsg) -> anyhow::Result<()> {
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
fn tg_fail(p: &std::path::Path, reset: bool) -> u32 {
    use std::sync::{Mutex, OnceLock};
    static M: OnceLock<Mutex<HashMap<PathBuf, u32>>> = OnceLock::new();
    let mut m = M.get_or_init(|| Mutex::new(HashMap::new())).lock().unwrap();
    if reset {
        m.remove(p);
        return 0;
    }
    let n = m.entry(p.to_path_buf()).or_insert(0);
    *n += 1;
    *n
}

/// Antigravity tra loi tam khi Primary Claude ngu. Neu Primary vua day va lay tin truoc thi thoi.
async fn fallback(cfg: Config, path: PathBuf) {
    let Some(claimed) = inbox::claim(&path, &paths::inbox_fallback()) else { return };
    let Ok(m) = inbox::read_in(&claimed) else { return };
    let ans = agents::fallback_answer(&cfg, &m.text).await;
    let _ = std::fs::write(claimed.with_extension("answer.txt"), &ans);
    let _ = inbox::OutMsg::new(&m.id, "text", &ans, vec![]).write();
}

/// Primary = Antigravity (tuy chon): tra loi truc tiep, che do chi doc.
async fn antigravity_primary(cfg: Config, path: PathBuf) {
    let Some(claimed) = inbox::claim(&path, &paths::inbox_processed()) else { return };
    let Ok(m) = inbox::read_in(&claimed) else { return };
    let prompt = format!(
        "{}Bạn là Primary của AgentBot (chế độ Antigravity, chỉ đọc). Trả lời anh chủ bằng tiếng Việt, ngắn gọn. \
Việc cần ghi/xoá/tải/chạy lệnh: nói rõ cần Claude Desktop làm Primary. Câu hỏi cần anh chọn: viết \"Anh chọn phương án nào\" và liệt kê 1. 2. …\n\
Tin của anh:\n<<<\n{}\n>>>",
        brain::context_block(&cfg),
        m.text
    );
    let ans = agents::agy(&prompt, &cfg.researcher_model, &paths::agents().join("primary"), "plan", false, Duration::from_secs(600))
        .await
        .unwrap_or_else(|e| format!("Em gặp lỗi khi xử lý: {e}"));
    brain::joblog(&cfg, "primary (Antigravity)", "Zalo", &m.text, &ans);
    let _ = inbox::OutMsg::new(&m.id, "text", &ans, vec![]).write();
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
        if old {
            agents::ensure_claude_desktop();
            let cfg = cfg.clone();
            tokio::spawn(async move { fallback(cfg, p).await });
        }
    }
}

async fn handle_command(sh: &Arc<Shared>, cfg: &mut Config, t: &str) -> bool {
    let mut parts = t.split_whitespace();
    let cmd = parts.next().unwrap_or("").to_lowercase();
    match cmd.as_str() {
        "/help" => {
            let name = crate::persona::load(cfg).name;
            notify_owner(&format!("Lệnh của {name}:\n/status — tình trạng bot\n/groups — chọn group bot được đọc\n/groups off <số> — thôi đọc 1 group và xoá dữ liệu đã lưu\n/alarms — lịch hẹn sắp tới\n/ten <tên mới> — đổi tên bot\n/an [claude|antigravity] — ẩn cửa sổ app agent (đỡ Alt+Tab nhầm)\n/hien [claude|antigravity] — hiện lại\n/baotin on|off — tự chuyển cho anh tin người khác nhắn riêng cho bot\n/tinhcach — xem tính cách hiện tại\n/tinhcach <mô tả> — đặt tính cách mới (vd: vui vẻ, hay đùa, trả lời thật ngắn)\n/tinhcach mac-dinh — về tính cách mặc định\nCòn lại: nhắn bình thường, Primary sẽ xử lý. Anh cũng có thể nói kiểu \"từ giờ nói chuyện nghiêm túc hơn\", bot sẽ tự ghi nhớ."));
            true
        }
        "/baotin" | "/báotin" => {
            let arg = t.split_once(char::is_whitespace).map(|(_, r)| r.trim().to_lowercase()).unwrap_or_default();
            match arg.as_str() {
                "on" | "bat" | "bật" => cfg.forward_dms = true,
                "off" | "tat" | "tắt" => cfg.forward_dms = false,
                _ => {}
            }
            let _ = cfg.save();
            notify_owner(if cfg.forward_dms {
                "Báo tin riêng: BẬT. Ai nhắn riêng cho nick bot, em chuyển cho anh ngay (gom tin trong 5 giây). Tắt: /baotin off"
            } else {
                "Báo tin riêng: TẮT. Tin vẫn được lưu, anh hỏi em mới đọc. Bật: /baotin on"
            });
            true
        }
        "/an" | "/ẩn" | "/hien" | "/hiện" => {
            let hide = cmd == "/an" || cmd == "/ẩn";
            let arg = t.split_once(char::is_whitespace).map(|(_, r)| r.trim().to_lowercase()).unwrap_or_default();
            let apps: Vec<&str> = match arg.as_str() {
                "claude" => vec!["claude-desktop"],
                "antigravity" | "agy" | "gemini" => vec!["antigravity"],
                "" | "tatca" | "tất cả" | "all" => vec!["claude-desktop", "antigravity"],
                _ => {
                    notify_owner("Dùng: /an [claude|antigravity] hoặc /hien [claude|antigravity] (bỏ trống = cả hai)");
                    return true;
                }
            };
            for a in &apps {
                if hide {
                    if !cfg.hide_apps.iter().any(|x| x == a) {
                        cfg.hide_apps.push(a.to_string());
                    }
                } else {
                    cfg.hide_apps.retain(|x| x != a);
                    crate::winhide::restore(Some(a));
                }
            }
            let _ = cfg.save();
            if hide {
                crate::winhide::enforce(&cfg.hide_apps);
            }
            notify_owner(&format!("Đã {} cửa sổ: {}", if hide { "ẩn (khỏi màn hình, taskbar, Alt+Tab)" } else { "hiện lại" }, apps.iter().map(|a| if *a == "claude-desktop" { "Claude Desktop" } else { "Antigravity" }).collect::<Vec<_>>().join(", ")));
            true
        }
        "/ten" | "/name" | "/doiten" => {
            let arg = t.split_once(char::is_whitespace).map(|(_, r)| r.trim()).unwrap_or("");
            if arg.is_empty() {
                notify_owner(&format!("Tên bot hiện tại: {}. Đổi tên: /ten <tên mới>", crate::persona::load(cfg).name));
            } else {
                match crate::persona::set_name(arg) {
                    Ok(n) => notify_owner(&format!("Dạ, từ giờ em tên là {n}.")),
                    Err(e) => notify_owner(&format!("Chưa đổi được tên: {e}")),
                }
            }
            true
        }
        "/tinhcach" | "/tínhcách" | "/persona" => {
            let arg = t.split_once(char::is_whitespace).map(|(_, r)| r.trim()).unwrap_or("");
            let r = if arg.is_empty() {
                let p = crate::persona::load(cfg);
                Ok(format!("Tính cách hiện tại của {}:\n{}{}", p.name, p.traits, if p.learned.is_empty() { String::new() } else { format!("\n\nEm đã học được anh thích:\n{}", p.learned) }))
            } else if arg.eq_ignore_ascii_case("mac-dinh") || arg == "mặc định" {
                crate::persona::reset_traits().map(|_| "Dạ, em đã về tính cách mặc định.".to_string())
            } else {
                crate::persona::set_traits(arg).map(|_| format!("Dạ, em đã lưu tính cách mới:\n{arg}"))
            };
            notify_owner(&r.unwrap_or_else(|e| format!("Chưa lưu được: {e}")));
            true
        }
        "/status" => {
            let ui = sh.ui.lock().unwrap().clone();
            let upcoming = scheduler::list(cfg).into_iter().filter(|s| s.state == "pending").count();
            notify_owner(&format!(
                "AgentBot\n• Zalo: {}\n• Primary: {} ({})\n• Lịch hẹn sắp tới: {}\n• Group được đọc: {}\n• Brain: {}",
                ui.zalo_state,
                if cfg.primary == "antigravity" { "Antigravity" } else { "Claude Desktop" },
                state::primary().label(),
                upcoming,
                cfg.groups_allowed.len(),
                if brain::available(cfg) { "NAS OK" } else { "KHÔNG truy cập được NAS" }
            ));
            true
        }
        "/alarms" => {
            let v: Vec<String> = scheduler::list(cfg).into_iter().filter(|s| s.state == "pending" || s.state == "firing").map(|s| format!("• {} — {}{}", s.due_at().format("%H:%M %d/%m"), s.title, if s.alarm { " (báo thức)" } else { "" })).collect();
            notify_owner(&if v.is_empty() { "Không có lịch hẹn nào.".to_string() } else { format!("Lịch hẹn:\n{}", v.join("\n")) });
            true
        }
        "/groups" => {
            if parts.next().map(str::to_lowercase).as_deref() == Some("off") {
                let n: usize = parts.next().and_then(|x| x.parse().ok()).unwrap_or(0);
                if n >= 1 && n <= cfg.groups_allowed.len() {
                    let g = cfg.groups_allowed.remove(n - 1);
                    groups::forget(&g.id);
                    let _ = cfg.save();
                    notify_owner(&format!("Đã thôi đọc group \"{}\" và xoá dữ liệu đã lưu.", g.name));
                } else {
                    notify_owner("Số group không đúng. Gõ /groups để xem danh sách.");
                }
                return true;
            }
            let sess = sh.session.read().await.clone();
            let Some(s) = sess else {
                notify_owner("Zalo chưa kết nối, chưa lấy được danh sách group.");
                return true;
            };
            match async { let ids = s.all_group_ids().await?; s.group_names(&ids).await }.await {
                Ok(mut list) => {
                    list.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
                    if list.is_empty() {
                        notify_owner("Nick bot chưa tham gia group nào. Anh thêm nick bot vào group rồi gõ /groups lại.");
                        return true;
                    }
                    let _ = paths::write_atomic(&pick_file(), &serde_json::to_vec(&list).unwrap_or_default());
                    let mut msg = String::from("Anh cho bot đọc group nào? Gõ các số, cách nhau dấu phẩy (vd 1,3). Gõ 0 để không đọc group nào. Dấu ✓ là group đang được đọc.\n\n");
                    for (i, (id, name)) in list.iter().enumerate() {
                        msg.push_str(&format!("{}. {}{}\n", i + 1, name, if cfg.group_allowed(id).is_some() { " ✓" } else { "" }));
                    }
                    notify_owner(msg.trim_end());
                }
                Err(e) => notify_owner(&format!("Không lấy được danh sách group: {e}")),
            }
            true
        }
        _ => false,
    }
}

fn apply_group_pick(cfg: &mut Config, t: &str) {
    let Ok(raw) = std::fs::read(pick_file()) else { return };
    let _ = std::fs::remove_file(pick_file());
    let list: Vec<(String, String)> = serde_json::from_slice(&raw).unwrap_or_default();
    let nums: Vec<usize> = t.split(|c: char| c == ',' || c == ' ').filter_map(|x| x.trim().parse().ok()).collect();
    if nums == [0] {
        for g in &cfg.groups_allowed {
            groups::forget(&g.id);
        }
        cfg.groups_allowed.clear();
        let _ = cfg.save();
        notify_owner("Đã tắt đọc tất cả group và xoá dữ liệu đã lưu.");
        return;
    }
    let bad: Vec<usize> = nums.iter().copied().filter(|n| *n == 0 || *n > list.len()).collect();
    if !bad.is_empty() {
        notify_owner(&format!("Số không hợp lệ: {:?}. Gõ /groups để chọn lại.", bad));
        return;
    }
    let chosen: Vec<GroupAllow> = nums.iter().map(|n| GroupAllow { id: list[n - 1].0.clone(), name: list[n - 1].1.clone() }).collect();
    for g in &cfg.groups_allowed {
        if !chosen.iter().any(|c| c.id == g.id) {
            groups::forget(&g.id);
        }
    }
    cfg.groups_allowed = chosen;
    let _ = cfg.save();
    notify_owner(&format!(
        "Bot sẽ đọc (chỉ nghe; chỉ nói trong group khi anh tag bot):\n{}\nMuốn tóm tắt, anh nhắn vd: \"tóm tắt group {} hôm nay\".",
        cfg.groups_allowed.iter().enumerate().map(|(i, g)| format!("{}. {}", i + 1, g.name)).collect::<Vec<_>>().join("\n"),
        cfg.groups_allowed.first().map(|g| g.name.as_str()).unwrap_or("")
    ));
}

async fn process_outbox(sh: &Arc<Shared>, sent_chunks: &mut HashMap<PathBuf, usize>) {
    let Ok(cfg) = Config::load() else { return };
    let Some(owner) = cfg.owner_uid.clone() else { return };
    let sess = sh.session.read().await.clone();
    let tg_tok = if cfg.telegram_owner_id.is_some() { telegram::token() } else { None };
    for p in inbox::outbox_pending() {
        let Ok(b) = std::fs::read(&p) else { continue };
        let Ok(m) = serde_json::from_slice::<inbox::OutMsg>(&b) else {
            let _ = std::fs::rename(&p, paths::outbox_sent().join(format!("BAD-{}", p.file_name().unwrap().to_string_lossy())));
            continue;
        };
        // tra loi lenh anh go tren HUD: chi hien tren HUD (gui nguoi khac van qua Zalo ben duoi)
        if m.to_contact.is_empty() && inbox::channel_of(&m.reply_to).as_deref() == Some("hud") {
            let _ = std::fs::rename(&p, paths::outbox_sent().join(format!("HUD-{}", p.file_name().unwrap().to_string_lossy())));
            continue;
        }
        // Telegram: tra loi tin anh nhan qua Telegram; hoac Zalo mat ket noi > 1 phut thi tin cho anh di qua Telegram
        if let Some(tok) = &tg_tok {
            let chat = telegram::chat_for(&m.reply_to).or_else(|| {
                (m.to_contact.is_empty() && reply_group(&m.reply_to).is_none() && (sess.is_none() || sh.dry_run) && zalo_down_long()).then(|| cfg.telegram_owner_id).flatten()
            });
            if let Some(chat) = chat {
                if !m.to_contact.is_empty() {
                    // gui nguoi khac van chi qua Zalo
                } else {
                    let res = if sh.dry_run {
                        paths::log_line("dryrun-sent.log", &format!("→ telegram {chat} [{}] {}", m.kind, m.render().replace('\n', " ⏎ ")));
                        Ok(())
                    } else {
                        send_tg(tok, chat, &m).await
                    };
                    match res {
                        Ok(()) => {
                            tg_fail(&p, true);
                            if m.kind != "react" {
                                crate::typing::stop(&telegram::typing_key(chat), false);
                            }
                            let _ = std::fs::rename(&p, paths::outbox_sent().join(format!("TG-{}", p.file_name().unwrap().to_string_lossy())));
                        }
                        Err(e) => {
                            let n = tg_fail(&p, false);
                            log(&format!("gửi Telegram lỗi (lần {n}): {e}"));
                            if n >= 30 {
                                tg_fail(&p, true);
                                let _ = std::fs::rename(&p, paths::outbox_sent().join(format!("FAILED-TG-{}", p.file_name().unwrap().to_string_lossy())));
                            }
                        }
                    }
                    continue;
                }
            }
        }
        // Zalo chua ket noi: giu tin lai (khong chan tin Telegram phia sau)
        if sess.is_none() && !sh.dry_run {
            continue;
        }
        if !m.to_contact.is_empty() && m.kind == "react_other" {
            let zid = m.options.first().cloned().unwrap_or_default();
            if sh.dry_run {
                paths::log_line("dryrun-sent.log", &format!("→ reaction {} vào tin {zid} của {}", m.text, m.to_contact));
                let _ = std::fs::rename(&p, paths::outbox_sent().join(p.file_name().unwrap()));
                continue;
            }
            let Some(s) = &sess else { return };
            let res: anyhow::Result<()> = async {
                if !owner_order_ok(&m.because) {
                    anyhow::bail!("không có lệnh hợp lệ của anh cho lần này");
                }
                let meta = msg_meta(&format!("z{zid}")).ok_or_else(|| anyhow::anyhow!("không còn thông tin tin gốc {zid}"))?;
                let from = match &meta["raw"]["uidFrom"] { serde_json::Value::String(x) => x.clone(), v => v.to_string() };
                if from != m.to_contact {
                    anyhow::bail!("tin {zid} không phải của người này");
                }
                s.add_reaction(&m.to_contact, false, &meta["raw"], &m.text).await
            }
            .await;
            let tag = if res.is_ok() { "" } else { "FAILED-" };
            let _ = std::fs::rename(&p, paths::outbox_sent().join(format!("{tag}{}", p.file_name().unwrap().to_string_lossy())));
            match res {
                Ok(()) => {
                    security(&format!("Đã thả reaction {} vào tin {zid} của UID {} (lệnh anh: {})", m.text, m.to_contact, m.because));
                    notify_owner(&format!("Đã thả reaction \"{}\" vào tin của {}.", m.text, if m.reply_to.is_empty() { m.to_contact.as_str() } else { m.reply_to.as_str() }));
                }
                Err(e) => notify_owner(&format!("Chưa thả được reaction: {e}")),
            }
            continue;
        }
        if !m.to_contact.is_empty() {
            if sh.dry_run {
                paths::log_line("dryrun-sent.log", &format!("→ danh bạ \"{}\" {}", m.to_contact, m.render().replace('\n', " ⏎ ")));
                let _ = std::fs::rename(&p, paths::outbox_sent().join(p.file_name().unwrap()));
                continue;
            }
            let Some(s) = &sess else { return };
            let _ = crate::zalo::api::take_client_ids(); // bo id cu
            let res = send_to_contact(s, &m).await;
            crate::unsend::record_sent_ids(&p.file_name().unwrap().to_string_lossy(), &crate::zalo::api::take_client_ids());
            let tag = if res.is_ok() { "" } else { "FAILED-" };
            let _ = std::fs::rename(&p, paths::outbox_sent().join(format!("{tag}{}", p.file_name().unwrap().to_string_lossy())));
            match res {
                Ok(name) => {
                    security(&format!("Đã gửi tin cho người khác: {name} (lệnh anh: {})", m.because));
                    notify_owner(&format!("Đã gửi cho {name}{}.", if m.kind == "voice" { String::new() } else { format!(" ({} ký tự)", m.render().chars().count()) }));
                }
                Err(e) => {
                    log(&format!("gửi cho \"{}\" lỗi: {e}", m.to_contact));
                    notify_owner(&format!("Chưa gửi được cho \"{}\": {e}", m.to_contact));
                }
            }
            continue;
        }
        let to_group = reply_group(&m.reply_to);
        let fname = p.file_name().unwrap().to_string_lossy().to_string();
        if !sent_chunks.contains_key(&p) {
            let _ = crate::zalo::api::take_client_ids(); // bo id cua tin khong thuoc file nay
        }
        // reaction / sticker / anh: gui 1 lan, loi thi bao anh (khong lap lai mai)
        if matches!(m.kind.as_str(), "react" | "sticker" | "image" | "file" | "voice") {
            let (thread, is_group) = match &to_group {
                Some(g) => (g.clone(), true),
                None => (owner.clone(), false),
            };
            let res: anyhow::Result<()> = if sh.dry_run {
                paths::log_line("dryrun-sent.log", &format!("→ {thread} [{}] {} {}", m.kind, m.text, m.options.join(" ")));
                Ok(())
            } else if let Some(s) = &sess {
                match m.kind.as_str() {
                    "react" => match msg_meta(&m.reply_to) {
                        Some(meta) => s.add_reaction(&thread, is_group, &meta["raw"], &m.text).await,
                        None => Err(anyhow::anyhow!("không còn thông tin tin gốc {}", m.reply_to)),
                    },
                    "sticker" => s.send_sticker(&thread, is_group, &m.text).await,
                    "voice" => {
                        // doc thanh giong roi gui tin thoai; loi thi gui chu de anh khong mat tin
                        let cfg2 = Config::load().unwrap_or_default();
                        let text = m.text.clone();
                        // "voice=Ten": giong rieng cho tin nay (nghe thu)
                        let vo = m.options.iter().find_map(|o| o.strip_prefix("voice=")).map(str::to_string);
                        // "style=...": phong cach / toc do rieng cho tin nay (nghe thu)
                        let so = m.options.iter().find_map(|o| o.strip_prefix("style=")).map(str::to_string);
                        // "wav=<file>": giong doc san (nhac dai) -> gui ban sao, giu file goc
                        let pre = m.options.iter().find_map(|o| o.strip_prefix("wav=")).map(std::path::PathBuf::from).filter(|p| p.is_file());
                        let voice = match tokio::task::spawn_blocking(move || match pre {
                            Some(p) => {
                                let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("wav").to_string();
                                let tmp = paths::state().join("voice").join(format!("nag{}.{ext}", chrono::Local::now().format("%H%M%S%3f")));
                                let _ = std::fs::create_dir_all(tmp.parent().unwrap());
                                std::fs::copy(&p, &tmp).map(|_| tmp).map_err(anyhow::Error::from)
                            }
                            None => crate::tts::synth_full(&cfg2, &text, vo.as_deref(), so.as_deref()),
                        })
                        .await
                        {
                            Ok(Ok(f)) => {
                                let r = s.send_voice(&thread, is_group, &f).await;
                                let _ = std::fs::remove_file(&f);
                                r
                            }
                            Ok(Err(e)) => Err(e),
                            Err(e) => Err(anyhow::anyhow!("{e}")),
                        };
                        match voice {
                            Ok(()) => Ok(()),
                            Err(e) => {
                                log(&format!("gửi tin thoại lỗi, gửi chữ thay: {e}"));
                                let body = format!("{}\n(em chưa nói được: {e})", m.text);
                                if is_group { s.send_group(&thread, &body, None).await.map(|_| ()) } else { s.send_text(&thread, &body).await.map(|_| ()) }
                            }
                        }
                    }
                    "file" => {
                        let r = s.send_file(&thread, is_group, std::path::Path::new(m.options.first().map(String::as_str).unwrap_or(""))).await;
                        if r.is_ok() && !m.text.trim().is_empty() {
                            let _ = if is_group { s.send_group(&thread, &m.text, None).await.map(|_| ()) } else { s.send_text(&thread, &m.text).await.map(|_| ()) };
                        }
                        r
                    }
                    _ => s.send_image(&thread, is_group, std::path::Path::new(m.options.first().map(String::as_str).unwrap_or("")), &m.text).await,
                }
            } else {
                return; // chua ket noi: giu lai, thu sau
            };
            let tag = if res.is_ok() { "" } else { "FAILED-" };
            crate::unsend::record_sent_ids(&fname, &crate::zalo::api::take_client_ids());
            if m.kind != "react" {
                crate::typing::stop(&thread, is_group);
            }
            let _ = std::fs::rename(&p, paths::outbox_sent().join(format!("{tag}{}", p.file_name().unwrap().to_string_lossy())));
            if let Err(e) = res {
                log(&format!("gửi {} lỗi: {e}", m.kind));
                notify_owner(&format!("Em chưa gửi được {} cho anh: {e}", match m.kind.as_str() { "react" => "reaction", "sticker" => "sticker", "file" => "file", "voice" => "tin thoại", _ => "ảnh" }));
            }
            continue;
        }
        let quote_raw = if m.quote { msg_meta(&m.reply_to).map(|v| v["raw"].clone()) } else { None };
        let parts = inbox::chunk(&m.render(), 1900);
        let start = *sent_chunks.get(&p).unwrap_or(&0);
        let mut done = start;
        for (i, part) in parts.iter().enumerate().skip(start) {
            // vao group: tag anh o dau phan dau tien
            // vao group: phan dau tag anh (hoac nhung nguoi anh bao tag: m.mentions)
            let (body, tags): (String, Vec<(String, usize, usize)>) = match &to_group {
                Some(_) if i == 0 => {
                    let who: Vec<(String, String)> = if m.mentions.is_empty() {
                        vec![(owner.clone(), cfg.owner_name.clone().unwrap_or_else(|| "anh".into()))]
                    } else {
                        m.mentions.clone()
                    };
                    build_tags(&who, part)
                }
                _ => (part.clone(), vec![]),
            };
            let ok = if sh.dry_run {
                let dest = to_group.as_ref().map(|g| format!("group {g}")).unwrap_or_else(|| owner.clone());
                paths::log_line("dryrun-sent.log", &format!("→ {dest} [{}/{}] {}", i + 1, parts.len(), body.replace('\n', " ⏎ ")));
                true
            } else if let Some(s) = &sess {
                let quoted = match (&quote_raw, i) {
                    (Some(raw), 0) => {
                        let (t, g) = match &to_group { Some(g) => (g.as_str(), true), None => (owner.as_str(), false) };
                        match s.send_quote_tags(t, g, if g { &body } else { part }, raw, if g { &tags } else { &[] }).await {
                            Ok(id) => Some(Ok(id)),
                            Err(e) => {
                                log(&format!("trích dẫn lỗi, gửi thường: {e}"));
                                None
                            }
                        }
                    }
                    _ => None,
                };
                let r = match quoted {
                    Some(r) => r,
                    None => match &to_group {
                        Some(g) => s.send_group_tags(g, &body, &tags).await,
                        None => s.send_text(&owner, part).await,
                    },
                };
                match r {
                    Ok(_) => true,
                    Err(e) => {
                        log(&format!("gửi Zalo lỗi: {e}"));
                        false
                    }
                }
            } else {
                false
            };
            if !ok {
                break;
            }
            done = i + 1;
            if parts.len() > 1 {
                tokio::time::sleep(Duration::from_millis(700)).await;
            }
        }
        crate::unsend::record_sent_ids(&fname, &crate::zalo::api::take_client_ids());
        if done > start {
            match &to_group { Some(g) => crate::typing::stop(g, true), None => crate::typing::stop(&owner, false) }
        }
        if done >= parts.len() {
            sent_chunks.remove(&p);
            let _ = std::fs::rename(&p, paths::outbox_sent().join(p.file_name().unwrap()));
        } else {
            sent_chunks.insert(p.clone(), done);
            return; // giu thu tu: tin sau cho tin truoc
        }
    }
}

/// Gui cho 1 nguoi trong danh ba nick bot. Kiem lai: co lenh cua anh (tin da ky), nguoi nhan nam trong danh ba,
/// khong qua 30 tin / gio cho nguoi khac. Tra ve ten nguoi nhan.
/// Tin `because` phai la tin da ky cua anh
pub(crate) fn owner_order_ok(because: &str) -> bool {
    let Ok(cfg) = Config::load() else { return false };
    [paths::inbox_processed(), paths::inbox_fallback()]
        .iter()
        .map(|d| d.join(format!("{because}.json")))
        .find(|p| p.exists())
        .and_then(|p| inbox::read_in(&p).ok())
        .map(|o| inbox::hmac_key().map(|k| o.sig_ok(&k)).unwrap_or(false) && cfg.is_owner(&o.from_uid))
        .unwrap_or(false)
}

/// `because` la id 1 tin (da ky) cua anh trong inbox -> lenh hop le
pub(crate) fn valid_owner_order(because: &str) -> bool {
    if because.trim().is_empty() || because.contains(['/', '\\', '.']) {
        return false;
    }
    let Ok(cfg) = Config::load() else { return false };
    [paths::inbox_processed(), paths::inbox_fallback()]
        .iter()
        .map(|d| d.join(format!("{}.json", because.trim())))
        .find(|p| p.exists())
        .and_then(|p| inbox::read_in(&p).ok())
        .map(|o| inbox::hmac_key().map(|k| o.sig_ok(&k)).unwrap_or(false) && cfg.is_owner(&o.from_uid))
        .unwrap_or(false)
}

async fn send_to_contact(s: &crate::zalo::session::Session, m: &inbox::OutMsg) -> anyhow::Result<String> {
    use std::sync::{Mutex, OnceLock};
    static SENT: OnceLock<Mutex<Vec<std::time::Instant>>> = OnceLock::new();
    let cfg = Config::load()?;
    if !valid_owner_order(&m.because) {
        anyhow::bail!("không có lệnh hợp lệ của anh cho lần gửi này");
    }
    {
        let mut v = SENT.get_or_init(|| Mutex::new(vec![])).lock().unwrap();
        v.retain(|t| t.elapsed() < Duration::from_secs(3600));
        if v.len() >= 30 {
            anyhow::bail!("đã gửi 30 tin cho người khác trong 1 giờ qua, tạm dừng để tránh Zalo khoá nick");
        }
        v.push(std::time::Instant::now());
    }
    // gui vao group: chi cac group anh da cho bot doc
    if let Some(gq) = m.to_contact.trim().strip_prefix("group:") {
        let gq = gq.trim();
        let ql = gq.to_lowercase();
        let all = &cfg.groups_allowed;
        let hits: Vec<_> = all.iter().filter(|g| g.id == gq).collect();
        let hits: Vec<_> = if hits.is_empty() { all.iter().filter(|g| g.name.to_lowercase() == ql).collect() } else { hits };
        let hits: Vec<_> = if hits.is_empty() { all.iter().filter(|g| g.name.to_lowercase().contains(&ql)).collect() } else { hits };
        let g = match hits.len() {
            0 => anyhow::bail!("không có group này trong các group anh cho bot đọc"),
            1 => hits[0].clone(),
            n => anyhow::bail!("có {n} group khớp ({}), cần ghi rõ hơn hoặc dùng id", hits.iter().map(|g| g.name.as_str()).collect::<Vec<_>>().join(", ")),
        };
        send_body(s, &cfg, &g.id, true, false, m).await?;
        return Ok(format!("group {}{}", g.name, if m.kind == "voice" { " (tin thoại)" } else { "" }));
    }
    let friends = s.friends().await?;
    let q = m.to_contact.trim().to_lowercase();
    let hits: Vec<_> = friends.iter().filter(|f| f.0 == m.to_contact.trim()).collect();
    let hits: Vec<_> = if hits.is_empty() { friends.iter().filter(|f| f.1.to_lowercase() == q || f.2.to_lowercase() == q).collect() } else { hits };
    let hits: Vec<_> = if hits.is_empty() { friends.iter().filter(|f| f.1.to_lowercase().contains(&q) || f.2.to_lowercase().contains(&q)).collect() } else { hits };
    let (uid, name) = match hits.len() {
        0 => anyhow::bail!("không có ai tên/uid này trong danh bạ nick bot"),
        1 => (hits[0].0.clone(), hits[0].1.clone()),
        n => anyhow::bail!("có {n} người khớp ({}), cần ghi rõ hơn hoặc dùng uid", hits.iter().map(|f| f.1.as_str()).collect::<Vec<_>>().join(", ")),
    };
    if cfg.is_owner(&uid) {
        anyhow::bail!("đây là nick của anh, dùng reply thay vì send-to");
    }
    // nguoi nhan luon la ban be trong danh ba nick bot (chi tim trong danh ba) -> khong chen cau gioi thieu
    send_body(s, &cfg, &uid, false, false, m).await?;
    Ok(if m.kind == "voice" { format!("{name} (tin thoại)") } else { name })
}

/// Gui noi dung lenh send-to toi 1 nguoi / 1 group: chu, hoac tin thoai (loi thi gui chu thay)
/// Gui nguyen van loi anh: cau gioi thieu CHI cho nguoi la (`stranger`);
/// group va nguoi quen (ban be cua nick bot) thi khong chen.
async fn send_body(s: &crate::zalo::session::Session, cfg: &Config, thread: &str, is_group: bool, stranger: bool, m: &inbox::OutMsg) -> anyhow::Result<()> {
    let bot = crate::persona::load(cfg).name;
    let owner = cfg.owner_name.clone().unwrap_or_else(|| "chủ của em".into());
    let body = m.render();
    let low = body.to_lowercase();
    let has_intro = !stranger || is_group || low.contains("trợ lý") || low.contains("tro ly");
    let text_body = if has_intro { body.clone() } else { format!("[{bot} — trợ lý của {owner}]\n{body}") };
    if m.kind == "voice" {
        let spoken = if has_intro { body.clone() } else { format!("Em là {bot}, trợ lý của {owner}. {body}") };
        let cfg2 = cfg.clone();
        let r = match tokio::task::spawn_blocking(move || crate::tts::synth_full(&cfg2, &spoken, None, None)).await {
            Ok(Ok(f)) => {
                let r = s.send_voice(thread, is_group, &f).await;
                let _ = std::fs::remove_file(&f);
                r
            }
            Ok(Err(e)) => Err(e),
            Err(e) => Err(anyhow::anyhow!("{e}")),
        };
        match r {
            Ok(()) => return Ok(()),
            Err(e) => {
                log(&format!("send-to tin thoại lỗi, gửi chữ thay: {e}"));
                notify_owner(&format!("Tin thoại chưa đọc được ({e}) — em gửi bằng chữ."));
            }
        }
    }
    for part in inbox::chunk(&text_body, 1900) {
        if is_group {
            s.send_group(thread, &part, None).await?;
        } else {
            s.send_text(thread, &part).await?;
        }
        tokio::time::sleep(Duration::from_millis(700)).await;
    }
    Ok(())
}

async fn run_scheduler(sh: &Arc<Shared>) {
    let Ok(cfg) = Config::load() else { return };
    // nhac dai trong group (khong phu thuoc NAS)
    for a in crate::nag::tick(chrono::Local::now().timestamp_millis()) {
        match a {
            crate::nag::Act::Send(gid, who, text) => {
                let id = format!("g{}", chrono::Local::now().timestamp_millis());
                let _ = std::fs::create_dir_all(thread_file(&id).parent().unwrap());
                let _ = std::fs::write(thread_file(&id), &gid);
                let mut o = inbox::OutMsg::new(&id, "text", &text, vec![]);
                o.mentions = who;
                if let Err(e) = o.write() {
                    log(&format!("nhắc dai: xếp gửi lỗi: {e}"));
                }
            }
            crate::nag::Act::Voice(gid, nid, text) => {
                // tin thoai dung file doc san (nag-voice/<id>); chua co thi de outbox doc tu chu. Loi -> outbox gui chu thay.
                let id = format!("g{}v", chrono::Local::now().timestamp_millis());
                let _ = std::fs::create_dir_all(thread_file(&id).parent().unwrap());
                let _ = std::fs::write(thread_file(&id), &gid);
                let opts = match crate::nag::voice_file(&nid) {
                    Some(p) => vec![format!("wav={}", p.display())],
                    None => {
                        let n = crate::nag::load().into_iter().find(|n| n.id == nid);
                        if let Some(n) = n {
                            // doc san cho lan sau (nen), lan nay outbox tu doc
                            tokio::task::spawn_blocking(move || {
                                if let Err(e) = crate::nag::prepare_voice(&n) {
                                    log(&format!("nhắc dai {}: chưa đọc sẵn được giọng: {e}", n.id));
                                }
                            });
                        }
                        vec![]
                    }
                };
                // ten file outbox theo ms: cho 20 ms de tin thoai xep SAU tin chu
                tokio::time::sleep(Duration::from_millis(20)).await;
                if let Err(e) = inbox::OutMsg::new(&id, "voice", &text, opts).write() {
                    log(&format!("nhắc dai: xếp tin thoại lỗi: {e}"));
                }
            }
            crate::nag::Act::Tell(t) => notify_owner(&t),
        }
    }
    if !brain::available(&cfg) {
        return;
    }
    for a in scheduler::tick(&cfg, chrono::Local::now()) {
        match a {
            scheduler::Action::Send(t) => notify_owner(&t),
            scheduler::Action::Alarm(t) => {
                let _ = inbox::OutMsg::new("alarm", "text", &t, vec![]).write();
            }
            scheduler::Action::CreateReminder(s) => {
                let Some(owner) = cfg.owner_uid.clone() else { continue };
                if sh.dry_run {
                    paths::log_line("dryrun-sent.log", &format!("[Zalo Reminder] {} @ {}", s.title, s.due));
                    scheduler::mark_reminder_created(&cfg, &s.id);
                    continue;
                }
                let sess = sh.session.read().await.clone();
                if let Some(z) = sess {
                    match z.create_reminder(&owner, &s.title, s.due_at().timestamp_millis(), 0 /* moi lan lap DCB tu tao nhac moi -> khong de Zalo tu lap (tranh trung) */).await {
                        Ok(_) => log(&format!("đã tạo Zalo Reminder: {}", s.title)),
                        Err(e) => log(&format!("tạo Zalo Reminder lỗi (vẫn nhắn khi tới giờ): {e}")),
                    }
                    scheduler::mark_reminder_created(&cfg, &s.id);
                }
            }
        }
    }
}

#[cfg(test)]
mod swear_tests {
    use super::{is_apology, stranger_step, Step};
    use std::time::{Duration, Instant};

    #[test]
    fn stranger_rules() {
        let mut m = std::collections::HashMap::new();
        let mut t = Instant::now();
        // tag 1, 2: tu choi kheo; tag 3: chui
        assert_eq!(stranger_step(&mut m, "g|u", true, false, false, 3, t), Step::Polite(1));
        t += Duration::from_secs(6);
        assert_eq!(stranger_step(&mut m, "g|u", true, false, false, 3, t), Step::Polite(2));
        t += Duration::from_secs(6);
        assert_eq!(stranger_step(&mut m, "g|u", true, false, false, 3, t), Step::Rude(1));
        // dap lai trong 5 giay: chi tha gian
        assert_eq!(stranger_step(&mut m, "g|u", false, true, false, 3, t + Duration::from_secs(2)), Step::ReactOnly);
        // tra loi tin bot (khong tag) khi dang chui: chui tiep, khong gioi han luot
        for k in 2..10 {
            t += Duration::from_secs(6);
            assert_eq!(stranger_step(&mut m, "g|u", false, false, false, 3, t), Step::Rude(k));
        }
        // nguoi khac dem rieng
        assert_eq!(stranger_step(&mut m, "g|v", true, false, false, 3, t), Step::Polite(1));
        // chui ngay lan dau -> chui lai luon
        assert_eq!(stranger_step(&mut m, "g|w", true, true, false, 3, t), Step::Rude(1));
        // tra loi tin bot ma chua gay su: im
        assert_eq!(stranger_step(&mut m, "g|x", false, false, false, 3, t), Step::Silent);
        // xin loi -> thoi, dem lai
        assert_eq!(stranger_step(&mut m, "g|u", true, false, true, 3, t + Duration::from_secs(7)), Step::Forgive);
        assert_eq!(stranger_step(&mut m, "g|u", true, false, false, 3, t + Duration::from_secs(20)), Step::Polite(1));
        // 30 phut yen -> dem lai
        assert_eq!(stranger_step(&mut m, "g|w", true, false, false, 3, t + Duration::from_secs(1900)), Step::Polite(1));
        assert!(is_apology("@Trợ Lý em xin lỗi nhé"));
        assert!(!is_apology("xin cái link"));
    }

    #[test]
    fn tags_positions_utf16() {
        let who = vec![("1".to_string(), "Minh Tran".to_string()), ("2".to_string(), "Nguyễn Văn An".to_string())];
        let (body, tags) = super::build_tags(&who, "ê dậy đi");
        assert_eq!(body, "@Minh Tran @Nguyễn Văn An ê dậy đi");
        let u: Vec<u16> = body.encode_utf16().collect();
        for (uid, pos, len) in &tags {
            let s = String::from_utf16(&u[*pos..pos + len]).unwrap();
            let name = &who.iter().find(|w| &w.0 == uid).unwrap().1;
            assert_eq!(s, format!("@{name}"));
        }
    }
}

#[cfg(test)]
mod redact_tests {
    #[test]
    fn hides_query() {
        let r = super::redact_urls("error sending request for url (https://a.zalo.me/api/x?zcid=SECRET&k=1) tail");
        assert_eq!(r, "error sending request for url (https://a.zalo.me/api/x?…) tail");
        assert!(!r.contains("SECRET"));
    }
}
