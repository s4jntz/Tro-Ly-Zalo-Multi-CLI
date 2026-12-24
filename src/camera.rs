//! Webcam qua Media Foundation cua Windows (khong cai them gi, khong mo cua so nao).
//! `Cam`: doc khung hinh BGRA (tren xuong). `Clip`: ghi MP4 H.264. Chi dung tren 1 luong rieng (COM MTA).
use anyhow::{anyhow, bail, Result};
use windows::core::{GUID, PCWSTR, PWSTR};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, COINIT_MULTITHREADED};

const FIRST_VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

fn pack(a: u32, b: u32) -> u64 {
    ((a as u64) << 32) | b as u64
}

/// Goi 1 lan moi luong truoc khi dung camera
pub fn init_thread() -> Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        MFStartup(MF_VERSION, 0).map_err(|e| anyhow!("Media Foundation: {e}"))?;
    }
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
    reader: IMFSourceReader,
    pub w: u32,
    pub h: u32,
    stride: i32,
    pub name: String,
    /// cach doc khung (de kiem tra)
    pub layout: &'static str,
    pub stride_seen: i32,
}

unsafe fn devices() -> Result<Vec<(String, IMFActivate)>> {
    let mut attrs: Option<IMFAttributes> = None;
    MFCreateAttributes(&mut attrs, 1)?;
    let attrs = attrs.ok_or_else(|| anyhow!("MFCreateAttributes"))?;
    attrs.SetGUID(&MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID)?;
    let mut arr: *mut Option<IMFActivate> = std::ptr::null_mut();
    let mut n = 0u32;
    MFEnumDeviceSources(&attrs, &mut arr, &mut n)?;
    let mut out = vec![];
    for i in 0..n as usize {
        if let Some(a) = (*arr.add(i)).take() {
            let mut p = PWSTR::null();
            let mut len = 0u32;
            let name = if a.GetAllocatedString(&MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME, &mut p, &mut len).is_ok() {
                let s = p.to_string().unwrap_or_default();
                CoTaskMemFree(Some(p.0 as *const _));
                s
            } else {
                format!("camera {i}")
            };
            out.push((name, a));
        }
    }
    if !arr.is_null() {
        CoTaskMemFree(Some(arr as *const _));
    }
    Ok(out)
}

/// Ten cac webcam dang cam
pub fn list() -> Result<Vec<String>> {
    unsafe { Ok(devices()?.into_iter().map(|d| d.0).collect()) }
}

impl Cam {
    /// Mo webcam (ten chua `prefer`, khong co thi cai dau tien), chon do phan giai gan 1280x720 nhat
    pub fn open(prefer: &str) -> Result<Cam> {
        unsafe {
            let mut devs = devices()?;
            if devs.is_empty() {
                bail!("không thấy webcam nào");
            }
            let idx = devs.iter().position(|d| !prefer.is_empty() && d.0.to_lowercase().contains(&prefer.to_lowercase())).unwrap_or(0);
            let (name, act) = devs.swap_remove(idx);
            let source: IMFMediaSource = act.ActivateObject().map_err(|e| anyhow!("không mở được webcam {name} (có app khác đang dùng?): {e}"))?;
            let mut ra: Option<IMFAttributes> = None;
            MFCreateAttributes(&mut ra, 1)?;
            let ra = ra.ok_or_else(|| anyhow!("MFCreateAttributes"))?;
            ra.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;
            let reader = MFCreateSourceReaderFromMediaSource(&source, &ra)?;
            // chon kieu goc co kich thuoc gan 1280x720 nhat (uu tien >= 640 rong)
            let mut best: Option<(i64, IMFMediaType, u32, u32)> = None;
            for i in 0..200 {
                let Ok(t) = reader.GetNativeMediaType(FIRST_VIDEO, i) else { break };
                let Ok(fs) = t.GetUINT64(&MF_MT_FRAME_SIZE) else { continue };
                let (w, h) = ((fs >> 32) as u32, fs as u32);
                let score = (w as i64 - 1280).abs() + (h as i64 - 720).abs();
                if best.as_ref().is_none_or(|b| score < b.0) {
                    best = Some((score, t, w, h));
                }
            }
            let (_, native, w, h) = best.ok_or_else(|| anyhow!("webcam không báo kiểu hình nào"))?;
            reader.SetCurrentMediaType(FIRST_VIDEO, None, &native)?;
            let want = MFCreateMediaType()?;
            want.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            want.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
            want.SetUINT64(&MF_MT_FRAME_SIZE, pack(w, h))?;
            reader.SetCurrentMediaType(FIRST_VIDEO, None, &want).map_err(|e| anyhow!("webcam không đổi được sang RGB: {e}"))?;
            let cur = reader.GetCurrentMediaType(FIRST_VIDEO)?;
            // khong co thuoc tinh buoc: anh RGB mac dinh luu tu duoi len (theo tai lieu Media Foundation)
            let stride = cur.GetUINT32(&MF_MT_DEFAULT_STRIDE).map(|s| s as i32).unwrap_or(-(w as i32 * 4));
            Ok(Cam { reader, w, h, stride, name, layout: "", stride_seen: 0 })
        }
    }

    /// Doc 1 khung (cho toi khi camera gui). None = camera bao het luong / tick rong
    pub fn frame(&mut self) -> Result<Option<Frame>> {
        unsafe {
            let mut flags = 0u32;
            let mut ts = 0i64;
            let mut sample: Option<IMFSample> = None;
            self.reader.ReadSample(FIRST_VIDEO, 0, None, Some(&mut flags), Some(&mut ts), Some(&mut sample))?;
            if flags & (MF_SOURCE_READERF_ERROR.0 as u32 | MF_SOURCE_READERF_ENDOFSTREAM.0 as u32) != 0 {
                bail!("webcam ngừng gửi hình (rút cáp / app khác chiếm?)");
            }
            let Some(sample) = sample else { return Ok(None) };
            let buf = sample.ConvertToContiguousBuffer()?;
            let (w, h) = (self.w as usize, self.h as usize);
            let row = w * 4;
            // cach chuan: bo dem 2D cho biet hang tren cung + buoc (am = luu tu duoi len)
            let b2 = if sample.GetBufferCount().unwrap_or(0) == 1 { sample.GetBufferByIndex(0).ok().and_then(|b| windows::core::Interface::cast::<IMF2DBuffer>(&b).ok()) } else { None };
            if let Some(b2) = b2 {
                let mut scan0: *mut u8 = std::ptr::null_mut();
                let mut pitch = 0i32;
                if b2.Lock2D(&mut scan0, &mut pitch).is_ok() {
                    let mut out = vec![0u8; row * h];
                    if pitch.unsigned_abs() as usize >= row {
                        for y in 0..h {
                            let src = scan0.offset(y as isize * pitch as isize);
                            std::ptr::copy_nonoverlapping(src, out[y * row..].as_mut_ptr(), row);
                        }
                    }
                    let _ = b2.Unlock2D();
                    self.layout = if pitch < 0 { "2D dưới lên" } else { "2D trên xuống" };
                    return Ok(Some(Frame { w: self.w, h: self.h, bgra: out, ts }));
                }
            }
            let mut p: *mut u8 = std::ptr::null_mut();
            let mut len = 0u32;
            buf.Lock(&mut p, None, Some(&mut len))?;
            self.layout = if self.stride < 0 { "liền, dưới lên" } else { "liền, trên xuống" };
            self.stride_seen = self.stride;
            let mut out = vec![0u8; row * h];
            let src = std::slice::from_raw_parts(p, len as usize);
            let s = self.stride.unsigned_abs() as usize;
            if s >= row && src.len() >= s * h {
                for y in 0..h {
                    // stride am: anh luu tu duoi len
                    let sy = if self.stride < 0 { h - 1 - y } else { y };
                    out[y * row..(y + 1) * row].copy_from_slice(&src[sy * s..sy * s + row]);
                }
            }
            let _ = buf.Unlock();
            Ok(Some(Frame { w: self.w, h: self.h, bgra: out, ts }))
        }
    }
}

/// Anh JPEG tu khung BGRA
pub fn save_jpeg(f: &Frame, path: &std::path::Path) -> Result<()> {
    let mut rgb = Vec::with_capacity((f.w * f.h * 3) as usize);
    for px in f.bgra.as_chunks::<4>().0 {
        rgb.extend_from_slice(&[px[2], px[1], px[0]]);
    }
    let file = std::fs::File::create(path)?;
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(std::io::BufWriter::new(file), 88);
    enc.encode(&rgb, f.w, f.h, image::ExtendedColorType::Rgb8)?;
    Ok(())
}

/// Clip MP4 H.264
pub struct Clip {
    writer: IMFSinkWriter,
    stream: u32,
    t0: Option<i64>,
    last: i64,
    w: u32,
    h: u32,
    pub frames: u32,
}

unsafe fn video_type(sub: &GUID, w: u32, h: u32, fps: u32) -> Result<IMFMediaType> {
    let t = MFCreateMediaType()?;
    t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
    t.SetGUID(&MF_MT_SUBTYPE, sub)?;
    t.SetUINT64(&MF_MT_FRAME_SIZE, pack(w, h))?;
    t.SetUINT64(&MF_MT_FRAME_RATE, pack(fps, 1))?;
    t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack(1, 1))?;
    t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
    Ok(t)
}

impl Clip {
    pub fn create(path: &std::path::Path, w: u32, h: u32, fps: u32) -> Result<Clip> {
        unsafe {
            let wide: Vec<u16> = path.as_os_str().to_string_lossy().encode_utf16().chain([0]).collect();
            let mut a: Option<IMFAttributes> = None;
            MFCreateAttributes(&mut a, 1)?;
            let a = a.ok_or_else(|| anyhow!("MFCreateAttributes"))?;
            a.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
            let writer = MFCreateSinkWriterFromURL(PCWSTR(wide.as_ptr()), None, &a)?;
            let out = video_type(&MFVideoFormat_H264, w, h, fps)?;
            out.SetUINT32(&MF_MT_AVG_BITRATE, 2_500_000)?;
            let stream = writer.AddStream(&out)?;
            let inp = video_type(&MFVideoFormat_RGB32, w, h, fps)?;
            // du lieu dua vao la tren xuong
            inp.SetUINT32(&MF_MT_DEFAULT_STRIDE, w * 4)?;
            writer.SetInputMediaType(stream, &inp, None)?;
            writer.BeginWriting()?;
            Ok(Clip { writer, stream, t0: None, last: -1, w, h, frames: 0 })
        }
    }

    pub fn write(&mut self, f: &Frame) -> Result<()> {
        if f.w != self.w || f.h != self.h {
            return Ok(());
        }
        let t0 = *self.t0.get_or_insert(f.ts);
        let t = (f.ts - t0).max(self.last + 1);
        unsafe {
            let n = f.bgra.len() as u32;
            let buf = MFCreateMemoryBuffer(n)?;
            let mut p: *mut u8 = std::ptr::null_mut();
            buf.Lock(&mut p, None, None)?;
            std::ptr::copy_nonoverlapping(f.bgra.as_ptr(), p, n as usize);
            buf.Unlock()?;
            buf.SetCurrentLength(n)?;
            let s = MFCreateSample()?;
            s.AddBuffer(&buf)?;
            s.SetSampleTime(t)?;
            s.SetSampleDuration(333_333)?;
            self.writer.WriteSample(self.stream, &s)?;
        }
        self.last = t;
        self.frames += 1;
        Ok(())
    }

    pub fn finish(self) -> Result<()> {
        unsafe { self.writer.Finalize().map_err(|e| anyhow!("ghi clip lỗi: {e}")) }
    }
}

/// (kiem tra) doc khung dau cua 1 file video bang Media Foundation
pub fn first_frame_of(path: &std::path::Path) -> Result<Frame> {
    unsafe {
        let wide: Vec<u16> = path.as_os_str().to_string_lossy().encode_utf16().chain([0]).collect();
        let mut a: Option<IMFAttributes> = None;
        MFCreateAttributes(&mut a, 1)?;
        let a = a.ok_or_else(|| anyhow!("MFCreateAttributes"))?;
        a.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;
        let reader = MFCreateSourceReaderFromURL(PCWSTR(wide.as_ptr()), &a)?;
        let want = MFCreateMediaType()?;
        want.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        want.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
        reader.SetCurrentMediaType(FIRST_VIDEO, None, &want)?;
        let cur = reader.GetCurrentMediaType(FIRST_VIDEO)?;
        let fs = cur.GetUINT64(&MF_MT_FRAME_SIZE)?;
        let (w, h) = ((fs >> 32) as u32, fs as u32);
        let stride = cur.GetUINT32(&MF_MT_DEFAULT_STRIDE).map(|s| s as i32).unwrap_or(-(w as i32 * 4));
        let mut cam = Cam { reader, w, h, stride, name: String::new(), layout: "", stride_seen: 0 };
        for _ in 0..30 {
            if let Some(f) = cam.frame()? {
                return Ok(f);
            }
        }
        bail!("không đọc được khung nào")
    }
}
