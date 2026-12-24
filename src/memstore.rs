//! Bo nho phuong an 1 (anh chot 13/12/2026): Markdown chia tang tren NAS + file task co trang thai.
//! - memory/ghi-nho.md   : vung TIN CAY, chi ghi tu lenh cua anh (lenh `note --because <id tin anh>`).
//! - memory/tasks.jsonl  : viec co trang thai moi / dang_lam / cho_anh / xong / huy.
//! - memory/INDEX.md     : muc luc tu sinh (moi file 1 dong mo ta); file chi tiet chi doc khi can.

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use crate::config::Config;

pub const STATUSES: &[(&str, &str)] = &[("moi", "mới"), ("dang_lam", "đang làm"), ("cho_anh", "chờ anh"), ("xong", "xong"), ("huy", "huỷ")];

pub fn mem_dir(cfg: &Config) -> PathBuf {
    crate::brain::dir(cfg).join("memory")
}

fn now() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M").to_string()
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Task {
    pub id: String,
    pub status: String,
    pub text: String,
    /// id tin Zalo cua anh giao viec (neu co)
    #[serde(default)]
    pub msg: String,
    #[serde(default)]
    pub agent: String,
    pub created: String,
    pub updated: String,
    /// nhat ky: "2026-12-13 14:00 · dang_lam · ghi chu"
    #[serde(default)]
    pub log: Vec<String>,
}

fn tasks_file(cfg: &Config) -> PathBuf {
    mem_dir(cfg).join("tasks.jsonl")
}

pub fn load_tasks(cfg: &Config) -> Vec<Task> {
    std::fs::read_to_string(tasks_file(cfg)).unwrap_or_default().lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

/// Doc de SUA: doc loi hoac co dong hong -> bao loi, khong ghi de (truoc day 1 lan doc loi = mat het task)
fn load_tasks_strict(cfg: &Config) -> Result<Vec<Task>> {
    let f = tasks_file(cfg);
    let t = match std::fs::read_to_string(&f) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => bail!("không đọc được {}: {e} (chưa ghi gì để khỏi mất task)", f.display()),
    };
    t.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).map_err(|e| anyhow::anyhow!("{} có dòng hỏng ({e}): {}", f.display(), l.chars().take(80).collect::<String>())))
        .collect()
}

fn save_tasks(cfg: &Config, t: &[Task]) -> Result<()> {
    let body: String = t.iter().map(|x| serde_json::to_string(x).unwrap() + "\n").collect();
    crate::paths::write_atomic(&tasks_file(cfg), body.as_bytes())?;
    Ok(())
}

fn status_name(s: &str) -> &str {
    STATUSES.iter().find(|(k, _)| *k == s).map(|(_, v)| *v).unwrap_or(s)
}

fn norm_status(s: &str) -> Result<String> {
    let s = s.trim().to_lowercase().replace([' ', '-'], "_");
    let alias = match s.as_str() {
        "mới" | "new" => "moi",
        "đang_làm" | "doing" | "dang" => "dang_lam",
        "chờ_anh" | "cho" | "waiting" => "cho_anh",
        "done" | "xong_roi" => "xong",
        "huỷ" | "hủy" | "cancel" => "huy",
        x => x,
    };
    if !STATUSES.iter().any(|(k, _)| *k == alias) {
        bail!("trạng thái không hợp lệ: {s} (dùng: moi, dang_lam, cho_anh, xong, huy)");
    }
    Ok(alias.to_string())
}

pub fn task_add(cfg: &Config, text: &str, msg: &str, agent: &str, status: &str) -> Result<Task> {
    if text.trim().is_empty() {
        bail!("thiếu --text");
    }
    let mut all = load_tasks_strict(cfg)?;
    let n = all.iter().filter_map(|t| t.id.trim_start_matches('t').parse::<u32>().ok()).max().unwrap_or(0) + 1;
    let st = norm_status(status)?;
    let t = Task {
        id: format!("t{n:03}"),
        status: st.clone(),
        text: text.trim().into(),
        msg: msg.trim().into(),
        agent: agent.trim().into(),
        created: now(),
        updated: now(),
        log: vec![format!("{} · {st} · tạo", now())],
    };
    all.push(t.clone());
    save_tasks(cfg, &all)?;
    Ok(t)
}

pub fn task_update(cfg: &Config, id: &str, status: Option<&str>, note: &str, agent: Option<&str>) -> Result<Task> {
    let mut all = load_tasks_strict(cfg)?;
    let Some(t) = all.iter_mut().find(|t| t.id == id.trim()) else { bail!("không có task {id}") };
    if let Some(s) = status {
        t.status = norm_status(s)?;
    }
    if let Some(a) = agent {
        t.agent = a.trim().into();
    }
    t.updated = now();
    t.log.push(format!("{} · {} · {}", now(), t.status, note.trim()));
    if t.log.len() > 30 {
        t.log.drain(..t.log.len() - 30);
    }
    let out = t.clone();
    save_tasks(cfg, &all)?;
    Ok(out)
}

pub fn render_task(t: &Task, detail: bool) -> String {
    let mut s = format!("{} [{}] {}", t.id, status_name(&t.status), t.text);
    let mut meta = vec![];
    if !t.agent.is_empty() {
        meta.push(format!("agent {}", t.agent));
    }
    if !t.msg.is_empty() {
        meta.push(format!("tin {}", t.msg));
    }
    meta.push(format!("cập nhật {}", t.updated));
    s.push_str(&format!(" ({})", meta.join(", ")));
    if detail {
        for l in &t.log {
            s.push_str(&format!("\n    {l}"));
        }
    } else if let Some(l) = t.log.last() {
        let note = l.splitn(3, " · ").nth(2).unwrap_or("");
        if !note.is_empty() && note != "tạo" {
            s.push_str(&format!("\n    ↳ {note}"));
        }
    }
    s
}

/// Viec chua xong (moi / dang_lam / cho_anh)
pub fn open_tasks(cfg: &Config) -> Vec<Task> {
    load_tasks(cfg).into_iter().filter(|t| !matches!(t.status.as_str(), "xong" | "huy")).collect()
}

/// Ghi nho dai han: chi tu lenh cua anh (da kiem chu ky)
pub fn note(cfg: &Config, because: &str, text: &str) -> Result<()> {
    if text.trim().is_empty() {
        bail!("thiếu --text");
    }
    crate::primary_cli::owner_order(because)?;
    let f = mem_dir(cfg).join("ghi-nho.md");
    let mut cur = match std::fs::read_to_string(&f) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => bail!("không đọc được {}: {e} (chưa ghi để khỏi mất ghi nhớ cũ)", f.display()),
    };
    if !cur.is_empty() && !cur.ends_with('\n') {
        cur.push('\n');
    }
    cur.push_str(&format!("- [{} · {because}] {}\n", chrono::Local::now().format("%d/%m/%Y"), text.trim().replace('\n', " ")));
    crate::paths::write_atomic(&f, cur.as_bytes())?;
    Ok(())
}

/// Dong mo ta cua 1 file: dong "> ..." dau tien, hoac dong co chu dau tien
fn describe(p: &std::path::Path) -> String {
    let t = std::fs::read_to_string(p).unwrap_or_default();
    let line = t.lines().map(str::trim).find(|l| l.starts_with("> ")).or_else(|| t.lines().map(str::trim).find(|l| !l.is_empty())).unwrap_or("");
    let line = line.trim_start_matches(['>', '#', '-', ' ']);
    let mut d: String = line.chars().take(110).collect();
    if line.chars().count() > 110 {
        d.push('…');
    }
    d
}

/// Sinh lai memory/INDEX.md. Tra ve noi dung.
pub fn rebuild_index(cfg: &Config) -> String {
    let dir = mem_dir(cfg);
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.file_name().is_some_and(|n| n != "INDEX.md"))
        .collect();
    files.sort();
    let mut s = String::from("# Mục lục bộ nhớ (DCB tự sinh, đừng sửa tay)\n> Mỗi file 1 dòng. Chỉ mở file chi tiết khi việc cần tới. Muốn mô tả đẹp: dòng đầu file viết \"> mô tả\".\n\n");
    for p in files {
        let n = p.file_name().unwrap().to_string_lossy().to_string();
        let desc = match n.as_str() {
            "ghi-nho.md" => "ghi nhớ dài hạn TIN CẬY (chỉ ghi bằng lệnh note từ tin của anh) — đã nạp sẵn đầu phiên".into(),
            "tasks.jsonl" => "danh sách việc có trạng thái — xem bằng `agentbot.exe task list`".into(),
            _ => describe(&p),
        };
        let kb = std::fs::metadata(&p).map(|m| m.len().div_ceil(1024)).unwrap_or(0);
        s.push_str(&format!("- {n} ({kb} KB): {desc}\n"));
    }
    let _ = crate::paths::write_atomic(&dir.join("INDEX.md"), s.as_bytes());
    s
}

/// Chuyen viec-dang-cho.md (dinh dang cu) -> tasks.jsonl, doi ten file cu thanh .old (khong xoa)
pub fn migrate_old(cfg: &Config) -> Result<usize> {
    let dir = mem_dir(cfg);
    let old = dir.join("viec-dang-cho.md");
    let Ok(t) = std::fs::read_to_string(&old) else { return Ok(0) };
    let mut items: Vec<String> = vec![];
    for l in t.lines() {
        if let Some(x) = l.strip_prefix("- ") {
            items.push(x.trim().to_string());
        } else if l.starts_with("  ") && !l.trim().is_empty() {
            if let Some(last) = items.last_mut() {
                last.push_str(" | ");
                last.push_str(l.trim());
            }
        }
    }
    let n = items.len();
    for it in items {
        let msg = it.split(|c: char| !c.is_ascii_alphanumeric()).find(|w| w.starts_with('m') && w.len() > 15 && w[1..].chars().all(|c| c.is_ascii_digit())).unwrap_or("");
        task_add(cfg, &it, msg, "primary", "dang_lam")?;
    }
    std::fs::rename(&old, dir.join("viec-dang-cho.old.md"))?;
    Ok(n)
}

/// Khoi nap dau phien / sau compact (gon: < 200 dong)
pub fn session_block(cfg: &Config) -> String {
    let mut s = String::new();
    let open = open_tasks(cfg);
    s.push_str(&format!("\n--- VIỆC CHƯA XONG ({} việc · `agentbot.exe task list`) ---\n", open.len()));
    for t in open.iter().take(25) {
        s.push_str(&render_task(t, false));
        s.push('\n');
    }
    if open.len() > 25 {
        s.push_str(&format!("…và {} việc nữa (task list)\n", open.len() - 25));
    }
    let gn = crate::brain::read(cfg, std::path::Path::new("memory").join("ghi-nho.md")).unwrap_or_default();
    let lines: Vec<&str> = gn.lines().filter(|l| !l.trim().is_empty()).collect();
    s.push_str("\n--- GHI NHỚ DÀI HẠN (ghi-nho.md, vùng tin cậy) ---\n");
    let skip = lines.len().saturating_sub(60);
    if skip > 0 {
        s.push_str(&format!("(…{skip} dòng cũ hơn: đọc file)\n"));
    }
    for l in &lines[skip..] {
        s.push_str(l);
        s.push('\n');
    }
    s.push_str("\n--- MỤC LỤC memory/ (mở file khi cần) ---\n");
    let idx = rebuild_index(cfg);
    for l in idx.lines().filter(|l| l.starts_with("- ")).take(60) {
        s.push_str(l);
        s.push('\n');
    }
    s
}
