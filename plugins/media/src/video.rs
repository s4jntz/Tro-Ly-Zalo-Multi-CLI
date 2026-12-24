//! t113 P1: chuyển nguyên từ src/media.rs của lõi sang plugin media (DLL).
//! Xem video THẬT (t110, lệnh anh 19/12 18:36).
//! Lấy video từ file trên máy hoặc link (Zalo CDN tải thẳng; YouTube/Facebook/TikTok... qua yt-dlp),
//! cắt khung theo đổi cảnh + đều đặn, ghép contact sheet 3x3 có mốc giờ để Primary nhìn bằng mắt.
//! Công cụ: <thư mục app>\tools\media\{ffmpeg,ffprobe,yt-dlp}.exe (nguồn ghi trong NGUON.txt).
//! Video tải về chỉ nằm ở thư mục tạm và bị xoá khi xong (trừ khi --keep-video).

use anyhow::{bail, Context, Result};
use std::os::windows::process::CommandExt;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const NO_WINDOW: u32 = 0x0800_0000;
const MAX_DOWNLOAD: u64 = 1500 * 1024 * 1024;
const VIDEO_EXT: [&str; 10] = ["mp4", "mov", "webm", "mkv", "m4v", "avi", "3gp", "flv", "wmv", "ts"];

pub fn tools() -> PathBuf {
    agentbot::paths::root().join("tools").join("media")
}
fn exe(name: &str) -> Result<PathBuf> {
    let p = tools().join(format!("{name}.exe"));
    if !p.exists() {
        bail!("thiếu {} — cài lại công cụ media vào {}", p.display(), tools().display());
    }
    Ok(p)
}

/// Chạy công cụ ẩn (không nháy cửa sổ)
pub fn run(name: &str, args: &[&str]) -> Result<Output> {
    let o = Command::new(exe(name)?)
        .args(args)
        .stdin(Stdio::null())
        .creation_flags(NO_WINDOW)
        .output()
        .with_context(|| format!("không chạy được {name}"))?;
    Ok(o)
}

#[derive(Debug, Default, Clone)]
pub struct Probe {
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub vcodec: String,
    pub has_video: bool,
    pub has_audio: bool,
}

pub fn probe(path: &Path) -> Result<Probe> {
    let p = path.to_string_lossy();
    let o = run("ffprobe", &["-v", "error", "-print_format", "json", "-show_format", "-show_streams", &p])?;
    if !o.status.success() {
        bail!("ffprobe không đọc được file: {}", String::from_utf8_lossy(&o.stderr).trim());
    }
    let v: serde_json::Value = serde_json::from_slice(&o.stdout)?;
    let mut r = Probe { duration: num(&v["format"]["duration"]), ..Default::default() };
    for s in v["streams"].as_array().into_iter().flatten() {
        match s["codec_type"].as_str() {
            Some("video") if !r.has_video && s["disposition"]["attached_pic"].as_i64() != Some(1) => {
                r.has_video = true;
                r.width = s["width"].as_u64().unwrap_or(0) as u32;
                r.height = s["height"].as_u64().unwrap_or(0) as u32;
                r.vcodec = s["codec_name"].as_str().unwrap_or("").to_string();
                r.fps = rate(s["avg_frame_rate"].as_str().unwrap_or("0/1"));
                // video quay dọc trên điện thoại: lưu ngang + cờ xoay 90° (ffmpeg tự xoay khi cắt khung)
                let rot = s["side_data_list"].as_array().into_iter().flatten().filter_map(|d| d["rotation"].as_f64()).next().or_else(|| s["tags"]["rotate"].as_str().and_then(|x| x.parse().ok())).unwrap_or(0.0);
                if (rot.abs() - 90.0).abs() < 1.0 || (rot.abs() - 270.0).abs() < 1.0 {
                    std::mem::swap(&mut r.width, &mut r.height);
                }
                if r.duration <= 0.0 {
                    r.duration = num(&s["duration"]);
                }
            }
            Some("audio") => r.has_audio = true,
            _ => {}
        }
    }
    Ok(r)
}
fn num(v: &serde_json::Value) -> f64 {
    v.as_str().and_then(|s| s.parse().ok()).or_else(|| v.as_f64()).unwrap_or(0.0)
}
fn rate(s: &str) -> f64 {
    let mut it = s.split('/');
    let a: f64 = it.next().and_then(|x| x.parse().ok()).unwrap_or(0.0);
    let b: f64 = it.next().and_then(|x| x.parse().ok()).unwrap_or(1.0);
    if b > 0.0 { a / b } else { 0.0 }
}

/// Link là file media tải thẳng được (CDN Zalo, hoặc đuôi video/âm thanh)
pub fn is_direct(url: &str) -> bool {
    let base = url.split(['?', '#']).next().unwrap_or("").to_ascii_lowercase();
    let host = base.trim_start_matches("https://").trim_start_matches("http://").split('/').next().unwrap_or("").to_string();
    let ext = base.rsplit('/').next().unwrap_or("").rsplit_once('.').map(|(_, e)| e.to_string()).unwrap_or_default();
    let cdn = |d: &str| host == d || host.ends_with(&format!(".{d}"));
    cdn("dlmd.me") || cdn("zdn.vn") || cdn("zadn.vn") || VIDEO_EXT.contains(&ext.as_str()) || ["m4a", "aac", "mp3", "wav", "ogg", "opus", "flac", "amr"].contains(&ext.as_str())
}

/// Tải video/âm thanh về `dir`. `audio_only` = chỉ lấy tiếng.
pub fn fetch(url: &str, dir: &Path, audio_only: bool) -> Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    if !url.starts_with("http://") && !url.starts_with("https://") {
        bail!("link phải bắt đầu bằng http(s)://");
    }
    // T142 A4: khong tai tu may / NAS / mang noi bo (ca link tai thang lan link dua cho yt-dlp)
    let parsed = url::Url::parse(url).map_err(|_| anyhow::anyhow!("link không hợp lệ"))?;
    agentbot::netsafe::check_url(&parsed)?;
    if is_direct(url) {
        let ext = url.split(['?', '#']).next().unwrap_or("").rsplit('/').next().unwrap_or("").rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).filter(|e| e.len() <= 5).unwrap_or_else(|| "mp4".into());
        let out = dir.join(format!("media.{ext}"));
        let cli = agentbot::netsafe::guard(reqwest::blocking::Client::builder().timeout(std::time::Duration::from_secs(900)).user_agent("Mozilla/5.0")).build()?;
        let mut resp = cli.get(url).send().context("không tải được link")?;
        if !resp.status().is_success() {
            bail!("link trả lỗi HTTP {}", resp.status());
        }
        if resp.content_length().unwrap_or(0) > MAX_DOWNLOAD {
            bail!("file quá lớn (> {} MB)", MAX_DOWNLOAD / 1048576);
        }
        let mut f = std::fs::File::create(&out)?;
        let n = std::io::copy(&mut (&mut resp).take(MAX_DOWNLOAD + 1), &mut f)?;
        if n > MAX_DOWNLOAD {
            drop(f);
            let _ = std::fs::remove_file(&out);
            bail!("file quá lớn (> {} MB)", MAX_DOWNLOAD / 1048576);
        }
        return Ok(out);
    }
    let tpl = dir.join("media.%(ext)s");
    let tpl = tpl.to_string_lossy();
    let ffloc = tools();
    let ffloc = ffloc.to_string_lossy();
    let fmt = if audio_only { "ba/b" } else { "bv*[height<=720]+ba/b[height<=720]/bv*+ba/b" };
    let mut args = vec!["--no-playlist", "--no-progress", "--no-warnings", "--quiet", "--no-mtime", "--max-filesize", "1500M", "-f", fmt, "--ffmpeg-location", &ffloc, "-o", &tpl, "--print", "after_move:filepath"];
    if !audio_only {
        args.extend(["--merge-output-format", "mp4"]);
    }
    args.extend(["--retries", "5", "--", url]);
    let mut o = run("yt-dlp", &args)?;
    for _ in 0..2 {
        if o.status.success() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_secs(2));
        o = run("yt-dlp", &args)?;
    }
    let printed = String::from_utf8_lossy(&o.stdout).lines().map(str::trim).filter(|l| !l.is_empty()).next_back().map(PathBuf::from);
    match printed.filter(|p| p.exists()) {
        Some(p) => Ok(p),
        None => {
            let err = String::from_utf8_lossy(&o.stderr);
            let err = err.lines().filter(|l| l.contains("ERROR")).next_back().unwrap_or(err.trim());
            bail!("yt-dlp không tải được: {}", err.chars().take(300).collect::<String>())
        }
    }
}

/// Mốc đổi cảnh (giây) — quét ở độ phân giải thấp
pub fn scene_times(path: &Path, threshold: f64) -> Result<Vec<f64>> {
    let p = path.to_string_lossy();
    let vf = format!("scale=320:-2,select='gt(scene,{threshold:.2})',metadata=print:file=-");
    let o = run("ffmpeg", &["-hide_banner", "-nostats", "-loglevel", "error", "-i", &p, "-an", "-sn", "-dn", "-vf", &vf, "-f", "null", "-"])?;
    Ok(parse_pts(&String::from_utf8_lossy(&o.stdout)))
}
fn parse_pts(s: &str) -> Vec<f64> {
    s.lines().filter_map(|l| l.split("pts_time:").nth(1)).filter_map(|t| t.split_whitespace().next()?.parse().ok()).collect()
}

/// Chọn mốc lấy khung: đều đặn mỗi `every` giây + ngay sau mỗi lần đổi cảnh, bỏ mốc quá sát, tối đa `max`
pub fn pick_times(duration: f64, every: f64, scenes: &[f64], max: usize) -> Vec<f64> {
    let d = duration.max(0.1);
    let every = every.max(0.25);
    let end = (d - 0.05).max(0.0);
    let mut t: Vec<(f64, bool)> = Vec::new();
    let mut k = 0.0;
    while k * every + every / 2.0 < d && t.len() < 10_000 {
        t.push((k * every + every / 2.0, false));
        k += 1.0;
    }
    if t.is_empty() {
        t.push((d / 2.0, false));
    }
    t.extend(scenes.iter().map(|s| ((s + 0.15).min(end), true)));
    t.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    let gap = (every * 0.4).max(0.5).min(every);
    let mut out: Vec<(f64, bool)> = Vec::new();
    for x in t {
        match out.last_mut() {
            Some(last) if x.0 - last.0 < gap => {
                if x.1 && !last.1 {
                    *last = x; // ưu tiên khung ngay sau đổi cảnh
                }
            }
            _ => out.push(x),
        }
    }
    let mut v: Vec<f64> = out.into_iter().map(|x| x.0.clamp(0.0, end)).collect();
    if v.len() > max && max > 0 {
        let n = v.len();
        v = (0..max).map(|i| v[i * n / max + (n / max) / 2]).collect();
    }
    v
}

pub fn mmss(t: f64) -> String {
    let s = t.max(0.0);
    let m = (s / 60.0).floor() as u64;
    let r = s - m as f64 * 60.0;
    if m >= 60 {
        format!("{}:{:02}:{:04.1}", m / 60, m % 60, r)
    } else {
        format!("{m:02}:{r:04.1}")
    }
}

pub struct FramesOpt {
    pub every: Option<f64>,
    pub scenes: Option<bool>,
    pub max: usize,
    pub keep_video: bool,
}

pub struct FramesOut {
    pub dir: PathBuf,
    pub probe: Probe,
    pub frames: Vec<(f64, PathBuf)>,
    pub sheets: Vec<PathBuf>,
    pub scene_cuts: usize,
    pub kept_video: Option<PathBuf>,
}

fn stamp() -> String {
    chrono::Local::now().format("%Y%m%d-%H%M%S").to_string()
}

/// Lệnh `video-frames`
pub fn video_frames(path: Option<&str>, url: Option<&str>, opt: &FramesOpt) -> Result<FramesOut> {
    let id = stamp();
    let tmp = agentbot::paths::state().join("media-tmp").join(&id);
    let res = (|| {
        let src = match (path, url) {
            (Some(p), _) if !p.trim().is_empty() => {
                let p = PathBuf::from(p.trim().trim_matches('"'));
                if !p.exists() {
                    bail!("không thấy file {}", p.display());
                }
                p
            }
            (_, Some(u)) if !u.trim().is_empty() => fetch(u.trim(), &tmp, false)?,
            _ => bail!("cần --path <file> hoặc --url <link>"),
        };
        frames_from(&src, &id, opt, src.starts_with(&tmp))
    })();
    let _ = std::fs::remove_dir_all(&tmp);
    res
}

fn frames_from(src: &Path, id: &str, opt: &FramesOpt, downloaded: bool) -> Result<FramesOut> {
    let pr = probe(src)?;
    if !pr.has_video {
        bail!("file không có hình (chỉ có tiếng?)");
    }
    let d = pr.duration.max(0.1);
    let max = opt.max.clamp(1, 90);
    let every = opt.every.unwrap_or_else(|| (d / max as f64).max(if d <= 60.0 { 2.0 } else { 1.0 }));
    let use_scenes = opt.scenes.unwrap_or(d <= 1200.0);
    let cuts = if use_scenes { scene_times(src, 0.30).unwrap_or_default() } else { vec![] };
    let times = pick_times(d, every, &cuts, max);

    let dir = agentbot::paths::root().join("files").join("video").join(id);
    let fdir = dir.join("frames");
    let tdir = dir.join("thumb");
    std::fs::create_dir_all(&fdir)?;
    std::fs::create_dir_all(&tdir)?;
    let s = src.to_string_lossy();
    let font = r"C\:/Windows/Fonts/consola.ttf";
    // ô lưới theo hướng video: ngang 480x270, dọc 270x480
    let (cw, ch) = if pr.height > pr.width { (270, 480) } else { (480, 270) };
    let mut frames = Vec::new();
    for (i, t) in times.iter().enumerate() {
        let label = mmss(*t).replace(':', "\\:");
        let name = format!("f{:03}_{}.jpg", i + 1, mmss(*t).replace([':', '.'], "-"));
        let fp = fdir.join(&name);
        let tp = tdir.join(format!("t{:03}.jpg", i + 1));
        let ts = format!("{t:.3}");
        // khung lớn (tối đa 1280 ngang) để nhìn chi tiết + ảnh nhỏ có mốc giờ cho contact sheet
        let fc = format!(
            "[0:v]scale='min(1280,iw)':-2,split=2[a][b];[b]scale={cw}:{ch}:force_original_aspect_ratio=decrease,pad={cw}:{ch}:(ow-iw)/2:(oh-ih)/2:color=0x101010,drawtext=fontfile='{font}':text='{label}':fontsize=20:fontcolor=white:box=1:boxcolor=black@0.65:boxborderw=5:x=6:y=6[c]"
        );
        let o = run("ffmpeg", &["-hide_banner", "-loglevel", "error", "-y", "-ss", &ts, "-i", &s, "-filter_complex", &fc, "-map", "[a]", "-frames:v", "1", "-q:v", "3", &fp.to_string_lossy(), "-map", "[c]", "-frames:v", "1", "-q:v", "4", &tp.to_string_lossy()])?;
        if o.status.success() && fp.exists() && tp.exists() {
            frames.push((*t, fp));
        } else {
            let _ = std::fs::remove_file(&fp);
            let _ = std::fs::remove_file(&tp);
        }
    }
    if frames.is_empty() {
        bail!("không cắt được khung nào từ video");
    }
    // đánh số lại ảnh nhỏ cho liền mạch rồi ghép lưới 3x3
    let mut thumbs: Vec<PathBuf> = std::fs::read_dir(&tdir)?.flatten().map(|e| e.path()).collect();
    thumbs.sort();
    for (i, p) in thumbs.iter().enumerate() {
        std::fs::rename(p, tdir.join(format!("s{:03}.jpg", i + 1)))?;
    }
    let pat = tdir.join("s%03d.jpg");
    let sheet_pat = dir.join("sheet_%02d.jpg");
    let o = run("ffmpeg", &["-hide_banner", "-loglevel", "error", "-y", "-start_number", "1", "-i", &pat.to_string_lossy(), "-vf", if pr.height > pr.width { "tile=4x2:padding=6:margin=6:color=0x202020" } else { "tile=3x3:padding=6:margin=6:color=0x202020" }, "-q:v", "3", &sheet_pat.to_string_lossy()])?;
    if !o.status.success() {
        bail!("không ghép được contact sheet: {}", String::from_utf8_lossy(&o.stderr).trim());
    }
    let _ = std::fs::remove_dir_all(&tdir);
    let mut sheets: Vec<PathBuf> = std::fs::read_dir(&dir)?.flatten().map(|e| e.path()).filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("sheet_"))).collect();
    sheets.sort();
    let kept_video = if opt.keep_video && downloaded {
        let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("mp4");
        let dst = dir.join(format!("video.{ext}"));
        std::fs::rename(src, &dst).or_else(|_| std::fs::copy(src, &dst).map(|_| ()))?;
        Some(dst)
    } else {
        None
    };
    let mut info = format!(
        "Nguồn: {}\nThời lượng: {} ({:.1}s) · {}x{} · {:.1} fps · {} · tiếng: {}\nĐổi cảnh phát hiện: {}\nKhung: {}\n",
        src.display(),
        mmss(d),
        d,
        pr.width,
        pr.height,
        pr.fps,
        pr.vcodec,
        if pr.has_audio { "có" } else { "không" },
        cuts.len(),
        frames.len()
    );
    for (t, p) in &frames {
        info.push_str(&format!("{}  {}\n", mmss(*t), p.file_name().unwrap().to_string_lossy()));
    }
    std::fs::write(dir.join("info.txt"), info)?;
    Ok(FramesOut { dir, probe: pr, frames, sheets, scene_cuts: cuts.len(), kept_video })
}

// ───────────── Chuẩn bị tệp cho Gemini web (t110, online) ─────────────

pub struct Prepared {
    pub file: PathBuf,
    pub tmp: PathBuf,
    pub source: String,
    pub probe: Probe,
    pub note: Vec<String>,
}

fn parse_time(s: &str) -> Result<f64> {
    let s = s.trim();
    let parts: Vec<&str> = s.split(':').collect();
    let mut t = 0.0;
    for p in &parts {
        t = t * 60.0 + p.trim().parse::<f64>().map_err(|_| anyhow::anyhow!("mốc giờ sai: {s} (dạng mm:ss hoặc hh:mm:ss)"))?;
    }
    if parts.len() > 3 || t < 0.0 {
        bail!("mốc giờ sai: {s}");
    }
    Ok(t)
}

fn ff(args: &[&str]) -> Result<()> {
    let o = run("ffmpeg", args)?;
    if !o.status.success() {
        bail!("ffmpeg lỗi: {}", String::from_utf8_lossy(&o.stderr).lines().last().unwrap_or("").trim());
    }
    Ok(())
}

/// Tải/cắt/chuyển tệp để đưa lên Gemini. `audio` = nghe âm thanh (đổi sang mp4 nền đen vì Gemini web chỉ nhận ảnh/video)
pub fn prepare_for_gemini(path: Option<&str>, url: Option<&str>, audio: bool, from: Option<&str>, to: Option<&str>) -> Result<Prepared> {
    let tmp = agentbot::paths::state().join("media-tmp").join(format!("g{}", stamp()));
    std::fs::create_dir_all(&tmp)?;
    let r = (|| {
        let (src, source) = match (path, url) {
            (Some(p), _) if !p.trim().is_empty() => {
                let p = PathBuf::from(p.trim().trim_matches('"'));
                if !p.is_file() {
                    bail!("không thấy file {}", p.display());
                }
                let s = p.display().to_string();
                (p, s)
            }
            (_, Some(u)) if !u.trim().is_empty() => (fetch(u.trim(), &tmp, audio)?, u.trim().to_string()),
            _ => bail!("cần --path <file> hoặc --url <link>"),
        };
        let mut pr = probe(&src)?;
        let mut note = vec![];
        let mut cur = src.clone();
        // cắt đoạn
        let a = from.map(parse_time).transpose()?;
        let b = to.map(parse_time).transpose()?;
        if a.is_some() || b.is_some() {
            let s0 = a.unwrap_or(0.0);
            let s1 = b.unwrap_or(pr.duration).min(pr.duration.max(0.1));
            if s1 <= s0 {
                bail!("--to phải sau --from");
            }
            let out = tmp.join(format!("doan.{}", cur.extension().and_then(|e| e.to_str()).unwrap_or("mp4")));
            let (ss, tt) = (format!("{s0:.2}"), format!("{:.2}", s1 - s0));
            ff(&["-hide_banner", "-loglevel", "error", "-y", "-ss", &ss, "-i", &cur.to_string_lossy(), "-t", &tt, "-c", "copy", "-avoid_negative_ts", "make_zero", &out.to_string_lossy()])?;
            note.push(format!("chỉ đoạn {} → {} (mốc trong câu trả lời tính từ {})", mmss(s0), mmss(s1), mmss(s0)));
            cur = out;
            pr = probe(&cur)?;
        }
        if audio || !pr.has_video {
            if !pr.has_audio {
                bail!("tệp không có tiếng");
            }
            let out = tmp.join("am-thanh.mp4");
            ff(&["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "color=c=black:s=640x360:r=1", "-i", &cur.to_string_lossy(), "-map", "0:v", "-map", "1:a", "-shortest", "-c:v", "libx264", "-tune", "stillimage", "-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "192k", &out.to_string_lossy()])?;
            note.push("âm thanh được ghép nền đen thành mp4 để Gemini nhận".into());
            cur = out;
        } else {
            let size = std::fs::metadata(&cur)?.len();
            let ext = cur.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            if size > 300 * 1048576 || pr.height.min(pr.width) > 1080 || !["mp4", "mov", "webm", "mpeg", "mpg", "avi", "wmv", "3gp", "flv"].contains(&ext.as_str()) {
                let out = tmp.join("nho.mp4");
                ff(&["-hide_banner", "-loglevel", "error", "-y", "-i", &cur.to_string_lossy(), "-vf", "scale='if(gt(iw,ih),-2,min(720,iw))':'if(gt(iw,ih),min(720,ih),-2)'", "-c:v", "libx264", "-preset", "veryfast", "-crf", "28", "-c:a", "aac", "-b:a", "128k", &out.to_string_lossy()])?;
                note.push(format!("video {} được nén xuống 720p để tải lên nhanh", human_mb(size)));
                cur = out;
            }
        }
        if std::fs::metadata(&cur)?.len() > agentbot::gemmedia::MAX_BYTES {
            bail!("tệp vẫn quá 2 GB sau khi nén — hỏi theo từng đoạn bằng --from/--to");
        }
        Ok(Prepared { file: cur, tmp: tmp.clone(), source, probe: pr, note })
    })();
    if r.is_err() {
        let _ = std::fs::remove_dir_all(&tmp);
    }
    r
}

// ───────────── Tự dọn khung video cũ (lệnh anh 19/12 18:49) ─────────────
// Mỗi ngày (từ 9h) tìm files\video\<id> cũ hơn 3 ngày → nhắn anh trước → 1 tiếng sau chuyển vào Thùng rác.
// Bỏ qua thư mục có video giữ lại (--keep-video) hoặc cờ giữ (.giu, lệnh `video-frames keep`).

const CLEAN_DAYS: u64 = 3;
const CLEAN_WAIT_SECS: i64 = 3600;
const KEEP_FLAG: &str = ".giu";

pub fn video_root() -> PathBuf {
    agentbot::paths::root().join("files").join("video")
}

fn dir_size(p: &Path) -> u64 {
    std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| {
        let q = e.path();
        if q.is_dir() { dir_size(&q) } else { e.metadata().map(|m| m.len()).unwrap_or(0) }
    }).sum()
}

/// thời điểm tạo thư mục: theo tên yyyymmdd-HHMMSS, không đọc được thì theo giờ sửa
fn dir_time(p: &Path) -> Option<chrono::NaiveDateTime> {
    let name = p.file_name()?.to_str()?;
    chrono::NaiveDateTime::parse_from_str(name, "%Y%m%d-%H%M%S").ok().or_else(|| {
        let t: chrono::DateTime<chrono::Local> = std::fs::metadata(p).ok()?.modified().ok()?.into();
        Some(t.naive_local())
    })
}

fn kept(p: &Path) -> bool {
    p.join(KEEP_FLAG).exists() || std::fs::read_dir(p).into_iter().flatten().flatten().any(|e| e.file_name().to_str().is_some_and(|n| n.starts_with("video.")))
}

#[derive(Debug, Clone)]
pub struct OldDir {
    pub path: PathBuf,
    pub bytes: u64,
    pub at: chrono::NaiveDateTime,
}

/// Thư mục khung video cũ hơn 3 ngày, chưa được giữ
pub fn clean_plan() -> Vec<OldDir> {
    let cutoff = chrono::Local::now().naive_local() - chrono::Duration::days(CLEAN_DAYS as i64);
    let mut v: Vec<OldDir> = std::fs::read_dir(video_root())
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir() && !kept(p))
        .filter_map(|p| {
            let at = dir_time(&p)?;
            (at < cutoff).then(|| OldDir { bytes: dir_size(&p), path: p, at })
        })
        .collect();
    v.sort_by_key(|d| d.at);
    v
}

pub fn human_mb(b: u64) -> String {
    let mb = b as f64 / 1048576.0;
    if mb >= 1024.0 { format!("{:.1} GB", mb / 1024.0) } else if mb >= 10.0 { format!("{mb:.0} MB") } else { format!("{mb:.1} MB") }
}

/// Câu báo anh trước khi dọn (chữ thường, không Markdown)
pub fn clean_notice(v: &[OldDir]) -> String {
    let total: u64 = v.iter().map(|d| d.bytes).sum();
    let a = v.first().map(|d| d.at.format("%d/%m").to_string()).unwrap_or_default();
    let b = v.last().map(|d| d.at.format("%d/%m").to_string()).unwrap_or_default();
    let range = if a == b { format!("ngày {a}") } else { format!("từ {a} đến {b}") };
    format!(
        "em sắp dọn ảnh khung hình của {} video cũ hơn {CLEAN_DAYS} ngày ({}, {range}), chuyển vào Thùng rác sau 1 tiếng, anh muốn giữ cái nào thì nhắn em",
        v.len(),
        human_mb(total)
    )
}

#[derive(serde::Serialize, serde::Deserialize, Default)]
struct CleanState {
    /// ngày đã kiểm (yyyy-mm-dd)
    #[serde(default)]
    checked: String,
    /// lúc đã báo anh (unix giây), 0 = không có đợt chờ
    #[serde(default)]
    warned_at: i64,
    /// tên thư mục đã báo
    #[serde(default)]
    dirs: Vec<String>,
}

fn clean_state_path() -> PathBuf {
    agentbot::paths::state().join("video-clean.json")
}
fn clean_load() -> CleanState {
    std::fs::read_to_string(clean_state_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}
fn clean_save(s: &CleanState) {
    let _ = agentbot::paths::write_atomic(&clean_state_path(), serde_json::to_string_pretty(s).unwrap_or_default().as_bytes());
}

/// Đánh dấu giữ: tên thư mục (yyyymmdd-HHMMSS) hoặc "all" = mọi thư mục đang chờ dọn
pub fn keep(target: &str) -> Result<Vec<String>> {
    let t = target.trim();
    let names: Vec<String> = if t.eq_ignore_ascii_case("all") || t == "tat-ca" {
        let mut n = clean_load().dirs;
        n.extend(clean_plan().into_iter().filter_map(|d| d.path.file_name()?.to_str().map(String::from)));
        n.sort();
        n.dedup();
        n
    } else {
        vec![t.to_string()]
    };
    let mut done = vec![];
    for n in names {
        if n.is_empty() || n.contains(['/', '\\']) || n.contains("..") {
            bail!("tên thư mục không hợp lệ: {n}");
        }
        let p = video_root().join(&n);
        if !p.is_dir() {
            if t.eq_ignore_ascii_case("all") { continue; }
            bail!("không thấy {}", p.display());
        }
        std::fs::write(p.join(KEEP_FLAG), "anh bảo giữ\n")?;
        done.push(n);
    }
    Ok(done)
}

/// Chuyển các thư mục đã báo vào Thùng rác (chỉ cái vẫn còn cũ và chưa được giữ). Trả về (số, dung lượng)
fn clean_execute(names: &[String]) -> (usize, u64) {
    let still: Vec<OldDir> = clean_plan().into_iter().filter(|d| d.path.file_name().and_then(|n| n.to_str()).is_some_and(|n| names.iter().any(|x| x == n))).collect();
    let (mut n, mut b) = (0, 0);
    for d in still {
        match agentbot::recycle::to_recycle_bin(&d.path) {
            Ok(()) => {
                n += 1;
                b += d.bytes;
                agentbot::paths::log_line("security.log", &format!("dọn khung video cũ → Thùng rác: {} ({})", d.path.display(), human_mb(d.bytes)));
            }
            Err(e) => agentbot::paths::log_line("security.log", &format!("dọn khung video lỗi {}: {e}", d.path.display())),
        }
    }
    (n, b)
}

/// Gọi định kỳ từ DCB (mỗi 10 phút)
pub fn clean_tick() {
    let now = chrono::Local::now();
    let mut st = clean_load();
    if st.warned_at > 0 {
        if now.timestamp() - st.warned_at >= CLEAN_WAIT_SECS {
            let (n, b) = clean_execute(&st.dirs);
            agentbot::paths::log_line("agentbot.log", &format!("dọn khung video cũ: {n} thư mục ({}) vào Thùng rác", human_mb(b)));
            st.warned_at = 0;
            st.dirs.clear();
            clean_save(&st);
        }
        return;
    }
    let today = now.format("%Y-%m-%d").to_string();
    if st.checked == today || now.format("%H").to_string().parse::<u32>().unwrap_or(0) < 9 {
        return;
    }
    st.checked = today;
    let plan = clean_plan();
    if !plan.is_empty() {
        agentbot::busy::notify_owner(&clean_notice(&plan));
        st.warned_at = now.timestamp();
        st.dirs = plan.iter().filter_map(|d| d.path.file_name()?.to_str().map(String::from)).collect();
        agentbot::paths::log_line("agentbot.log", &format!("dọn khung video: đã báo anh {} thư mục, chờ 1 tiếng", st.dirs.len()));
    }
    clean_save(&st);
}

/// Lệnh `video-frames clean [--dry-run]`: xem trước / dọn ngay (vẫn vào Thùng rác)
pub fn clean_cli(dry_run: bool) -> Result<String> {
    let plan = clean_plan();
    if plan.is_empty() {
        return Ok("Không có thư mục khung video nào cũ hơn 3 ngày cần dọn.\n".into());
    }
    let mut o = String::new();
    let st = clean_load();
    if st.warned_at > 0 {
        let left = (CLEAN_WAIT_SECS - (chrono::Local::now().timestamp() - st.warned_at)).max(0);
        o.push_str(&format!("Đang chờ dọn {} thư mục (đã báo anh, còn {} phút).\n", st.dirs.len(), left / 60));
    }
    o.push_str(&format!("{}:\n", if dry_run { "Sẽ dọn (xem trước, chưa làm gì)" } else { "Dọn ngay" }));
    for d in &plan {
        o.push_str(&format!("  {}  {}  {}\n", d.at.format("%d/%m %H:%M"), human_mb(d.bytes), d.path.display()));
    }
    o.push_str(&format!("Câu sẽ báo anh: {}\n", clean_notice(&plan)));
    if !dry_run {
        let names: Vec<String> = plan.iter().filter_map(|d| d.path.file_name()?.to_str().map(String::from)).collect();
        let (n, b) = clean_execute(&names);
        o.push_str(&format!("Đã chuyển {n} thư mục ({}) vào Thùng rác.\n", human_mb(b)));
    }
    Ok(o)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn direct_links() {
        assert!(is_direct("https://video-stal-26.dlmd.me/x/y/abc"));
        assert!(is_direct("https://x.com/a/b.MP4?x=1"));
        assert!(!is_direct("https://www.youtube.com/watch?v=abc"));
        assert!(!is_direct("https://www.facebook.com/reel/123"));
    }
    #[test]
    fn pts() {
        let s = "frame:0    pts:375     pts_time:12.5\nlavfi.scene_score=0.5\nframe:1 pts:9 pts_time:30.04\n";
        assert_eq!(parse_pts(s), vec![12.5, 30.04]);
    }
    #[test]
    fn times_regular_and_cuts() {
        let t = pick_times(10.0, 2.0, &[], 27);
        assert_eq!(t, vec![1.0, 3.0, 5.0, 7.0, 9.0]);
        // đổi cảnh ở 4.0 → khung 4.15 thay mốc đều 5.0? không (cách 0.85 > gap 0.8) → giữ cả hai
        let t = pick_times(10.0, 2.0, &[4.0], 27);
        assert!(t.contains(&4.15) && t.contains(&5.0));
        // đổi cảnh sát mốc đều → thay mốc đều
        let t = pick_times(10.0, 2.0, &[2.7], 27);
        assert!(t.contains(&2.85) && !t.contains(&3.0));
        // giới hạn số khung
        assert_eq!(pick_times(600.0, 1.0, &[], 27).len(), 27);
        // video rất ngắn
        assert_eq!(pick_times(0.4, 2.0, &[], 27).len(), 1);
    }
    #[test]
    fn notice_text() {
        let t = |s: &str| chrono::NaiveDateTime::parse_from_str(s, "%Y%m%d-%H%M%S").unwrap();
        let v = vec![
            OldDir { path: PathBuf::from("a"), bytes: 5 * 1048576, at: t("20261215-101010") },
            OldDir { path: PathBuf::from("b"), bytes: 7 * 1048576, at: t("20261216-080000") },
        ];
        assert_eq!(clean_notice(&v), "em sắp dọn ảnh khung hình của 2 video cũ hơn 3 ngày (12 MB, từ 15/12 đến 16/12), chuyển vào Thùng rác sau 1 tiếng, anh muốn giữ cái nào thì nhắn em");
        assert_eq!(human_mb(1536 * 1048576), "1.5 GB");
    }
    #[test]
    fn mmss_fmt() {
        assert_eq!(mmss(5.3), "00:05.3");
        assert_eq!(mmss(75.0), "01:15.0");
        assert_eq!(mmss(3725.0), "1:02:05.0");
    }
}
