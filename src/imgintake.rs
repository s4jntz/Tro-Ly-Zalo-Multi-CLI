//! t061 — Anh anh gui qua Zalo (tin rieng): tai ban goc lon nhat vao files\anh-tam\<viec>\, gom nhieu anh +
//! loi yeu cau (chu / tin thoai, gui truoc hoac sau trong vong 2 phut) thanh 1 viec roi moi chuyen cho Primary.
use crate::gemimage::{anh_tam, new_job_id};
use crate::zalo::listener::ZMsg;
use anyhow::{bail, Result};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Anh va yeu cau toi roi nhau trong khoang nay thi ghep thanh 1 viec
pub const MERGE: Duration = Duration::from_secs(120);

pub struct Item {
    pub path: Option<PathBuf>,
    pub url: String,
    pub dims: Option<(u32, u32)>,
    pub err: String,
}

pub struct Album {
    pub job: String,
    pub items: Vec<Item>,
    pub captions: Vec<String>,
    /// anh dang tai
    pub pending: usize,
    pub last_at: Instant,
    /// loi yeu cau toi SAU anh (da ghep vao viec nay)
    pub texts: Vec<String>,
    /// loi yeu cau anh gui TRUOC anh (da chuyen Primary rieng): (gio, noi dung)
    pub earlier: Option<(String, String)>,
    /// tin Zalo dung lam goc (tha reaction / trich dan)
    pub base: Option<ZMsg>,
}

pub static ALBUM: Mutex<Option<Album>> = Mutex::new(None);
/// Tin chu gan nhat cua anh (de ghep khi anh gui yeu cau truoc roi moi gui anh)
static LAST_TEXT: Mutex<Option<(Instant, String, String)>> = Mutex::new(None);

pub fn note_text(text: &str) {
    *LAST_TEXT.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), chrono::Local::now().format("%H:%M").to_string(), text.chars().take(1500).collect()));
}

/// Anh moi toi: giu cho trong viec (tao viec neu chua co). Tra (ma viec, so thu tu anh).
pub fn begin(z: &ZMsg, caption: &str) -> (String, usize) {
    let mut g = ALBUM.lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    let a = g.get_or_insert_with(|| {
        let earlier = LAST_TEXT.lock().unwrap_or_else(|e| e.into_inner()).as_ref().filter(|t| t.0.elapsed() < MERGE).map(|t| (t.1.clone(), t.2.clone()));
        let mut job = new_job_id();
        while anh_tam().join(&job).exists() {
            job.push('b');
        }
        Album { job, items: vec![], captions: vec![], pending: 0, last_at: now, texts: vec![], earlier, base: None }
    });
    a.pending += 1;
    a.last_at = now;
    if !caption.trim().is_empty() {
        a.captions.push(caption.trim().chars().take(1000).collect());
    }
    if a.base.is_none() {
        a.base = Some(z.clone());
    }
    a.items.push(Item { path: None, url: String::new(), dims: None, err: "đang tải".into() });
    (a.job.clone(), a.items.len())
}

/// Tai xong (hoac loi) anh thu `idx` (1-based)
pub fn finish(job: &str, idx: usize, it: Item) {
    let mut g = ALBUM.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(a) = g.as_mut().filter(|a| a.job == job) {
        if let Some(slot) = idx.checked_sub(1).and_then(|i| a.items.get_mut(i)) {
            *slot = it;
        }
        a.pending = a.pending.saturating_sub(1);
        a.last_at = Instant::now();
    }
}

/// Tin chu / thoai cua anh: neu dang co viec anh mo (trong 2 phut) thi ghep vao, tra true
pub fn take_text(z: &ZMsg, text: &str) -> bool {
    let mut g = ALBUM.lock().unwrap_or_else(|e| e.into_inner());
    match g.as_mut() {
        Some(a) if a.pending > 0 || a.last_at.elapsed() < MERGE => {
            a.texts.push(text.chars().take(3000).collect());
            a.base = Some(z.clone());
            a.last_at = Instant::now();
            true
        }
        _ => false,
    }
}

/// Du dieu kien chuyen Primary chua: het anh dang tai va yen lang du lau
pub fn ready(a: &Album, now: Instant) -> bool {
    if a.pending > 0 {
        // tai qua 5 phut chua xong: van chuyen (anh nao chua tai duoc thi gui link)
        return now.duration_since(a.last_at) > Duration::from_secs(300);
    }
    let quiet = now.duration_since(a.last_at);
    if !a.texts.is_empty() {
        quiet >= Duration::from_secs(3)
    } else if !a.captions.is_empty() || a.earlier.is_some() {
        quiet >= Duration::from_secs(6)
    } else {
        quiet >= MERGE
    }
}

/// Lay viec da du dieu kien ra khoi hang cho
pub fn take_ready() -> Option<Album> {
    let mut g = ALBUM.lock().unwrap_or_else(|e| e.into_inner());
    if g.as_ref().is_some_and(|a| ready(a, Instant::now())) {
        return g.take();
    }
    None
}

/// Noi dung chuyen Primary
pub fn compose(a: &Album) -> String {
    let dir = anh_tam().join(&a.job);
    let mut s = format!("[Ảnh anh gửi] {} ảnh — việc {} (thư mục {})\n", a.items.len(), a.job, dir.display());
    for (i, it) in a.items.iter().enumerate() {
        match (&it.path, it.dims) {
            (Some(p), Some((w, h))) => s.push_str(&format!("{}. {} ({w}x{h})\n", i + 1, p.display())),
            (Some(p), None) => s.push_str(&format!("{}. {}\n", i + 1, p.display())),
            (None, _) => s.push_str(&format!("{}. (chưa tải được: {}) {}\n", i + 1, it.err, it.url)),
        }
    }
    if !a.captions.is_empty() {
        s.push_str(&format!("Chú thích: {}\n", a.captions.join(" | ")));
    }
    for t in &a.texts {
        s.push_str(&format!("Yêu cầu của anh: {t}\n"));
    }
    if let Some((at, t)) = &a.earlier {
        s.push_str(&format!("Tin anh gửi ngay trước đó ({at}): \"{t}\"\n"));
    }
    if a.texts.is_empty() && a.captions.is_empty() && a.earlier.is_none() {
        s.push_str("(Anh chưa nói cần làm gì với ảnh)\n");
    }
    s.trim_end().to_string()
}

fn http() -> &'static reqwest::Client {
    static C: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    C.get_or_init(|| reqwest::Client::builder().connect_timeout(Duration::from_secs(15)).timeout(Duration::from_secs(120)).build().expect("http client"))
}

/// Tai 1 anh ve thu muc viec (thu 2 lan). Ten: anh-N.<duoi that>
pub async fn download(url: &str, job: &str, idx: usize, name_hint: &str) -> Result<(PathBuf, Option<(u32, u32)>)> {
    let dir = anh_tam().join(job);
    std::fs::create_dir_all(&dir)?;
    let mut last = String::new();
    for k in 0..2 {
        if k > 0 {
            tokio::time::sleep(Duration::from_secs(3)).await;
        }
        match fetch(url).await {
            Ok(bytes) => return save(&dir, idx, name_hint, &bytes),
            Err(e) => last = e.to_string(),
        }
    }
    bail!("{last}")
}

async fn fetch(url: &str) -> Result<Vec<u8>> {
    let r = http().get(url).send().await?;
    if !r.status().is_success() {
        bail!("Zalo trả {}", r.status());
    }
    const MAX: usize = 60 * 1024 * 1024;
    if r.content_length().is_some_and(|n| n > MAX as u64) {
        bail!("ảnh quá 60MB");
    }
    // T142 A10d: dem trong luc doc (may chu khong bao do dai / bao sai van khong vuot 60MB)
    let mut r = r;
    let mut b: Vec<u8> = Vec::new();
    while let Some(c) = r.chunk().await? {
        if b.len() + c.len() > MAX {
            bail!("ảnh quá 60MB");
        }
        b.extend_from_slice(&c);
    }
    if b.len() < 200 {
        bail!("file rỗng");
    }
    Ok(b)
}

fn save(dir: &Path, idx: usize, name_hint: &str, bytes: &[u8]) -> Result<(PathBuf, Option<(u32, u32)>)> {
    let ext = match image::guess_format(bytes) {
        Ok(image::ImageFormat::Png) => "png".to_string(),
        Ok(image::ImageFormat::Jpeg) => "jpg".into(),
        Ok(image::ImageFormat::WebP) => "webp".into(),
        Ok(image::ImageFormat::Bmp) => "bmp".into(),
        _ => {
            // HEIC... giu duoi cua ten file anh gui
            let e = name_hint.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
            if ["heic", "jpg", "jpeg", "png", "webp"].contains(&e.as_str()) { e } else { bail!("không phải ảnh") }
        }
    };
    let p = dir.join(format!("anh-{idx}.{ext}"));
    crate::paths::write_atomic(&p, bytes)?;
    let dims = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok().and_then(|r| r.into_dimensions().ok());
    Ok((p, dims))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn album() -> Album {
        Album { job: "j".into(), items: vec![], captions: vec![], pending: 0, last_at: Instant::now(), texts: vec![], earlier: None, base: None }
    }
    #[test]
    fn flush_rules() {
        let now = Instant::now();
        let mut a = album();
        a.last_at = now - Duration::from_secs(10);
        assert!(!ready(&a, now), "chi co anh: cho 2 phut");
        a.last_at = now - Duration::from_secs(121);
        assert!(ready(&a, now));
        let mut a = album();
        a.captions.push("xoá phông".into());
        a.last_at = now - Duration::from_secs(7);
        assert!(ready(&a, now));
        a.pending = 1;
        assert!(!ready(&a, now), "dang tai thi cho");
        let mut a = album();
        a.texts.push("sửa giúp anh".into());
        a.last_at = now - Duration::from_secs(4);
        assert!(ready(&a, now));
    }
    #[test]
    fn compose_text() {
        let mut a = album();
        a.items.push(Item { path: Some(PathBuf::from(r"D:\x\anh-1.jpg")), url: String::new(), dims: Some((4000, 3000)), err: String::new() });
        a.items.push(Item { path: None, url: "https://z/a.jpg".into(), dims: None, err: "Zalo trả 404".into() });
        a.texts.push("xoá người phía sau".into());
        let s = compose(&a);
        assert!(s.contains("2 ảnh") && s.contains("anh-1.jpg (4000x3000)") && s.contains("chưa tải được: Zalo trả 404") && s.contains("Yêu cầu của anh: xoá người phía sau"));
        assert!(compose(&album()).contains("chưa nói cần làm gì"));
    }
    #[test]
    fn saves_by_real_format() {
        let d = std::env::temp_dir().join(format!("dcb-intake-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let mut png = vec![];
        image::RgbImage::new(30, 20).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let (p, dims) = save(&d, 1, "anh.jpg", &png).unwrap();
        assert!(p.ends_with("anh-1.png") && dims == Some((30, 20)));
        assert!(save(&d, 2, "x.txt", b"hello world, not an image at all, definitely not").is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
