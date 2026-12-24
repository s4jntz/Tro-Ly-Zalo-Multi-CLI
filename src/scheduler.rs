//! Hen gio va bao thuc. Luu trong brain/schedules/*.json (tren NAS, khong mat khi cai lai Win).
//! - Luc tao: daemon tao luon Zalo Reminder native (may chu Zalo bao ve dien thoai ke ca khi PC tat).
//! - Toi gio: nhan Zalo. Bao thuc: nhan lap lai (moi 1 phut trong 10 phut dau, sau do 3 phut, toi da 60 phut)
//!   cho toi khi anh tra loi bat ky tin nao.

use anyhow::{bail, Result};
use chrono::{DateTime, Local, NaiveDateTime, TimeZone};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use crate::config::Config;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Schedule {
    pub id: String,
    pub title: String,
    /// RFC3339 gio dia phuong
    pub due: String,
    #[serde(default)]
    pub alarm: bool,
    #[serde(default)]
    pub daily: bool,
    /// lap lai hang tuan (cung thu, cung gio)
    #[serde(default)]
    pub weekly: bool,
    /// bao thuc: nhan lai moi N giay (deu) cho toi khi anh tra loi; None = theo cau hinh chung (1 phut x 10 phut roi 3 phut)
    #[serde(default)]
    pub every_secs: Option<u64>,
    /// bao thuc: dung sau N phut neu anh chua tra loi; None = alarm_max_minutes
    #[serde(default)]
    pub max_minutes: Option<u64>,
    /// pending | firing | done | unacked | cancelled
    pub state: String,
    #[serde(default)]
    pub zalo_reminder: bool,
    #[serde(default)]
    pub fired: u32,
    #[serde(default)]
    pub last_fire: Option<String>,
    #[serde(default)]
    pub first_fire: Option<String>,
    pub created: String,
}

pub fn parse_when(s: &str) -> Result<DateTime<Local>> {
    let s = s.trim();
    if let Ok(d) = DateTime::parse_from_rfc3339(s) {
        return Ok(d.with_timezone(&Local));
    }
    for f in ["%Y-%m-%d %H:%M", "%Y-%m-%d %H:%M:%S", "%d/%m/%Y %H:%M", "%Y-%m-%dT%H:%M"] {
        if let Ok(n) = NaiveDateTime::parse_from_str(s, f) {
            if let Some(d) = Local.from_local_datetime(&n).single() {
                return Ok(d);
            }
        }
    }
    // "08:00" -> lan toi cua gio do
    if let Ok(t) = chrono::NaiveTime::parse_from_str(s, "%H:%M") {
        let now = Local::now();
        let mut d = Local.from_local_datetime(&now.date_naive().and_time(t)).single().ok_or_else(|| anyhow::anyhow!("giờ không hợp lệ"))?;
        if d <= now {
            d += chrono::Duration::days(1);
        }
        return Ok(d);
    }
    bail!("không hiểu thời gian '{s}' (dùng dạng 2026-12-14 08:00 hoặc 08:00)")
}

fn dir(cfg: &Config) -> PathBuf {
    crate::brain::schedules(cfg)
}

/// Ma lich moi, khong trung file da co
fn new_id(cfg: &Config) -> String {
    let base = Local::now().format("%Y%m%d%H%M%S%3f").to_string();
    let mut id = format!("s{base}");
    let mut n = 1;
    while dir(cfg).join(format!("{id}.json")).exists() {
        id = format!("s{base}-{n}");
        n += 1;
    }
    id
}

impl Schedule {
    pub fn due_at(&self) -> DateTime<Local> {
        DateTime::parse_from_rfc3339(&self.due).map(|d| d.with_timezone(&Local)).unwrap_or_else(|_| Local::now())
    }
    pub fn save(&self, cfg: &Config) -> Result<()> {
        crate::paths::write_atomic(&dir(cfg).join(format!("{}.json", self.id)), &serde_json::to_vec_pretty(self)?)?;
        Ok(())
    }
}

pub fn add(cfg: &Config, title: &str, when: &str, alarm: bool, daily: bool) -> Result<Schedule> {
    let due = parse_when(when)?;
    if due <= Local::now() {
        bail!("thời điểm {} đã qua", due.format("%d/%m/%Y %H:%M"));
    }
    let s = Schedule {
        id: new_id(cfg),
        title: title.trim().to_string(),
        due: due.to_rfc3339(),
        alarm,
        daily,
        weekly: false,
        every_secs: None,
        max_minutes: None,
        state: "pending".into(),
        zalo_reminder: false,
        fired: 0,
        last_fire: None,
        first_fire: None,
        created: Local::now().to_rfc3339(),
    };
    s.save(cfg)?;
    Ok(s)
}

pub fn list(cfg: &Config) -> Vec<Schedule> {
    let mut v: Vec<Schedule> = std::fs::read_dir(dir(cfg))
        .map(|it| it.flatten().filter_map(|e| std::fs::read(e.path()).ok()).filter_map(|b| serde_json::from_slice(&b).ok()).collect())
        .unwrap_or_default();
    v.sort_by_key(|s| s.due.clone());
    v
}

pub fn cancel(cfg: &Config, id: &str) -> Result<()> {
    let mut found = false;
    for mut s in list(cfg) {
        if s.id == id {
            s.state = "cancelled".into();
            s.save(cfg)?;
            found = true;
        }
    }
    if !found {
        bail!("không có lịch {id}");
    }
    Ok(())
}

/// Viec can lam o moi nhip (daemon goi). Tra ve cac tin can gui cho anh.
pub enum Action {
    Send(String),
    /// tin bao thuc (huy duoc neu anh tra loi truoc khi gui)
    Alarm(String),
    /// tao Zalo Reminder native cho lich nay
    CreateReminder(Schedule),
}

pub fn tick(cfg: &Config, now: DateTime<Local>) -> Vec<Action> {
    let mut out = vec![];
    for mut s in list(cfg) {
        match s.state.as_str() {
            "pending" => {
                if !s.zalo_reminder && cfg.zalo_reminder {
                    out.push(Action::CreateReminder(s.clone()));
                }
                if now >= s.due_at() {
                    s.fired = 1;
                    s.first_fire = Some(now.to_rfc3339());
                    s.last_fire = Some(now.to_rfc3339());
                    if s.alarm {
                        s.state = "firing".into();
                        out.push(Action::Alarm(format!("⏰ {} (lần 1 · {}) — anh trả lời bất kỳ tin nào để tắt báo thức.", s.title, now.format("%H:%M"))));
                    } else {
                        s.state = "done".into();
                        out.push(Action::Send(format!("⏰ Nhắc anh: {} ({})", s.title, s.due_at().format("%H:%M %d/%m"))));
                        reschedule_daily(cfg, &s);
                    }
                    let _ = s.save(cfg);
                }
            }
            "firing" => {
                let first = s.first_fire.as_deref().and_then(|t| DateTime::parse_from_rfc3339(t).ok()).map(|d| d.with_timezone(&Local)).unwrap_or(now);
                let last = s.last_fire.as_deref().and_then(|t| DateTime::parse_from_rfc3339(t).ok()).map(|d| d.with_timezone(&Local)).unwrap_or(now);
                let elapsed = (now - first).num_seconds().max(0) as u64;
                let max_min = s.max_minutes.unwrap_or(cfg.alarm_max_minutes);
                if elapsed >= max_min * 60 {
                    s.state = "unacked".into();
                    out.push(Action::Send(format!("Em đã báo thức \"{}\" {} lần trong {} phút mà chưa thấy anh trả lời. Em dừng lại.", s.title, s.fired, max_min)));
                    note_unacked(cfg, &s);
                    reschedule_daily(cfg, &s);
                    let _ = s.save(cfg);
                    continue;
                }
                let gap = match s.every_secs {
                    Some(e) => e.max(30),
                    None if elapsed < cfg.alarm_fast_minutes * 60 => cfg.alarm_fast_secs,
                    None => cfg.alarm_slow_secs,
                };
                if (now - last).num_seconds() >= gap as i64 {
                    s.fired += 1;
                    s.last_fire = Some(now.to_rfc3339());
                    out.push(Action::Alarm(format!("⏰ {} (lần {} · {}) — anh trả lời bất kỳ tin nào để tắt.", s.title, s.fired, now.format("%H:%M"))));
                    let _ = s.save(cfg);
                }
            }
            _ => {}
        }
    }
    out
}

/// Lich lap (hang ngay / hang tuan): tao lan ke tiep (lan sau cua gio do ma con o tuong lai)
fn reschedule_daily(cfg: &Config, s: &Schedule) {
    if s.daily || s.weekly {
        let step = chrono::Duration::days(if s.weekly { 7 } else { 1 });
        let mut next = s.due_at() + step;
        while next <= Local::now() {
            next += step;
        }
        let mut n = s.clone();
        n.id = new_id(cfg);
        n.due = next.to_rfc3339();
        n.state = "pending".into();
        n.fired = 0;
        n.first_fire = None;
        n.last_fire = None;
        n.zalo_reminder = false;
        n.created = Local::now().to_rfc3339();
        let _ = n.save(cfg);
    }
}

fn note_unacked(cfg: &Config, s: &Schedule) {
    use std::io::Write;
    let p = crate::brain::memory(cfg).join("alarms.md");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
        let _ = writeln!(f, "- {} báo thức \"{}\" CHƯA được anh xác nhận ({} lần nhắn).", s.due_at().format("%d/%m/%Y %H:%M"), s.title, s.fired);
    }
}

/// Anh vua nhan tin -> tat moi bao thuc dang reo. Tra ve so bao thuc da tat.
pub fn ack_all(cfg: &Config) -> Vec<Schedule> {
    let mut v = vec![];
    for mut s in list(cfg) {
        if s.state == "firing" {
            s.state = "done".into();
            let _ = s.save(cfg);
            reschedule_daily(cfg, &s);
            v.push(s);
        }
    }
    v
}

/// Sua lich da co (khong tao lai -> khong sinh them Zalo Reminder trung)
pub fn update(cfg: &Config, id: &str, title: Option<&str>, daily: Option<bool>, weekly: Option<bool>, every_secs: Option<u64>, max_minutes: Option<u64>) -> Result<Schedule> {
    let mut s = list(cfg).into_iter().find(|s| s.id == id).ok_or_else(|| anyhow::anyhow!("không có lịch {id}"))?;
    if let Some(t) = title {
        s.title = t.trim().to_string();
    }
    if let Some(d) = daily {
        s.daily = d;
    }
    if let Some(w) = weekly {
        s.weekly = w;
    }
    if s.daily && s.weekly {
        bail!("chọn hằng ngày HOẶC hằng tuần");
    }
    if let Some(e) = every_secs {
        s.every_secs = if e == 0 { None } else { Some(e.max(30)) };
    }
    if let Some(m) = max_minutes {
        s.max_minutes = if m == 0 { None } else { Some(m.min(24 * 60)) };
    }
    s.save(cfg)?;
    Ok(s)
}

pub fn mark_reminder_created(cfg: &Config, id: &str) {
    for mut s in list(cfg) {
        if s.id == id {
            s.zalo_reminder = true;
            let _ = s.save(cfg);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cfg() -> Config {
        let mut c = Config::default();
        c.brain_dir = std::env::temp_dir().join(format!("agentbot-test-{}", rand::random::<u32>()));
        std::fs::create_dir_all(c.brain_dir.join("schedules")).unwrap();
        std::fs::create_dir_all(c.brain_dir.join("memory")).unwrap();
        c
    }
    #[test]
    fn alarm_repeats_then_ack() {
        let mut c = cfg();
        // mac dinh tat Nhac hen Zalo: khong tao gi
        let off = add(&c, "tat", &(Local::now() + chrono::Duration::seconds(60)).format("%Y-%m-%d %H:%M:%S").to_string(), true, false).unwrap();
        assert!(tick(&c, off.due_at() - chrono::Duration::seconds(5)).is_empty());
        cancel(&c, &off.id).unwrap();
        c.zalo_reminder = true;
        let s = add(&c, "Dậy đi anh", &(Local::now() + chrono::Duration::seconds(60)).format("%Y-%m-%d %H:%M:%S").to_string(), true, false).unwrap();
        let t0 = s.due_at();
        // chua toi gio: chi tao reminder
        let a = tick(&c, t0 - chrono::Duration::seconds(5));
        assert!(matches!(a.as_slice(), [Action::CreateReminder(_)]));
        mark_reminder_created(&c, &s.id);
        assert_eq!(tick(&c, t0 - chrono::Duration::seconds(1)).len(), 0);
        // toi gio: lan 1
        assert_eq!(tick(&c, t0).len(), 1);
        // 30s sau: chua nhan lai
        assert_eq!(tick(&c, t0 + chrono::Duration::seconds(30)).len(), 0);
        // 60s: lan 2
        assert_eq!(tick(&c, t0 + chrono::Duration::seconds(60)).len(), 1);
        // anh tra loi -> tat
        assert_eq!(ack_all(&c).len(), 1);
        assert_eq!(tick(&c, t0 + chrono::Duration::seconds(200)).len(), 0);
    }
    #[test]
    fn alarm_gives_up_after_max() {
        let c = cfg();
        let s = add(&c, "x", &(Local::now() + chrono::Duration::seconds(60)).format("%Y-%m-%d %H:%M:%S").to_string(), true, false).unwrap();
        mark_reminder_created(&c, &s.id);
        let t0 = s.due_at();
        tick(&c, t0);
        let mut sent = 1;
        let mut t = t0;
        for _ in 0..200 {
            t += chrono::Duration::seconds(30);
            sent += tick(&c, t).len();
        }
        // 10 phut x 1/phut + 50 phut x 1/3phut ~ 10 + 16 + thong bao dung
        assert!(sent >= 25 && sent <= 30, "sent={sent}");
        assert_eq!(list(&c)[0].state, "unacked");
    }
    #[test]
    fn weekly_every_minute() {
        let c = cfg();
        let s = add(&c, "Đón con", &(Local::now() + chrono::Duration::seconds(60)).format("%Y-%m-%d %H:%M:%S").to_string(), true, false).unwrap();
        mark_reminder_created(&c, &s.id);
        update(&c, &s.id, None, None, Some(true), Some(60), Some(120)).unwrap();
        let t0 = s.due_at();
        tick(&c, t0);
        // 15 phut sau van nhac moi 1 phut (khong chuyen sang 3 phut)
        let mut n = 0;
        let mut t = t0;
        for _ in 0..30 {
            t += chrono::Duration::seconds(30);
            for a in tick(&c, t) {
                if let Action::Alarm(m) = a {
                    assert!(m.contains("Đón con") && !m.contains("Dậy đi anh"));
                    n += 1;
                }
            }
        }
        assert_eq!(n, 15);
        assert_eq!(ack_all(&c).len(), 1);
        // lan ke tiep: dung 7 ngay sau
        let next: Vec<_> = list(&c).into_iter().filter(|x| x.state == "pending").collect();
        assert_eq!(next.len(), 1);
        assert_eq!(next[0].due_at(), t0 + chrono::Duration::days(7));
        assert!(next[0].weekly && next[0].every_secs == Some(60));
    }
    #[test]
    fn parse_times() {
        assert!(parse_when("2030-01-02 08:00").is_ok());
        assert!(parse_when("08:00").unwrap() > Local::now());
        assert!(parse_when("hôm qua").is_err());
    }
}
