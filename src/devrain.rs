//! t112 — HUD "đang viết code": khi phiên dev đang sửa DCB, nền HUD hiện mưa ký tự kiểu ma trận lấy từ CODE THẬT
//! (dòng thêm/bớt trong git diff của thư mục mã nguồn; mặc định <thư mục app>\code, đổi bằng DCB_DEVRAIN_DIR), kèm dòng đáy "DEV · đang sửa <file> · +N/−M dòng".
//! Lệnh anh 19/12/2026 19:09.
//!
//! Nhận biết "dev đang làm": file trong thư mục mã nguồn (src, tools, Cargo.toml) vừa sửa trong 2 phút, hoặc cargo/rustc đang chạy.
//! Luồng nền chỉ chạy khi HUD đang vẽ (HUD ẩn / game toàn màn hình → HUD không vẽ → luồng ngủ).
//! Không lộ bí mật: bỏ mọi dòng có token/key/mật khẩu/chuỗi dài giống khoá.
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

const NO_WINDOW: u32 = 0x0800_0000;
/// file sửa trong khoảng này → coi là đang code
const ACTIVE_SECS: u64 = 120;
/// commit gần đây (vừa commit xong, diff trống) vẫn lấy code của commit đó để chạy chữ
const RECENT_COMMIT_SECS: i64 = 900;
const MAX_LINES: usize = 600;

#[derive(Clone, Default, Debug)]
pub struct DevSnap {
    pub active: bool,
    pub file: String,
    pub plus: u32,
    pub minus: u32,
    pub lines: Arc<Vec<String>>,
    /// tăng mỗi lần danh sách dòng code đổi
    pub gen: u64,
}

struct Watch {
    snap: DevSnap,
    wanted: Instant,
}

fn watch() -> &'static Mutex<Watch> {
    static W: OnceLock<Mutex<Watch>> = OnceLock::new();
    W.get_or_init(|| {
        std::thread::spawn(watch_loop);
        Mutex::new(Watch { snap: DevSnap::default(), wanted: Instant::now() })
    })
}

/// HUD gọi mỗi khung: lấy trạng thái mới nhất (và giữ luồng nền thức)
pub fn snapshot() -> DevSnap {
    let mut w = watch().lock().unwrap_or_else(|e| e.into_inner());
    w.wanted = Instant::now();
    w.snap.clone()
}

pub fn code_dir() -> PathBuf {
    if let Some(p) = std::env::var_os("DCB_DEVRAIN_DIR") {
        return PathBuf::from(p);
    }
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        crate::config::Config::load()
            .ok()
            .map(|c| c.dev_src_dir.trim().to_string())
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| crate::paths::root().join("code"))
    })
    .clone()
}

fn newest(dir: &Path, depth: u32, best: &mut Option<(SystemTime, PathBuf)>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || name == "target" {
            continue;
        }
        let Ok(m) = e.metadata() else { continue };
        if m.is_dir() {
            if depth > 0 {
                newest(&p, depth - 1, best);
            }
        } else if let Ok(t) = m.modified() {
            if best.as_ref().is_none_or(|b| t > b.0) {
                *best = Some((t, p));
            }
        }
    }
}

fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let o = std::process::Command::new("git").arg("-C").arg(dir).args(args).stdin(std::process::Stdio::null()).creation_flags(NO_WINDOW).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).into_owned())
}

/// Dòng có thể chứa bí mật → bỏ
pub fn secret_like(l: &str) -> bool {
    let low = l.to_lowercase();
    const BAD: [&str; 17] = ["token", "secret", "password", "passwd", "mật khẩu", "mat khau", "api_key", "apikey", "api-key", "bearer", "private", "-----begin", "authorization", "cookie", "hmac", "credential", "gemini.key"];
    if BAD.iter().any(|b| low.contains(b)) {
        return true;
    }
    // chuỗi liền 28+ ký tự chữ/số/+/=/_/- (giống khoá, mã băm)
    let mut run = 0;
    for ch in l.chars() {
        if ch.is_ascii_alphanumeric() || "+/=_-".contains(ch) {
            run += 1;
            if run >= 28 {
                return true;
            }
        } else {
            run = 0;
        }
    }
    false
}

/// Tách diff (unified=0): (dòng code đã lọc, +, − theo từng file)
pub fn parse_diff(diff: &str) -> (Vec<String>, Vec<(String, u32, u32)>) {
    let mut lines = vec![];
    let mut per: Vec<(String, u32, u32)> = vec![];
    for l in diff.lines() {
        if let Some(f) = l.strip_prefix("+++ b/") {
            per.push((f.trim().to_string(), 0, 0));
            continue;
        }
        if l.starts_with("+++") || l.starts_with("---") || l.starts_with("diff ") || l.starts_with("index ") || l.starts_with("@@") {
            continue;
        }
        let (sign, body) = match l.chars().next() {
            Some('+') => (1, &l[1..]),
            Some('-') => (-1, &l[1..]),
            _ => continue,
        };
        if let Some(cur) = per.last_mut() {
            if sign > 0 { cur.1 += 1 } else { cur.2 += 1 }
        }
        let t = body.trim();
        if t.len() < 3 || secret_like(t) {
            continue;
        }
        lines.push(t.chars().take(120).collect::<String>());
    }
    if lines.len() > MAX_LINES {
        let n = lines.len();
        lines = lines.split_off(n - MAX_LINES);
    }
    (lines, per)
}

fn compute(prev: &DevSnap) -> DevSnap {
    let dir = code_dir();
    if !dir.join(".git").exists() {
        return DevSnap::default();
    }
    let mut best = None;
    newest(&dir.join("src"), 3, &mut best);
    newest(&dir.join("tools"), 3, &mut best);
    if let Ok(m) = std::fs::metadata(dir.join("Cargo.toml")).and_then(|m| m.modified()) {
        if best.as_ref().is_none_or(|b: &(SystemTime, PathBuf)| m > b.0) {
            best = Some((m, dir.join("Cargo.toml")));
        }
    }
    let recent = best.as_ref().and_then(|b| b.0.elapsed().ok()).is_some_and(|e| e.as_secs() < ACTIVE_SECS);
    let building = crate::winhide::processes().iter().any(|p| {
        let p = p.to_ascii_lowercase();
        p == "cargo.exe" || p == "rustc.exe"
    });
    if !(recent || building) {
        return DevSnap { gen: prev.gen, lines: prev.lines.clone(), ..Default::default() };
    }
    let mut diff = git(&dir, &["diff", "--unified=0", "--no-color", "--no-ext-diff", "HEAD"]).unwrap_or_default();
    if diff.trim().is_empty() {
        let ct: i64 = git(&dir, &["log", "-1", "--format=%ct"]).and_then(|s| s.trim().parse().ok()).unwrap_or(0);
        if chrono::Local::now().timestamp() - ct < RECENT_COMMIT_SECS {
            diff = git(&dir, &["show", "--unified=0", "--no-color", "--no-ext-diff", "--format=", "HEAD"]).unwrap_or_default();
        }
    }
    let (lines, per) = parse_diff(&diff);
    let rel = best.as_ref().and_then(|b| b.1.strip_prefix(&dir).ok().map(|r| r.to_string_lossy().replace('\\', "/"))).unwrap_or_default();
    let (plus, minus) = per.iter().find(|p| p.0 == rel).map(|p| (p.1, p.2)).unwrap_or_else(|| per.iter().fold((0, 0), |a, p| (a.0 + p.1, a.1 + p.2)));
    let file = if rel.is_empty() { "code".into() } else { rel.rsplit('/').next().unwrap_or(&rel).to_string() };
    let changed = lines != *prev.lines;
    DevSnap {
        active: true,
        file,
        plus,
        minus,
        gen: prev.gen + changed as u64,
        lines: if changed { Arc::new(lines) } else { prev.lines.clone() },
    }
}

fn watch_loop() {
    loop {
        let (idle, prev) = {
            let w = watch().lock().unwrap_or_else(|e| e.into_inner());
            (w.wanted.elapsed() > Duration::from_secs(10), w.snap.clone())
        };
        if idle {
            std::thread::sleep(Duration::from_secs(2));
            continue;
        }
        let s = compute(&prev);
        watch().lock().unwrap_or_else(|e| e.into_inner()).snap = s;
        std::thread::sleep(Duration::from_secs(3));
    }
}

// ───────────────────────────── vẽ ─────────────────────────────

struct Col {
    head: f32,
    speed: f32,
    trail: f32,
    line: usize,
}

#[derive(Default)]
pub struct Rain {
    /// T137V3 vung khong ve mua (bang, dong ho, trang, thanh nut) + vong mat (tam, ban kinh); HUD dat truoc khi ve
    pub avoid: Vec<Rect>,
    pub hole: Option<(Pos2, f32)>,
    /// cho dong DEV khung truoc (mua khong chay qua no)
    status_r: std::cell::Cell<Option<Rect>>,
    /// độ hiện (0..1), tăng/giảm dần
    k: f32,
    cols: Vec<Col>,
    last: f64,
    seed: u32,
    snap: DevSnap,
}

fn hash(a: u32, b: u32) -> u32 {
    let mut x = a.wrapping_mul(0x9E37_79B1) ^ b.wrapping_mul(0x85EB_CA77);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    x
}

const FALLBACK: [&str; 6] = ["fn main() -> Result<()> {", "let cfg = Config::load()?;", "tokio::spawn(async move {", "match msg.kind {", "Ok(()) => {}", "impl Hud {"];

impl Rain {
    /// mua dang hien (khung truoc co ve)
    pub fn showing(&self) -> bool {
        self.k > 0.0
    }
    pub fn active(&self) -> bool {
        self.snap.active
    }
    fn last_seen_dt_zero(&self, dt: f32) -> bool {
        dt == 0.0 && self.cols.is_empty()
    }
    /// Gọi mỗi khung (trước khi vẽ). Trả về độ hiện hiện tại.
    pub fn update(&mut self, now: f64) -> f32 {
        self.snap = snapshot();
        let dt = if self.last > 0.0 { (now - self.last).clamp(0.0, 0.25) as f32 } else { 0.0 };
        self.last = now;
        let target = if self.snap.active { 1.0 } else { 0.0 };
        // hiện ~1 giây, tắt dần ~2.5 giây
        let rate = if target > self.k { 1.2 } else { 0.4 };
        // HUD vừa mở mà dev đang code: hiện luôn, không chờ
        if self.last_seen_dt_zero(dt) {
            self.k = target;
        }
        self.k = if target > self.k { (self.k + dt * rate).min(1.0) } else { (self.k - dt * rate).max(0.0) };
        for c in &mut self.cols {
            c.head += c.speed * dt;
        }
        self.k
    }

    /// Mưa ký tự phủ `full` (lớp nền, dưới các vòng tròn). `calm` = giảm chuyển động: đứng yên.
    pub fn draw(&mut self, p: &egui::Painter, full: Rect, base: f32, accent: (u8, u8, u8), calm: bool) {
        if self.k <= 0.003 {
            return;
        }
        let fs = (base * 0.5).max(11.0);
        let font = FontId::monospace(fs);
        let cw = fs * 0.78;
        let rh = fs * 1.12;
        let ncol = ((full.width() / cw) as usize).max(1);
        let nrow = (full.height() / rh) as usize + 1;
        if self.cols.len() != ncol {
            self.seed = self.seed.wrapping_add(1);
            self.cols = (0..ncol)
                .map(|i| {
                    let h = hash(i as u32, self.seed);
                    // rải sẵn khắp màn hình để mưa phủ kín ngay khi hiện
                    Col { head: (h % (nrow as u32 + 30)) as f32, speed: 7.0 + (h >> 8) as f32 % 14.0, trail: 10.0 + (h >> 16) as f32 % 24.0, line: (h >> 4) as usize }
                })
                .collect();
        }
        let nlines = self.snap.lines.len().max(FALLBACK.len());
        let k = self.k;
        let (ar, ag, ab) = accent;
        let mut avoid = std::mem::take(&mut self.avoid);
        if let Some(r) = self.status_r.get() {
            avoid.push(r.expand(rh * 0.6));
        }
        let hole = self.hole;
        for (ci, col) in self.cols.iter_mut().enumerate() {
            // giọt đi hết màn hình → bắt đầu lại phía trên, đổi sang dòng code khác
            if col.head - col.trail > nrow as f32 {
                let h = hash(ci as u32, col.line as u32 ^ self.seed);
                col.head = -((h % 12) as f32);
                col.speed = 7.0 + (h >> 8) as f32 % 14.0;
                col.trail = 10.0 + (h >> 16) as f32 % 24.0;
                col.line = (col.line + 1 + (h as usize % 7)) % nlines.max(1);
            }
            // 1/3 cột để trống cho đỡ rối (chọn theo cột, cố định)
            if hash(ci as u32, 7).is_multiple_of(3) {
                continue;
            }
            let head = if calm { (hash(ci as u32, 3) % nrow as u32) as f32 } else { col.head };
            let line_ix = col.line;
            let chars: Vec<char> = {
                let l = &self.snap.lines;
                let s = if l.is_empty() { FALLBACK[line_ix % FALLBACK.len()] } else { l[line_ix % l.len()].as_str() };
                s.chars().collect()
            };
            if chars.is_empty() {
                continue;
            }
            let x = full.left() + ci as f32 * cw + cw * 0.5;
            let top = (head - col.trail).floor().max(0.0) as i32;
            let bot = (head.floor() as i32).min(nrow as i32 - 1);
            for r in top..=bot {
                let d = head - r as f32;
                if !(0.0..col.trail).contains(&d) {
                    continue;
                }
                let fade = (1.0 - d / col.trail).powf(1.6);
                // lượng tử hoá độ mờ để egui dùng lại chữ đã dựng
                let a = ((fade * 0.5 * k) * 16.0).round() / 16.0;
                if a <= 0.02 {
                    continue;
                }
                let ch = chars[(r as usize) % chars.len()];
                if ch == ' ' {
                    continue;
                }
                let lead = d < 1.0;
                let col32 = if lead {
                    Color32::from_rgba_unmultiplied(((ar as u16 + 255) / 2) as u8, ((ag as u16 + 255) / 2) as u8, ((ab as u16 + 255) / 2) as u8, ((0.75 * k) * 255.0) as u8)
                } else {
                    Color32::from_rgba_unmultiplied(ar, ag, ab, (a * 255.0) as u8)
                };
                let at = Pos2::new(x, full.top() + r as f32 * rh);
                // T137V3: khong chay de len bang / chu / vong mat
                let mid = at + egui::Vec2::new(0.0, rh * 0.5);
                if avoid.iter().any(|z| z.contains(mid)) || hole.is_some_and(|(c, rr)| c.distance(mid) < rr) {
                    continue;
                }
                p.text(at, Align2::CENTER_TOP, ch, font.clone(), col32);
                if crate::hud::inkcheck::on() && col32.a() >= 40 {
                    crate::hud::inkcheck::ink("mua chu", crate::hud::inkcheck::Ink::Box(Rect::from_center_size(mid, egui::Vec2::new(rh * 0.5, rh * 0.8))));
                }
            }
        }
    }

    /// Dòng DEV: "DEV · đang sửa <file> · +N/−M dòng"; `pos` = mép PHẢI (T137V4: bên trái thanh nút, không nằm trên viền đáy)
    pub fn draw_status(&self, p: &egui::Painter, pos: Pos2, size: f32, accent: (u8, u8, u8), max_w: f32) {
        if self.k <= 0.05 || self.snap.file.is_empty() && !self.snap.active {
            self.status_r.set(None);
            return;
        }
        let s = &self.snap;
        let text = if s.file.is_empty() { "DEV · đang viết code".to_string() } else { format!("DEV · đang sửa {} · +{}/−{} dòng", s.file, s.plus, s.minus) };
        let a = (self.k * 235.0) as u8;
        // khong vua cho: thu nho toi 70%, roi bo so dong, cuoi cung khong ve (khong de len bang)
        let mut text = text;
        let mut w0 = p.layout_no_wrap(text.clone(), FontId::monospace(size), Color32::WHITE).size().x;
        if w0 * 0.7 > max_w && !s.file.is_empty() {
            text = format!("DEV · {}", s.file);
            w0 = p.layout_no_wrap(text.clone(), FontId::monospace(size), Color32::WHITE).size().x;
        }
        if max_w <= 0.0 || w0 * 0.7 > max_w {
            self.status_r.set(None);
            return;
        }
        let size = if w0 > max_w { size * max_w / w0 } else { size };
        let r = p.text(pos, Align2::RIGHT_CENTER, text.clone(), FontId::monospace(size), Color32::from_rgba_unmultiplied(accent.0, accent.1, accent.2, a));
        crate::hud::inkcheck::text(&text, r, p.clip_rect());
        self.status_r.set(Some(r));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn secrets_filtered() {
        assert!(secret_like("let token = std::fs::read_to_string(p)?;"));
        assert!(secret_like("const K: &str = \"AIzaSyD3x9kq0Zr7Lm2Pq8Vt5Wn1Bc4Hj6Fg2\";"));
        assert!(secret_like("Mật khẩu két"));
        assert!(!secret_like("let cfg = Config::load()?;"));
        assert!(!secret_like("p.text(pos, Align2::CENTER_CENTER, text, font, col);"));
    }
    #[test]
    fn diff_parsed() {
        let d = "diff --git a/src/hud.rs b/src/hud.rs\nindex 1..2 100644\n--- a/src/hud.rs\n+++ b/src/hud.rs\n@@ -1,0 +2,2 @@\n+let x = 1;\n+let api_key = 5;\n-old_line();\n--- a/src/a.rs\n+++ b/src/a.rs\n@@ -3 +3 @@\n+fn a() {}\n";
        let (lines, per) = parse_diff(d);
        assert_eq!(lines, vec!["let x = 1;", "old_line();", "fn a() {}"]);
        assert_eq!(per, vec![("src/hud.rs".to_string(), 2, 1), ("src/a.rs".to_string(), 1, 0)]);
    }
}
