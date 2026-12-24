//! Tách từ hud.rs (t113 P4: chia file lớn, không đổi hành vi).
#![allow(unused_imports)]
use super::*;

#[derive(Clone)]
pub struct FeedLine {
    at: i64,
    tag: &'static str,
    text: String,
    warn: bool,
}

#[derive(Default)]
pub struct Feed {
    lines: std::collections::VecDeque<FeedLine>,
    seeded: bool,
    in_mtime: Option<std::time::SystemTime>,
    in_seen: std::collections::HashSet<String>,
    out_seen: HashMap<String, (&'static str, String)>,
    offs: HashMap<&'static str, u64>,
    prev: Option<FeedSnap>,
    /// dong dang go (chi so trong `lines`) va so ky tu da go
    typing: usize,
    typed: f32,
    last_t: f64,
}

#[derive(Clone, PartialEq)]
pub(super) struct FeedSnap {
    pub(super) zalo: bool,
    pub(super) tg: Option<bool>,
    pub(super) primary: u8,
    pub(super) brain: bool,
    pub(super) sentry: bool,
    pub(super) busy: bool,
    pub(super) sys: Option<String>,
    pub(super) tasks: Vec<(String, String)>,
    pub(super) cpu_hi: bool,
    pub(super) ram_hi: bool,
}

pub(super) const FEED_MAX: usize = 40;

pub(super) fn ts_of(line: &str) -> Option<i64> {
    let s = line.get(..19)?;
    chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S").ok()?.and_local_timezone(Local).single().map(|d| d.timestamp_millis())
}

pub(super) fn cut_name(s: &str) -> String {
    let s = s.trim();
    if s.chars().count() > 22 { format!("{}…", s.chars().take(21).collect::<String>()) } else { s.to_string() }
}

pub(super) fn between<'a>(s: &'a str, a: &str, b: &str) -> Option<&'a str> {
    let i = s.find(a)? + a.len();
    let j = s[i..].find(b)? + i;
    Some(&s[i..j])
}

/// security.log -> dong su kien (chi ten + loai, khong noi dung)
pub(super) fn feed_sec(l: &str) -> Option<(&'static str, String, bool)> {
    let low = l.to_lowercase();
    // ten group: dang `group "Ten"` hoac `group Ten (id)`
    let group = between(l, "group \"", "\"").or_else(|| between(l, "group ", " (")).map(cut_name).unwrap_or_default();
    // t113: plugin DLL (chặn quyền không khai, sập, quay bản cũ, nhắn anh) — không lẫn với "từ chối người lạ"
    if let Some(i) = l.find("plugin: ") {
        let s = &l[i + 8..];
        let warn = low.contains("từ chối") || low.contains("sập") || low.contains("ngoài");
        let what = if low.contains("không khai quyền") { format!("{} · chặn quyền không khai", s.split_whitespace().next().unwrap_or("")) } else { s.chars().take(60).collect() };
        return Some(("PLUGIN", what, warn));
    }
    if l.contains("[trợ lý group]") {
        let who = between(l, "Thành viên ", " (").map(cut_name).unwrap_or_default();
        let what = if low.contains("→ [group") && low.contains("chặn") {
            format!("từ chối khéo {who} · {group}")
        } else if low.contains("hết lượt") {
            format!("{who} hết lượt hôm nay · {group}")
        } else {
            format!("trả lời {who} · {group}")
        };
        return Some(("TRỢ LÝ", what, false));
    }
    if low.contains("chửi bot") {
        let who = between(l, " (", ")").map(cut_name).unwrap_or_default();
        return Some(("BẢO VỆ", format!("chửi lại {who} · {group}"), true));
    }
    if low.contains("tag thành viên group") {
        return Some(("ZALO", format!("tag thành viên · {group}"), false));
    }
    if low.contains("bật trợ lý") || low.contains("tắt trợ lý") {
        return Some(("CẤU HÌNH", format!("{} trợ lý · {group}", if low.contains("bật") { "bật" } else { "tắt" }), false));
    }
    if low.contains("khách ") && low.contains("tag bot") {
        let who = between(l, "Khách ", " (").map(cut_name).unwrap_or_default();
        return Some(("KHÁCH", format!("tra cứu cho {who}"), false));
    }
    if low.contains("từ chối") || low.contains("không thuộc whitelist") {
        return Some(("BẢO VỆ", if group.is_empty() { "từ chối người lạ".into() } else { format!("từ chối người lạ · {group}") }, true));
    }
    None
}

/// agentbot.log -> dong su kien (chi nhung loai biet truoc)
pub(super) fn feed_app(l: &str) -> Option<(&'static str, String, bool)> {
    if let Some(i) = l.find("PLUGIN | ") {
        let s = &l[i + 9..];
        let warn = s.starts_with("lỗi · ");
        return Some(("PLUGIN", s.trim_start_matches("lỗi · ").chars().take(60).collect(), warn));
    }
    if l.contains("AgentBot khởi động") {
        return Some(("HỆ THỐNG", "DCB khởi động".into(), false));
    }
    if l.contains("đã tải ảnh anh gửi") {
        return Some(("ẢNH", "nhận ảnh anh gửi".into(), false));
    }
    if l.contains("chuyển Primary việc") {
        return Some(("PRIMARY", "nhận việc mới".into(), false));
    }
    if l.contains("anh ra lệnh trên HUD") {
        return Some(("HUD", "anh ra lệnh trên HUD".into(), false));
    }
    if l.contains("Telegram: đã kết nối") {
        return Some(("TELEGRAM", "đã kết nối".into(), false));
    }
    if l.contains("fallback lỗi") {
        return Some(("AGENT", "agent dự phòng lỗi".into(), true));
    }
    if l.contains("Gemini tự kiểm tra: OK") {
        return Some(("GEMINI", "tự kiểm tra: OK".into(), false));
    }
    if l.contains("trả lời khách") {
        let who = between(l, "trả lời khách ", ":").map(cut_name).unwrap_or_default();
        return Some(("KHÁCH", format!("trả lời {who}"), false));
    }
    if l.contains("Không kết nối được Za") {
        return Some(("ZALO", "chưa kết nối được, thử lại".into(), true));
    }
    None
}

impl Feed {
    pub(super) fn push(&mut self, at: i64, tag: &'static str, text: String, warn: bool) {
        // trung lap lien tiep (vd Zalo thu lai lien tuc): bo
        if self.lines.back().is_some_and(|b| b.tag == tag && b.text == text && at - b.at < 60_000) {
            return;
        }
        self.lines.push_back(FeedLine { at, tag, text, warn });
        while self.lines.len() > FEED_MAX {
            self.lines.pop_front();
            self.typing = self.typing.saturating_sub(1);
        }
    }

    /// Doc phan moi ghi them cua 1 file log (seed: chi lay 64 KB cuoi)
    pub(super) fn tail(&mut self, key: &'static str, p: &std::path::Path, seed: bool) -> Vec<String> {
        use std::io::{Read, Seek, SeekFrom};
        let Ok(len) = std::fs::metadata(p).map(|m| m.len()) else { return vec![] };
        let off = if seed { len.saturating_sub(64 * 1024) } else { *self.offs.get(key).unwrap_or(&len) };
        if len <= off {
            self.offs.insert(key, len);
            return vec![];
        }
        let Ok(mut f) = std::fs::File::open(p) else { return vec![] };
        let start = off.max(len.saturating_sub(256 * 1024));
        let _ = f.seek(SeekFrom::Start(start));
        let mut b = vec![];
        let _ = f.take(len - start).read_to_end(&mut b);
        let end = b.iter().rposition(|&c| c == b'\n').map(|i| i + 1).unwrap_or(0);
        self.offs.insert(key, start + end as u64);
        let txt = String::from_utf8_lossy(&b[..end]).to_string();
        let mut v: Vec<String> = txt.lines().map(|s| s.to_string()).collect();
        if seed && start > 0 && !v.is_empty() {
            v.remove(0); // dong dau co the bi cat giua
        }
        v
    }

    pub(super) fn scan(&mut self, cfg: &Config, d: &HudData, sys: &Option<String>) {
        let seed = !self.seeded;
        let mut add: Vec<(i64, &'static str, String, bool)> = vec![];
        let day_ago = Local::now().timestamp_millis() - 24 * 3600 * 1000;
        // 1) log he thong / bao ve
        for l in self.tail("app", &paths::logs().join("agentbot.log"), seed) {
            if let (Some(t), Some((tag, s, w))) = (ts_of(&l), feed_app(&l)) {
                add.push((t, tag, s, w));
            }
        }
        for l in self.tail("sec", &paths::logs().join("security.log"), seed) {
            if let (Some(t), Some((tag, s, w))) = (ts_of(&l), feed_sec(&l)) {
                add.push((t, tag, s, w));
            }
        }
        // 2) tin anh (inbox da xu ly): chi loai + kenh + ten group
        let dir = paths::inbox_processed();
        let mt = std::fs::metadata(&dir).and_then(|m| m.modified()).ok();
        if mt != self.in_mtime {
            self.in_mtime = mt;
            let mut names: Vec<String> = std::fs::read_dir(&dir).map(|it| it.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.ends_with(".json")).collect()).unwrap_or_default();
            names.sort();
            let fresh: Vec<String> = names.iter().rev().take(if seed { 8 } else { 20 }).filter(|n| !self.in_seen.contains(*n)).cloned().collect();
            for n in names.iter().rev().take(200) {
                self.in_seen.insert(n.clone());
            }
            for n in fresh {
                if let Ok(m) = crate::inbox::read_in(&dir.join(&n)) {
                    let tag = if m.channel.as_deref() == Some("telegram") { "TELEGRAM" } else { "ZALO" };
                    let s = match &m.group_name {
                        Some(g) if m.peer_bot => format!("← bot khác {} · {}", cut_name(&m.from_name), cut_name(g)),
                        Some(g) => format!("← anh tag bot · {}", cut_name(g)),
                        None => "← tin nhắn của anh".to_string(),
                    };
                    add.push((m.ts, tag, s, false));
                }
            }
        }
        // 3) bot gui di: file outbox xuat hien roi bien mat = da gui
        let ob = paths::outbox();
        let now_names: std::collections::HashSet<String> = std::fs::read_dir(&ob).map(|it| it.filter_map(|e| e.ok()).filter(|e| e.path().is_file()).map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.ends_with(".json")).collect()).unwrap_or_default();
        for n in &now_names {
            if !self.out_seen.contains_key(n) {
                let v = read_json_any(&ob.join(n)).unwrap_or_default();
                let to = v["to_contact"].as_str().unwrap_or("");
                let s = if v["type"].as_str() == Some("ask") {
                    "→ hỏi anh chọn phương án".to_string()
                } else if let Some(g) = to.strip_prefix("group:") {
                    format!("→ gửi vào group {}", cut_name(&cfg.group_allowed(g).map(|x| x.name.clone()).unwrap_or_else(|| "?".into())))
                } else if !to.is_empty() {
                    "→ nhắn người trong danh bạ".to_string()
                } else {
                    "→ trả lời anh".to_string()
                };
                self.out_seen.insert(n.clone(), ("ZALO", s));
            }
        }
        let gone: Vec<String> = self.out_seen.keys().filter(|k| !now_names.contains(*k)).cloned().collect();
        for k in gone {
            if let Some((tag, s)) = self.out_seen.remove(&k) {
                if !seed {
                    add.push((Local::now().timestamp_millis(), tag, s, false));
                }
            }
        }
        // 4) doi trang thai
        let snap = FeedSnap {
            zalo: d.zalo,
            tg: d.tg,
            primary: d.primary_state,
            brain: d.brain_ok,
            sentry: d.sentry.is_some(),
            busy: d.busy.is_some(),
            sys: sys.clone(),
            tasks: d.task_items.iter().filter(|t| !t.id.is_empty()).map(|t| (t.id.clone(), if t.done { "x".into() } else { String::new() })).collect(),
            cpu_hi: d.cpu > 0.9,
            ram_hi: d.ram > 0.9,
        };
        let now = Local::now().timestamp_millis();
        if let Some(p) = self.prev.clone().filter(|p| *p != snap) {
            if p.zalo != snap.zalo {
                add.push((now, "ZALO", if snap.zalo { "đã kết nối".into() } else { "mất kết nối".into() }, !snap.zalo));
            }
            if p.tg != snap.tg && snap.tg.is_some() {
                add.push((now, "TELEGRAM", if snap.tg == Some(true) { "đã kết nối".into() } else { "mất kết nối".into() }, snap.tg != Some(true)));
            }
            if p.primary != snap.primary {
                let s = match snap.primary { 0 => "đang ngủ", 1 => "sẵn sàng nhận lệnh", _ => "đang xử lý việc" };
                add.push((now, "PRIMARY", s.into(), snap.primary == 0));
            }
            if p.brain != snap.brain {
                add.push((now, "BRAIN", if snap.brain { "brain trực tuyến".into() } else { "mất kết nối brain".into() }, !snap.brain));
            }
            if p.sentry != snap.sentry {
                add.push((now, "CANH PHÒNG", if snap.sentry { "bật".into() } else { "tắt".into() }, false));
            }
            if p.busy != snap.busy {
                add.push((now, "CHẾ ĐỘ BẬN", if snap.busy { "bật".into() } else { "tắt".into() }, false));
            }
            if p.sys != snap.sys {
                match (&p.sys, &snap.sys) {
                    (_, Some(s)) => add.push((now, "HỆ THỐNG", s.to_lowercase(), false)),
                    (Some(s), None) => add.push((now, "HỆ THỐNG", format!("xong: {}", s.to_lowercase()), false)),
                    _ => {}
                }
            }
            let old: HashMap<&String, &String> = p.tasks.iter().map(|(a, b)| (a, b)).collect();
            for (id, st) in &snap.tasks {
                match old.get(id) {
                    None => add.push((now, "VIỆC", format!("mở việc {id}"), false)),
                    Some(o) if o.is_empty() && !st.is_empty() => add.push((now, "VIỆC", format!("xong việc {id}"), false)),
                    _ => {}
                }
            }
            if !p.cpu_hi && snap.cpu_hi {
                add.push((now, "CPU", "vượt 90%".into(), true));
            }
            if !p.ram_hi && snap.ram_hi {
                add.push((now, "BỘ NHỚ", "vượt 90%".into(), true));
            }
        }
        self.prev = Some(snap);
        add.sort_by_key(|a| a.0);
        if seed {
            add.retain(|a| a.0 >= day_ago);
            let skip = add.len().saturating_sub(14);
            for (t, tag, s, w) in add.into_iter().skip(skip) {
                self.push(t, tag, s, w);
            }
            // dong cu hien ngay, chi go dong cuoi
            self.typing = self.lines.len().saturating_sub(1);
            self.typed = 0.0;
            self.seeded = true;
        } else {
            for (t, tag, s, w) in add {
                self.push(t, tag, s, w);
            }
        }
    }
}

pub(super) fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

impl Hud {
    /// Ve o LUONG SU KIEN; `hk` = do hien (0 an .. 1 hien het), truot nguoc chieu lich
    pub(super) fn draw_feed(&mut self, p: &egui::Painter, r: Rect, ty: Ty, hk: f32) {
        if hk <= 0.0 || r.width() < ty.b * 10.0 || r.height() < ty.b * 8.0 {
            return;
        }
        let e = ease(1.0 - hk);
        let rr = r.translate(Vec2::new(-e * r.width() * 0.6, 0.0));
        let mut q = p.clone();
        q.multiply_opacity(1.0 - e);
        let p = &q;
        let t = p.ctx().input(|i| i.time);
        let calm = reduce_motion();
        // nhip go: ~38 ky tu/giay, dong cho nhieu thi go nhanh hon
        let dt = (t - self.feed.last_t).clamp(0.0, 0.1) as f32;
        self.feed.last_t = t;
        let n = self.feed.lines.len();
        if calm {
            self.feed.typing = n;
        } else if self.feed.typing < n {
            let backlog = (n - self.feed.typing) as f32;
            self.feed.typed += dt * 38.0 * backlog.max(1.0).min(4.0);
            let len = self.feed.lines[self.feed.typing].text.chars().count() as f32 + 18.0;
            if self.feed.typed >= len {
                self.feed.typing += 1;
                self.feed.typed = 0.0;
            }
        }
        // khung + LIVE
        let lw = text_w(p, "● LIVE", ty.small(), ty.gap());
        let inn = frame_r(p, rr, "LUỒNG SỰ KIỆN", false, ty, lw + ty.b);
        let yt = rr.top() + ty.head_h() * 0.45;
        let on = calm || (t * 1.2).fract() < 0.65;
        spaced(p, Pos2::new(rr.right() - ty.pad(), yt), Align2::RIGHT_CENTER, "● LIVE", ty.small(), if on { c(235) } else { c(110) }, ty.gap());
        // vach quet nhe (kieu man CRT), khong ve tren chu
        let mut y = inn.top();
        while y < inn.bottom() {
            p.line_segment([Pos2::new(inn.left(), y), Pos2::new(inn.right(), y)], Stroke::new(1.0, c(7)));
            y += 4.0;
        }
        let fs = ty.small() * 0.98;
        let lh = fs * 1.62;
        let cw = p.layout_no_wrap("0".into(), mono(fs), Color32::WHITE).size().x.max(1.0);
        let cols = ((inn.width() / cw).floor() as usize).max(20);
        let tagw = 10usize;
        let room = cols.saturating_sub(9 + tagw + 1);
        let fit_rows = ((inn.height() / lh).floor() as usize).max(1);
        let vis = self.feed.typing.min(n.saturating_sub(1)) + 1;
        let vis = if n == 0 { 0 } else { vis };
        let start = vis.saturating_sub(fit_rows.saturating_sub(1));
        let mut yy = inn.top() + lh * 0.5;
        if n == 0 {
            p.text(Pos2::new(inn.left(), yy), Align2::LEFT_CENTER, "> chờ sự kiện đầu tiên", mono(fs), c(160));
            yy += lh;
        }
        let mut cursor_at: Option<Pos2> = None;
        for i in start..vis {
            let ln = self.feed.lines[i].clone();
            let full: String = {
                let tm = chrono::DateTime::from_timestamp_millis(ln.at).map(|d| d.with_timezone(&Local).format("%H:%M:%S").to_string()).unwrap_or_default();
                let tag: String = ln.tag.chars().take(tagw).collect();
                let pad = " ".repeat(tagw.saturating_sub(tag.chars().count()));
                let body: String = if ln.text.chars().count() > room { format!("{}…", ln.text.chars().take(room.saturating_sub(1)).collect::<String>()) } else { ln.text.clone() };
                format!("{tm} {tag}{pad} {body}")
            };
            let shown = if i == self.feed.typing && !calm { (self.feed.typed as usize).min(full.chars().count()) } else { full.chars().count() };
            // to mau tung phan: gio (mo) / nhan (accent hoac cam canh bao) / noi dung
            let mut job = LayoutJob::default();
            let fmt = |col: Color32| TextFormat { font_id: mono(fs), color: col, ..Default::default() };
            let chars: Vec<char> = full.chars().collect();
            let seg = |a: usize, b: usize| chars[a.min(shown)..b.min(shown)].iter().collect::<String>();
            let newest = i + 1 == vis;
            job.append(&seg(0, 9), 0.0, fmt(c(if newest { 190 } else { 130 })));
            job.append(&seg(9, 9 + tagw + 1), 0.0, fmt(if ln.warn { rgb(WARM, 240) } else { c(if newest { 255 } else { 200 }) }));
            job.append(&seg(9 + tagw + 1, chars.len()), 0.0, fmt(if newest { white(245) } else { white(185) }));
            let g = p.layout_job(job);
            let pos = Pos2::new(inn.left(), yy - g.size().y / 2.0);
            let w = g.size().x;
            p.galley(pos, g, Color32::WHITE);
            if i == self.feed.typing.min(n.saturating_sub(1)) || newest {
                cursor_at = Some(Pos2::new(inn.left() + w + cw * 0.2, yy));
            }
            yy += lh;
        }
        // con tro nhay o cuoi dong moi nhat; het chu cho thi dong "> _" nhay
        let blink = calm || (t * 1.6).fract() < 0.55;
        let cur = if self.feed.typing >= n { Pos2::new(inn.left(), yy.min(inn.bottom() - lh * 0.5)) } else { cursor_at.unwrap_or(Pos2::new(inn.left(), yy)) };
        if self.feed.typing >= n && yy < inn.bottom() {
            p.text(cur, Align2::LEFT_CENTER, ">", mono(fs), c(200));
            if blink {
                p.rect_filled(Rect::from_center_size(Pos2::new(cur.x + cw * 1.9, cur.y), Vec2::new(cw * 0.9, fs * 1.05)), 0.0, c(220));
            }
        } else if blink {
            p.rect_filled(Rect::from_center_size(Pos2::new(cur.x + cw * 0.45, cur.y), Vec2::new(cw * 0.9, fs * 1.05)), 0.0, c(220));
        }
    }
}
