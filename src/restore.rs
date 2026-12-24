//! "Khoi phuc moi truong" 1 click (anh yeu cau 13/12/2026): kiem tra + cai nhung gi con thieu de
//! cai lai Windows / chuyen may van tro ve trang thai cu. Chay lai nhieu lan khong hong gi:
//! chi cai cai con thieu, KHONG xoa / ghi de du lieu da co.
//! Ban sao luu bo cai dat nam tren NAS: <brain>\..\setup, co KhoiPhuc.cmd.

use anyhow::{Context, Result};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::{config::Config, paths};

const NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Ok,
    /// thieu, bam "Khoi phuc" se tu cai
    Missing,
    /// anh phai tu lam (dang nhap, quet QR…)
    Manual,
    /// khong bat buoc
    Optional,
}

#[derive(Clone, Debug)]
pub struct Item {
    pub id: &'static str,
    pub name: &'static str,
    pub state: State,
    pub detail: String,
}

fn local(rel: &str) -> PathBuf {
    PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default()).join(rel)
}

fn run_ok(exe: &str, args: &[&str]) -> bool {
    Command::new(exe).args(args).creation_flags(NO_WINDOW).output().map(|o| o.status.success()).unwrap_or(false)
}

fn ps(script: &str) -> String {
    Command::new("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", script])
        .creation_flags(NO_WINDOW)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

/// Python he thong (khong phai venv)
pub fn python_exe() -> Option<PathBuf> {
    for v in ["Python313", "Python312", "Python311"] {
        let p = local(&format!(r"Programs\Python\{v}\python.exe"));
        if p.exists() {
            return Some(p);
        }
    }
    if run_ok("python", &["--version"]) {
        return Some(PathBuf::from("python"));
    }
    None
}

fn venv_dir() -> PathBuf {
    paths::root().join(r"tools\office-venv")
}
fn venv_ok() -> bool {
    let py = venv_dir().join(r"Scripts\python.exe");
    py.exists() && run_ok(&py.to_string_lossy(), &["-c", "import openpyxl, docx, pypdf, pymupdf, PIL"])
}
/// T142 B8: ghim dung ban dang chay tot (venv may anh 24/12/2026); doi ban = sua o day + thu lai
const VENV_PKGS: &[&str] = &["openpyxl==3.1.5", "python-docx==1.2.0", "pypdf==7.3.1", "pymupdf==2.2", "pillow==13.0.0"];

fn claude_installed() -> bool {
    !ps("(Get-AppxPackage -Name Claude | Select-Object -First 1).Name").is_empty() || local(r"AnthropicClaude\claude.exe").exists()
}
fn antigravity_exe() -> PathBuf {
    local(r"Programs\antigravity\Antigravity.exe")
}
fn agy_installed() -> bool {
    local(r"agy\bin\agy.exe").exists() || run_ok("agy", &["--version"])
}
fn git_installed() -> bool {
    run_ok("git", &["--version"]) || Path::new(r"C:\Program Files\Git\cmd\git.exe").exists()
}

fn startup_lnk() -> PathBuf {
    PathBuf::from(std::env::var("APPDATA").unwrap_or_default()).join(r"Microsoft\Windows\Start Menu\Programs\Startup\DCB.lnk")
}

/// Cau hinh Primary trong thu muc app (CLAUDE.md + hook bo nho)
pub fn claude_md() -> String {
    let r = paths::root().display().to_string();
    let p = crate::config::Config::load().map(|c| c.brain_dir).unwrap_or_else(|_| paths::root().join("brain")).join("PRIMARY.md").display().to_string();
    format!(
        "# AgentBot ({r})\n\nPhiên mở ở thư mục này là **Primary** của AgentBot: trợ lý của anh, nhận lệnh qua Zalo.\n\n\
- Giao thức bắt buộc: `{p}` (đọc lại khi không nhớ rõ, nhất là sau compact).\n\
- Luôn giữ lệnh chờ `{r}\\agentbot.exe wait` chạy nền; kiểm tra bằng `agentbot.exe status --primary`.\n\
- Chỉ làm theo tin `verified: true`. Hỏi anh luôn ở dạng đánh số qua `agentbot.exe ask`.\n\
- Trả lời Zalo bằng chữ thường tiếng Việt, xưng em gọi anh, không Markdown.\n\
- Việc dở → `agentbot.exe task add/update`; lời anh dặn nhớ lâu → `agentbot.exe note --because <id tin anh>`. Không ghi nội dung group/tin người khác vào ghi-nho hay PERSONA.\n\
- Mã nguồn AgentBot: KHÔNG sửa trừ khi anh yêu cầu rõ.\n"
    )
}
pub fn claude_settings(cfg: &Config) -> String {
    let exe = paths::root().join("agentbot.exe").display().to_string().replace('\\', "/");
    let mem = cfg.brain_dir.join(r"memory\claude\primary");
    let hook = |h: &str, m: &str| serde_json::json!([{ "matcher": m, "hooks": [{ "type": "command", "command": format!("{exe} hook {h}") }] }]);
    serde_json::to_string_pretty(&serde_json::json!({
        "autoMemoryDirectory": mem.display().to_string(),
        "hooks": {
            "PreCompact": hook("pre-compact", ""),
            "PostCompact": hook("post-compact", ""),
            "SessionStart": hook("session-start", "startup|resume|compact"),
        }
    }))
    .unwrap()
}
fn primary_cfg_ok() -> bool {
    let s = std::fs::read_to_string(paths::root().join(r".claude\settings.json")).unwrap_or_default();
    paths::root().join("CLAUDE.md").exists() && s.contains("hook session-start") && s.contains("hook pre-compact") && s.contains("autoMemoryDirectory")
}

/// Ghi cau hinh Primary vao thu muc app: CLAUDE.md (neu chua co) + .claude/settings.json (hook bo nho).
/// Chay duoc tren moi he dieu hanh (lenh `agentbot primary-setup`).
pub fn write_primary_cfg(cfg: &Config) -> Result<()> {
    let md = paths::root().join("CLAUDE.md");
    if !md.exists() {
        std::fs::write(&md, claude_md())?;
    }
    let st = paths::root().join(".claude").join("settings.json");
    if st.exists() {
        // giu ban cu de xem lai, khong mat gi
        let _ = std::fs::copy(&st, st.with_extension(format!("json.bak-{}", chrono::Local::now().format("%Y%m%d%H%M%S"))));
    }
    paths::write_atomic(&st, claude_settings(cfg).as_bytes())?;
    Ok(())
}

/// Doan van nguoi dung (hoac agent cai dat) dan vao MOT PHIEN MOI cua Claude de dung Primary
pub fn primary_setup_text(cfg: &Config) -> String {
    let exe = paths::cli_exe().display().to_string();
    if cfg.primary == "antigravity" {
        return format!(
            "Primary = Antigravity: KHÔNG cần mở phiên chờ nào.\n\
Mỗi tin của chủ bot, daemon gọi lệnh agy (chế độ chỉ đọc: trả lời, tra cứu, tóm tắt; không ghi/xoá/chạy lệnh trên máy).\n\
Kiểm tra: {exe} agents  → dòng Antigravity phải là \"sẵn sàng\".\n\
Muốn Primary làm được mọi việc (ghi file, tải, chạy lệnh, giao việc): cài Claude Desktop rồi {exe} config set primary claude-desktop và chạy lại {exe} primary-setup."
        );
    }
    let primary_md = cfg.brain_dir.join("PRIMARY.md");
    format!(
        "Thiết lập AgentBot Primary:\n\
1. Mở một phiên mới trong Claude Desktop (tab Code, thư mục {root}) tên \"AgentBot · Primary\", chọn model mạnh nhất anh có (vd Opus), effort High, với nhiệm vụ: đọc {} và làm đúng giao thức trong đó, bắt đầu bằng việc chạy lệnh chờ {exe} wait ở nền.\n\
2. Ghi ID phiên đó: {exe} config set primary_session <ID phiên>\n\
3. Tạo scheduled task \"AgentBot · đánh thức Primary\" chạy MỖI GIỜ: chạy {exe} status --primary ; nếu kết quả là \"asleep\" thì gửi tin cho phiên Primary (send_message tới ID ở bước 2): \"AgentBot re-arm: chạy lại lệnh chờ theo PRIMARY.md và xử lý tin đang chờ\". Nếu \"armed\" hoặc \"busy\" thì dừng.\n\
4. Chạy task đó 1 lần ngay để kiểm tra.",
        primary_md.display(),
        root = paths::root().display()
    )
}

pub fn setup_dir(cfg: &Config) -> PathBuf {
    cfg.brain_dir.parent().map(|p| p.join("setup")).unwrap_or_else(|| cfg.brain_dir.join("setup"))
}

/// Kiem tra toan bo (khong cai gi)
pub fn check(cfg: &Config) -> Vec<Item> {
    let mut v = vec![];
    let mut add = |id, name, ok: bool, miss: State, ok_d: String, miss_d: &str| {
        v.push(Item { id, name, state: if ok { State::Ok } else { miss }, detail: if ok { ok_d } else { miss_d.to_string() } });
    };
    let brain_ok = crate::brain::available(cfg);
    let nas_ok = cfg.brain_dir.parent().is_some_and(|p| p.exists());
    let local_bk = brain_local_backup().join("BRAIN.md").exists();
    add("brain", "Brain trên NAS", brain_ok, if nas_ok { State::Missing } else { State::Manual }, cfg.brain_dir.display().to_string(),
        match (nas_ok, local_bk) {
            (true, true) => "NAS chưa có brain: sẽ chép lại từ bản dự phòng brain trên máy",
            (true, false) => "thiếu file brain, bấm Khôi phục để tạo mới",
            (false, _) => "chưa thấy ổ NAS: kết nối lại ổ mạng chứa brain rồi bấm Kiểm tra lại",
        });
    let py = python_exe();
    add("python", "Python", py.is_some(), State::Missing, py.map(|p| p.display().to_string()).unwrap_or_default(), "sẽ cài Python 3.12 (winget)");
    add("venv", "Bộ công cụ Office (openpyxl, python-docx, pypdf, pymupdf, pillow)", venv_ok(), State::Missing, venv_dir().display().to_string(), "sẽ tạo venv và cài thư viện");
    add("git", "Git", git_installed(), State::Missing, "đã cài".into(), "sẽ cài Git (winget)");
    if cfg.primary != "antigravity" {
        add("claude", "Claude Desktop (Primary)", claude_installed(), State::Missing, "đã cài — nhớ đăng nhập tài khoản Claude".into(), "sẽ cài Claude Desktop (winget), sau đó anh đăng nhập");
    }
    add("antigravity", "Antigravity", antigravity_exe().exists(), State::Missing, "đã cài".into(), "sẽ cài Antigravity (winget), sau đó anh đăng nhập Google");
    add("agy", "Antigravity CLI (agy)", agy_installed(), State::Missing, "đã cài".into(), "sẽ cài agy (winget)");
    if cfg.primary != "antigravity" {
        add("primary_cfg", "Cấu hình Primary (CLAUDE.md + hook chống quên)", primary_cfg_ok(), State::Missing, paths::root().join(".claude").display().to_string(), "sẽ tạo lại CLAUDE.md và .claude\\settings.json");
    }
    add("autostart", "Tự chạy DCB khi mở máy", startup_lnk().exists(), State::Missing, "đã bật (chạy ngầm)".into(), "sẽ tạo shortcut Startup + Desktop");
    add("jdk", "Java JDK 21 (Temurin)", jdk_installed(), State::Missing, "đã cài".into(), "sẽ cài Temurin 21 JDK (winget)");
    for a in app_dirs() {
        let ok = a.dest.join(a.probe).exists();
        let bk = setup_dir(cfg).join("apps").join(a.id);
        let miss = if bk.join(a.probe).exists() { State::Missing } else { State::Manual };
        add(a.id, a.name, ok, miss, a.dest.display().to_string(), if miss == State::Missing { "sẽ chép lại từ bản sao trên NAS (không phải tải / cài lại)" } else { "chưa có bản sao trên NAS (chạy Sao lưu trước khi cài Win trên máy cũ)" });
    }
    let env_missing = user_env_missing(cfg);
    add("env", "Biến môi trường (PATH Android, Node…)", env_missing.is_empty(), State::Missing, "đủ".into(), &format!("sẽ thêm: {}", env_missing.join("; ")));
    let plug_missing = agy_plugins_missing(cfg);
    add("agy_plugins", "Plugin Antigravity", plug_missing.is_empty(), if agy_installed() { State::Missing } else { State::Manual }, "đủ".into(), &format!("sẽ cài: {}", plug_missing.join(", ")));
    // T142 B5: task phai goi `agentbot sync-nas` (co chan nguon gan rong), khong goi thang sync-nas.cmd
    // T143: brain khong nam tren o mang (da bo NAS) -> khong can, khong tao lai task dong bo guong
    let sync_ok = !wants_nas_sync(&cfg.brain_dir, paths::root().join(r"tools\sync-nas.cmd").exists(), brain_on_network(&cfg.brain_dir))
        || ps("(Get-ScheduledTask -TaskPath '\\AgentBot\\' -TaskName 'DongBoNAS' -ErrorAction SilentlyContinue).Actions.Arguments").contains("sync-nas --task");
    let sync_note = if wants_nas_sync(&cfg.brain_dir, paths::root().join(r"tools\sync-nas.cmd").exists(), brain_on_network(&cfg.brain_dir)) { "đã có" } else { "không cần (brain không ở NAS)" };
    add("sync_task", "Lịch đồng bộ thư mục app lên NAS (12 giờ/lần, chạy ẩn)", sync_ok, State::Missing, sync_note.into(), "sẽ tạo lại task AgentBot\\DongBoNAS (chạy ẩn)");
    let zalo = crate::zalo::session::Saved::exists() && cfg.owner_uid.is_some();
    let vault_note = if crate::vault::vault_path(cfg).exists() {
        "có két trên NAS: chạy KhoiPhuc.cmd (hoặc `agentbot.exe vault import`) và nhập mật khẩu file nén (dùng chung cho két) là có lại phiên Zalo, không phải quét QR"
    } else {
        "HUD → Cài đặt bot → Zalo: quét QR bằng nick bot, rồi nhắn mã ghép từ nick của anh (chưa có két trên NAS)"
    };
    add("zalo", "Zalo của bot + ghép chủ", zalo, State::Manual, format!("đã đăng nhập, chủ: {}", cfg.owner_name.clone().unwrap_or_default()), vault_note);
    if cfg.primary != "antigravity" {
        add("primary", "Phiên Primary trong Claude Desktop", cfg.primary_session.is_some(), State::Manual, format!("phiên {}", cfg.primary_session.clone().unwrap_or_default()), "HUD → Cài đặt bot → Agent & Primary: bấm \"Sao chép đoạn thiết lập\", dán vào phiên mới trong Claude Desktop (tạo luôn task đánh thức mỗi giờ)");
    }
    let man = setup_dir(cfg).join("manifest.json");
    let when = std::fs::read_to_string(&man).ok().and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok()).and_then(|j| j["time"].as_str().map(String::from));
    add("backup", "Bản sao lưu bộ cài trên NAS", when.is_some(), State::Missing, format!("{} (lúc {})", setup_dir(cfg).display(), when.unwrap_or_default()), "sẽ sao lưu lên NAS");
    v.push(Item { id: "gh", name: "GitHub CLI (gh)", state: if run_ok("gh", &["--version"]) { State::Ok } else { State::Optional }, detail: "không bắt buộc (chỉ cần khi đẩy code lên GitHub)".into() });
    v.push(Item { id: "rust", name: "Rust (chỉ để build lại mã nguồn)", state: if run_ok("cargo", &["--version"]) { State::Ok } else { State::Optional }, detail: "không bắt buộc để chạy bot".into() });
    v
}

fn winget(id: &str, log: &mut dyn FnMut(String)) -> Result<()> {
    log(format!("winget cài {id}…"));
    let o = Command::new("winget")
        .args(["install", "--id", id, "--exact", "--silent", "--accept-package-agreements", "--accept-source-agreements", "--disable-interactivity"])
        .creation_flags(NO_WINDOW)
        .output()
        .context("không chạy được winget")?;
    let out = String::from_utf8_lossy(&o.stdout).to_string();
    if !o.status.success() && !out.contains("already installed") && !out.contains("đã được cài") {
        anyhow::bail!("winget {id} lỗi: {}", out.lines().filter(|l| !l.trim().is_empty()).next_back().unwrap_or("?"));
    }
    Ok(())
}

fn make_venv(cfg: &Config, log: &mut dyn FnMut(String)) -> Result<()> {
    // script office: lay lai tu ban sao luu neu thieu
    // script office + giong noi: lay lai tu ban sao luu neu thieu
    for t in [r"tools\office", r"tools\voice"] {
        let bk = setup_dir(cfg).join(t);
        if bk.exists() {
            copy_tree(&bk, &paths::root().join(t), false)?;
        }
    }
    let py = python_exe().context("chưa có Python")?;
    if !venv_dir().join(r"Scripts\python.exe").exists() {
        log("tạo venv…".into());
        let ok = Command::new(&py).args(["-m", "venv"]).arg(venv_dir()).creation_flags(NO_WINDOW).status()?.success();
        anyhow::ensure!(ok, "tạo venv lỗi");
    }
    log("cài thư viện Office…".into());
    let vpy = venv_dir().join(r"Scripts\python.exe");
    let ok = Command::new(vpy).args(["-m", "pip", "install", "--quiet", "--disable-pip-version-check"]).args(VENV_PKGS).creation_flags(NO_WINDOW).status()?.success();
    anyhow::ensure!(ok, "pip install lỗi");
    Ok(())
}

fn make_shortcuts() -> Result<()> {
    let r = paths::root().display().to_string();
    let script = format!(
        "$w=New-Object -ComObject WScript.Shell; foreach($p in @([Environment]::GetFolderPath('Startup'), [Environment]::GetFolderPath('Desktop'))) {{ \
         $l=Join-Path $p 'DCB.lnk'; $s=$w.CreateShortcut($l); $s.TargetPath='{r}\\DCB.exe'; $s.WorkingDirectory='{r}'; $s.IconLocation='{r}\\DCB.exe,0'; \
         if ($p -eq [Environment]::GetFolderPath('Startup')) {{ $s.Arguments='--hidden' }} ; $s.Description='DCB'; $s.Save() }}; \
         $l=Join-Path ([Environment]::GetFolderPath('Desktop')) 'Sao luu DCB truoc khi cai Win.lnk'; $s=$w.CreateShortcut($l); $s.TargetPath='{r}\\SaoLuuTruocCaiWin.cmd'; $s.WorkingDirectory='{r}'; $s.IconLocation='{r}\\DCB.exe,0'; $s.Save(); 'ok'"
    );
    anyhow::ensure!(ps(&script) == "ok", "tạo shortcut lỗi");
    Ok(())
}

/// Cai / khoi phuc moi thu con thieu (tu dong duoc). Tra ve ket qua kiem tra sau cung.
pub fn install(cfg: &Config, log: &mut dyn FnMut(String)) -> Vec<Item> {
    for it in check(cfg) {
        if it.state != State::Missing {
            continue;
        }
        log(format!("▶ {}", it.name));
        let r: Result<()> = match it.id {
            "brain" => restore_brain(cfg, log),
            "python" => winget("Python.Python.3.12", log),
            "venv" => make_venv(cfg, log),
            "git" => winget("Git.Git", log),
            "claude" => winget("Anthropic.Claude", log),
            "antigravity" => winget("Google.Antigravity", log),
            "agy" => winget("Google.AntigravityCLI", log),
            "primary_cfg" => (|| -> Result<()> {
                let md = paths::root().join("CLAUDE.md");
                if !md.exists() {
                    std::fs::write(&md, claude_md())?;
                }
                let st = paths::root().join(r".claude\settings.json");
                if st.exists() {
                    // giu ban cu de anh xem lai, khong mat gi
                    let _ = std::fs::copy(&st, st.with_extension(format!("json.bak-{}", chrono::Local::now().format("%Y%m%d%H%M%S"))));
                }
                paths::write_atomic(&st, claude_settings(cfg).as_bytes())?;
                Ok(())
            })(),
            "autostart" => make_shortcuts(),
            "jdk" => winget("EclipseAdoptium.Temurin.21.JDK", log),
            "node24" | "android_cli" | "android_sdk" => restore_app(cfg, it.id, log),
            "env" => restore_env(cfg, log),
            "agy_plugins" => restore_agy_plugins(cfg, log),
            "sync_task" => make_sync_task(),
            "backup" => backup(cfg).map(|_| ()),
            _ => Ok(()),
        };
        match r {
            Ok(()) => log(format!("  ✓ xong: {}", it.name)),
            Err(e) => log(format!("  ✗ {}: {e}", it.name)),
        }
    }
    // venv can Python vua cai -> thu lai 1 lan
    if !venv_ok() && python_exe().is_some() {
        if let Err(e) = make_venv(cfg, log) {
            log(format!("  ✗ venv: {e}"));
        }
    }
    // T142 B1: khoa quyen thu muc cai
    match crate::acl::protect(&paths::root()) {
        Ok(()) => log("  ✓ quyền thư mục cài: chỉ tài khoản này, SYSTEM, Administrators".into()),
        Err(e) => log(format!("  ✗ quyền thư mục cài: {e}")),
    }
    let _ = backup(cfg);
    check(cfg)
}

fn copy_if_changed(src: &Path, dst: &Path) -> Result<bool> {
    let (Ok(a), b) = (std::fs::metadata(src), std::fs::metadata(dst)) else { return Ok(false) };
    if let Ok(b) = b {
        if a.len() == b.len() && a.modified().ok() <= b.modified().ok() {
            return Ok(false);
        }
    }
    if let Some(p) = dst.parent() {
        std::fs::create_dir_all(p)?;
    }
    std::fs::copy(src, dst).with_context(|| format!("chép {} lỗi", src.display()))?;
    Ok(true)
}

/// Chep cay thu muc; overwrite=false thi khong ghi de file da co
fn copy_tree(src: &Path, dst: &Path, overwrite: bool) -> Result<()> {
    for e in std::fs::read_dir(src)?.flatten() {
        let p = e.path();
        let d = dst.join(e.file_name());
        if p.is_dir() {
            copy_tree(&p, &d, overwrite)?;
        } else if overwrite {
            copy_if_changed(&p, &d)?;
        } else if !d.exists() {
            std::fs::create_dir_all(dst)?;
            std::fs::copy(&p, &d)?;
        }
    }
    Ok(())
}

const KHOIPHUC_CMD: &str = r#"@echo off
chcp 65001 >nul
rem Khoi phuc DCB (AgentBot) sau khi cai lai Windows / chuyen may. Chay lai nhieu lan khong sao.
rem Khong ghi de du lieu da co (data\, CLAUDE.md, cau hinh Primary).
set DST={ROOT}
if not exist "%DST%" mkdir "%DST%"
if not exist "%DST%\data" mkdir "%DST%\data"
if not exist "%DST%\.claude" mkdir "%DST%\.claude"
copy /Y "%~dp0DCB.exe" "%DST%\" >nul
copy /Y "%~dp0agentbot.exe" "%DST%\" >nul
if exist "%~dp0WebView2Loader.dll" copy /Y "%~dp0WebView2Loader.dll" "%DST%\" >nul
if exist "%~dp0assets" xcopy "%~dp0assets" "%DST%\assets\" /E /I /Y /Q >nul
for %%F in (README.md autostart.ps1 CLAUDE.md) do if not exist "%DST%\%%F" copy "%~dp0%%F" "%DST%\" >nul
if not exist "%DST%\.claude\settings.json" copy "%~dp0claude-settings.json" "%DST%\.claude\settings.json" >nul
if not exist "%DST%\data\config.toml" copy "%~dp0config.toml" "%DST%\data\config.toml" >nul
if exist "%~dp0modules" if not exist "%DST%\data\modules" xcopy "%~dp0modules" "%DST%\data\modules\" /E /I /Q >nul
xcopy "%~dp0tools" "%DST%\tools\" /E /I /D /Q >nul
rem Plugin DLL (thoi tiet, lich, KB, sao luu...): DCB tu kiem dinh lai roi nap, khong ghi de ban dang co
if exist "%~dp0plugins" xcopy "%~dp0plugins" "%DST%\plugins\" /E /I /D /Q >nul
copy /Y "%~dp0SaoLuuTruocCaiWin.cmd" "%DST%\" >nul
if exist "%~dp0vault.dcb" if not exist "%DST%\data\zalo\session.bin" (
  echo.
  echo Co KET BI MAT tren NAS: nhap MAT KHAU FILE NEN anh dat tren HUD ^(trang Sao luu, dung chung cho ket^)
  echo de lay lai phien Zalo, khoa, token Telegram, du lieu n8n, token MCP va lich sao luu ma hoa.
  echo Khong nho mat khau thi bo trong va Enter: se quet QR Zalo lai trong app.
  "%DST%\agentbot.exe" vault import --file "%~dp0vault.dcb"
)
rem Cai lai Win = phien Claude cu mat het (co the ca tai khoan Claude khac): bo ID phien Primary cu,
rem Primary moi chi can doc PRIMARY.md + brain tren NAS (HUD - Cai dat bot - Agent & Primary).
"%DST%\agentbot.exe" config set primary_session none >nul
"%DST%\agentbot.exe" restore --install
start "" "%DST%\DCB.exe" --restore
echo.
echo Xong. HUD mo trang Khoi phuc: xem dong nao con "anh lam" (dang nhap Claude, Antigravity...).
pause
"#;

const SAOLUU_CMD: &str = r#"@echo off
chcp 65001 >nul
title Sao luu DCB truoc khi cai lai Windows
rem Sao luu het len NAS de cai lai Win xong chay KhoiPhuc.cmd la dung lai duoc ngay.
"{ROOT}\agentbot.exe" prewipe
echo.
pause
"#;

/// Sao luu day du truoc khi cai lai Windows: bo cai + cong cu lon + dong bo thu muc app + ket bi mat.
/// Tra ve danh sach thu anh phai dang nhap lai sau khi cai.
pub fn prewipe(cfg: &Config, password: &str, log: &mut dyn FnMut(String)) -> Result<Vec<String>> {
    log("1/4 Sao lưu bộ cài (exe, cấu hình, script)…".into());
    let dir = backup(cfg)?;
    log("2/4 Chép công cụ lớn (Node 24 + n8n, Android) lên NAS — lần đầu có thể vài phút…".into());
    backup_apps(cfg, log)?;
    log("3/4 Két bí mật (phiên Zalo, khoá, token Telegram, n8n, token MCP) — mã hoá bằng mật khẩu file nén…".into());
    let names = crate::vault::export(password, &crate::vault::vault_path(cfg))?;
    log(format!("  ✓ két {} ({} mục)", crate::vault::vault_path(cfg).display(), names.len()));
    let sync = paths::root().join(r"tools\sync-nas.cmd");
    if sync.exists() {
        log("4/4 Đồng bộ toàn bộ thư mục app lên NAS…".into());
        match sync_nas_guarded() {
            Ok(()) => log("  ✓ đồng bộ xong".into()),
            Err(e) => log(format!("  ✗ đồng bộ: {e}")),
        }
    }
    // kiem tra lai tren NAS
    let mut miss = vec![];
    for f in ["DCB.exe", "agentbot.exe", "manifest.json", "KhoiPhuc.cmd", "config.toml", "vault.dcb"] {
        if !dir.join(f).exists() {
            miss.push(f.to_string());
        }
    }
    for (name, _) in crate::plugins::approved_dlls() {
        if !dir.join("plugins").join(&name).join(format!("{name}.dll")).exists() {
            miss.push(format!("plugins\\{name}"));
        }
    }
    if !brain_local_backup().join("BRAIN.md").exists() {
        miss.push(format!("bản dự phòng brain {}", brain_local_backup().display()));
    }
    for a in app_dirs() {
        if !dir.join("apps").join(a.id).join(a.probe).exists() {
            miss.push(format!("apps\\{} ({})", a.id, a.name));
        }
    }
    anyhow::ensure!(miss.is_empty(), "trên NAS còn thiếu: {}", miss.join(", "));
    log(format!("✓ Kiểm tra NAS đủ: {}", dir.display()));
    Ok(vec![
        "Claude Desktop: đăng nhập tài khoản Claude, rồi dán đoạn thiết lập Primary (HUD → Cài đặt bot → Agent & Primary)".into(),
        "Antigravity: đăng nhập Google (cả agy), rồi trong Antigravity cho phép lại Google Calendar/Drive/Gmail khi plugin hỏi".into(),
        "n8n: chạy n8n-start.cmd trong thư mục node24 (dữ liệu, tài khoản chủ, workflow đã có lại từ két)".into(),
        "Android: cắm/ghép lại điện thoại (Gỡ lỗi không dây) — SDK đã chép về sẵn".into(),
        "Zalo: KHÔNG cần quét QR nếu nhập đúng mật khẩu file nén (dùng chung cho két) khi chạy KhoiPhuc.cmd".into(),
    ])
}

/// Sao luu bo cai dat len NAS (chi chep file da doi). Tra ve thu muc.
pub fn backup(cfg: &Config) -> Result<PathBuf> {
    let dir = setup_dir(cfg);
    anyhow::ensure!(dir.parent().is_some_and(|p| p.exists()), "không thấy NAS ({})", dir.display());
    std::fs::create_dir_all(&dir)?;
    let r = paths::root();
    let exe_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_else(|| r.clone());
    // T142 B9: WebView2Loader.dll (DCB.exe can de mo cua so web) cung nam canh exe
    for f in ["DCB.exe", "agentbot.exe", "WebView2Loader.dll"] {
        let src = exe_dir.join(f);
        let src = if src.exists() { src } else { r.join(f) };
        if f == "WebView2Loader.dll" && !src.exists() {
            continue;
        }
        copy_if_changed(&src, &dir.join(f))?;
    }
    // T142 B9: assets (bieu tuong, phong chu HUD, am thanh) — thieu thi HUD mat chu / bieu tuong
    let assets = if exe_dir.join("assets").is_dir() { exe_dir.join("assets") } else { r.join("assets") };
    if assets.is_dir() {
        copy_tree(&assets, &dir.join("assets"), true)?;
    }
    for f in ["CLAUDE.md", "README.md", "autostart.ps1"] {
        let _ = copy_if_changed(&r.join(f), &dir.join(f));
    }
    let _ = copy_if_changed(&r.join(r".claude\settings.json"), &dir.join("claude-settings.json"));
    let _ = copy_if_changed(&paths::data().join("config.toml"), &dir.join("config.toml"));
    if let Ok(rd) = std::fs::read_dir(crate::config::modules_dir(&paths::data())) {
        for e in rd.flatten().filter(|e| e.path().is_file()) {
            std::fs::create_dir_all(dir.join("modules"))?;
            let _ = copy_if_changed(&e.path(), &dir.join("modules").join(e.file_name()));
        }
    }
    // chi chep script o cap dau; thu muc con (vd bao-gia\mau co so tai khoan) giu tren may, khong dua len NAS
    for t in [r"tools\office", r"tools\voice"] {
        let Ok(rd) = std::fs::read_dir(r.join(t)) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_file() {
                std::fs::create_dir_all(dir.join(t))?;
                copy_if_changed(&p, &dir.join(t).join(e.file_name()))?;
            }
        }
    }
    // t113: tính năng dạng plugin DLL (thời tiết, lịch, KB, sao lưu…): chép bản đã qua kiểm định.
    // Máy mới: KhoiPhuc.cmd chép về plugins\<tên>\<tên>.dll, DCB tự kiểm định lại rồi nạp.
    for (name, src) in crate::plugins::approved_dlls() {
        copy_if_changed(&src, &dir.join("plugins").join(&name).join(format!("{name}.dll")))?;
    }
    paths::write_atomic(&dir.join("KhoiPhuc.cmd"), KHOIPHUC_CMD.replace("{ROOT}", &paths::root().display().to_string()).replace('\n', "\r\n").as_bytes())?;
    paths::write_atomic(&dir.join("SaoLuuTruocCaiWin.cmd"), SAOLUU_CMD.replace("{ROOT}", &paths::root().display().to_string()).replace('\n', "\r\n").as_bytes())?;
    let _ = paths::write_atomic(&r.join("SaoLuuTruocCaiWin.cmd"), SAOLUU_CMD.replace("{ROOT}", &paths::root().display().to_string()).replace('\n', "\r\n").as_bytes());
    let old = manifest(cfg);
    let manifest = serde_json::json!({
        "time": chrono::Local::now().format("%Y-%m-%d %H:%M").to_string(),
        "machine": std::env::var("COMPUTERNAME").unwrap_or_default(),
        "app_dir": r.display().to_string(),
        "winget": ["Python.Python.3.12", "Git.Git", "Anthropic.Claude", "Google.Antigravity", "Google.AntigravityCLI", "EclipseAdoptium.Temurin.21.JDK"],
        "apps": app_dirs().iter().map(|a| a.id).collect::<Vec<_>>(),
        // may moi cai chua co thi giu thong tin cua may cu (de con khoi phuc duoc)
        "user_env": keep_old(&old, "user_env", user_env_now()),
        "agy_plugins": keep_old(&old, "agy_plugins", agy_plugins_now()),
        "office_venv": VENV_PKGS,
        "manual": [
            "Đăng nhập Claude Desktop và Antigravity",
            "HUD → Cài đặt bot → Zalo: quét QR Zalo bằng nick bot, ghép chủ bằng mã 6 số",
            "HUD → Cài đặt bot → Agent & Primary: dán đoạn thiết lập vào phiên mới của Claude Desktop (Primary + task đánh thức mỗi giờ)"
        ],
        "note": "Phiên Zalo, khoá, dữ liệu n8n, token MCP: nằm trong két vault.dcb (mã hoá bằng mật khẩu anh giữ). Không có két thì cài lại máy phải quét QR lại."
    });
    paths::write_atomic(&dir.join("manifest.json"), serde_json::to_string_pretty(&manifest)?.as_bytes())?;
    Ok(dir)
}

pub fn render(items: &[Item]) -> String {
    let mut s = String::new();
    for it in items {
        let mark = match it.state {
            State::Ok => "✓",
            State::Missing => "✗ thiếu",
            State::Manual => "☞ anh làm",
            State::Optional => "· tuỳ chọn",
        };
        s.push_str(&format!("{mark}  {} — {}\n", it.name, it.detail));
    }
    s
}

// ---------- cong cu lon: chep nguyen thu muc len NAS, khoi phuc = chep ve (anh yeu cau 13/12/2026) ----------

pub struct AppDir {
    pub id: &'static str,
    pub name: &'static str,
    /// noi that tren may (khoi phuc chep ve day)
    pub dest: PathBuf,
    /// noi tim ban dang dung (gom ban nam trong vung rieng cua app Claude)
    pub sources: Vec<PathBuf>,
    /// file de biet da co
    pub probe: &'static str,
}

fn home() -> PathBuf {
    PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default())
}

/// Thu muc LocalCache cua app Claude (cong cu cai tu trong app Claude bi Windows ghi vao day)
fn claude_cache() -> Vec<PathBuf> {
    std::fs::read_dir(local("Packages"))
        .map(|it| it.flatten().map(|e| e.path()).filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("Claude_"))).map(|p| p.join("LocalCache")).collect())
        .unwrap_or_default()
}

pub fn app_dirs() -> Vec<AppDir> {
    let cache = claude_cache();
    let node = local(r"Programs\node24");
    let acli = home().join(r"AppData\AndroidCLI");
    let sdk = local(r"Android\Sdk");
    vec![
        AppDir { id: "node24", name: "Node.js 24 + n8n", dest: node.clone(), sources: vec![node], probe: "node.exe" },
        AppDir { id: "android_cli", name: "Android CLI", dest: acli.clone(), sources: std::iter::once(acli).chain(cache.iter().map(|c| c.join("AndroidCLI"))).collect(), probe: "android.exe" },
        AppDir { id: "android_sdk", name: "Android SDK (platform-tools, build-tools 37, android-37.2)", dest: sdk.clone(), sources: std::iter::once(sdk).chain(cache.iter().map(|c| c.join(r"Local\Android\Sdk"))).collect(), probe: r"platform-tools\adb.exe" },
    ]
}

fn robocopy(src: &Path, dst: &Path, mirror: bool) -> Result<()> {
    let mut c = Command::new("robocopy");
    c.arg(src).arg(dst).arg(if mirror { "/MIR" } else { "/E" }).args(["/MT:8", "/R:1", "/W:1", "/NP", "/NFL", "/NDL", "/NJH", "/NJS"]);
    if !mirror {
        c.arg("/XC").arg("/XN").arg("/XO"); // khoi phuc: khong ghi de file da co
    }
    let st = c.creation_flags(NO_WINDOW).status().context("không chạy được robocopy")?;
    let code = st.code().unwrap_or(16);
    anyhow::ensure!(code < 8, "robocopy lỗi (mã {code}) {} -> {}", src.display(), dst.display());
    Ok(())
}

fn dir_mb(p: &Path) -> u64 {
    let mut n = 0u64;
    let mut st = vec![p.to_path_buf()];
    while let Some(d) = st.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            match e.metadata() {
                Ok(m) if m.is_dir() => st.push(e.path()),
                Ok(m) => n += m.len(),
                _ => {}
            }
        }
    }
    n / 1_048_576
}

/// Chep cac cong cu lon len NAS (lan dau lau, cac lan sau chi chep phan doi)
pub fn backup_apps(cfg: &Config, log: &mut dyn FnMut(String)) -> Result<()> {
    let base = setup_dir(cfg).join("apps");
    for a in app_dirs() {
        match a.sources.iter().find(|s| s.join(a.probe).exists()) {
            Some(src) => {
                log(format!("chép {} ({} MB) lên NAS…", a.name, dir_mb(src)));
                robocopy(src, &base.join(a.id), true)?;
                log(format!("  ✓ {}", a.name));
            }
            None => log(format!("  · không thấy {} trên máy này, giữ bản cũ trên NAS (nếu có)", a.name)),
        }
    }
    Ok(())
}

fn restore_app(cfg: &Config, id: &str, log: &mut dyn FnMut(String)) -> Result<()> {
    let a = app_dirs().into_iter().find(|a| a.id == id).context("không rõ công cụ")?;
    let src = setup_dir(cfg).join("apps").join(a.id);
    anyhow::ensure!(src.join(a.probe).exists(), "không có bản sao {} trên NAS", a.name);
    log(format!("chép {} về {}…", a.name, a.dest.display()));
    robocopy(&src, &a.dest, false)
}

fn jdk_installed() -> bool {
    std::fs::read_dir(r"C:\Program Files\Eclipse Adoptium").map(|it| it.flatten().any(|e| e.file_name().to_string_lossy().starts_with("jdk-21"))).unwrap_or(false)
        || run_ok("java", &["-version"])
}

/// Bien moi truong user lien quan (de dat lai sau khi cai Win)
fn user_env_now() -> serde_json::Value {
    let get = |n: &str| ps(&format!("[Environment]::GetEnvironmentVariable('{n}','User')"));
    let path: Vec<String> = get("Path").split(';').map(|s| s.trim().to_string()).filter(|s| {
        let l = s.to_lowercase();
        !s.is_empty() && (l.contains("node24") || l.contains("android") || l.contains("adoptium") || l.contains("agentbot"))
    }).collect();
    let mut vars = serde_json::Map::new();
    for n in ["ANDROID_HOME", "ANDROID_SDK_ROOT", "JAVA_HOME"] {
        let v = get(n);
        if !v.is_empty() {
            vars.insert(n.into(), v.into());
        }
    }
    serde_json::json!({"path_add": path, "vars": vars})
}

fn manifest(cfg: &Config) -> serde_json::Value {
    std::fs::read_to_string(setup_dir(cfg).join("manifest.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(serde_json::Value::Null)
}

fn user_env_missing(cfg: &Config) -> Vec<String> {
    let m = manifest(cfg);
    let cur_path = ps("[Environment]::GetEnvironmentVariable('Path','User')").to_lowercase();
    let mut out = vec![];
    for p in m.pointer("/user_env/path_add").and_then(|v| v.as_array()).into_iter().flatten().filter_map(|v| v.as_str()) {
        if !cur_path.split(';').any(|x| x.trim() == p.to_lowercase()) {
            out.push(format!("PATH+={p}"));
        }
    }
    for (k, v) in m.pointer("/user_env/vars").and_then(|v| v.as_object()).into_iter().flatten() {
        if ps(&format!("[Environment]::GetEnvironmentVariable('{k}','User')")).is_empty() {
            out.push(format!("{k}={}", v.as_str().unwrap_or("")));
        }
    }
    out
}

fn restore_env(cfg: &Config, log: &mut dyn FnMut(String)) -> Result<()> {
    for x in user_env_missing(cfg) {
        let ok = if let Some(p) = x.strip_prefix("PATH+=") {
            ps(&format!("$p=[Environment]::GetEnvironmentVariable('Path','User'); if(-not $p){{$p=''}}; $p=($p.TrimEnd(';') + ';' + '{}').TrimStart(';'); [Environment]::SetEnvironmentVariable('Path',$p,'User'); 'ok'", p.replace('\'', "''")))
        } else {
            let (k, v) = x.split_once('=').unwrap_or((&x, ""));
            ps(&format!("[Environment]::SetEnvironmentVariable('{k}','{}','User'); 'ok'", v.replace('\'', "''")))
        };
        anyhow::ensure!(ok == "ok", "đặt {x} lỗi");
        log(format!("  đặt {x}"));
    }
    Ok(())
}

fn agy_exe() -> String {
    let p = local(r"agy\bin\agy.exe");
    if p.exists() { p.display().to_string() } else { "agy".into() }
}

fn agy_plugins_now() -> serde_json::Value {
    let o = Command::new(agy_exe()).args(["plugin", "list", "--json"]).creation_flags(NO_WINDOW).output();
    let v: serde_json::Value = o.ok().and_then(|o| serde_json::from_slice(&o.stdout).ok()).unwrap_or(serde_json::Value::Null);
    let list = v.as_array().cloned().or_else(|| v["plugins"].as_array().cloned()).unwrap_or_default();
    serde_json::Value::Array(
        list.iter()
            .map(|p| serde_json::json!({"name": p["name"], "source": p.get("source").or(p.get("marketplace")).cloned().unwrap_or_default(), "enabled": p["enabled"]}))
            .collect(),
    )
}

fn agy_plugins_missing(cfg: &Config) -> Vec<String> {
    let want = manifest(cfg).get("agy_plugins").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    if want.is_empty() {
        return vec![];
    }
    let have: Vec<String> = agy_plugins_now().as_array().into_iter().flatten().filter_map(|p| p["name"].as_str().map(String::from)).collect();
    want.iter()
        .filter_map(|p| p["name"].as_str())
        .filter(|n| !have.iter().any(|h| h == n))
        .map(String::from)
        .collect()
}

fn restore_agy_plugins(cfg: &Config, log: &mut dyn FnMut(String)) -> Result<()> {
    let want = manifest(cfg).get("agy_plugins").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let missing = agy_plugins_missing(cfg);
    let mut errs = vec![];
    for p in want.iter().filter(|p| p["name"].as_str().is_some_and(|n| missing.iter().any(|m| m == n))) {
        let name = p["name"].as_str().unwrap_or("");
        let src = p["source"].as_str().unwrap_or("");
        let target = if src.is_empty() { name.to_string() } else { format!("{name}@{src}") };
        log(format!("  agy plugin install {target}"));
        let ok = Command::new(agy_exe()).args(["plugin", "install", &target]).creation_flags(NO_WINDOW).output().map(|o| o.status.success()).unwrap_or(false);
        if !ok {
            errs.push(target);
            continue;
        }
        if p["enabled"].as_bool() == Some(false) {
            let _ = Command::new(agy_exe()).args(["plugin", "disable", name]).creation_flags(NO_WINDOW).output();
        }
    }
    anyhow::ensure!(errs.is_empty(), "cài plugin lỗi: {} (đăng nhập Antigravity rồi thử lại)", errs.join(", "));
    Ok(())
}

/// Task dong bo thu muc app len NAS moi 12 gio, chay AN (conhost --headless: khong hien cua so khi anh choi game)
/// T142 B5: task DongBoNAS goi `agentbot sync-nas --task` (chan nguon gan rong). May chua co lich su (vua cai lai,
/// chua lam DOI-MAY buoc 6) -> tao o trang thai TAT, tranh /MIR xoa lich su tren NAS.
fn make_sync_task() -> Result<()> {
    let exe = paths::root().join("agentbot.exe");
    let disable = if history_count(&paths::root()) == 0 { "Disable-ScheduledTask -TaskPath '\\AgentBot\\' -TaskName 'DongBoNAS' | Out-Null; " } else { "" };
    let script = format!(
        "$a=New-ScheduledTaskAction -Execute 'conhost.exe' -Argument '--headless \"{}\" sync-nas --task'; \
         $t=New-ScheduledTaskTrigger -Once -At '06:00' -RepetitionInterval (New-TimeSpan -Hours 12); \
         Register-ScheduledTask -TaskPath '\\AgentBot\\' -TaskName 'DongBoNAS' -Action $a -Trigger $t -Force | Out-Null; {disable}'ok'",
        exe.display()
    );
    anyhow::ensure!(ps(&script) == "ok", "tạo task đồng bộ lỗi");
    if !disable.is_empty() {
        crate::paths::log_line("agentbot.log", "Task DongBoNAS tạo ở trạng thái TẮT: máy chưa có lịch sử. Chép lịch sử (DOI-MAY bước 6) rồi bật: Enable-ScheduledTask -TaskPath '\\AgentBot\\' -TaskName DongBoNAS");
    }
    Ok(())
}

/// So file lich su (tin da xu ly, tin da gui, tin group) trong 1 thu muc app
pub fn history_count(root: &Path) -> usize {
    ["data\\inbox\\processed", "data\\outbox\\sent", "data\\groups"].iter().map(|d| count_files(&root.join(d), 200_000)).sum()
}

fn count_files(dir: &Path, cap: usize) -> usize {
    let mut n = 0;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            match e.file_type() {
                Ok(t) if t.is_dir() => stack.push(e.path()),
                Ok(_) => n += 1,
                Err(_) => {}
            }
            if n >= cap {
                return n;
            }
        }
    }
    n
}

/// Cac cap (nguon, dich) robocopy /MIR trong sync-nas.cmd
pub fn mirror_pairs(cmd_text: &str) -> Vec<(PathBuf, PathBuf)> {
    cmd_text
        .lines()
        .filter(|l| {
            let t = l.trim_start().to_ascii_lowercase();
            t.starts_with("robocopy") && t.contains("/mir")
        })
        .filter_map(|l| {
            let q: Vec<&str> = l.split('"').collect();
            (q.len() >= 5).then(|| (PathBuf::from(q[1]), PathBuf::from(q[3])))
        })
        .collect()
}

/// Nguon co gan rong so voi dich khong (so file: lich su neu la thu muc app, con lai dem het)
pub fn mirror_looks_wiped(src_n: usize, dst_n: usize) -> bool {
    dst_n >= 50 && src_n * 10 < dst_n
}

/// T142 B5: chay tools\sync-nas.cmd, nhung BO QUA ca lan neu 1 cap /MIR co nguon gan rong so voi dich
/// (may vua cai lai chua chep lich su, NAS mat brain…): /MIR se xoa sach ban o dich.
/// T143: chi can task DongBoNAS khi co script dong bo VA brain dang o o mang / NAS
pub fn wants_nas_sync(brain_dir: &Path, has_cmd: bool, on_network: bool) -> bool {
    has_cmd && (on_network || brain_dir.to_string_lossy().starts_with(r"\\"))
}

fn brain_on_network(brain_dir: &Path) -> bool {
    let s = brain_dir.to_string_lossy();
    s.starts_with(r"\\") || s.get(..2).is_some_and(|d| crate::backup::is_network_root(&format!("{d}\\")))
}

pub fn sync_nas_guarded() -> Result<()> {
    let cmd = paths::root().join(r"tools\sync-nas.cmd");
    let text = std::fs::read_to_string(&cmd).map_err(|e| anyhow::anyhow!("không đọc được {}: {e}", cmd.display()))?;
    let root = paths::root();
    for (src, dst) in mirror_pairs(&text) {
        if !src.exists() {
            anyhow::bail!("bỏ qua đồng bộ: nguồn {} không có (ổ / NAS chưa kết nối?)", src.display());
        }
        let app = src.canonicalize().ok() == root.canonicalize().ok();
        let (s, d) = if app { (history_count(&src), history_count(&dst)) } else { (count_files(&src, 200_000), count_files(&dst, 200_000)) };
        if mirror_looks_wiped(s, d) {
            let msg = format!("bỏ qua đồng bộ NAS: nguồn {} chỉ có {s} file so với {d} ở {} (đồng bộ gương sẽ xoá bản ở đích). Kiểm tra / chép lại lịch sử trước.", src.display(), dst.display());
            crate::paths::log_line("security.log", &msg);
            anyhow::bail!(msg);
        }
    }
    let ok = Command::new("cmd").arg("/c").arg(&cmd).creation_flags(NO_WINDOW).status().map(|s| s.success()).unwrap_or(false);
    anyhow::ensure!(ok, "đồng bộ lỗi, xem data\\logs\\sync-nas.log");
    Ok(())
}

/// Gia tri moi rong (may vua cai lai) -> giu gia tri cu trong manifest
fn keep_old(old: &serde_json::Value, key: &str, new: serde_json::Value) -> serde_json::Value {
    let empty = match &new {
        serde_json::Value::Array(a) => a.is_empty(),
        serde_json::Value::Object(o) => o.get("path_add").and_then(|v| v.as_array()).is_none_or(|a| a.is_empty()) && o.get("vars").and_then(|v| v.as_object()).is_none_or(|m| m.is_empty()),
        serde_json::Value::Null => true,
        _ => false,
    };
    match old.get(key) {
        Some(o) if empty && !o.is_null() => o.clone(),
        _ => new,
    }
}

/// Ban du phong brain tren may (tools\sync-nas.cmd chep brain ve day), phong NAS hong: <thu muc app>-BrainBackup\brain
pub fn brain_local_backup() -> PathBuf {
    PathBuf::from(format!("{}-BrainBackup", paths::root().display())).join("brain")
}

/// NAS mat brain: lay lai tu ban du phong o D (khong ghi de file dang co); khong co ban du phong thi tao moi
fn restore_brain(cfg: &Config, log: &mut dyn FnMut(String)) -> Result<()> {
    let bk = brain_local_backup();
    if bk.join("BRAIN.md").exists() {
        log(format!("chép brain từ {} lên {}…", bk.display(), cfg.brain_dir.display()));
        robocopy(&bk, &cfg.brain_dir, false)?;
    }
    crate::brain::init(cfg)
}

#[cfg(test)]
mod t142_sync_tests {
    use super::*;
    #[test]
    fn parse_pairs_and_guard() {
        let cmd = "@echo off\r\nrem x\r\nrobocopy \"D:\\App\" \"Z:\\App\\D-App\" /MIR /XD \"D:\\App\\code\\target\" /R:1\r\nrobocopy \"Z:\\App\\brain\" \"D:\\App-BrainBackup\\brain\" /MIR\r\nrobocopy \"a\" \"b\" /E\r\n";
        let p = mirror_pairs(cmd);
        assert_eq!(p, vec![(PathBuf::from("D:\\App"), PathBuf::from("Z:\\App\\D-App")), (PathBuf::from("Z:\\App\\brain"), PathBuf::from("D:\\App-BrainBackup\\brain"))]);
        assert!(mirror_looks_wiped(0, 5000));
        assert!(mirror_looks_wiped(40, 5000));
        assert!(!mirror_looks_wiped(4800, 5000));
        assert!(!mirror_looks_wiped(0, 10), "đích còn ít thì không chặn (máy mới)");
    }
    #[test]
    fn counts_history() {
        let d = std::env::temp_dir().join(format!("dcb-b5-{}", std::process::id()));
        std::fs::create_dir_all(d.join("data\\inbox\\processed")).unwrap();
        std::fs::create_dir_all(d.join("data\\groups\\g1")).unwrap();
        std::fs::write(d.join("data\\inbox\\processed\\a.json"), b"x").unwrap();
        std::fs::write(d.join("data\\groups\\g1\\b.bin"), b"x").unwrap();
        assert_eq!(history_count(&d), 2);
        assert_eq!(history_count(&d.join("khong-co")), 0);
        let _ = std::fs::remove_dir_all(&d);
    }
}

#[cfg(test)]
mod t142_bundle_tests {
    #[test]
    fn bundle_has_assets_and_webview_loader() {
        if std::env::var_os("AGENTBOT_HOME").is_none() {
            return;
        }
        let r = crate::paths::root();
        std::fs::create_dir_all(r.join("assets").join("fonts")).unwrap();
        std::fs::write(r.join("assets").join("fonts").join("thu.ttf"), b"font").unwrap();
        std::fs::write(r.join("WebView2Loader.dll"), b"dll").unwrap();
        let nas = std::env::temp_dir().join(format!("dcb-b9-{}", std::process::id()));
        let mut cfg = crate::config::Config::default();
        cfg.brain_dir = nas.join("brain");
        std::fs::create_dir_all(&cfg.brain_dir).unwrap();
        let dir = super::backup(&cfg).unwrap();
        assert!(dir.join("assets").join("fonts").join("thu.ttf").is_file());
        assert!(dir.join("WebView2Loader.dll").is_file());
        let k = std::fs::read_to_string(dir.join("KhoiPhuc.cmd")).unwrap();
        assert!(k.contains("WebView2Loader.dll") && k.contains("\\assets\\"));
        let _ = std::fs::remove_dir_all(&nas);
    }
}

#[cfg(test)]
mod t143_sync_tests {
    use std::path::Path;
    #[test]
    fn no_nas_no_sync_task() {
        use super::wants_nas_sync as w;
        assert!(!w(Path::new(r"D:\TroLy\brain"), true, false), "brain ở D: thì không cần đồng bộ NAS");
        assert!(w(Path::new(r"Z:\TroLy\brain"), true, true));
        assert!(w(Path::new(r"\\nas\share\brain"), true, false));
        assert!(!w(Path::new(r"Z:\TroLy\brain"), false, true), "không có sync-nas.cmd");
    }
}
