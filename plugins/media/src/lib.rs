//! Plugin `media` (t113 P1): xem video thật (ffmpeg / ffprobe / yt-dlp trong <thư mục app>\tools\media, chạy ẩn).
//!   media frames <JSON {path,url,every,scenes,max,keep_video}>  → chữ in cho `agentbot.exe video-frames`
//!   media clean [dry]       → xem trước / dọn khung video cũ hơn 3 ngày (vào Thùng rác)
//!   media keep <thư mục|all>
//!   media tick              → DCB gọi mỗi 10 phút: báo anh trước 1 tiếng rồi mới dọn
//!   media prepare <JSON {path,url,audio,from,to}> → JSON tệp đã chuẩn bị cho Gemini xem / nghe
pub mod video;

use dcb_plugin_sdk::{export_plugin, HostHandle, Manifest, Plugin};
use serde_json::{json, Value};

const USAGE: &str = "media frames <JSON> | media clean [dry] | media keep <thư mục|all> | media tick | media prepare <JSON>";

struct Media;

fn e2s(e: anyhow::Error) -> String {
    format!("{e:#}")
}

fn opt_str(v: &Value, k: &str) -> Option<String> {
    v[k].as_str().map(|s| s.to_string()).filter(|s| !s.trim().is_empty())
}

fn frames(v: &Value) -> Result<String, String> {
    let opt = video::FramesOpt { every: v["every"].as_f64(), scenes: v["scenes"].as_bool(), max: v["max"].as_u64().unwrap_or(27) as usize, keep_video: v["keep_video"].as_bool().unwrap_or(false) };
    let r = video::video_frames(opt_str(v, "path").as_deref(), opt_str(v, "url").as_deref(), &opt).map_err(e2s)?;
    let p = &r.probe;
    let mut o = format!("Video: {} ({:.1}s) · {}x{} · {:.1} fps · tiếng: {}\n", video::mmss(p.duration), p.duration, p.width, p.height, p.fps, if p.has_audio { "có" } else { "không" });
    o.push_str(&format!("Đổi cảnh: {} · khung lấy: {}\n", r.scene_cuts, r.frames.len()));
    o.push_str(&format!("Thư mục: {}\n", r.dir.display()));
    o.push_str("Contact sheet (xem trước, lưới có mốc giờ):\n");
    for s in &r.sheets {
        o.push_str(&format!("  {}\n", s.display()));
    }
    o.push_str("Khung lớn (xem chi tiết khi cần):\n");
    for (t, f) in &r.frames {
        o.push_str(&format!("  {}  {}\n", video::mmss(*t), f.display()));
    }
    if let Some(k) = &r.kept_video {
        o.push_str(&format!("Video giữ lại: {}\n", k.display()));
    }
    Ok(o)
}

fn prepare(v: &Value) -> Result<String, String> {
    let p = video::prepare_for_gemini(opt_str(v, "path").as_deref(), opt_str(v, "url").as_deref(), v["audio"].as_bool().unwrap_or(false), opt_str(v, "from").as_deref(), opt_str(v, "to").as_deref()).map_err(e2s)?;
    Ok(json!({
        "file": p.file.to_string_lossy(),
        "tmp": p.tmp.to_string_lossy(),
        "source": p.source,
        "note": p.note,
        "duration": p.probe.duration,
        "mmss": video::mmss(p.probe.duration),
        "width": p.probe.width,
        "height": p.probe.height,
        "has_audio": p.probe.has_audio,
    })
    .to_string())
}

impl Plugin for Media {
    fn manifest() -> Manifest {
        Manifest::new("media", env!("CARGO_PKG_VERSION"))
            .commands(&["media"])
            .timeout(1800)
            .about("Xem video thật: cắt khung theo đổi cảnh, contact sheet có mốc giờ, chuẩn bị tệp cho Gemini, dọn khung cũ")
    }
    fn new(_host: HostHandle) -> Self {
        Media
    }
    fn call(&self, _cmd: &str, a: &[String]) -> Result<String, String> {
        let json_arg = || -> Result<Value, String> { serde_json::from_str(a.get(1).map(|s| s.as_str()).unwrap_or("")).map_err(|e| format!("tham số JSON sai: {e}. {USAGE}")) };
        match a.first().map(|s| s.as_str()) {
            Some("frames") => frames(&json_arg()?),
            Some("prepare") => prepare(&json_arg()?),
            Some("clean") => video::clean_cli(a.get(1).map(|s| s.as_str()) == Some("dry")).map_err(e2s),
            Some("keep") => {
                let t = a.get(1).ok_or("cần tên thư mục hoặc all: video-frames keep <20261219-184631|all>")?;
                let done = video::keep(t).map_err(e2s)?;
                Ok(format!("Đã đánh dấu giữ {} thư mục: {}", done.len(), done.join(", ")))
            }
            Some("tick") => {
                video::clean_tick();
                Ok(String::new())
            }
            _ => Ok(USAGE.into()),
        }
    }
    fn selftest(&self) -> Result<String, String> {
        (video::mmss(75.0) == "01:15.0").then(|| "ok".to_string()).ok_or_else(|| "mmss sai".into())
    }
}

export_plugin!(Media);
