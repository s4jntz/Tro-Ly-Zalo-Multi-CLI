//! t113 P1: chuyển nguyên từ src/kb.rs của lõi sang plugin kb (DLL).
//! Knowledge Base (brain/knowledge) — anh yeu cau 14/12/2026 (,
//! duyet = phuong an 2).
//! - KB chinh: knowledge/*.md ; muc rieng tu: knowledge/rieng/*.md ; cho duyet: knowledge/_cho-duyet/*.md
//! - Sua: ban cu vao _history/ ; xoa / bo: chuyen vao _history/ (khong xoa vinh vien) ; moi thay doi ghi _log.md
//! - Moi muc co dau muc: nguon: / kiem luc: / muc tin cay: / xem lai: (YYYY-MM-DD)
use agentbot::config::Config;
use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};

pub const PENDING: &str = "_cho-duyet";
pub const HISTORY: &str = "_history";
pub const PRIVATE: &str = "rieng";
const SKIP: [&str; 2] = ["README.md", "_log.md"];

pub fn dir(cfg: &Config) -> PathBuf {
    agentbot::brain::dir(cfg).join("knowledge")
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Entry {
    /// duong dan tuong doi trong knowledge, dau '/', vd "apple.md", "rieng/gia-net.md", "_cho-duyet/x.md"
    pub rel: String,
    pub desc: String,
    pub source: String,
    pub checked: String,
    pub trust: String,
    pub review: String,
    pub private: bool,
    pub pending: bool,
    /// da toi / qua ngay "xem lai"
    pub due: bool,
}

impl Entry {
    pub fn name(&self) -> &str {
        self.rel.rsplit('/').next().unwrap_or(&self.rel).trim_end_matches(".md")
    }
}

/// Doc dau muc tu noi dung file (40 dong dau)
pub fn parse(rel: &str, text: &str, today: chrono::NaiveDate) -> Entry {
    let mut e = Entry { rel: rel.to_string(), private: rel.starts_with(&format!("{PRIVATE}/")), pending: rel.starts_with(&format!("{PENDING}/")), ..Default::default() };
    for line in text.lines().take(40) {
        let l = line.trim();
        if e.desc.is_empty() {
            if let Some(d) = l.strip_prefix('>') {
                e.desc = d.trim().to_string();
                continue;
            }
        }
        let l2 = l.trim_start_matches(['-', '*', ' ']).replace("**", "");
        let low = l2.to_lowercase();
        let val = |k: &str| -> Option<String> { low.starts_with(k).then(|| l2.get(k.len()..).unwrap_or("").trim_start_matches([':', ' ']).trim().to_string()) };
        if let Some(v) = val("nguồn") {
            e.source = v;
        } else if let Some(v) = val("kiểm lúc") {
            e.checked = v;
        } else if let Some(v) = val("mức tin cậy") {
            e.trust = v;
        } else if let Some(v) = val("xem lại") {
            e.review = v;
        }
    }
    e.due = e.review.get(..10).and_then(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()).is_some_and(|d| d <= today);
    e
}

fn today() -> chrono::NaiveDate {
    chrono::Local::now().date_naive()
}

fn scan(root: &Path, sub: &str, out: &mut Vec<Entry>) {
    let d = if sub.is_empty() { root.to_path_buf() } else { root.join(sub) };
    let Ok(rd) = std::fs::read_dir(&d) else { return };
    for f in rd.flatten() {
        let n = f.file_name().to_string_lossy().to_string();
        if !n.to_lowercase().ends_with(".md") || SKIP.contains(&n.as_str()) || !f.path().is_file() {
            continue;
        }
        let rel = if sub.is_empty() { n.clone() } else { format!("{sub}/{n}") };
        let text = std::fs::read_to_string(f.path()).unwrap_or_default();
        out.push(parse(&rel, &text, today()));
    }
}

/// Tat ca muc: KB chinh + rieng + cho duyet (sap xep theo ten)
pub fn list(cfg: &Config) -> Vec<Entry> {
    let root = dir(cfg);
    let mut v = vec![];
    scan(&root, "", &mut v);
    scan(&root, PRIVATE, &mut v);
    scan(&root, PENDING, &mut v);
    v.sort_by_key(|a| (a.pending, a.rel.to_lowercase()));
    v
}

/// Chi cho phep: "x.md", "rieng/x.md", "_cho-duyet/x.md"; ten chi gom chu, so, - _ . (khong "..")
pub fn check_rel(rel: &str) -> Result<()> {
    let parts: Vec<&str> = rel.split('/').collect();
    let (sub, name) = match parts.as_slice() {
        [n] => ("", *n),
        [s, n] => (*s, *n),
        _ => bail!("đường dẫn KB không hợp lệ: {rel}"),
    };
    if !(sub.is_empty() || sub == PRIVATE || sub == PENDING) {
        bail!("thư mục KB không hợp lệ: {sub}");
    }
    let stem = name.strip_suffix(".md").unwrap_or("");
    if stem.is_empty() || stem.contains("..") || !stem.starts_with(|c: char| c.is_ascii_alphanumeric()) || !stem.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) || SKIP.contains(&name) {
        bail!("tên file KB không hợp lệ: {name}");
    }
    Ok(())
}

/// Tieu de tieng Viet -> ten file: "Mạng gia đình" -> "mang-gia-dinh"
pub fn slug(title: &str) -> String {
    let map = |c: char| -> char {
        let s = "àáảãạăằắẳẵặâầấẩẫậ|èéẻẽẹêềếểễệ|ìíỉĩị|òóỏõọôồốổỗộơờớởỡợ|ùúủũụưừứửữự|ỳýỷỹỵ|đ";
        let base = ['a', 'e', 'i', 'o', 'u', 'y', 'd'];
        for (i, grp) in s.split('|').enumerate() {
            if grp.contains(c) {
                return base[i];
            }
        }
        c
    };
    let mut out = String::new();
    for c in title.to_lowercase().chars().map(map) {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.trim_matches('-').chars().take(60).collect()
}

fn stamp() -> String {
    chrono::Local::now().format("%Y%m%d-%H%M%S").to_string()
}

/// Ghi 1 dong nhat ky: ai, luc nao, viec gi, vi sao
pub fn log(cfg: &Config, who: &str, what: &str, why: &str) -> Result<()> {
    use std::io::Write;
    let p = dir(cfg).join("_log.md");
    let new = !p.exists();
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&p).with_context(|| format!("mở {}", p.display()))?;
    if new {
        writeln!(f, "> Nhật ký thay đổi Knowledge Base (ai, lúc nào, việc gì, vì sao)\n")?;
    }
    let why = why.trim().replace('\n', " ");
    writeln!(f, "- {} · {} · {}{}", chrono::Local::now().format("%Y-%m-%d %H:%M"), who.trim(), what.trim(), if why.is_empty() { String::new() } else { format!(" · vì: {why}") })?;
    Ok(())
}

/// Chuyen file vao _history voi hau to (giu ban cu)
fn to_history(cfg: &Config, rel: &str, tag: &str, copy: bool) -> Result<PathBuf> {
    let root = dir(cfg);
    let src = root.join(rel);
    let h = root.join(HISTORY);
    std::fs::create_dir_all(&h)?;
    let stem = rel.replace('/', "__").trim_end_matches(".md").to_string();
    let mut dst = h.join(format!("{stem}.{}{tag}.md", stamp()));
    let mut k = 2;
    while dst.exists() {
        dst = h.join(format!("{stem}.{}{tag}-{k}.md", stamp()));
        k += 1;
    }
    if copy {
        std::fs::copy(&src, &dst)?;
    } else {
        std::fs::rename(&src, &dst).or_else(|_| std::fs::copy(&src, &dst).and_then(|_| std::fs::remove_file(&src)))?;
    }
    Ok(dst)
}

pub fn read(cfg: &Config, rel: &str) -> Result<String> {
    check_rel(rel)?;
    Ok(std::fs::read_to_string(dir(cfg).join(rel))?)
}

/// Luu (tao moi hoac sua). Sua: ban cu vao _history. Ghi _log.md.
pub fn save(cfg: &Config, rel: &str, text: &str, who: &str, why: &str) -> Result<()> {
    check_rel(rel)?;
    let p = dir(cfg).join(rel);
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    let existed = p.exists();
    if existed {
        if std::fs::read_to_string(&p).unwrap_or_default() == text {
            return Ok(());
        }
        to_history(cfg, rel, "", true)?;
    }
    std::fs::write(&p, text)?;
    log(cfg, who, &format!("{} {rel}", if existed { "sửa" } else { "thêm" }), why)
}

/// Xoa = chuyen vao _history (khong xoa vinh vien)
pub fn delete(cfg: &Config, rel: &str, who: &str, why: &str) -> Result<()> {
    check_rel(rel)?;
    to_history(cfg, rel, "-xoa", false)?;
    log(cfg, who, &format!("xoá {rel} (chuyển vào {HISTORY}/)"), why)
}

/// Duyet: _cho-duyet/x.md -> x.md (neu da co x.md thi ban cu vao _history)
pub fn approve(cfg: &Config, rel: &str, who: &str) -> Result<String> {
    check_rel(rel)?;
    let Some(name) = rel.strip_prefix(&format!("{PENDING}/")) else { bail!("{rel} không nằm trong {PENDING}/") };
    let root = dir(cfg);
    if root.join(name).exists() {
        to_history(cfg, name, "", false)?;
    }
    std::fs::rename(root.join(rel), root.join(name))?;
    log(cfg, who, &format!("duyệt {rel} → {name}"), "")?;
    Ok(name.to_string())
}

/// Bo: _cho-duyet/x.md -> _history (giu lai de tra cuu)
pub fn reject(cfg: &Config, rel: &str, who: &str, why: &str) -> Result<()> {
    check_rel(rel)?;
    if !rel.starts_with(&format!("{PENDING}/")) {
        bail!("{rel} không nằm trong {PENDING}/");
    }
    to_history(cfg, rel, "-bo", false)?;
    log(cfg, who, &format!("bỏ {rel} (chuyển vào {HISTORY}/)"), why)
}

/// Mau cho muc moi
pub fn template(title: &str, source: &str, trust: &str) -> String {
    format!(
        "> {title}\n\n- nguồn: {source}\n- kiểm lúc: {}\n- mức tin cậy: {trust}\n- xem lại: \n\n# {title}\n\n",
        chrono::Local::now().format("%Y-%m-%d")
    )
}

/// Muc luc cho dau phien Primary (ngan gon)
pub fn index(cfg: &Config) -> String {
    let all = list(cfg);
    let root = dir(cfg);
    let main: Vec<&Entry> = all.iter().filter(|e| !e.pending).collect();
    let pend = all.iter().filter(|e| e.pending).count();
    let due = main.iter().filter(|e| e.due).count();
    let mut s = format!("\nKNOWLEDGE BASE ({}): {} mục, {} chờ anh duyệt, {} đến hạn xem lại. Quy tắc trong README.md của thư mục (chỉ ghi điều đã kiểm chứng; tri thức tự tìm -> {PENDING}/ chờ anh duyệt; mục trong {PRIVATE}/ không bao giờ nêu trong group).\n", root.display(), main.len(), pend, due);
    for e in main.iter().take(40) {
        s.push_str(&format!("- {}{}{} — {}\n", e.rel, if e.private { " [riêng]" } else { "" }, if e.due { " [đến hạn xem lại]" } else { "" }, if e.desc.is_empty() { "(chưa có mô tả)" } else { &e.desc }));
    }
    if main.len() > 40 {
        s.push_str(&format!("… và {} mục nữa (`agentbot.exe kb list`)\n", main.len() - 40));
    }
    s
}

/// Kiem lai dinh ky (moi tuan 1 lan): co muc den han "xem lai" thi them 1 viec cho Primary.
/// KHONG tu sua noi dung (anh dan 14/12/2026). Tra ve id viec vua them.
pub fn weekly_review(cfg: &Config) -> Option<String> {
    use chrono::Datelike;
    let wk = {
        let d = today().iso_week();
        format!("{}-W{:02}", d.year(), d.week())
    };
    let f = agentbot::paths::state().join("kb-review-week.txt");
    if std::fs::read_to_string(&f).is_ok_and(|s| s.trim() == wk) || !dir(cfg).is_dir() {
        return None;
    }
    let due: Vec<Entry> = list(cfg).into_iter().filter(|e| e.due && !e.pending).collect();
    let _ = std::fs::write(&f, &wk);
    if due.is_empty() {
        return None;
    }
    let names: Vec<&str> = due.iter().map(|e| e.rel.as_str()).collect();
    let text = format!(
        "KB kiểm lại định kỳ ({wk}): {} mục đến hạn xem lại: {}. Kiểm lại với nguồn; điều mới tìm được ghi vào {PENDING}/ chờ anh duyệt, KHÔNG tự sửa mục chính.",
        due.len(),
        names.join(", ")
    );
    agentbot::memstore::task_add(cfg, &text, "", "primary", "moi").ok().map(|t| t.id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg_in(tmp: &Path) -> Config {
        Config { brain_dir: tmp.to_path_buf(), ..Default::default() }
    }

    #[test]
    fn parse_meta_and_due() {
        let t = "> Mạng nhà anh\n\n- nguồn: anh dạy (m1)\n- **kiểm lúc:** 2026-12-14\n- mức tin cậy: anh xác nhận\n- xem lại: 2026-12-10\n";
        let e = parse("rieng/mang.md", t, chrono::NaiveDate::from_ymd_opt(2026, 12, 14).unwrap());
        assert_eq!(e.desc, "Mạng nhà anh");
        assert_eq!(e.source, "anh dạy (m1)");
        assert_eq!(e.checked, "2026-12-14");
        assert_eq!(e.trust, "anh xác nhận");
        assert!(e.due && e.private && !e.pending);
        let e2 = parse("x.md", "- xem lại: 2027-01-01", chrono::NaiveDate::from_ymd_opt(2026, 12, 14).unwrap());
        assert!(!e2.due);
    }

    #[test]
    fn rel_rules() {
        assert!(check_rel("apple-macbook.md").is_ok());
        assert!(check_rel("rieng/gia_net.md").is_ok());
        assert!(check_rel("_cho-duyet/x.md").is_ok());
        for bad in ["../x.md", "a/b/c.md", "_history/x.md", "x.txt", "README.md", "_log.md", "rieng/..md", "a b.md", ""] {
            assert!(check_rel(bad).is_err(), "{bad}");
        }
        assert_eq!(slug("Mạng gia đình / Wi-Fi"), "mang-gia-dinh-wi-fi");
    }

    #[test]
    fn save_history_delete_approve_reject() {
        let tmp = std::env::temp_dir().join(format!("kbtest-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("knowledge")).unwrap();
        let cfg = cfg_in(&tmp);
        save(&cfg, "a.md", "> A\nv1", "HUD (anh)", "thêm").unwrap();
        save(&cfg, "a.md", "> A\nv2", "HUD (anh)", "sửa").unwrap();
        let hist = || std::fs::read_dir(tmp.join("knowledge/_history")).map(|r| r.count()).unwrap_or(0);
        assert_eq!(hist(), 1);
        assert_eq!(read(&cfg, "a.md").unwrap(), "> A\nv2");
        // duyet: de len muc cu, muc cu vao history
        save(&cfg, "_cho-duyet/a.md", "> A\nv3", "Primary", "tự tìm").unwrap();
        assert_eq!(list(&cfg).iter().filter(|e| e.pending).count(), 1);
        approve(&cfg, "_cho-duyet/a.md", "HUD (anh)").unwrap();
        assert_eq!(read(&cfg, "a.md").unwrap(), "> A\nv3");
        assert_eq!(hist(), 2);
        save(&cfg, "_cho-duyet/b.md", "> B", "Primary", "").unwrap();
        reject(&cfg, "_cho-duyet/b.md", "HUD (anh)", "sai").unwrap();
        delete(&cfg, "a.md", "HUD (anh)", "không cần").unwrap();
        assert!(list(&cfg).is_empty());
        assert_eq!(hist(), 4);
        let lg = std::fs::read_to_string(tmp.join("knowledge/_log.md")).unwrap();
        assert!(lg.contains("thêm a.md") && lg.contains("sửa a.md") && lg.contains("duyệt _cho-duyet/a.md") && lg.contains("bỏ _cho-duyet/b.md") && lg.contains("xoá a.md"));
        assert!(approve(&cfg, "a.md", "x").is_err());
        let _ = std::fs::remove_dir_all(&tmp);
    }
}

// ---------------------------------------------------------------------------------------------
// NAP TRI THUC (anh yeu cau 14/12/2026): anh dan link web / GitHub / YouTube
// hoac go doan van tren HUD -> 1 tin kenh "hud" cho Primary. Primary lay ve, tom tat, `kb add` kem
// --because <id tin> (doan van anh day = --direct). Tien trinh doc tu _log.md + tra loi "KB LỖI: ...".

/// Loai nguon nap
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Auto,
    Web,
    Github,
    Youtube,
    Teach,
}

impl Kind {
    pub const ALL: [Kind; 5] = [Kind::Auto, Kind::Web, Kind::Github, Kind::Youtube, Kind::Teach];
    pub fn label(self) -> &'static str {
        match self {
            Kind::Auto => "Tự nhận",
            Kind::Web => "Trang web",
            Kind::Github => "GitHub",
            Kind::Youtube => "YouTube",
            Kind::Teach => "Anh dạy (đoạn văn)",
        }
    }
    /// ten trong tin gui Primary
    pub fn tag(self) -> &'static str {
        match self {
            Kind::Auto | Kind::Web => "web",
            Kind::Github => "github",
            Kind::Youtube => "youtube",
            Kind::Teach => "anh-day",
        }
    }
    pub fn from_tag(t: &str) -> Kind {
        match t {
            "github" => Kind::Github,
            "youtube" => Kind::Youtube,
            "anh-day" => Kind::Teach,
            _ => Kind::Web,
        }
    }
}

/// Tu nhan loai tu noi dung anh dan
pub fn detect(s: &str) -> Kind {
    let t = s.trim();
    let first = t.split_whitespace().next().unwrap_or("").to_lowercase();
    let is_url = first.starts_with("http://") || first.starts_with("https://") || first.starts_with("www.");
    if !is_url || t.lines().count() > 1 && t.split_whitespace().count() > 3 {
        return Kind::Teach;
    }
    let host = first.trim_start_matches("https://").trim_start_matches("http://").trim_start_matches("www.").split(['/', '?', '#']).next().unwrap_or("").to_string();
    if host == "github.com" || host.ends_with(".github.com") || host == "raw.githubusercontent.com" {
        Kind::Github
    } else if host == "youtube.com" || host.ends_with(".youtube.com") || host == "youtu.be" {
        Kind::Youtube
    } else {
        Kind::Web
    }
}

/// Noi dung tin kenh "hud" gui Primary. Dong 1 co dinh de Primary nhan ra:
/// `KB nạp · loại: <web|github|youtube|anh-day> · riêng tư: <có|không>` ; tu dong 2 = link hoac doan van.
pub fn intake_text(kind: Kind, private: bool, content: &str) -> String {
    format!("KB nạp · loại: {} · riêng tư: {}\n{}", kind.tag(), if private { "có" } else { "không" }, content.trim())
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Intake {
    pub id: String,
    pub kind: String,
    pub private: bool,
    pub src: String,
    pub ts: i64,
}

fn intake_file() -> PathBuf {
    agentbot::paths::state().join("kb-intake.jsonl")
}

/// Ghi lai 1 lan nap (giu 50 lan gan nhat)
pub fn intake_record(id: &str, kind: Kind, private: bool, content: &str) -> Result<()> {
    let mut v = intakes(50);
    v.reverse();
    let src: String = content.trim().chars().take(300).collect();
    v.push(Intake { id: id.to_string(), kind: kind.tag().to_string(), private, src, ts: chrono::Local::now().timestamp() });
    let start = v.len().saturating_sub(50);
    let body: String = v[start..].iter().filter_map(|i| serde_json::to_string(i).ok()).map(|l| l + "\n").collect();
    std::fs::write(intake_file(), body).context("ghi kb-intake.jsonl")
}

/// Cac lan nap, moi nhat truoc
pub fn intakes(n: usize) -> Vec<Intake> {
    let Ok(t) = std::fs::read_to_string(intake_file()) else { return vec![] };
    let mut v: Vec<Intake> = t.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    v.reverse();
    v.truncate(n);
    v
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum IntakeState {
    /// Primary chua ghi gi
    Fetching,
    /// da vao _cho-duyet, cho anh duyet
    Pending(String),
    /// da vao KB chinh (anh day truc tiep hoac anh da duyet)
    InKb(String),
    /// anh bo
    Rejected(String),
    /// Primary tra loi "KB LỖI: <ly do>"
    Failed(String),
}

/// Tim muc KB sinh ra tu tin `id` trong _log.md (Primary `kb add --because <id>`), theo doi duyet/bo sau do
pub fn intake_state(cfg: &Config, id: &str, log: &str, replies: &[String]) -> IntakeState {
    let tag = format!("tin {id}");
    let mut rel: Option<String> = None;
    for line in log.lines().filter(|l| l.contains(&tag)) {
        for verb in ["thêm ", "sửa "] {
            if let Some(i) = line.find(&format!(" · {verb}")) {
                let rest = &line[i + 3 + verb.len()..];
                rel = Some(rest.split(" · ").next().unwrap_or("").trim().to_string());
            }
        }
    }
    if let Some(rel) = rel.filter(|r| !r.is_empty()) {
        if !rel.starts_with(&format!("{PENDING}/")) {
            return IntakeState::InKb(rel);
        }
        for line in log.lines() {
            if let Some(i) = line.find(&format!(" · duyệt {rel} → ")) {
                let name = line[i + format!(" · duyệt {rel} → ").len()..].split(" · ").next().unwrap_or("").trim().to_string();
                return IntakeState::InKb(name);
            }
            if line.contains(&format!(" · bỏ {rel} ")) {
                return IntakeState::Rejected(rel);
            }
        }
        if dir(cfg).join(&rel).exists() {
            return IntakeState::Pending(rel);
        }
        return IntakeState::Rejected(rel);
    }
    for r in replies {
        let t = r.trim();
        if let Some(x) = t.strip_prefix("KB LỖI") {
            return IntakeState::Failed(x.trim_start_matches([':', ' ', '·', '-']).trim().to_string());
        }
    }
    IntakeState::Fetching
}

/// Noi dung _log.md (de tinh tien trinh)
pub fn log_text(cfg: &Config) -> String {
    std::fs::read_to_string(dir(cfg).join("_log.md")).unwrap_or_default()
}

/// Tra loi cua bot cho cac tin nap (outbox + outbox/sent HUD-*), theo id tin
pub fn replies_for(ids: &[String]) -> std::collections::HashMap<String, Vec<String>> {
    let mut out: std::collections::HashMap<String, Vec<String>> = Default::default();
    if ids.is_empty() {
        return out;
    }
    let want: std::collections::HashSet<&str> = ids.iter().map(|s| s.as_str()).collect();
    let mut files = vec![];
    for (d, hud_only) in [(agentbot::paths::outbox(), false), (agentbot::paths::outbox_sent(), true)] {
        if let Ok(rd) = std::fs::read_dir(d) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                if n.ends_with(".json") && (!hud_only || n.starts_with("HUD-")) {
                    files.push(e.path());
                }
            }
        }
    }
    for p in files {
        let Ok(b) = std::fs::read(&p) else { continue };
        let Ok(o) = serde_json::from_slice::<agentbot::inbox::OutMsg>(&b) else { continue };
        if want.contains(o.reply_to.as_str()) && o.to_contact.is_empty() {
            out.entry(o.reply_to.clone()).or_default().push(o.text.clone());
        }
    }
    out
}

#[cfg(test)]
mod intake_tests {
    use super::*;

    #[test]
    fn detect_kinds() {
        assert_eq!(detect("https://github.com/RFS-ADRENO/zca-js"), Kind::Github);
        assert_eq!(detect("https://raw.githubusercontent.com/a/b/main/README.md"), Kind::Github);
        assert_eq!(detect("https://youtu.be/abc"), Kind::Youtube);
        assert_eq!(detect("https://www.youtube.com/watch?v=x"), Kind::Youtube);
        assert_eq!(detect("https://vnexpress.net/abc"), Kind::Web);
        assert_eq!(detect("www.apple.com/vn"), Kind::Web);
        assert_eq!(detect("Mật khẩu wifi nhà là trên tủ lạnh"), Kind::Teach);
        assert_eq!(detect("https://github.com/x/y\nghi nhớ cái này giúp anh nhé thật kỹ"), Kind::Teach);
        assert!(intake_text(Kind::Github, true, " https://github.com/x/y ").starts_with("KB nạp · loại: github · riêng tư: có\nhttps://github.com/x/y"));
    }

    #[test]
    fn state_from_log() {
        let cfg = Config::default();
        let log = "- 2026-12-14 19:00 · Primary (tự tìm, chờ duyệt, nạp từ tin m1) · thêm _cho-duyet/zca.md · vì: anh nạp link\n\
                   - 2026-12-14 19:05 · Primary (anh dạy, tin m2) · thêm wifi.md\n\
                   - 2026-12-14 19:06 · Primary (tự tìm, chờ duyệt, nạp từ tin m3) · thêm _cho-duyet/a.md\n\
                   - 2026-12-14 19:07 · anh (HUD tại máy) · duyệt _cho-duyet/a.md → a.md\n\
                   - 2026-12-14 19:08 · Primary (tự tìm, chờ duyệt, nạp từ tin m5) · thêm _cho-duyet/b.md\n\
                   - 2026-12-14 19:09 · anh (HUD tại máy) · bỏ _cho-duyet/b.md (chuyển vào _history/)\n";
        assert_eq!(intake_state(&cfg, "m2", log, &[]), IntakeState::InKb("wifi.md".into()));
        assert_eq!(intake_state(&cfg, "m3", log, &[]), IntakeState::InKb("a.md".into()));
        assert_eq!(intake_state(&cfg, "m5", log, &[]), IntakeState::Rejected("_cho-duyet/b.md".into()));
        assert_eq!(intake_state(&cfg, "m4", log, &["KB LỖI: repo riêng tư, chưa có gh".into()]), IntakeState::Failed("repo riêng tư, chưa có gh".into()));
        assert_eq!(intake_state(&cfg, "m9", log, &["đang đọc".into()]), IntakeState::Fetching);
        // m1: file khong ton tai trong thu muc that -> coi nhu da bi bo/khong con
        assert!(matches!(intake_state(&cfg, "m1", log, &[]), IntakeState::Pending(_) | IntakeState::Rejected(_)));
    }
}
