//! Tách từ main.rs (t113 P4: chia file lớn, không đổi hành vi).
#![allow(unused_imports)]
use super::*;

pub(super) struct DiagProgress(std::sync::atomic::AtomicBool);
impl zalo::login_qr::Progress for DiagProgress {
    fn status(&self, _s: &str) {}
    fn qr_ready(&self, png: &[u8]) {
        println!("• Tạo mã QR: OK ({} byte PNG)", png.len());
        self.0.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

pub(super) async fn diag() -> Result<()> {
    use std::sync::Arc;
    let jar = Arc::new(reqwest_cookie_store::CookieStoreMutex::new(Default::default()));
    let http = zalo::session::client(&jar, zalo::session::USER_AGENT)?;
    match zalo::session::detect_api_version(&http).await {
        Ok((t, v)) => println!("• API Zalo Web: type {t}, version {v}"),
        Err(e) => println!("• API version: LỖI {e} (sẽ dùng mặc định 30/695)"),
    }
    let p = Arc::new(DiagProgress(Default::default()));
    let login = zalo::login_qr::ZaloLogin::new()?;
    let p2 = Arc::clone(&p);
    let r = tokio::time::timeout(std::time::Duration::from_secs(20), async move { login.login(p2.as_ref(), 1).await }).await;
    if !p.0.load(std::sync::atomic::Ordering::SeqCst) {
        println!("• Tạo mã QR: LỖI {:?}", r.err().map(|_| "quá thời gian".to_string()).or(None));
    }
    println!("• Antigravity: {}", agents::agy_path().map(|p| p.display().to_string()).unwrap_or_else(|| "không thấy".into()));
    println!("• Claude Desktop đang chạy: {}", agents::claude_desktop_running());
    Ok(())
}

pub(super) fn scheduler_parse_past(s: &str) -> Result<i64> {
    let s = s.trim();
    for f in ["%Y-%m-%d %H:%M", "%Y-%m-%d %H:%M:%S", "%d/%m/%Y %H:%M", "%Y-%m-%d"] {
        if let Ok(n) = chrono::NaiveDateTime::parse_from_str(s, f).or_else(|_| chrono::NaiveDate::parse_from_str(s, f).map(|d| d.and_hms_opt(0, 0, 0).unwrap())) {
            use chrono::TimeZone;
            if let Some(d) = chrono::Local.from_local_datetime(&n).single() {
                return Ok(d.timestamp_millis());
            }
        }
    }
    bail!("không hiểu thời gian '{s}'")
}

pub(super) fn describe(s: &scheduler::Schedule) -> String {
    let mut v = vec![if s.alarm { "báo thức".to_string() } else { "nhắc".to_string() }];
    if s.daily {
        v.push("hằng ngày".into());
    }
    if s.weekly {
        v.push("hằng tuần".into());
    }
    if let Some(e) = s.every_secs {
        v.push(format!("nhắc lại mỗi {e} giây"));
    }
    if let Some(m) = s.max_minutes {
        v.push(format!("tối đa {m} phút"));
    }
    v.join(", ")
}

/// t110: gemini-video / gemini-audio — chuẩn bị tệp ở CLI, hỏi Gemini web trong DCB, lưu câu trả lời ra .md
#[allow(clippy::too_many_arguments)]
pub(super) fn gemini_media(audio: bool, path: Option<String>, url: Option<String>, ask: String, from: Option<String>, to: Option<String>, accept: bool, because: String) -> anyhow::Result<()> {
    if accept {
        agentbot::primary_cli::owner_order(&because)?;
    }
    // t113 P1: chuẩn bị tệp (tải / cắt / đổi định dạng) nằm trong plugin media
    let abs = |p: &str| std::fs::canonicalize(p.trim().trim_matches('"')).map(|c| c.to_string_lossy().trim_start_matches(r"\\?\").to_string()).unwrap_or_else(|_| p.to_string());
    let req = serde_json::json!({"path": path.as_deref().map(abs), "url": url, "audio": audio, "from": from, "to": to});
    let pj: serde_json::Value = serde_json::from_str(&agentbot::plugins::invoke_here("media", &["prepare", &req.to_string()])?)?;
    let ps = |k: &str| pj[k].as_str().unwrap_or("").to_string();
    let (p_file, p_tmp, p_source) = (ps("file"), std::path::PathBuf::from(ps("tmp")), ps("source"));
    let p_note: Vec<String> = pj["note"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
    let prompt = agentbot::gemmedia::build_prompt(&ask, if audio { agentbot::gemmedia::ASK_AUDIO } else { agentbot::gemmedia::ASK_VIDEO });
    let arg = serde_json::json!({"file": p_file, "prompt": prompt, "accept": accept, "because": because.trim()}).to_string();
    let t0 = std::time::Instant::now();
    let out = agentbot::zrpc::call_wait("gem-media", &arg, 1900);
    if !p_tmp.as_os_str().is_empty() {
        let _ = std::fs::remove_dir_all(&p_tmp);
    }
    let out = out?;
    if out.starts_with("Lỗi:") {
        print!("{out}");
        std::process::exit(1);
    }
    let id = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let dir = agentbot::paths::root().join("files").join("gemini-media").join(&id);
    std::fs::create_dir_all(&dir)?;
    let md = dir.join("tra-loi.md");
    let head = format!(
        "# Gemini {} — {}\n\nNguồn: {}\nThời lượng: {} · {}x{} · tiếng: {}\n{}Câu hỏi: {}\nThời gian xử lý: {} giây\n\n---\n\n",
        if audio { "nghe" } else { "xem" },
        chrono::Local::now().format("%d/%m/%Y %H:%M"),
        p_source,
        ps("mmss"),
        pj["width"].as_u64().unwrap_or(0),
        pj["height"].as_u64().unwrap_or(0),
        if pj["has_audio"].as_bool() == Some(true) { "có" } else { "không" },
        p_note.iter().map(|n| format!("Ghi chú: {n}\n")).collect::<String>(),
        if ask.trim().is_empty() { "(mặc định)" } else { ask.trim() },
        t0.elapsed().as_secs()
    );
    std::fs::write(&md, format!("{head}{}\n", out.trim()))?;
    let n = out.chars().count();
    if n > 4000 {
        println!("{}\n…(còn {} ký tự, xem đủ trong file)", out.chars().take(4000).collect::<String>(), n - 4000);
    } else {
        println!("{}", out.trim());
    }
    for x in &p_note {
        println!("Ghi chú: {x}");
    }
    println!("Đã lưu: {}", md.display());
    Ok(())
}

/// t113: `agentbot.exe plugins ...` — nói với DCB (bộ nạp nằm trong DCB)
pub(super) fn plugins_cli(action: &str, target: Option<&str>, yes: bool) -> anyhow::Result<()> {
    let (op, arg) = match action {
        "list" => ("plugin-list", String::new()),
        "load" => {
            let p = target.ok_or_else(|| anyhow::anyhow!("cần đường dẫn DLL: plugins load <file.dll>"))?;
            let abs = std::fs::canonicalize(p).map(|x| x.to_string_lossy().trim_start_matches(r"\\?\").to_string()).unwrap_or_else(|_| p.to_string());
            ("plugin-load", serde_json::json!({"path": abs, "yes": yes}).to_string())
        }
        a => ("plugin-act", serde_json::json!({"action": a, "name": target.ok_or_else(|| anyhow::anyhow!("cần tên plugin: plugins {a} <tên>"))?}).to_string()),
    };
    let out = agentbot::zrpc::call_wait(op, &arg, 420)?;
    if out.starts_with("Lỗi:") {
        if out.contains("CẦN_XÁC_NHẬN") {
            eprintln!("File nằm ngoài thư mục plugins của app và ngoài thư mục build của dev. Chỉ nạp DLL do dev build; chắc chắn thì chạy lại kèm --yes.");
        } else {
            eprintln!("{}", out.trim_end());
        }
        std::process::exit(1);
    }
    if op != "plugin-list" {
        println!("{}", out.trim_end());
        return Ok(());
    }
    let list: Vec<serde_json::Value> = serde_json::from_str(&out)?;
    if list.is_empty() {
        println!("Chưa có plugin nào trong {}", agentbot::plugins::root().display());
    }
    for p in list {
        let s = |k: &str| p[k].as_str().unwrap_or("").to_string();
        let arr = |k: &str| p[k].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_default();
        let st = match p["st"].as_str().unwrap_or("") {
            "Loaded" => "ĐÃ NẠP",
            "Error" => "LỖI",
            "Off" => "TẮT",
            "Hung" => "TREO",
            "Locked" => "KHOÁ",
            _ => "CHƯA CÓ BẢN",
        };
        println!("{} {} — {}{}", s("name"), s("version"), st, if s("loaded_at").is_empty() { String::new() } else { format!(" (nạp {})", s("loaded_at")) });
        if !arr("commands").is_empty() {
            println!("  lệnh: {}   quyền: {}", arr("commands"), arr("perms"));
        }
        if !s("err").is_empty() {
            println!("  lỗi: {}", s("err"));
        }
        if !s("locked").is_empty() {
            println!("  KHOÁ: {} (plugins unlock {})", s("locked"), s("name"));
        }
        if !s("checking").is_empty() {
            println!("  đang kiểm định bản mới {}…", s("checking"));
        }
        for c in p["checks"].as_array().cloned().unwrap_or_default().iter().take(3) {
            let ok = c["ok"].as_bool() == Some(true);
            println!(
                "  kiểm định {} {} · {}: {}",
                c["at"].as_str().unwrap_or(""),
                c["version"].as_str().unwrap_or(""),
                if ok { "ĐẠT" } else { "LỖI" },
                if ok { format!("{} giây, bộ nhớ +{:.0} MB", c["secs"].as_u64().unwrap_or(0), c["mem_mb"].as_f64().unwrap_or(0.0)) } else { format!("bước {} — {}", c["step"].as_str().unwrap_or(""), c["reason"].as_str().unwrap_or("")) }
            );
        }
        for c in p["incidents"].as_array().cloned().unwrap_or_default().iter().take(3) {
            println!("  {} {}: {} {} ({})", c["at"].as_str().unwrap_or(""), c["version"].as_str().unwrap_or(""), if c["kind"].as_str() == Some("treo") { "TREO" } else { "VĂNG DCB" }, c["when"].as_str().unwrap_or(""), c["hash"].as_str().unwrap_or(""));
        }
        if let Some(v) = p["prev"].as_str() {
            println!("  có bản cũ {v} để quay về (plugins rollback {})", s("name"));
        }
    }
    Ok(())
}

/// t113: task Windows "AgentBot\DCB watchdog" chạy `DCB.exe --watchdog` mỗi 2 phút (ẩn, không lấy focus)
pub(super) fn watchdog_cli(action: &str) -> anyhow::Result<()> {
    const TN: &str = r"AgentBot\DCB watchdog";
    let run = |args: &[&str]| -> anyhow::Result<std::process::Output> { Ok(std::process::Command::new("schtasks").args(args).creation_flags(0x0800_0000).output()?) };
    match action {
        "install" => {
            let exe = agentbot::paths::root().join("DCB.exe");
            if !exe.is_file() {
                anyhow::bail!("không thấy {}", exe.display());
            }
            let tr = format!("\"{}\" --watchdog", exe.display());
            let o = run(&["/Create", "/F", "/TN", TN, "/SC", "MINUTE", "/MO", "2", "/TR", &tr])?;
            if !o.status.success() {
                anyhow::bail!("tạo task lỗi: {}", String::from_utf8_lossy(&o.stderr).trim());
            }
            agentbot::paths::log_line("security.log", "watchdog: đã tạo task DCB watchdog (mỗi 2 phút)");
            println!("Đã bật watchdog: mỗi 2 phút kiểm DCB, chết bất thường thì tự chạy lại ngầm. Anh bấm \"Thoát hẳn\" ở khay thì watchdog để yên.");
        }
        "remove" => {
            let o = run(&["/Delete", "/F", "/TN", TN])?;
            println!("{}", if o.status.success() { "Đã tắt watchdog." } else { "Watchdog chưa được bật." });
        }
        _ => {
            let o = run(&["/Query", "/TN", TN, "/FO", "LIST", "/V"])?;
            if !o.status.success() {
                println!("Watchdog: CHƯA BẬT (agentbot.exe watchdog install)");
                return Ok(());
            }
            let t = String::from_utf8_lossy(&o.stdout);
            println!("Watchdog: ĐÃ BẬT");
            for l in t.lines().filter(|l| ["Last Run Time", "Next Run Time", "Last Result", "Status"].iter().any(|k| l.trim_start().starts_with(k))) {
                println!("  {}", l.trim());
            }
        }
    }
    Ok(())
}
