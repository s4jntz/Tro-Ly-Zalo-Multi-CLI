//! Giong noi: doc chu thanh file tin thoai .m4a de gui Zalo.
//! - "gemini": giong Gemini (TTS qua key Gemini anh dan trong app) — giong DUY NHAT bot dung.
//!   Anh bo giong Microsoft (edge-tts, giong Windows) ke ca lam du phong (14/12/2026):
//!   Gemini loi / het han muc thi nguoi goi gui chu thay. Ma edge/windows giu lai nhung khong goi.
//! Moi tien trinh con chay an (CREATE_NO_WINDOW) - khong bao gio hien cua so.

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{bail, Context, Result};

use crate::{config::Config, paths};

const NO_WINDOW: u32 = 0x0800_0000;
/// gioi han do dai cau doc (tin thoai Zalo nen ngan)
pub const MAX_CHARS: usize = 1500;

pub fn voice_dir() -> PathBuf {
    paths::root().join("tools").join("voice")
}

pub fn edge_python() -> PathBuf {
    paths::root().join("tools").join("voice-venv").join("Scripts").join("python.exe")
}

pub fn default_voice(engine: &str) -> &'static str {
    match engine {
        "edge" => "vi-VN-HoaiMyNeural",
        _ => "",
    }
}

/// Cai giong Microsoft (edge-tts) vao tools\voice-venv (chi chay khi anh da dong y tai)
pub fn setup_edge() -> Result<String> {
    let venv = paths::root().join("tools").join("voice-venv");
    if !edge_python().is_file() {
        let py = crate::restore::python_exe().context("chưa có Python (cài ở tab Khôi phục)")?;
        let mut c = Command::new(py);
        c.args(["-m", "venv"]).arg(&venv);
        run(c, "tạo venv")?;
    }
    let mut c = Command::new(edge_python());
    // T142 B8: ghim ban (doi ban = sua o day + thu lai)
    c.args(["-m", "pip", "install", "--disable-pip-version-check", "--quiet", "edge-tts==7.4.2"]);
    run(c, "pip install edge-tts")?;
    let mut c = Command::new(edge_python());
    c.args(["-I", "-c", "import edge_tts, importlib.metadata as m; print(m.version('edge-tts'))"]);
    run(c, "kiểm tra edge-tts")
}

fn run(mut c: Command, what: &str) -> Result<String> {
    let o = c.creation_flags(NO_WINDOW).output().with_context(|| format!("không chạy được {what}"))?;
    if !o.status.success() {
        let err = String::from_utf8_lossy(&o.stderr);
        let first = err.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("").to_string();
        bail!("{what} lỗi: {first}");
    }
    Ok(String::from_utf8_lossy(&o.stdout).trim().to_string())
}

fn ps(script: &Path) -> Command {
    let mut c = Command::new("powershell.exe");
    c.args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-ExecutionPolicy", "Bypass", "-File"]).arg(script);
    c
}

/// Doc `text` thanh file tin thoai .aac (ADTS, nhu Zalo) - tra duong dan. Loi neu chua bat giong noi / thieu giong.
pub fn synth(cfg: &Config, text: &str) -> Result<PathBuf> {
    synth_voice(cfg, text, None)
}

/// `voice`: giong Gemini rieng cho tin nay (nghe thu nhieu giong); co thi luon dung Gemini
pub fn synth_voice(cfg: &Config, text: &str, voice_override: Option<&str>) -> Result<PathBuf> {
    synth_full(cfg, text, voice_override, None)
}

/// `style`: phong cach rieng cho tin nay (nghe thu); None = theo cai dat toc do
pub fn synth_full(cfg: &Config, text: &str, voice_override: Option<&str>, style: Option<&str>) -> Result<PathBuf> {
    let text: String = text.trim().chars().take(MAX_CHARS).collect();
    if text.is_empty() {
        bail!("không có chữ để đọc");
    }
    let engine = if voice_override.is_some() { "gemini" } else { cfg.voice_engine.trim() };
    let dir = paths::state().join("voice");
    std::fs::create_dir_all(&dir)?;
    // don file cu (> 1 ngay)
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for e in rd.flatten() {
            if e.metadata().and_then(|m| m.modified()).map(|t| t.elapsed().unwrap_or_default().as_secs() > 86_400).unwrap_or(false) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    let stamp = chrono::Local::now().format("%Y%m%d%H%M%S%3f").to_string();
    let txt = dir.join(format!("{stamp}.txt"));
    std::fs::write(&txt, text.as_bytes())?;
    let voice = if cfg.voice_name.trim().is_empty() { default_voice(engine).to_string() } else { cfg.voice_name.trim().to_string() };
    let _ = &voice;
    let raw = match engine {
        "gemini" => {
            // tin thoai doc bang phien Live (khong bi 3 yeu cau/phut nhu TTS); Live loi -> lui ve TTS (co dem luot + tran cho);
            // Live doc lech chu goc 2 lan -> loi (nguoi goi gui chu)
            let out = dir.join(format!("{stamp}.wav"));
            match crate::voice::live_tts(cfg, &text, &out, voice_override, style) {
                Ok(r) => crate::paths::log_line("agentbot.log", &format!("Giọng nói: tin thoại đọc bằng {} ({:.1} giây, khớp chữ {:.0}%)", r.model, r.secs, r.matched * 100.0)),
                Err(e) if e.downcast_ref::<crate::voice::Mismatch>().is_some() => return Err(e),
                Err(e) => {
                    crate::paths::log_line("agentbot.log", &format!("Giọng nói: Live không đọc được ({}) — thử TTS", crate::voice::scrub(&format!("{e:#}"))));
                    crate::voice::tts_wav_style(cfg, &text, &out, voice_override, style)?;
                }
            }
            out
        }
        // giong Microsoft: anh bo (khong goi nua)
        "edge" | "windows" => bail!("giọng Microsoft đã bỏ — dùng giọng Gemini"),
        "edge-legacy" => {
            let py = edge_python();
            if !py.is_file() {
                bail!("chưa cài giọng Microsoft (edge-tts) — chạy `agentbot.exe voice setup edge`");
            }
            let out = dir.join(format!("{stamp}.mp3"));
            let mut c = Command::new(py);
            c.args(["-I", "-m", "edge_tts", "--voice", &voice, "-f"]).arg(&txt).arg("--write-media").arg(&out);
            run(c, "edge-tts")?;
            out
        }
        "windows-legacy" => {
            let out = dir.join(format!("{stamp}.wav"));
            let mut c = ps(&voice_dir().join("tts_windows.ps1"));
            c.arg("-TextFile").arg(&txt).arg("-Out").arg(&out);
            if !voice.is_empty() {
                c.arg("-Voice").arg(&voice);
            }
            run(c, "giọng Windows")?;
            out
        }
        "" => bail!("chưa bật giọng nói (anh chưa chọn cách đọc)"),
        o => bail!("không biết kiểu giọng \"{o}\""),
    };
    let _ = std::fs::remove_file(&txt);
    if !raw.is_file() || std::fs::metadata(&raw)?.len() == 0 {
        bail!("không tạo được âm thanh");
    }
    let m4a = dir.join(format!("{stamp}.m4a"));
    let mut c = ps(&voice_dir().join("to_m4a.ps1"));
    c.arg("-In").arg(&raw).arg("-Out").arg(&m4a);
    run(c, "đổi sang m4a")?;
    let _ = std::fs::remove_file(&raw);
    // dinh dang tin thoai that cua Zalo: AAC ADTS (.aac)
    let aac = dir.join(format!("{stamp}.aac"));
    let bytes = std::fs::read(&m4a)?;
    std::fs::write(&aac, m4a_to_adts(&bytes)?)?;
    let _ = std::fs::remove_file(&m4a);
    Ok(aac)
}

// ---- m4a (MP4/AAC) -> AAC ADTS (dinh dang tin thoai that cua Zalo: file .aac bat dau FF F1) ----

fn boxes(b: &[u8]) -> Vec<(&[u8; 4], &[u8])> {
    let mut v = Vec::new();
    let mut i = 0usize;
    while i + 8 <= b.len() {
        let mut size = u32::from_be_bytes(b[i..i + 4].try_into().unwrap()) as usize;
        let typ: &[u8; 4] = b[i + 4..i + 8].try_into().unwrap();
        let mut hdr = 8;
        if size == 1 && i + 16 <= b.len() {
            size = u64::from_be_bytes(b[i + 8..i + 16].try_into().unwrap()) as usize;
            hdr = 16;
        } else if size == 0 {
            size = b.len() - i;
        }
        if size < hdr || i + size > b.len() {
            break;
        }
        v.push((typ, &b[i + hdr..i + size]));
        i += size;
    }
    v
}

fn child<'a>(b: &'a [u8], name: &[u8; 4]) -> Option<&'a [u8]> {
    boxes(b).into_iter().find(|(t, _)| *t == name).map(|(_, d)| d)
}

fn be32(b: &[u8], i: usize) -> Result<u32> {
    Ok(u32::from_be_bytes(b.get(i..i + 4).ok_or_else(|| anyhow::anyhow!("m4a hỏng"))?.try_into().unwrap()))
}

/// AudioSpecificConfig trong esds -> (profile, chi so tan so, so kenh)
fn audio_config(stsd: &[u8]) -> Result<(u8, u8, u8)> {
    // stsd: version/flags(4) + count(4) + entry mp4a; esds nam trong mp4a (sau 28 byte du lieu audio entry)
    let entries = stsd.get(8..).ok_or_else(|| anyhow::anyhow!("thiếu stsd"))?;
    let (typ, mp4a) = boxes(entries).into_iter().next().ok_or_else(|| anyhow::anyhow!("thiếu mp4a"))?;
    if typ != b"mp4a" {
        bail!("không phải âm thanh AAC ({})", String::from_utf8_lossy(typ));
    }
    let esds = child(mp4a.get(28..).unwrap_or(&[]), b"esds").ok_or_else(|| anyhow::anyhow!("thiếu esds"))?;
    // tim DecoderSpecificInfo (tag 0x05) roi doc 2 byte AudioSpecificConfig
    let mut i = 4;
    while i < esds.len() {
        let tag = esds[i];
        i += 1;
        let mut len = 0usize;
        for _ in 0..4 {
            let c = *esds.get(i).unwrap_or(&0);
            i += 1;
            len = (len << 7) | (c & 0x7f) as usize;
            if c & 0x80 == 0 {
                break;
            }
        }
        match tag {
            0x03 => i += 3, // ES_ID(2) + flags(1), roi vao descriptor con
            0x04 => i += 13,
            0x05 => {
                let a = *esds.get(i).unwrap_or(&0);
                let b = *esds.get(i + 1).unwrap_or(&0);
                return Ok((a >> 3, ((a & 7) << 1) | (b >> 7), (b >> 3) & 0x0f));
            }
            _ => i += len,
        }
    }
    bail!("không đọc được cấu hình AAC")
}

pub fn m4a_to_adts(m4a: &[u8]) -> Result<Vec<u8>> {
    let moov = child(m4a, b"moov").ok_or_else(|| anyhow::anyhow!("m4a thiếu moov"))?;
    let trak = child(moov, b"trak").ok_or_else(|| anyhow::anyhow!("m4a thiếu trak"))?;
    let stbl = child(trak, b"mdia").and_then(|m| child(m, b"minf")).and_then(|m| child(m, b"stbl")).ok_or_else(|| anyhow::anyhow!("m4a thiếu stbl"))?;
    let (profile, freq, chan) = audio_config(child(stbl, b"stsd").ok_or_else(|| anyhow::anyhow!("thiếu stsd"))?)?;
    if profile == 0 || profile > 4 {
        bail!("kiểu AAC không hỗ trợ ({profile})");
    }
    // kich thuoc tung mau
    let stsz = child(stbl, b"stsz").ok_or_else(|| anyhow::anyhow!("thiếu stsz"))?;
    let fixed = be32(stsz, 4)?;
    let count = be32(stsz, 8)? as usize;
    let sizes: Vec<usize> = (0..count).map(|k| if fixed != 0 { Ok(fixed as usize) } else { be32(stsz, 12 + 4 * k).map(|v| v as usize) }).collect::<Result<_>>()?;
    // vi tri cac chunk
    let offsets: Vec<usize> = if let Some(stco) = child(stbl, b"stco") {
        (0..be32(stco, 4)? as usize).map(|k| be32(stco, 8 + 4 * k).map(|v| v as usize)).collect::<Result<_>>()?
    } else {
        let co64 = child(stbl, b"co64").ok_or_else(|| anyhow::anyhow!("thiếu stco"))?;
        (0..be32(co64, 4)? as usize)
            .map(|k| Ok(u64::from_be_bytes(co64.get(8 + 8 * k..16 + 8 * k).ok_or_else(|| anyhow::anyhow!("m4a hỏng"))?.try_into().unwrap()) as usize))
            .collect::<Result<_>>()?
    };
    // so mau moi chunk
    let stsc = child(stbl, b"stsc").ok_or_else(|| anyhow::anyhow!("thiếu stsc"))?;
    let runs: Vec<(usize, usize)> = (0..be32(stsc, 4)? as usize).map(|k| Ok((be32(stsc, 8 + 12 * k)? as usize, be32(stsc, 12 + 12 * k)? as usize))).collect::<Result<_>>()?;
    let mut out = Vec::with_capacity(m4a.len() + count * 7);
    let mut s = 0usize;
    for (ci, &off) in offsets.iter().enumerate() {
        let chunk_no = ci + 1;
        let per = runs.iter().rev().find(|(first, _)| *first <= chunk_no).map(|r| r.1).unwrap_or(0);
        let mut pos = off;
        for _ in 0..per {
            if s >= sizes.len() {
                break;
            }
            let n = sizes[s];
            let frame = m4a.get(pos..pos + n).ok_or_else(|| anyhow::anyhow!("m4a hỏng (mẫu vượt file)"))?;
            let len = n + 7;
            out.extend_from_slice(&[
                0xff,
                0xf1,
                ((profile - 1) << 6) | (freq << 2) | (chan >> 2),
                ((chan & 3) << 6) | ((len >> 11) as u8 & 0x03),
                ((len >> 3) & 0xff) as u8,
                (((len & 7) as u8) << 5) | 0x1f,
                0xfc,
            ]);
            out.extend_from_slice(frame);
            pos += n;
            s += 1;
        }
    }
    if s == 0 {
        bail!("m4a không có âm thanh");
    }
    Ok(out)
}
