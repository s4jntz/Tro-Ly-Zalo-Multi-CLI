//! Plugin `weather` (t113 P1): thời tiết trên HUD từ Open-Meteo (miễn phí, không cần khoá).
//! Chuyển nguyên từ src/weather.rs của lõi, không đổi hành vi.
//!   agentbot.exe weather                              → hướng dẫn
//!   agentbot.exe weather geocode <tên thành phố>      → JSON {name, lat, lon, region}
//!   agentbot.exe weather line <thành phố> <lat> <lon> [metric|imperial] → 1 dòng cho HUD
use anyhow::{anyhow, Result};
use dcb_plugin_sdk::{export_plugin, HostHandle, Manifest, Plugin};
use std::time::Duration;

/// Kết quả tìm thành phố
#[derive(Clone, Debug)]
pub struct Place {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    /// "Tỉnh/bang, Quốc gia" để người dùng kiểm lại đúng nơi
    pub region: String,
}

fn get_json(url: &str, query: &[(&str, String)]) -> Result<serde_json::Value> {
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    rt.block_on(async {
        let c = reqwest::Client::builder().timeout(Duration::from_secs(15)).build()?;
        let v = c.get(url).query(query).send().await?.error_for_status()?.json().await?;
        Ok(v)
    })
}

/// Tìm toạ độ theo tên thành phố (vd "Hà Nội", "Da Nang", "Ho Chi Minh City", "Tokyo")
pub fn geocode(name: &str) -> Result<Place> {
    let name = name.trim();
    anyhow::ensure!(!name.is_empty(), "chưa nhập tên thành phố");
    let v = get_json(
        "https://geocoding-api.open-meteo.com/v1/search",
        &[("name", name.to_string()), ("count", "1".into()), ("language", "vi".into()), ("format", "json".into())],
    )?;
    let r = v["results"].get(0).ok_or_else(|| anyhow!("không tìm thấy thành phố \"{name}\" (thử viết không dấu hoặc tên tiếng Anh)"))?;
    let lat = r["latitude"].as_f64().ok_or_else(|| anyhow!("kết quả thiếu toạ độ"))?;
    let lon = r["longitude"].as_f64().ok_or_else(|| anyhow!("kết quả thiếu toạ độ"))?;
    let region = [r["admin1"].as_str(), r["country"].as_str()].into_iter().flatten().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
    Ok(Place { name: r["name"].as_str().unwrap_or(name).to_string(), lat, lon, region })
}

/// Mô tả mã thời tiết WMO
fn sky(code: i64) -> &'static str {
    match code {
        0 => "TRỜI QUANG",
        1 => "ÍT MÂY",
        2 => "CÓ MÂY",
        3 => "NHIỀU MÂY",
        45 | 48 => "SƯƠNG MÙ",
        51..=57 => "MƯA PHÙN",
        61..=67 => "MƯA",
        71..=77 => "TUYẾT",
        80..=82 => "MƯA RÀO",
        95..=99 => "DÔNG",
        _ => "—",
    }
}

/// Một dòng cho HUD, vd "HÀ NỘI 24°C · CÓ MÂY · ẨM 78% · GIÓ 9 KM/H". None = lỗi mạng.
pub fn current_line(city: &str, lat: f64, lon: f64, units: &str) -> Option<String> {
    let imperial = units == "imperial";
    let mut q = vec![
        ("latitude", format!("{lat:.4}")),
        ("longitude", format!("{lon:.4}")),
        ("current", "temperature_2m,relative_humidity_2m,weather_code,wind_speed_10m".to_string()),
        ("timezone", "auto".to_string()),
    ];
    if imperial {
        q.push(("temperature_unit", "fahrenheit".into()));
        q.push(("wind_speed_unit", "mph".into()));
    }
    let v = get_json("https://api.open-meteo.com/v1/forecast", &q).ok()?;
    let cur = &v["current"];
    Some(format!(
        "{} {:.0}°{} · {} · ẨM {:.0}% · GIÓ {:.0} {}",
        city.trim().to_uppercase(),
        cur["temperature_2m"].as_f64()?,
        if imperial { "F" } else { "C" },
        sky(cur["weather_code"].as_i64()?),
        cur["relative_humidity_2m"].as_f64().unwrap_or(0.0),
        cur["wind_speed_10m"].as_f64().unwrap_or(0.0),
        if imperial { "MPH" } else { "KM/H" }
    ))
}

const USAGE: &str = "weather geocode <tên thành phố> | weather line <thành phố> <lat> <lon> [metric|imperial]";

struct Weather;

impl Plugin for Weather {
    fn manifest() -> Manifest {
        Manifest::new("weather", env!("CARGO_PKG_VERSION"))
            .commands(&["weather"])
            .timeout(40)
            .about("Thời tiết trên HUD (Open-Meteo, miễn phí, không cần khoá)")
    }
    fn new(_host: HostHandle) -> Self {
        Weather
    }
    fn call(&self, _cmd: &str, args: &[String]) -> Result<String, String> {
        match args.first().map(|s| s.as_str()) {
            Some("geocode") => {
                let p = geocode(&args[1..].join(" ")).map_err(|e| e.to_string())?;
                Ok(serde_json::json!({"name": p.name, "lat": p.lat, "lon": p.lon, "region": p.region}).to_string())
            }
            Some("line") => {
                let num = |i: usize| args.get(i).and_then(|s| s.trim().parse::<f64>().ok()).ok_or_else(|| format!("thiếu / sai toạ độ. {USAGE}"));
                let (city, lat, lon) = (args.get(1).cloned().unwrap_or_default(), num(2)?, num(3)?);
                let units = args.get(4).map(|s| s.as_str()).unwrap_or("metric");
                current_line(&city, lat, lon, units).ok_or_else(|| "chưa lấy được thời tiết lúc này (mạng / Open-Meteo)".to_string())
            }
            _ => Ok(USAGE.to_string()),
        }
    }
    fn selftest(&self) -> Result<String, String> {
        (sky(61) == "MƯA").then(|| "ok".to_string()).ok_or_else(|| "bảng mã WMO sai".into())
    }
}

export_plugin!(Weather);

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sky_codes() {
        assert_eq!(sky(0), "TRỜI QUANG");
        assert_eq!(sky(61), "MƯA");
        assert_eq!(sky(1000), "—");
    }
}
