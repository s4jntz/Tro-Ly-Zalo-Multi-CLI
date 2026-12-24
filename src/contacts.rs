//! Danh ba Google qua khung Google DA DANG NHAP cua DCB (anh 15/12/2026).
//! find / show chi doc. clear-birthday chi xoa TRUONG NGAY SINH (khong xoa nguoi lien he), can --because <id tin anh>,
//! ghi security.log, kiem lai sau khi luu.
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::time::Duration;

const BASE: &str = "https://contacts.google.com";

#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub id: String,
    pub text: String,
}

/// "people/c123" | "c123" | url .../person/c123 -> "c123"
pub fn norm_id(s: &str) -> Option<String> {
    let s = s.trim();
    let tail = s.rsplit(['/', ':']).next().unwrap_or(s);
    let tail = tail.split(['?', '#']).next().unwrap_or(tail);
    (tail.len() > 1 && tail.starts_with('c') && tail[1..].chars().all(|c| c.is_ascii_digit())).then(|| tail.to_string())
}

/// Ngay sinh trong chu cua trang nguoi lien he (None = khong co)
pub fn birthday_of(text: &str) -> Option<String> {
    let lines: Vec<&str> = text.lines().map(|l| l.trim()).filter(|l| !l.is_empty()).collect();
    for (i, l) in lines.iter().enumerate() {
        if (*l == "Sinh nhật" || *l == "Birthday") && i > 0 && lines[i - 1] == "cake" {
            return lines.get(i + 1).map(|v| v.split('•').next().unwrap_or(v).trim().to_string());
        }
    }
    None
}

/// Cac dong thong tin lien he (bo icon, ngay sinh, nhat ky sua) de so truoc / sau khi luu
pub fn info_lines(text: &str) -> Vec<String> {
    let start = text.find("Thông tin liên hệ").or_else(|| text.find("Contact details")).unwrap_or(0);
    let body = &text[start..];
    let end = body.find("Nhật ký chỉnh sửa").or_else(|| body.find("Edit history")).unwrap_or(body.len());
    let lines: Vec<&str> = body[..end].lines().map(|l| l.trim()).filter(|l| !l.is_empty()).collect();
    let mut out = vec![];
    let mut skip = false;
    for l in lines {
        if l == "cake" {
            skip = true; // icon + "Sinh nhật" + gia tri / "Them ngay sinh"
            continue;
        }
        if skip {
            if l == "Sinh nhật" || l == "Birthday" {
                continue;
            }
            skip = false;
            if l.contains('•') && (l.contains("Sinh nhật") || l.contains("Birthday")) || l == "Thêm ngày sinh" || l == "Add birthday" {
                continue;
            }
        }
        if l.chars().all(|c| c.is_ascii_lowercase() || c == '_') {
            continue; // ten icon (mail, phone_alt, content_copy...)
        }
        out.push(l.to_string());
    }
    out
}

/// Ten hien tren trang nguoi lien he (dong ngay truoc "Dang xem thong tin chi tiet ve ...")
fn name_of(text: &str) -> String {
    for l in text.lines() {
        for p in ["Đang xem thông tin chi tiết về ", "Viewing details for "] {
            if let Some(n) = l.trim().strip_prefix(p) {
                return n.trim().to_string();
            }
        }
    }
    String::new()
}

async fn page_text() -> Result<String> {
    let r = crate::gweb::rpc(&json!({"op": "text", "max": 20000}).to_string()).await?;
    Ok(r)
}

async fn open_person(id: &str) -> Result<String> {
    crate::gweb::open(&format!("{BASE}/person/{id}")).await?;
    // cho trang ve noi dung nguoi lien he
    for _ in 0..20 {
        let t = page_text().await?;
        if !name_of(&t).is_empty() {
            return Ok(t);
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    bail!("không mở được người liên hệ {id} (có thể không có trong danh bạ của tài khoản Google trong DCB)")
}

pub async fn find(q: &str) -> Result<Vec<Hit>> {
    let q = q.trim();
    if q.is_empty() {
        bail!("thiếu tên cần tìm");
    }
    let enc: String = q.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    crate::gweb::open(&format!("{BASE}/search/{enc}")).await?;
    let mut items = Value::Null;
    for _ in 0..16 {
        tokio::time::sleep(Duration::from_millis(500)).await;
        let r = crate::gweb::step("find", json!({"sel": "[data-id]", "attrs": ["data-id"], "max": 30}), "").await?;
        if r["items"].as_array().is_some_and(|a| !a.is_empty()) {
            items = r["items"].clone();
            break;
        }
    }
    let mut out = vec![];
    for it in items.as_array().cloned().unwrap_or_default() {
        let raw = it["attrs"]["data-id"].as_str().unwrap_or("");
        // bo ten icon va chu cua nut thao tac trong hang ket qua
        let mut text = it["text"].as_str().unwrap_or("").to_string();
        for junk in ["drag_indicator", "content_copy", "star_outline", "more_vert", "Thêm vào mục ưa thích", "Chỉnh sửa liên hệ", "Thao tác khác", "edit"] {
            text = text.replace(junk, " ");
        }
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if let Some(id) = norm_id(raw) {
            if !out.iter().any(|h: &Hit| h.id == id) {
                out.push(Hit { id, text });
            }
        }
    }
    Ok(out)
}

async fn resolve(who: &str) -> Result<String> {
    if let Some(id) = norm_id(who) {
        return Ok(id);
    }
    let hits = find(who).await?;
    let want = who.trim().to_lowercase();
    let exact: Vec<&Hit> = hits.iter().filter(|h| h.text.to_lowercase().starts_with(&want)).collect();
    match (exact.len(), hits.len()) {
        (1, _) => Ok(exact[0].id.clone()),
        (_, 1) => Ok(hits[0].id.clone()),
        (_, 0) => bail!("không tìm thấy \"{who}\" trong danh bạ"),
        _ => bail!("\"{who}\" khớp {} người, dùng id:\n{}", hits.len(), hits.iter().map(|h| format!("  people/{}  {}", h.id, h.text)).collect::<Vec<_>>().join("\n")),
    }
}

pub async fn show(who: &str) -> Result<String> {
    let id = resolve(who).await?;
    let t = open_person(&id).await?;
    Ok(format!("people/{id}  {}\nngày sinh: {}\n", name_of(&t), birthday_of(&t).unwrap_or_else(|| "(không có)".into())))
}

/// Bam nut theo nhan (thu lan luot tieng Viet / tieng Anh), dung o nhan dau tien bam duoc
async fn btn(arias: &[&str], because: &str) -> Result<Value> {
    let mut last = anyhow::anyhow!("không có nhãn");
    for a in arias {
        match crate::gweb::step("click", json!({"sel": "button,[role=button]", "aria": a, "nth": 0}), because).await {
            Ok(v) => return Ok(v),
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// Chi xoa truong ngay sinh: Chinh sua -> Xoa ngay sinh -> Luu -> mo lai kiem tra
pub async fn clear_birthday(who: &str, because: &str) -> Result<String> {
    if !crate::daemon::valid_owner_order(because) {
        bail!("cần --because <id tin của anh> (tin thật của anh trong hộp tin)");
    }
    let id = resolve(who).await?;
    let t = open_person(&id).await?;
    let name = name_of(&t);
    let Some(bd) = birthday_of(&t) else {
        return Ok(format!("people/{id}  {name}: không có ngày sinh, không cần xoá\n"));
    };
    btn(&["Chỉnh sửa", "Edit"], because).await.context("không bấm được nút Chỉnh sửa")?;
    tokio::time::sleep(Duration::from_millis(1200)).await;
    if let Err(e) = btn(&["Xoá ngày sinh", "Xóa ngày sinh", "Remove birthday"], because).await {
        // khong luu gi: mo lai trang (bo form dang sua)
        let _ = crate::gweb::open(&format!("{BASE}/person/{id}")).await;
        bail!("không thấy nút Xoá ngày sinh trong form sửa ({e}); chưa thay đổi gì");
    }
    tokio::time::sleep(Duration::from_millis(500)).await;
    btn(&["Lưu", "Save"], because).await.context("không bấm được nút Lưu")?;
    tokio::time::sleep(Duration::from_millis(2500)).await;
    let after = open_person(&id).await?;
    if let Some(still) = birthday_of(&after) {
        bail!("đã bấm Lưu nhưng {name} vẫn còn ngày sinh {still} — kiểm lại");
    }
    // Google co the "chuan hoa" truong khac khi luu form (vd. mat tinh trong dia chi): so truoc / sau, bao ro
    let (b, a) = (info_lines(&t), info_lines(&after));
    let lost: Vec<&String> = b.iter().filter(|l| !a.contains(l)).collect();
    let added: Vec<&String> = a.iter().filter(|l| !b.contains(l)).collect();
    let warn = if lost.is_empty() && added.is_empty() {
        String::new()
    } else {
        format!(
            "\nCẢNH BÁO: khi lưu, Google đổi thêm thông tin khác của {name}:\n  trước: {}\n  sau:   {}",
            lost.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(" | "),
            added.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(" | ")
        )
    };
    crate::paths::log_line("security.log", &format!("danh bạ Google: xoá ngày sinh ({bd}) của {name} (people/{id}), giữ nguyên người liên hệ (lệnh {because}){}", warn.replace('\n', " ")));
    Ok(format!("people/{id}  {name}: đã xoá ngày sinh {bd} (đã mở lại kiểm tra: không còn). Người liên hệ giữ nguyên.{warn}\n"))
}

pub async fn rpc(op: &str, arg: &str) -> Result<String> {
    let a: Value = serde_json::from_str(arg).unwrap_or_default();
    let who = a["who"].as_str().unwrap_or("");
    match op {
        "contacts-find" => {
            let hits = find(who).await?;
            if hits.is_empty() {
                return Ok(format!("không tìm thấy \"{who}\"\n"));
            }
            Ok(hits.iter().map(|h| format!("people/{}  {}\n", h.id, h.text)).collect())
        }
        "contacts-show" => show(who).await,
        "contacts-clear-birthday" => clear_birthday(who, a["because"].as_str().unwrap_or("")).await,
        _ => bail!("lệnh danh bạ lạ"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parse() {
        assert_eq!(norm_id("people/c1000000000000000001").as_deref(), Some("c1000000000000000001"));
        assert_eq!(norm_id("https://contacts.google.com/person/c12?x=1").as_deref(), Some("c12"));
        assert_eq!(norm_id("Nguyen Van A"), None);
        let t = "Thông tin liên hệ\nmaps\nĐịa chỉ\ncake\nSinh nhật\n2 tháng 3, 1990•Sinh nhật\nNhật ký chỉnh sửa\nĐang xem thông tin chi tiết về Trần Văn Bình\n";
        assert_eq!(birthday_of(t).as_deref(), Some("2 tháng 3, 1990"));
        assert_eq!(name_of(t), "Trần Văn Bình");
        assert_eq!(birthday_of("Thông tin liên hệ\nmail\nThêm email\n"), None);
        let before = "Thông tin liên hệ\nmaps\nĐịa chỉ\nPhố Mẫu\nThành Phố Mẫu, Tỉnh Mẫu 0000\nVietnam\ncake\nSinh nhật\n2 tháng 3, 1990•Sinh nhật\nNhật ký chỉnh sửa\nLần chỉnh sửa gần đây nhất•1 thg 1\n";
        let after = "Thông tin liên hệ\nmaps\nĐịa chỉ\nPhố Mẫu\nThành Phố Mẫu\n0000\nVN\ncake\nThêm ngày sinh\nNhật ký chỉnh sửa\nLần chỉnh sửa gần đây nhất•Hôm nay\n";
        let (b, a) = (info_lines(before), info_lines(after));
        assert!(b.contains(&"Thành Phố Mẫu, Tỉnh Mẫu 0000".to_string()) && !b.iter().any(|l| l.contains("1990")));
        assert!(!a.iter().any(|l| l.contains("ngày sinh")));
        let same = "Thông tin liên hệ\nphone_alt\n+84000\ncake\nSinh nhật\n1 tháng 1, 2000•Sinh nhật\nNhật ký chỉnh sửa\n";
        let same2 = "Thông tin liên hệ\nphone_alt\n+84000\ncake\nThêm ngày sinh\nNhật ký chỉnh sửa\n";
        assert_eq!(info_lines(same), info_lines(same2));
    }
}
