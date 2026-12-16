//! Thu hoi tin bot da gui cho anh (chat 1-1) hoac vao group (tin tra loi lenh anh trong group).
//! - Moi tin chinh nick bot gui (Zalo bao lai qua websocket, ke ca tin cu khi ket noi lai)
//!   duoc ghi vao state\self_sent.jsonl: msgId, cliMsgId, nguoi nhan, loai, noi dung.
//! - Moi file outbox gui xong ghi cliMsgId cua cac tin no tao vao state\sent_ids.jsonl.
//! - `agentbot.exe unsend --sent <ten file outbox\sent>`: tim msgId roi goi undo cua Zalo.
//!   Tin gui truoc khi co sent_ids: doi noi dung (ten file / chu) voi so ghi tin cua bot.

use std::{collections::HashSet, path::PathBuf};

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{inbox, paths};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SelfMsg {
    pub msg_id: String,
    pub cli_msg_id: String,
    /// nguoi nhan (tin 1-1) hoac id group
    pub to: String,
    pub is_group: bool,
    pub msg_type: String,
    pub ts: i64,
    /// chu (tin chu) hoac ten file (tin file)
    pub text: String,
}

fn ledger() -> PathBuf {
    paths::state().join("self_sent.jsonl")
}
fn ids_file() -> PathBuf {
    paths::state().join("sent_ids.jsonl")
}

fn sv(v: &Value, k: &str) -> String {
    match v.get(k) {
        Some(Value::String(x)) => x.clone(),
        Some(Value::Null) | None => String::new(),
        Some(o) => o.to_string(),
    }
}

/// Tu 1 tin Zalo (do chinh bot gui) -> ban ghi
pub fn self_msg(m: &Value, is_group: bool) -> SelfMsg {
    let c = m.get("content").cloned().unwrap_or(Value::Null);
    let text = match &c {
        Value::String(s) => s.clone(),
        Value::Object(_) => sv(&c, "title"),
        _ => String::new(),
    };
    SelfMsg {
        msg_id: sv(m, "msgId"),
        cli_msg_id: sv(m, "cliMsgId"),
        to: sv(m, "idTo"),
        is_group,
        msg_type: sv(m, "msgType"),
        ts: sv(m, "ts").parse().unwrap_or(0),
        text,
    }
}

/// Ghi 1 tin bot da gui (bo qua neu da co). Giu toi da ~4000 dong gan nhat.
pub fn record_self(m: &Value, is_group: bool) {
    let r = self_msg(m, is_group);
    if r.msg_id.is_empty() {
        return;
    }
    let all = load_ledger();
    if all.iter().any(|x| x.msg_id == r.msg_id) {
        return;
    }
    let Ok(line) = serde_json::to_string(&r) else { return };
    if all.len() > 4000 {
        let keep: Vec<String> = all[all.len() - 2000..].iter().filter_map(|x| serde_json::to_string(x).ok()).chain([line]).collect();
        let _ = paths::write_atomic(&ledger(), (keep.join("\n") + "\n").as_bytes());
    } else {
        append(&ledger(), &line);
    }
}

fn append(p: &PathBuf, line: &str) {
    use std::io::Write;
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
        let _ = writeln!(f, "{line}");
    }
}

pub fn load_ledger() -> Vec<SelfMsg> {
    std::fs::read_to_string(ledger()).unwrap_or_default().lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

/// Ghi cliMsgId cua cac tin 1 file outbox vua tao ra
pub fn record_sent_ids(outbox_file: &str, cli_ids: &[String]) {
    if cli_ids.is_empty() {
        return;
    }
    let line = serde_json::json!({"file": base_name(outbox_file), "cli": cli_ids}).to_string();
    append(&ids_file(), &line);
}

fn sent_ids_for(name: &str) -> Vec<String> {
    let b = base_name(name);
    std::fs::read_to_string(ids_file())
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|v| v["file"].as_str() == Some(b.as_str()))
        .flat_map(|v| v["cli"].as_array().cloned().unwrap_or_default())
        .filter_map(|x| x.as_str().map(String::from))
        .collect()
}

/// "FAILED-2026...-1234.json" -> "20261213-171329-037-7916"
pub fn base_name(name: &str) -> String {
    let n = name.rsplit(['\\', '/']).next().unwrap_or(name);
    let n = n.strip_suffix(".json").unwrap_or(n);
    let n = n.trim_start_matches("FAILED-").trim_start_matches("CANCELLED-").trim_start_matches("BAD-");
    n.to_string()
}

/// Gio tao file outbox (tu ten file, gio may) -> ms
fn created_ms(base: &str) -> Option<i64> {
    let p: Vec<&str> = base.split('-').collect();
    if p.len() < 3 {
        return None;
    }
    let s = format!("{}{}{}", p[0], p[1], p[2]);
    let t = chrono::NaiveDateTime::parse_from_str(&s, "%Y%m%d%H%M%S%3f").ok()?;
    use chrono::TimeZone;
    chrono::Local.from_local_datetime(&t).single().map(|d| d.timestamp_millis())
}

/// Nhung tin Zalo ma 1 file outbox (cu, chua co sent_ids) da tao ra, doan theo noi dung
fn expected(m: &inbox::OutMsg) -> Result<Vec<(bool, String)>> {
    // (la file?, noi dung)
    Ok(match m.kind.as_str() {
        "file" => {
            let p = m.options.first().cloned().unwrap_or_default();
            let name = p.rsplit(['\\', '/']).next().unwrap_or("").to_string();
            let mut v = vec![(true, name)];
            if !m.text.trim().is_empty() {
                v.push((false, m.text.clone()));
            }
            v
        }
        "text" | "ask" => inbox::chunk(&m.render(), 1900).into_iter().map(|c| (false, c)).collect(),
        k => bail!("loại tin \"{k}\" chưa thu hồi tự động được"),
    })
}

/// Tin send-to (gui nguoi khac / group): chi thu hoi khi co lenh anh (--because) — anh 14/12
pub fn is_send_to(name: &str) -> bool {
    load_out(name).map(|m| !m.to_contact.is_empty()).unwrap_or(false)
}

/// Noi 1 file outbox\sent da gui toi: (thread, la group?). Group = group cua tin goc `reply_to`.
/// Tin send-to: group = "group:<id|ten>" trong cac group anh cho doc; nguoi trong danh ba = "" (doan theo so ghi).
pub fn target(name: &str, owner: &str) -> Result<(String, bool)> {
    let m = load_out(name)?;
    if let Some(g) = m.to_contact.trim().strip_prefix("group:") {
        let cfg = crate::config::Config::load()?;
        let g = g.trim();
        let gl = g.to_lowercase();
        let hit = cfg.groups_allowed.iter().find(|x| x.id == g).or_else(|| cfg.groups_allowed.iter().find(|x| x.name.to_lowercase() == gl)).or_else(|| {
            let v: Vec<_> = cfg.groups_allowed.iter().filter(|x| x.name.to_lowercase().contains(&gl)).collect();
            (v.len() == 1).then(|| v[0])
        });
        return match hit {
            Some(x) => Ok((x.id.clone(), true)),
            None => bail!("không xác định được group \"{g}\" của tin này"),
        };
    }
    if !m.to_contact.is_empty() {
        return Ok((String::new(), false));
    }
    Ok(match crate::daemon::reply_group(&m.reply_to) {
        Some(g) => (g, true),
        None => (owner.to_string(), false),
    })
}

fn load_out(name: &str) -> Result<inbox::OutMsg> {
    let b = base_name(name);
    let path = paths::outbox_sent().join(format!("{b}.json"));
    let raw = match std::fs::read(&path) {
        Ok(x) => x,
        Err(_) => bail!("không thấy file outbox\\sent\\{b}.json (tin bị lỗi hoặc đã huỷ thì không có gì để thu hồi)"),
    };
    Ok(serde_json::from_slice(&raw)?)
}

/// Tim cac tin (msgId, cliMsgId) cua 1 file outbox\sent trong chat `thread` (anh, hoac group).
/// Chi nhan tin chinh nick bot gui (so ghi self_sent chi co tin uidFrom = bot).
/// `claimed`: msgId da gan cho file khac trong cung lan (tranh trung).
pub fn resolve(name: &str, thread: &str, is_group: bool, ledger: &[SelfMsg], claimed: &mut HashSet<String>) -> Result<Vec<SelfMsg>> {
    let b = base_name(name);
    let m = load_out(name)?;
    let owner = crate::config::Config::load().ok().and_then(|c| c.owner_uid).unwrap_or_default();
    // tin send-to cho nguoi trong danh ba: thread = "" -> bat ky chat 1-1 nao khong phai voi anh
    let mine = |x: &&SelfMsg| {
        x.is_group == is_group && !claimed.contains(&x.msg_id) && if thread.is_empty() { x.to != owner } else { x.to == thread }
    };
    // 1) co ghi cliMsgId luc gui: chinh xac
    let cli = sent_ids_for(&b);
    if !cli.is_empty() {
        let mut out = vec![];
        for c in &cli {
            match ledger.iter().filter(mine).find(|x| &x.cli_msg_id == c) {
                Some(x) => out.push(x.clone()),
                None => bail!("Zalo chưa báo lại mã của tin {c} (chưa đồng bộ, thử lại sau ít giây)"),
            }
        }
        for x in &out {
            claimed.insert(x.msg_id.clone());
        }
        return Ok(out);
    }
    // 2a) tin send-to gui truoc khi ghi ma: tin dau tien dung loai trong 3 phut sau luc xep gui
    if !m.to_contact.is_empty() {
        let t0 = created_ms(&b).unwrap_or(0);
        let voice = m.kind == "voice";
        let hit = ledger
            .iter()
            .filter(mine)
            .filter(|x| x.ts >= t0 - 5_000 && x.ts <= t0 + 180_000)
            .filter(|x| if voice { x.msg_type == "chat.voice" } else { x.msg_type != "chat.voice" && x.msg_type != "share.file" })
            .min_by_key(|x| x.ts);
        return match hit {
            Some(x) => {
                claimed.insert(x.msg_id.clone());
                Ok(vec![x.clone()])
            }
            None => bail!("không tìm lại được mã Zalo của tin này trong sổ ghi"),
        };
    }
    // 2) tin cu: doi noi dung, tin som nhat sau luc tao file (cho lech gio 2 phut)
    let since = created_ms(&b).unwrap_or(0) - 120_000;
    let mut out = vec![];
    for (is_file, want) in expected(&m)? {
        let w = want.trim();
        let hit = ledger
            .iter()
            .filter(mine)
            .filter(|x| x.ts >= since && !out.iter().any(|o: &SelfMsg| o.msg_id == x.msg_id))
            .filter(|x| if is_file { x.msg_type == "share.file" && x.text == w } else { x.msg_type != "share.file" && x.text.trim() == w })
            .min_by_key(|x| x.ts);
        match hit {
            Some(x) => out.push(x.clone()),
            None => bail!(
                "không tìm lại được mã Zalo của {} \"{}\" (tin quá cũ, Zalo không gửi lại khi kết nối)",
                if is_file { "file" } else { "tin" },
                w.chars().take(40).collect::<String>()
            ),
        }
    }
    for x in &out {
        claimed.insert(x.msg_id.clone());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_and_time() {
        assert_eq!(base_name("FAILED-20261213-171329-037-7916.json"), "20261213-171329-037-7916");
        assert_eq!(base_name(r"D:\x\outbox\sent\20261213-171329-037-7916.json"), "20261213-171329-037-7916");
        let t = created_ms("20261213-171329-037-7916").unwrap();
        assert_eq!(t % 1000, 37);
    }

    #[test]
    fn self_msg_text_and_file() {
        let t = serde_json::json!({"msgId": "111", "cliMsgId": "222", "idTo": "9", "msgType": "webchat", "ts": "1765620000000", "content": "chào anh", "uidFrom": "0"});
        let r = self_msg(&t, false);
        assert_eq!((r.msg_id.as_str(), r.cli_msg_id.as_str(), r.to.as_str(), r.text.as_str()), ("111", "222", "9", "chào anh"));
        let f = serde_json::json!({"msgId": 5, "cliMsgId": 6, "idTo": "9", "msgType": "share.file", "ts": "1", "content": {"title": "a.pdf", "href": "http://x"}});
        let r = self_msg(&f, false);
        assert_eq!((r.msg_id.as_str(), r.text.as_str()), ("5", "a.pdf"));
    }
}
