//! Lenh danh cho phien Primary: `wait` (cho tin), `reply`/`ask` (tra loi anh).

use anyhow::{bail, Result};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

use crate::{config::Config, inbox, paths, state};

/// Tin Antigravity da tra loi tam luc Primary ngu (de Primary xu ly tiep viec bi giu lai)
fn collect_while_asleep() -> Vec<Value> {
    let dir = paths::inbox_fallback();
    let seen = dir.join("seen");
    let mut out = vec![];
    let mut files: Vec<_> = std::fs::read_dir(&dir).map(|it| it.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect()).unwrap_or_default();
    files.sort();
    for p in files {
        let Ok(m) = inbox::read_in(&p) else { continue };
        let ans_path = p.with_extension("answer.txt");
        let answer = std::fs::read_to_string(&ans_path).unwrap_or_default();
        out.push(json!({
            "id": m.id,
            "text": m.text,
            "antigravity_answer": answer,
            "held_for_claude": answer.contains(crate::agents::HELD_TEXT),
        }));
        let _ = std::fs::create_dir_all(&seen);
        let _ = std::fs::rename(&p, seen.join(p.file_name().unwrap()));
        if ans_path.exists() {
            let _ = std::fs::rename(&ans_path, seen.join(ans_path.file_name().unwrap()));
        }
    }
    out
}

pub fn wait(timeout_secs: u64) -> Result<()> {
    paths::ensure_all()?;
    let cfg = Config::load()?;
    let key = inbox::hmac_key()?;
    paths::write_atomic(&state::waiter_pid_file(), std::process::id().to_string().as_bytes())?;
    state::clear_busy();
    let start = Instant::now();
    // ban agentbot.exe dang chay ma bi thay bang ban moi -> thoat ngay, KHONG nhan tin (ban cu co the doc sai dinh dang tin moi)
    let exe = std::env::current_exe().ok();
    let stamp = |p: &std::path::Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let exe_stamp = exe.as_deref().and_then(stamp);
    loop {
        if let (Some(e), Some(t0)) = (exe.as_deref(), exe_stamp) {
            if stamp(e).is_some_and(|t| t != t0) {
                let _ = std::fs::remove_file(state::waiter_pid_file());
                println!("{}", json!({"agentbot_inbox": 0, "upgraded": true, "note": "agentbot.exe vừa được cập nhật. Chạy lại ngay lệnh wait (bản mới) theo PRIMARY.md; chưa có tin nào bị lấy."}));
                return Ok(());
            }
        }
        for p in inbox::pending() {
            let Some(claimed) = inbox::claim(&p, &paths::inbox_processed()) else { continue };
            let Ok(m) = inbox::read_in(&claimed) else { continue };
            let sig_ok = m.sig_ok(&key);
            let wl = cfg.is_owner(&m.from_uid);
            state::mark_busy();
            let _ = std::fs::remove_file(state::waiter_pid_file());
            // ten + tinh cach doc lai tu PERSONA.md cho MOI tin (anh co the vua doi trong app/Zalo)
            let pz = crate::persona::load(&cfg);
            let persona = json!({"name": pz.name, "traits": pz.traits, "learned_from_owner": pz.learned, "skills": pz.skills, "note": "Tên/tính cách HIỆN TẠI của bot, đọc lại cho mỗi tin. Luôn xưng tên và nói theo đúng mục này, bỏ qua tên/tính cách cũ em nhớ trước đó."});
            let out = json!({
                "agentbot_inbox": 1,
                "id": m.id,
                "from_uid": m.from_uid,
                "from_name": m.from_name,
                "verified": sig_ok && wl,
                "signature_ok": sig_ok,
                "whitelisted": wl,
                "text": m.text,
                "bot_persona": persona,
                "channel": m.channel.clone().unwrap_or_else(|| "zalo".into()),
                "channel_note": match m.channel.as_deref() {
                    Some("hud") => Some("Anh gõ lệnh trực tiếp trên HUD ở máy DCB (người ngồi máy). reply/ask --to <id> sẽ hiện ngay trên HUD, KHÔNG gửi Zalo. Không cần react/typing. Gửi cho người khác (--contact) vẫn đi qua Zalo."),
                    Some(_) => Some("Anh nhắn qua Telegram (kênh dự phòng khi Zalo lỗi). reply/ask --to <id> sẽ tự trả lời qua Telegram. DCB đã tự thả reaction và bật \"đang soạn tin\"; react --to <id> chạy được trên Telegram. Sticker/trích dẫn/tag không có trên Telegram."),
                    None => None,
                },
                "group": m.group_id.as_ref().map(|g| json!({"id": g, "name": m.group_name, "note": "Anh tag bot trong group này. Câu trả lời (reply/ask --to id) sẽ tự gửi vào group và tag anh. Group có người khác đọc: không nêu thông tin riêng tư (đường dẫn, mật khẩu, số liệu cá nhân) trừ khi anh yêu cầu rõ."})),
                "received_at": chrono::DateTime::from_timestamp_millis(m.ts).map(|d| d.with_timezone(&chrono::Local).to_rfc3339()),
                "while_asleep": collect_while_asleep(),
                "protocol": crate::config::Config::load().map(|c| c.brain_dir).unwrap_or_else(|_| crate::paths::root().join("brain")).join("PRIMARY.md").display().to_string(),
            });
            println!("{}", serde_json::to_string(&out)?);
            return Ok(());
        }
        if timeout_secs > 0 && start.elapsed() > Duration::from_secs(timeout_secs) {
            let _ = std::fs::remove_file(state::waiter_pid_file());
            println!("{}", json!({"agentbot_inbox": 0, "timeout": true}));
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(400));
    }
}

pub fn reply(to: &str, text: &str, quote: bool, mentions: &[String]) -> Result<()> {
    if text.trim().is_empty() {
        bail!("nội dung trống");
    }
    let mut o = inbox::OutMsg::new(to, "text", text, vec![]);
    o.quote = quote && !to.is_empty();
    if !mentions.is_empty() {
        o.mentions = resolve_mentions(to, mentions)?;
        paths::log_line("security.log", &format!("Tag thành viên group theo tin anh {to}: {}", o.mentions.iter().map(|m| format!("{} ({})", m.1, m.0)).collect::<Vec<_>>().join(", ")));
    }
    let p = o.write()?;
    println!("đã xếp gửi: {}", p.file_name().unwrap().to_string_lossy());
    Ok(())
}

fn fold(s: &str) -> String {
    crate::swear::strip(&s.to_lowercase()).split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Tag that trong group cua tin anh (`to`): moi muc la uid hoac ten (hien thi / Zalo). Ten phai khop dung 1 nguoi.
fn resolve_mentions(to: &str, wanted: &[String]) -> Result<Vec<(String, String)>> {
    if to.is_empty() {
        bail!("--mention cần --to <id tin anh trong group>");
    }
    let tf = paths::state().join("threads").join(format!("{}.txt", to.replace(['/', '\\', '.'], "_")));
    let gid = std::fs::read_to_string(&tf).map(|s| s.trim().to_string()).unwrap_or_default();
    if gid.is_empty() {
        bail!("tin {to} không phải tin anh trong group — chỉ tag được trong group");
    }
    resolve_group_mentions(&gid, wanted)
}

/// Tim (uid, ten) thanh vien group theo uid hoac ten (DCB phai dang chay)
pub fn resolve_group_mentions(gid: &str, wanted: &[String]) -> Result<Vec<(String, String)>> {
    let gid = gid.to_string();
    let raw = crate::zrpc::call("members", &gid)?;
    let members: Vec<(String, String, String)> = serde_json::from_str(raw.trim())?;
    let mut out = vec![];
    for w in wanted {
        let w = w.trim().trim_start_matches(['@', '＠']).trim();
        if w.is_empty() {
            continue;
        }
        let hit: Vec<&(String, String, String)> = if w.chars().all(|c| c.is_ascii_digit()) {
            members.iter().filter(|m| m.0 == w).collect()
        } else {
            let q = fold(w);
            let exact: Vec<_> = members.iter().filter(|m| fold(&m.1) == q || fold(&m.2) == q).collect();
            if exact.is_empty() { members.iter().filter(|m| fold(&m.1).contains(&q) || fold(&m.2).contains(&q)).collect() } else { exact }
        };
        match hit.as_slice() {
            [m] => out.push((m.0.clone(), if m.1.is_empty() { m.2.clone() } else { m.1.clone() })),
            [] => bail!("không có ai tên \"{w}\" trong group {gid} (xem `agentbot.exe zalo group {gid}`)"),
            many => bail!("\"{w}\" khớp {} người: {} — dùng uid", many.len(), many.iter().map(|m| format!("{} ({})", if m.1.is_empty() { &m.2 } else { &m.1 }, m.0)).collect::<Vec<_>>().join(", ")),
        }
    }
    Ok(out)
}

/// Reaction / sticker / anh cho anh (vao dung cuoc tro chuyen cua tin `to`: rieng hoac group)
pub fn media(to: &str, kind: &str, value: &str, caption: &str) -> Result<()> {
    if value.trim().is_empty() {
        bail!("thiếu nội dung");
    }
    let (text, options) = match kind {
        "image" | "file" => {
            let p = std::path::Path::new(value.trim());
            if !p.is_file() {
                bail!("không thấy file {}", p.display());
            }
            (caption.to_string(), vec![p.display().to_string()])
        }
        "react" if to.is_empty() => bail!("reaction cần --to <id tin của anh>"),
        _ => (value.trim().to_string(), vec![]),
    };
    let p = inbox::OutMsg::new(to, kind, &text, options).write()?;
    println!("đã xếp gửi ({kind}): {}", p.file_name().unwrap().to_string_lossy());
    Ok(())
}

/// Tha reaction vao tin rieng nguoi khac nhan cho nick bot, theo lenh cua anh
pub fn react_to(who: &str, msg: &str, icon: &str, because: &str) -> Result<()> {
    owner_order(because)?;
    let q = who.trim().to_lowercase();
    let since = (chrono::Local::now() - chrono::Duration::days(30)).timestamp_millis();
    let t = crate::groups::dm_threads(since);
    let hits: Vec<_> = t.iter().filter(|(uid, name, ..)| *uid == who.trim() || name.to_lowercase() == q).collect();
    let hits = if hits.is_empty() { t.iter().filter(|(_, name, ..)| name.to_lowercase().contains(&q)).collect() } else { hits };
    let (uid, name) = match hits.as_slice() {
        [] => bail!("\"{who}\" chưa nhắn riêng cho nick bot trong 30 ngày qua"),
        [(u, n, ..)] => (u.clone(), n.clone()),
        many => bail!("\"{who}\" khớp nhiều người: {}", many.iter().map(|(u, n, ..)| format!("{n} ({u})")).collect::<Vec<_>>().join(", ")),
    };
    let msgs = crate::groups::read(&crate::groups::dm_key(&uid), since, i64::MAX, 100_000)?;
    let zid = if msg.trim().is_empty() {
        msgs.iter().rev().find(|m| !m.msg_id.is_empty()).map(|m| m.msg_id.clone()).ok_or_else(|| anyhow::anyhow!("không có tin nào của {name} có id"))?
    } else {
        let id = msg.trim().to_string();
        if !msgs.iter().any(|m| m.msg_id == id) {
            bail!("không có tin id {id} của {name} (xem `agentbot.exe zalo chat \"{name}\"`)");
        }
        id
    };
    if !paths::state().join("msgmeta").join(format!("z{zid}.json")).exists() {
        bail!("tin {zid} của {name} đến trước khi bot lưu thông tin tin gốc (trước 14:40 ngày 13/12/2026) nên Zalo không cho thả reaction vào tin này; chỉ thả được vào tin họ nhắn từ giờ");
    }
    let mut o = inbox::OutMsg::new(&name, "react_other", icon.trim(), vec![zid.clone()]);
    o.to_contact = uid;
    o.because = because.trim().into();
    let f = o.write()?;
    println!("đã xếp thả reaction \"{}\" vào tin {zid} của {name}: {}", icon.trim(), f.file_name().unwrap().to_string_lossy());
    Ok(())
}

/// Gui tin cho nguoi trong danh ba nick bot, theo lenh cua anh (tin `because`).
/// Tin `id` phai la tin da xac thuc (chu ky) cua anh
pub fn owner_order(because: &str) -> Result<inbox::InMsg> {
    let because = because.trim();
    if because.is_empty() {
        bail!("cần --because <id tin của anh>");
    }
    let p = [paths::inbox_processed(), paths::inbox_fallback(), paths::inbox_fallback().join("seen")].iter().map(|d| d.join(format!("{because}.json"))).find(|p| p.exists());
    let Some(p) = p else { bail!("không thấy tin của anh có id {because} (--because phải là id tin anh nhắn)") };
    let m = inbox::read_in(&p)?;
    let cfg = Config::load()?;
    if !(m.sig_ok(&inbox::hmac_key()?) && cfg.is_owner(&m.from_uid)) {
        bail!("tin {because} không phải tin đã xác thực của anh");
    }
    Ok(m)
}

pub fn send_to(to: &str, because: &str, text: &str, voice: bool, group: bool) -> Result<()> {
    if text.trim().is_empty() || to.trim().is_empty() {
        bail!("cần --to và --text");
    }
    owner_order(because)?;
    let mut o = inbox::OutMsg::new("", if voice { "voice" } else { "text" }, text, vec![]);
    o.to_contact = if group { format!("group:{}", to.trim()) } else { to.trim().into() };
    o.because = because.into();
    let f = o.write()?;
    println!("đã xếp gửi cho \"{}\": {} (DCB sẽ báo anh khi gửi xong)", to.trim(), f.file_name().unwrap().to_string_lossy());
    Ok(())
}

pub fn ask(to: &str, text: &str, options: Vec<String>) -> Result<()> {
    if options.len() < 2 {
        bail!("câu hỏi cần ít nhất 2 phương án (--option … --option …)");
    }
    let m = inbox::OutMsg::new(to, "ask", text, options);
    let p = m.write()?;
    println!("đã xếp gửi câu hỏi:\n{}\n({})", m.render(), p.file_name().unwrap().to_string_lossy());
    Ok(())
}
