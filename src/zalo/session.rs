//! Phien Zalo da dang nhap: luu/khoi phuc cookie (DPAPI), xac dinh API version,
//! getServerInfo + getLoginInfo (port zca-js `zalo.ts`, `apis/login.ts`, `apiVersion.ts`).

use std::{sync::Arc, time::Duration};

use anyhow::{anyhow, bail, Context, Result};
use reqwest::{header, Client};
use reqwest_cookie_store::CookieStoreMutex;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::crypto;

pub const USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36";
pub const DEFAULT_API_TYPE: u32 = 30;
pub const DEFAULT_API_VERSION: u32 = 695;

pub fn generate_imei(user_agent: &str) -> String {
    format!("{}-{}", uuid::Uuid::new_v4(), crypto::md5_hex(user_agent))
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Saved {
    pub user_agent: String,
    pub imei: String,
    pub display_name: String,
    pub logged_in_at: String,
    pub cookies_json: String,
    #[serde(default)]
    pub uid: Option<String>,
    #[serde(default)]
    pub viewer_key: Option<String>,
}

fn saved_path() -> std::path::PathBuf {
    crate::paths::zalo().join("session.bin")
}

impl Saved {
    pub fn save(&self) -> Result<()> {
        crate::secret::write(&saved_path(), &serde_json::to_vec(self)?)
    }
    pub fn load() -> Option<Self> {
        let raw = crate::secret::read(&saved_path()).ok()?;
        serde_json::from_slice(&raw).ok()
    }
    pub fn exists() -> bool {
        saved_path().exists()
    }
    pub fn remove() {
        let _ = std::fs::remove_file(saved_path());
    }
}

pub struct Session {
    pub http: Client,
    pub jar: Arc<CookieStoreMutex>,
    pub imei: String,
    pub user_agent: String,
    pub api_type: u32,
    pub api_version: u32,
    pub uid: String,
    pub display_name: String,
    /// zpw_enk (base64) - khoa ma hoa tham so/ket qua API
    pub secret: String,
    pub service_map: Value,
    pub ws_urls: Vec<String>,
    pub settings: Value,
}

pub fn client(jar: &Arc<CookieStoreMutex>, ua: &str) -> Result<Client> {
    let mut h = header::HeaderMap::new();
    h.insert(header::ACCEPT, "application/json, text/plain, */*".parse()?);
    h.insert(header::ACCEPT_LANGUAGE, "en-US,en;q=0.9".parse()?);
    h.insert(header::ORIGIN, "https://chat.zalo.me".parse()?);
    h.insert(header::REFERER, "https://chat.zalo.me/".parse()?);
    Ok(Client::builder()
        .user_agent(ua)
        .default_headers(h)
        .cookie_provider(Arc::clone(jar))
        .redirect(reqwest::redirect::Policy::limited(10))
        .timeout(Duration::from_secs(60))
        .build()?)
}

/// makeURL: them tham so; neu `api_version` thi them zpw_ver + zpw_type
pub fn make_url(base: &str, params: &[(&str, String)], api_version: Option<(u32, u32)>) -> Result<url::Url> {
    let mut u = url::Url::parse(base)?;
    {
        let mut q = u.query_pairs_mut();
        for (k, v) in params {
            q.append_pair(k, v);
        }
    }
    if let Some((ver, ty)) = api_version {
        let has = |u: &url::Url, k: &str| u.query_pairs().any(|(a, _)| a == k);
        if !has(&u, "zpw_ver") {
            u.query_pairs_mut().append_pair("zpw_ver", &ver.to_string());
        }
        if !has(&u, "zpw_type") {
            u.query_pairs_mut().append_pair("zpw_type", &ty.to_string());
        }
    }
    Ok(u)
}

impl Session {
    pub fn url(&self, base: &str, params: &[(&str, String)]) -> Result<url::Url> {
        make_url(base, params, Some((self.api_version, self.api_type)))
    }

    pub fn service(&self, name: &str) -> Result<String> {
        self.service_map
            .get(name)
            .and_then(|v| v.get(0))
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| anyhow!("zpw_service_map_v3 thiếu dịch vụ '{name}'"))
    }

    /// Chuoi Cookie cho chat.zalo.me (dung cho websocket)
    pub fn cookie_header(&self) -> String {
        let u = url::Url::parse("https://chat.zalo.me/").unwrap();
        let store = self.jar.lock().unwrap();
        store.get_request_values(&u).map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("; ")
    }

    /// Khoi phuc phien tu cookie da luu va lay khoa + dia chi websocket.
    pub async fn connect(saved: &Saved) -> Result<Session> {
        let store = cookie_store::serde::json::load_all(saved.cookies_json.as_bytes()).map_err(|e| anyhow!("cookie hỏng: {e}"))?;
        let jar = Arc::new(CookieStoreMutex::new(store));
        let http = client(&jar, &saved.user_agent)?;

        let (api_type, api_version) = detect_api_version(&http).await.unwrap_or((DEFAULT_API_TYPE, DEFAULT_API_VERSION));

        // server info truoc phien (lay dr_config), loi thi bo qua giong zca-js
        let mut sp_mtn = -1i64;
        let mut bkt = -1i64;
        if let Ok(pre) = server_info(&http, &saved.imei, api_type, api_version, None, None, None, saved.viewer_key.as_deref()).await {
            let st = pre.get("setttings").or_else(|| pre.get("settings"));
            if let Some(dr) = st.and_then(|s| s.pointer("/features/dr_config")) {
                sp_mtn = dr.get("supportMaintenance").and_then(as_i64_any).unwrap_or(-1);
                bkt = dr.get("bucketId").and_then(as_i64_any).unwrap_or(-1);
            }
        }

        let login_info = get_login_info(&http, &saved.imei, api_type, api_version).await?;
        let si = server_info(&http, &saved.imei, api_type, api_version, Some(sp_mtn), Some(bkt), Some("null"), None).await?;
        let settings = si.get("setttings").or_else(|| si.get("settings")).cloned().unwrap_or(Value::Null);

        let secret = login_info.get("zpw_enk").and_then(Value::as_str).ok_or_else(|| anyhow!("thiếu zpw_enk — phiên Zalo đã hết hạn, cần quét QR lại"))?.to_string();
        let uid = login_info.get("uid").map(|v| v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string())).unwrap_or_default();
        let ws_urls: Vec<String> = login_info.get("zpw_ws").and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default();
        if ws_urls.is_empty() {
            bail!("không có địa chỉ websocket (zpw_ws)");
        }
        let service_map = login_info.get("zpw_service_map_v3").cloned().unwrap_or(Value::Null);

        // luu lai cookie moi (Zalo co the gia han) + uid
        let mut s2 = saved.clone();
        s2.uid = Some(uid.clone());
        if let Some(vk) = login_info.get("viewerkey").and_then(Value::as_str) {
            s2.viewer_key = Some(vk.to_string());
        }
        {
            let store = jar.lock().unwrap();
            let mut buf = vec![];
            if cookie_store::serde::json::save_incl_expired_and_nonpersistent(&store, &mut buf).is_ok() {
                s2.cookies_json = String::from_utf8(buf).unwrap_or(s2.cookies_json);
            }
        }
        let _ = s2.save();

        Ok(Session { http, jar, imei: saved.imei.clone(), user_agent: saved.user_agent.clone(), api_type, api_version, uid, display_name: saved.display_name.clone(), secret, service_map, ws_urls, settings })
    }
}

fn as_i64_any(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_str().and_then(|s| s.parse().ok()))
}

/// apiVersion.ts: doc apiVersion/apiType tu bundle JS cua chat.zalo.me
pub async fn detect_api_version(http: &Client) -> Result<(u32, u32)> {
    let html = http.get("https://chat.zalo.me/").header(header::ACCEPT, "text/html,*/*;q=0.8").send().await?.text().await?;
    let re = regex::Regex::new(r#"<script[^>]+src=["']([^"']+\.js)["']"#)?;
    let base = url::Url::parse("https://chat.zalo.me/")?;
    let mut urls: Vec<String> = re
        .captures_iter(&html)
        .filter_map(|c| base.join(&c[1]).ok())
        .filter(|u| u.host_str().is_some_and(|h| h.starts_with("zalo-chat-static.")))
        .map(|u| u.to_string())
        .collect();
    let cfg = regex::Regex::new(r"/default-embed-render\.[0-9a-f]+\.js$")?;
    urls.sort_by_key(|u| !cfg.is_match(u));
    let vre = regex::Regex::new(r"\bapiVersion:(\d+)")?;
    let tre = regex::Regex::new(r#"\bapiType:(?:"embed"===__ZaBUNDLENAME__\?(\d+):(\d+)|(\d+))"#)?;
    for u in urls.iter().take(8) {
        let Ok(r) = http.get(u).header(header::ACCEPT, "*/*").send().await else { continue };
        let Ok(js) = r.text().await else { continue };
        if let (Some(v), Some(t)) = (vre.captures(&js), tre.captures(&js)) {
            let ty = t.get(3).or_else(|| t.get(2)).map(|m| m.as_str()).unwrap_or("30");
            return Ok((ty.parse()?, v[1].parse()?));
        }
    }
    bail!("không đọc được API version")
}

#[allow(clippy::too_many_arguments)]
async fn server_info(http: &Client, imei: &str, ty: u32, ver: u32, sp_mtn: Option<i64>, bkt: Option<i64>, float_menu: Option<&str>, viewer_key: Option<&str>) -> Result<Value> {
    let mut p: Vec<(String, String)> = vec![
        ("imei".into(), imei.into()),
        ("type".into(), ty.to_string()),
        ("client_version".into(), ver.to_string()),
        ("computer_name".into(), "Web".into()),
        ("sp_mtn".into(), sp_mtn.unwrap_or(-1).to_string()),
        ("bkt".into(), bkt.unwrap_or(-1).to_string()),
    ];
    if let Some(f) = float_menu {
        p.push(("floatMenuPos".into(), f.into()));
    }
    if let Some(v) = viewer_key.filter(|v| !v.is_empty()) {
        p.push(("viewerKey".into(), v.into()));
    }
    let sk = crypto::sign_key("getserverinfo", &p);
    p.push(("signkey".into(), sk));
    let pr: Vec<(&str, String)> = p.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
    let u = make_url("https://wpa.chat.zalo.me/api/login/getServerInfo", &pr, None)?;
    let v: Value = http.get(u).send().await?.json().await.context("getServerInfo không trả JSON")?;
    v.get("data").filter(|d| !d.is_null()).cloned().ok_or_else(|| anyhow!("getServerInfo lỗi: {}", v.get("error_message").unwrap_or(&Value::Null)))
}

async fn get_login_info(http: &Client, imei: &str, ty: u32, ver: u32) -> Result<Value> {
    let now = chrono::Local::now().timestamp_millis();
    let enc = crypto::ParamsEncryptor::new(ty, imei, now)?;
    let data = serde_json::json!({"computer_name": "Web", "imei": imei, "language": "vi", "ts": now});
    let encoded = crypto::encode_aes_strkey(&enc.encrypt_key, &serde_json::to_string(&data)?, false, false)?;
    let mut p: Vec<(String, String)> = vec![
        ("zcid".into(), enc.zcid.clone()),
        ("zcid_ext".into(), enc.zcid_ext.clone()),
        ("enc_ver".into(), enc.enc_ver.into()),
        ("params".into(), encoded),
        ("type".into(), ty.to_string()),
        ("client_version".into(), ver.to_string()),
    ];
    let sk = crypto::sign_key("getlogininfo", &p);
    p.push(("signkey".into(), sk));
    p.push(("nretry".into(), "0".into()));
    let pr: Vec<(&str, String)> = p.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
    let u = make_url("https://wpa.chat.zalo.me/api/login/getLoginInfo", &pr, Some((ver, ty)))?;
    let v: Value = http.get(u).send().await?.json().await.context("getLoginInfo không trả JSON")?;
    let d = v.get("data").and_then(Value::as_str).ok_or_else(|| anyhow!("getLoginInfo lỗi (phiên hết hạn?): {}", v.get("error_message").unwrap_or(&Value::Null)))?;
    let plain = crypto::decrypt_resp(&enc.encrypt_key, d)?;
    let parsed: Value = serde_json::from_str(&plain).context("getLoginInfo giải mã không ra JSON")?;
    if let Some(code) = parsed.get("error_code").and_then(Value::as_i64) {
        if code != 0 {
            bail!("getLoginInfo lỗi {code}: {}", parsed.get("error_message").unwrap_or(&Value::Null));
        }
    }
    parsed.get("data").filter(|d| !d.is_null()).cloned().ok_or_else(|| anyhow!("getLoginInfo không có data"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn make_url_adds_version() {
        let u = super::make_url("https://x.zalo.me/api/message?nretry=0", &[("a", "1".into())], Some((695, 30))).unwrap();
        assert_eq!(u.as_str(), "https://x.zalo.me/api/message?nretry=0&a=1&zpw_ver=695&zpw_type=30");
    }
}
