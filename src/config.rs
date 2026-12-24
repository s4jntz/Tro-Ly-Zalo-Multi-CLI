//! Cau hinh AgentBot. Khong chua bi mat: cookie/khoa nam trong data\secrets (DPAPI).
//! Phan loi o data\config.toml; cau hinh tung tinh nang o data\modules\<module>.toml (xem MODULES):
//! chep 1 file module sang bot khac la mang theo cau hinh tinh nang do. File module ghi de khoa trung trong config.toml.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Khoa cau hinh theo module (file data\modules\<ten>.toml). Khoa khong co o day nam trong config.toml.
pub const MODULES: &[(&str, &str, &[&str])] = &[
    ("nguoi-la", "Người lạ / bot khác trong group: câu đáp, chửi, tag người, thả tim, bỏ qua", &[
        "rude_after_tags", "rude_replies", "swear_mode", "swear_reply", "swear_replies", "group_swear_guard",
        "deflect_tag_name", "heart_only_uids", "heart_only_watch", "ignore_uids",
        "peer_bot_groups", "peer_bot_uids", "peer_bot_max_per_hour",
    ]),
    ("khach", "Khách tra cứu, trợ lý trong group, người quen", &["guests", "guest_in_groups", "group_assist", "acquaintances"]),
    ("nguoi-nha", "Người nhà nói chuyện với Primary qua tin riêng (không phải lệnh)", &["family", "family_max_per_hour"]),
    ("facebook", "Facebook / Messenger: câu trả lời lúc bận, đồng bộ tin", &["busy_template", "messenger_sync"]),
    ("giong-noi", "Giọng nói", &[
        "voice_engine", "voice_name", "voice_mic_mode", "voice_hotkey", "voice_stop_hotkey", "voice_in", "voice_out",
        "voice_live_model", "voice_tts_model", "voice_live_search", "voice_speed", "voice_volume", "voice_language",
    ]),
    ("canh-phong", "Webcam canh phòng", &["sentry_voice", "sentry_voice_text"]),
    ("hud", "Giao diện HUD", &["hud_on_login", "hud_rgb", "hud_tagline", "ui_theme"]),
    ("thoi-tiet", "Thời tiết", &["weather_city", "weather_lat", "weather_lon", "weather_units"]),
    ("bao-thuc", "Báo thức / nhắc hẹn", &["alarm_fast_secs", "alarm_fast_minutes", "alarm_slow_secs", "alarm_max_minutes", "zalo_reminder"]),
    ("telegram", "Telegram dự phòng", &["telegram_owner_id", "telegram_owner_name"]),
    ("cap-nhat", "Kiểm bản mới trên GitHub", &["update_check", "update_repo", "update_notify_zalo"]),
    ("dev", "Phát triển (thư mục mã nguồn)", &["dev_src_dir"]),
    ("hoa-don-macbook", "Gửi hoá đơn bán Macbook cho khách qua Zalo (key web app nằm trong két, không ở đây)", &[
        "invoice_enabled", "invoice_url", "invoice_poll_minutes", "invoice_max_per_hour",
    ]),
];

pub fn modules_dir(data: &Path) -> PathBuf {
    data.join("modules")
}

/// Doc config.toml + moi file data\modules\*.toml thanh 1 bang (file module ghi de)
fn read_merged(data: &Path) -> Result<Option<toml::Table>> {
    let p = data.join("config.toml");
    let mut t: toml::Table = match std::fs::read_to_string(&p) {
        Ok(s) => s.parse().with_context(|| format!("config.toml sai dinh dang: {}", p.display()))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => toml::Table::new(),
        Err(e) => return Err(e).with_context(|| format!("doc {}", p.display())),
    };
    let mut found = p.exists();
    if let Ok(rd) = std::fs::read_dir(modules_dir(data)) {
        let mut files: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|f| f.extension().is_some_and(|x| x == "toml")).collect();
        files.sort();
        for f in files {
            let s = std::fs::read_to_string(&f).with_context(|| format!("doc {}", f.display()))?;
            let m: toml::Table = s.parse().with_context(|| format!("file module sai dinh dang: {}", f.display()))?;
            t.extend(m);
            found = true;
        }
    }
    Ok(found.then_some(t))
}

/// Ghi cau hinh: khoa cua tung module -> data\modules\<ten>.toml, con lai -> config.toml.
/// Ghi file module truoc: lo dung giua chung thi lan doc sau van ra dung gia tri (file module ghi de).
fn write_split(data: &Path, mut all: toml::Table) -> Result<()> {
    let md = modules_dir(data);
    for (name, about, keys) in MODULES {
        let mut m = toml::Table::new();
        for k in *keys {
            if let Some(v) = all.remove(*k) {
                m.insert((*k).to_string(), v);
            }
        }
        if m.is_empty() {
            // moi khoa cua module da bo (vd bo ghep Telegram): xoa file cu, neu khong lan doc sau no lai ghi de
            let _ = std::fs::remove_file(md.join(format!("{name}.toml")));
            continue;
        }
        std::fs::create_dir_all(&md)?;
        let body = format!("# Module \"{name}\": {about}.\n# Chép file này sang bot khác (thư mục data\\modules) để mang theo cấu hình module.\n\n{}", toml::to_string_pretty(&m)?);
        crate::paths::write_atomic(&md.join(format!("{name}.toml")), body.as_bytes())?;
    }
    crate::paths::write_atomic(&data.join("config.toml"), toml::to_string_pretty(&all)?.as_bytes())?;
    Ok(())
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct GroupAllow {
    pub id: String,
    pub name: String,
}

/// Khach tra cuu (anh dan 16/12/2026): nhan rieng cho bot de tra cuu / lay tai lieu ONLINE.
/// Khong bao gio la lenh cua anh, khong cham may / NAS / tai khoan cua anh.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Guest {
    pub uid: String,
    pub name: String,
    /// false = tam tat (tin cua khach bi bo qua nhu nguoi la)
    pub enabled: bool,
    /// So cau hoi toi da moi ngay (0 = 30)
    pub daily_limit: u32,
    /// Cho gui file tai tu web (tai vao thu muc rieng cua khach)
    pub files: bool,
    /// Tin cua anh cho phep (id)
    pub added_by: String,
    /// Tro ly trong group (anh 19/12 11:20): id group dang bat; rong = khach tra cuu thuong
    #[serde(skip_serializing_if = "String::is_empty")]
    pub assist_group: String,
}

/// Nick bot bo qua hoan toan (lenh `agentbot ignore`):
/// tag / tra loi tin bot / nhan rieng / chui -> IM LANG, khong tu dap, khong reaction, khong tinh luot, khong chuyen Primary
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Ignored {
    pub uid: String,
    pub name: String,
    /// tin lenh cua anh (id)
    pub because: String,
    /// luc them (YYYY-MM-DD HH:MM)
    pub at: String,
}

/// Nguoi nha (T128): tin RIENG cua ho vao inbox Primary de Primary tro chuyen
/// binh thuong. Khong bao gio la lenh (khong ky, verified=false). Tra loi (reply --to <id tin ho>) vao chat rieng cua ho.
/// Nguoi quen (T131): tag / tra loi tin bot trong group -> tra loi lich su nhu tro ly
/// (luong khach tra cuu: tim web, chan viec rieng cua anh), khong bao gio ca khia / chui. Khong phai lenh.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Acquaintance {
    pub uid: String,
    /// ten goi (vd "anh Nam")
    pub name: String,
    /// tin lenh cua anh (id)
    pub because: String,
    /// luc them (YYYY-MM-DD HH:MM)
    pub at: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Family {
    pub uid: String,
    /// ten anh goi (vd "chị Lan"); Primary xung ho theo ten nay
    pub name: String,
    /// quan he voi anh (vd "vợ anh")
    #[serde(skip_serializing_if = "String::is_empty")]
    pub relation: String,
    /// tin lenh cua anh (id)
    pub because: String,
    /// luc them (YYYY-MM-DD HH:MM)
    pub at: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Config {
    /// Thu muc brain (nen dat tren NAS / o mang de cai lai may khong mat)
    pub brain_dir: PathBuf,
    /// UID Zalo cua chu bot (whitelist). Duoc ghep bang ma 6 so, khong go tay.
    pub owner_uid: Option<String>,
    pub owner_name: Option<String>,
    /// So dien thoai danh cho nick bot (de hien thi va doi chieu)
    pub bot_phone: Option<String>,
    /// Ten bot (ban sao; ban chinh o brain/PERSONA.md). Mac dinh DCB
    pub bot_name: Option<String>,
    /// "claude-desktop" | "antigravity"
    pub primary: String,
    /// Agent anh da cho phep dung: "claude-desktop", "antigravity", "codex"
    pub allowed_agents: Vec<String>,
    /// ID phien Primary trong Claude Desktop (local_...), do buoc thiet lap ghi vao
    pub primary_session: Option<String>,
    /// Tiêu đề phiên Primary trong Claude Desktop (để DCB chắc chắn gửi chữ đúng phiên). Trống = "AgentBot · Primary".
    #[serde(default)]
    pub primary_title: Option<String>,
    /// T132: giờ làm mới ngữ cảnh Primary hằng đêm (HH:MM, chạy trong 3 giờ kể từ đó khi Primary rảnh). Trống = tắt.
    pub primary_renew_at: String,
    /// Đăng nhập Windows xong thì hiện HUD (anh chọn 20/12 09:07). Watchdog khởi động lại giữa phiên vẫn ngầm.
    #[serde(default = "yes")]
    pub hud_on_login: bool,
    /// Model cho Antigravity truc thay khi Primary Claude ngu
    pub fallback_model: String,
    /// Model cho cac vai tro Antigravity
    pub researcher_model: String,
    pub quick_model: String,
    /// Du an trong app Antigravity chua cac viec giao qua agy (de anh xem trong app); "" = du an CLI an mac dinh
    pub agy_project: String,
    /// Group Zalo bot duoc phep doc (chi nghe)
    pub groups_allowed: Vec<GroupAllow>,
    pub group_retention_days: u32,
    /// Cong cua man hinh thiet lap (chi 127.0.0.1)
    pub ui_port: u16,
    /// Bao thuc: nhan lai moi N giay trong M phut dau, sau do moi K giay, toi da T phut
    pub alarm_fast_secs: u64,
    pub alarm_fast_minutes: u64,
    pub alarm_slow_secs: u64,
    pub alarm_max_minutes: u64,
    /// Nguoi la tag bot tu lan thu may (trong 30 phut) thi bot chui. 0 = khong bao gio chui
    pub rude_after_tags: u32,
    /// Cau chui (chon ngau nhien). {bot} = ten bot, {owner} = ten anh
    pub rude_replies: Vec<String>,
    /// App agent anh chon an khoi man hinh / taskbar / Alt+Tab: "claude-desktop", "antigravity"
    pub hide_apps: Vec<String>,
    /// Khach tra cuu (chi tra loi bang tim web, khong dung cong cu may)
    pub guests: Vec<Guest>,
    /// Nick bo qua hoan toan (lenh `agentbot ignore`)
    pub ignore_uids: Vec<Ignored>,
    /// Nguoi nha noi chuyen voi Primary (lenh `agentbot family`, T128)
    pub family: Vec<Family>,
    /// Toi da bao nhieu tin nguoi nha / gio vao inbox Primary (chong lap vo han). 0 = 40
    pub family_max_per_hour: u32,
    /// Nguoi quen trong group (lenh `agentbot nguoi-quen`, T131): duoc tra loi lich su, khong ca khia
    pub acquaintances: Vec<Acquaintance>,
    /// Tu chuyen cho anh tin rieng nguoi khac nhan cho nick bot (anh bat 13/12/2026, lenh /baotin on|off)
    pub forward_dms: bool,
    /// Giong noi: "" = tat, "gemini" (giong Gemini; anh bo giong Microsoft 14/12/2026)
    pub voice_engine: String,
    /// ten giong Gemini (vd Aoede, Kore); trong = mac dinh
    pub voice_name: String,
    /// Micro noi chuyen tren may: "toggle" (bam bat / bam tat) | "ptt" (giu moi thu)
    #[serde(default)]
    pub voice_mic_mode: String,
    /// Phim tat toan cuc cho micro, vd "Ctrl+Alt+V"
    #[serde(default)]
    pub voice_hotkey: String,
    /// Phim tat toan cuc DUNG bot dang noi (trong = mac dinh voice::DEFAULT_STOP_HOTKEY); chi tac dung khi bot dang noi
    #[serde(default)]
    pub voice_stop_hotkey: String,
    /// Ten thiet bi Windows: micro / loa (trong = mac dinh)
    #[serde(default)]
    pub voice_in: String,
    #[serde(default)]
    pub voice_out: String,
    /// Model Gemini Live / TTS (trong = mac dinh)
    #[serde(default)]
    pub voice_live_model: String,
    #[serde(default)]
    pub voice_tts_model: String,
    /// Cho Gemini Live tra Google Search (goi mien phi bi tu choi 1011 — chi bat khi co goi tra phi)
    #[serde(default)]
    pub voice_live_search: bool,
    /// Toc do noi: "normal" | "fast" | "very_fast" (anh muon nhanh hon, 14/12/2026)
    #[serde(default = "default_voice_speed")]
    pub voice_speed: String,
    /// Am luong giong bot phat ra loa, phan tram 0..150 (chi giong bot, khong dong am luong he thong)
    #[serde(default = "default_voice_volume")]
    pub voice_volume: u32,
    /// Reaction DCB tu tha ngay khi nhan tin anh (rieng / tag trong group): "ok", "like", "heart"...; "off" = tat
    pub ack_react: String,
    /// Bat "dang soan tin" khi giao tin anh cho Primary
    pub typing: bool,
    /// HUD luc ranh: mau tu chuyen dan theo vong RGB (anh 15/12/2026); tat = xanh co dinh
    pub hud_rgb: bool,
    /// T137: mat luc nghi sau (viec chay lau): "sharingan" (mac dinh), "goc" (mat vang cua ITACHI), "tat"
    pub hud_eye_style: String,
    /// T137: mat song tren desktop (goc phai duoi, ra giua khi lam viec). Tat = an han
    pub hud_eye_overlay: bool,
    /// Canh phong bao dong: loa may doc cau canh bao (anh 15/12/2026)
    pub sentry_voice: bool,
    /// Cau canh bao (trong = cau mac dinh trong sentry_voice::DEFAULT_TEXT)
    pub sentry_voice_text: String,
    /// Tao them "Nhac hen" native cua Zalo cho moi lich (anh thay khong chuyen nghiep -> mac dinh tat; bao thuc nhan tin van giu)
    #[serde(default)]
    pub zalo_reminder: bool,
    /// Kenh du phong Telegram: tai khoan Telegram cua anh (chi ghep bang ma 6 so trong app)
    #[serde(default)]
    pub telegram_owner_id: Option<i64>,
    #[serde(default)]
    pub telegram_owner_name: Option<String>,
    /// Giao dien app DCB: "system" | "light" | "dark"
    pub ui_theme: String,
    /// Thoi tiet tren HUD: ten thanh pho hien thi. Trong = khong lay thoi tiet
    pub weather_city: String,
    /// Toa do thanh pho (tu dien khi tim theo ten: `config set weather_city <ten>` hoac nut Tim trong app)
    pub weather_lat: Option<f64>,
    pub weather_lon: Option<f64>,
    /// "metric" (°C, km/h) | "imperial" (°F, mph)
    pub weather_units: String,
    /// Ngon ngu giong noi Gemini (Live + doc tin thoai), ma BCP-47, vd "vi-VN", "en-US"
    pub voice_language: String,
    /// Nguoi khac chui bot trong group (tag bot / tra loi tin bot): tha reaction gian + trich dan nhac an noi dang hoang
    pub group_swear_guard: bool,
    /// Khach tra cuu dang bat TAG bot trong group co anh: bot tra loi ngay trong group bang luong khach
    /// (chi tim web, chung luot/ngay, le phep). Tat = khach tag trong group bi xu ly nhu nguoi la.
    pub guest_in_groups: bool,
    /// Group bat "tro ly that" (anh 19/12 11:20): ai tag bot trong group nay duoc tra loi nhu tro ly
    /// (kien thuc, tu van, tra web, dich, tom tat tin group...), van chan moi thu dung toi may / tai khoan / doi tu cua anh.
    #[serde(default)]
    pub group_assist: Vec<String>,
    /// "Chỉ thả tim" (anh 20/12 00:41): bot khác trong group nhắm vào bot mình (tag, trả lời
    /// tin bot, nhắc tên bot) → KHÔNG trả lời chữ, chỉ thả tim; không tính lượt khách / người lạ.
    #[serde(default)]
    pub heart_only_uids: Vec<String>,
    /// Tự bắt uid lần đầu thấy: "<id group>|<tên hiển thị>" (vd "1000000000000000002|BotKhac") → thêm vào heart_only_uids
    #[serde(default)]
    pub heart_only_watch: Vec<String>,
    /// Group "cho phép bot khác" (anh 20/12 23:55, T125): ở các group này, tin của bot khác (peer_bot_uids)
    /// TAG bot mình hoặc trả lời tin bot mình → vào inbox Primary như DỮ LIỆU (không chữ ký, không phải lệnh);
    /// không thả tim, không đáp/chửi tự động, không trợ lý group, Antigravity không trả lời thay. Group khác giữ luật cũ.
    #[serde(default)]
    pub peer_bot_groups: Vec<String>,
    /// uid các bot khác (vd bot của một shop)
    #[serde(default)]
    pub peer_bot_uids: Vec<String>,
    /// Chống 2 bot đáp nhau mãi: tối đa bao nhiêu tin bot khác / giờ vào inbox; quá thì chỉ ghi log
    #[serde(default = "peer_max_default")]
    pub peer_bot_max_per_hour: u32,
    /// T142 B4: ten mien them duoc mo TRONG khung web (Gmail/Facebook/Gemini), vd trang dang nhap SSO cong ty.
    /// Mac dinh trong: chi Google / Facebook. Trang khac: mo bang trinh duyet mac dinh (khi anh dang xem khung)
    #[serde(default)]
    pub web_allow_hosts: Vec<String>,
    /// T128: tự gửi hoá đơn bán Macbook cho khách qua Zalo (mặc định tắt)
    #[serde(default)]
    pub invoice_enabled: bool,
    /// URL web app Google Apps Script (…/exec). Key nằm trong két (data\secrets\hoa-don-key.bin)
    #[serde(default)]
    pub invoice_url: String,
    /// Hỏi script mỗi bao nhiêu phút
    #[serde(default = "invoice_poll_default")]
    pub invoice_poll_minutes: u32,
    /// Tối đa bao nhiêu hoá đơn gửi / giờ
    #[serde(default = "invoice_max_default")]
    pub invoice_max_per_hour: u32,
    /// Cau dap nguoi la trong group: "ai" (Gemini viet theo dung cau ho noi) | "script" (cau soan san)
    pub swear_mode: String,
    /// Cau nhac; {bot} {owner} {owner_short} (ten goi cua anh, vd An)
    pub swear_reply: String,
    /// Chuoi cau dap khi nguoi la chui bot lien tiep: lan k -> cau thu k; het danh sach -> chi tha phan no
    #[serde(default = "default_swear_replies")]
    pub swear_replies: Vec<String>,
    /// Dong bo tin nhan Messenger trong khung Facebook cua bot: None = chua hoi anh, Some(false) = chi doc thong bao
    pub messenger_sync: Option<bool>,
    /// Cau tra loi ho tren Facebook khi anh ban (trong = cau mac dinh busy::TEMPLATE)
    pub busy_template: String,
    /// Ten nguoi trong group: cau thoai thac cua bot co nhac ten nay thi gui them 1 tin tag that nguoi do. Trong = tat
    pub deflect_tag_name: String,
    /// Kiem ban moi tren GitHub Releases luc khoi dong + moi 6 gio (khong tu tai / tu cai)
    pub update_check: bool,
    /// Repo de kiem ban moi, dang "chu/ten-repo"
    pub update_repo: String,
    /// Nhan Zalo cho chu bot 1 lan cho moi ban moi
    pub update_notify_zalo: bool,
    /// Chu them sau dong "TRO LY RIENG CUA ..." tren HUD (vd ten bot cua anh). Trong = khong them
    pub hud_tagline: String,
    /// Thu muc ma nguon cua dev (hieu ung DEV tren HUD + noi DLL dev build duoc tin). Trong = <thu muc app>\code
    pub dev_src_dir: String,
}

fn default_voice_volume() -> u32 {
    100
}
fn default_voice_speed() -> String {
    "fast".into()
}

impl Default for Config {
    fn default() -> Self {
        Self {
            brain_dir: crate::paths::root().join("brain"),
            owner_uid: None,
            owner_name: None,
            bot_phone: None,
            bot_name: None,
            primary: "claude-desktop".into(),
            allowed_agents: vec![],
            primary_session: None,
            primary_title: None,
            primary_renew_at: "03:00".into(),
            hud_on_login: true,
            fallback_model: "gemini-4-hydrogen-low".into(),
            researcher_model: "gemini-4-hydrogen-high".into(),
            quick_model: "gemini-4-hydrogen-low".into(),
            agy_project: "AgentBot".into(),
            groups_allowed: vec![],
            group_retention_days: 30,
            ui_port: 17890,
            alarm_fast_secs: 60,
            alarm_fast_minutes: 10,
            alarm_slow_secs: 180,
            alarm_max_minutes: 60,
            hide_apps: vec![],
            guests: vec![],
            ignore_uids: vec![],
            family: vec![],
            family_max_per_hour: 40,
            acquaintances: vec![],
            forward_dms: true,
            voice_engine: String::new(),
            voice_name: String::new(),
            voice_mic_mode: "toggle".into(),
            voice_hotkey: String::new(),
            voice_stop_hotkey: String::new(),
            voice_in: String::new(),
            voice_out: String::new(),
            voice_live_model: String::new(),
            voice_tts_model: String::new(),
            voice_live_search: false,
            weather_city: String::new(),
            weather_lat: None,
            weather_lon: None,
            weather_units: "metric".into(),
            voice_language: "vi-VN".into(),
            voice_speed: default_voice_speed(),
            voice_volume: default_voice_volume(),
            ack_react: "ok".into(),
            typing: true,
            hud_rgb: true,
            hud_eye_style: "sharingan".into(),
            hud_eye_overlay: false,
            sentry_voice: true,
            sentry_voice_text: String::new(),
            zalo_reminder: false,
            telegram_owner_id: None,
            telegram_owner_name: None,
            ui_theme: "system".into(),
            group_swear_guard: true,
            guest_in_groups: true,
            group_assist: vec![],
            heart_only_uids: vec![],
            heart_only_watch: vec![],
            peer_bot_groups: vec![],
            peer_bot_uids: vec![],
            peer_bot_max_per_hour: peer_max_default(),
            web_allow_hosts: vec![],
            invoice_enabled: false,
            invoice_url: String::new(),
            invoice_poll_minutes: invoice_poll_default(),
            invoice_max_per_hour: invoice_max_default(),
            swear_mode: "ai".into(),
            swear_reply: "Bạn ăn nói đàng hoàng giùm. Mình là {bot}, trợ lý của anh {owner_short}, chỉ làm việc với anh {owner_short}.".into(),
            swear_replies: default_swear_replies(),
            messenger_sync: None,
            busy_template: String::new(),
            deflect_tag_name: String::new(),
            update_check: true,
            update_repo: "s4jntz/Tro-Ly-Zalo-Multi-CLI".into(),
            update_notify_zalo: true,
            hud_tagline: String::new(),
            dev_src_dir: String::new(),
            rude_after_tags: 3,
            rude_replies: vec![
                "Mình đã nói rồi: {bot} chỉ hỗ trợ {owner} thôi nhé.".into(),
                "Tag thêm cũng không trả lời đâu ạ. Có việc gì bạn nhắn trực tiếp {owner} nhé.".into(),
                "Lần cuối nhé: {bot} không làm việc cho bạn, có gì bạn hỏi {owner}.".into(),
            ],
        }
    }
}

impl Config {
    pub fn load() -> Result<Self> {
        Self::load_from(&crate::paths::data())
    }

    pub fn load_from(data: &Path) -> Result<Self> {
        let Some(t) = read_merged(data)? else {
            return Ok(Self::default());
        };
        let mut c: Self = toml::Value::Table(t).try_into().with_context(|| format!("cấu hình sai định dạng: {}", data.join("config.toml").display()))?;
        // anh bo giong Microsoft (14/12/2026): edge/windows -> gemini, ten giong Microsoft bo di
        if matches!(c.voice_engine.as_str(), "edge" | "windows") {
            c.voice_engine = "gemini".into();
            c.voice_name.clear();
        }
        if c.voice_name.starts_with("vi-VN-") || c.voice_name.starts_with("Microsoft") {
            c.voice_name.clear();
        }
        Ok(c)
    }

    pub fn save(&self) -> Result<()> {
        self.save_to(&crate::paths::data())
    }

    pub fn save_to(&self, data: &Path) -> Result<()> {
        let toml::Value::Table(all) = toml::Value::try_from(self)? else {
            anyhow::bail!("cấu hình không ra bảng TOML");
        };
        write_split(data, all)
    }

    pub fn is_owner(&self, uid: &str) -> bool {
        self.owner_uid.as_deref().is_some_and(|o| !o.is_empty() && o == uid)
    }

    /// Tin cua bot khac trong group "cho phep bot khac" (T125)? Khong bao gio la anh.
    pub fn peer_bot(&self, group_id: &str, uid: &str) -> bool {
        !uid.is_empty() && !self.is_owner(uid) && self.peer_bot_groups.iter().any(|g| g == group_id) && self.peer_bot_uids.iter().any(|u| u == uid)
    }

    /// Nick trong danh sach bo qua (khong bao gio la anh)
    /// Nguoi nha (T128): khong phai anh, khong nam trong danh sach bo qua
    pub fn family(&self, uid: &str) -> Option<&Family> {
        if uid.is_empty() || self.is_owner(uid) || self.ignored(uid).is_some() {
            return None;
        }
        self.family.iter().find(|f| f.uid == uid)
    }

/// Nguoi quen (T131): khong phai anh, khong nam trong danh sach bo qua
    pub fn acquaintance(&self, uid: &str) -> Option<&Acquaintance> {
        if uid.is_empty() || self.is_owner(uid) || self.ignored(uid).is_some() {
            return None;
        }
        self.acquaintances.iter().find(|a| a.uid == uid)
    }

    pub fn ignored(&self, uid: &str) -> Option<&Ignored> {
        if uid.is_empty() || self.is_owner(uid) {
            return None;
        }
        self.ignore_uids.iter().find(|g| g.uid == uid)
    }

    /// Khach dang duoc bat (khong phai anh)
    pub fn guest(&self, uid: &str) -> Option<&Guest> {
        if self.is_owner(uid) {
            return None;
        }
        self.guests.iter().find(|g| g.enabled && !g.uid.is_empty() && g.uid == uid)
    }

    pub fn group_allowed(&self, gid: &str) -> Option<&GroupAllow> {
        self.groups_allowed.iter().find(|g| g.id == gid)
    }
}

fn peer_max_default() -> u32 {
    30
}

fn invoice_poll_default() -> u32 {
    2
}

fn invoice_max_default() -> u32 {
    20
}

fn yes() -> bool {
    true
}

/// Chui lai 5-6 cau, sau do chi tha phan no
pub fn default_swear_replies() -> Vec<String> {
    [
        "Bạn nói chuyện lịch sự giúp mình nhé.",
        "Mình không tiếp chuyện kiểu này đâu ạ.",
        "Bình tĩnh chút đi bạn, uống cốc nước cho hạ hoả.",
        "Mình chỉ hỗ trợ chủ của mình, bạn thông cảm.",
        "Hết giờ tiếp chuyện rồi nhé.",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

#[cfg(test)]
mod ignore_tests {
    use super::*;
    #[test]
    fn ignore_list_never_hits_owner() {
        let mut c = Config::default();
        c.owner_uid = Some("111111".into());
        c.ignore_uids = vec![Ignored { uid: "222222".into(), name: "BotKhac".into(), ..Default::default() }, Ignored { uid: "111111".into(), ..Default::default() }];
        assert!(c.ignored("222222").is_some_and(|g| g.name == "BotKhac"));
        assert!(c.ignored("111111").is_none(), "anh khong bao gio bi bo qua");
        assert!(c.ignored("333333").is_none() && c.ignored("").is_none());
        // cau hinh cu khong co ignore_uids van doc duoc
        let old: Config = toml::from_str("rude_after_tags = 3").unwrap();
        assert!(old.ignore_uids.is_empty());
    }
}

#[cfg(test)]
mod example_tests {
    #[test]
    fn config_example_parses() {
        let c: super::Config = toml::from_str(include_str!("../config.example.toml")).expect("config.example.toml sai định dạng");
        assert!(c.update_check && c.update_notify_zalo);
        assert!(crate::update::valid_repo(&c.update_repo));
        assert!(c.deflect_tag_name.is_empty() && c.busy_template.is_empty());
        assert_eq!(c.rude_after_tags, 3);
    }
}

#[cfg(test)]
mod module_tests {
    use super::*;

    fn tmp() -> PathBuf {
        let d = std::env::temp_dir().join(format!("cfgmod-{}", rand::random::<u32>()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn every_module_key_is_a_config_field() {
        // Option = None khong ghi ra TOML: dien het truoc khi kiem
        let c = Config { telegram_owner_id: Some(1), telegram_owner_name: Some("x".into()), weather_lat: Some(1.0), weather_lon: Some(1.0), messenger_sync: Some(true), ..Default::default() };
        let toml::Value::Table(all) = toml::Value::try_from(c).unwrap() else { panic!() };
        for (name, _, keys) in MODULES {
            for k in *keys {
                assert!(all.contains_key(*k), "module {name}: khoá {k} không có trong Config");
            }
        }
    }

    #[test]
    fn split_roundtrip_and_old_single_file() {
        let d = tmp();
        // file cu: moi khoa trong config.toml
        std::fs::write(d.join("config.toml"), "owner_name = \"An\"\ndeflect_tag_name = \"Bình\"\nbusy_template = \"bận\"\nhud_tagline = \"X\"\n").unwrap();
        let c = Config::load_from(&d).unwrap();
        assert_eq!((c.owner_name.as_deref(), c.deflect_tag_name.as_str(), c.busy_template.as_str(), c.hud_tagline.as_str()), (Some("An"), "Bình", "bận", "X"));
        c.save_to(&d).unwrap();
        let core = std::fs::read_to_string(d.join("config.toml")).unwrap();
        assert!(core.contains("owner_name") && !core.contains("deflect_tag_name") && !core.contains("busy_template"));
        assert!(std::fs::read_to_string(d.join("modules").join("nguoi-la.toml")).unwrap().contains("deflect_tag_name = \"Bình\""));
        assert!(std::fs::read_to_string(d.join("modules").join("facebook.toml")).unwrap().contains("busy_template"));
        let c2 = Config::load_from(&d).unwrap();
        assert_eq!(toml::to_string(&c).unwrap(), toml::to_string(&c2).unwrap());
        // bo het khoa cua 1 module (Option = None) -> file module bi xoa, lan doc sau khong con
        let mut c3 = c2.clone();
        c3.telegram_owner_id = Some(5);
        c3.save_to(&d).unwrap();
        assert!(d.join("modules").join("telegram.toml").exists());
        c3.telegram_owner_id = None;
        c3.telegram_owner_name = None;
        c3.save_to(&d).unwrap();
        assert!(!d.join("modules").join("telegram.toml").exists());
        assert_eq!(Config::load_from(&d).unwrap().telegram_owner_id, None);
        // file module ghi de khoa trung con sot trong config.toml
        std::fs::write(d.join("config.toml"), core + "deflect_tag_name = \"Cũ\"\n").unwrap();
        assert_eq!(Config::load_from(&d).unwrap().deflect_tag_name, "Bình");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn missing_everything_is_default_and_bad_module_is_error() {
        let d = tmp();
        assert_eq!(toml::to_string(&Config::load_from(&d).unwrap()).unwrap(), toml::to_string(&Config::default()).unwrap());
        std::fs::create_dir_all(d.join("modules")).unwrap();
        std::fs::write(d.join("modules").join("hud.toml"), "hud_rgb = [").unwrap();
        assert!(Config::load_from(&d).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
