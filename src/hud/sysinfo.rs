//! Tách từ hud.rs (t113 P4: chia file lớn, không đổi hành vi).
#![allow(unused_imports)]
use super::*;

pub(super) fn pics_seq() -> usize {
    static SEQ: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// Chi xem anh tu may chu anh cua Zalo, qua https
pub(super) fn photo_ok(u: &str) -> bool {
    reqwest::Url::parse(u).ok().is_some_and(|x| x.scheme() == "https" && x.host_str().is_some_and(|h| h.ends_with(".zdn.vn")))
}

/// "[Ảnh] <link>\nChú thích: ..." -> ("[Ảnh] chu thich", Some(link))
pub(super) fn split_photo(t: &str) -> (String, Option<String>) {
    let t = t.trim();
    let Some(rest) = t.strip_prefix("[Ảnh]") else { return (t.to_string(), None) };
    let rest = rest.trim_start();
    let url = rest.split_whitespace().next().unwrap_or("").to_string();
    let cap = rest.split_once("Chú thích:").map(|x| x.1.trim().to_string()).filter(|s| !s.is_empty());
    let label = match cap {
        Some(c) => format!("[Ảnh] {c}"),
        None => "[Ảnh]".to_string(),
    };
    (label, photo_ok(&url).then_some(url))
}

/// Tai anh vao RAM (khong ghi dia, khong cache file), thu nho, gui ve vong ve
pub(super) fn fetch_photo(url: String, tx: std::sync::mpsc::Sender<(String, Option<egui::ColorImage>)>) {
    std::thread::spawn(move || {
        const MAX: usize = 12 * 1024 * 1024;
        let img = (|| -> Option<egui::ColorImage> {
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().ok()?;
            let bytes = rt.block_on(async {
                let c = reqwest::Client::builder()
                    .timeout(Duration::from_secs(20))
                    .redirect(reqwest::redirect::Policy::custom(|a| if a.previous().len() < 5 && photo_ok(a.url().as_str()) { a.follow() } else { a.stop() }))
                    .build()
                    .ok()?;
                let mut r = c.get(&url).send().await.ok()?;
                if !r.status().is_success() || r.content_length().is_some_and(|n| n as usize > MAX) {
                    return None;
                }
                let mut buf = Vec::new();
                while let Some(ch) = r.chunk().await.ok()? {
                    buf.extend_from_slice(&ch);
                    if buf.len() > MAX {
                        return None;
                    }
                }
                Some(buf)
            })?;
            let im = image::load_from_memory(&bytes).ok()?.thumbnail(900, 900).to_rgba8();
            Some(egui::ColorImage::from_rgba_unmultiplied([im.width() as usize, im.height() as usize], im.as_raw()))
        })();
        let _ = tx.send((url, img));
    });
}

pub(super) fn ft(f: windows_sys::Win32::Foundation::FILETIME) -> u64 {
    ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64
}

/// (tong, ban) thoi gian CPU tu luc may chay
pub(super) fn cpu_times() -> Option<(u64, u64)> {
    use windows_sys::Win32::{Foundation::FILETIME, System::Threading::GetSystemTimes};
    let z = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut idle, mut kernel, mut user) = (z, z, z);
    // SAFETY: 3 con tro toi bien cuc bo hop le
    if unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } == 0 {
        return None;
    }
    let total = ft(kernel) + ft(user); // kernel da gom idle
    Some((total, total - ft(idle)))
}

pub(super) fn ram_used() -> f32 {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    // SAFETY: cau truc khoi tao 0, dat dwLength dung kich thuoc
    let mut m: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    if unsafe { GlobalMemoryStatusEx(&mut m) } == 0 {
        return 0.0;
    }
    m.dwMemoryLoad as f32 / 100.0
}

/// Tong byte vao/ra cua card mang that (bo loopback, card ao, lop loc)
pub(super) fn net_bytes() -> Option<(u64, u64)> {
    use windows_sys::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2};
    let mut t: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
    // SAFETY: GetIfTable2 cap phat bang, doc NumEntries dong roi FreeMibTable
    unsafe {
        if GetIfTable2(&mut t) != 0 || t.is_null() {
            return None;
        }
        let n = (*t).NumEntries as usize;
        let rows = std::slice::from_raw_parts((*t).Table.as_ptr(), n);
        let (mut i, mut o) = (0u64, 0u64);
        for r in rows {
            let f = r.InterfaceAndOperStatusFlags._bitfield;
            if f & 1 == 1 && f & 2 == 0 && r.Type != 24 && r.OperStatus == 1 {
                i += r.InOctets;
                o += r.OutOctets;
            }
        }
        FreeMibTable(t as *const _);
        Some((i, o))
    }
}

pub(super) fn uptime_secs() -> u64 {
    // SAFETY: ham khong doi so
    unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() / 1000 }
}

pub(super) fn human_rate(b: f32) -> String {
    if b >= 1024.0 * 1024.0 {
        format!("{:.1} MB/s", b / 1024.0 / 1024.0)
    } else {
        format!("{:.0} kB/s", b / 1024.0)
    }
}

/// Khoá nhận diện cấu hình thời tiết: đổi thành phố / đơn vị thì lấy lại ngay
pub(super) fn weather_key(city: &str, lat: Option<f64>, lon: Option<f64>, units: &str) -> String {
    format!("{}|{:?}|{:?}|{}", city.trim(), lat, lon, units)
}

/// Dòng hiện khi chưa có dữ liệu thời tiết
pub(super) fn weather_placeholder(city: &str) -> String {
    if city.trim().is_empty() {
        "THỜI TIẾT · CHƯA CHỌN THÀNH PHỐ".to_string()
    } else {
        format!("{} · ĐANG LẤY THỜI TIẾT…", city.trim().to_uppercase())
    }
}

/// Thoi tiet theo config (Open-Meteo), 15 phut/lan, chay nen. Chi ghi ket qua neu cau hinh chua doi trong luc lay.
pub(super) fn fetch_weather(slot: std::sync::Arc<std::sync::Mutex<(Option<Instant>, String, String)>>, key: String, city: String, lat: f64, lon: f64, units: String) {
    std::thread::spawn(move || {
        // t113 P1: thời tiết nằm trong plugin weather (DLL)
        let line = crate::plugins::invoke("weather", &["line", &city, &lat.to_string(), &lon.to_string(), &units]).ok().filter(|l| !l.trim().is_empty());
        if let (Ok(mut s), Some(l)) = (slot.lock(), line) {
            if s.2 == key {
                s.1 = l;
            }
        }
    });
}

pub(super) fn gmail_exe() -> PathBuf {
    PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default()).join(".gemini").join("antigravity-cli").join("plugin_bin").join("gmail").join("gmail.exe")
}

/// "Nguyen Van A <a@x.com>" -> "Nguyen Van A"
pub(super) fn mail_name(s: &str) -> String {
    let s = s.trim();
    let n = s.split('<').next().unwrap_or(s).trim().trim_matches('"').trim();
    if n.is_empty() { s.trim_matches(['<', '>']).to_string() } else { n.to_string() }
}

/// Xoa file thu tam con sot (vd DCB bi tat giua chung luc dang lay thu)
pub(super) fn mail_cleanup() {
    let dir = paths::data().join("gmail");
    let _ = std::fs::remove_file(dir.join("gmail-inbox.json"));
    let _ = std::fs::remove_file(dir.join("gmail-unread.json"));
}

pub(super) static MAIL_BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// anh bam LAM MOI (chi lay thu khi anh bam — anh dan 14/12/2026)
/// Gmail tu khung web (gui cap nhat moi khung hinh); None = chua co khung
pub static WEB_MAIL: std::sync::Mutex<Option<MailInfo>> = std::sync::Mutex::new(None);
/// Facebook: (da dang nhap?, so thong bao)
pub static WEB_FB: std::sync::Mutex<(Option<bool>, Option<u32>)> = std::sync::Mutex::new((None, None));
/// Anh bam 1 thu tren o GMAIL -> gui mo dung thu do trong khung
/// Khung GMAIL tren HUD dang hien Messenger (doi tieu de / goi y)
pub static WEB_FB_VIEW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub static WEB_OPEN: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
/// id gia cua hop xac nhan "tat che do ban" (khong trung id viec t###)
pub(super) const BUSY_OFF: &str = "__busy_off__";
pub(super) const SENTRY_TOGGLE: &str = "__sentry__";
/// T126: nut doi Primary tren bang NHANH
pub(super) const PRIMARY_TOGGLE: &str = "__primary__";
/// Messenger (xem HudData::msg)
pub static WEB_MSG: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
pub(super) static MAIL_REQ: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Doc file JSON do PowerShell ghi (UTF-16 co BOM hoac UTF-8)
pub(super) fn read_json_any(p: &std::path::Path) -> Option<serde_json::Value> {
    let b = std::fs::read(p).ok()?;
    let t = if b.len() >= 2 && b[0] == 0xFF && b[1] == 0xFE {
        let u: Vec<u16> = b[2..].as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        String::from_utf16_lossy(&u)
    } else {
        String::from_utf8_lossy(b.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(&b)).to_string()
    };
    serde_json::from_str(t.trim()).ok()
}

/// Thu chua doc (chi so luong + nguoi gui + tieu de) qua DANG NHAP CUA ANTIGRAVITY.
/// gmail.exe chay rieng khong co dang nhap (Google chan client mac dinh, 403 restricted_client); chi khi
/// chay ben trong agy thi Antigravity moi cap quyen. Nen DCB goi agy che do khong hoi (-p) voi quyen PHIEN
/// (--settings, khong luu vao settings.json cua agy) chi cho dung 2 lenh readonly, ket qua ghi ra file trong
/// data\gmail (mo hinh khong doc noi dung thu); DCB lay tieu de roi XOA file ngay. --sandbox bat.
pub(super) fn fetch_mail(slot: std::sync::Arc<std::sync::Mutex<(Option<Instant>, MailInfo)>>) {
    use std::sync::atomic::Ordering;
    if MAIL_BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        let mut mi = MailInfo { checked: true, plugin: gmail_exe().exists(), ..Default::default() };
        let agy = crate::agents::agy_path();
        if mi.plugin && agy.is_some() {
            let dir = paths::data().join("gmail");
            let _ = std::fs::create_dir_all(&dir);
            let (fi, fu) = (dir.join("gmail-inbox.json"), dir.join("gmail-unread.json"));
            let _ = std::fs::remove_file(&fi);
            let _ = std::fs::remove_file(&fu);
            let exe = gmail_exe().to_string_lossy().to_string();
            let c1 = format!("{exe} readonly get-label INBOX --json > gmail-inbox.json");
            let c2 = format!("{exe} readonly read \"is:unread in:inbox\" --max 5 --json > gmail-unread.json");
            let settings = serde_json::json!({ "permissions": { "allow": [format!("command({c1})"), format!("command({c2})")] } });
            let sf = dir.join("agy-session-settings.json");
            let _ = std::fs::write(&sf, settings.to_string());
            let prompt = format!("Run these two shell commands, each exactly verbatim, and nothing else. Command 1: {c1}   Command 2: {c2}   Do not open or read the output files. Reply with only the word DONE.");
            use std::os::windows::process::CommandExt;
            let out = std::process::Command::new(agy.unwrap())
                .current_dir(&dir)
                .args(["-p", &prompt, "--settings"])
                .arg(&sf)
                .args(["--sandbox", "--effort", "low", "--print-timeout", "150s", "--output-format", "stream-json"])
                .creation_flags(0x0800_0000)
                .stdin(std::process::Stdio::null())
                .output();
            let log = out.map(|o| String::from_utf8_lossy(&o.stdout).to_string() + &String::from_utf8_lossy(&o.stderr)).unwrap_or_default();
            let inbox = read_json_any(&fi);
            let list = read_json_any(&fu);
            // khong giu noi dung thu tren dia
            let _ = std::fs::remove_file(&fi);
            let _ = std::fs::remove_file(&fu);
            if let Some(v) = inbox {
                mi.authed = Some(true);
                mi.unread = v["messagesUnread"].as_u64().map(|n| n.to_string()).unwrap_or_default();
                for m in list.as_ref().and_then(|l| l.as_array()).into_iter().flatten() {
                    let h = |name: &str| {
                        m["payload"]["headers"].as_array().into_iter().flatten().find(|x| x["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(name))).and_then(|x| x["value"].as_str()).unwrap_or("").to_string()
                    };
                    let when = m["internalDate"].as_str().and_then(|x| x.parse::<i64>().ok()).and_then(chrono::DateTime::from_timestamp_millis).map(|t| t.with_timezone(&chrono::Local).format("%d/%m %H:%M").to_string()).unwrap_or_default();
                    mi.items.push((mail_name(&h("From")), h("Subject"), when));
                }
                mi.at = chrono::Local::now().format("%H:%M").to_string();
            } else {
                let l = log.to_lowercase();
                if l.contains("needs authentication") || l.contains("no credentials found") || l.contains("sign in") {
                    mi.authed = Some(false);
                } else if l.contains("quota") {
                    mi.err = "hết lượt dùng Antigravity, thử lại sau".into();
                } else {
                    mi.err = "chưa lấy được thư qua Antigravity".into();
                }
            }
        }
        // nhat ky: chi trang thai + so luong, khong ghi nguoi gui / tieu de
        let st = match (mi.authed, mi.err.is_empty()) {
            (Some(true), _) => format!("Gmail qua Antigravity: {} thư chưa đọc, lấy {} tiêu đề", if mi.unread.is_empty() { "?" } else { &mi.unread }, mi.items.len()),
            (Some(false), _) => "Gmail qua Antigravity: Antigravity chưa đăng nhập Gmail".to_string(),
            (_, false) => format!("Gmail qua Antigravity: {}", mi.err),
            _ => "Gmail: chưa có plugin Gmail hoặc agy".to_string(),
        };
        crate::paths::log_line("agentbot.log", &st);
        if let Ok(mut s) = slot.lock() {
            s.1 = mi;
        }
        MAIL_BUSY.store(false, Ordering::SeqCst);
    });
}

/// Tieng tick nhe (WAV 16-bit trong RAM): 28ms, 2.6kHz tat dan, am luong nho
pub(super) fn tick_wav() -> &'static [u8] {
    static W: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    W.get_or_init(|| {
        let rate = 44100u32;
        let n = (rate as f32 * 0.028) as usize;
        let mut pcm = Vec::with_capacity(n * 2);
        for i in 0..n {
            let t = i as f32 / rate as f32;
            let env = (-t / 0.0055).exp() * (t / 0.0006).min(1.0);
            let v = ((t * 2600.0 * std::f32::consts::TAU).sin() * 0.8 + (t * 5200.0 * std::f32::consts::TAU).sin() * 0.2) * env * 0.16;
            pcm.extend_from_slice(&((v * 32767.0) as i16).to_le_bytes());
        }
        let mut w = Vec::with_capacity(44 + pcm.len());
        w.extend_from_slice(b"RIFF");
        w.extend_from_slice(&(36 + pcm.len() as u32).to_le_bytes());
        w.extend_from_slice(b"WAVEfmt ");
        w.extend_from_slice(&16u32.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes());
        w.extend_from_slice(&rate.to_le_bytes());
        w.extend_from_slice(&(rate * 2).to_le_bytes());
        w.extend_from_slice(&2u16.to_le_bytes());
        w.extend_from_slice(&16u16.to_le_bytes());
        w.extend_from_slice(b"data");
        w.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
        w.extend_from_slice(&pcm);
        w
    })
}

pub(super) fn play_tick() {
    if fullscreen_app_active() {
        return; // game / app toan man hinh dang o truoc: im lang
    }
    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
    // SAFETY: bo dem WAV tinh, song suot chuong trinh (SND_ASYNC doc sau khi ham tra ve)
    unsafe {
        PlaySoundW(tick_wav().as_ptr() as *const u16, std::ptr::null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT);
    }
}

/// Ty le da dung cua o dia (None = khong truy cap duoc)
pub(super) fn disk_used(root: &str) -> Option<f32> {
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let w: Vec<u16> = root.encode_utf16().chain([0]).collect();
    let (mut free, mut total, mut tfree) = (0u64, 0u64, 0u64);
    // SAFETY: chuoi UTF-16 ket thuc 0, con tro toi bien cuc bo
    if unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut free, &mut total, &mut tfree) } == 0 || total == 0 {
        return None;
    }
    Some(1.0 - tfree as f32 / total as f32)
}

/// Tieu de ngan: cau dau, toi da ~70 ky tu
pub(super) fn short_title(s: &str) -> String {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let cut = s.find(". ").or_else(|| s.find("; ")).unwrap_or(s.len());
    s[..cut].trim_end_matches(['.', ';', ':', ' ']).to_string()
}

/// Viec dang mo, doc thang so viec cua Primary: brain/memory/tasks.jsonl (dong moi nhat cua moi id thang).
/// Khong co file do thi doc brain/TASKS.md (dong "- [ ] ...").
pub(super) fn open_tasks(cfg: &Config) -> Vec<TaskItem> {
    let dir = brain::dir(cfg);
    if let Ok(t) = std::fs::read_to_string(dir.join("memory").join("tasks.jsonl")) {
        let mut last: std::collections::BTreeMap<String, serde_json::Value> = Default::default();
        for l in t.lines() {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(l.trim()) {
                if let Some(id) = v["id"].as_str() {
                    last.insert(id.to_string(), v);
                }
            }
        }
        // viec xong trong 3 gio gan day van hien (gach ngang) de anh thay cai vua xong (anh dan 14/12/2026)
        let recent = |v: &serde_json::Value| {
            v["updated"].as_str().and_then(|u| chrono::NaiveDateTime::parse_from_str(u, "%Y-%m-%d %H:%M").ok()).is_some_and(|u| Local::now().naive_local() - u < chrono::Duration::hours(3))
        };
        let mut out: Vec<TaskItem> = last
            .iter()
            .filter(|(_, v)| match v["status"].as_str() {
                Some("huy") => false,
                Some("xong") => recent(v),
                _ => true,
            })
            .map(|(id, v)| TaskItem {
                id: id.clone(),
                text: v["text"].as_str().unwrap_or("").trim().to_string(),
                status: v["status"].as_str().unwrap_or("").to_string(),
                updated: v["updated"].as_str().unwrap_or("").to_string(),
                last: v["log"].as_array().and_then(|a| a.last()).and_then(|x| x.as_str()).unwrap_or("").to_string(),
                waiting: v["status"].as_str() == Some("cho_anh"),
                done: v["status"].as_str() == Some("xong"),
            })
            .collect();
        out.reverse(); // viec moi nhat truoc
        // thu tu viec xong / dang mo do refresh() sap (viec anh vua bam Done nam yen 10 giay)
        return out;
    }
    let Ok(t) = std::fs::read_to_string(dir.join("TASKS.md")) else { return vec![] };
    t.lines().filter_map(|l| l.trim().strip_prefix("- [ ]").map(|x| x.trim().to_string())).filter(|x| !x.is_empty()).map(|x| TaskItem { text: x, ..Default::default() }).collect()
}

pub(super) fn json_files(dir: PathBuf) -> Vec<PathBuf> {
    std::fs::read_dir(dir).map(|it| it.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect()).unwrap_or_default()
}

/// Lenh gan day cua anh (chi tin cua anh, dung chu ky), moi nhat truoc, kem trang thai
pub(super) fn owner_cmds(cfg: &Config) -> Vec<Cmd> {
    let Ok(key) = crate::inbox::hmac_key() else { return vec![] };
    // tin da tra loi: reply_to trong outbox (da gui + dang cho gui)
    let mut sent = json_files(paths::outbox_sent());
    sent.sort();
    let mut replied = std::collections::HashSet::new();
    for p in sent.iter().rev().take(150).chain(json_files(paths::outbox()).iter()) {
        if let Ok(v) = std::fs::read(p).map_err(|_| ()).and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).map_err(|_| ())) {
            // reply --to <id> ghi reply_to; send-to (gui nguoi khac / group theo lenh anh) ghi because = id tin anh
            // -> ca hai deu tinh la da xu ly (Primary bao 15/12: tin 13:23 van "DANG XU LY")
            for k in ["reply_to", "because"] {
                if let Some(r) = v[k].as_str().filter(|r| !r.is_empty()) {
                    replied.insert(r.to_string());
                }
            }
        }
    }
    let mut msgs: Vec<(PathBuf, bool)> = json_files(paths::inbox()).into_iter().map(|p| (p, true)).chain(json_files(paths::inbox_processed()).into_iter().map(|p| (p, false))).collect();
    msgs.sort_by(|a, b| a.0.file_name().cmp(&b.0.file_name()));
    let mut out = vec![];
    for (p, pending) in msgs.iter().rev().take(60) {
        let Ok(m) = crate::inbox::read_in(p) else { continue };
        if !cfg.is_owner(&m.from_uid) || !m.sig_ok(&key) {
            continue;
        }
        let time = chrono::DateTime::from_timestamp_millis(m.ts).map(|d| d.with_timezone(&Local).format("%H:%M").to_string()).unwrap_or_default();
        let chan = match (&m.group_name, m.channel.as_deref()) {
            (Some(g), _) if !g.trim().is_empty() => g.trim().to_uppercase(),
            (_, _) if m.group_id.is_some() => "GROUP".into(),
            (_, Some("telegram")) => "TELEGRAM".into(),
            (_, Some("hud")) => "HUD".into(),
            _ => "ZALO".into(),
        };
        let (text, img) = split_photo(&m.text);
        let text: String = text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(600).collect();
        let status = if *pending { 0 } else if replied.contains(&m.id) { 2 } else { 1 };
        out.push(Cmd { ts: m.ts, time, chan, text, status, img });
        if out.len() >= 10 {
            break;
        }
    }
    out
}

/// Hoi thoai anh go tren HUD: tin anh (kenh "hud", dung chu ky) + tra loi cua bot (outbox HUD-*), cu truoc
pub(super) fn hud_chat(cfg: &Config) -> Vec<ChatLine> {
    let Ok(key) = crate::inbox::hmac_key() else { return vec![] };
    let mut files: Vec<PathBuf> = json_files(paths::inbox()).into_iter().chain(json_files(paths::inbox_processed())).chain(json_files(paths::inbox_fallback())).collect();
    files.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
    let mut mine = vec![];
    for p in files.iter().rev().take(300) {
        let Ok(m) = crate::inbox::read_in(p) else { continue };
        if m.channel.as_deref() == Some("hud") && cfg.is_owner(&m.from_uid) && m.sig_ok(&key) {
            mine.push(m);
            if mine.len() >= 20 {
                break;
            }
        }
    }
    mine.reverse();
    let ids: std::collections::HashSet<&str> = mine.iter().map(|m| m.id.as_str()).collect();
    let mut outs: Vec<PathBuf> = json_files(paths::outbox_sent()).into_iter().filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("HUD-"))).collect();
    outs.extend(json_files(paths::outbox()));
    let mut replies: std::collections::HashMap<String, Vec<(String, ChatLine)>> = Default::default();
    // tra loi lenh giong: ban HUD (sent/HUD-x) va ban cho gui Zalo (outbox/x) cung ten -> chi hien 1 lan
    let mut seen_names: std::collections::HashSet<String> = Default::default();
    for p in outs {
        if !seen_names.insert(p.file_name().map(|n| n.to_string_lossy().trim_start_matches("HUD-").to_string()).unwrap_or_default()) {
            continue;
        }
        let Ok(o) = std::fs::read(&p).map_err(|_| ()).and_then(|b| serde_json::from_slice::<crate::inbox::OutMsg>(&b).map_err(|_| ())) else { continue };
        if !ids.contains(o.reply_to.as_str()) || !o.to_contact.is_empty() || matches!(o.kind.as_str(), "react" | "typing" | "react_other") {
            continue;
        }
        let name = p.file_name().map(|n| n.to_string_lossy().trim_start_matches("HUD-").to_string()).unwrap_or_default();
        let time = std::fs::metadata(&p).and_then(|m| m.modified()).map(|t| chrono::DateTime::<Local>::from(t).format("%H:%M").to_string()).unwrap_or_default();
        replies.entry(o.reply_to.clone()).or_default().push((name, ChatLine { me: false, time, text: o.render() }));
    }
    let mut out = vec![];
    for m in mine {
        let time = chrono::DateTime::from_timestamp_millis(m.ts).map(|d| d.with_timezone(&Local).format("%H:%M").to_string()).unwrap_or_default();
        out.push(ChatLine { me: true, time, text: m.text.clone() });
        if let Some(mut r) = replies.remove(&m.id) {
            r.sort_by(|a, b| a.0.cmp(&b.0));
            out.extend(r.into_iter().map(|x| x.1));
        }
    }
    out
}

/// Viec he thong dang chay (HUD chuyen vang): sao luu, nhan Primary/dev dat, dong bo NAS
pub(super) fn system_busy() -> Option<String> {
    let fresh = |m: std::fs::Metadata, secs: u64| m.modified().ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d.as_secs() < secs);
    if let Ok(rd) = std::fs::read_dir(paths::state()) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.starts_with("backup-") && n.ends_with(".lock") && e.metadata().is_ok_and(|m| fresh(m, 6 * 3600)) {
                return Some("ĐANG SAO LƯU".into());
            }
        }
    }
    // nhan do Primary / phien dev ghi khi lam viec he thong dai (cap nhat, khoi phuc...): het han sau 30 phut;
    // "ĐANG NÂNG CẤP" (phien dev dang lam, anh chon 14/12/2026): het han sau 2 gio, dev xoa khi cai xong
    let f = paths::state().join("system-busy.txt");
    if let Ok(m) = std::fs::metadata(&f) {
        let s: String = std::fs::read_to_string(&f).unwrap_or_default().trim().chars().take(40).collect::<String>().to_uppercase();
        if fresh(m, if s.contains("NÂNG CẤP") { 7200 } else { 1800 }) {
            return Some(if s.is_empty() { "ĐANG BẢO TRÌ".into() } else { s });
        }
    }
    if crate::winhide::processes().iter().any(|p| p == "robocopy.exe") {
        return Some("ĐANG ĐỒNG BỘ NAS".into());
    }
    None
}
