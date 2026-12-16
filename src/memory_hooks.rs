//! Chong "quen" khi Claude Code compact: 3 hook ghi/nap bo nho tren NAS (brain/sessions, brain/memory).
//! - PreCompact : sao luu nguyen transcript len NAS + dan model "phai giu gi" khi tom tat (stdout, <10k ky tu)
//! - PostCompact: luu nguyen van ban tom tat (compact_summary) len NAS
//! - SessionStart (startup|resume|compact): nap lai viec dang cho, ghi nho dai han, tom tat gan nhat (additionalContext)
//! Hook KHONG BAO GIO chan compact: loi gi cung exit 0.

use std::{io::Read, path::PathBuf};

use serde_json::{json, Value};

use crate::{brain, config::Config, paths};

const MAX_CTX: usize = 9_500;

fn hlog(line: &str) {
    paths::log_line("hooks.log", line);
}

/// Thu muc luu cua 1 phien; NAS loi -> luu tam o may (data\brain-local)
fn session_dir(cfg: &Config, sid: &str) -> PathBuf {
    let safe: String = sid.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    let safe = if safe.is_empty() { "unknown".to_string() } else { safe };
    for base in [brain::dir(cfg).join("sessions"), paths::data().join("brain-local").join("sessions")] {
        let d = base.join(&safe);
        if std::fs::create_dir_all(&d).is_ok() {
            return d;
        }
    }
    paths::data().join("brain-local").join("sessions").join(safe)
}

fn index_line(cfg: &Config, line: &str) {
    use std::io::Write;
    let p = brain::dir(cfg).join("sessions").join("INDEX.md");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&p) {
        let _ = writeln!(f, "- {} · {line}", chrono::Local::now().format("%Y-%m-%d %H:%M"));
    }
}


fn is_primary(cfg: &Config, inp: &Value) -> bool {
    let sid = inp["session_id"].as_str().unwrap_or("");
    let cwd = inp["cwd"].as_str().unwrap_or("").trim_end_matches(['\\', '/']).to_lowercase();
    let root = paths::root().display().to_string().trim_end_matches(['\\', '/']).to_lowercase();
    cwd == root || cfg.primary_session.as_deref().is_some_and(|p| p.ends_with(sid) && !sid.is_empty())
}

/// Diem vao: `agentbot hook <su-kien>`, JSON cua Claude Code o stdin
pub fn run(event: &str) -> anyhow::Result<()> {
    let mut raw = String::new();
    let _ = std::io::stdin().read_to_string(&mut raw);
    let inp: Value = serde_json::from_str(&raw).unwrap_or(Value::Null);
    let cfg = Config::load().unwrap_or_default();
    let sid = inp["session_id"].as_str().unwrap_or("unknown").to_string();
    let now = chrono::Local::now();
    match event {
        "pre-compact" => {
            let d = session_dir(&cfg, &sid);
            let mut saved = String::from("(không sao lưu được transcript)");
            if let Some(tp) = inp["transcript_path"].as_str() {
                // transcript JSONL chua toan bo phien tu dau -> ghi de 1 ban moi nhat
                match std::fs::copy(tp, d.join("transcript.jsonl")) {
                    Ok(n) => saved = format!("{} ({} KB)", d.join("transcript.jsonl").display(), n / 1024),
                    Err(e) => hlog(&format!("pre-compact {sid}: chép transcript lỗi: {e}")),
                }
            }
            hlog(&format!("pre-compact {sid} trigger={} cwd={} -> {saved}", inp["trigger"].as_str().unwrap_or("?"), inp["cwd"].as_str().unwrap_or("?")));
            index_line(&cfg, &format!("`{sid}` compact ({}) · transcript: {saved}", inp["trigger"].as_str().unwrap_or("?")));
            // stdout = huong dan cho ban tom tat
            println!(
                "Khi tóm tắt cuộc trò chuyện này, BẮT BUỘC giữ nguyên văn (không rút gọn mất):\n\
1. Mọi tin Zalo của anh chưa xử lý xong, kèm id tin (dạng m2026…) và anh yêu cầu gì.\n\
2. Các câu hỏi đánh số đang chờ anh trả lời: câu hỏi, các phương án, id tin.\n\
3. Việc đã giao cho agent nào (researcher/quick/developer/phiên Claude nào, ID phiên), trạng thái, kết quả.\n\
4. Quyết định anh đã chốt và lý do; quy tắc anh dặn thêm trong phiên.\n\
5. Đường dẫn file, lệnh, ID, số liệu cụ thể đang dùng; lỗi đã gặp và cách đã sửa.\n\
6. Việc đang làm dở và bước tiếp theo.\n\
Transcript đầy đủ trước khi tóm tắt đã lưu ở: {saved}. Ghi đường dẫn này vào bản tóm tắt để tra lại khi cần."
            );
        }
        "post-compact" => {
            let d = session_dir(&cfg, &sid);
            let summary = inp["compact_summary"].as_str().unwrap_or("").to_string();
            let f = d.join(format!("summary-{}.md", now.format("%Y%m%d-%H%M%S")));
            let body = format!("# Tóm tắt compact · phiên {sid} · {}\n\ncwd: {}\ntrigger: {}\n\n{}\n", now.format("%Y-%m-%d %H:%M:%S"), inp["cwd"].as_str().unwrap_or("?"), inp["trigger"].as_str().unwrap_or("?"), summary);
            match std::fs::write(&f, body) {
                Ok(()) => {
                    let _ = std::fs::write(d.join("LATEST.txt"), f.display().to_string());
                    hlog(&format!("post-compact {sid}: lưu tóm tắt {} ký tự -> {}", summary.chars().count(), f.display()));
                }
                Err(e) => hlog(&format!("post-compact {sid}: ghi tóm tắt lỗi: {e}")),
            }
        }
        "session-start" => {
            let source = inp["source"].as_str().unwrap_or("?");
            let mem = brain::dir(&cfg).join("memory");
            let mut ctx = format!("=== BỘ NHỚ AGENTBOT trên NAS (tự nạp lại · nguồn: {source}) ===\n");
            ctx.push_str(&crate::persona::block(&cfg));
            if !brain::available(&cfg) {
                ctx.push_str(&format!("CẢNH BÁO: không đọc được brain ({}). Ghi nhớ tạm sẽ nằm ở {}.\n", brain::dir(&cfg).display(), crate::paths::data().join("brain-local").display()));
            }
            if is_primary(&cfg, &inp) {
                ctx.push_str(&format!(
                    "Em là PRIMARY của AgentBot. Giao thức: {} (đọc lại nếu không nhớ rõ). Việc đầu tiên: chạy `{cli} status --primary`; nếu kết quả là asleep thì chạy lại lệnh chờ `{cli} wait` ở nền rồi xử lý tin đang chờ.\n",
                    brain::dir(&cfg).join("PRIMARY.md").display(),
                    cli = crate::paths::cli_exe().display()
                ));
            }
            ctx.push_str(&format!(
                "Quy tắc nhớ (hội thoại sẽ bị tóm tắt, ghi ra file NGAY): việc dở -> `agentbot.exe task add/update`; điều anh dặn nhớ lâu -> `agentbot.exe note --because <id tin anh> --text \"…\"`; tài liệu/chủ đề dài -> file riêng trong {} (dòng đầu \"> mô tả\"). KHÔNG ghi nội dung group hay tin người khác vào ghi-nho/PERSONA.\n",
                mem.display()
            ));
            ctx.push_str(&crate::memstore::session_block(&cfg));
            ctx.push_str(&crate::kb::index(&cfg));
            // PostCompact co the chay SAU SessionStart -> chi ra thu muc + transcript (da chep o PreCompact)
            let d = session_dir(&cfg, &sid);
            let tr = d.join("transcript.jsonl");
            if tr.exists() {
                let mut sums: Vec<_> = std::fs::read_dir(&d).map(|it| it.flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.starts_with("summary-")).collect()).unwrap_or_default();
                sums.sort();
                ctx.push_str(&format!(
                    "\nPhiên này đã từng được tóm tắt. Transcript đầy đủ (trước lần tóm tắt gần nhất): {}\nCác bản tóm tắt lưu trong thư mục {} ({} bản{}).\nNếu thiếu chi tiết (id tin, đường dẫn, số liệu, lời anh dặn), tra 2 nguồn này (vd grep trong transcript) thay vì đoán.\n",
                    tr.display(),
                    d.display(),
                    sums.len(),
                    sums.last().map(|n| format!(", mới nhất: {n}")).unwrap_or_default()
                ));
            }
            ctx.push_str("=== HẾT BỘ NHỚ ===\n");
            if ctx.chars().count() > MAX_CTX {
                ctx = ctx.chars().take(MAX_CTX).collect::<String>() + "\n…(cắt bớt)";
            }
            hlog(&format!("session-start {sid} source={source} primary={} -> nạp {} ký tự", is_primary(&cfg, &inp), ctx.chars().count()));
            println!("{}", json!({"hookSpecificOutput": {"hookEventName": "SessionStart", "additionalContext": ctx}}));
        }
        other => hlog(&format!("hook lạ: {other}")),
    }
    Ok(())
}
