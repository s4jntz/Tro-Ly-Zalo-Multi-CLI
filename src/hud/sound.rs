//! T137: âm thanh buồng lái (âm của ITACHI, MIT, "generated sounds" — xem THIRD_PARTY_LICENSES.md).
//! Phát file WAV cạnh DCB.exe: assets\sounds\<tên>.wav. Riêng lúc biến mắt, nếu anh tự để
//! data\voice\mangekyo.wav thì dùng file đó (DCB không tự tải gì).
//! Không bao giờ tự bật tiếng: chỉ kêu khi nút ÂM đang BẬT (không có hud-sound.off), không kêu khi
//! đang có game / app toàn màn hình, không kêu trong bản xem trước / kiểm thử.
//! T137V5: âm lượng giao diện và âm lượng khởi động riêng (bảng ĐIỀU KHIỂN) - nhân mẫu PCM 16 bit trong bộ nhớ.
use super::*;
use std::sync::atomic::{AtomicU8, Ordering};

pub(super) static UI_VOL: AtomicU8 = AtomicU8::new(80);
pub(super) static BOOT_VOL: AtomicU8 = AtomicU8::new(80);

/// Các tiếng có thể nghe thử: (tên file, nhãn)
pub(super) const NAMES: [(&str, &str); 8] = [
    ("startup", "KHỞI ĐỘNG"),
    ("panel", "MỞ BẢNG"),
    ("dismiss", "ĐÓNG BẢNG"),
    ("listen", "NGHE"),
    ("done", "XONG VIỆC"),
    ("warning", "CẢNH BÁO"),
    ("advanced", "FOCUS MODE"),
    ("relax", "THẢ LỎNG"),
];

pub(super) fn path_of(name: &str) -> Option<PathBuf> {
    if name == "advanced" {
        let own = paths::data().join("voice").join("mangekyo.wav");
        if own.is_file() {
            return Some(own);
        }
    }
    let p = std::env::current_exe().ok()?.parent()?.join("assets").join("sounds").join(format!("{name}.wav"));
    p.is_file().then_some(p)
}

/// WAV đã nhân âm lượng (bước 5%), giữ suốt chương trình: PlaySound SND_ASYNC đọc bộ đệm sau khi hàm trả về.
/// Số bộ đệm có giới hạn: 8 tiếng x 21 mức.
fn scaled(p: &std::path::Path, vol: u8) -> Option<&'static [u8]> {
    use std::collections::HashMap;
    use std::sync::Mutex;
    type Cache = HashMap<(PathBuf, u8), &'static [u8]>;
    static CACHE: Mutex<Option<Cache>> = Mutex::new(None);
    let vol = (vol.min(100) / 5) * 5;
    let mut g = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let map = g.get_or_insert_with(HashMap::new);
    if let Some(b) = map.get(&(p.to_path_buf(), vol)) {
        return Some(b);
    }
    let mut b = std::fs::read(p).ok()?;
    scale_pcm16(&mut b, vol as f32 / 100.0);
    let leaked: &'static [u8] = Box::leak(b.into_boxed_slice());
    map.insert((p.to_path_buf(), vol), leaked);
    Some(leaked)
}

/// Nhân mẫu PCM 16 bit trong khối "data" của WAV. File không phải PCM 16 bit: để nguyên.
pub(super) fn scale_pcm16(b: &mut [u8], g: f32) {
    if b.len() < 12 || &b[0..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return;
    }
    let mut i = 12;
    let mut pcm16 = false;
    while i + 8 <= b.len() {
        let id = [b[i], b[i + 1], b[i + 2], b[i + 3]];
        let n = u32::from_le_bytes([b[i + 4], b[i + 5], b[i + 6], b[i + 7]]) as usize;
        let s = i + 8;
        let e = (s + n).min(b.len());
        if &id == b"fmt " && e >= s + 16 {
            pcm16 = u16::from_le_bytes([b[s], b[s + 1]]) == 1 && u16::from_le_bytes([b[s + 14], b[s + 15]]) == 16;
        } else if &id == b"data" && pcm16 {
            for k in (s..e.saturating_sub(1)).step_by(2) {
                let v = i16::from_le_bytes([b[k], b[k + 1]]) as f32 * g;
                b[k..k + 2].copy_from_slice(&(v.round().clamp(-32768.0, 32767.0) as i16).to_le_bytes());
            }
            return;
        }
        i = s + n + (n & 1);
    }
}

fn play(name: &str, on: bool, vol: u8) -> bool {
    if !on || vol == 0 || crate::gui::preview() || cfg!(test) || fullscreen_app_active() {
        return false;
    }
    let Some(p) = path_of(name) else { return false };
    let Some(buf) = scaled(&p, vol) else { return false };
    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
    // SAFETY: bộ đệm WAV 'static (không bao giờ giải phóng); SND_MEMORY đọc thẳng từ bộ đệm
    unsafe { PlaySoundW(buf.as_ptr() as *const u16, std::ptr::null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT) != 0 }
}

/// Phát 1 âm giao diện (không chờ). `on` = trạng thái nút ÂM của HUD.
pub(super) fn cue(name: &str, on: bool) -> bool {
    play(name, on, UI_VOL.load(Ordering::Relaxed))
}

/// Tiếng khởi động (lúc mở HUD), âm lượng riêng
pub(super) fn cue_boot(on: bool) -> bool {
    play("startup", on, BOOT_VOL.load(Ordering::Relaxed))
}

#[cfg(test)]
mod tests {
    #[test]
    fn scales_pcm16_data_only() {
        let mut w = Vec::new();
        w.extend_from_slice(b"RIFF");
        w.extend_from_slice(&36u32.to_le_bytes());
        w.extend_from_slice(b"WAVEfmt ");
        w.extend_from_slice(&16u32.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes()); // PCM
        w.extend_from_slice(&1u16.to_le_bytes());
        w.extend_from_slice(&48000u32.to_le_bytes());
        w.extend_from_slice(&96000u32.to_le_bytes());
        w.extend_from_slice(&2u16.to_le_bytes());
        w.extend_from_slice(&16u16.to_le_bytes());
        w.extend_from_slice(b"data");
        w.extend_from_slice(&4u32.to_le_bytes());
        w.extend_from_slice(&1000i16.to_le_bytes());
        w.extend_from_slice(&(-2000i16).to_le_bytes());
        let head = w[..44].to_vec();
        super::scale_pcm16(&mut w, 0.5);
        assert_eq!(&w[..44], &head[..]);
        assert_eq!(i16::from_le_bytes([w[44], w[45]]), 500);
        assert_eq!(i16::from_le_bytes([w[46], w[47]]), -1000);
    }
}
