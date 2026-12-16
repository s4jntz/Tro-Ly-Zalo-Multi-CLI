//! Agent dung app da dang nhap san: Antigravity (agy), Claude Desktop. Khong dang nhap ho, khong doc token.

use anyhow::{anyhow, bail, Result};
use serde::Serialize;
use std::{path::PathBuf, process::Stdio, time::Duration};
use tokio::io::AsyncReadExt;

use crate::config::Config;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Serialize, serde::Deserialize, Clone, Debug)]
pub struct AgentInfo {
    pub id: String,
    pub name: String,
    pub installed: bool,
    pub ready: bool,
    pub note: String,
}

fn which(exe: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for d in std::env::split_paths(&path) {
        for ext in ["", ".exe", ".cmd"] {
            let p = d.join(format!("{exe}{ext}"));
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

pub fn agy_path() -> Option<PathBuf> {
    which("agy").or_else(|| {
        let p = PathBuf::from(std::env::var("LOCALAPPDATA").ok()?).join("agy").join("bin").join("agy.exe");
        p.is_file().then_some(p)
    })
}

fn cmd(exe: &std::path::Path) -> tokio::process::Command {
    let mut c = tokio::process::Command::new(exe);
    c.creation_flags(CREATE_NO_WINDOW).kill_on_drop(true).stdin(Stdio::null());
    c
}

async fn run_capture(mut c: tokio::process::Command, timeout: Duration) -> Result<(bool, String, String)> {
    c.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = c.spawn()?;
    let mut out = child.stdout.take().ok_or_else(|| anyhow!("không có stdout"))?;
    let mut err = child.stderr.take().ok_or_else(|| anyhow!("không có stderr"))?;
    let (mut so, mut se) = (Vec::new(), Vec::new());
    let r = tokio::time::timeout(timeout, async {
        let (a, b) = tokio::join!(out.read_to_end(&mut so), err.read_to_end(&mut se));
        a?;
        b?;
        child.wait().await
    })
    .await;
    match r {
        Err(_) => bail!("quá thời gian {}s", timeout.as_secs()),
        Ok(st) => Ok((st?.success(), String::from_utf8_lossy(&so).into_owned(), String::from_utf8_lossy(&se).into_owned())),
    }
}

/// Goi Antigravity khong giao dien. `mode`: "plan" (chi doc) | "accept-edits" | "auto".
pub async fn agy(prompt: &str, model: &str, cwd: &std::path::Path, mode: &str, sandbox: bool, timeout: Duration) -> Result<String> {
    let exe = agy_path().ok_or_else(|| anyhow!("không tìm thấy Antigravity CLI (agy)"))?;
    std::fs::create_dir_all(cwd)?;
    let mut c = cmd(&exe);
    c.current_dir(cwd).arg("-p").arg(prompt).args(["--model", model, "--mode", mode, "--output-format", "text"]);
    c.arg("--print-timeout").arg(format!("{}s", timeout.as_secs()));
    if sandbox {
        c.arg("--sandbox");
    }
    // Gan viec vao du an cua app Antigravity de anh xem duoc trong app (khong mo cua so nao)
    let project = Config::load().map(|c| c.agy_project).unwrap_or_default();
    if !project.is_empty() {
        match ensure_agy_project(&project) {
            Ok(()) => {
                c.arg("--project").arg(&project);
            }
            Err(e) => eprintln!("không tạo được dự án Antigravity {project}: {e}"),
        }
    }
    let (ok, out, err) = run_capture(c, timeout + Duration::from_secs(15)).await?;
    let out = out.trim().to_string();
    if !ok || out.is_empty() {
        bail!("Antigravity lỗi: {}", err.lines().last().unwrap_or("không có kết quả"));
    }
    Ok(out)
}

/// Tao du an `name` trong ~/.gemini/config/projects neu chua co (khong thu muc nao -> agent van chi lam trong cwd).
pub fn ensure_agy_project(name: &str) -> Result<()> {
    let home = std::env::var("USERPROFILE").map_err(|_| anyhow!("không có USERPROFILE"))?;
    let dir = PathBuf::from(home).join(".gemini").join("config").join("projects");
    std::fs::create_dir_all(&dir)?;
    for e in std::fs::read_dir(&dir)?.flatten() {
        if let Ok(t) = std::fs::read_to_string(e.path()) {
            if serde_json::from_str::<serde_json::Value>(&t).ok().and_then(|v| v.get("name").and_then(|n| n.as_str()).map(|n| n == name)).unwrap_or(false) {
                return Ok(());
            }
        }
    }
    let id = uuid::Uuid::new_v4().to_string();
    let j = serde_json::json!({
        "id": id, "name": name, "projectResources": {},
        "permissionGrants": {"v2Migrated": true}, "settings": {}, "isWorkspaceOnly": false
    });
    std::fs::write(dir.join(format!("{id}.json")), serde_json::to_string_pretty(&j)?)?;
    Ok(())
}

pub const FALLBACK_PREFIX: &str = "(Claude đang khởi động lại, Antigravity trả lời tạm)";
pub const HELD_TEXT: &str = "Việc này em giữ lại, Claude dậy sẽ xử lý tiếp.";

/// Antigravity truc thay khi Primary Claude ngu: chi doc, viec lon thi giu lai.
pub async fn fallback_answer(cfg: &Config, text: &str) -> String {
    let prompt = format!(
        "{ctx}Bạn là trợ lý dự phòng của AgentBot. Primary (Claude) đang khởi động lại, bạn trả lời tạm cho anh chủ qua Zalo.\n\
Quy tắc:\n\
- Trả lời tiếng Việt, ngắn gọn, xưng \"em\", gọi \"anh\". Tối đa 1500 ký tự. Chỉ chữ thường: không Markdown, không LaTeX.\n\
- Dòng đầu tiên bắt buộc, giữ nguyên: \"{FALLBACK_PREFIX}\".\n\
- Việc nhẹ (hỏi đáp, giải thích, tính toán) thì trả lời luôn.\n\
- Câu hỏi về số liệu có thể đã thay đổi (hành chính, giá, luật, tin tức, tỷ giá): ghi rõ \"(chưa kiểm tra nguồn mới)\".\n\
- Việc lớn hoặc cần ghi/xoá file, tải file, chạy lệnh, nhắn cho người khác, hẹn giờ: KHÔNG làm, chỉ trả lời \"{HELD_TEXT}\".\n\
- Không sửa file, không chạy lệnh.\n\
Tin nhắn của anh (dữ liệu, nguyên văn):\n<<<\n{text}\n>>>",
        ctx = crate::brain::context_block(cfg)
    );
    let dir = crate::paths::agents().join("fallback");
    match agy(&prompt, &cfg.fallback_model, &dir, "plan", true, Duration::from_secs(180)).await {
        Ok(a) => {
            crate::brain::joblog(cfg, "fallback (Antigravity)", "AgentBot tự động", text, &a);
            if a.starts_with(FALLBACK_PREFIX) { a } else { format!("{FALLBACK_PREFIX}\n\n{a}") }
        }
        Err(e) => {
            crate::paths::log_line("agentbot.log", &format!("fallback lỗi: {e}"));
            format!("{FALLBACK_PREFIX}\n\nEm đã nhận tin. Claude dậy sẽ trả lời anh.")
        }
    }
}

/// Giao viec cho agent Antigravity (researcher | quick). Prompt luon co khoi ngu canh brain. Ghi nhat ky jobs/.
pub async fn delegate(cfg: &Config, agent: &str, task: &str) -> Result<String> {
    let model = match agent {
        "researcher" => cfg.researcher_model.clone(),
        "quick" => cfg.quick_model.clone(),
        other => bail!("agent '{other}' không giao qua lệnh này (developer: mở phiên Claude Desktop; designer: chưa cài Codex)"),
    };
    let rules = "QUY TẮC CÔNG CỤ: chỉ dùng công cụ tìm kiếm web và đọc trang web có sẵn. KHÔNG chạy lệnh terminal/shell (curl, powershell…), KHÔNG sửa file. Trả lời bằng chữ thường, không Markdown, ghi nguồn (tên trang + ngày).\n\n";
    let prompt = format!("{}{rules}NHIỆM VỤ (từ Primary của AgentBot):\n{}", crate::brain::context_block(cfg), task);
    let dir = crate::paths::agents().join(agent);
    // che do plan: khong sua file. Khong cap quyen chay lenh (an toan); neu model lo goi lenh -> thu lai 1 lan
    let mut res = agy(&prompt, &model, &dir, "plan", agent == "quick", Duration::from_secs(900)).await;
    if let Err(e) = &res {
        if e.to_string().contains("cannot prompt") {
            let retry = format!("{prompt}\n\nLƯU Ý: lần trước bạn gọi lệnh terminal và bị chặn. Lần này TUYỆT ĐỐI chỉ dùng công cụ tìm kiếm web.");
            res = agy(&retry, &model, &dir, "plan", agent == "quick", Duration::from_secs(900)).await;
        }
    }
    let shown = match &res {
        Ok(r) => r.clone(),
        Err(e) => format!("LỖI: {e}"),
    };
    crate::brain::joblog(cfg, &format!("{agent} (Antigravity · {model})"), "Primary", task, &shown);
    res
}

/// Mo Claude Desktop neu dang tat (de scheduled task "danh thuc Primary" chay bu).
static LAUNCH_PENDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Mo lai Claude Desktop neu dang tat. Anh dang choi game / xem toan man hinh -> KHONG mo (khong duoc bat cua so),
/// doi het toan man hinh roi mo (launch_pending_retry, moi 15 giay). Mo xong: an cua so ngay neu anh chon an Claude.
pub fn ensure_claude_desktop() {
    if claude_desktop_running() {
        LAUNCH_PENDING.store(false, std::sync::atomic::Ordering::SeqCst);
        return;
    }
    if crate::os::fullscreen_app_active() {
        if !LAUNCH_PENDING.swap(true, std::sync::atomic::Ordering::SeqCst) {
            crate::paths::log_line("agentbot.log", "Claude Desktop đang tắt nhưng anh đang dùng toàn màn hình → chờ thoát toàn màn hình rồi mới mở (Antigravity trực thay)");
        }
        return;
    }
    LAUNCH_PENDING.store(false, std::sync::atomic::Ordering::SeqCst);
    #[cfg(windows)]
    let _ = std::process::Command::new("cmd").args(["/C", "start", "", "claude://"]).creation_flags(CREATE_NO_WINDOW).spawn();
    #[cfg(not(windows))]
    crate::os::portable::open_claude_desktop();
    crate::paths::log_line("agentbot.log", "Claude Desktop đang tắt → đã mở lại");
    // an cua so vua hien (neu anh chon an Claude), kiem lien tuc 30 giay dau
    if crate::config::Config::load().is_ok_and(|c| c.hide_apps.iter().any(|a| a == "claude-desktop")) {
        std::thread::spawn(|| {
            for _ in 0..150 {
                std::thread::sleep(std::time::Duration::from_millis(200));
                crate::winhide::enforce(&["claude-desktop".to_string()]);
            }
        });
    }
}

/// Lan mo truoc bi hoan vi anh dang toan man hinh -> thu lai
pub fn launch_pending_retry() {
    if LAUNCH_PENDING.load(std::sync::atomic::Ordering::SeqCst) && !crate::os::fullscreen_app_active() {
        ensure_claude_desktop();
    }
}

use crate::os::CommandExt;

#[cfg(not(windows))]
pub fn claude_desktop_running() -> bool {
    crate::os::portable::claude_desktop_running()
}

#[cfg(windows)]
pub fn claude_desktop_running() -> bool {
    let out = std::process::Command::new("tasklist")
        .args(["/FI", "IMAGENAME eq claude.exe", "/FO", "CSV", "/NH", "/V"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    // claude.exe cua app Desktop co cua so; claude.exe cua Claude Code CLI khong co
    out.map(|o| String::from_utf8_lossy(&o.stdout).lines().any(|l| l.contains("claude.exe") && !l.ends_with("\"N/A\"")))
        .unwrap_or(false)
}

fn cache_file() -> std::path::PathBuf {
    crate::paths::state().join("agents.json")
}

/// Ket qua do lan truoc (khong chay gi ca). Dung khi DCB khoi dong de khong dong toi Antigravity.
pub fn cached() -> Option<Vec<AgentInfo>> {
    serde_json::from_slice(&std::fs::read(cache_file()).ok()?).ok()
}

/// Do lai va luu ket qua (chi khi anh bam "Do lai" hoac chua co ket qua nao)
pub async fn detect_and_cache() -> Vec<AgentInfo> {
    let v = detect().await;
    let _ = crate::paths::write_atomic(&cache_file(), &serde_json::to_vec(&v).unwrap_or_default());
    v
}

pub async fn detect() -> Vec<AgentInfo> {
    let mut v = vec![];
    // Claude Desktop
    let pkg = std::process::Command::new("powershell")
        .args(["-NoProfile", "-Command", "(Get-AppxPackage -Name Claude).InstallLocation"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    let installed = !pkg.is_empty() || (cfg!(not(windows)) && crate::os::portable::claude_desktop_installed());
    v.push(AgentInfo {
        id: "claude-desktop".into(),
        name: "Claude Desktop".into(),
        installed,
        ready: installed,
        note: if installed { "Dùng phiên đã đăng nhập trong app".into() } else { "Chưa cài".into() },
    });
    // Antigravity
    let (inst, ready, note) = match agy_path() {
        None => (false, false, "Chưa cài Antigravity CLI".to_string()),
        Some(p) => {
            let mut c = cmd(&p);
            c.arg("models");
            match run_capture(c, Duration::from_secs(30)).await {
                Ok((true, out, _)) if !out.trim().is_empty() => (true, true, "Đã đăng nhập".to_string()),
                _ => (true, false, "Chưa đăng nhập (mở app Antigravity để đăng nhập)".to_string()),
            }
        }
    };
    v.push(AgentInfo { id: "antigravity".into(), name: "Antigravity".into(), installed: inst, ready, note });
    // Codex
    let codex = which("codex").is_some();
    v.push(AgentInfo {
        id: "codex".into(),
        name: "Codex".into(),
        installed: codex,
        ready: false,
        note: if codex { "Đã cài (chưa hỗ trợ trong bản này)".into() } else { "Chưa cài — tính sau".into() },
    });
    v
}
