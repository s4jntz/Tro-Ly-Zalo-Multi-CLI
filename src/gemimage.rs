//! t061 — Chinh anh bang Gemini web trong khung AN cua DCB (xem crate::gemweb, gui/gemini.js).
//!
//! `agentbot.exe gemini-image --job <id> --image <f>... --prompt "<english>" [--continue]` -> zrpc "gem-image" -> `rpc` (trong DCB).
//! Moi lan: (trang moi + tro chuyen tam thoi) -> gan anh bang DevTools -> go prompt bang DevTools -> Gui -> cho anh
//! -> bam "tai kich thuoc day du" (luu thang vao files\anh-tam\<job>\) — du phong: lay anh dang hien.
//! Loi tam thoi tu thu lai 1 lan tu dau. Loi that (chua dang nhap, het luot, Gemini tu choi) bao 1 cau ro rang.
use crate::gemweb::{self, call};
use anyhow::{anyhow, bail, Result};
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// Loi khong thu lai (dang nhap / het luot / bi tu choi): bat dau bang tien to nay
pub(crate) const FATAL: &str = "[dừng] ";

#[derive(Deserialize, Default)]
pub struct Args {
    #[serde(default)]
    pub job: String,
    #[serde(default)]
    pub images: Vec<String>,
    #[serde(default)]
    pub prompt: String,
    #[serde(default, rename = "continue")]
    pub cont: bool,
    #[serde(default)]
    pub selftest: bool,
}

/// Cuoc tro chuyen Gemini dang mo cho viec nao (de --continue sua tiep tren cung cuoc)
pub(crate) struct Cur {
    job: String,
    n: u64,
}

pub(crate) fn lock() -> &'static tokio::sync::Mutex<Option<Cur>> {
    static L: OnceLock<tokio::sync::Mutex<Option<Cur>>> = OnceLock::new();
    L.get_or_init(|| tokio::sync::Mutex::new(None))
}

pub fn anh_tam() -> PathBuf {
    crate::paths::root().join("files").join("anh-tam")
}

pub fn job_ok(job: &str) -> bool {
    !job.is_empty() && job.len() <= 40 && job.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Ma viec moi theo gio: 20261215-091530
pub fn new_job_id() -> String {
    chrono::Local::now().format("%Y%m%d-%H%M%S").to_string()
}

const IMG_EXT: [&str; 6] = ["png", "jpg", "jpeg", "webp", "heic", "bmp"];

pub fn is_image(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| IMG_EXT.contains(&e.to_ascii_lowercase().as_str()))
}

pub(crate) async fn js(op: &str, arg: &str, secs: u64) -> Result<Value> {
    call(op, arg, Duration::from_secs(secs)).await
}
pub(crate) async fn cdp(m: &str, p: Value) -> Result<Value> {
    call("cdp", &json!({"m": m, "p": p}).to_string(), Duration::from_secs(40)).await
}

pub(crate) fn fatal(msg: impl std::fmt::Display) -> anyhow::Error {
    anyhow!("{FATAL}{msg}")
}

/// Mo trang Gemini moi, bat tro chuyen tam thoi, xoa anh/chu con sot. Tra ve so cau tra loi dang co.
pub(crate) async fn fresh() -> Result<u64> {
    js("nav", "/app", 30).await?;
    tokio::time::sleep(Duration::from_secs(3)).await;
    let t = Instant::now();
    loop {
        let st = js("status", "", 30).await.unwrap_or_default();
        if st["signIn"].as_bool() == Some(true) {
            return Err(fatal("Gemini trong DCB chưa đăng nhập Google. Anh mở DCB, vào khung Gmail đăng nhập Google (Gemini dùng chung) rồi thử lại."));
        }
        if st["ready"].as_bool() == Some(true) {
            break;
        }
        if t.elapsed() > Duration::from_secs(60) {
            bail!("trang Gemini không mở xong sau 60 giây");
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    // tro chuyen tam thoi: khong vao lich su Gemini cua anh (khong co nut thi van lam binh thuong)
    let _ = js("temp", "", 20).await;
    let c = js("clear", "", 20).await?;
    if c["att"].as_u64().unwrap_or(0) > 0 {
        bail!("không xoá được ảnh cũ trong ô nhập Gemini");
    }
    Ok(js("status", "", 20).await?["n"].as_u64().unwrap_or(0))
}

/// Gan anh vao o chon anh cua Gemini bang DevTools (khong mo hop chon file, khong lay focus)
async fn attach(files: &[PathBuf], before: u64) -> Result<()> {
    attach_with("markfile", files, before, 90).await
}

/// Gan file vao o tai len da danh dau bang `mark` (markfile = anh, markvid = video), cho tai len xong toi da `secs` giay
pub(crate) async fn attach_with(mark: &str, files: &[PathBuf], before: u64, secs: u64) -> Result<()> {
    if files.is_empty() {
        return Ok(());
    }
    js(mark, "", 20).await.map_err(|e| anyhow!("không thấy ô tải tệp của Gemini ({e})"))?;
    let doc = cdp("DOM.getDocument", json!({"depth": 0})).await?;
    let root = doc["root"]["nodeId"].as_u64().ok_or_else(|| anyhow!("DevTools không trả trang"))?;
    let q = cdp("DOM.querySelectorAll", json!({"nodeId": root, "selector": "input[data-dcb-file]"})).await?;
    let nid = q["nodeIds"][0].as_u64().ok_or_else(|| anyhow!("không thấy ô tải ảnh"))?;
    let list: Vec<String> = files.iter().map(|p| p.to_string_lossy().into_owned()).collect();
    cdp("DOM.setFileInputFiles", json!({"nodeId": nid, "files": list})).await?;
    let want = before + files.len() as u64;
    let t = Instant::now();
    loop {
        tokio::time::sleep(Duration::from_millis(1500)).await;
        let a = js("att", "", 20).await.unwrap_or_default();
        if a["att"].as_u64().unwrap_or(0) >= want && a["uploading"].as_bool() != Some(true) {
            tokio::time::sleep(Duration::from_millis(1500)).await;
            return Ok(());
        }
        if t.elapsed() > Duration::from_secs(secs) {
            bail!("tải tệp lên Gemini chưa xong sau {secs} giây ({} / {} tệp)", a["att"].as_u64().unwrap_or(0), want);
        }
    }
}

fn squash(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Go prompt bang DevTools roi kiem lai dung chu
pub(crate) async fn type_prompt(p: &str) -> Result<()> {
    for _ in 0..2 {
        js("focus", "", 20).await?;
        cdp("Input.insertText", json!({"text": p})).await?;
        tokio::time::sleep(Duration::from_millis(500)).await;
        let got = js("edtext", "", 20).await?["text"].as_str().unwrap_or("").to_string();
        if squash(&got) == squash(p) {
            return Ok(());
        }
        // sai chu: xoa chu trong o nhap (giu anh), go lai
        let _ = js("cleartext", "", 20).await;
    }
    bail!("không gõ đúng được yêu cầu vào ô Gemini")
}

/// Bam Gui roi cho Gemini tra loi xong. Tra ve trang thai cau tra loi cuoi.
async fn send_wait(before: u64) -> Result<Value> {
    let t = Instant::now();
    loop {
        match js("send", "", 20).await {
            Ok(_) => break,
            Err(e) if e.to_string().contains("NUT_GUI_KHOA") && t.elapsed() < Duration::from_secs(30) => tokio::time::sleep(Duration::from_secs(2)).await,
            Err(e) => bail!("không bấm được Gửi trong Gemini ({e})"),
        }
    }
    let t = Instant::now();
    loop {
        tokio::time::sleep(Duration::from_secs(2)).await;
        if js("state", "", 20).await?["n"].as_u64().unwrap_or(0) > before {
            break;
        }
        if t.elapsed() > Duration::from_secs(30) {
            bail!("Gemini chưa nhận yêu cầu sau 30 giây");
        }
    }
    let t = Instant::now();
    let (mut same, mut prev) = (0, String::new());
    loop {
        tokio::time::sleep(Duration::from_secs(3)).await;
        let st = js("state", "", 20).await?;
        let working = st["working"].as_bool() == Some(true);
        let has_img = st["imgs"].as_array().is_some_and(|a| !a.is_empty());
        let key = format!("{}|{}", st["imgs"], st["text"]);
        same = if key == prev { same + 1 } else { 0 };
        prev = key;
        // xong: het "dang lam" va noi dung dung yen 2 lan (anh) / 4 lan (chi chu)
        if !working && ((has_img && same >= 1) || (!has_img && same >= 3 && !st["text"].as_str().unwrap_or("").is_empty())) {
            return Ok(st);
        }
        if t.elapsed() > Duration::from_secs(300) {
            bail!("Gemini làm quá 5 phút chưa ra ảnh");
        }
    }
}

/// Gemini tra chu ma khong co anh: het luot hay tu choi
fn no_image_error(text: &str) -> anyhow::Error {
    let t: String = text.trim_start_matches("Gemini đã nói").trim().chars().take(220).collect();
    let l = t.to_lowercase();
    if ["giới hạn", "hạn mức", "hết lượt", "limit", "quota", "thử lại sau", "try again later", "vào ngày mai", "tomorrow"].iter().any(|k| l.contains(k)) {
        fatal(format!("Gemini báo hết lượt tạo ảnh: \"{t}\""))
    } else {
        fatal(format!("Gemini không tạo ảnh, nó trả lời: \"{t}\""))
    }
}

fn next_name(dir: &Path) -> PathBuf {
    let mut k = 1;
    while ["png", "jpg", "webp"].iter().any(|e| dir.join(format!("ket-qua-{k}.{e}")).exists()) {
        k += 1;
    }
    dir.join(format!("ket-qua-{k}.png"))
}

/// Doi duoi file theo dinh dang that; tra (duong dan, rong, cao)
fn finalize(p: &Path) -> Result<(PathBuf, u32, u32)> {
    let bytes = std::fs::read(p)?;
    let fmt = image::guess_format(&bytes).map_err(|_| anyhow!("file tải về không phải ảnh"))?;
    let ext = match fmt {
        image::ImageFormat::Jpeg => "jpg",
        image::ImageFormat::WebP => "webp",
        _ => "png",
    };
    let (w, h) = image::load_from_memory(&bytes).map(|i| (i.width(), i.height())).map_err(|e| anyhow!("ảnh tải về hỏng: {e}"))?;
    let out = p.with_extension(ext);
    if out != p {
        std::fs::rename(p, &out)?;
    }
    Ok((out, w, h))
}

/// Luu anh ket qua: bam tai kich thuoc day du; khong duoc thi lay anh dang hien
async fn save(dir: &Path) -> Result<(PathBuf, u32, u32, &'static str)> {
    let target = next_name(dir);
    let _ = gemweb::download_done();
    gemweb::expect_download(target.clone());
    if js("download", "", 20).await.is_ok() {
        let t = Instant::now();
        // chua bat dau tai sau 15 giay -> bo, lay anh dang hien
        while t.elapsed() < Duration::from_secs(90) && (gemweb::download_started() || t.elapsed() < Duration::from_secs(15)) {
            if let Some((p, ok)) = gemweb::download_done() {
                let p = p.unwrap_or(target.clone());
                if ok && p.exists() {
                    if let Ok((f, w, h)) = finalize(&p) {
                        return Ok((f, w, h, "tải kích thước đầy đủ"));
                    }
                }
                break;
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    }
    gemweb::cancel_download();
    // du phong: anh dang hien trong khung
    let b = js("blob", "", 25).await.map_err(|e| anyhow!("không lấy được ảnh kết quả ({e})"))?;
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD.decode(b["b64"].as_str().unwrap_or("")).map_err(|_| anyhow!("ảnh kết quả hỏng"))?;
    if bytes.len() < 1000 {
        bail!("ảnh kết quả rỗng");
    }
    crate::paths::write_atomic(&target, &bytes)?;
    let (f, w, h) = finalize(&target)?;
    Ok((f, w, h, "ảnh đang hiển thị"))
}

/// Anh ket qua moi nhat cua viec (de sua tiep khi cuoc tro chuyen cu da mat)
pub fn latest_result(dir: &Path) -> Option<PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("ket-qua-")) && is_image(p))
        .max_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok())
}

async fn attempt(a: &Args, files: &[PathBuf], dir: &Path, cur: &mut Option<Cur>, allow_cont: bool) -> Result<String> {
    let st = js("status", "", 30).await.unwrap_or_default();
    let n_now = st["n"].as_u64().unwrap_or(0);
    let same = allow_cont && a.cont && n_now > 0 && st["host"] == "gemini.google.com" && cur.as_ref().is_some_and(|c| c.job == a.job && c.n == n_now);
    let mut files = files.to_vec();
    let before = if same {
        let _ = js("clear", "", 20).await;
        n_now
    } else {
        *cur = None;
        let n = fresh().await?;
        if a.cont {
            // cuoc cu da mat: sua tiep tu anh ket qua moi nhat cua viec
            match latest_result(dir) {
                Some(p) => files.insert(0, p),
                None if files.is_empty() => return Err(fatal("việc này chưa có ảnh kết quả nào để sửa tiếp")),
                None => {}
            }
        }
        n
    };
    let att0 = js("att", "", 20).await?["att"].as_u64().unwrap_or(0);
    attach(&files, att0).await?;
    type_prompt(&a.prompt).await?;
    let st = send_wait(before).await?;
    if !st["imgs"].as_array().is_some_and(|x| !x.is_empty()) {
        return Err(no_image_error(st["text"].as_str().unwrap_or("")));
    }
    let (f, w, h, how) = save(dir).await?;
    *cur = Some(Cur { job: a.job.clone(), n: js("state", "", 20).await.ok().and_then(|s| s["n"].as_u64()).unwrap_or(before + 1) });
    crate::paths::log_line("agentbot.log", &format!("Gemini chỉnh ảnh: việc {} xong {} ({w}x{h}, {how})", a.job, f.file_name().and_then(|n| n.to_str()).unwrap_or("")));
    Ok(format!("{}\nkích thước {w}x{h} · {how} · {}\n", f.display(), if same { "sửa tiếp cùng cuộc Gemini" } else { "cuộc Gemini mới (trò chuyện tạm thời)" }))
}

/// Chinh anh (1 vong). Tu thu lai 1 lan tu dau neu loi tam thoi.
pub async fn edit(a: &Args) -> Result<String> {
    if !job_ok(&a.job) {
        bail!("mã việc không hợp lệ (chỉ chữ, số, - _)");
    }
    if a.prompt.trim().is_empty() {
        bail!("thiếu --prompt");
    }
    if a.prompt.chars().count() > 4000 {
        bail!("prompt quá dài (tối đa 4000 ký tự)");
    }
    let dir = anh_tam().join(&a.job);
    std::fs::create_dir_all(&dir)?;
    let mut files = vec![];
    for f in &a.images {
        let p = PathBuf::from(f);
        if !p.is_absolute() || !p.is_file() || !is_image(&p) {
            bail!("ảnh không hợp lệ hoặc không có: {f}");
        }
        if std::fs::metadata(&p)?.len() > 30 * 1024 * 1024 {
            bail!("ảnh quá 30MB: {f}");
        }
        files.push(p);
    }
    if files.len() > 10 {
        bail!("tối đa 10 ảnh mỗi lần");
    }
    if files.is_empty() && !a.cont {
        bail!("thiếu --image (hoặc dùng --continue để sửa tiếp)");
    }
    let mut cur = lock().lock().await;
    gemweb::set_awake(900);
    let mut r = attempt(a, &files, &dir, &mut cur, true).await;
    if let Err(e) = &r {
        if !e.to_string().starts_with(FATAL) {
            crate::paths::log_line("agentbot.log", &format!("Gemini chỉnh ảnh: việc {} lỗi tạm ({e}), thử lại từ đầu", a.job));
            r = attempt(a, &files, &dir, &mut cur, false).await;
        }
    }
    gemweb::cancel_download();
    gemweb::set_awake(0);
    r.map_err(|e| anyhow!("{}", e.to_string().trim_start_matches(FATAL)))
}

/// Anh thu: nen xam nhat + hinh tron do
fn test_image(p: &Path) -> Result<()> {
    let mut im = image::RgbImage::from_pixel(800, 600, image::Rgb([240, 240, 235]));
    for (x, y, px) in im.enumerate_pixels_mut() {
        let (dx, dy) = (x as i64 - 400, y as i64 - 300);
        if dx * dx + dy * dy <= 150 * 150 {
            *px = image::Rgb([220, 30, 30]);
        }
    }
    im.save(p)?;
    Ok(())
}

/// Tu kiem tra: doi hinh tron do thanh xanh. Ghi state/gemini-selftest.json
pub async fn selftest() -> Result<String> {
    let dir = anh_tam().join("_selftest");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    let src = dir.join("goc.png");
    test_image(&src)?;
    let a = Args { job: "_selftest".into(), images: vec![src.to_string_lossy().into()], prompt: "Edit this image: change the red circle to a blue circle. Keep everything else identical.".into(), ..Default::default() };
    let t = Instant::now();
    let r = edit(&a).await.and_then(|out| {
        let f = PathBuf::from(out.lines().next().unwrap_or(""));
        let im = image::open(&f).map_err(|e| anyhow!("không mở được ảnh kết quả: {e}"))?.to_rgb8();
        let p = im.get_pixel(im.width() / 2, im.height() / 2);
        if p[2] as i32 <= p[0] as i32 + 40 {
            bail!("Gemini có trả ảnh nhưng không đổi màu như yêu cầu (tâm ảnh rgb {},{},{})", p[0], p[1], p[2]);
        }
        Ok(format!("Gemini chỉnh ảnh OK ({} giây, ảnh {}x{})", t.elapsed().as_secs(), im.width(), im.height()))
    });
    let (ok, msg) = match &r {
        Ok(m) => (true, m.clone()),
        Err(e) => (false, e.to_string()),
    };
    let _ = std::fs::write(crate::paths::state().join("gemini-selftest.json"), json!({"at": chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(), "ok": ok, "msg": msg}).to_string());
    crate::paths::log_line("agentbot.log", &format!("Gemini tự kiểm tra: {}", if ok { "OK" } else { "LỖI" }));
    r.map(|m| m + "\n")
}

/// Lenh tu CLI (qua zrpc "gem-image")
pub async fn rpc(arg: &str) -> Result<String> {
    let a: Args = serde_json::from_str(arg).map_err(|e| anyhow!("tham số sai: {e}"))?;
    if a.selftest {
        return selftest().await;
    }
    edit(&a).await
}

/// DCB: tu kiem tra moi sang (lan dau 3 phut sau khi mo; sau do moi ngay tu 7h). Hong 2 lan lien -> bao anh 1 cau.
pub async fn daily() {
    tokio::time::sleep(Duration::from_secs(180)).await;
    loop {
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        let last: Value = std::fs::read_to_string(crate::paths::state().join("gemini-selftest.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let tried_today = last["at"].as_str().is_some_and(|a| a.starts_with(&today));
        let hour: u32 = chrono::Local::now().format("%H").to_string().parse().unwrap_or(0);
        if !tried_today && hour >= 7 && crate::voice::live_active().is_none() {
            let mut r = selftest().await;
            if r.is_err() {
                tokio::time::sleep(Duration::from_secs(600)).await;
                r = selftest().await;
            }
            if let Err(e) = r {
                crate::busy::notify_owner(&format!("Chỉnh ảnh bằng Gemini trong DCB đang hỏng: {e}"));
            }
        }
        tokio::time::sleep(Duration::from_secs(1800)).await;
    }
}

/// Anh tam qua 7 ngay -> Thung rac (khong xoa vinh vien)
pub fn sweep_old() {
    let Ok(it) = std::fs::read_dir(anh_tam()) else { return };
    let cutoff = std::time::SystemTime::now() - Duration::from_secs(7 * 86400);
    for e in it.flatten() {
        let p = e.path();
        if !p.is_dir() {
            continue;
        }
        let newest = std::fs::read_dir(&p).ok().and_then(|d| d.flatten().filter_map(|f| f.metadata().ok()?.modified().ok()).max());
        let dir_t = std::fs::metadata(&p).and_then(|m| m.modified()).ok();
        let newest = newest.max(dir_t);
        if newest.is_some_and(|t| t < cutoff) {
            match crate::recycle::to_recycle_bin(&p) {
                Ok(()) => crate::paths::log_line("agentbot.log", &format!("Ảnh tạm quá 7 ngày → Thùng rác: {}", p.display())),
                Err(e) => crate::paths::log_line("agentbot.log", &format!("Không chuyển được ảnh tạm vào Thùng rác ({}): {e}", p.display())),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rules() {
        assert!(job_ok("20261215-091530") && job_ok("_selftest") && !job_ok("../x") && !job_ok("a b") && !job_ok(""));
        assert!(is_image(Path::new("a.JPG")) && is_image(Path::new("b.webp")) && !is_image(Path::new("c.exe")));
        assert!(no_image_error("Gemini đã nói Bạn đã đạt đến giới hạn tạo hình ảnh hôm nay").to_string().contains("hết lượt"));
        assert!(no_image_error("Gemini đã nói Tôi không thể giúp với yêu cầu này").to_string().contains("không tạo ảnh"));
        assert!(no_image_error("x").to_string().starts_with(FATAL));
    }
}
