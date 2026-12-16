//! Thoi tiet tren HUD tu Open-Meteo (mien phi, khong can khoa).
//! Thanh pho, toa do va don vi lay tu config (weather_city / weather_lat / weather_lon / weather_units).

use anyhow::{anyhow, Result};
use std::time::Duration;

/// Ket qua tim thanh pho
#[derive(Clone, Debug)]
pub struct Place {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    /// "Tinh/bang, Quoc gia" de nguoi dung kiem lai dung noi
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

/// Tim toa do theo ten thanh pho (vd "Hà Nội", "Da Nang", "Ho Chi Minh City", "Tokyo")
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

/// Khoa nhan dien cau hinh thoi tiet: doi thanh pho / don vi thi lay lai ngay
pub fn key(city: &str, lat: Option<f64>, lon: Option<f64>, units: &str) -> String {
    format!("{}|{:?}|{:?}|{}", city.trim(), lat, lon, units)
}

/// Mo ta ma thoi tiet WMO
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

/// Mot dong cho HUD, vd "HÀ NỘI 24°C · CÓ MÂY · ẨM 78% · GIÓ 9 KM/H". None = loi mang / chua dat thanh pho.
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

/// Dong hien khi chua co du lieu
pub fn placeholder(city: &str) -> String {
    if city.trim().is_empty() {
        "THỜI TIẾT · CHƯA CHỌN THÀNH PHỐ".to_string()
    } else {
        format!("{} · ĐANG LẤY THỜI TIẾT…", city.trim().to_uppercase())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholder_and_key() {
        assert_eq!(placeholder(""), "THỜI TIẾT · CHƯA CHỌN THÀNH PHỐ");
        assert_eq!(placeholder("Đà Nẵng"), "ĐÀ NẴNG · ĐANG LẤY THỜI TIẾT…");
        assert_ne!(key("A", Some(1.0), Some(2.0), "metric"), key("A", Some(1.0), Some(2.0), "imperial"));
        assert_eq!(sky(61), "MƯA");
    }
}
