//! Lich cho HUD (anh yeu cau 15/12/2026): Google Calendar primary (gcalendar.exe cua
//! Antigravity, chi doc — t113 P1: phan lay nam trong plugin gcal) + lich hen cua DCB. Lay ngam (khong cua so), giu 10 phut, HUD khong bao gio phai cho.
use chrono::{Datelike, Duration as CDur, Local, NaiveDate};
use std::collections::{BTreeMap, HashSet};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const FRESH: Duration = Duration::from_secs(600);
/// so ngay cua danh sach SAP TOI
pub const AHEAD_DAYS: i64 = 62;

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub date: NaiveDate,
    /// ngay ket thuc (khong tinh) cho viec ca ngay nhieu ngay; = date + 1 voi viec thuong
    pub end: NaiveDate,
    /// "HH:MM" hoac None (ca ngay)
    pub time: Option<String>,
    pub title: String,
    /// id chuoi lap (de SAP TOI chi hien lan gan nhat)
    pub series: String,
    pub recurring: bool,
    /// 0 Google, 1 lich hen DCB, 2 bao thuc DCB
    pub src: u8,
}

/// key = (nam, thang) hoac (0, 0) cho khoang "tu hom nay"
type Key = (i32, u32);
struct Entry {
    at: Instant,
    items: Vec<Item>,
}
static CACHE: Mutex<BTreeMap<Key, Entry>> = Mutex::new(BTreeMap::new());
static BUSY: Mutex<Option<HashSet<Key>>> = Mutex::new(None);
static ERR: Mutex<String> = Mutex::new(String::new());

pub fn month_range(y: i32, m: u32) -> (NaiveDate, NaiveDate) {
    let a = NaiveDate::from_ymd_opt(y, m, 1).unwrap_or_default();
    let b = if m == 12 { NaiveDate::from_ymd_opt(y + 1, 1, 1) } else { NaiveDate::from_ymd_opt(y, m + 1, 1) }.unwrap_or_default();
    (a, b)
}

fn range_of(k: Key) -> (NaiveDate, NaiveDate) {
    if k == (0, 0) {
        let t = Local::now().date_naive();
        (t, t + CDur::days(AHEAD_DAYS))
    } else {
        month_range(k.0, k.1)
    }
}

/// t113 P1: lấy lịch Google qua plugin gcal (DLL), JSON → Item
fn fetch(k: Key) -> Result<Vec<Item>, String> {
    let (a, b) = range_of(k);
    let out = crate::plugins::invoke("gcal", &["events", &a.format("%Y-%m-%d").to_string(), &b.format("%Y-%m-%d").to_string()]).map_err(|e| e.to_string())?;
    let v: serde_json::Value = serde_json::from_str(&out).map_err(|_| "plugin gcal trả lời lạ".to_string())?;
    let d = |x: &serde_json::Value| x.as_str().and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());
    Ok(v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|e| {
                    let date = d(&e["date"])?;
                    Some(Item {
                        date,
                        end: d(&e["end"]).unwrap_or(date + CDur::days(1)),
                        time: e["time"].as_str().map(String::from),
                        title: e["title"].as_str().unwrap_or("(không tên)").to_string(),
                        series: e["series"].as_str().unwrap_or("").to_string(),
                        recurring: e["recurring"].as_bool().unwrap_or(false),
                        src: 0,
                    })
                })
                .collect()
        })
        .unwrap_or_default())
}

/// Xin du lieu thang (y, m) va khoang SAP TOI; lay ngam neu cu / chua co
pub fn want(y: i32, m: u32) {
    for k in [(0, 0), (y, m)] {
        let stale = CACHE.lock().unwrap_or_else(|e| e.into_inner()).get(&k).is_none_or(|e| e.at.elapsed() > FRESH);
        if !stale {
            continue;
        }
        {
            let mut b = BUSY.lock().unwrap_or_else(|e| e.into_inner());
            let set = b.get_or_insert_with(HashSet::new);
            if !set.insert(k) {
                continue;
            }
        }
        std::thread::spawn(move || {
            let r = fetch(k);
            match r {
                Ok(items) => {
                    CACHE.lock().unwrap_or_else(|e| e.into_inner()).insert(k, Entry { at: Instant::now(), items });
                    ERR.lock().unwrap_or_else(|e| e.into_inner()).clear();
                }
                Err(e) => {
                    // loi: giu du lieu cu, 10 phut sau thu lai
                    let mut c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
                    let old = c.remove(&k).map(|e| e.items).unwrap_or_default();
                    c.insert(k, Entry { at: Instant::now(), items: old });
                    *ERR.lock().unwrap_or_else(|e| e.into_inner()) = e;
                }
            }
            if let Some(s) = BUSY.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                s.remove(&k);
            }
        });
    }
}

/// Loi gan nhat (rong = on)
pub fn error() -> String {
    ERR.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Lich hen cua DCB trong khoang [a, b): lap hang tuan thi trai ra tung tuan
pub fn dcb_items(cfg: &crate::config::Config, a: NaiveDate, b: NaiveDate) -> Vec<Item> {
    let mut out = vec![];
    for s in crate::scheduler::list(cfg).into_iter().filter(|s| s.state == "pending" || s.state == "firing") {
        let mut t = s.due_at();
        let mut guard = 0;
        while t.date_naive() < b && guard < 60 {
            if t.date_naive() >= a {
                out.push(Item {
                    date: t.date_naive(),
                    end: t.date_naive() + CDur::days(1),
                    time: Some(t.format("%H:%M").to_string()),
                    title: s.title.clone(),
                    series: format!("dcb:{}", s.title),
                    recurring: s.weekly,
                    src: if s.alarm { 2 } else { 1 },
                });
            }
            if !s.weekly {
                break;
            }
            t += CDur::days(7);
            guard += 1;
        }
    }
    out
}

/// Gop moi thu dang co (Google da lay + DCB) trong khoang thang dang xem + SAP TOI
pub fn items(cfg: &crate::config::Config, y: i32, m: u32) -> Vec<Item> {
    let (ma, mb) = month_range(y, m);
    let t = Local::now().date_naive();
    let (a, b) = (ma.min(t), mb.max(t + CDur::days(AHEAD_DAYS)));
    let mut v: Vec<Item> = CACHE.lock().unwrap_or_else(|e| e.into_inner()).values().flat_map(|e| e.items.iter().cloned()).collect();
    v.extend(dcb_items(cfg, a, b));
    v.sort_by_key(|x| (x.date, x.time.clone().unwrap_or_default(), x.title.clone()));
    v.dedup_by(|x, y| x.date == y.date && x.time == y.time && x.title == y.title);
    v
}

/// Viec lap hang tuan chi vao SAP TOI khi con trong bay nhieu ngay (tren luoi thang van co cham)
pub const RECUR_DAYS: i64 = 3;

/// SAP TOI: tu bay gio. Viec rieng (khong lap) luon hien; viec lap chi lan gan nhat va chi khi trong RECUR_DAYS ngay,
/// de lich hang tuan khong day mat ngay dac biet (anh: "05/01 Me vo ve nuoc").
pub fn upcoming(all: &[Item], n: usize) -> Vec<Item> {
    let now = Local::now();
    let (today, hm) = (now.date_naive(), now.format("%H:%M").to_string());
    let mut seen = HashSet::new();
    // "lap day" = chuoi co tu 2 lan tro len trong khoang dang co (hang tuan); sinh nhat hang nam chi 1 lan -> la ngay dac biet
    let mut cnt: std::collections::HashMap<&str, usize> = Default::default();
    for i in all.iter().filter(|i| i.recurring) {
        *cnt.entry(i.series.as_str()).or_default() += 1;
    }
    let dense = |i: &Item| i.recurring && cnt.get(i.series.as_str()).copied().unwrap_or(0) >= 2;
    all.iter()
        .filter(|i| i.end > today && (i.date > today || i.time.as_ref().is_none_or(|t| *t >= hm) || i.date < today))
        .filter(|i| !dense(i) || (i.date < today + CDur::days(RECUR_DAYS) && seen.insert(i.series.clone())))
        .take(n)
        .cloned()
        .collect()
}

/// Ngay co lich (de cham tren o ngay)
pub fn on_day(all: &[Item], d: NaiveDate) -> Vec<&Item> {
    all.iter().filter(|i| i.date <= d && d < i.end).collect()
}

/// (nam, thang) sau khi cong `delta` thang
pub fn shift(y: i32, m: u32, delta: i32) -> (i32, u32) {
    let z = y * 12 + m as i32 - 1 + delta;
    (z.div_euclid(12), (z.rem_euclid(12) + 1) as u32)
}

/// O dau tien cua luoi thang (thu 2 cua tuan chua ngay 1)
pub fn grid_start(y: i32, m: u32) -> NaiveDate {
    let a = month_range(y, m).0;
    a - CDur::days(a.weekday().num_days_from_monday() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_lists() {
        let d = |s: &str| NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();
        let it = |date: &str, end: &str, time: Option<&str>, title: &str, series: &str, recurring: bool| Item { date: d(date), end: d(end), time: time.map(String::from), title: title.into(), series: series.into(), recurring, src: 0 };
        let v = vec![
            it("2030-01-04", "2030-01-05", Some("17:30"), "Họp nhóm", "a", true),
            it("2030-01-11", "2030-01-12", Some("17:30"), "Họp nhóm", "a", true),
            it("2030-01-05", "2030-01-06", None, "Khách tới", "k", false),
            it("2030-01-18", "2030-01-19", None, "Sinh nhật", "b", true),
            it("2030-01-08", "2030-01-11", None, "Đi Đà Lạt", "t", false),
        ];
        let up = upcoming(&v, 10);
        assert_eq!(up.iter().filter(|i| i.title == "Họp nhóm").count(), 0, "lich lap con xa khong day ngay dac biet");
        let t = Local::now().date_naive();
        let near: Vec<Item> = (0..3)
            .map(|k| Item { date: t + CDur::days(1 + k * 7), end: t + CDur::days(2 + k * 7), time: Some("23:59".into()), title: "Học".into(), series: "h".into(), recurring: true, src: 0 })
            .collect();
        assert_eq!(upcoming(&near, 10).len(), 1, "lich lap gan: chi lan gan nhat");
        assert!(up.iter().any(|i| i.title == "Khách tới" && i.time.is_none()));
        assert!(up.iter().any(|i| i.title == "Sinh nhật"), "lap hang nam (1 lan trong khoang) van la ngay dac biet");
        assert_eq!(on_day(&v, d("2030-01-09")).len(), 1, "viec nhieu ngay phu ca ngay giua");
        assert_eq!(on_day(&v, d("2030-01-11")).len(), 1, "ngay ket thuc khong tinh, chi con buoi hoc");
        assert_eq!(shift(2026, 12, 1), (2027, 1));
        assert_eq!(shift(2027, 1, -1), (2026, 12));
        assert_eq!(grid_start(2026, 12), d("2026-11-30"));
    }
}
