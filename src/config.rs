//! Cau hinh AgentBot (data\config.toml). Khong chua bi mat: cookie/khoa nam trong data\secrets (DPAPI).

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct GroupAllow {
    pub id: String,
    pub name: String,
}

/// Khach tra cuu: nhan rieng cho bot de tra cuu / lay tai lieu ONLINE.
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
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Config {
    /// Thu muc brain (nen dat tren NAS / o mang de cai lai may khong mat)
    pub brain_dir: PathBuf,
    /// Cau tra loi ho tren Facebook khi anh ban (trong = cau mac dinh busy::TEMPLATE)
    pub busy_template: String,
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
    /// Tu chuyen cho anh tin rieng nguoi khac nhan cho nick bot (anh bat 13/12/2026, lenh /baotin on|off)
    pub forward_dms: bool,
    /// Giong noi: "" = tat, "gemini"
    pub voice_engine: String,
    /// ten giong Gemini (vd Aoede, Kore); trong = mac dinh
    pub voice_name: String,
    /// Micro noi chuyen tren may: "toggle" (bam bat / bam tat) | "ptt" (giu moi thu)
    #[serde(default)]
    pub voice_mic_mode: String,
    /// Phim tat toan cuc cho micro, vd "Ctrl+Alt+V"
    #[serde(default)]
    pub voice_hotkey: String,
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
    /// Toc do noi: "normal" | "fast" | "very_fast"
    #[serde(default = "default_voice_speed")]
    pub voice_speed: String,
    /// Reaction DCB tu tha ngay khi nhan tin anh (rieng / tag trong group): "ok", "like", "heart"...; "off" = tat
    pub ack_react: String,
    /// Bat "dang soan tin" khi giao tin anh cho Primary
    pub typing: bool,
    /// HUD luc ranh: mau tu chuyen dan theo vong RGB; tat = xanh co dinh
    pub hud_rgb: bool,
    /// Canh phong bao dong: loa may doc cau canh bao
    pub sentry_voice: bool,
    /// Cau canh bao (trong = cau mac dinh trong sentry_voice::DEFAULT_TEXT)
    pub sentry_voice_text: String,
    /// Serial cam Ezviz 2 mat (2 goc xem) neu Ezviz khong bao dung so kenh; cach nhau dau phay
    pub ezviz_dual: String,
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
    /// Kiem ban moi tren GitHub Releases luc khoi dong + moi 6 gio, bao tren HUD (khong tu tai / tu cai)
    pub update_check: bool,
    /// Repo de kiem ban moi, dang "chu/ten-repo"
    pub update_repo: String,
    /// Nhan Zalo cho chu bot 1 lan cho moi ban moi (mac dinh tat: HUD da bao)
    pub update_notify_zalo: bool,
    /// Nguoi khac chui bot trong group (tag bot / tra loi tin bot): tha reaction gian + trich dan nhac an noi dang hoang
    pub group_swear_guard: bool,
    /// Khach tra cuu dang bat TAG bot trong group co anh: bot tra loi ngay trong group bang luong khach
    /// (chi tim web, chung luot/ngay, le phep). Tat = khach tag trong group bi xu ly nhu nguoi la.
    pub guest_in_groups: bool,
    /// Cau dap nguoi la trong group: "ai" (Gemini viet theo dung cau ho noi) | "script" (cau soan san)
    pub swear_mode: String,
    /// Cau nhac; {bot} {owner} {owner_short} (ten goi cua anh, vd An)
    pub swear_reply: String,
    /// Chuoi cau dap khi nguoi la chui bot lien tiep: lan k -> cau thu k; het danh sach -> chi tha phan no
    #[serde(default = "default_swear_replies")]
    pub swear_replies: Vec<String>,
    /// Dong bo tin nhan Messenger trong khung Facebook cua bot: None = chua hoi anh, Some(false) = chi doc thong bao
    pub messenger_sync: Option<bool>,
}

fn default_voice_speed() -> String {
    "fast".into()
}

impl Default for Config {
    fn default() -> Self {
        Self {
            brain_dir: crate::paths::root().join("brain"),
            busy_template: String::new(),
            owner_uid: None,
            owner_name: None,
            bot_phone: None,
            bot_name: None,
            primary: "claude-desktop".into(),
            allowed_agents: vec![],
            primary_session: None,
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
            forward_dms: true,
            voice_engine: String::new(),
            voice_name: String::new(),
            voice_mic_mode: "toggle".into(),
            voice_hotkey: String::new(),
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
            update_check: true,
            update_repo: "s4jntz/Tro-Ly-Zalo-Multi-CLI".into(),
            update_notify_zalo: false,
            voice_speed: default_voice_speed(),
            ack_react: "ok".into(),
            typing: true,
            hud_rgb: true,
            sentry_voice: true,
            sentry_voice_text: String::new(),
            ezviz_dual: String::new(),
            zalo_reminder: false,
            telegram_owner_id: None,
            telegram_owner_name: None,
            ui_theme: "system".into(),
            group_swear_guard: true,
            guest_in_groups: true,
            swear_mode: "ai".into(),
            swear_reply: "Bạn ăn nói đàng hoàng giùm. Mình là {bot}, trợ lý của anh {owner_short}, chỉ làm việc với anh {owner_short}.".into(),
            swear_replies: default_swear_replies(),
            messenger_sync: None,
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
        let p = crate::paths::config_file();
        if !p.exists() {
            return Ok(Self::default());
        }
        let s = std::fs::read_to_string(&p).with_context(|| format!("doc {}", p.display()))?;
        let mut c: Self = toml::from_str(&s).with_context(|| format!("config.toml sai dinh dang: {}", p.display()))?;
        // anh bo giong Microsoft: edge/windows -> gemini, ten giong Microsoft bo di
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
        let s = toml::to_string_pretty(self)?;
        crate::paths::write_atomic(&crate::paths::config_file(), s.as_bytes())?;
        Ok(())
    }

    pub fn is_owner(&self, uid: &str) -> bool {
        self.owner_uid.as_deref().is_some_and(|o| !o.is_empty() && o == uid)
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

/// Anh duyet 13/12/2026: chui lai 5-6 cau, sau do chi tha phan no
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
mod example_tests {
    #[test]
    fn config_example_parses() {
        let c: super::Config = toml::from_str(include_str!("../config.example.toml")).expect("config.example.toml sai định dạng");
        assert_eq!(c.primary, "claude-desktop");
        assert!(c.weather_city.is_empty() && c.weather_lat.is_none());
        assert_eq!(c.weather_units, "metric");
        assert_eq!(c.voice_language, "vi-VN");
        assert!(c.update_check && !c.update_notify_zalo);
        assert!(crate::update::valid_repo(&c.update_repo));
        assert_eq!(c.rude_after_tags, 3);
    }
}
