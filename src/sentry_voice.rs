//! Giong canh bao khi canh phong (webcam) bao dong — anh chon 15/12/2026:
//! "May tinh se doc Voice: Co nguoi la xam nhap, de nghi ra khoi phong, toan bo hinh anh da duoc chup cho chu nhan".
//! - Cau doc duoc tao san (giong Gemini) luc bat canh phong, luu thanh WAV; bao dong la doc ngay, khong cho mang.
//! - Doc lap 3 lan (toi da 30 giay); may dang tat tieng thi tam bat tieng + to len, doc xong tra lai nhu cu.
//! - Toi thieu 1 phut moi doc lai. Tat ngay: nut tren HUD / cua so canh phong / `agentbot.exe sentry silence`,
//!   hoac tat canh phong.
//! - Thu (DCB_SENTRY_TEST / DCB_SENTRY_VOICE_DRY): chi ghi nhat ky, KHONG phat ra loa, khong doi am luong.
use anyhow::{anyhow, bail, Result};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const DEFAULT_TEXT: &str = "Có người lạ xâm nhập, đề nghị ra khỏi phòng, toàn bộ hình ảnh đã được chụp cho chủ nhân";
const REPEATS: u32 = 3;
const MAX_SECS: u64 = 30;
const MIN_GAP: Duration = Duration::from_secs(60);

static PREPARING: AtomicBool = AtomicBool::new(false);
static SPEAKING: AtomicBool = AtomicBool::new(false);
static LAST: Mutex<Option<Instant>> = Mutex::new(None);

fn dir() -> PathBuf {
    crate::paths::state()
}
fn wav() -> PathBuf {
    dir().join("sentry-voice.wav")
}
fn wav_txt() -> PathBuf {
    dir().join("sentry-voice.txt")
}
fn silence_file() -> PathBuf {
    dir().join("sentry-voice.silence")
}
/// Co khi dang doc (HUD / cua so canh phong hien nut TAT GIONG)
pub fn speaking_file() -> PathBuf {
    dir().join("sentry-voice.speaking")
}

fn dry() -> bool {
    std::env::var("DCB_SENTRY_TEST").is_ok() || std::env::var("DCB_SENTRY_VOICE_DRY").is_ok()
}

/// Cau se doc (cai dat; trong = cau mac dinh)
pub fn text(cfg: &crate::config::Config) -> String {
    let t = cfg.sentry_voice_text.trim();
    if t.is_empty() { DEFAULT_TEXT.to_string() } else { t.to_string() }
}

/// Dang doc that (file co moi duoc ghi trong 40 giay)
pub fn is_speaking() -> bool {
    std::fs::metadata(speaking_file()).and_then(|m| m.modified()).ok().is_some_and(|t| t.elapsed().is_ok_and(|e| e < Duration::from_secs(40)))
}

/// Tat giong ngay (bat ky tien trinh nao goi duoc: DCB doc file nay moi 0.1 giay)
pub fn silence(by: &str) -> bool {
    let was = is_speaking();
    let _ = std::fs::write(silence_file(), by.as_bytes());
    crate::paths::log_line("security.log", &format!("Canh phòng: tắt giọng cảnh báo bởi {by}{}", if was { "" } else { " (lúc đó không đọc)" }));
    was
}

fn ready(cfg: &crate::config::Config) -> bool {
    wav().is_file() && std::fs::read_to_string(wav_txt()).is_ok_and(|t| t == text(cfg))
}

/// Tao file doc (chan, toi da ~1 phut). Goi tu luong rieng.
pub fn prepare(cfg: &crate::config::Config) -> Result<()> {
    if ready(cfg) {
        return Ok(());
    }
    if cfg.voice_engine.trim() != "gemini" {
        bail!("chưa bật giọng Gemini (Cài đặt bot > Giọng nói)");
    }
    let t = text(cfg);
    let tmp = dir().join("sentry-voice.tmp.wav");
    let _ = std::fs::remove_file(&tmp);
    match crate::voice::live_tts(cfg, &t, &tmp, None, None) {
        Ok(r) => crate::paths::log_line("agentbot.log", &format!("Canh phòng: giọng cảnh báo đọc bằng {} (khớp chữ {:.0}%)", r.model, r.matched * 100.0)),
        Err(e) => {
            crate::paths::log_line("agentbot.log", &format!("Canh phòng: Live không đọc được câu cảnh báo ({}) — thử TTS", crate::voice::scrub(&format!("{e:#}"))));
            crate::voice::tts_wav_style(cfg, &t, &tmp, None, None)?;
        }
    }
    if std::fs::metadata(&tmp).map(|m| m.len()).unwrap_or(0) < 1000 {
        bail!("không tạo được âm thanh câu cảnh báo");
    }
    std::fs::rename(&tmp, wav())?;
    std::fs::write(wav_txt(), t.as_bytes())?;
    crate::paths::log_line("agentbot.log", &format!("Canh phòng: đã tạo sẵn giọng cảnh báo ({:.1} giây)", wav_secs(&std::fs::read(wav())?).unwrap_or(0.0)));
    Ok(())
}

/// Tao san o nen neu chua co (goi moi vai giay khi canh phong dang bat; nhe: chi kiem file)
pub fn prepare_bg() {
    let Ok(cfg) = crate::config::Config::load() else { return };
    if !cfg.sentry_voice || ready(&cfg) || cfg.voice_engine.trim() != "gemini" {
        return;
    }
    if PREPARING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        if let Err(e) = prepare(&cfg) {
            crate::paths::log_line("agentbot.log", &format!("Canh phòng: chưa tạo được giọng cảnh báo: {}", crate::voice::scrub(&format!("{e:#}"))));
            // loi (het luot Gemini...): 2 phut sau moi thu lai
            std::thread::sleep(Duration::from_secs(120));
        }
        PREPARING.store(false, Ordering::SeqCst);
    });
}

/// Mo ta file giong da tao (khong phat)
pub fn describe() -> Result<String> {
    let b = std::fs::read(wav())?;
    Ok(format!("file giọng cảnh báo: {} ({:.1} giây, {} KB)", wav().display(), wav_secs(&b).unwrap_or(0.0), b.len() / 1024))
}

/// Do dai file WAV (giay) tu header
fn wav_secs(b: &[u8]) -> Option<f32> {
    if b.len() < 12 || &b[0..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return None;
    }
    let (mut i, mut rate, mut data) = (12usize, 0u32, 0u32);
    while i + 8 <= b.len() {
        let id = &b[i..i + 4];
        let n = u32::from_le_bytes(b[i + 4..i + 8].try_into().ok()?) as usize;
        if id == b"fmt " && i + 20 <= b.len() {
            rate = u32::from_le_bytes(b[i + 16..i + 20].try_into().ok()?);
        }
        if id == b"data" {
            data = n.min(b.len().saturating_sub(i + 8)) as u32;
            break;
        }
        i += 8 + n + (n & 1);
    }
    (rate > 0 && data > 0).then(|| data as f32 / rate as f32)
}

/// Bao dong canh phong (webcam): doc canh bao o luong rieng
pub fn alarm() {
    let Ok(cfg) = crate::config::Config::load() else { return };
    if !cfg.sentry_voice {
        return;
    }
    {
        let mut l = LAST.lock().unwrap_or_else(|e| e.into_inner());
        if l.is_some_and(|t| t.elapsed() < MIN_GAP) || SPEAKING.load(Ordering::SeqCst) {
            return;
        }
        *l = Some(Instant::now());
    }
    std::thread::spawn(move || {
        if let Err(e) = speak(&cfg, REPEATS, true) {
            crate::paths::log_line("agentbot.log", &format!("Canh phòng: không đọc được giọng cảnh báo: {}", crate::voice::scrub(&format!("{e:#}"))));
        }
    });
}

/// Nghe thu (anh bam trong app): doc 1 lan, khong doi am luong
pub fn test_play() {
    let Ok(cfg) = crate::config::Config::load() else { return };
    if SPEAKING.load(Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        if let Err(e) = speak(&cfg, 1, false) {
            crate::paths::log_line("agentbot.log", &format!("Canh phòng: nghe thử giọng cảnh báo lỗi: {}", crate::voice::scrub(&format!("{e:#}"))));
        }
    });
}

fn speak(cfg: &crate::config::Config, times: u32, loud: bool) -> Result<()> {
    if SPEAKING.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    struct Done;
    impl Drop for Done {
        fn drop(&mut self) {
            SPEAKING.store(false, Ordering::SeqCst);
            let _ = std::fs::remove_file(speaking_file());
        }
    }
    let _done = Done;
    if !ready(cfg) {
        prepare(cfg)?;
    }
    let bytes = std::fs::read(wav())?;
    let secs = wav_secs(&bytes).ok_or_else(|| anyhow!("file giọng cảnh báo hỏng"))?;
    let _ = std::fs::remove_file(silence_file());
    let _ = std::fs::write(speaking_file(), b"1");
    if dry() {
        crate::paths::log_line("security.log", &format!("Canh phòng (thử): sẽ đọc {times} lần \"{}\" ({secs:.1} giây/lần) — không phát ra loa", text(cfg)));
        return Ok(());
    }
    crate::paths::log_line("security.log", &format!("Canh phòng: đọc giọng cảnh báo qua loa ({times} lần)"));
    let vol = if loud { Volume::raise() } else { None };
    let t0 = Instant::now();
    let path: Vec<u16> = wav().as_os_str().to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
    'outer: for k in 0..times {
        if t0.elapsed() >= Duration::from_secs(MAX_SECS) {
            break;
        }
        play(Some(&path));
        let _ = std::fs::write(speaking_file(), b"1");
        let end = Instant::now() + Duration::from_secs_f32(secs + if k + 1 < times { 1.0 } else { 0.2 });
        while Instant::now() < end {
            let stop = silence_file().exists() || (loud && crate::sentry::is_off()) || t0.elapsed() >= Duration::from_secs(MAX_SECS);
            if stop {
                play(None);
                break 'outer;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    play(None);
    if let Some(v) = vol {
        v.restore();
    }
    Ok(())
}

#[cfg(not(windows))]
fn play(path: Option<&[u16]>) {
    match path {
        Some(p) => {
            let s = String::from_utf16_lossy(p);
            crate::os::portable::play_file(std::path::Path::new(s.trim_end_matches('\0')));
        }
        None => crate::os::portable::stop_sound(),
    }
}

/// macOS / Linux: chua chinh am luong loa (doc bang am luong hien tai)
#[cfg(not(windows))]
struct Volume;

#[cfg(not(windows))]
impl Volume {
    fn raise() -> Option<Volume> {
        None
    }
    fn restore(self) {}
}

#[cfg(not(windows))]
pub fn speaker_state() -> Option<(bool, f32)> {
    None
}

#[cfg(windows)]
fn play(path: Option<&[u16]>) {
    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_FILENAME, SND_NODEFAULT};
    unsafe {
        match path {
            Some(p) => {
                PlaySoundW(p.as_ptr(), std::ptr::null_mut(), SND_FILENAME | SND_ASYNC | SND_NODEFAULT);
            }
            None => {
                PlaySoundW(std::ptr::null(), std::ptr::null_mut(), 0);
            }
        }
    }
}

/// Am luong loa mac dinh: tam bat tieng + to len (>= 85%), doc xong tra lai nhu cu
#[cfg(windows)]
struct Volume {
    ep: windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume,
    muted: bool,
    level: f32,
}

/// Chi doc trang thai loa (khong doi gi): (tat tieng?, am luong 0..1)
#[cfg(windows)]
pub fn speaker_state() -> Option<(bool, f32)> {
    let ep = Volume::endpoint()?;
    unsafe { Some((ep.GetMute().ok()?.as_bool(), ep.GetMasterVolumeLevelScalar().ok()?)) }
}

#[cfg(windows)]
impl Volume {
    fn endpoint() -> Option<windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume> {
        use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
        use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
            let dev = en.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
            dev.Activate(CLSCTX_ALL, None).ok()
        }
    }
    fn raise() -> Option<Volume> {
        let ep = Self::endpoint()?;
        unsafe {
            let muted = ep.GetMute().ok()?.as_bool();
            let level = ep.GetMasterVolumeLevelScalar().ok()?;
            if muted {
                let _ = ep.SetMute(false, std::ptr::null());
            }
            if level < 0.85 {
                let _ = ep.SetMasterVolumeLevelScalar(0.85, std::ptr::null());
            }
            crate::paths::log_line("agentbot.log", &format!("Canh phòng: tạm chỉnh loa (tắt tiếng: {muted}, âm lượng {:.0}% → {:.0}%)", level * 100.0, level.max(0.85) * 100.0));
            Some(Volume { ep, muted, level })
        }
    }
    fn restore(self) {
        unsafe {
            let _ = self.ep.SetMasterVolumeLevelScalar(self.level, std::ptr::null());
            if self.muted {
                let _ = self.ep.SetMute(true, std::ptr::null());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_length() {
        // 1 giay, 16 kHz, 16 bit mono
        let rate = 16000u32;
        let data = vec![0u8; (rate * 2) as usize];
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&rate.to_le_bytes());
        b.extend_from_slice(&(rate * 2).to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(data.len() as u32).to_le_bytes());
        b.extend_from_slice(&data);
        assert!((wav_secs(&b).unwrap() - 1.0).abs() < 0.01);
        assert!(wav_secs(b"nope").is_none());
    }

    #[test]
    fn default_sentence() {
        let cfg = crate::config::Config::default();
        assert!(cfg.sentry_voice);
        assert_eq!(text(&cfg), DEFAULT_TEXT);
    }
}
