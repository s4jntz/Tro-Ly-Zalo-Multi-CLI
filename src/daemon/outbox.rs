//! Tách từ daemon.rs (t113 P4: chia file lớn, không đổi hành vi).
#![allow(unused_imports)]
use super::*;

pub(super) async fn process_outbox(sh: &Arc<Shared>, sent_chunks: &mut HashMap<PathBuf, usize>) {
    let Ok(cfg) = Config::load() else { return };
    let Some(owner) = cfg.owner_uid.clone() else { return };
    let sess = sh.session.read().await.clone();
    let tg_tok = if cfg.telegram_owner_id.is_some() { telegram::token() } else { None };
    for p in inbox::outbox_pending() {
        let Ok(b) = std::fs::read(&p) else { continue };
        let Ok(mut m) = serde_json::from_slice::<inbox::OutMsg>(&b) else {
            let _ = std::fs::rename(&p, paths::outbox_sent().join(format!("BAD-{}", p.file_name().unwrap().to_string_lossy())));
            continue;
        };
        // tra loi lenh tren HUD (gui nguoi khac van qua Zalo ben duoi):
        // - lenh GO tay: chi hien tren HUD (thong bao noi + am bao)
        // - lenh NOI (phien giong, anh yeu cau 17/12/2026): hien HUD + doc len neu phien giong con mo
        //   + LUON gui 1 ban qua Zalo (phien giong co the da dong khi ket qua ve)
        if m.to_contact.is_empty() && inbox::channel_of(&m.reply_to).as_deref() == Some("hud") {
            let fname = p.file_name().unwrap().to_string_lossy().to_string();
            let shown = !matches!(m.kind.as_str(), "react" | "typing" | "react_other");
            let voice = if shown { inbox::voice_cmd(&m.reply_to) } else { None };
            let Some(task) = voice else {
                let _ = std::fs::rename(&p, paths::outbox_sent().join(format!("HUD-{fname}")));
                if shown {
                    inbox::note_hud_reply(&m.render(), false);
                }
                continue;
            };
            let hud_copy = paths::outbox_sent().join(format!("HUD-{fname}"));
            if !hud_copy.exists() {
                // lan dau thay tin nay: ban HUD + doc len, roi doi ban Zalo (khong trich dan: tin goc khong nam tren Zalo)
                let _ = std::fs::write(&hud_copy, &b);
                inbox::note_hud_reply(&m.render(), true);
                let said = crate::voice::say_result(&task, &m.render());
                log(&format!("trả lời lệnh giọng {}: hiện HUD{} + gửi Zalo", m.reply_to, if said { " + đọc trong phiên giọng" } else { " (phiên giọng đã đóng)" }));
                m.quote = false;
                if matches!(m.kind.as_str(), "text" | "ask") {
                    m.text = format!("(Trả lời lệnh anh nói trên máy)\n{}", m.text);
                }
                if let Ok(nb) = serde_json::to_vec(&m) {
                    let _ = std::fs::write(&p, nb);
                }
            }
        }
        // Telegram: tra loi tin anh nhan qua Telegram; hoac Zalo mat ket noi > 1 phut thi tin cho anh di qua Telegram
        if let Some(tok) = &tg_tok {
            let chat = telegram::chat_for(&m.reply_to).or_else(|| {
                (m.to_contact.is_empty() && reply_group(&m.reply_to).is_none() && family_dm(&cfg, &m.reply_to).is_none() && (sess.is_none() || sh.dry_run) && zalo_down_long())
                    .then_some(cfg.telegram_owner_id)
                    .flatten()
            });
            if let Some(chat) = chat {
                if !m.to_contact.is_empty() {
                    // gui nguoi khac van chi qua Zalo
                } else {
                    let res = if sh.dry_run {
                        paths::log_line("dryrun-sent.log", &format!("→ telegram {chat} [{}] {}", m.kind, m.render().replace('\n', " ⏎ ")));
                        Ok(())
                    } else {
                        send_tg(tok, chat, &m).await
                    };
                    match res {
                        Ok(()) => {
                            tg_fail(&p, true);
                            if m.kind != "react" {
                                crate::typing::stop(&telegram::typing_key(chat), false);
                            }
                            let _ = std::fs::rename(&p, paths::outbox_sent().join(format!("TG-{}", p.file_name().unwrap().to_string_lossy())));
                        }
                        Err(e) => {
                            let n = tg_fail(&p, false);
                            log(&format!("gửi Telegram lỗi (lần {n}): {e}"));
                            if n >= 30 {
                                tg_fail(&p, true);
                                let _ = std::fs::rename(&p, paths::outbox_sent().join(format!("FAILED-TG-{}", p.file_name().unwrap().to_string_lossy())));
                            }
                        }
                    }
                    continue;
                }
            }
        }
        // Zalo chua ket noi: giu tin lai (khong chan tin Telegram phia sau)
        if sess.is_none() && !sh.dry_run {
            continue;
        }
        if !m.to_contact.is_empty() && m.kind == "react_other" {
            let zid = m.options.first().cloned().unwrap_or_default();
            if sh.dry_run {
                paths::log_line("dryrun-sent.log", &format!("→ reaction {} vào tin {zid} của {}", m.text, m.to_contact));
                let _ = std::fs::rename(&p, paths::outbox_sent().join(p.file_name().unwrap()));
                continue;
            }
            let Some(s) = &sess else { return };
            let res: anyhow::Result<()> = async {
                if !valid_owner_order(&m.because) {
                    anyhow::bail!("không có lệnh hợp lệ của anh cho lần này");
                }
                let meta = msg_meta(&format!("z{zid}")).ok_or_else(|| anyhow::anyhow!("không còn thông tin tin gốc {zid}"))?;
                let from = match &meta["raw"]["uidFrom"] { serde_json::Value::String(x) => x.clone(), v => v.to_string() };
                if from != m.to_contact {
                    anyhow::bail!("tin {zid} không phải của người này");
                }
                s.add_reaction(&m.to_contact, false, &meta["raw"], &m.text).await
            }
            .await;
            let tag = if res.is_ok() { "" } else { "FAILED-" };
            let _ = std::fs::rename(&p, paths::outbox_sent().join(format!("{tag}{}", p.file_name().unwrap().to_string_lossy())));
            match res {
                Ok(()) => {
                    security(&format!("Đã thả reaction {} vào tin {zid} của UID {} (lệnh anh: {})", m.text, m.to_contact, m.because));
                    notify_owner(&format!("Đã thả reaction \"{}\" vào tin của {}.", m.text, if m.reply_to.is_empty() { m.to_contact.as_str() } else { m.reply_to.as_str() }));
                }
                Err(e) => notify_owner(&format!("Chưa thả được reaction: {e}")),
            }
            continue;
        }
        if !m.to_contact.is_empty() {
            if sh.dry_run {
                paths::log_line("dryrun-sent.log", &format!("→ danh bạ \"{}\" {}", m.to_contact, m.render().replace('\n', " ⏎ ")));
                let _ = std::fs::rename(&p, paths::outbox_sent().join(p.file_name().unwrap()));
                continue;
            }
            let Some(s) = &sess else { return };
            let _ = crate::zalo::api::take_client_ids(); // bo id cu
            let res = send_to_contact(s, &m).await;
            crate::unsend::record_sent_ids(&p.file_name().unwrap().to_string_lossy(), &crate::zalo::api::take_client_ids());
            let tag = if res.is_ok() { "" } else { "FAILED-" };
            let _ = std::fs::rename(&p, paths::outbox_sent().join(format!("{tag}{}", p.file_name().unwrap().to_string_lossy())));
            match res {
                Ok(name) => {
                    security(&format!("Đã gửi tin cho người khác: {name} (lệnh anh: {})", m.because));
                    notify_owner(&format!("Đã gửi cho {name}{}.", if m.kind == "voice" { String::new() } else { format!(" ({} ký tự)", m.render().chars().count()) }));
                }
                Err(e) => {
                    log(&format!("gửi cho \"{}\" lỗi: {e}", m.to_contact));
                    notify_owner(&format!("Chưa gửi được cho \"{}\": {e}", m.to_contact));
                }
            }
            continue;
        }
        let to_group = reply_group(&m.reply_to);
        // tra loi tin rieng cua nguoi nha (T128): vao chat rieng cua ho, khong vao chat cua anh
        let to_dm = if to_group.is_none() { family_dm(&cfg, &m.reply_to) } else { None };
        let dm = to_dm.clone().unwrap_or_else(|| owner.clone());
        let fname = p.file_name().unwrap().to_string_lossy().to_string();
        if !sent_chunks.contains_key(&p) {
            let _ = crate::zalo::api::take_client_ids(); // bo id cua tin khong thuoc file nay
        }
        // reaction / sticker / anh: gui 1 lan, loi thi bao anh (khong lap lai mai)
        if matches!(m.kind.as_str(), "react" | "sticker" | "image" | "file" | "voice") {
            let (thread, is_group) = match &to_group {
                Some(g) => (g.clone(), true),
                None => (dm.clone(), false),
            };
            let res: anyhow::Result<()> = if sh.dry_run {
                paths::log_line("dryrun-sent.log", &format!("→ {thread} [{}] {} {}", m.kind, m.text, m.options.join(" ")));
                Ok(())
            } else if let Some(s) = &sess {
                match m.kind.as_str() {
                    "react" => match msg_meta(&m.reply_to) {
                        Some(meta) => s.add_reaction(&thread, is_group, &meta["raw"], &m.text).await,
                        None => Err(anyhow::anyhow!("không còn thông tin tin gốc {}", m.reply_to)),
                    },
                    "sticker" => match parse_sticker_id(&m.text) {
                        Some((id, cate, ty)) => s.send_sticker_id(&thread, is_group, id, cate, ty).await,
                        None => s.send_sticker(&thread, is_group, &m.text).await,
                    },
                    "voice" => {
                        // doc thanh giong roi gui tin thoai; loi thi gui chu de anh khong mat tin
                        let cfg2 = Config::load().unwrap_or_default();
                        let text = m.text.clone();
                        // "voice=Ten": giong rieng cho tin nay (nghe thu)
                        let vo = m.options.iter().find_map(|o| o.strip_prefix("voice=")).map(str::to_string);
                        // "style=...": phong cach / toc do rieng cho tin nay (nghe thu)
                        let so = m.options.iter().find_map(|o| o.strip_prefix("style=")).map(str::to_string);
                        // "wav=<file>": giong doc san (nhac dai) -> gui ban sao, giu file goc
                        let pre = m.options.iter().find_map(|o| o.strip_prefix("wav=")).map(std::path::PathBuf::from).filter(|p| p.is_file());
                        let voice = match tokio::task::spawn_blocking(move || match pre {
                            Some(p) => {
                                let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("wav").to_string();
                                let tmp = paths::state().join("voice").join(format!("nag{}.{ext}", chrono::Local::now().format("%H%M%S%3f")));
                                let _ = std::fs::create_dir_all(tmp.parent().unwrap());
                                std::fs::copy(&p, &tmp).map(|_| tmp).map_err(anyhow::Error::from)
                            }
                            None => crate::tts::synth_full(&cfg2, &text, vo.as_deref(), so.as_deref()),
                        })
                        .await
                        {
                            Ok(Ok(f)) => {
                                let r = s.send_voice(&thread, is_group, &f).await;
                                let _ = std::fs::remove_file(&f);
                                r
                            }
                            Ok(Err(e)) => Err(e),
                            Err(e) => Err(anyhow::anyhow!("{e}")),
                        };
                        match voice {
                            Ok(()) => Ok(()),
                            Err(e) => {
                                log(&format!("gửi tin thoại lỗi, gửi chữ thay: {e}"));
                                let body = format!("{}\n(em chưa nói được: {e})", m.text);
                                if is_group { s.send_group(&thread, &body, None).await.map(|_| ()) } else { s.send_text(&thread, &body).await.map(|_| ()) }
                            }
                        }
                    }
                    "file" => {
                        let r = s.send_file(&thread, is_group, std::path::Path::new(m.options.first().map(String::as_str).unwrap_or(""))).await;
                        if r.is_ok() && !m.text.trim().is_empty() {
                            let _ = if is_group { s.send_group(&thread, &m.text, None).await.map(|_| ()) } else { s.send_text(&thread, &m.text).await.map(|_| ()) };
                        }
                        r
                    }
                    _ => s.send_image(&thread, is_group, std::path::Path::new(m.options.first().map(String::as_str).unwrap_or("")), &m.text).await,
                }
            } else {
                return; // chua ket noi: giu lai, thu sau
            };
            let tag = if res.is_ok() { "" } else { "FAILED-" };
            crate::unsend::record_sent_ids(&fname, &crate::zalo::api::take_client_ids());
            if m.kind != "react" {
                crate::typing::stop(&thread, is_group);
            }
            let _ = std::fs::rename(&p, paths::outbox_sent().join(format!("{tag}{}", p.file_name().unwrap().to_string_lossy())));
            if let Err(e) = res {
                log(&format!("gửi {} lỗi: {e}", m.kind));
                notify_owner(&format!("Em chưa gửi được {} cho anh: {e}", match m.kind.as_str() { "react" => "reaction", "sticker" => "sticker", "file" => "file", "voice" => "tin thoại", _ => "ảnh" }));
            }
            continue;
        }
        let quote_raw = if m.quote { msg_meta(&m.reply_to).map(|v| v["raw"].clone()) } else { None };
        // tra loi tin cua bot khac (T125): mac dinh tag bot do, khong tag anh
        let peer_to = to_group.as_ref().and_then(|_| inbox::find_in(&m.reply_to)).filter(|o| o.peer_bot).map(|o| (o.from_uid, o.from_name));
        let parts = inbox::chunk(&m.render(), 1900);
        let start = *sent_chunks.get(&p).unwrap_or(&0);
        let mut done = start;
        let mut last_err = String::new();
        for (i, part) in parts.iter().enumerate().skip(start) {
            // vao group: phan dau tag anh (hoac nhung nguoi anh bao tag: m.mentions; tin bot khac: tag bot do)
            let (body, tags): (String, Vec<(String, usize, usize)>) = match &to_group {
                Some(_) if i == 0 => {
                    let who: Vec<(String, String)> = if !m.mentions.is_empty() {
                        m.mentions.clone()
                    } else if let Some(pb) = &peer_to {
                        vec![pb.clone()]
                    } else {
                        vec![(owner.clone(), cfg.owner_name.clone().unwrap_or_else(|| "anh".into()))]
                    };
                    build_tags(&who, part)
                }
                _ => (part.clone(), vec![]),
            };
            let ok = if sh.dry_run {
                let dest = to_group.as_ref().map(|g| format!("group {g}")).unwrap_or_else(|| if to_dm.is_some() { format!("người nhà {dm}") } else { owner.clone() });
                paths::log_line("dryrun-sent.log", &format!("→ {dest} [{}/{}] {}", i + 1, parts.len(), body.replace('\n', " ⏎ ")));
                true
            } else if let Some(s) = &sess {
                let quoted = match (&quote_raw, i) {
                    (Some(raw), 0) => {
                        let (t, g) = match &to_group { Some(g) => (g.as_str(), true), None => (dm.as_str(), false) };
                        match s.send_quote_tags(t, g, if g { &body } else { part }, raw, if g { &tags } else { &[] }).await {
                            Ok(id) => Some(Ok(id)),
                            Err(e) => {
                                log(&format!("trích dẫn lỗi, gửi thường: {e}"));
                                None
                            }
                        }
                    }
                    _ => None,
                };
                let r = match quoted {
                    Some(r) => r,
                    None => match &to_group {
                        Some(g) => s.send_group_tags(g, &body, &tags).await,
                        None => s.send_text(&dm, part).await,
                    },
                };
                match r {
                    Ok(_) => true,
                    Err(e) => {
                        log(&format!("gửi Zalo lỗi: {e}"));
                        last_err = format!("{e}");
                        false
                    }
                }
            } else {
                false
            };
            if !ok {
                break;
            }
            done = i + 1;
            if parts.len() > 1 {
                tokio::time::sleep(Duration::from_millis(700)).await;
            }
        }
        crate::unsend::record_sent_ids(&fname, &crate::zalo::api::take_client_ids());
        if done > start {
            match &to_group { Some(g) => crate::typing::stop(g, true), None => crate::typing::stop(&dm, false) }
        }
        if done >= parts.len() {
            if let Some(u) = &to_dm {
                security(&format!("Primary trả lời người nhà UID {u} (tin {}): {}", m.reply_to, m.render().chars().take(60).collect::<String>().replace('\n', " ")));
            }
            sent_chunks.remove(&p);
            stuck_clear(&p);
            let _ = std::fs::rename(&p, paths::outbox_sent().join(p.file_name().unwrap()));
        } else {
            sent_chunks.insert(p.clone(), done);
            // Zalo dang noi ma van gui loi mai (vd bot bi moi ra khoi group): qua nguong thi cat tin ra, hang tin khac chay tiep
            if sess.is_some() && !sh.dry_run && stuck(&p, done > start) {
                sent_chunks.remove(&p);
                set_aside(&cfg, &p, &fname, to_group.as_deref(), &last_err);
                continue;
            }
            return; // giu thu tu: tin sau cho tin truoc
        }
    }
}

/// Gui cho 1 nguoi trong danh ba nick bot. Kiem lai: co lenh cua anh (tin da ky), nguoi nhan nam trong danh ba,
/// khong qua 30 tin / gio cho nguoi khac. Tra ve ten nguoi nhan.
/// Tin `because` phai la tin da ky cua anh
/// Tin chu gui loi lien tuc: so lan loi + luc loi dau (theo file outbox)
static STUCK: std::sync::Mutex<Option<HashMap<PathBuf, (u32, Instant)>>> = std::sync::Mutex::new(None);
/// Nguong cat 1 tin ra khoi hang: it nhat chung nay lan loi VA chung nay phut tu lan loi dau
const STUCK_TRIES: u32 = 10;
const STUCK_MINUTES: u64 = 10;

/// Ghi 1 lan gui loi; true = da qua nguong (dang gui duoc 1 phan thi tinh lai tu dau)
fn stuck(p: &std::path::Path, progressed: bool) -> bool {
    let mut g = STUCK.lock().unwrap_or_else(|e| e.into_inner());
    let m = g.get_or_insert_with(HashMap::new);
    let e = m.entry(p.to_path_buf()).or_insert((0, Instant::now()));
    if progressed {
        *e = (0, Instant::now());
    }
    e.0 += 1;
    let over = e.0 >= STUCK_TRIES && e.1.elapsed() >= Duration::from_secs(STUCK_MINUTES * 60);
    if over {
        m.remove(p);
    }
    over
}

fn stuck_clear(p: &std::path::Path) {
    if let Some(m) = STUCK.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        m.remove(p);
    }
}

/// Chuyen tin gui mai khong duoc sang outbox\ket (khong xoa) + bao anh 1 lan
fn set_aside(cfg: &Config, p: &std::path::Path, fname: &str, group: Option<&str>, err: &str) {
    let dir = paths::outbox().join("ket");
    let _ = std::fs::create_dir_all(&dir);
    let dst = dir.join(fname);
    if let Err(e) = std::fs::rename(p, &dst) {
        log(&format!("không chuyển được tin kẹt {fname} sang outbox\\ket: {e}"));
        return;
    }
    let to = match group {
        Some(g) => format!("group {}", cfg.groups_allowed.iter().find(|x| x.id == g).map(|x| x.name.clone()).unwrap_or_else(|| g.to_string())),
        None => "anh".into(),
    };
    log(&format!("tin {fname} gửi {to} lỗi quá {STUCK_TRIES} lần / {STUCK_MINUTES} phút ({err}) → chuyển sang {}, các tin khác gửi tiếp", dst.display()));
    // tin gui anh hong thi bao anh qua chinh kenh do cung hong (lap vo tan): chi ghi nhat ky
    if group.is_some() {
        notify_owner(&format!(
            "Em gửi 1 tin vào {to} không được, đã thử lại {STUCK_MINUTES} phút (lỗi: {err}). Có thể bot đã bị mời ra khỏi group. Em đã cất tin đó vào {} (không xoá), các tin khác vẫn gửi bình thường.",
            dst.display()
        ));
    }
}

/// `because` la id 1 tin (da ky) cua anh trong inbox -> lenh hop le
pub(crate) fn valid_owner_order(because: &str) -> bool {
    if because.trim().is_empty() || because.contains(['/', '\\', '.']) {
        return false;
    }
    let Ok(cfg) = Config::load() else { return false };
    [paths::inbox_processed(), paths::inbox_fallback()]
        .iter()
        .map(|d| d.join(format!("{}.json", because.trim())))
        .find(|p| p.exists())
        .and_then(|p| inbox::read_in(&p).ok())
        .map(|o| inbox::hmac_key().map(|k| o.sig_ok(&k)).unwrap_or(false) && cfg.is_owner(&o.from_uid))
        .unwrap_or(false)
}

pub(super) async fn send_to_contact(s: &crate::zalo::session::Session, m: &inbox::OutMsg) -> anyhow::Result<String> {
    use std::sync::{Mutex, OnceLock};
    static SENT: OnceLock<Mutex<Vec<std::time::Instant>>> = OnceLock::new();
    let cfg = Config::load()?;
    if !valid_owner_order(&m.because) {
        anyhow::bail!("không có lệnh hợp lệ của anh cho lần gửi này");
    }
    {
        let mut v = SENT.get_or_init(|| Mutex::new(vec![])).lock().unwrap_or_else(|e| e.into_inner());
        v.retain(|t| t.elapsed() < Duration::from_secs(3600));
        if v.len() >= 30 {
            anyhow::bail!("đã gửi 30 tin cho người khác trong 1 giờ qua, tạm dừng để tránh Zalo khoá nick");
        }
        v.push(std::time::Instant::now());
    }
    // gui vao group: chi cac group anh da cho bot doc
    if let Some(gq) = m.to_contact.trim().strip_prefix("group:") {
        let gq = gq.trim();
        let ql = gq.to_lowercase();
        let all = &cfg.groups_allowed;
        let hits: Vec<_> = all.iter().filter(|g| g.id == gq).collect();
        let hits: Vec<_> = if hits.is_empty() { all.iter().filter(|g| g.name.to_lowercase() == ql).collect() } else { hits };
        let hits: Vec<_> = if hits.is_empty() { all.iter().filter(|g| g.name.to_lowercase().contains(&ql)).collect() } else { hits };
        let g = match hits.len() {
            0 => anyhow::bail!("không có group này trong các group anh cho bot đọc"),
            1 => hits[0].clone(),
            n => anyhow::bail!("có {n} group khớp ({}), cần ghi rõ hơn hoặc dùng id", hits.iter().map(|g| g.name.as_str()).collect::<Vec<_>>().join(", ")),
        };
        send_body(s, &cfg, &g.id, true, false, m).await?;
        return Ok(format!("group {}{}", g.name, if m.kind == "voice" { " (tin thoại)" } else { "" }));
    }
    let friends = s.friends().await?;
    let q = m.to_contact.trim().to_lowercase();
    let hits: Vec<_> = friends.iter().filter(|f| f.0 == m.to_contact.trim()).collect();
    let hits: Vec<_> = if hits.is_empty() { friends.iter().filter(|f| f.1.to_lowercase() == q || f.2.to_lowercase() == q).collect() } else { hits };
    let hits: Vec<_> = if hits.is_empty() { friends.iter().filter(|f| f.1.to_lowercase().contains(&q) || f.2.to_lowercase().contains(&q)).collect() } else { hits };
    let (uid, name) = match hits.len() {
        0 => anyhow::bail!("không có ai tên/uid này trong danh bạ nick bot"),
        1 => (hits[0].0.clone(), hits[0].1.clone()),
        n => anyhow::bail!("có {n} người khớp ({}), cần ghi rõ hơn hoặc dùng uid", hits.iter().map(|f| f.1.as_str()).collect::<Vec<_>>().join(", ")),
    };
    if cfg.is_owner(&uid) {
        anyhow::bail!("đây là nick của anh, dùng reply thay vì send-to");
    }
    // nguoi nhan luon la ban be trong danh ba nick bot (chi tim trong danh ba) -> khong chen cau gioi thieu
    send_body(s, &cfg, &uid, false, false, m).await?;
    Ok(if m.kind == "voice" { format!("{name} (tin thoại)") } else { name })
}

/// Gui noi dung lenh send-to toi 1 nguoi / 1 group: chu, hoac tin thoai (loi thi gui chu thay)
/// Gui nguyen van loi anh (anh 14/12): cau gioi thieu CHI cho nguoi la (`stranger`);
/// group va nguoi quen (ban be cua nick bot) thi khong chen.
pub(super) async fn send_body(s: &crate::zalo::session::Session, cfg: &Config, thread: &str, is_group: bool, stranger: bool, m: &inbox::OutMsg) -> anyhow::Result<()> {
    let bot = crate::persona::load(cfg).name;
    let owner = cfg.owner_name.clone().unwrap_or_else(|| "chủ của em".into());
    let body = m.render();
    let low = body.to_lowercase();
    let has_intro = !stranger || is_group || low.contains("trợ lý") || low.contains("tro ly");
    let text_body = if has_intro { body.clone() } else { format!("[{bot} — trợ lý của {owner}]\n{body}") };
    if m.kind == "voice" {
        let spoken = if has_intro { body.clone() } else { format!("Em là {bot}, trợ lý của {owner}. {body}") };
        let cfg2 = cfg.clone();
        let r = match tokio::task::spawn_blocking(move || crate::tts::synth_full(&cfg2, &spoken, None, None)).await {
            Ok(Ok(f)) => {
                let r = s.send_voice(thread, is_group, &f).await;
                let _ = std::fs::remove_file(&f);
                r
            }
            Ok(Err(e)) => Err(e),
            Err(e) => Err(anyhow::anyhow!("{e}")),
        };
        match r {
            Ok(()) => return Ok(()),
            Err(e) => {
                log(&format!("send-to tin thoại lỗi, gửi chữ thay: {e}"));
                notify_owner(&format!("Tin thoại chưa đọc được ({e}) — em gửi bằng chữ."));
            }
        }
    }
    for (i, part) in inbox::chunk(&text_body, 1900).into_iter().enumerate() {
        if is_group && i == 0 && !m.mentions.is_empty() {
            // tag that nhung nguoi anh bao tag (send-to --group --mention)
            let (b, tags) = build_tags(&m.mentions, &part);
            s.send_group_tags(thread, &b, &tags).await?;
        } else if is_group {
            s.send_group(thread, &part, None).await?;
        } else {
            s.send_text(thread, &part).await?;
        }
        tokio::time::sleep(Duration::from_millis(700)).await;
    }
    Ok(())
}

#[cfg(test)]
mod stuck_tests {
    use super::*;
    #[test]
    fn stuck_needs_both_tries_and_minutes() {
        let p = PathBuf::from("khong-co-that.json");
        // 20 lan loi lien tuc nhung chua du 10 phut: chua cat
        for _ in 0..20 {
            assert!(!stuck(&p, false));
        }
        // gia lap loi dau tu 11 phut truoc: lan loi tiep theo qua nguong, cat 1 lan roi xoa dem
        STUCK.lock().unwrap_or_else(|e| e.into_inner()).as_mut().unwrap().insert(p.clone(), (20, Instant::now() - Duration::from_secs(11 * 60)));
        assert!(stuck(&p, false));
        assert!(!stuck(&p, false));
        // gui duoc 1 phan: dem lai tu dau
        STUCK.lock().unwrap_or_else(|e| e.into_inner()).as_mut().unwrap().insert(p.clone(), (20, Instant::now() - Duration::from_secs(11 * 60)));
        assert!(!stuck(&p, true));
        stuck_clear(&p);
    }
}
