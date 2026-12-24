//! Plugin `gcal` (t113 P1): đọc Google Calendar primary qua gcalendar.exe của Antigravity (CHỈ ĐỌC),
//! chạy ngầm không cửa sổ. Chuyển từ phần lấy + đọc JSON của src/gcal.rs; bộ nhớ đệm, lưới tháng,
//! SẮP TỚI và lịch hẹn của DCB vẫn ở HUD.
//!   agentbot.exe gcal                                   → hướng dẫn
//!   agentbot.exe gcal events <YYYY-MM-DD> <YYYY-MM-DD>  → JSON [{date,end,time,title,series,recurring}]
use chrono::{Duration as CDur, Local, NaiveDate};
use dcb_plugin_sdk::{export_plugin, HostHandle, Manifest, Plugin};
use serde_json::{json, Value};
use std::os::windows::process::CommandExt;
use std::time::{Duration, Instant};

const NO_WINDOW: u32 = 0x0800_0000;
const USAGE: &str = "gcal events <YYYY-MM-DD từ> <YYYY-MM-DD tới, không tính>";

fn exe() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default()).join(r".gemini\antigravity-cli\plugin_bin\gcalendar\gcalendar.exe")
}

/// Đọc JSON của gcalendar thành danh sách việc (bỏ việc đã huỷ)
pub fn parse(text: &str) -> Vec<Value> {
    let v: Value = serde_json::from_str(text).unwrap_or_default();
    let arr = v.as_array().cloned().or_else(|| v["events"].as_array().cloned()).or_else(|| v["items"].as_array().cloned()).unwrap_or_default();
    let mut out = vec![];
    for e in arr {
        if e["status"].as_str() == Some("cancelled") {
            continue;
        }
        let title = e["summary"].as_str().unwrap_or("(không tên)").trim().to_string();
        let series = e["recurringEventId"].as_str().or(e["id"].as_str()).unwrap_or("").to_string();
        let recurring = e["recurringEventId"].is_string();
        let ymd = |d: NaiveDate| d.format("%Y-%m-%d").to_string();
        if let Some(d) = e["start"]["date"].as_str().and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()) {
            let end = e["end"]["date"].as_str().and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()).filter(|x| *x > d).unwrap_or(d + CDur::days(1));
            out.push(json!({"date": ymd(d), "end": ymd(end), "time": null, "title": title, "series": series, "recurring": recurring}));
        } else if let Some(t) = e["start"]["dateTime"].as_str().and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok()) {
            let t = t.with_timezone(&Local);
            out.push(json!({"date": ymd(t.date_naive()), "end": ymd(t.date_naive() + CDur::days(1)), "time": t.format("%H:%M").to_string(), "title": title, "series": series, "recurring": recurring}));
        }
    }
    out
}

fn fetch(a: NaiveDate, b: NaiveDate) -> Result<Vec<Value>, String> {
    let tz = Local::now().format("%:z").to_string();
    let mut child = std::process::Command::new(exe())
        .args(["readonly", "events", "--json", "--max", "250", "--start"])
        .arg(format!("{}T00:00:00{tz}", a.format("%Y-%m-%d")))
        .arg("--end")
        .arg(format!("{}T00:00:00{tz}", b.format("%Y-%m-%d")))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .creation_flags(NO_WINDOW)
        .spawn()
        .map_err(|_| "chưa có gcalendar của Antigravity".to_string())?;
    let mut so = child.stdout.take().ok_or("stdout")?;
    let rd = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = std::io::Read::read_to_string(&mut so, &mut s);
        s
    });
    let t0 = Instant::now();
    let ok = loop {
        if let Ok(Some(st)) = child.try_wait() {
            break st.success();
        }
        if t0.elapsed() > Duration::from_secs(40) {
            let _ = child.kill();
            let _ = child.wait();
            // cho luong doc xong (dong ong) truoc khi tra ve: DLL co the bi go ngay sau, luong con chay trong DLL = sap DCB
            let t1 = Instant::now();
            while !rd.is_finished() && t1.elapsed() < Duration::from_secs(5) {
                std::thread::sleep(Duration::from_millis(50));
            }
            if rd.is_finished() {
                let _ = rd.join();
            }
            return Err("Google Calendar không trả lời".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let out = rd.join().unwrap_or_default();
    if !ok || !out.trim_start().starts_with(['[', '{']) {
        return Err("Google Calendar chưa đăng nhập hoặc lỗi".into());
    }
    Ok(parse(&out))
}

struct Gcal;

impl Plugin for Gcal {
    fn manifest() -> Manifest {
        Manifest::new("gcal", env!("CARGO_PKG_VERSION"))
            .commands(&["gcal"])
            .timeout(60)
            .about("Lịch Google cho HUD (gcalendar.exe của Antigravity, chỉ đọc, chạy ngầm)")
    }
    fn new(_host: HostHandle) -> Self {
        Gcal
    }
    fn call(&self, _cmd: &str, args: &[String]) -> Result<String, String> {
        match args.first().map(|s| s.as_str()) {
            Some("events") => {
                let d = |i: usize| args.get(i).and_then(|s| NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok()).ok_or_else(|| format!("thiếu / sai ngày. {USAGE}"));
                let (a, b) = (d(1)?, d(2)?);
                if b <= a || (b - a).num_days() > 400 {
                    return Err("khoảng ngày sai (tối đa 400 ngày)".into());
                }
                if !exe().exists() {
                    return Err("chưa có gcalendar của Antigravity".into());
                }
                Ok(Value::Array(fetch(a, b)?).to_string())
            }
            _ => Ok(USAGE.to_string()),
        }
    }
    fn selftest(&self) -> Result<String, String> {
        let v = parse(r#"[{"id":"k","summary":"x","start":{"date":"2030-01-05"},"end":{"date":"2030-01-06"}}]"#);
        (v.len() == 1).then(|| "ok".to_string()).ok_or_else(|| "đọc JSON lịch sai".into())
    }
}

export_plugin!(Gcal);

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parse_events() {
        let j = r#"[
          {"id":"a_1","recurringEventId":"a","summary":"Họp nhóm","start":{"dateTime":"2030-01-04T17:30:00+07:00"},"end":{"dateTime":"2030-01-04T19:30:00+07:00"}},
          {"id":"k","summary":"Khách tới","start":{"date":"2030-01-05"},"end":{"date":"2030-01-06"}},
          {"id":"t","summary":"Đi Đà Lạt","start":{"date":"2030-01-08"},"end":{"date":"2030-01-11"}},
          {"id":"x","status":"cancelled","summary":"Huỷ","start":{"date":"2030-01-09"},"end":{"date":"2030-01-10"}}
        ]"#;
        let v = parse(j);
        assert_eq!(v.len(), 3);
        assert_eq!(v[0]["recurring"], true);
        assert_eq!(v[0]["series"], "a");
        assert_eq!(v[1]["time"], Value::Null);
        assert_eq!(v[2]["end"], "2030-01-11");
    }
}
