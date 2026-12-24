//! Tách từ daemon.rs (t113 P4: chia file lớn, không đổi hành vi).
#![allow(unused_imports)]
use super::*;

/// Tra loi khach tra cuu: chi tim web (Gemini + Google Search), khong cong cu may. Moi lan ghi security.log + guest.log.
/// `group` = ten group khi khach TAG bot trong group (tra loi trong group, trich dan + tag nguoi hoi); None = tin rieng.
pub(super) async fn guest_msg(sh: &Arc<Shared>, cfg: Config, z: ZMsg, g: crate::config::Guest, q: String, group: Option<String>) {
    use crate::guest;
    let q = q.trim().to_string();
    let assist = !g.assist_group.is_empty();
    // nguoi quen (T131): khong bao gio ca khia / chui, ke ca khi ho nho
    let known = g.uid.starts_with("nq-");
    let who = if known { format!("Người quen {} ({})", g.name, g.uid.trim_start_matches("nq-")) } else if assist { format!("Thành viên {} ({}) [trợ lý group]", g.name, g.uid.trim_start_matches("ga-")) } else { format!("Khách {} ({})", g.name, g.uid) };
    let in_group = group.is_some();
    let thread = if in_group { z.thread_id.clone() } else { z.from_uid.clone() };
    let mut file: Option<PathBuf> = None;
    // sticker hop canh gui sau cau tra loi (toi da 1 sticker / luot, ke ca sticker cho)
    let mut after_sticker: Option<String> = None;
    let (reply, outcome) = if in_group && q.is_empty() && z.image_source().is_none() {
        (guest::GROUP_HELLO.to_string(), "tag trống (không trừ lượt)".to_string())
    } else if q.is_empty() || z.image_source().is_some() || z.sticker_ids().is_some() || q.starts_with("[gif]") {
        (guest::NON_TEXT.to_string(), "không phải chữ".to_string())
    } else if let Some(why) = guest::blocked(&cfg, &q) {
        (if assist && !known { guest::ASSIST_BLOCK.to_string() } else { guest::block_reply(&cfg) }, format!("chặn: {why}"))
    } else if let Err(e) = guest::model_gate(&g.uid) {
        // T142 A7: nhan don / het luot goi model / ca he thong qua tai -> khong goi model; chi bao 1 lan / gio
        match e {
            guest::GateErr::Cooldown(s) => (String::new(), format!("nhắn dồn, chờ {s}s (im lặng)")),
            guest::GateErr::Daily { notify } => (if notify { guest::GATE_DAILY.to_string() } else { String::new() }, format!("hết {} lượt gọi model hôm nay", guest::MODEL_TURNS_PER_DAY)),
            guest::GateErr::Global { notify } => (if notify { guest::GATE_GLOBAL.to_string() } else { String::new() }, format!("cả hệ thống quá {} lượt/giờ", guest::MODEL_TURNS_PER_HOUR_ALL)),
        }
    } else if !guest::begin(&g.uid) {
        (guest::BUSY.to_string(), "đang bận câu trước".to_string())
    } else {
        let r = match guest::take_quota(&g) {
            Err(n) => (guest::limit_reply(n), format!("hết lượt ({n} câu hôm nay)")),
            Ok(n) => 'turn: {
                if !sh.dry_run {
                    crate::typing::start(&thread, in_group, 60);
                    if let Some(s) = sh.session.read().await.clone() {
                        let t = thread.clone();
                        tokio::spawn(async move { let _ = s.send_typing(&t, in_group).await; });
                    }
                }
                // tro ly group (t108 19/12 21:00-21:09): phan loai cau truoc. Nho lam viec -> gia vo ban / ngai ngu (khong tru luot);
                // can tra web -> tha sticker "doi ti" + 1 cau cho ngay, roi moi tra; cau lung chung -> van lam nhung cau nhau.
                let plan = if assist && !known && !guest::is_banter(&q) {
                    let (c2, g2, q2) = (cfg.clone(), g.clone(), q.clone());
                    let (p, st) = tokio::task::spawn_blocking(move || guest::plan(&c2, &g2, &q2)).await.unwrap_or_else(|e| (Err(anyhow::anyhow!("{e}")), vec![]));
                    log(&format!("trợ lý group, {}: {}", g.name, st.join(" | ")));
                    p.ok()
                } else {
                    None
                };
                if let Some(p) = plan.as_ref().filter(|p| p.loai == guest::Loai::Viec) {
                    guest::refund(&g.uid);
                    after_sticker = Some(p.sticker.clone()).filter(|k| !k.is_empty());
                    break 'turn (p.ban.clone(), "nhờ làm việc → giả vờ bận / ngái ngủ (không trừ lượt)".to_string());
                }
                match plan.as_ref() {
                    Some(p) if p.tra_web => {
                        guest_side(sh, &z, &thread, in_group, Some(guest::wait_sticker_kw()), None).await;
                        if !p.cho.is_empty() {
                            guest_side(sh, &z, &thread, in_group, None, Some(&p.cho)).await;
                        }
                    }
                    Some(p) if !p.sticker.is_empty() => after_sticker = Some(p.sticker.clone()),
                    _ => {}
                }
                let (search, grumble) = plan.as_ref().map(|p| (p.tra_web, p.loai == guest::Loai::Vat)).unwrap_or((true, false));
                let (c2, g2, q2) = (cfg.clone(), g.clone(), q.clone());
                let (res, steps) = if guest::is_banter(&q) {
                    (Err(anyhow::Error::new(guest::Refused)), vec!["câu nhờ chửi/khịa: không tra web".to_string()])
                } else {
                    tokio::task::spawn_blocking(move || guest::answer_with(&c2, &g2, &q2, search, grumble)).await.unwrap_or_else(|e| (Err(anyhow::anyhow!("{e}")), vec![]))
                };
                log(&format!("trả lời khách {}: {}", g.name, steps.join(" | ")));
                match res {
                    Ok(a) => {
                        let mut text = a.text;
                        let mut out = format!("trả lời ({}, câu {n} hôm nay)", a.model);
                        if let Some(u) = a.file_url.filter(|_| g.files && guest::wants_file(&q)) {
                            let (uid, u2) = (g.uid.clone(), u.clone());
                            match tokio::task::spawn_blocking(move || guest::download(&uid, &u2)).await.unwrap_or_else(|e| Err(anyhow::anyhow!("{e}"))) {
                                Ok(p) => {
                                    out.push_str(&format!(" + gửi file {} (tải từ {})", p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), redact_urls(&u)));
                                    file = Some(p);
                                }
                                Err(e) => {
                                    out.push_str(&format!(" (không tải được file: {e})"));
                                    text.push_str(&format!("\n(Em không tải được file về: {e}. Anh mở link nguồn ở trên giúp em nhé.)"));
                                }
                            }
                        }
                        (text, out)
                    }
                    Err(e) if assist && e.downcast_ref::<guest::Refused>().is_some() && !guest::is_banter(&q) => {
                        guest::refund(&g.uid);
                        (guest::ASSIST_REFUSED.to_string(), "model chặn nội dung (không trừ lượt)".to_string())
                    }
                    Err(e) if known && e.downcast_ref::<guest::Refused>().is_some() => {
                        guest::refund(&g.uid);
                        (guest::KNOWN_REFUSED.to_string(), "người quen: không khịa / model chặn (không trừ lượt)".to_string())
                    }
                    Err(e) if e.downcast_ref::<guest::Refused>().is_some() => {
                        // anh 18/12 15:54: "đừng tìm lý do để lảng tránh" -> khia theo y khach, khong bao "loi"
                        let ctx = crate::retort::Ctx { their_name: g.name.clone(), their_text: q.clone(), recent: vec![], round: 1, said: vec![], swore: false };
                        let c3 = cfg.clone();
                        let r = tokio::task::spawn_blocking(move || crate::retort::write_traced(&c3, crate::retort::Kind::Banter, &ctx, Duration::from_secs(15))).await;
                        match r {
                            Ok((Ok(line), st)) => {
                                log(&format!("khách {} nhờ khịa: {}", g.name, st.join(" | ")));
                                (line, format!("khịa theo ý khách (câu {n} hôm nay)"))
                            }
                            Ok((Err(e2), st)) => {
                                log(&format!("khách {} nhờ khịa: {}", g.name, st.join(" | ")));
                                guest::refund(&g.uid);
                                (guest::REFUSED.to_string(), format!("bộ lọc chặn (không trừ lượt): {e2}"))
                            }
                            Err(e2) => {
                                guest::refund(&g.uid);
                                (guest::REFUSED.to_string(), format!("bộ lọc chặn (không trừ lượt): {e2}"))
                            }
                        }
                    }
                    Err(e) => {
                        guest::refund(&g.uid);
                        (guest::fail_text(&e.to_string()).to_string(), format!("lỗi (không trừ lượt): {e}"))
                    }
                }
            }
        };
        guest::end(&g.uid);
        r
    };
    crate::typing::stop(&thread, in_group);
    let (how, outcome) = match &group {
        Some(gn) => (format!("tag bot trong group \"{gn}\""), format!("[group \"{gn}\"] {outcome}")),
        None => ("nhắn riêng".to_string(), outcome),
    };
    security(&format!("{who} {how}: {} → {outcome}", q.chars().take(60).collect::<String>()));
    guest::log(&g, &q, &outcome, &reply);
    if reply.is_empty() && file.is_none() && after_sticker.is_none() {
        return;
    }
    // trong group: tag nguoi hoi o dau cau + trich dan tin cua ho
    let tag = format!("@{}", z.from_name);
    let gmsg = format!("{tag} {reply}");
    let tlen = tag.encode_utf16().count();
    if sh.dry_run {
        let fl = file.as_ref().map(|p| format!(" [file {}]", p.display())).unwrap_or_default();
        let line = if in_group { format!("→ group {} [trích dẫn] {gmsg}{fl}", z.thread_id) } else { format!("→ khách {} {reply}{fl}", g.uid) };
        paths::log_line("dryrun-sent.log", &line);
        if let Some(kw) = after_sticker {
            paths::log_line("dryrun-sent.log", &format!("→ {} [sticker \"{kw}\"]", if in_group { format!("group {}", z.thread_id) } else { format!("khách {}", g.uid) }));
        }
        return;
    }
    let Some(s) = sh.session.read().await.clone() else { return };
    let sent = if in_group {
        match s.send_quote(&thread, true, &gmsg, &z.raw, Some((&z.from_uid, tlen))).await {
            Ok(_) => Ok(()),
            Err(e) => {
                log(&format!("trích dẫn tin khách lỗi, gửi thường: {e:#}"));
                s.send_group(&thread, &gmsg, Some((&z.from_uid, tlen))).await.map(|_| ())
            }
        }
    } else {
        s.send_text(&thread, &reply).await.map(|_| ())
    };
    if let Err(e) = sent {
        log(&format!("gửi trả lời khách {} lỗi: {e:#}", g.name));
    }
    if let Some(p) = file {
        if let Err(e) = s.send_file(&thread, in_group, &p).await {
            log(&format!("gửi file cho khách {} lỗi: {e:#}", g.name));
        }
    }
    if let Some(kw) = after_sticker {
        if let Err(e) = s.send_sticker(&thread, in_group, &kw).await {
            log(&format!("sticker \"{kw}\" cho {} lỗi: {e:#}", g.name));
        }
    }
}

/// Tin phu trong 1 luot tra loi khach / thanh vien group (sticker cho, cau cho): gui ngay, khong tru luot.
/// Sticker cho loi -> thu "ok". Che do thu (dry run): ghi dryrun-sent.log.
pub(super) async fn guest_side(sh: &Arc<Shared>, z: &ZMsg, thread: &str, in_group: bool, sticker: Option<&str>, text: Option<&str>) {
    let tag = format!("@{}", z.from_name);
    if sh.dry_run {
        let to = if in_group { format!("group {thread}") } else { format!("khách {thread}") };
        if let Some(k) = sticker {
            paths::log_line("dryrun-sent.log", &format!("→ {to} [sticker \"{k}\"]"));
        }
        if let Some(t) = text {
            paths::log_line("dryrun-sent.log", &format!("→ {to} {}{t}", if in_group { format!("{tag} ") } else { String::new() }));
        }
        return;
    }
    let Some(s) = sh.session.read().await.clone() else { return };
    if let Some(k) = sticker {
        if let Err(e) = s.send_sticker(thread, in_group, k).await {
            log(&format!("sticker chờ \"{k}\" lỗi ({e:#}), thử \"ok\""));
            let _ = s.send_sticker(thread, in_group, "ok").await;
        }
    }
    if let Some(t) = text {
        let r = if in_group {
            s.send_group(thread, &format!("{tag} {t}"), Some((&z.from_uid, tag.encode_utf16().count()))).await.map(|_| ())
        } else {
            s.send_text(thread, t).await.map(|_| ())
        };
        if let Err(e) = r {
            log(&format!("gửi câu chờ lỗi: {e:#}"));
        }
    }
}

/// Anh co trong group khong (giu ket qua 10 phut). Khong lay duoc thanh vien -> chi tin group anh da cho bot doc.
/// Che do thu (dry run): doc state/sim_group_members.json {gid: [uid,...]}; khong co group do -> coi nhu anh co mat.
pub(super) async fn owner_in_group(sh: &Arc<Shared>, cfg: &Config, gid: &str) -> bool {
    static CACHE: std::sync::LazyLock<std::sync::Mutex<HashMap<String, (Instant, bool)>>> = std::sync::LazyLock::new(Default::default);
    let Some(owner) = cfg.owner_uid.clone() else { return false };
    if sh.dry_run {
        let sim: HashMap<String, Vec<String>> = std::fs::read_to_string(paths::state().join("sim_group_members.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        return sim.get(gid).is_none_or(|m| m.contains(&owner));
    }
    if let Some((t, v)) = CACHE.lock().unwrap_or_else(|e| e.into_inner()).get(gid) {
        if t.elapsed() < Duration::from_secs(600) {
            return *v;
        }
    }
    let fetched = match sh.session.read().await.clone() {
        Some(s) => s.group_members(gid).await.map(|m| m.iter().any(|x| x.0 == owner)),
        None => Err(anyhow::anyhow!("chưa đăng nhập Zalo")),
    };
    match fetched {
        Ok(v) => {
            CACHE.lock().unwrap_or_else(|e| e.into_inner()).insert(gid.to_string(), (Instant::now(), v));
            v
        }
        Err(e) => {
            log(&format!("không lấy được thành viên group {gid}: {e:#}"));
            cfg.group_allowed(gid).is_some()
        }
    }
}

/// Tha reaction "da nhan" vao tin cua anh (khong cho)
pub(super) async fn ack_react(sh: &Arc<Shared>, cfg: &Config, z: &ZMsg) {
    let icon = cfg.ack_react.trim().to_string();
    if icon.is_empty() || icon == "off" || z.raw.is_null() {
        return;
    }
    if let Some(s) = sh.session.read().await.clone() {
        let (thread, g, raw) = (z.thread_id.clone(), z.is_group, z.raw.clone());
        tokio::spawn(async move {
            let _ = s.add_reaction(&thread, g, &raw, &icon).await;
        });
    }
}

/// Viec anh (anh + loi yeu cau) du dieu kien -> chuyen Primary 1 lan
pub(super) async fn album_flusher(sh: Arc<Shared>) {
    loop {
        tokio::time::sleep(Duration::from_secs(1)).await;
        let Some(a) = crate::imgintake::take_ready() else { continue };
        let (Ok(cfg), Some(base)) = (Config::load(), a.base.clone()) else { continue };
        let text = crate::imgintake::compose(&a);
        log(&format!("chuyển Primary việc ảnh {} ({} ảnh)", a.job, a.items.len()));
        route_to_primary(&sh, &cfg, &base, &text, None).await;
    }
}

/// Ten group: tu danh sach anh cho doc, khong thi hoi Zalo (toi da 5 giay)
pub(super) async fn group_name(sh: &Arc<Shared>, cfg: &Config, gid: &str) -> String {
    if let Some(g) = cfg.group_allowed(gid) {
        return g.name.clone();
    }
    if let Some(s) = sh.session.read().await.clone() {
        if let Ok(Ok(v)) = tokio::time::timeout(Duration::from_secs(5), s.group_names(&[gid.to_string()])).await {
            if let Some((_, n)) = v.into_iter().next() {
                return n;
            }
        }
    }
    gid.to_string()
}
