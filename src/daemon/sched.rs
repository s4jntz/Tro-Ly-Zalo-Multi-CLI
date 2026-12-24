//! Tách từ daemon.rs (t113 P4: chia file lớn, không đổi hành vi).
#![allow(unused_imports)]
use super::*;

pub(super) async fn run_scheduler(sh: &Arc<Shared>) {
    let Ok(cfg) = Config::load() else { return };
    // nhac dai trong group (khong phu thuoc NAS)
    for a in crate::nag::tick(chrono::Local::now().timestamp_millis()) {
        match a {
            crate::nag::Act::Send(gid, who, text) => {
                let id = super::group_msg_id(&gid, "");
                let mut o = inbox::OutMsg::new(&id, "text", &text, vec![]);
                o.mentions = who;
                if let Err(e) = o.write() {
                    log(&format!("nhắc dai: xếp gửi lỗi: {e}"));
                }
            }
            crate::nag::Act::Voice(gid, nid, text) => {
                // tin thoai dung file doc san (nag-voice/<id>); chua co thi de outbox doc tu chu. Loi -> outbox gui chu thay.
                let id = super::group_msg_id(&gid, "v");
                let opts = match crate::nag::voice_file(&nid) {
                    Some(p) => vec![format!("wav={}", p.display())],
                    None => {
                        let n = crate::nag::load().into_iter().find(|n| n.id == nid);
                        if let Some(n) = n {
                            // doc san cho lan sau (nen), lan nay outbox tu doc
                            tokio::task::spawn_blocking(move || {
                                if let Err(e) = crate::nag::prepare_voice(&n) {
                                    log(&format!("nhắc dai {}: chưa đọc sẵn được giọng: {e}", n.id));
                                }
                            });
                        }
                        vec![]
                    }
                };
                // ten file outbox theo ms: cho 20 ms de tin thoai xep SAU tin chu
                tokio::time::sleep(Duration::from_millis(20)).await;
                if let Err(e) = inbox::OutMsg::new(&id, "voice", &text, opts).write() {
                    log(&format!("nhắc dai: xếp tin thoại lỗi: {e}"));
                }
            }
            crate::nag::Act::Tell(t) => notify_owner(&t),
        }
    }
    if !brain::available(&cfg) {
        return;
    }
    for a in scheduler::tick(&cfg, chrono::Local::now()) {
        match a {
            scheduler::Action::Send(t) => notify_owner(&t),
            scheduler::Action::Alarm(t) => {
                let _ = inbox::OutMsg::new("alarm", "text", &t, vec![]).write();
            }
            scheduler::Action::CreateReminder(s) => {
                let Some(owner) = cfg.owner_uid.clone() else { continue };
                if sh.dry_run {
                    paths::log_line("dryrun-sent.log", &format!("[Zalo Reminder] {} @ {}", s.title, s.due));
                    scheduler::mark_reminder_created(&cfg, &s.id);
                    continue;
                }
                let sess = sh.session.read().await.clone();
                if let Some(z) = sess {
                    match z.create_reminder(&owner, &s.title, s.due_at().timestamp_millis(), 0 /* moi lan lap DCB tu tao nhac moi -> khong de Zalo tu lap (tranh trung) */).await {
                        Ok(_) => log(&format!("đã tạo Zalo Reminder: {}", s.title)),
                        Err(e) => log(&format!("tạo Zalo Reminder lỗi (vẫn nhắn khi tới giờ): {e}")),
                    }
                    scheduler::mark_reminder_created(&cfg, &s.id);
                }
            }
        }
    }
}

#[cfg(test)]
mod swear_tests {
    use super::{is_apology, stranger_step, Step};
    use std::time::{Duration, Instant};

    #[test]
    pub(super) fn stranger_rules() {
        let mut m = std::collections::HashMap::new();
        let mut t = Instant::now();
        // tag 1, 2: tu choi kheo; tag 3: chui
        assert_eq!(stranger_step(&mut m, "g|u", true, false, false, 3, t), Step::Polite(1));
        t += Duration::from_secs(6);
        assert_eq!(stranger_step(&mut m, "g|u", true, false, false, 3, t), Step::Polite(2));
        t += Duration::from_secs(6);
        assert_eq!(stranger_step(&mut m, "g|u", true, false, false, 3, t), Step::Rude(1));
        // dap lai trong 5 giay: chi tha gian
        assert_eq!(stranger_step(&mut m, "g|u", false, true, false, 3, t + Duration::from_secs(2)), Step::ReactOnly);
        // tra loi tin bot (khong tag) khi dang chui: chui tiep, khong gioi han luot
        for k in 2..10 {
            t += Duration::from_secs(6);
            assert_eq!(stranger_step(&mut m, "g|u", false, false, false, 3, t), Step::Rude(k));
        }
        // nguoi khac dem rieng
        assert_eq!(stranger_step(&mut m, "g|v", true, false, false, 3, t), Step::Polite(1));
        // chui ngay lan dau -> chui lai luon
        assert_eq!(stranger_step(&mut m, "g|w", true, true, false, 3, t), Step::Rude(1));
        // tra loi tin bot ma chua gay su: im
        assert_eq!(stranger_step(&mut m, "g|x", false, false, false, 3, t), Step::Silent);
        // xin loi -> thoi, dem lai
        assert_eq!(stranger_step(&mut m, "g|u", true, false, true, 3, t + Duration::from_secs(7)), Step::Forgive);
        assert_eq!(stranger_step(&mut m, "g|u", true, false, false, 3, t + Duration::from_secs(20)), Step::Polite(1));
        // 30 phut yen -> dem lai
        assert_eq!(stranger_step(&mut m, "g|w", true, false, false, 3, t + Duration::from_secs(1900)), Step::Polite(1));
        assert!(is_apology("@Nova em xin lỗi nhé"));
        assert!(!is_apology("xin cái link"));
    }

    #[test]
    pub(super) fn tags_positions_utf16() {
        let who = vec![("1".to_string(), "Bình Trần".to_string()), ("2".to_string(), "Nguyễn Văn An".to_string())];
        let (body, tags) = super::build_tags(&who, "ê dậy đi");
        assert_eq!(body, "@Bình Trần @Nguyễn Văn An ê dậy đi");
        let u: Vec<u16> = body.encode_utf16().collect();
        for (uid, pos, len) in &tags {
            let s = String::from_utf16(&u[*pos..pos + len]).unwrap();
            let name = &who.iter().find(|w| &w.0 == uid).unwrap().1;
            assert_eq!(s, format!("@{name}"));
        }
    }
}

#[cfg(test)]
mod redact_tests {
    #[test]
    pub(super) fn hides_query() {
        let r = super::redact_urls("error sending request for url (https://a.zalo.me/api/x?zcid=SECRET&k=1) tail");
        assert_eq!(r, "error sending request for url (https://a.zalo.me/api/x?…) tail");
        assert!(!r.contains("SECRET"));
    }
}

/// Noi dung tin sticker xep gui: "#id=<id> [cate=<c>] [type=<t>]" (gui dung sticker), con lai la tu khoa
pub fn parse_sticker_id(t: &str) -> Option<(i64, Option<i64>, Option<i64>)> {
    let t = t.trim().strip_prefix("#id=")?;
    let mut it = t.split_whitespace();
    let id = it.next()?.parse().ok()?;
    let (mut cate, mut ty) = (None, None);
    for kv in it {
        if let Some(v) = kv.strip_prefix("cate=") {
            cate = v.parse().ok();
        } else if let Some(v) = kv.strip_prefix("type=") {
            ty = v.parse().ok();
        }
    }
    Some((id, cate, ty))
}

#[cfg(test)]
mod sticker_tests {
    #[test]
    pub(super) fn sticker_id_parse() {
        assert_eq!(super::parse_sticker_id("#id=123 cate=45 type=7"), Some((123, Some(45), Some(7))));
        assert_eq!(super::parse_sticker_id("#id=9"), Some((9, None, None)));
        assert_eq!(super::parse_sticker_id("ok"), None);
    }
}
