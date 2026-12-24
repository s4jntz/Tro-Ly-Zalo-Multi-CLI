//! Cac API Zalo AgentBot dung (port zca-js): gui tin rieng, danh sach group, thong tin group, nhac hen.
//! Gui vao group CHI dung de tra loi khi duoc tag (anh tag -> tra loi anh; nguoi khac tag -> tu choi lich su).

use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};

use super::{crypto, session::Session};

impl Session {
    /// handleZaloResponse: {error_code, data(ma hoa)} -> giai ma -> {error_code, data}
    async fn resolve(&self, res: reqwest::Response, encrypted: bool) -> Result<Value> {
        if !res.status().is_success() {
            bail!("Zalo trả HTTP {}", res.status());
        }
        let outer: Value = res.json().await.context("Zalo không trả JSON")?;
        let code = outer.get("error_code").and_then(Value::as_i64).unwrap_or(-1);
        if code != 0 {
            bail!("Zalo lỗi {code}: {}", outer.get("error_message").and_then(Value::as_str).unwrap_or(""));
        }
        let inner: Value = if encrypted {
            let d = outer.get("data").and_then(Value::as_str).ok_or_else(|| anyhow!("thiếu data"))?;
            serde_json::from_str(&crypto::decode_aes(&self.secret, d)?)?
        } else {
            outer
        };
        let code = inner.get("error_code").and_then(Value::as_i64).unwrap_or(0);
        if code != 0 {
            bail!("Zalo lỗi {code}: {}", inner.get("error_message").and_then(Value::as_str).unwrap_or(""));
        }
        Ok(inner.get("data").cloned().unwrap_or(Value::Null))
    }

    async fn post_params(&self, url: url::Url, params: &Value) -> Result<Value> {
        // nho cliMsgId cua tin vua gui (de sau nay thu hoi duoc)
        if let Some(c) = params.get("clientId") {
            let c = match c { Value::String(s) => s.clone(), o => o.to_string() };
            if let Ok(mut v) = CLIENT_IDS.lock() { v.push(c); }
        }
        let enc = crypto::encode_aes(&self.secret, &serde_json::to_string(params)?)?;
        let res = self.http.post(url).header("content-type", "application/x-www-form-urlencoded").form(&[("params", enc)]).send().await?;
        self.resolve(res, true).await
    }

    /// Bao "dang soan tin" (Zalo hien vai giay; goi lai de giu)
    pub async fn send_typing(&self, thread: &str, is_group: bool) -> Result<()> {
        let (u, p) = if is_group {
            (self.url(&format!("{}/api/group/typing", self.service("group")?), &[])?, json!({"grid": thread, "imei": self.imei}))
        } else {
            (self.url(&format!("{}/api/message/typing", self.service("chat")?), &[])?, json!({"toid": thread, "destType": 3, "imei": self.imei}))
        };
        let enc = crypto::encode_aes(&self.secret, &serde_json::to_string(&p)?)?;
        let res = self.http.post(u).header("content-type", "application/x-www-form-urlencoded").form(&[("params", enc)]).send().await?;
        self.resolve(res, true).await?;
        Ok(())
    }

    /// Ho so cua chinh nick bot (me-v2)
    pub async fn me(&self) -> Result<Value> {
        let u = self.url(&format!("{}/api/social/profile/me-v2", self.service("profile")?), &[])?;
        let d = self.resolve(self.http.get(u).send().await?, true).await?;
        Ok(d.get("profile").cloned().unwrap_or(d))
    }

    /// Doi ten hien thi Zalo cua nick bot; giu nguyen ngay sinh, gioi tinh, thong tin business
    pub async fn set_display_name(&self, name: &str) -> Result<()> {
        let me = self.me().await?;
        let gs = |k: &str| match me.get(k) { Some(Value::String(s)) => s.clone(), Some(Value::Null) | None => String::new(), Some(o) => o.to_string() };
        // sdob "dd/mm/yyyy" -> "yyyy-mm-dd"; khong co thi dung dob (giay)
        let sdob = gs("sdob");
        let dob = {
            let p: Vec<&str> = sdob.split('/').collect();
            if p.len() == 3 && p[2].len() == 4 {
                format!("{}-{:0>2}-{:0>2}", p[2], p[1], p[0])
            } else if let Some(sec) = me.get("dob").and_then(Value::as_i64).filter(|s| *s != 0) {
                chrono::DateTime::from_timestamp(sec, 0).map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_default()
            } else {
                String::new()
            }
        };
        anyhow::ensure!(!dob.is_empty(), "không đọc được ngày sinh hiện tại của nick bot (sdob=\"{sdob}\"), dừng để không ghi đè sai");
        let gender = me.get("gender").and_then(Value::as_i64).unwrap_or(0);
        let biz = me.get("bizPkg").cloned().unwrap_or(Value::Null);
        // nhu zca-js: truong khong co thi bo han (JSON.stringify bo undefined) -> tai khoan thuong gui "{}"
        let mut bo = serde_json::Map::new();
        for k in ["desc", "cate", "addr", "website", "email"] {
            if let Some(v) = biz.get(k).filter(|v| !v.is_null()) {
                bo.insert(k.into(), v.clone());
            }
        }
        let p = json!({
            "profile": serde_json::to_string(&json!({"name": name, "dob": dob, "gender": gender}))?,
            "biz": serde_json::to_string(&Value::Object(bo))?,
            "language": "vi",
        });
        let u = self.url(&format!("{}/api/social/profile/update", self.service("profile")?), &[])?;
        let enc = crypto::encode_aes(&self.secret, &serde_json::to_string(&p)?)?;
        let res = self.http.post(u).header("content-type", "application/x-www-form-urlencoded").form(&[("params", enc)]).send().await?;
        self.resolve(res, true).await?;
        Ok(())
    }

    /// Thu hoi 1 tin chinh nick bot da gui (nhu zca-js undo)
    pub async fn undo(&self, thread: &str, is_group: bool, msg_id: &str, cli_msg_id: &str) -> Result<()> {
        let num = |s: &str| s.parse::<i64>().map(|n| json!(n)).unwrap_or_else(|_| json!(s));
        let mut p = json!({"msgId": num(msg_id), "clientId": chrono::Local::now().timestamp_millis(), "cliMsgIdUndo": num(cli_msg_id)});
        let u = if is_group {
            p["grid"] = json!(thread);
            p["visibility"] = json!(0);
            p["imei"] = json!(self.imei);
            self.url(&format!("{}/api/group/undomsg", self.service("group")?), &[])?
        } else {
            p["toid"] = json!(thread);
            self.url(&format!("{}/api/message/undo", self.service("chat")?), &[])?
        };
        let enc = crypto::encode_aes(&self.secret, &serde_json::to_string(&p)?)?;
        let res = self.http.post(u).header("content-type", "application/x-www-form-urlencoded").form(&[("params", enc)]).send().await?;
        self.resolve(res, true).await?;
        Ok(())
    }

    /// Gui tin chu cho 1 nguoi (chat rieng). Tra msgId.
    pub async fn send_text(&self, to_uid: &str, text: &str) -> Result<String> {
        let mut u = self.url(&format!("{}/api/message", self.service("chat")?), &[("nretry", "0".into())])?;
        let path = format!("{}/sms", u.path());
        u.set_path(&path);
        let p = json!({
            "message": text,
            "clientId": chrono::Local::now().timestamp_millis(),
            "imei": self.imei,
            "ttl": 0,
            "toid": to_uid,
        });
        let d = self.post_params(u, &p).await?;
        Ok(d.get("msgId").map(|v| v.to_string()).unwrap_or_default())
    }

    /// Gui tin chu vao group, tuy chon tag 1 nguoi o dau tin (mention = (uid, do dai UTF-16 cua "@Ten")).
    pub async fn send_group(&self, grid: &str, text: &str, mention: Option<(&str, usize)>) -> Result<String> {
        let m: Vec<(String, usize, usize)> = mention.map(|(u, l)| vec![(u.to_string(), 0, l)]).unwrap_or_default();
        self.send_group_tags(grid, text, &m).await
    }

    /// Gui vao group, tag that nhieu nguoi: (uid, vi tri, do dai) tinh theo UTF-16
    pub async fn send_group_tags(&self, grid: &str, text: &str, tags: &[(String, usize, usize)]) -> Result<String> {
        let mut u = self.url(&format!("{}/api/group", self.service("group")?), &[("nretry", "0".into())])?;
        let mut p = json!({
            "message": text,
            "clientId": chrono::Local::now().timestamp_millis(),
            "ttl": 0,
            "visibility": 0,
            "grid": grid,
        });
        let path = if !tags.is_empty() {
            let mi: Vec<Value> = tags.iter().map(|(uid, pos, len)| json!({"pos": pos, "uid": uid, "len": len, "type": 0})).collect();
            p["mentionInfo"] = json!(serde_json::to_string(&mi)?);
            format!("{}/mention", u.path())
        } else {
            format!("{}/sendmsg", u.path())
        };
        u.set_path(&path);
        let d = self.post_params(u, &p).await?;
        Ok(d.get("msgId").map(|v| v.to_string()).unwrap_or_default())
    }

    /// Tra loi co trich dan 1 tin chu (raw = tin goc tu listener). Tin goc khong phai chu -> loi (de goi ham gui thuong).
    pub async fn send_quote(&self, thread: &str, is_group: bool, text: &str, raw: &Value, mention: Option<(&str, usize)>) -> Result<String> {
        let m: Vec<(String, usize, usize)> = mention.map(|(u, l)| vec![(u.to_string(), 0, l)]).unwrap_or_default();
        self.send_quote_tags(thread, is_group, text, raw, &m).await
    }

    pub async fn send_quote_tags(&self, thread: &str, is_group: bool, text: &str, raw: &Value, tags: &[(String, usize, usize)]) -> Result<String> {
        let qcontent = raw.get("content").and_then(Value::as_str).ok_or_else(|| anyhow!("tin gốc không phải tin chữ"))?;
        let gs = |k: &str| raw.get(k).map(|v| match v { Value::String(s) => s.clone(), o => o.to_string() }).unwrap_or_default();
        let qtype = match gs("msgType").as_str() {
            "chat.photo" => 32,
            "chat.sticker" => 36,
            "share.file" => 46,
            _ => 1,
        };
        let mut p = json!({
            "message": text,
            "clientId": chrono::Local::now().timestamp_millis(),
            "qmsgOwner": gs("uidFrom"),
            "qmsgId": gs("msgId"),
            "qmsgCliId": gs("cliMsgId"),
            "qmsgType": qtype,
            "qmsgTs": gs("ts"),
            "qmsg": qcontent,
            "qmsgTTL": raw.get("ttl").and_then(Value::as_i64).unwrap_or(0),
            "ttl": 0,
        });
        let base = if is_group {
            p["grid"] = json!(thread);
            p["visibility"] = json!(0);
            if !tags.is_empty() {
                let mi: Vec<Value> = tags.iter().map(|(uid, pos, len)| json!({"pos": pos, "uid": uid, "len": len, "type": 0})).collect();
                p["mentionInfo"] = json!(serde_json::to_string(&mi)?);
            }
            format!("{}/api/group/quote", self.service("group")?)
        } else {
            p["toid"] = json!(thread);
            p["imei"] = json!(self.imei);
            format!("{}/api/message/quote", self.service("chat")?)
        };
        let u = self.url(&base, &[("nretry", "0".into())])?;
        let d = self.post_params(u, &p).await?;
        Ok(d.get("msgId").map(|v| v.to_string()).unwrap_or_default())
    }

    /// Tha reaction vao 1 tin (raw = tin goc). icon: heart, like, haha, wow, cry, angry, ok, thanks, rose, pray, dislike
    pub async fn add_reaction(&self, thread: &str, is_group: bool, raw: &Value, icon: &str) -> Result<()> {
        let (r_icon, r_type) = match icon.trim().to_lowercase().as_str() {
            "heart" | "tim" | "❤" | "❤️" => ("/-heart", 5),
            "like" | "thich" | "👍" => ("/-strong", 3),
            "haha" | "cuoi" | "😆" => (":>", 0),
            "wow" | "😮" => (":o", 32),
            "cry" | "khoc" | "😢" => (":-((", 2),
            "angry" | "gian" | "😡" => (":-h", 20),
            "ok" | "👌" => ("/-ok", 68),
            "thanks" | "camon" => ("/-thanks", 70),
            "rose" | "hoa" | "🌹" => ("/-rose", 120),
            "pray" | "🙏" => ("_()_", 73),
            "dislike" | "👎" => ("/-weak", 4),
            o => bail!("reaction không hỗ trợ: {o} (dùng heart, like, haha, wow, cry, angry, ok, thanks, rose, pray, dislike)"),
        };
        let gs = |k: &str| raw.get(k).map(|v| match v { Value::String(s) => s.clone(), o => o.to_string() }).unwrap_or_default();
        let gid: i64 = gs("msgId").parse().context("thiếu msgId tin gốc")?;
        let cid: i64 = gs("cliMsgId").parse().context("thiếu cliMsgId tin gốc")?;
        let message = serde_json::to_string(&json!({"rMsg": [{"gMsgID": gid, "cMsgID": cid, "msgType": 1}], "rIcon": r_icon, "rType": r_type, "source": 6}))?;
        let mut p = json!({"react_list": [{"message": message, "clientId": chrono::Local::now().timestamp_millis()}]});
        let base = if is_group {
            p["grid"] = json!(thread);
            p["imei"] = json!(self.imei);
            format!("{}/api/group/reaction", self.service("reaction")?)
        } else {
            p["toid"] = json!(thread);
            format!("{}/api/message/reaction", self.service("reaction")?)
        };
        self.post_params(self.url(&base, &[])?, &p).await?;
        Ok(())
    }

    /// Goi y sticker theo tu khoa (id, theo thu tu Zalo goi y)
    pub async fn sticker_ids(&self, keyword: &str) -> Result<Vec<i64>> {
        let sticker = self.service("sticker")?;
        let enc = crypto::encode_aes(&self.secret, &serde_json::to_string(&json!({"keyword": keyword, "gif": 1, "guggy": 0, "imei": self.imei}))?)?;
        let u = self.url(&format!("{sticker}/api/message/sticker/suggest/stickers"), &[("params", enc)])?;
        let d = self.resolve(self.http.get(u).send().await?, true).await?;
        Ok(d.get("sugg_sticker").and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.get("sticker_id").and_then(Value::as_i64)).collect()).unwrap_or_default())
    }

    /// Chi tiet 1 sticker (id, cateId, type, link anh stickerUrl / stickerWebpUrl / stickerSpriteUrl...)
    pub async fn sticker_detail(&self, sid: i64) -> Result<Value> {
        let sticker = self.service("sticker")?;
        let enc = crypto::encode_aes(&self.secret, &serde_json::to_string(&json!({"sid": sid}))?)?;
        let u = self.url(&format!("{sticker}/api/message/sticker/sticker_detail"), &[("params", enc)])?;
        self.resolve(self.http.get(u).send().await?, true).await
    }

    /// Tim sticker theo tu khoa roi gui 1 cai (ngau nhien trong 5 goi y dau, de khong lap mai 1 sticker)
    pub async fn send_sticker(&self, thread: &str, is_group: bool, keyword: &str) -> Result<()> {
        let ids = self.sticker_ids(keyword).await?;
        if ids.is_empty() {
            bail!("không có sticker nào cho từ khoá \"{keyword}\"");
        }
        let n = ids.len().min(5);
        let sid = ids[(chrono::Local::now().timestamp_subsec_nanos() as usize / 1000) % n];
        self.send_sticker_id(thread, is_group, sid, None, None).await
    }

    /// Gui dung 1 sticker theo id (thieu cate / type thi hoi chi tiet sticker de lay)
    pub async fn send_sticker_id(&self, thread: &str, is_group: bool, sid: i64, cate: Option<i64>, ty: Option<i64>) -> Result<()> {
        let (cate, ty) = match (cate, ty) {
            (Some(c), Some(t)) => (json!(c), json!(t)),
            _ => {
                let det = self.sticker_detail(sid).await?;
                (cate.map(|c| json!(c)).or_else(|| det.get("cateId").cloned()).unwrap_or(json!(0)), ty.map(|t| json!(t)).or_else(|| det.get("type").cloned()).unwrap_or(json!(7)))
            }
        };
        let mut p = json!({
            "stickerId": sid,
            "cateId": cate,
            "type": ty,
            "clientId": chrono::Local::now().timestamp_millis(),
            "imei": self.imei,
            "zsource": 101,
        });
        let base = if is_group {
            p["grid"] = json!(thread);
            format!("{}/api/group/sticker", self.service("group")?)
        } else {
            p["toid"] = json!(thread);
            format!("{}/api/message/sticker", self.service("chat")?)
        };
        self.post_params(self.url(&base, &[("nretry", "0".into())])?, &p).await?;
        Ok(())
    }

    /// Gui 1 anh (jpg/png/webp) kem chu thich
    pub async fn send_image(&self, thread: &str, is_group: bool, path: &std::path::Path, caption: &str) -> Result<()> {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        if !["jpg", "jpeg", "png", "webp"].contains(&ext.as_str()) {
            bail!("chỉ gửi được ảnh jpg/png/webp");
        }
        let bytes = std::fs::read(path).with_context(|| format!("không đọc được {}", path.display()))?;
        let (w, h) = image::image_dimensions(path).context("không đọc được kích thước ảnh")?;
        let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("anh.jpg").to_string();
        let chunk = self.settings.pointer("/features/sharefile/chunk_size_file").and_then(Value::as_u64).filter(|c| *c > 0).unwrap_or(3_145_728) as usize;
        let max_mb = self.settings.pointer("/features/sharefile/max_size_share_file_v3").and_then(Value::as_u64).unwrap_or(100) as usize;
        if bytes.len() > max_mb * 1024 * 1024 {
            bail!("ảnh quá {max_mb}MB");
        }
        let total_chunk = bytes.len().div_ceil(chunk).max(1);
        let client_id = chrono::Local::now().timestamp_millis();
        let (kind, type_param) = if is_group { ("group", "11") } else { ("message", "2") };
        let file = self.service("file")?;
        let mut last = Value::Null;
        for i in 0..total_chunk {
            let mut p = json!({
                "totalChunk": total_chunk,
                "fileName": file_name,
                "clientId": client_id,
                "totalSize": bytes.len(),
                "imei": self.imei,
                "isE2EE": 0,
                "jxl": 0,
                "chunkId": i + 1,
            });
            if is_group { p["grid"] = json!(thread); } else { p["toid"] = json!(thread); }
            let enc = crypto::encode_aes(&self.secret, &serde_json::to_string(&p)?)?;
            let u = self.url(&format!("{file}/api/{kind}/photo_original/upload"), &[("type", type_param.into()), ("params", enc)])?;
            let part = reqwest::multipart::Part::bytes(bytes[i * chunk..((i + 1) * chunk).min(bytes.len())].to_vec())
                .file_name(file_name.clone())
                .mime_str("application/octet-stream")?;
            let form = reqwest::multipart::Form::new().part("chunkContent", part);
            last = self.resolve(self.http.post(u).multipart(form).send().await?, true).await?;
        }
        let gs = |k: &str| last.get(k).map(|v| match v { Value::String(s) => s.clone(), o => o.to_string() }).unwrap_or_default();
        if gs("photoId").is_empty() || gs("photoId") == "-1" {
            bail!("Zalo không nhận ảnh (tải lên thất bại)");
        }
        let mut p = json!({
            "photoId": gs("photoId"),
            "clientId": (client_id + 1).to_string(),
            "desc": caption,
            "width": w,
            "height": h,
            "rawUrl": gs("normalUrl"),
            "hdUrl": gs("hdUrl"),
            "thumbUrl": gs("thumbUrl"),
            "hdSize": bytes.len().to_string(),
            "zsource": -1,
            "ttl": 0,
            "jcp": "{\"convertible\":\"jxl\"}",
        });
        if is_group {
            p["grid"] = json!(thread);
            p["oriUrl"] = json!(gs("normalUrl"));
        } else {
            p["toid"] = json!(thread);
            p["normalUrl"] = json!(gs("normalUrl"));
        }
        let u = self.url(&format!("{file}/api/{kind}/photo_original/send"), &[("nretry", "0".into())])?;
        self.post_params(u, &p).await?;
        Ok(())
    }

    /// Gui file bat ky (pdf, xlsx, docx, zip…): tai len asyncfile -> cho websocket bao "file_done" (cmd 601) -> gui tin file
    /// Tai file len Zalo (asyncfile, chia chunk) va cho Zalo bao xong qua websocket.
    /// Tra (noi dung, fileId, link file, clientFileId).
    async fn upload_async(&self, thread: &str, is_group: bool, path: &std::path::Path) -> Result<(Vec<u8>, String, String, String)> {
        self.upload_to(thread, is_group, path, "asyncfile/upload").await
    }

    /// Chi tai am thanh len (khong gui tin) - de kiem tra duong tai tin thoai
    pub async fn voice_upload_only(&self, thread: &str, path: &std::path::Path) -> Result<String> {
        Ok(self.upload_to(thread, false, path, "voice/upload").await?.2)
    }

    /// `endpoint`: "asyncfile/upload" (file thuong, Zalo bao "file_done") hoac "voice/upload" (tin thoai, Zalo bao "voice_aac_success")
    async fn upload_to(&self, thread: &str, is_group: bool, path: &std::path::Path, endpoint: &str) -> Result<(Vec<u8>, String, String, String)> {
        let bytes = std::fs::read(path).with_context(|| format!("không đọc được {}", path.display()))?;
        if bytes.is_empty() {
            bail!("file rỗng");
        }
        let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file").to_string();
        let chunk = self.settings.pointer("/features/sharefile/chunk_size_file").and_then(Value::as_u64).filter(|c| *c > 0).unwrap_or(3_145_728) as usize;
        let max_mb = self.settings.pointer("/features/sharefile/max_size_share_file_v3").and_then(Value::as_u64).unwrap_or(100) as usize;
        if bytes.len() > max_mb * 1024 * 1024 {
            bail!("file quá {max_mb}MB (giới hạn của Zalo)");
        }
        let total_chunk = bytes.len().div_ceil(chunk).max(1);
        let client_id = chrono::Local::now().timestamp_millis();
        let (kind, type_param) = if is_group { ("group", "11") } else { ("message", "2") };
        let file = self.service("file")?;
        let mut last = Value::Null;
        for i in 0..total_chunk {
            let mut p = json!({
                "totalChunk": total_chunk,
                "fileName": file_name,
                "clientId": client_id,
                "totalSize": bytes.len(),
                "imei": self.imei,
                "isE2EE": 0,
                "jxl": 0,
                "chunkId": i + 1,
            });
            if is_group { p["grid"] = json!(thread); } else { p["toid"] = json!(thread); }
            if endpoint == "voice/upload" {
                // nhu app Zalo: tin thoai co fileType, khong co jxl
                p["fileType"] = json!(if file_name.ends_with(".amr") { "amr" } else { "aac" });
                p.as_object_mut().unwrap().remove("jxl");
            }
            let enc = crypto::encode_aes(&self.secret, &serde_json::to_string(&p)?)?;
            let u = self.url(&format!("{file}/api/{kind}/{endpoint}"), &[("type", type_param.into()), ("params", enc)])?;
            let part = reqwest::multipart::Part::bytes(bytes[i * chunk..((i + 1) * chunk).min(bytes.len())].to_vec())
                .file_name(file_name.clone())
                .mime_str("application/octet-stream")?;
            let form = reqwest::multipart::Form::new().part("chunkContent", part);
            last = self.resolve(self.http.post(u).multipart(form).send().await?, true).await?;
        }
        let gs = |k: &str| last.get(k).map(|v| match v { Value::String(s) => s.clone(), o => o.to_string() }).unwrap_or_default();
        let file_id = gs("fileId");
        if file_id.is_empty() || file_id == "-1" {
            bail!("Zalo không nhận file (tải lên thất bại)");
        }
        // Zalo xu ly xong file thi bao qua websocket (listener ghi vao UPLOADS)
        let mut url = None;
        for _ in 0..120 {
            if let Some(u) = take_upload(&file_id) {
                url = Some(u);
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        }
        let Some(file_url) = url else { bail!("Zalo chưa xử lý xong file sau 60 giây") };
        let client_file_id = if gs("clientFileId").is_empty() { client_id.to_string() } else { gs("clientFileId") };
        Ok((bytes, file_id, file_url, client_file_id))
    }

    pub async fn send_file(&self, thread: &str, is_group: bool, path: &std::path::Path) -> Result<()> {
        let (bytes, file_id, file_url, client_file_id) = self.upload_async(thread, is_group, path).await?;
        let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file").to_string();
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        let (kind, file) = (if is_group { "group" } else { "message" }, self.service("file")?);
        let checksum = format!("{:x}", md5::compute(&bytes));
        let mut p = json!({
            "fileId": file_id,
            "checksum": checksum,
            "checksumSha": "",
            "extention": ext,
            "totalSize": bytes.len(),
            "fileName": file_name,
            "clientId": client_file_id,
            "fType": 1,
            "fileCount": 0,
            "fdata": "{}",
            "fileUrl": file_url,
            "zsource": -1,
            "ttl": 0,
        });
        if is_group { p["grid"] = json!(thread); } else { p["toid"] = json!(thread); }
        let u = self.url(&format!("{file}/api/{kind}/asyncfile/msg"), &[("nretry", "0".into())])?;
        self.post_params(u, &p).await?;
        Ok(())
    }

    /// Gui tin thoai (file .m4a/.aac): tai len nhu file roi gui dang tin thoai (msgType 3, nhu zca-js sendVoice)
    pub async fn send_voice(&self, thread: &str, is_group: bool, path: &std::path::Path) -> Result<()> {
        // cach cua app Zalo (voice/upload -> link .aac that); khong duoc thi tai len nhu file thuong
        let (bytes, file_url) = match self.upload_to(thread, is_group, path, "voice/upload").await {
            Ok((b, _, u, _)) => (b, u),
            Err(e1) => match self.upload_async(thread, is_group, path).await {
                Ok((b, _, u, _)) => (b, u),
                Err(e2) => bail!("tải âm thanh lên lỗi: voice/upload: {e1:#}; asyncfile: {e2:#}"),
            },
        };
        let file = self.service("file")?;
        let info = serde_json::to_string(&json!({"voiceUrl": file_url, "m4aUrl": file_url, "fileSize": bytes.len()}))?;
        let client_id = chrono::Local::now().timestamp_millis().to_string();
        let (u, p) = if is_group {
            (self.url(&format!("{file}/api/group/forward"), &[])?, json!({"grid": thread, "visibility": 0, "ttl": 0, "zsource": -1, "msgType": 3, "clientId": client_id, "msgInfo": info, "imei": self.imei}))
        } else {
            (self.url(&format!("{file}/api/message/forward"), &[])?, json!({"toId": thread, "ttl": 0, "zsource": -1, "msgType": 3, "clientId": client_id, "msgInfo": info, "imei": self.imei}))
        };
        self.post_params(u, &p).await.with_context(|| format!("bước gửi tin thoại ({file_url})"))?;
        Ok(())
    }

    /// Danh ba (ban be) cua nick bot: (uid, ten hien thi, ten Zalo)
    pub async fn friends(&self) -> Result<Vec<(String, String, String)>> {
        let p = json!({"incInvalid": 1, "page": 1, "count": 20000, "avatar_size": 120, "actiontime": 0, "imei": self.imei});
        let enc = crypto::encode_aes(&self.secret, &serde_json::to_string(&p)?)?;
        let u = self.url(&format!("{}/api/social/friend/getfriends", self.service("profile")?), &[("params", enc)])?;
        let d = self.resolve(self.http.get(u).send().await?, true).await?;
        Ok(d.as_array()
            .into_iter()
            .flatten()
            .map(|f| {
                let g = |k: &str| f.get(k).and_then(Value::as_str).unwrap_or("").to_string();
                (g("userId"), g("displayName"), g("zaloName"))
            })
            .collect())
    }

    /// Tim nick Zalo theo so dien thoai dang 84… (zca-js findUser): (uid, ten). Khong co Zalo / chan tim bang so -> loi
    pub async fn find_user(&self, phone84: &str) -> Result<(String, String)> {
        let p = json!({"phone": phone84, "avatar_size": 240, "language": "vi", "imei": self.imei, "reqSrc": 40});
        let enc = crypto::encode_aes(&self.secret, &serde_json::to_string(&p)?)?;
        let u = self.url(&format!("{}/api/friend/profile/get", self.service("friend")?), &[("params", enc)])?;
        let d = self.resolve(self.http.get(u).send().await?, true).await.map_err(|e| anyhow!("Zalo không tìm thấy nick của số này ({e})"))?;
        let g = |k: &str| d.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let uid = g("uid");
        if uid.is_empty() {
            bail!("số này chưa có Zalo hoặc đã chặn tìm bằng số điện thoại");
        }
        let name = [g("display_name"), g("displayName"), g("zalo_name"), g("zaloName")].into_iter().find(|s| !s.is_empty()).unwrap_or_default();
        Ok((uid, name))
    }

    /// Thong tin 1 nguoi theo uid (ten, ten Zalo, gioi tinh, trang thai, co la ban khong)
    pub async fn user_info(&self, uid: &str) -> Result<Value> {
        let id = if uid.contains('_') { uid.to_string() } else { format!("{uid}_0") };
        let u = self.url(&format!("{}/api/social/friend/getprofiles/v2", self.service("profile")?), &[])?;
        let d = self
            .post_params(u, &json!({"phonebook_version": 0, "friend_pversion_map": [id], "avatar_size": 120, "language": "vi", "show_online_status": 1, "imei": self.imei}))
            .await?;
        let base = uid.split('_').next().unwrap_or(uid);
        Ok(d.get("changed_profiles").and_then(|m| m.get(base).or_else(|| m.get(uid))).cloned().unwrap_or(Value::Null))
    }

    /// Thong tin day du 1 group (ten, so thanh vien, truong nhom, pho nhom, mo ta)
    pub async fn group_info(&self, gid: &str) -> Result<Value> {
        let map: serde_json::Map<String, Value> = [(gid.to_string(), json!(0))].into_iter().collect();
        let u = self.url(&format!("{}/api/group/getmg-v2", self.service("group")?), &[])?;
        let d = self.post_params(u, &json!({"gridVerMap": serde_json::to_string(&map)?})).await?;
        Ok(d.get("gridInfoMap").and_then(|m| m.get(gid)).cloned().unwrap_or(Value::Null))
    }

    /// Thanh vien group: (uid, ten hien thi, ten Zalo). Lay id tu getmg-v2, ten tu social/group/members (zca-js getGroupMembersInfo)
    pub async fn group_members(&self, gid: &str) -> Result<Vec<(String, String, String)>> {
        let v = self.group_info(gid).await?;
        let strip = |s: &str| s.split('_').next().unwrap_or(s).to_string();
        let mut ids: Vec<String> = v.get("memberIds").and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(strip)).collect()).unwrap_or_default();
        if ids.is_empty() {
            ids = v.get("memVerList").and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(strip)).collect()).unwrap_or_default();
        }
        if ids.is_empty() {
            ids = v.get("currentMems").and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.get("id").and_then(Value::as_str).map(String::from)).collect()).unwrap_or_default();
        }
        anyhow::ensure!(!ids.is_empty(), "Zalo không trả danh sách thành viên group {gid}");
        let base = format!("{}/api/social/group/members", self.service("profile")?);
        let mut out = vec![];
        for chunk in ids.chunks(50) {
            let p = json!({"friend_pversion_map": chunk.iter().map(|i| format!("{i}_0")).collect::<Vec<_>>()});
            let enc = crypto::encode_aes(&self.secret, &serde_json::to_string(&p)?)?;
            let u = self.url(&base, &[("params", enc)])?;
            let d = self.resolve(self.http.get(u).send().await?, true).await?;
            let profiles = d.get("profiles").and_then(Value::as_object).cloned().unwrap_or_default();
            for id in chunk {
                let pr = profiles.get(id).or_else(|| profiles.get(&format!("{id}_0")));
                let g = |k: &str| pr.and_then(|x| x.get(k)).and_then(Value::as_str).unwrap_or("").to_string();
                out.push((id.clone(), g("displayName"), g("zaloName")));
            }
        }
        Ok(out)
    }

    /// Danh sach ID group nick bot dang tham gia
    pub async fn all_group_ids(&self) -> Result<Vec<String>> {
        let u = self.url(&format!("{}/api/group/getlg/v4", self.service("group_poll")?), &[])?;
        let d = self.resolve(self.http.get(u).send().await?, true).await?;
        Ok(d.get("gridVerMap").and_then(Value::as_object).map(|m| m.keys().cloned().collect()).unwrap_or_default())
    }

    /// (id, ten, so thanh vien) cho nhieu group
    pub async fn groups_detail(&self, ids: &[String]) -> Result<Vec<(String, String, u64)>> {
        let mut out = vec![];
        for chunk in ids.chunks(50) {
            let map: serde_json::Map<String, Value> = chunk.iter().map(|id| (id.clone(), json!(0))).collect();
            let u = self.url(&format!("{}/api/group/getmg-v2", self.service("group")?), &[])?;
            let d = self.post_params(u, &json!({"gridVerMap": serde_json::to_string(&map)?})).await?;
            if let Some(m) = d.get("gridInfoMap").and_then(Value::as_object) {
                for (id, info) in m {
                    out.push((id.clone(), info.get("name").and_then(Value::as_str).unwrap_or("(không tên)").to_string(), info.get("totalMember").and_then(Value::as_u64).unwrap_or(0)));
                }
            }
        }
        Ok(out)
    }

    /// Roi group (zca-js leaveGroup; Zalo bao loi 166 neu khong con la thanh vien)
    pub async fn leave_group(&self, group_id: &str) -> Result<Value> {
        let u = self.url(&format!("{}/api/group/leave", self.service("group")?), &[])?;
        self.post_params(u, &json!({"grids": [group_id], "imei": self.imei, "silent": 0, "language": "vi"})).await
    }

    /// Ten group theo ID
    pub async fn group_names(&self, ids: &[String]) -> Result<Vec<(String, String)>> {
        let mut out = vec![];
        for chunk in ids.chunks(50) {
            let map: serde_json::Map<String, Value> = chunk.iter().map(|id| (id.clone(), json!(0))).collect();
            let u = self.url(&format!("{}/api/group/getmg-v2", self.service("group")?), &[])?;
            let d = self.post_params(u, &json!({"gridVerMap": serde_json::to_string(&map)?})).await?;
            if let Some(m) = d.get("gridInfoMap").and_then(Value::as_object) {
                for (id, info) in m {
                    out.push((id.clone(), info.get("name").and_then(Value::as_str).unwrap_or("(không tên)").to_string()));
                }
            }
        }
        Ok(out)
    }

    /// Danh sach nhac hen native trong chat rieng voi `uid` (zca-js getListReminder, User)
    pub async fn list_reminders(&self, uid: &str) -> Result<Vec<Value>> {
        let mut out = vec![];
        for page in 1..=10 {
            let obj = json!({"uid": uid, "board_type": 1, "page": page, "count": 50, "last_id": 0, "last_type": 0});
            let enc = crypto::encode_aes(&self.secret, &serde_json::to_string(&json!({"objectData": serde_json::to_string(&obj)?}))?)?;
            let u = self.url(&format!("{}/api/board/oneone/list", self.service("group_board")?), &[("params", enc)])?;
            let d = self.resolve(self.http.get(u).send().await?, true).await?;
            let d = match d { Value::String(s) => serde_json::from_str(&s)?, o => o };
            let items = d.as_array().cloned().unwrap_or_default();
            let n = items.len();
            out.extend(items);
            if n < 50 {
                break;
            }
        }
        Ok(out)
    }

    /// Xoa 1 nhac hen native trong chat rieng (zca-js removeReminder, User)
    pub async fn remove_reminder(&self, uid: &str, reminder_id: &str) -> Result<()> {
        let u = self.url(&format!("{}/api/board/oneone/remove", self.service("group_board")?), &[])?;
        self.post_params(u, &json!({"uid": uid, "reminderId": reminder_id})).await?;
        Ok(())
    }

    /// Nhac hen native cua Zalo trong chat rieng voi `to_uid` (may chu Zalo day ve dien thoai, ke ca khi PC tat)
    pub async fn create_reminder(&self, to_uid: &str, title: &str, start_ms: i64, repeat: u8) -> Result<Value> {
        let u = self.url(&format!("{}/api/board/oneone/create", self.service("group_board")?), &[])?;
        let object = json!({
            "toUid": to_uid,
            "type": 0,
            "color": -16245706,
            "emoji": "⏰",
            "startTime": start_ms,
            "duration": -1,
            "params": {"title": title},
            "needPin": false,
            "repeat": repeat,
            "creatorUid": self.uid,
            "src": 1,
        });
        self.post_params(u, &json!({"objectData": serde_json::to_string(&object)?, "imei": self.imei})).await
    }
}

impl Session {
    /// Chuyen tin thoai thanh chu bang tinh nang "chuyen giong noi thanh van ban" cua chinh Zalo
    /// (POST ai_features/api/aifeatures/voice2text {url} -> req_id; ket qua ve qua websocket cmd 601 "voice2text/convert_finish").
    /// Tra (chu, bi_cat_bot).
    pub async fn voice_to_text(&self, voice_url: &str) -> Result<(String, bool)> {
        let base = self.service("ai_features")?;
        let u = self.url(&format!("{base}/api/aifeatures/voice2text"), &[])?;
        let d = self.post_params(u, &json!({"url": voice_url})).await?;
        let req = ["req_id", "reqId", "requestId"]
            .iter()
            .find_map(|k| match d.get(*k) {
                Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
                Some(Value::Number(n)) => Some(n.to_string()),
                _ => None,
            })
            .ok_or_else(|| anyhow!("Zalo không trả mã yêu cầu chuyển thoại: {d}"))?;
        for _ in 0..80 {
            if let Some(r) = take_v2t(&req) {
                let err = r.get("err").and_then(Value::as_i64).unwrap_or(-1);
                let text = r.get("text").and_then(Value::as_str).unwrap_or("").trim().to_string();
                if err != 0 {
                    bail!("Zalo báo lỗi chuyển thoại (mã {err})");
                }
                if text.is_empty() {
                    bail!("Zalo không nhận ra lời nói trong tin thoại");
                }
                let more = r.get("has_more").and_then(Value::as_bool).unwrap_or(false);
                return Ok((text, more));
            }
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
        bail!("Zalo chưa trả kết quả chuyển thoại sau 20 giây")
    }
}

/// req_id -> ket qua chuyen thoai (Zalo day ve qua websocket)
/// cliMsgId cua cac tin vua gui (daemon lay ra sau moi file outbox de ghi lai, phuc vu thu hoi)
static CLIENT_IDS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

pub fn take_client_ids() -> Vec<String> {
    CLIENT_IDS.lock().map(|mut v| std::mem::take(&mut *v)).unwrap_or_default()
}

static V2T: std::sync::Mutex<Vec<(String, Value, std::time::Instant)>> = std::sync::Mutex::new(Vec::new());

pub fn record_v2t(data: &Value) {
    let id = match data.get("req_id") {
        Some(Value::String(s)) => s.clone(),
        Some(v) => v.to_string(),
        None => return,
    };
    let mut v = V2T.lock().unwrap_or_else(|e| e.into_inner());
    v.retain(|e| e.2.elapsed() < std::time::Duration::from_secs(300));
    v.push((id, data.clone(), std::time::Instant::now()));
}

fn take_v2t(req: &str) -> Option<Value> {
    let mut v = V2T.lock().unwrap_or_else(|e| e.into_inner());
    let i = v.iter().position(|e| e.0 == req)?;
    Some(v.remove(i).1)
}

/// fileId -> (url, luc nhan): Zalo bao "file_done" qua websocket (cmd 601) sau khi tai file len
static UPLOADS: std::sync::Mutex<Vec<(String, String, std::time::Instant)>> = std::sync::Mutex::new(Vec::new());

pub fn record_upload(file_id: &str, url: &str) {
    let mut u = UPLOADS.lock().unwrap_or_else(|e| e.into_inner());
    u.retain(|e| e.2.elapsed() < std::time::Duration::from_secs(600));
    u.push((file_id.to_string(), url.to_string(), std::time::Instant::now()));
}

fn take_upload(file_id: &str) -> Option<String> {
    let mut u = UPLOADS.lock().unwrap_or_else(|e| e.into_inner());
    let i = u.iter().position(|e| e.0 == file_id)?;
    Some(u.remove(i).1)
}
