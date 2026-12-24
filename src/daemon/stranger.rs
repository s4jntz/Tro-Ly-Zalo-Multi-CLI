//! Tách từ daemon.rs (t113 P4: chia file lớn, không đổi hành vi).
#![allow(unused_imports)]
use super::*;

/// Buoc dap nguoi la trong group (anh dat 15/12/2026):
/// tag lan 1..(rude_after-1) -> tu choi kheo (AI); tu lan rude_after hoac ho chui -> AI chui lai, ho tag / tra loi tin bot
/// thi chui tiep (khong gioi han luot); cach nhau toi thieu 5 giay (don dap trong 5 giay -> chi tha 😡);
/// dem rieng tung nguoi / group, 30 phut yen thi dem lai; ho xin loi -> thoi.
#[derive(PartialEq, Debug)]
pub(super) enum Step {
    Silent,
    Polite(u32),
    Rude(u32),
    ReactOnly,
    Forgive,
}

impl Step {
    pub(super) fn label(&self) -> String {
        match self {
            Step::Silent => "im".into(),
            Step::Polite(n) => format!("từ chối khéo (lần tag {n})"),
            Step::Rude(n) => format!("chửi lại (lượt {n})"),
            Step::ReactOnly => "chỉ thả 😡 (chưa đủ 5 giây)".into(),
            Step::Forgive => "họ xin lỗi → thôi, đếm lại từ đầu".into(),
        }
    }
}

pub(super) struct Rec {
    pub(super) last: std::time::Instant,
    pub(super) tags: u32,
    pub(super) rude: bool,
    pub(super) rounds: u32,
    pub(super) sent: Option<std::time::Instant>,
    pub(super) said: Vec<String>,
}
pub(super) type StrangerMap = HashMap<String, Rec>;

pub(super) fn is_apology(t: &str) -> bool {
    let f = format!(" {} ", crate::swear::strip(t).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "));
    [" xin loi ", " sorry ", " sr ", " xl ", " sorri "].iter().any(|w| f.contains(w))
}

pub(super) fn stranger_step(m: &mut StrangerMap, key: &str, tagged: bool, abusive: bool, apology: bool, rude_after: u32, now: std::time::Instant) -> Step {
    m.retain(|_, r| now.duration_since(r.last) < Duration::from_secs(1800));
    if apology && !abusive {
        return if m.remove(key).is_some() { Step::Forgive } else { Step::Silent };
    }
    let r = m.entry(key.to_string()).or_insert(Rec { last: now, tags: 0, rude: false, rounds: 0, sent: None, said: vec![] });
    r.last = now;
    if tagged {
        r.tags += 1;
    }
    if abusive || (rude_after > 0 && r.tags >= rude_after) {
        r.rude = true;
    }
    let fast = r.sent.is_some_and(|t| now.duration_since(t) < Duration::from_secs(5));
    if r.rude {
        if fast {
            return Step::ReactOnly;
        }
        r.sent = Some(now);
        r.rounds += 1;
        return Step::Rude(r.rounds);
    }
    if !tagged || fast {
        return Step::Silent;
    }
    r.sent = Some(now);
    Step::Polite(r.tags)
}

pub(super) fn stranger_map() -> std::sync::MutexGuard<'static, StrangerMap> {
    use std::sync::{Mutex, OnceLock};
    static M: OnceLock<Mutex<StrangerMap>> = OnceLock::new();
    M.get_or_init(|| Mutex::new(HashMap::new())).lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) fn stranger_next(key: &str, tagged: bool, abusive: bool, apology: bool, rude_after: u32) -> Step {
    stranger_step(&mut stranger_map(), key, tagged, abusive, apology, rude_after, std::time::Instant::now())
}

pub(super) async fn stranger_reply(sh: &Arc<Shared>, cfg: &Config, z: &ZMsg, gname: &str, key: &str, step: Step, body: String) {
    use crate::retort::Kind;
    let (kind, round) = match step {
        Step::Polite(n) => (Kind::Polite, n),
        Step::Rude(n) => (Kind::Rude, n),
        Step::ReactOnly => {
            angry(sh, z).await;
            return;
        }
        Step::Silent | Step::Forgive => return,
    };
    if kind == Kind::Rude {
        angry(sh, z).await;
    }
    let now = chrono::Local::now().timestamp_millis();
    let recent: Vec<String> = groups::read(&z.thread_id, now - 15 * 60_000, now + 60_000, 6)
        .unwrap_or_default()
        .into_iter()
        .filter(|m| if z.msg_id.is_empty() { m.ts_ms != z.ts_ms } else { m.msg_id != z.msg_id })
        .map(|m| format!("{}: {}", m.from_name, m.text.chars().take(150).collect::<String>()))
        .collect();
    let recent = recent[recent.len().saturating_sub(3)..].to_vec();
    let said = stranger_map().get(key).map(|r| r.said.clone()).unwrap_or_default();
    let swore = crate::swear::is_abusive(&body);
    let ctx = crate::retort::Ctx { their_name: z.from_name.clone(), their_text: body, recent, round, said: said.clone(), swore };
    let c2 = cfg.clone();
    let ai = tokio::task::spawn_blocking(move || {
        let (r, steps) = crate::retort::write_traced(&c2, kind, &ctx, Duration::from_secs(12));
        log(&format!("câu đáp người lạ: {}", steps.join(" | ")));
        r
    })
    .await;
    let bot = crate::persona::load(cfg).name;
    let owner = cfg.owner_name.clone().unwrap_or_else(|| "chủ của tôi".into());
    let short = owner.split_whitespace().last().unwrap_or(&owner).to_string();
    let (line, src) = match ai {
        Ok(Ok(l)) => (l, "AI".to_string()),
        other => {
            let why = match other {
                Ok(Err(e)) => e.to_string(),
                Err(e) => e.to_string(),
                _ => String::new(),
            };
            log(&format!("câu đáp người lạ: dùng câu soạn sẵn ({why})"));
            let line = match kind {
                Kind::Polite => format!("Xin lỗi, tôi là {bot} chỉ được thiết lập để hỗ trợ và phản hồi {owner}."),
                Kind::Rude | Kind::Banter => {
                    // câu tục (swear_replies) chỉ khi người đó chửi bot trước (anh 20/12 09:18); bị tag nhiều thôi → rude_replies
                    let pool: Vec<String> = cfg.rude_replies.iter().chain(cfg.swear_replies.iter().filter(|_| swore)).filter(|&l| !l.trim().is_empty()).cloned().collect();
                    let fresh: Vec<&String> = pool.iter().filter(|l| !said.contains(l)).collect();
                    let pick = if fresh.is_empty() { pool.get(rand::random::<usize>() % pool.len().max(1)) } else { Some(fresh[rand::random::<usize>() % fresh.len()]) };
                    pick.cloned().unwrap_or_else(|| cfg.swear_reply.clone())
                }
            };
            (line.replace("{bot}", &bot).replace("{owner_short}", &short).replace("{owner}", &owner), format!("câu soạn sẵn — {}", why.chars().take(80).collect::<String>()))
        }
    };
    if let Some(r) = stranger_map().get_mut(key) {
        r.said.push(line.clone());
        if r.said.len() > 8 {
            r.said.remove(0);
        }
    }
    security(&format!("Đáp {} ({}) trong group \"{gname}\" [{}, {src}]: {line}", z.from_name, z.from_uid, if kind == Kind::Rude { "chửi" } else { "từ chối" }));
    let tag = format!("@{}", z.from_name);
    let msg = format!("{tag} {line}");
    let len = tag.encode_utf16().count();
    if sh.dry_run {
        paths::log_line("dryrun-sent.log", &format!("→ group {} {}{}", z.thread_id, if kind == Kind::Rude { "[trích dẫn] " } else { "" }, msg));
        let who = cfg.deflect_tag_name.trim();
        if nhac_ten(&line, who) {
            match tim_nguoi(&z.thread_id, who) {
                Some((uid, _)) if uid != z.from_uid => {
                    let (t, pos, len) = cau_tag(who);
                    paths::log_line("dryrun-sent.log", &format!("→ group {} [tag {uid} @{pos}+{len}] {t}", z.thread_id));
                }
                _ => paths::log_line("dryrun-sent.log", &format!("→ (không tag {who}: không thấy {who} trong group hoặc chính {who} nhắn)")),
            }
        }
        return;
    }
    let Some(s) = sh.session.read().await.clone() else { return };
    let r = if kind == Kind::Rude {
        match s.send_quote(&z.thread_id, true, &msg, &z.raw, Some((&z.from_uid, len))).await {
            Ok(_) => Ok(()),
            Err(e) => {
                log(&format!("trích dẫn tin lỗi, gửi thường: {e:#}"));
                s.send_group(&z.thread_id, &msg, Some((&z.from_uid, len))).await.map(|_| ())
            }
        }
    } else {
        s.send_group(&z.thread_id, &msg, Some((&z.from_uid, len))).await.map(|_| ())
    };
    if let Err(e) = r {
        log(&format!("gửi câu đáp người lạ vào group lỗi: {e:#}"));
        return;
    }
    // bi chui: thinh thoang kem 1 sticker gian (t108 19/12 21:09: "angry khi bị chửi", dung spam)
    if kind == Kind::Rude && chrono::Local::now().timestamp_subsec_millis().is_multiple_of(2) {
        if let Err(e) = s.send_sticker(&z.thread_id, true, "tức giận").await {
            log(&format!("sticker giận lỗi: {e:#}"));
        }
    }
    // Cấu hình deflect_tag_name (trống = tắt): câu thoái thác có nhắc tên người này mà chưa tag được trong câu
    // → gửi thêm 1 tin ngay dưới, tag thật người đó: "Kiểu,  anh @<tên> nhỉ".
    let who = cfg.deflect_tag_name.trim();
    if nhac_ten(&line, who) {
        match tim_nguoi(&z.thread_id, who) {
            Some((uid, name)) if uid != z.from_uid => {
                let (t, pos, len) = cau_tag(who);
                match s.send_group_tags(&z.thread_id, &t, &[(uid.clone(), pos, len)]).await {
                    Ok(_) => security(&format!("Tag {who} ({name}, {uid}) sau câu thoái thác trong group \"{gname}\": {t}")),
                    Err(e) => log(&format!("gửi tin tag {who} lỗi: {e:#}")),
                }
            }
            Some(_) => {}
            None => log(&format!("câu thoái thác nhắc {who} nhưng chưa thấy {who} nhắn trong group \"{gname}\" (30 ngày) nên không tag được")),
        }
    }
}

/// Câu có nhắc tên `who` (bỏ dấu, không phân biệt hoa thường, đúng nguyên từ). `who` trống = tắt.
pub(super) fn nhac_ten(s: &str, who: &str) -> bool {
    let w: Vec<String> = crate::swear::strip(who).split(|c: char| !c.is_alphanumeric()).filter(|x| !x.is_empty()).map(String::from).collect();
    if w.is_empty() {
        return false;
    }
    let words: Vec<String> = crate::swear::strip(s).split(|c: char| !c.is_alphanumeric()).map(String::from).collect();
    words.windows(w.len()).any(|win| win == w.as_slice())
}

/// Tin tag thứ 2 + (vị trí, độ dài) UTF-16 của "@<tên>".
pub(super) fn cau_tag(who: &str) -> (String, usize, usize) {
    let head = "Kiểu,  anh ";
    let tag = format!("@{who}");
    (format!("{head}{tag} nhỉ"), head.encode_utf16().count(), tag.encode_utf16().count())
}

/// uid + tên hiển thị của người tên `who` trong group, lấy từ tin đã lưu 30 ngày gần nhất (người nhắn gần nhất có tên chứa `who`).
pub(super) fn tim_nguoi(thread: &str, who: &str) -> Option<(String, String)> {
    let now = chrono::Local::now().timestamp_millis();
    groups::read(thread, now - 30 * 86_400_000, now + 60_000, 20_000)
        .ok()?
        .into_iter()
        .rev()
        .find(|m| !m.from_uid.is_empty() && nhac_ten(&m.from_name, who))
        .map(|m| (m.from_uid, m.from_name))
}

#[cfg(test)]
mod tag_ten_tests {
    use super::*;
    #[test]
    pub(super) fn nhan_ra_ten() {
        assert!(nhac_ten("em chưa được anh Bình cho nghỉ nên mệt", "Bình"));
        assert!(nhac_ten("Binh Tran", "Bình"));
        assert!(nhac_ten("anh BÌNH", "Bình"));
        assert!(!nhac_ten("binhthuong thôi", "Bình"));
        assert!(!nhac_ten("em lười lắm", "Bình"));
        assert!(!nhac_ten("anh Bình", ""), "trống = tắt");
    }
    #[test]
    pub(super) fn cau_va_vi_tri_tag() {
        let (t, pos, len) = cau_tag("Bình");
        assert_eq!(t, "Kiểu,  anh @Bình nhỉ");
        let u: Vec<u16> = t.encode_utf16().collect();
        assert_eq!(String::from_utf16(&u[pos..pos + len]).unwrap(), "@Bình");
    }
}

pub(super) async fn angry(sh: &Arc<Shared>, z: &ZMsg) {
    super::react(sh, z, "angry", "thả reaction giận").await
}

/// "@Ten1 @Ten2 noi dung" + mentionInfo (uid, vi tri, do dai) tinh theo UTF-16 nhu Zalo.
/// Noi dung da co "@Ten" / "＠Ten" cua dung nguoi do -> tag ngay cho do, khong chen them (T125: het "@A @A").
pub(super) fn build_tags(who: &[(String, String)], text: &str) -> (String, Vec<(String, usize, usize)>) {
    let (mut head, mut pre, mut inline) = (String::new(), vec![], vec![]);
    let mut seen: Vec<&str> = vec![];
    for (uid, name) in who {
        if seen.contains(&uid.as_str()) {
            continue;
        }
        seen.push(uid);
        if let Some((b, len)) = tag_in_text(text, name) {
            inline.push((uid.clone(), b, len));
            continue;
        }
        let t = format!("@{name}");
        pre.push((uid.clone(), head.encode_utf16().count(), t.encode_utf16().count()));
        head.push_str(&t);
        head.push(' ');
    }
    let off = head.encode_utf16().count();
    let mut tags = pre;
    tags.extend(inline.into_iter().map(|(u, b, l)| (u, off + text[..b].encode_utf16().count(), l)));
    tags.sort_by_key(|t| t.1);
    (format!("{head}{text}"), tags)
}

/// Vi tri (byte) va do dai (UTF-16) cua "@Ten" hoac "＠Ten" dau tien trong text (sau ten khong lien chu/so)
fn tag_in_text(text: &str, name: &str) -> Option<(usize, usize)> {
    if name.trim().is_empty() {
        return None;
    }
    let mut best: Option<(usize, usize)> = None;
    for at in ['@', '＠'] {
        let t = format!("{at}{name}");
        let mut from = 0;
        while let Some(i) = text[from..].find(&t) {
            let b = from + i;
            let end = b + t.len();
            if text[end..].chars().next().is_none_or(|c| !c.is_alphanumeric()) {
                if best.is_none_or(|(x, _)| b < x) {
                    best = Some((b, t.encode_utf16().count()));
                }
                break;
            }
            from = end;
        }
    }
    best
}

#[cfg(test)]
mod tag_tests {
    use super::build_tags;

    fn span(s: &str, pos: usize, len: usize) -> String {
        let u: Vec<u16> = s.encode_utf16().collect();
        String::from_utf16(&u[pos..pos + len]).unwrap()
    }

    #[test]
    fn khong_chen_tag_trung() {
        let who = vec![("1".to_string(), "ShopMinh".to_string())];
        // chua co tag -> chen o dau nhu cu
        let (b, t) = build_tags(&who, "nói ít làm nhiều");
        assert_eq!(b, "@ShopMinh nói ít làm nhiều");
        assert_eq!(t, vec![("1".to_string(), 0, 9)]);
        // da co ＠ShopMinh (2 lan) -> giu nguyen, tag 1 lan o cho dau
        let txt = "Ê ＠ShopMinh ＠ShopMinh nói ít làm nhiều";
        let (b, t) = build_tags(&who, txt);
        assert_eq!(b, txt);
        assert_eq!(t.len(), 1);
        assert_eq!(span(&b, t[0].1, t[0].2), "＠ShopMinh");
        // "@ShopMinh2" la nguoi khac -> van chen
        let (b, _) = build_tags(&who, "@ShopMinh2 chào");
        assert!(b.starts_with("@ShopMinh @ShopMinh2"));
        // trung uid trong danh sach -> 1 tag
        let who2 = vec![who[0].clone(), who[0].clone(), ("2".to_string(), "Trần Văn An".to_string())];
        let (b, t) = build_tags(&who2, "@ShopMinh xem đi");
        assert_eq!(b, "@Trần Văn An @ShopMinh xem đi");
        assert_eq!(t.len(), 2);
        assert!(t.iter().all(|(_, p, l)| span(&b, *p, *l).starts_with('@')));
    }
}
