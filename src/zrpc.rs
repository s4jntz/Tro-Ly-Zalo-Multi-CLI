//! Lenh Zalo chi doc cho Primary (danh ba, group, thong tin): `agentbot.exe zalo ...`
//! CLI khong tu ket noi Zalo (tranh dang nhap song song). No ghi yeu cau vao data\state\rpc,
//! daemon (DCB.exe, dang giu phien Zalo) thuc hien roi ghi ket qua.

use std::{path::PathBuf, sync::Arc, time::Duration};

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{paths, zalo::session::Session};

#[derive(Serialize, Deserialize)]
struct Req {
    op: String,
    #[serde(default)]
    arg: String,
}

fn dir() -> PathBuf {
    paths::state().join("rpc")
}

/// Phia CLI: gui yeu cau, cho daemon tra loi (toi da 45 giay)
pub fn call(op: &str, arg: &str) -> Result<String> {
    call_wait(op, arg, 45)
}

/// Nhu `call` nhung cho lau hon (viec dai: Gemini chinh anh, Antigravity cham anh)
pub fn call_wait(op: &str, arg: &str, secs: u64) -> Result<String> {
    if crate::daemon::running_instance().is_none() {
        bail!("DCB chưa chạy (app chạy ngầm giữ kết nối Zalo). Mở DCB rồi thử lại.");
    }
    std::fs::create_dir_all(dir())?;
    let id = format!("{}-{}", chrono::Local::now().format("%H%M%S%3f"), rand::random::<u16>());
    let req = dir().join(format!("{id}.req.json"));
    let out = dir().join(format!("{id}.out.txt"));
    paths::write_atomic(&req, &serde_json::to_vec(&Req { op: op.into(), arg: arg.into() })?)?;
    let t = std::time::Instant::now();
    while t.elapsed() < Duration::from_secs(secs) {
        if let Ok(s) = std::fs::read_to_string(&out) {
            let _ = std::fs::remove_file(&out);
            return Ok(s);
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    let _ = std::fs::remove_file(&req);
    bail!("DCB không trả lời sau {secs} giây (Zalo có thể đang mất kết nối)")
}

/// Phia daemon: xu ly cac yeu cau dang cho
pub async fn serve(sess: Option<Arc<Session>>) {
    let Ok(it) = std::fs::read_dir(dir()) else { return };
    for p in it.flatten().map(|e| e.path()).filter(|p| p.to_string_lossy().ends_with(".req.json")).collect::<Vec<_>>() {
        let Ok(b) = std::fs::read(&p) else { continue };
        let _ = std::fs::remove_file(&p);
        let out = PathBuf::from(p.to_string_lossy().replace(".req.json", ".out.txt"));
        // viec dai (Gemini, cham anh): chay rieng, khong chan vong chinh cua DCB (Zalo, outbox)
        if let Ok(r) = serde_json::from_slice::<Req>(&b) {
            // viec Google tren web (gweb / danh ba): co the vai chuc giay -> chay rieng
            if r.op == "gweb" || r.op.starts_with("contacts-") {
                tokio::spawn(async move {
                    let fut = async {
                        if r.op == "gweb" { crate::gweb::rpc(r.arg.trim()).await } else { crate::contacts::rpc(&r.op, r.arg.trim()).await }
                    };
                    let text = match tokio::time::timeout(Duration::from_secs(300), fut).await {
                        Ok(Ok(t)) => t,
                        Ok(Err(e)) => format!("Lỗi: {e:#}"),
                        Err(_) => "Lỗi: việc Google chạy quá 5 phút".into(),
                    };
                    let _ = paths::write_atomic(&out, text.as_bytes());
                });
                continue;
            }
            // t113: plugin DLL (lệnh plugin có thể chạy lâu, tới 30 phút) — chạy ở luồng riêng
            if r.op.starts_with("plugin-") {
                tokio::task::spawn_blocking(move || {
                    let text = crate::plugins::rpc(&r.op, r.arg.trim());
                    let _ = paths::write_atomic(&out, text.as_bytes());
                });
                continue;
            }
            if r.op.starts_with("gem-") {
                tokio::spawn(async move {
                    let lim = if r.op == "gem-media" { 1800 } else { 600 };
                    let text = match tokio::time::timeout(Duration::from_secs(lim), crate::gemweb::rpc(&r.op, r.arg.trim())).await {
                        Ok(Ok(t)) => t,
                        Ok(Err(e)) => format!("Lỗi: {e:#}"),
                        Err(_) => format!("Lỗi: việc Gemini chạy quá {} phút", lim / 60),
                    };
                    let _ = paths::write_atomic(&out, text.as_bytes());
                });
                continue;
            }
        }
        // moi yeu cau chay rieng (tac vu tokio): lenh Zalo/Gmail/Facebook toi 40 giay khong con chan vong nhan tin, outbox, bao thuc
        let sess = sess.clone();
        tokio::spawn(async move {
        let text = match (serde_json::from_slice::<Req>(&b), &sess) {
            (Err(e), _) => format!("Lỗi: yêu cầu sai định dạng: {e}"),
            // "dang soan tin" cho tin anh nhan qua Telegram: khong can Zalo
            (Ok(r), _) if r.op == "typing" && hud_to(r.arg.trim()) => "HUD: không cần \"đang soạn tin\" (anh đang xem trên HUD)\n".into(),
            (Ok(r), _) if r.op == "typing" && tg_typing(r.arg.trim()).is_some() => tg_typing(r.arg.trim()).unwrap_or_default(),
            // Gmail (khung an cua DCB): khong can Zalo
            (Ok(r), _) if r.op.starts_with("fb-") => match tokio::time::timeout(Duration::from_secs(40), crate::fbweb::rpc(&r.op, r.arg.trim())).await {
                Ok(Ok(t)) => t,
                Ok(Err(e)) => format!("Lỗi: {e:#}"),
                Err(_) => "Lỗi: khung Facebook trả lời quá chậm".into(),
            },
            (Ok(r), _) if r.op.starts_with("sentry-") => crate::sentry::rpc(&r.op, r.arg.trim()).unwrap_or_else(|e| format!("Lỗi: {e:#}")),
            (Ok(r), _) if r.op.starts_with("busy-") => match crate::busy::rpc(&r.op, r.arg.trim()) {
                Ok(t) => t,
                Err(e) => format!("Lỗi: {e:#}"),
            },
            (Ok(r), _) if r.op.starts_with("mail-") => match tokio::time::timeout(Duration::from_secs(40), crate::mailbox::rpc(&r.op, r.arg.trim())).await {
                Ok(Ok(t)) => t,
                Ok(Err(e)) => format!("Lỗi: {e:#}"),
                Err(_) => "Lỗi: khung Gmail trả lời quá chậm".into(),
            },
            (Ok(r), s) if r.op.starts_with("hoa-don-") => match tokio::time::timeout(Duration::from_secs(600), crate::hoadon::rpc(&r.op, r.arg.trim(), s.clone())).await {
                Ok(Ok(t)) => t,
                Ok(Err(e)) => format!("Lỗi: {e:#}"),
                Err(_) => "Lỗi: việc hoá đơn chạy quá 10 phút".into(),
            },
            (Ok(r), _) if r.op == "primary" => primary_rpc(r.arg.trim()).unwrap_or_else(|e| format!("Lỗi: {e:#}")),
            (_, None) => "Lỗi: Zalo chưa kết nối".into(),
            (Ok(r), Some(s)) => match tokio::time::timeout(Duration::from_secs(40), run_retry(s, &r.op, r.arg.trim())).await {
                Ok(Ok(t)) => t,
                Ok(Err(e)) => format!("Lỗi: {e:#}"),
                Err(_) => "Lỗi: Zalo trả lời quá chậm".into(),
            },
        };
        let _ = paths::write_atomic(&out, text.as_bytes());
        });
    }
}

/// Lenh nham vao tin anh go tren HUD?
fn hud_to(arg: &str) -> bool {
    serde_json::from_str::<Value>(arg).ok().and_then(|a| a["to"].as_str().map(|s| crate::inbox::channel_of(s).as_deref() == Some("hud"))).unwrap_or(false)
}

/// Tin anh den tu Telegram -> bat/tat "dang soan tin" tren Telegram. None = khong phai tin Telegram
fn tg_typing(arg: &str) -> Option<String> {
    let a: Value = serde_json::from_str(arg).ok()?;
    let chat = crate::telegram::chat_for(a["to"].as_str().unwrap_or(""))?;
    let secs = a["secs"].as_u64().unwrap_or(120);
    let key = crate::telegram::typing_key(chat);
    if secs == 0 {
        crate::typing::stop(&key, false);
        return Some("đã tắt \"đang soạn tin\" (Telegram)\n".into());
    }
    crate::typing::start(&key, false, secs);
    Some(format!("đang hiện \"đang soạn tin\" {secs} giây trên Telegram (tự tắt khi em gửi trả lời)\n"))
}

fn st(v: &Value, k: &str) -> String {
    match v.get(k) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) | None => String::new(),
        Some(o) => o.to_string(),
    }
}

fn norm(s: &str) -> String {
    s.to_lowercase()
}

/// T126: xem / doi Primary (khong can Zalo). arg: {} hoac {"to": "claude|anti", "because": "<id tin anh>"}
fn primary_rpc(arg: &str) -> Result<String> {
    let a: Value = serde_json::from_str(arg)?;
    let to = a["to"].as_str().unwrap_or("").trim().to_string();
    if to.is_empty() {
        return Ok(format!("{}\n", crate::daemon::primary_now(&crate::config::Config::load()?)));
    }
    let because = a["because"].as_str().unwrap_or("");
    if !crate::daemon::valid_owner_order(because) {
        bail!("không có lệnh hợp lệ của anh (because={because})");
    }
    Ok(format!("{}\n", crate::daemon::set_primary(&to, &format!("lệnh primary set theo tin anh {because}"))?))
}

/// Zalo hay tra HTTP 429 (gui qua nhieu yeu cau) -> doi roi thu lai toi da 3 lan
async fn run_retry(s: &Session, op: &str, arg: &str) -> Result<String> {
    let mut wait = 3u64;
    for _ in 0..3 {
        match run(s, op, arg).await {
            Err(e) if e.to_string().contains("429") => {
                tokio::time::sleep(Duration::from_secs(wait)).await;
                wait *= 2;
            }
            r => return r,
        }
    }
    run(s, op, arg).await
}

async fn run(s: &Session, op: &str, arg: &str) -> Result<String> {
    match op {
        "typing" => {
            // arg: {"to": "<id tin anh>", "secs": N} (secs 0 = tat)
            let a: Value = serde_json::from_str(arg)?;
            let to = a["to"].as_str().unwrap_or("");
            let secs = a["secs"].as_u64().unwrap_or(120);
            let cfg = crate::config::Config::load()?;
            let owner = cfg.owner_uid.ok_or_else(|| anyhow::anyhow!("chưa ghép chủ"))?;
            let (thread, g) = match crate::daemon::reply_group(to) {
                Some(gid) => (gid, true),
                None => (owner, false),
            };
            if secs == 0 {
                crate::typing::stop(&thread, g);
                return Ok("đã tắt \"đang soạn tin\"\n".into());
            }
            crate::typing::start(&thread, g, secs);
            s.send_typing(&thread, g).await?;
            Ok(format!("đang hiện \"đang soạn tin\" {secs} giây trong {} (tự tắt khi em gửi trả lời)\n", if g { "group" } else { "chat riêng với anh" }))
        }
        "me" => {
            // ho so nick bot (chi xem): ten, ngay sinh, gioi tinh, co phai business khong
            let m = s.me().await?;
            Ok(format!(
                "tên hiển thị: {}\ntên Zalo: {}\nngày sinh: {} (dob={})\ngiới tính: {}\nbusiness: {}\n",
                st(&m, "displayName"), st(&m, "zaloName"), st(&m, "sdob"), st(&m, "dob"), st(&m, "gender"),
                m.get("bizPkg").map(|b| b.to_string().chars().take(200).collect::<String>()).unwrap_or_else(|| "không".into())
            ))
        }
        "set-name" => {
            // doi ten hien thi Zalo cua nick bot. arg: {"name": "...", "because": "<id tin anh>"}
            let a: Value = serde_json::from_str(arg)?;
            let name = a["name"].as_str().unwrap_or("").trim().to_string();
            let because = a["because"].as_str().unwrap_or("");
            if name.is_empty() || name.chars().count() > 50 {
                bail!("tên trống hoặc quá dài");
            }
            if !crate::daemon::valid_owner_order(because) {
                bail!("không có lệnh hợp lệ của anh (because={because})");
            }
            let old = st(&s.me().await?, "displayName");
            s.set_display_name(&name).await?;
            let now = st(&s.me().await?, "displayName");
            paths::log_line("security.log", &format!("Đổi tên Zalo nick bot: \"{old}\" -> \"{name}\" (Zalo giờ ghi \"{now}\") (lệnh anh: {because})"));
            Ok(format!("đã đổi tên: \"{old}\" -> \"{now}\"\n"))
        }
        "leave-group" => {
            // roi 1 group (T125). arg: {"group": "<id|ten>", "because": "<id tin anh>"}; chi lenh hop le cua anh
            let a: Value = serde_json::from_str(arg)?;
            let which = a["group"].as_str().unwrap_or("").trim().to_string();
            let because = a["because"].as_str().unwrap_or("");
            if which.is_empty() {
                bail!("thiếu --group");
            }
            if !crate::daemon::valid_owner_order(because) {
                bail!("không có lệnh hợp lệ của anh (because={because})");
            }
            let ids = s.all_group_ids().await?;
            let named = s.group_names(&ids).await?;
            let hit: Vec<&(String, String)> = if ids.contains(&which) {
                named.iter().filter(|g| g.0 == which).collect()
            } else {
                named.iter().filter(|g| norm(&g.1) == norm(&which)).collect()
            };
            let (gid, gname) = match hit.as_slice() {
                [one] => (one.0.clone(), one.1.clone()),
                [] if ids.contains(&which) => (which.clone(), "(không tên)".to_string()),
                [] => bail!("nick bot không ở group nào tên/ID \"{which}\""),
                many => bail!("có {} group trùng tên \"{which}\", dùng ID: {}", many.len(), many.iter().map(|g| g.0.as_str()).collect::<Vec<_>>().join(", ")),
            };
            s.leave_group(&gid).await?;
            paths::log_line("security.log", &format!("Nick bot RỜI group \"{gname}\" ({gid}) (lệnh anh: {because})"));
            Ok(format!("đã rời group \"{gname}\" ({gid})\n"))
        }
        "members" => {
            // arg = id group -> JSON [[uid, ten hien thi, ten Zalo], ...]
            let m = s.group_members(arg.trim()).await?;
            Ok(serde_json::to_string(&m)?)
        }
        "reminders" | "reminder-rm" => {
            let owner = crate::config::Config::load()?.owner_uid.ok_or_else(|| anyhow::anyhow!("chưa ghép chủ"))?;
            if op == "reminders" {
                let l = s.list_reminders(&owner).await?;
                let mut out = String::new();
                for r in &l {
                    let id = r.get("id").or(r.get("reminderId")).map(|v| match v { Value::String(x) => x.clone(), o => o.to_string() }).unwrap_or_default();
                    let title = r.pointer("/params/title").and_then(|v| v.as_str()).unwrap_or("");
                    let t = r.get("startTime").and_then(|v| v.as_i64()).and_then(chrono::DateTime::from_timestamp_millis).map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string()).unwrap_or_default();
                    let rep = r.get("repeat").and_then(|v| v.as_i64()).unwrap_or(0);
                    out.push_str(&format!("{id}\t{t}\tlặp={rep}\t{title}\n"));
                }
                if l.is_empty() {
                    out.push_str("(không có nhắc hẹn nào)\n");
                }
                return Ok(out);
            }
            let mut out = String::new();
            for id in arg.split(',').map(str::trim).filter(|x| !x.is_empty()) {
                match s.remove_reminder(&owner, id).await {
                    Ok(()) => {
                        crate::paths::log_line("security.log", &format!("Đã xoá Nhắc hẹn Zalo {id}"));
                        out.push_str(&format!("✓ xoá {id}\n"));
                    }
                    Err(e) => out.push_str(&format!("✗ {id}: {e}\n")),
                }
            }
            Ok(out)
        }
        "history" => {
            // xin Zalo gui lai them tin rieng cu (de tim ma tin can thu hoi). arg: lastId hoac trong
            let id = if arg.is_empty() { None } else { Some(arg) };
            if !crate::zalo::listener::request_old(id) {
                bail!("websocket chưa sẵn sàng");
            }
            let before = crate::unsend::load_ledger().len();
            tokio::time::sleep(Duration::from_secs(4)).await;
            Ok(format!("đã xin lịch sử (lastId={arg}); số tin bot ghi được: {before} -> {}\n", crate::unsend::load_ledger().len()))
        }
        "unsend" => {
            // thu hoi tin bot da gui ANH (chat 1-1) hoac tra loi anh trong group. arg: ten cac file outbox\sent, cach nhau dau cach
            let cfg = crate::config::Config::load()?;
            let owner = cfg.owner_uid.ok_or_else(|| anyhow::anyhow!("chưa ghép chủ"))?;
            let ledger = crate::unsend::load_ledger();
            let mut claimed = std::collections::HashSet::new();
            let mut o = String::new();
            let (mut ok, mut bad) = (0, 0);
            // theo thu tu thoi gian (ten file = gio tao): file trung ten gui nhieu lan duoc ghep dung tin
            let because = arg.split_whitespace().find_map(|t| t.strip_prefix("because=")).unwrap_or("").to_string();
            let mut names: Vec<&str> = arg.split_whitespace().filter(|t| !t.starts_with("because=")).collect();
            names.sort_by_key(|n| crate::unsend::base_name(n));
            for name in names {
                let b = crate::unsend::base_name(name);
                // tin gui nguoi khac / group (send-to): chi thu hoi khi co lenh hop le cua anh
                if crate::unsend::is_send_to(name) && !crate::daemon::valid_owner_order(&because) {
                    bad += 1;
                    o.push_str(&format!("✗ {b}: tin này gửi cho người khác / group — cần --because <id tin lệnh của anh>\n"));
                    continue;
                }
                let res = crate::unsend::target(name, &owner).and_then(|(th, g)| crate::unsend::resolve(name, &th, g, &ledger, &mut claimed).map(|v| (th, g, v)));
                match res {
                    Err(e) => {
                        bad += 1;
                        o.push_str(&format!("✗ {b}: {e:#}\n"));
                    }
                    Ok((thread, is_group, msgs)) => {
                        let mut errs = vec![];
                        let noi = if is_group { format!("trong group {thread}") } else if thread.is_empty() || thread != owner { "gửi người khác".to_string() } else { "gửi anh".to_string() };
                        let thread = if thread.is_empty() { msgs.first().map(|x| x.to.clone()).unwrap_or_default() } else { thread };
                        for x in &msgs {
                            match s.undo(&thread, is_group, &x.msg_id, &x.cli_msg_id).await {
                                Ok(()) => paths::log_line("security.log", &format!("Đã thu hồi tin bot {noi}: msgId {} ({}) của {b}{}", x.msg_id, x.msg_type, if because.is_empty() { String::new() } else { format!(" (lệnh anh: {because})") })),
                                Err(e) => errs.push(format!("{} lỗi: {e:#}", x.msg_id)),
                            }
                            tokio::time::sleep(Duration::from_millis(400)).await;
                        }
                        if errs.is_empty() {
                            ok += 1;
                            o.push_str(&format!("✓ {b}: đã thu hồi {} tin\n", msgs.len()));
                        } else {
                            bad += 1;
                            o.push_str(&format!("✗ {b}: {}\n", errs.join("; ")));
                        }
                    }
                }
            }
            Ok(format!("{o}Xong: {ok} file thu hồi được, {bad} file chưa.\n"))
        }
        "voice-upload" => {
            // chi tai file am thanh len cuoc tro chuyen voi anh, KHONG gui tin (anh khong nhan duoc gi)
            let cfg = crate::config::Config::load()?;
            let owner = cfg.owner_uid.ok_or_else(|| anyhow::anyhow!("chưa ghép chủ"))?;
            let url = s.voice_upload_only(&owner, std::path::Path::new(arg)).await?;
            Ok(format!("tải lên được, Zalo trả link: {url}\n"))
        }
        "v2t" => {
            // link tin thoai -> chu (thu tinh nang chuyen thoai cua Zalo)
            let (t, more) = s.voice_to_text(arg).await?;
            Ok(format!("{t}{}\n", if more { " …(bị cắt bớt)" } else { "" }))
        }
        "contacts" => {
            let mut f = s.friends().await?;
            f.sort_by_key(|a| norm(&a.1));
            let q = norm(arg);
            let f: Vec<_> = f.into_iter().filter(|x| q.is_empty() || norm(&x.1).contains(&q) || norm(&x.2).contains(&q)).collect();
            let mut o = format!("Danh bạ nick bot: {} người{}\n", f.len(), if q.is_empty() { String::new() } else { format!(" (lọc \"{arg}\")") });
            for (i, (uid, name, zname)) in f.iter().enumerate() {
                let z = if !zname.is_empty() && zname != name { format!(" (tên Zalo: {zname})") } else { String::new() };
                o.push_str(&format!("{}. {name}{z} — uid {uid}\n", i + 1));
            }
            Ok(o)
        }
        "groups" => {
            let ids = s.all_group_ids().await?;
            let mut g = s.groups_detail(&ids).await?;
            g.sort_by_key(|a| norm(&a.1));
            let cfg = crate::config::Config::load().unwrap_or_default();
            let mut o = format!("Nick bot đang ở {} group (✓ = bot được đọc để tóm tắt)\n", g.len());
            for (i, (id, name, n)) in g.iter().enumerate() {
                o.push_str(&format!("{}. {name} — {n} thành viên — id {id}{}\n", i + 1, if cfg.group_allowed(id).is_some() { " ✓" } else { "" }));
            }
            Ok(o)
        }
        "user" => {
            if arg.is_empty() {
                bail!("cần uid hoặc tên");
            }
            let uid = if arg.chars().all(|c| c.is_ascii_digit()) {
                arg.to_string()
            } else {
                let q = norm(arg);
                let m: Vec<_> = s.friends().await?.into_iter().filter(|x| norm(&x.1).contains(&q) || norm(&x.2).contains(&q)).collect();
                match m.len() {
                    0 => bail!("không thấy ai tên \"{arg}\" trong danh bạ"),
                    1 => m[0].0.clone(),
                    _ => return Ok(format!("Có {} người khớp \"{arg}\", chọn uid:\n{}", m.len(), m.iter().map(|x| format!("- {} — uid {}", x.1, x.0)).collect::<Vec<_>>().join("\n"))),
                }
            };
            let v = s.user_info(&uid).await?;
            if v.is_null() {
                bail!("Zalo không trả thông tin cho uid {uid}");
            }
            let gender = match st(&v, "gender").as_str() {
                "0" => "nam",
                "1" => "nữ",
                _ => "không rõ",
            };
            let fr = if st(&v, "isFr") == "1" { "có" } else { "không" };
            Ok(format!(
                "Tên: {}\nTên Zalo: {}\nuid: {uid}\nGiới tính: {gender}\nNgày sinh: {}\nTrạng thái: {}\nLà bạn của nick bot: {fr}",
                st(&v, "displayName"),
                st(&v, "zaloName"),
                { let d = st(&v, "sdob"); if d.is_empty() { "(ẩn)".into() } else { d } },
                { let d = st(&v, "status"); if d.is_empty() { "(trống)".into() } else { d } },
            ))
        }
        "group" => {
            if arg.is_empty() {
                bail!("cần id hoặc tên group");
            }
            let gid = if arg.chars().all(|c| c.is_ascii_digit()) {
                arg.to_string()
            } else {
                let ids = s.all_group_ids().await?;
                let q = norm(arg);
                let m: Vec<_> = s.groups_detail(&ids).await?.into_iter().filter(|x| norm(&x.1).contains(&q)).collect();
                match m.len() {
                    0 => bail!("nick bot không ở group nào tên \"{arg}\""),
                    1 => m[0].0.clone(),
                    _ => return Ok(format!("Có {} group khớp \"{arg}\":\n{}", m.len(), m.iter().map(|x| format!("- {} — id {}", x.1, x.0)).collect::<Vec<_>>().join("\n"))),
                }
            };
            let v = s.group_info(&gid).await?;
            if v.is_null() {
                bail!("Zalo không trả thông tin group {gid}");
            }
            let members = match s.group_members(&gid).await {
                Ok(m) => m.iter().map(|(u, d, z)| format!("- {}{} — uid {u}", if d.is_empty() { z } else { d }, if !z.is_empty() && z != d { format!(" (tên Zalo: {z})") } else { String::new() })).collect::<Vec<_>>().join("\n"),
                Err(e) => format!("(không lấy được danh sách: {e})"),
            };
            let admins = v.get("adminIds").and_then(Value::as_array).map(|a| a.len()).unwrap_or(0);
            let created = v.get("createdTime").and_then(Value::as_i64).and_then(chrono::DateTime::from_timestamp_millis).map(|d| d.with_timezone(&chrono::Local).format("%d/%m/%Y").to_string()).unwrap_or_default();
            Ok(format!(
                "Group: {}\nid: {gid}\nThành viên: {}\nTrưởng nhóm (uid): {}\nSố phó nhóm: {admins}\nNgày tạo: {created}\nMô tả: {}\nDanh sách thành viên:\n{members}",
                st(&v, "name"),
                st(&v, "totalMember"),
                st(&v, "creatorId"),
                { let d = st(&v, "desc"); if d.is_empty() { "(trống)".into() } else { d } },
            ))
        }
        o => bail!("lệnh không hỗ trợ: {o}"),
    }
}
