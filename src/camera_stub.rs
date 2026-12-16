//! Webcam tren macOS / Linux: CHUA HO TRO (ban Windows dung Media Foundation, xem camera.rs).
//! Cung API voi camera.rs de phan con lai cua bot bien dich duoc; moi ham mo camera tra loi.
use anyhow::{bail, Result};

const NOT_YET: &str = "webcam hiện chỉ hỗ trợ trên Windows";

pub fn init_thread() -> Result<()> {
    Ok(())
}

pub struct Frame {
    pub w: u32,
    pub h: u32,
    /// BGRA, hang tren cung truoc
    pub bgra: Vec<u8>,
    /// thoi diem (100ns) camera gan cho khung
    pub ts: i64,
}

pub struct Cam {
    pub w: u32,
    pub h: u32,
    pub name: String,
    pub layout: &'static str,
    pub stride_seen: i32,
}

pub fn list() -> Result<Vec<String>> {
    Ok(vec![])
}

impl Cam {
    pub fn open(_prefer: &str) -> Result<Cam> {
        bail!(NOT_YET)
    }
    pub fn frame(&mut self) -> Result<Option<Frame>> {
        bail!(NOT_YET)
    }
}

/// Anh JPEG tu khung BGRA
pub fn save_jpeg(f: &Frame, path: &std::path::Path) -> Result<()> {
    let mut rgb = Vec::with_capacity((f.w * f.h * 3) as usize);
    for px in f.bgra.chunks_exact(4) {
        rgb.extend_from_slice(&[px[2], px[1], px[0]]);
    }
    let file = std::fs::File::create(path)?;
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(std::io::BufWriter::new(file), 88);
    enc.encode(&rgb, f.w, f.h, image::ExtendedColorType::Rgb8)?;
    Ok(())
}

pub struct Clip {
    pub frames: u32,
}

impl Clip {
    pub fn create(_path: &std::path::Path, _w: u32, _h: u32, _fps: u32) -> Result<Clip> {
        bail!(NOT_YET)
    }
    pub fn write(&mut self, _f: &Frame) -> Result<()> {
        bail!(NOT_YET)
    }
    pub fn finish(self) -> Result<()> {
        bail!(NOT_YET)
    }
}

pub fn first_frame_of(_path: &std::path::Path) -> Result<Frame> {
    bail!(NOT_YET)
}
