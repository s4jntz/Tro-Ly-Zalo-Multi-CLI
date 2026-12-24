//! Nghe tin Zalo qua websocket (port zca-js `apis/listen.ts`).
//! Khung nhi phan: [version u8][cmd u16 LE][subCmd u8] + JSON.
//! cmd 1/sub 1 co "key" = cipher key; 501/551 = tin rieng; 521 = tin group; ping = cmd 2/sub 1.

use std::{sync::Arc, time::Duration};

use anyhow::{anyhow, Result};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::{client::IntoClientRequest, http::HeaderValue, Message};

use super::{crypto, session::Session};

#[derive(Debug, Clone)]
pub struct ZMsg {
    pub msg_id: String,
    pub from_uid: String,
    pub from_name: String,
    /// thread: uid nguoi gui (tin rieng) hoac id group
    pub thread_id: String,
    pub is_group: bool,
    pub content: Value,
    pub ts_ms: i64,
    /// tag trong group: (uid, vi tri, do dai) theo don vi UTF-16 nhu Zalo Web
    pub mentions: Vec<(String, usize, usize)>,
    /// tin goc tu Zalo (msgId, cliMsgId, msgType, ts, ttl...) de trich dan / tha reaction
    pub raw: Value,
    /// tin cu Zalo gui lai khi ket noi (cmd 510): chi de luu, khong xu ly nhu tin moi
    pub old: bool,
}

impl ZMsg {
    pub fn mentions_uid(&self, uid: &str) -> bool {
        !uid.is_empty() && self.mentions.iter().any(|(u, _, _)| u == uid)
    }
    /// Noi dung bo phan tag `uid` (vd "@DCB ")
    pub fn text_without_mention(&self, uid: &str) -> String {
        let Value::String(t) = &self.content else { return self.text() };
        let mut u16s: Vec<u16> = t.encode_utf16().collect();
        let mut ms: Vec<_> = self.mentions.iter().filter(|(u, _, _)| u == uid).collect();
        ms.sort_by(|a, b| b.1.cmp(&a.1));
        for (_, pos, len) in ms {
            if let Some(end) = pos.checked_add(*len).filter(|e| *e <= u16s.len()) {
                u16s.drain(*pos..end);
            }
        }
        String::from_utf16_lossy(&u16s).trim().to_string()
    }
}

/// Link anh ban goc tot nhat: params.rawUrl > params.hd > href (bo link thumbnail)
pub fn best_image_url(c: &Value) -> Option<String> {
    let params = match c.get("params") {
        Some(Value::String(s)) => serde_json::from_str::<Value>(s).unwrap_or(Value::Null),
        Some(v) => v.clone(),
        None => Value::Null,
    };
    let ok = |v: Option<&Value>| v.and_then(Value::as_str).map(str::trim).filter(|u| u.starts_with("http")).map(str::to_string);
    ok(params.get("rawUrl")).or_else(|| ok(params.get("hd"))).or_else(|| ok(c.get("oriUrl"))).or_else(|| ok(c.get("hdUrl"))).or_else(|| ok(c.get("href"))).or_else(|| ok(c.get("thumb")))
}

fn parse_mentions(m: &Value) -> Vec<(String, usize, usize)> {
    let v = match m.get("mentions") {
        Some(Value::String(s)) => serde_json::from_str::<Value>(s).unwrap_or(Value::Null),
        Some(v) => v.clone(),
        None => Value::Null,
    };
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| {
            let uid = match x.get("uid")? {
                Value::String(s) => s.clone(),
                o => o.to_string(),
            };
            Some((uid, x.get("pos")?.as_u64()? as usize, x.get("len")?.as_u64()? as usize))
        })
        .collect()
}

impl ZMsg {
    /// Tin dang tra loi (trich dan) tin khac: mo ta tin goc + link anh goc neu co
    /// Thong bao he thong cua Zalo trong khung chat (tao/den gio nhac hen, ghim, doi ten...):
    /// content la object co "action" dang "msginfo.*" — Zalo co khi gan uidFrom la anh, KHONG phai anh nhan
    pub fn is_system_notice(&self) -> bool {
        self.content.get("action").and_then(Value::as_str).is_some_and(|a| a.starts_with("msginfo."))
    }

    /// T142 A3: tin duoc trich dan dang co cau truc (loi NGUOI KHAC): da gop dong, doi dau boc, gioi han do dai
    pub fn quote(&self) -> Option<crate::inbox::Quoted> {
        let q = self.raw.get("quote").filter(|q| q.is_object())?;
        let who = q.get("fromD").and_then(Value::as_str).unwrap_or("").trim();
        let msg = q.get("msg").and_then(Value::as_str).unwrap_or("").trim();
        let attach = match q.get("attach") {
            Some(Value::String(s)) if !s.trim().is_empty() => serde_json::from_str::<Value>(s).unwrap_or(Value::Null),
            Some(v) => v.clone(),
            None => Value::Null,
        };
        let img = best_image_url(&attach);
        if msg.is_empty() && img.is_none() {
            return None;
        }
        Some(crate::inbox::Quoted::new(who, msg, img.as_deref().unwrap_or("")))
    }

    /// Dang chu 1 dong (cho tin khong ky: nguoi nha, bot khac — ca tin da la du lieu)
    pub fn quote_text(&self) -> Option<String> {
        let q = self.quote()?;
        let mut o = format!("[Anh đang trả lời tin của {}]", if q.from.is_empty() { "ai đó" } else { &q.from });
        if !q.text.is_empty() {
            o.push_str(&format!(" \"{}\"", q.text));
        }
        if !q.image.is_empty() {
            o.push_str(&format!(" [Ảnh gốc] {}", q.image));
        }
        Some(o)
    }

    /// Tin sticker: (id, cate, type). Zalo gui content {id, catId, type} (t115, anh 19/12)
    pub fn sticker_ids(&self) -> Option<(i64, i64, i64)> {
        if self.raw.get("msgType").and_then(Value::as_str) != Some("chat.sticker") {
            return None;
        }
        let n = |k: &str| self.content.get(k).and_then(|v| v.as_i64().or_else(|| v.as_str().and_then(|s| s.parse().ok())));
        Some((n("id")?, n("catId").or_else(|| n("cateId")).unwrap_or(0), n("type").unwrap_or(0)))
    }

    /// "[sticker] id=.. cate=.. type=.. (ten) [Ảnh gốc] <link anh tinh> (động: <webp>)" — link lay tu chi tiet sticker
    /// DCB hoi Zalo luc nhan tin (daemon gan vao content._detail); khong co thi chi ghi id
    fn sticker_text(&self) -> Option<String> {
        let (id, cate, ty) = self.sticker_ids()?;
        let mut o = format!("[sticker] id={id} cate={cate} type={ty}");
        let d = self.content.get("_detail").cloned().unwrap_or(Value::Null);
        let g = |k: &str| d.get(k).and_then(Value::as_str).map(str::trim).filter(|v| !v.is_empty()).map(str::to_string);
        if let Some(t) = g("text") {
            o.push_str(&format!(" ({t})"));
        }
        let still = g("stickerUrl").or_else(|| g("uri")).filter(|u| u.starts_with("http"));
        let webp = g("stickerWebpUrl").filter(|u| u.starts_with("http"));
        let sprite = g("stickerSpriteUrl").filter(|u| u.starts_with("http"));
        match (still, webp.clone().or(sprite.clone())) {
            (Some(u), _) => {
                o.push_str(&format!(" [Ảnh gốc] {u}"));
                if let Some(w) = webp.or(sprite) {
                    o.push_str(&format!(" (động: {w})"));
                }
            }
            (None, Some(w)) => o.push_str(&format!(" [Ảnh gốc] {w}")),
            (None, None) => o.push_str(" (chưa lấy được ảnh sticker)"),
        }
        Some(o)
    }

    /// Tin anh (anh thuong hoac anh gui dang file): (link ban lon nhat, ten file neu co, chu thich)
    pub fn image_source(&self) -> Option<(String, String, String)> {
        let ty = self.raw.get("msgType").and_then(Value::as_str).unwrap_or("");
        let title = self.content.get("title").and_then(Value::as_str).unwrap_or("").trim().to_string();
        if ty == "chat.photo" {
            return best_image_url(&self.content).map(|u| (u, String::new(), title));
        }
        if ty == "share.file" {
            let href = self.content.get("href").and_then(Value::as_str).unwrap_or("").trim();
            let ext = title.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
            if href.starts_with("http") && title.contains('.') && ["jpg", "jpeg", "png", "webp", "heic", "bmp"].contains(&ext.as_str()) {
                return Some((href.to_string(), title, String::new()));
            }
        }
        None
    }

    /// Tin video (quay/gửi video trong Zalo, hoặc gửi file đuôi video): (link, thời lượng giây nếu biết)
    pub fn video_source(&self) -> Option<(String, f64)> {
        let ty = self.raw.get("msgType").and_then(Value::as_str).unwrap_or("");
        let href = self.content.get("href").and_then(Value::as_str).unwrap_or("").trim();
        if !href.starts_with("http") {
            return None;
        }
        let params = match self.content.get("params") {
            Some(Value::String(s)) => serde_json::from_str::<Value>(s).unwrap_or(Value::Null),
            Some(v) => v.clone(),
            None => Value::Null,
        };
        let title = self.content.get("title").and_then(Value::as_str).unwrap_or("").to_ascii_lowercase();
        let ext = title.rsplit_once('.').map(|(_, e)| e.to_string()).unwrap_or_default();
        let is_video = ty.contains("video") || (ty == "share.file" && ["mp4", "mov", "webm", "mkv", "m4v", "avi", "3gp"].contains(&ext.as_str()));
        if !is_video {
            return None;
        }
        let ms = params.get("duration").and_then(|d| d.as_f64().or_else(|| d.as_str().and_then(|s| s.parse().ok()))).unwrap_or(0.0);
        Some((href.to_string(), ms / 1000.0))
    }

    /// Tin thoai: tra link file am thanh
    pub fn voice_url(&self) -> Option<String> {
        let is_voice = self.raw.get("msgType").and_then(Value::as_str) == Some("chat.voice");
        let href = self.content.get("href").and_then(Value::as_str)?;
        // Zalo chi chuyen thoai duoc tu file .aac trong params.m4a (link href tra loi 212)
        let params = match self.content.get("params") {
            Some(Value::String(s)) => serde_json::from_str::<Value>(s).unwrap_or(Value::Null),
            Some(v) => v.clone(),
            None => Value::Null,
        };
        if is_voice {
            if let Some(m) = params.get("m4a").and_then(Value::as_str).filter(|m| !m.is_empty()) {
                return Some(m.to_string());
            }
        }
        let audio = [".m4a", ".aac", ".amr", ".mp3", ".ogg", ".opus"].iter().any(|e| href.split('?').next().unwrap_or("").to_ascii_lowercase().ends_with(e));
        (is_voice || audio).then(|| href.to_string())
    }

    /// Noi dung dang chu (tin anh/file/voice -> mo ta ngan)
    pub fn text(&self) -> String {
        if self.raw.get("msgType").and_then(Value::as_str) == Some("chat.photo") {
            if let Some(u) = best_image_url(&self.content) {
                let cap = self.content.get("title").and_then(Value::as_str).unwrap_or("").trim();
                return if cap.is_empty() { format!("[Ảnh] {u}") } else { format!("[Ảnh] {u}\nChú thích: {cap}") };
            }
        }
        if let Some((u, secs)) = self.video_source() {
            let cap = self.content.get("title").and_then(Value::as_str).unwrap_or("").trim();
            let dur = if secs > 0.0 { format!(" {:.0}s", secs) } else { String::new() };
            // T142 A4: chi in lenh goi y khi link la file tren CDN Zalo, https, chi ky tu an toan (khong chen lenh duoc)
            let mut o = if crate::netsafe::zalo_cdn_url(&u) {
                format!("[Video{dur}] {u}\n(xem thật: agentbot.exe video-frames --url \"{u}\")")
            } else {
                format!("[Video{dur}] {} (link lạ, không phải CDN Zalo: không có lệnh xem tự động)", crate::inbox::flat(&u).chars().take(300).collect::<String>())
            };
            if !cap.is_empty() {
                o.push_str(&format!("\nChú thích: {cap}"));
            }
            return o;
        }
        if let Some(st) = self.sticker_text() {
            return st;
        }
        let ty = self.raw.get("msgType").and_then(Value::as_str).unwrap_or("");
        if ty == "chat.gif" {
            if let Some(u) = self.content.get("href").and_then(Value::as_str).filter(|u| u.starts_with("http")) {
                return format!("[gif] [Ảnh gốc] {u}");
            }
        }
        match &self.content {
            Value::String(s) => s.clone(),
            Value::Object(o) => {
                let title = o.get("title").and_then(Value::as_str).unwrap_or("");
                let href = o.get("href").and_then(Value::as_str).unwrap_or("");
                if !title.is_empty() && !href.is_empty() {
                    format!("{title} {href}")
                } else if !href.is_empty() {
                    format!("[tệp/ảnh] {href}")
                } else if !title.is_empty() {
                    title.to_string()
                } else {
                    if ty.is_empty() { "[nội dung không phải chữ]".into() } else { format!("[nội dung không phải chữ: {ty}]") }
                }
            }
            other => other.to_string(),
        }
    }
}

#[derive(Debug)]
pub enum Event {
    Connected,
    Msg(ZMsg),
    Closed { code: u16, reason: String },
}

fn header(data: &[u8]) -> Option<(u8, u16, u8)> {
    (data.len() >= 4).then(|| (data[0], u16::from_le_bytes([data[1], data[2]]), data[3]))
}

/// Kenh gui frame vao websocket dang mo (de xin them lich su tin)
static WS_OUT: std::sync::Mutex<Option<mpsc::UnboundedSender<Vec<u8>>>> = std::sync::Mutex::new(None);

/// Xin Zalo gui lai tin rieng cu (cmd 510), `last_id` = moc phan trang (None = trang dau)
pub fn request_old(last_id: Option<&str>) -> bool {
    let f = frame(1, 510, 1, &json!({"first": true, "lastId": last_id, "preIds": []}));
    WS_OUT.lock().ok().and_then(|g| g.as_ref().map(|t| t.send(f).is_ok())).unwrap_or(false)
}

fn frame(version: u8, cmd: u16, sub: u8, data: &Value) -> Vec<u8> {
    let mut v = vec![version];
    v.extend_from_slice(&cmd.to_le_bytes());
    v.push(sub);
    v.extend_from_slice(serde_json::to_string(data).unwrap_or_default().as_bytes());
    v
}

fn s(v: &Value, k: &str) -> String {
    match v.get(k) {
        Some(Value::String(x)) => x.clone(),
        Some(Value::Null) | None => String::new(),
        Some(o) => o.to_string(),
    }
}

fn zlog(line: &str) {
    crate::paths::log_line("zalo.log", line);
}

fn to_msgs(self_uid: &str, list: &Value, is_group: bool) -> Vec<ZMsg> {
    let mut out = vec![];
    for m in list.as_array().into_iter().flatten() {
        let mut content = m.get("content").cloned().unwrap_or(Value::Null);
        crate::inbox::redact_value(&mut content);
        if content.get("deleteMsg").is_some() {
            continue; // thu hoi tin
        }
        let from = s(m, "uidFrom");
        if from == "0" || from == self_uid {
            crate::unsend::record_self(m, is_group);
            crate::botdetect::note_self(&s(m, "idTo"), s(m, "ts").parse().unwrap_or(0));
            zlog(&format!("bỏ qua tin do chính nick bot gửi (uidFrom={from}, idTo={})", s(m, "idTo")));
            continue; // tin cua chinh bot
        }
        let thread = if is_group { s(m, "idTo") } else { from.clone() };
        // tin khong phai chu: ghi loai tin + ten truong (khong ghi gia tri) de lan sau do duoc (t115)
        if !content.is_string() {
            let keys = content.as_object().map(|o| o.keys().cloned().collect::<Vec<_>>().join(",")).unwrap_or_default();
            let ids = if s(m, "msgType") == "chat.sticker" { format!(" id={} catId={} type={}", content.get("id").map(|v| v.to_string()).unwrap_or_default(), content.get("catId").map(|v| v.to_string()).unwrap_or_default(), content.get("type").map(|v| v.to_string()).unwrap_or_default()) } else { String::new() };
            zlog(&format!("tin không phải chữ: msgType={} trường=[{keys}]{ids} (msgId {})", s(m, "msgType"), s(m, "msgId")));
        }
        let mut m = m.clone();
        crate::inbox::redact_value(&mut m);
        let m = &m;
        out.push(ZMsg {
            msg_id: s(m, "msgId"),
            from_uid: from,
            from_name: s(m, "dName"),
            thread_id: thread,
            is_group,
            mentions: parse_mentions(m),
            raw: m.clone(),
            old: false,
            content,
            ts_ms: s(m, "ts").parse().unwrap_or_else(|_| chrono::Local::now().timestamp_millis()),
        });
    }
    out
}

/// Ket noi va nghe cho toi khi dong. `endpoint`: chi so trong zpw_ws (xoay vong khi loi).
pub async fn run(session: Arc<Session>, endpoint: usize, tx: mpsc::Sender<Event>) -> Result<()> {
    let base = session.ws_urls.get(endpoint % session.ws_urls.len()).ok_or_else(|| anyhow!("không có ws url"))?;
    let u = session.url(base, &[("t", chrono::Local::now().timestamp_millis().to_string())])?;
    let mut req = u.as_str().into_client_request()?;
    let h = req.headers_mut();
    h.insert("origin", HeaderValue::from_static("https://chat.zalo.me"));
    h.insert("user-agent", HeaderValue::from_str(&session.user_agent)?);
    h.insert("cookie", HeaderValue::from_str(&session.cookie_header())?);
    h.insert("accept-language", HeaderValue::from_static("en-US,en;q=0.9"));
    h.insert("cache-control", HeaderValue::from_static("no-cache"));
    h.insert("pragma", HeaderValue::from_static("no-cache"));

    zlog(&format!("websocket: đang kết nối endpoint #{endpoint}"));
    let (ws, _) = match tokio::time::timeout(Duration::from_secs(20), tokio_tungstenite::connect_async(req)).await {
        Ok(Ok(x)) => x,
        Ok(Err(e)) => {
            zlog(&format!("websocket: kết nối lỗi: {e}"));
            return Err(e.into());
        }
        Err(_) => {
            zlog("websocket: kết nối quá 20 giây");
            anyhow::bail!("websocket kết nối quá thời gian");
        }
    };
    zlog("websocket: đã kết nối, chờ khoá giải mã");
    let (mut sink, mut stream) = ws.split();
    let _ = tx.send(Event::Connected).await;

    let ping_ms = session.settings.pointer("/features/socket/ping_interval").and_then(Value::as_u64).filter(|v| *v >= 5_000).unwrap_or(180_000);
    let mut ping = tokio::time::interval(Duration::from_millis(ping_ms));
    ping.tick().await;
    let mut cipher_key: Option<String> = None;
    let (out_tx, mut out_rx) = mpsc::unbounded_channel::<Vec<u8>>();
    if let Ok(mut g) = WS_OUT.lock() { *g = Some(out_tx); }

    loop {
        tokio::select! {
            Some(f) = out_rx.recv(), if cipher_key.is_some() => {
                let _ = sink.send(Message::Binary(f)).await;
            }
            _ = ping.tick(), if cipher_key.is_some() => {
                let f = frame(1, 2, 1, &json!({"eventId": chrono::Local::now().timestamp_millis()}));
                if sink.send(Message::Binary(f)).await.is_err() {
                    let _ = tx.send(Event::Closed { code: 1006, reason: "ping lỗi".into() }).await;
                    return Ok(());
                }
            }
            m = stream.next() => {
                let Some(m) = m else {
                    let _ = tx.send(Event::Closed { code: 1006, reason: "mất kết nối".into() }).await;
                    return Ok(());
                };
                let m = match m {
                    Ok(m) => m,
                    Err(e) => {
                        let _ = tx.send(Event::Closed { code: 1006, reason: e.to_string() }).await;
                        return Ok(());
                    }
                };
                match m {
                    Message::Binary(data) => {
                        let Some((ver, cmd, sub)) = header(&data) else { continue };
                        if data.len() <= 4 { continue; }
                        let Ok(parsed) = serde_json::from_slice::<Value>(&data[4..]) else { continue };
                        if ver == 1 && cmd == 1 && sub == 1 {
                            if let Some(k) = parsed.get("key").and_then(Value::as_str) {
                                cipher_key = Some(k.to_string());
                                zlog("websocket: đã nhận khoá giải mã, đang nghe tin");
                                // xin lai tin rieng gan day (de khong mat tin nguoi khac nhan luc bot tat/khoi dong lai)
                                let req = frame(1, 510, 1, &serde_json::json!({"first": true, "lastId": null, "preIds": []}));
                                let _ = sink.send(Message::Binary(req)).await;
                            }
                            continue;
                        }
                        // file da tai len xong (cho lenh gui file)
                        if (ver, cmd, sub) == (1, 601, 0) {
                            if let Ok(d) = crypto::decode_event_data(&parsed, cipher_key.as_deref()) {
                                for c in d.pointer("/data/controls").and_then(Value::as_array).into_iter().flatten() {
                                    let ct = &c["content"];
                                    if ct["act_type"].as_str() == Some("file_done") {
                                        let id = match &ct["fileId"] { Value::String(s) => s.clone(), v => v.to_string() };
                                        if let Some(u) = ct.pointer("/data/url").and_then(Value::as_str) {
                                            super::api::record_upload(&id, u);
                                        }
                                    } else if ct["act_type"].as_str() == Some("voice_aac_success") {
                                        let id = match &ct["fileId"] { Value::String(s) => s.clone(), v => v.to_string() };
                                        let data = match &ct["data"] {
                                            Value::String(s) => serde_json::from_str(s).unwrap_or(Value::Null),
                                            v => v.clone(),
                                        };
                                        let urls: Vec<&str> = data.as_object().into_iter().flat_map(|o| o.values()).filter_map(Value::as_str).filter(|u| u.starts_with("http")).collect();
                                        if let Some(u) = urls.iter().find(|u| u.contains(".aac") || u.contains(".m4a")).or(urls.first()) {
                                            super::api::record_upload(&id, u);
                                        }
                                    } else if ct["act_type"].as_str() == Some("voice2text") && ct["act"].as_str() == Some("convert_finish") {
                                        let data = match &ct["data"] {
                                            Value::String(s) => serde_json::from_str(s).unwrap_or(Value::Null),
                                            v => v.clone(),
                                        };
                                        super::api::record_v2t(&data);
                                    }
                                }
                            }
                            continue;
                        }
                        let kind = match (ver, cmd, sub) {
                            (1, 501 | 551, 0) | (1, 510, 1) => Some(false),
                            (1, 521, 0) => Some(true),
                            _ => None,
                        };
                        let old = cmd == 510;
                        if !(ver == 1 && cmd == 2) {
                            zlog(&format!("frame ver={ver} cmd={cmd} sub={sub} ({} byte)", data.len()));
                        }
                        let Some(is_group) = kind else { continue };
                        match crypto::decode_event_data(&parsed, cipher_key.as_deref()) {
                            Ok(d) => {
                                let list = if is_group { d.pointer("/data/groupMsgs") } else { d.pointer("/data/msgs") };
                                zlog(&format!("cmd {cmd}: {} tin", list.and_then(Value::as_array).map(|a| a.len()).unwrap_or(0)));
                                if cmd == 510 {
                                    let keys: Vec<String> = d.get("data").and_then(Value::as_object).map(|o| o.iter().filter(|(k, _)| k.as_str() != "msgs").map(|(k, v)| format!("{k}={}", v.to_string().chars().take(40).collect::<String>())).collect()).unwrap_or_default();
                                    zlog(&format!("cmd 510 thêm: {}", keys.join(" ")));
                                }
                                for mut z in to_msgs(&session.uid, list.unwrap_or(&Value::Null), is_group) {
                                    z.old = old;
                                    if tx.send(Event::Msg(z)).await.is_err() { return Ok(()); }
                                }
                            }
                            Err(e) => crate::paths::log_line("zalo.log", &format!("giải mã event lỗi cmd {cmd}: {e}")),
                        }
                    }
                    Message::Close(f) => {
                        let (code, reason) = f.map(|f| (u16::from(f.code), f.reason.to_string())).unwrap_or((1000, String::new()));
                        zlog(&format!("websocket: bị đóng {code} {reason}"));
                        let _ = tx.send(Event::Closed { code, reason }).await;
                        return Ok(());
                    }
                    Message::Ping(p) => { let _ = sink.send(Message::Pong(p)).await; }
                    _ => {}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn test_msg() -> ZMsg {
        ZMsg { msg_id: "1".into(), from_uid: "42".into(), from_name: "Anh".into(), thread_id: "42".into(), is_group: false, content: serde_json::json!(""), ts_ms: 0, mentions: vec![], raw: serde_json::json!({}), old: false }
    }
    #[test]
    fn video_msg_text() {
        let z = ZMsg {
            content: serde_json::json!({"href": "https://video-stal-26.dlmd.me/no/abc", "params": "{\"duration\":12500}", "title": ""}),
            raw: serde_json::json!({"msgType": "chat.video.msg"}),
            ..test_msg()
        };
        let t = z.text();
        assert!(t.starts_with("[Video 12s] https://video-stal-26.dlmd.me/no/abc"), "{t}");
        assert!(t.contains("video-frames --url"));
        let f = ZMsg { content: serde_json::json!({"href": "https://f.zdn.vn/x", "title": "Cong vien.MP4"}), raw: serde_json::json!({"msgType": "share.file"}), ..test_msg() };
        assert!(f.text().starts_with("[Video] https://f.zdn.vn/x"));
        let d = ZMsg { content: serde_json::json!({"href": "https://f.zdn.vn/x", "title": "bao-cao.pdf"}), raw: serde_json::json!({"msgType": "share.file"}), ..test_msg() };
        assert!(!d.text().contains("[Video"));
        // T142 A4: link la / chen lenh -> khong in lenh goi y
        for h in ["https://evil.example/v.mp4", "https://video.dlmd.me/a\" & calc & \"", "http://video.dlmd.me/a", "https://video.dlmd.me/a$(id)"] {
            let e = ZMsg { content: serde_json::json!({"href": h, "params": "{}", "title": ""}), raw: serde_json::json!({"msgType": "chat.video.msg"}), ..test_msg() };
            let t = e.text();
            assert!(t.starts_with("[Video]") && !t.contains("video-frames") && !t.contains('\n'), "{h} -> {t}");
        }
    }

    #[test]
    fn header_roundtrip() {
        let f = frame(1, 521, 0, &json!({"a": 1}));
        assert_eq!(header(&f), Some((1, 521, 0)));
        assert_eq!(&f[4..], br#"{"a":1}"#);
    }
    #[test]
    fn msgs_skip_self_and_undo() {
        let list = json!([
            {"msgId":"1","uidFrom":"0","idTo":"9","dName":"bot","content":"x","ts":"5"},
            {"msgId":"2","uidFrom":"42","idTo":"0","dName":"Anh","content":"hello","ts":"6"},
            {"msgId":"3","uidFrom":"42","idTo":"0","dName":"Anh","content":{"deleteMsg":1},"ts":"7"}
        ]);
        let v = to_msgs("777", &list, false);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].from_uid, "42");
        assert_eq!(v[0].text(), "hello");
        assert_eq!(v[0].thread_id, "42");
    }
}

#[cfg(test)]
mod voice_tests {
    use super::*;
    #[test]
    fn voice_url_prefers_aac_from_params() {
        let z = ZMsg {
            msg_id: "1".into(), from_uid: "42".into(), from_name: "Anh".into(), thread_id: "42".into(), is_group: false,
            content: serde_json::json!({"href": "https://voice-aac-dl.zdn.vn/1/abc", "params": "{\"m4a\":\"https:\\/\\/voice-aac-dl.zdn.vn\\/1\\/abcdef.aac\",\"duration\":2496}"}),
            ts_ms: 0, mentions: vec![], raw: serde_json::json!({"msgType": "chat.voice"}), old: false,
        };
        assert_eq!(z.voice_url().as_deref(), Some("https://voice-aac-dl.zdn.vn/1/abcdef.aac"));
        let t = ZMsg { content: serde_json::json!("xin chao"), raw: serde_json::json!({"msgType": "webchat"}), ..z.clone() };
        assert_eq!(t.voice_url(), None);
    }
    #[test]
    fn system_notice_detected() {
        let base = ZMsg {
            msg_id: "1".into(),
            from_uid: "8764".into(),
            from_name: "Anh".into(),
            thread_id: "8764".into(),
            is_group: false,
            content: serde_json::json!({"title": "Lê Văn C tạo nhắc hẹn mới X - 18:15.", "action": "msginfo.actionlist", "params": "{}"}),
            ts_ms: 0,
            mentions: vec![],
            raw: Value::Null,
            old: false,
        };
        assert!(base.is_system_notice());
        assert!(!ZMsg { content: serde_json::json!("ok anh"), ..base.clone() }.is_system_notice());
        assert!(!ZMsg { content: serde_json::json!({"title": "a.pdf", "href": "http://x"}), ..base }.is_system_notice());
    }

    #[test]
    fn photo_and_quote_links() {
        let base = ZMsg {
            msg_id: "1".into(), from_uid: "42".into(), from_name: "Anh".into(), thread_id: "42".into(), is_group: false,
            content: serde_json::json!({"href": "https://p.zdn.vn/a.jpg", "thumb": "https://p.zdn.vn/t.jpg", "title": "", "params": "{\"hd\":\"https://p.zdn.vn/hd.jpg\",\"width\":1080}"}),
            ts_ms: 0, mentions: vec![], raw: serde_json::json!({"msgType": "chat.photo"}), old: false,
        };
        assert_eq!(base.text(), "[Ảnh] https://p.zdn.vn/hd.jpg");
        let cap = ZMsg { content: serde_json::json!({"href": "https://p.zdn.vn/a.jpg", "title": "bài 3"}), ..base.clone() };
        assert_eq!(cap.text(), "[Ảnh] https://p.zdn.vn/a.jpg\nChú thích: bài 3");
        let q = ZMsg {
            content: serde_json::json!("giải bài này"),
            raw: serde_json::json!({"msgType": "webchat", "quote": {"fromD": "Anh", "msg": "", "attach": "{\"href\":\"https://p.zdn.vn/q.jpg\",\"thumb\":\"https://p.zdn.vn/qt.jpg\"}"}}),
            ..base.clone()
        };
        assert_eq!(q.quote_text().as_deref(), Some("[Anh đang trả lời tin của Anh] [Ảnh gốc] https://p.zdn.vn/q.jpg"));
        assert_eq!(ZMsg { raw: serde_json::json!({"msgType": "webchat"}), ..q }.quote_text(), None);
    }
}
