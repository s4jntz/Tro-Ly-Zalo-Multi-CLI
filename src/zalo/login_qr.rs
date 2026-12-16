//! Dang nhap Zalo ca nhan bang QR, port tu zca-js `src/apis/loginQR.ts` (MIT).
//! id.zalo.me -> logininfo -> qr/generate -> waiting-scan -> waiting-confirm -> checksession -> jr/userinfo.

use std::{sync::Arc, time::Duration};

use anyhow::{anyhow, bail, Context, Result};
use base64::Engine;
use reqwest::{header, Client};
use reqwest_cookie_store::{CookieStore, CookieStoreMutex};
use serde_json::Value;

use super::session::{Saved, USER_AGENT};

const LOGIN_PAGE: &str = "https://id.zalo.me/account?continue=https%3A%2F%2Fchat.zalo.me%2F";
const CONTINUE: &str = "https://chat.zalo.me/";
const QR_TTL: Duration = Duration::from_secs(100);

/// Tien do dang nhap (man hinh thiet lap doc de hien thi)
pub trait Progress: Send + Sync {
    fn status(&self, s: &str);
    /// so lan QR da doi (de man hinh tai lai anh)
    fn qr_ready(&self, png: &[u8]);
}

pub struct ZaloLogin {
    jar: Arc<CookieStoreMutex>,
    http: Client,
    http_no_redirect: Client,
}

impl ZaloLogin {
    pub fn new() -> Result<Self> {
        let jar = Arc::new(CookieStoreMutex::new(CookieStore::default()));
        let mut h = header::HeaderMap::new();
        h.insert(header::ACCEPT_LANGUAGE, "vi-VN,vi;q=0.9,en-US;q=0.6,en;q=0.5".parse()?);
        h.insert("sec-ch-ua", r#""Chromium";v="130", "Google Chrome";v="130", "Not?A_Brand";v="99""#.parse()?);
        h.insert("sec-ch-ua-mobile", "?0".parse()?);
        h.insert("sec-ch-ua-platform", r#""Windows""#.parse()?);
        let build = |redirect: reqwest::redirect::Policy| {
            Client::builder()
                .user_agent(USER_AGENT)
                .default_headers(h.clone())
                .cookie_provider(Arc::clone(&jar))
                .redirect(redirect)
                .timeout(Duration::from_secs(120))
                .build()
        };
        Ok(Self { http: build(reqwest::redirect::Policy::limited(10))?, http_no_redirect: build(reqwest::redirect::Policy::none())?, jar })
    }

    async fn load_login_version(&self) -> Result<String> {
        let html = self
            .http
            .get(LOGIN_PAGE)
            .header(header::ACCEPT, "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8")
            .header(header::REFERER, "https://chat.zalo.me/")
            .send()
            .await?
            .text()
            .await?;
        let marker = "https://stc-zlogin.zdn.vn/main-";
        for (i, _) in html.match_indices(marker) {
            let rest = &html[i + marker.len()..];
            let run: String = rest.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
            let ver = run.trim_end_matches('.');
            if !ver.is_empty() && rest[ver.len()..].starts_with(".js") {
                return Ok(ver.to_string());
            }
        }
        bail!("không tìm thấy phiên bản login JS trên id.zalo.me (Zalo có thể đã đổi giao diện)")
    }

    /// Luu cookie giong zca-js: cookie co Domain khac "zalo.me" duoc gan theo https://<domain>
    /// (cookie_store mac dinh tu choi cookie khong khop domain cua trang dat no).
    fn absorb_cookies(&self, res: &reqwest::Response) {
        let Ok(mut store) = self.jar.lock() else { return };
        for v in res.headers().get_all(header::SET_COOKIE) {
            let Ok(raw) = v.to_str() else { continue };
            let Ok(c) = cookie_store::RawCookie::parse(raw.to_string()) else { continue };
            let url = match c.domain().map(|d| d.trim_start_matches('.')) {
                Some(d) if d != "zalo.me" && !d.is_empty() => url::Url::parse(&format!("https://{d}/")).ok(),
                _ => Some(res.url().clone()),
            };
            if let Some(u) = url {
                let _ = store.insert_raw(&c, &u);
            }
        }
    }

    fn cookie_names(&self) -> String {
        self.jar.lock().map(|s| s.iter_any().map(|c| format!("{}@{}", c.name(), c.domain().unwrap_or(""))).collect::<Vec<_>>().join(", ")).unwrap_or_default()
    }

    /// GET va tu di theo redirect (toi da 10 chang), Referer = https://id.zalo.me/ tu chang thu 2
    async fn get_follow(&self, url: &str) -> Result<()> {
        let mut url = url.to_string();
        let mut referer = LOGIN_PAGE.to_string();
        for _ in 0..10 {
            let res = self
                .http_no_redirect
                .get(&url)
                .header(header::ACCEPT, "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8")
                .header(header::REFERER, &referer)
                .header("sec-fetch-dest", "document")
                .header("sec-fetch-mode", "navigate")
                .header("upgrade-insecure-requests", "1")
                .send()
                .await?;
            self.absorb_cookies(&res);
            let Some(loc) = res.headers().get(header::LOCATION).and_then(|v| v.to_str().ok()).map(str::to_string) else {
                return Ok(());
            };
            url = res.url().join(&loc)?.to_string();
            referer = "https://id.zalo.me/".into();
        }
        Ok(())
    }

    async fn post_form(&self, url: &str, form: &[(&str, &str)]) -> Result<Option<Value>> {
        let res = self.http.post(url).header(header::ACCEPT, "*/*").header(header::REFERER, LOGIN_PAGE).form(form).send().await?;
        self.absorb_cookies(&res);
        if matches!(res.status().as_u16(), 502 | 504) {
            return Ok(None);
        }
        Ok(Some(res.json().await.context("phản hồi không phải JSON")?))
    }

    async fn long_poll(&self, url: &str, code: &str, ver: &str, deadline: tokio::time::Instant) -> Result<Option<Value>> {
        loop {
            if tokio::time::Instant::now() >= deadline {
                return Ok(None);
            }
            let left = deadline - tokio::time::Instant::now();
            let form = [("code", code), ("continue", CONTINUE), ("v", ver)];
            match tokio::time::timeout(left, self.post_form(url, &form)).await {
                Err(_) => return Ok(None),
                Ok(Ok(Some(v))) if v.get("error_code").and_then(Value::as_i64) == Some(8) => continue,
                Ok(Ok(Some(v))) => return Ok(Some(v)),
                Ok(Ok(None)) => continue,
                Ok(Err(e)) if e.downcast_ref::<reqwest::Error>().is_some_and(|r| r.is_timeout()) => continue,
                Ok(Err(e)) => return Err(e),
            }
        }
    }

    /// Dang nhap tron ven. Tra ve phien da luu (cookie + imei) de buoc sau dung.
    /// `max_qr`: so ma QR toi da tao truoc khi bo cuoc (moi ma 100 giay).
    pub async fn login(&self, progress: &dyn Progress, max_qr: u32) -> Result<Saved> {
        let ver = self.load_login_version().await?;
        self.post_form("https://id.zalo.me/account/logininfo", &[("continue", CONTINUE), ("v", &ver)]).await?;

        let mut qr_count = 0;
        'qr: loop {
            qr_count += 1;
            if qr_count > max_qr {
                bail!("Hết {max_qr} mã QR mà chưa quét. Bấm đăng nhập lại khi sẵn sàng.");
            }
            let gen = self
                .post_form("https://id.zalo.me/account/authen/qr/generate", &[("cliGenQR", "0"), ("continue", CONTINUE), ("v", &ver)])
                .await?
                .ok_or_else(|| anyhow!("qr/generate trả 502/504"))?;
            let data = gen.get("data").filter(|d| !d.is_null()).ok_or_else(|| anyhow!("không tạo được QR: {gen}"))?;
            let mut code = data["code"].as_str().ok_or_else(|| anyhow!("QR thiếu code"))?.to_string();
            let mut image = data["image"].as_str().unwrap_or_default().to_string();

            let scan = loop {
                progress.qr_ready(&decode_png(&image)?);
                progress.status("Mã QR sẵn sàng. Mở Zalo của số bot trên điện thoại và quét (mã hết hạn sau 100 giây).");
                let deadline = tokio::time::Instant::now() + QR_TTL;
                let Some(scan) = self.long_poll("https://id.zalo.me/account/authen/qr/waiting-scan", &code, &ver, deadline).await? else {
                    progress.status("Mã QR hết hạn, đang tạo mã mới…");
                    continue 'qr;
                };
                let sd = scan.get("data").filter(|d| !d.is_null()).ok_or_else(|| anyhow!("waiting-scan lỗi: {scan}"))?;
                match sd.get("status").and_then(Value::as_i64) {
                    Some(5) => bail!("Zalo báo đăng nhập QR thất bại"),
                    Some(4) => {
                        code = sd["code"].as_str().ok_or_else(|| anyhow!("thiếu code cho lần quét 2"))?.to_string();
                        image = sd["image"].as_str().unwrap_or_default().to_string();
                        progress.status("Zalo yêu cầu quét lần 2.");
                        continue;
                    }
                    _ => break sd.clone(),
                }
            };
            let name = scan["display_name"].as_str().unwrap_or("?").to_string();
            progress.status(&format!("Đã quét bởi “{name}”. Bấm XÁC NHẬN đăng nhập trên điện thoại."));

            let deadline = tokio::time::Instant::now() + QR_TTL;
            let Some(confirm) = self.long_poll("https://id.zalo.me/account/authen/qr/waiting-confirm", &code, &ver, deadline).await? else {
                progress.status("Hết thời gian xác nhận, tạo mã mới…");
                continue 'qr;
            };
            match confirm.get("error_code").and_then(Value::as_i64) {
                Some(0) => {}
                Some(-13) => bail!("Đăng nhập bị TỪ CHỐI trên điện thoại."),
                Some(-14) => continue 'qr,
                _ => bail!("waiting-confirm lỗi: {confirm}"),
            }
            let check_url = confirm
                .pointer("/data/url")
                .and_then(Value::as_str)
                .unwrap_or("https://id.zalo.me/account/checksession?continue=https%3A%2F%2Fchat.zalo.me%2Findex.html")
                .to_string();
            // Giong zca-js request(): tu di theo tung redirect, luu cookie o MOI chang (zpsid, zpw_sek dat o cac chang sau)
            self.get_follow(&check_url).await.context("checksession thất bại")?;

            let info: Value = self
                .http
                .get("https://jr.chat.zalo.me/jr/userinfo")
                .header(header::ACCEPT, "*/*")
                .header(header::REFERER, "https://chat.zalo.me/")
                .send()
                .await?
                .json()
                .await?;
            if info.pointer("/data/logged").and_then(Value::as_bool) != Some(true) {
                let names = self.cookie_names();
                crate::paths::log_line("agentbot.log", &format!("login: userinfo logged=false; error_code={:?} msg={:?}; cookie (chỉ tên): {names}", info.get("error_code"), info.get("error_message")));
                bail!("Đăng nhập không thành công (Zalo chưa nhận phiên). Chi tiết trong data\\logs\\agentbot.log");
            }
            let display = info.pointer("/data/info/name").and_then(Value::as_str).unwrap_or(&name).to_string();
            let cookies = {
                let store = self.jar.lock().map_err(|_| anyhow!("cookie jar bị khoá"))?;
                let mut buf = vec![];
                cookie_store::serde::json::save_incl_expired_and_nonpersistent(&store, &mut buf).map_err(|e| anyhow!("lưu cookie lỗi: {e}"))?;
                String::from_utf8(buf)?
            };
            let saved = Saved {
                user_agent: USER_AGENT.into(),
                imei: super::session::generate_imei(USER_AGENT),
                display_name: display,
                logged_in_at: chrono::Local::now().to_rfc3339(),
                cookies_json: cookies,
                uid: None,
                viewer_key: None,
            };
            saved.save()?;
            progress.status(&format!("Đăng nhập thành công: {}", saved.display_name));
            return Ok(saved);
        }
    }
}

fn decode_png(data_url: &str) -> Result<Vec<u8>> {
    let b64 = data_url.strip_prefix("data:image/png;base64,").unwrap_or(data_url);
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64.trim()).context("ảnh QR không phải base64")?;
    if bytes.len() < 8 || &bytes[1..4] != b"PNG" {
        bail!("dữ liệu QR không phải PNG");
    }
    Ok(bytes)
}
