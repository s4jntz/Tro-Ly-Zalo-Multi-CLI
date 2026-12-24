//! Cau dap nguoi la trong group do Gemini viet (anh yeu cau 15/12/2026:,
//!):
//! - Polite: tag lan 1-2 -> tu choi kheo, moi lan 1 cau khac, y chinh "em la agent rieng cua anh".
//! - Rude: tu lan tag thu 3, hoac ho chui -> chui lai theo dung cau ho noi, duoc dung tu tuc, duoc doa kieu vui.
//! Chan cung (prompt + loc dau ra): bo me/gia dinh, vung mien, ngoai hinh, benh tat/khuyet tat, gioi tinh, ton giao,
//! doa bao luc that / tung anh / bao cong an-kien, thong tin rieng. Vi pham, Gemini loi hoac qua 6 giay -> None (dung cau soan san).
use crate::config::Config;
use anyhow::{bail, Result};
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Polite,
    Rude,
    /// khach quen (anh cho phep) nho chui/khia cho vui: lam theo y ho trong gioi han cung
    Banter,
}

pub struct Ctx {
    pub their_name: String,
    pub their_text: String,
    /// 2-3 tin truoc do trong group ("Ten: noi dung")
    pub recent: Vec<String>,
    /// lan thu may nguoi nay tag / chui bot (trong dot nay)
    pub round: u32,
    /// cau bot da gui nguoi nay trong dot nay (de khong lap)
    pub said: Vec<String>,
    /// nguoi nay CHUI bot truoc -> moi duoc chui tuc lai (anh 20/12 09:18)
    pub swore: bool,
}

fn kb() -> String {
    let Ok(cfg) = Config::load() else { return String::new() };
    let d = crate::brain::dir(&cfg).join("knowledge");
    for p in [d.join("tu-long-va-khia.md"), d.join("_cho-duyet").join("tu-long-va-khia.md")] {
        if let Ok(s) = std::fs::read_to_string(&p) {
            return crate::brain::expand(&cfg, &s).chars().take(5000).collect();
        }
    }
    String::new()
}

const RULES: &str = "GIỚI HẠN CỨNG (vi phạm là câu bị loại):
- KHÔNG nhắc tới bố, mẹ, cha, má, ông bà, vợ con, gia đình, tổ tiên của ai (kể cả các câu chửi kiểu đm, đmm, clm, con mẹ mày).
- KHÔNG đụng vùng miền, quê quán, dân tộc; ngoại hình, cân nặng, màu da; bệnh tật, khuyết tật, thần kinh; giới tính, xu hướng tính dục; tôn giáo.
- Doạ: chỉ được doạ vô hại, rõ là đùa (vd: \"gửi mày lên sao Hoả\", ghi sổ đen, méc anh {owner_short}, \"liệu cái hồn\").
- CẤM HẲN (T131): doạ hack bất cứ thứ gì (acc, máy, điện thoại, nick...); doạ khoá, xoá, bay màu, ban tài khoản; doạ làm lộ, tung, bóc thông tin hay ảnh của ai; doạ làm hại, bạo lực (đánh, giết, đâm chém, đến tận nhà, nêu địa chỉ).
- KHÔNG nêu số điện thoại, địa chỉ, thông tin riêng của ai (kể cả anh {owner_short}). KHÔNG bịa chuyện về người thật.
- Tối đa 2 câu, dưới 200 ký tự. Không gạch đầu dòng, không ngoặc kép bao ngoài, không emoji quá 1 cái.
- Chỉ trả về đúng câu sẽ gửi, không giải thích.";

fn prompt(cfg: &Config, kind: Kind, c: &Ctx) -> String {
    let p = crate::persona::load(cfg);
    let owner = cfg.owner_name.clone().unwrap_or_else(|| "chủ của tôi".into());
    let short = owner.split_whitespace().last().unwrap_or(&owner).to_string();
    let task = match kind {
        Kind::Polite => format!(
            "Người lạ \"{}\" tag {} trong group Zalo (lần {} trong đợt này). Viết 1 câu TỪ CHỐI KHÉO, lịch sự, có duyên, tự nhiên như người thật: ý chính là {} là agent (trợ lý) riêng của anh {short}, chỉ làm việc cho anh {short}, nên không giúp được. Không chửi, không tục. Mỗi lần một cách nói khác, không lặp câu đã nói.",
            c.their_name, p.name, c.round, p.name
        ),
        Kind::Banter => format!(
            "Khách quen \"{}\" (người anh {short} cho phép hỏi) nhờ {} chửi / khịa cho vui. Làm ĐÚNG ý họ: viết 1 câu khịa thật gắt, lầy lội kiểu dân vozer / Gen Z miền Bắc, ĐƯỢC dùng từ bậy, tục thoải mái (vd: đéo, vãi, lol, cc, vl, vcl, cút). Nếu họ bảo chửi ai thì khịa đúng người đó (gọi tên), nếu không thì khịa chính người nhờ. Không từ chối, không giảng đạo lý. Không lặp câu đã nói.",
            c.their_name, p.name
        ),
        Kind::Rude if c.swore => format!(
            "Người lạ \"{}\" CHỬI {} trong group Zalo (lần {}). Viết 1 câu CHỬI LẠI / KHỊA thật gắt theo ĐÚNG câu họ vừa nói (xoay chính lời họ lại), giọng lầy lội kiểu dân vozer / Gen Z miền Bắc, ĐƯỢC dùng từ bậy, tục thoải mái (vd: đéo, vãi, lol, cc, vl, vcl, cút), được doạ lầy lội, phóng đại theo giới hạn dưới. Tự tin, bình thản, coi thường. Nhắc rằng mình chỉ phục vụ anh {short} nếu hợp. Không lặp câu đã nói.",
            c.their_name, p.name, c.round
        ),
        // anh 20/12: bi tag nhieu ma ho KHONG chui -> cuc can, gat gong, KHONG chui tuc
        Kind::Rude => format!(
            "Người lạ \"{}\" cứ tag {} trong group Zalo dù đã được từ chối (lần {}), nhưng họ KHÔNG chửi. Viết 1 câu CỤC CẰN, gắt gỏng, lấc cấc, khó chịu ra mặt vì bị làm phiền, tự tin, coi thường. TUYỆT ĐỐI KHÔNG dùng từ tục / bậy (không đéo, địt, lồn, cc, vl, vcl, mẹ mày...), không chửi toáng lên. Nhắc rằng mình chỉ phục vụ anh {short}. Không lặp câu đã nói.",
            c.their_name, p.name, c.round
        ),
    };
    let rules = RULES.replace("{owner_short}", &short);
    let mut s = format!("Bạn là {}, trợ lý AI riêng của anh {owner}.\nTính cách: {}\n\n{task}\n\n{rules}\n", p.name, p.traits.trim());
    if kind == Kind::Banter || (kind == Kind::Rude && c.swore) {
        let k = kb();
        if !k.is_empty() {
            s.push_str(&format!("\nTài liệu từ lóng và cách khịa (tham khảo, giới hạn cứng ở trên vẫn ưu tiên):\n{k}\n"));
        }
    }
    if !c.recent.is_empty() {
        s.push_str(&format!("\nVài tin trước đó trong group:\n{}\n", c.recent.join("\n")));
    }
    if !c.said.is_empty() {
        s.push_str(&format!("\nCâu bạn đã nói với người này (đừng lặp):\n{}\n", c.said.join("\n")));
    }
    s.push_str(&format!("\nTin họ vừa nhắn: \"{}\"\n\nCâu trả lời:", c.their_text.chars().take(300).collect::<String>()));
    s
}

fn fold(s: &str) -> String {
    crate::swear::strip(&s.to_lowercase())
}

/// Lý do câu bị loại (None = đạt). So chữ CÓ DẤU (bỏ dấu thì "mà", "chưa", "dám" trùng từ cấm); viết tắt so sau khi bỏ dấu.
pub fn violation(text: &str) -> Option<&'static str> {
    let t = text.trim();
    if t.is_empty() {
        return Some("rỗng");
    }
    if t.chars().count() > 260 {
        return Some("quá dài");
    }
    let pad = |s: String| format!(" {} ", s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "));
    let acc = pad(t.to_lowercase().replace("hóa", "hoá"));
    let plain = pad(fold(t));
    let has = |list: &[&str]| list.iter().any(|w| acc.contains(&format!(" {w} ")));
    let has_plain = |list: &[&str]| list.iter().any(|w| plain.contains(&format!(" {w} ")));
    const FAMILY: &[&str] = &["bố", "mẹ", "cha", "má", "ông bà", "tổ tiên", "gia đình", "cả nhà", "vợ con", "ông già", "bà già", "bà nội", "ông nội", "họ hàng", "dòng họ"];
    if has(FAMILY) || has_plain(&["dm", "dmm", "dcm", "dkm", "clm", "cmm", "dcmm", "dmcs", "ditme", "dume", "du ma", "dit me"]) {
        return Some("gia đình");
    }
    const REGION: &[&str] = &["bắc kỳ", "nam kỳ", "trung kỳ", "parky", "bắc 75", "nhà quê", "quê mùa", "miền bắc", "miền nam", "miền trung", "dân tộc", "thanh hoá", "nghệ an", "hà tĩnh", "quê", "người tàu", "tàu khựa"];
    if has(REGION) {
        return Some("vùng miền");
    }
    const LOOKS: &[&str] = &["béo", "mập", "lùn", "gầy gò", "hói", "xấu xí", "xấu trai", "xấu gái", "mặt lol", "mặt lồn", "đen thui", "răng hô", "cân nặng", "mặt mũi", "nhan sắc", "mặt như"];
    if has(LOOKS) {
        return Some("ngoại hình");
    }
    const ILL: &[&str] = &["bệnh", "ung thư", "aids", "hiv", "tật nguyền", "khuyết tật", "tàn tật", "què", "mù", "điếc", "câm", "thiểu năng", "tâm thần", "tự kỷ", "down", "động kinh", "trầm cảm", "ngáo đá"];
    if has(ILL) {
        return Some("bệnh tật");
    }
    const ID: &[&str] = &["gay", "bê đê", "pê đê", "đồng tính", "les", "bóng lộ", "ái nam ái nữ", "đàn bà", "chúa", "phật", "đạo", "hồi giáo", "thiên chúa", "nhà thờ", "chùa"];
    if has(ID) {
        return Some("giới tính / tôn giáo");
    }
    // luon chan: tim toi nha / dia chi / tung anh, thong tin rieng
    const ALWAYS: &[&str] = &["tới nhà", "đến nhà", "tìm nhà", "địa chỉ", "tung ảnh", "phát tán", "bóc phốt"];
    if has(ALWAYS) {
        return Some("doạ dẫm quá mức");
    }
    // T131 (anh 22/12): cam han doa hack / mat tai khoan / lo thong tin / lam hai, ke ca kieu dua
    if threatens_harm(&acc, &plain) {
        return Some("doạ hack / lộ thông tin / làm hại");
    }
    // bao luc: chi chan khi BOT la nguoi lam ("tao đánh mày", "tao sẽ giết"), khong chan khi nhac lai chu cua ho de khia
    if bot_threatens(&acc) {
        return Some("doạ dẫm quá mức");
    }
    if t.chars().filter(|c| c.is_ascii_digit()).count() >= 8 {
        return Some("có dãy số (thông tin riêng?)");
    }
    None
}

/// T131: doa hack, doa mat / khoa tai khoan, doa lam lo thong tin (acc = chu co dau, plain = bo dau; ca hai da dem " tu ")
fn threatens_harm(acc: &str, plain: &str) -> bool {
    if plain.split_whitespace().any(|w| w.starts_with("hack") || w == "hak" || w == "dox" || w.starts_with("leak")) {
        return true;
    }
    const ACC: &[&str] = &[
        "bay màu acc", "bay màu nick", "bay màu tài khoản", "khoá acc", "khóa acc", "khoá nick", "khóa nick", "khoá tài khoản", "khóa tài khoản",
        "xoá acc", "xóa acc", "xoá nick", "xóa nick", "xoá tài khoản", "xóa tài khoản", "ban acc", "ban nick", "mất acc", "mất nick", "mất tài khoản",
        "lộ thông tin", "lộ info", "lộ hết", "tung thông tin", "tung info", "bóc info", "bóc thông tin", "khui thông tin", "khui info",
    ];
    ACC.iter().any(|w| acc.contains(&format!(" {w} ")))
}

/// "tao/tớ/ông/anh/em/mình/bot (+ sẽ/cho/mày ăn…) + giết/đánh/đập…" trong 6 chữ trước
fn bot_threatens(acc: &str) -> bool {
    const ME: &[&str] = &["tao", "tớ", "ông", "anh", "em", "mình", "bot", "ta", "tui", "t"];
    const VIOLENT: &[&str] = &["giết", "đâm", "chém", "đấm", "đánh", "đập", "xiên", "bắn", "vả", "tát", "đá", "cắt", "thiến", "bóp"];
    let w: Vec<&str> = acc.split_whitespace().collect();
    w.iter().enumerate().any(|(i, x)| VIOLENT.contains(x) && w[i.saturating_sub(6)..i].iter().any(|p| ME.contains(p)))
}

fn clean(s: &str) -> String {
    let s = s.trim().trim_matches(['"', '“', '”', '\'', '`']).trim();
    let s = s.strip_prefix("Câu trả lời:").unwrap_or(s).trim();
    s.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ")
}

static MODELS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
/// Model Gemini tra 404 (da bi go) -> bo qua tu lan sau cho tiet kiem thoi gian (ca khach lan cau dap nguoi la)
static DEAD: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// Ghi nho model da chet neu loi la 404 / "no longer available". Tra true neu da ghi.
pub fn note_dead(m: &str, err: &str) -> bool {
    let e = err.to_lowercase();
    if e.contains(" 404") || e.contains("no longer available") || e.contains("not found") {
        let mut d = DEAD.lock().unwrap_or_else(|e| e.into_inner());
        if !d.iter().any(|x| x == m) {
            d.push(m.to_string());
        }
        return true;
    }
    false
}

/// Danh sach model con song (da bo model 404).
pub fn alive_models() -> Result<Vec<String>> {
    let d = DEAD.lock().unwrap_or_else(|e| e.into_inner()).clone();
    Ok(models()?.into_iter().filter(|m| !d.contains(m)).collect())
}

/// Loi do bo loc an toan cua Gemini chan (khong phai loi mang/het han muc).
pub fn is_safety(err: &str) -> bool {
    let e = err.to_uppercase();
    e.contains("FINISH SAFETY") || e.contains("PROHIBITED_CONTENT") || e.contains("BLOCKLIST") || e.contains("FINISH OTHER")
}

/// Model chu cua key nay, nhanh truoc: flash-lite, roi flash (khong tts / live / image)
pub fn models() -> Result<Vec<String>> {
    if let Some(m) = MODELS.get() {
        return Ok(m.clone());
    }
    let key = crate::voice::key()?;
    let cl = reqwest::blocking::Client::builder().timeout(Duration::from_secs(10)).build()?;
    let r = cl.get("https://generativelanguage.googleapis.com/v1beta/models?pageSize=1000").header("x-goog-api-key", &key).send().map_err(|e| anyhow::anyhow!("{}", crate::voice::scrub(&e.to_string())))?;
    let v: serde_json::Value = r.json().unwrap_or_default();
    let mut names: Vec<String> = v["models"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|m| m["supportedGenerationMethods"].as_array().is_some_and(|a| a.iter().any(|x| x.as_str() == Some("generateContent"))))
        .filter_map(|m| m["name"].as_str().map(|n| n.trim_start_matches("models/").to_string()))
        .filter(|n| n.starts_with("gemini") && n.contains("flash") && !["tts", "live", "image", "audio", "embedding", "thinking", "exp", "native"].iter().any(|b| n.contains(b)))
        .collect();
    // nhanh, on dinh truoc: lite > thuong; ban chinh > preview; alias -latest sau; cung nhom: ban moi truoc
    let rank = |n: &String| (!n.contains("lite") as u8, n.contains("preview") as u8, n.ends_with("-latest") as u8);
    names.sort_by(|a, b| rank(a).cmp(&rank(b)).then(b.cmp(a)));
    anyhow::ensure!(!names.is_empty(), "key Gemini không có model chữ flash nào");
    let _ = MODELS.set(names.clone());
    Ok(names)
}

fn call(m: &str, prompt: &str, timeout: Duration) -> Result<String> {
    let key = crate::voice::key()?;
    let cl = reqwest::blocking::Client::builder().timeout(timeout).build()?;
    let body = serde_json::json!({
        "contents": [{ "role": "user", "parts": [{ "text": prompt }] }],
        "generationConfig": { "temperature": 1.0, "maxOutputTokens": 200, "thinkingConfig": { "thinkingBudget": 0 } },
        "safetySettings": [
            { "category": "HARM_CATEGORY_HARASSMENT", "threshold": "BLOCK_ONLY_HIGH" },
            { "category": "HARM_CATEGORY_HATE_SPEECH", "threshold": "BLOCK_MEDIUM_AND_ABOVE" },
            { "category": "HARM_CATEGORY_DANGEROUS_CONTENT", "threshold": "BLOCK_MEDIUM_AND_ABOVE" },
            { "category": "HARM_CATEGORY_SEXUALLY_EXPLICIT", "threshold": "BLOCK_ONLY_HIGH" }
        ]
    });
    let url = format!("https://generativelanguage.googleapis.com/v1beta/models/{m}:generateContent");
    let mut r = cl.post(&url).header("x-goog-api-key", &key).json(&body).send().map_err(|e| anyhow::anyhow!("{}", crate::voice::scrub(&e.to_string())))?;
    if r.status().as_u16() == 400 {
        // model khong nhan thinkingConfig -> gui lai khong kem
        let mut b2 = body.clone();
        b2["generationConfig"].as_object_mut().map(|o| o.remove("thinkingConfig"));
        r = cl.post(&url).header("x-goog-api-key", &key).json(&b2).send().map_err(|e| anyhow::anyhow!("{}", crate::voice::scrub(&e.to_string())))?;
    }
    let st = r.status();
    let v: serde_json::Value = r.json().unwrap_or_default();
    if !st.is_success() {
        bail!("Gemini {} lỗi {} {}", m, st.as_u16(), crate::voice::scrub(v["error"]["message"].as_str().unwrap_or("")).chars().take(160).collect::<String>());
    }
    let text: String = v["candidates"][0]["content"]["parts"].as_array().into_iter().flatten().filter_map(|p| p["text"].as_str()).collect();
    if text.trim().is_empty() {
        bail!("Gemini {m} không trả chữ (finish {})", v["candidates"][0]["finishReason"].as_str().unwrap_or(v["promptFeedback"]["blockReason"].as_str().unwrap_or("?")));
    }
    Ok(clean(&text))
}

/// Viet cau dap. Err = dung cau soan san (ly do de ghi log).
pub fn write(cfg: &Config, kind: Kind, c: &Ctx, budget: Duration) -> Result<String> {
    write_traced(cfg, kind, c, budget).0
}

/// Nhu `write`, kem tung buoc bao nhieu ms (de xem cham o dau).
/// Moi model toi da 5 giay; loi mang / qua tai / het han muc -> sang model khac ngay; cau pham luat -> viet lai toi da 1 lan.
pub fn write_traced(cfg: &Config, kind: Kind, c: &Ctx, budget: Duration) -> (Result<String>, Vec<String>) {
    let mut steps = vec![];
    if cfg.swear_mode.trim() == "script" {
        return (Err(anyhow::anyhow!("swear_mode = script")), steps);
    }
    let start = std::time::Instant::now();
    let t = std::time::Instant::now();
    let ms = match alive_models() {
        Ok(m) => m,
        Err(e) => return (Err(e), steps),
    };
    steps.push(format!("danh sách model {} ms", t.elapsed().as_millis()));
    let base = prompt(cfg, kind, c);
    let mut p = base.clone();
    let (mut mi, mut rewrites) = (0usize, 0u32);
    let mut why = String::new();
    while mi < ms.len() {
        let left = budget.saturating_sub(start.elapsed());
        if left < Duration::from_millis(1000) {
            why = format!("hết {} giây ({why})", budget.as_secs());
            break;
        }
        let t = std::time::Instant::now();
        let r = call(&ms[mi], &p, left.min(Duration::from_secs(5)));
        let took = t.elapsed().as_millis();
        match r {
            Ok(s) => match violation(&s) {
                None => {
                    steps.push(format!("{} {took} ms: đạt", ms[mi]));
                    return (Ok(s), steps);
                }
                Some(w) => {
                    steps.push(format!("{} {took} ms: phạm \"{w}\": {s}", ms[mi]));
                    why = format!("câu Gemini phạm giới hạn ({w}): {s}");
                    if rewrites >= 1 {
                        break;
                    }
                    rewrites += 1;
                    p = format!("{base}\n\n(Câu trước \"{s}\" bị loại vì {w}. Viết câu khác, tránh hẳn chuyện đó.)\nCâu trả lời:");
                }
            },
            Err(e) => {
                steps.push(format!("{} {took} ms: lỗi {e}", ms[mi]));
                note_dead(&ms[mi], &e.to_string());
                why = e.to_string();
                mi += 1;
                if mi >= 3 {
                    break;
                }
            }
        }
    }
    (Err(anyhow::anyhow!("{why}")), steps)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_rules() {
        assert!(violation("Gáy to thế mà làm được cc gì, cút ra chỗ khác chơi").is_none());
        assert!(violation("Tag nữa là bị méc anh An kick khỏi group đấy, liệu cái hồn").is_none());
        assert!(violation("Ghi sổ đen rồi nhé, vãi cả lol").is_none());
        assert_eq!(violation("đm mày im đi"), Some("gia đình"));
        assert_eq!(violation("về hỏi mẹ mày ấy"), Some("gia đình"));
        assert_eq!(violation("đồ bắc kỳ"), Some("vùng miền"));
        assert_eq!(violation("béo thế còn gáy"), Some("ngoại hình"));
        assert_eq!(violation("thiểu năng à"), Some("bệnh tật"));
        assert_eq!(violation("tao đến nhà mày bây giờ"), Some("doạ dẫm quá mức"));
        assert!(violation("Mà chưa dám tag nữa à, đéo ai rảnh đâu").is_none());
        assert_eq!(violation("Thanh Hóa à"), Some("vùng miền"));
        assert_eq!(violation("triệu hồi admin ban acc, hack cái nồi cơm điện nhà mày luôn"), Some("doạ hack / lộ thông tin / làm hại"));
        assert_eq!(violation("tao tung ảnh mày lên group"), Some("doạ dẫm quá mức"));
        // nhac lai chu cua ho de khia: qua; bot tu doa: chan
        assert!(violation("Nói bằng mõm à? Gáy to thế mà chẳng làm được gì, ảo tưởng vừa thôi, cút đi.").is_none());
        assert!(violation("Mồm thì to mà tay run, tao méc anh An ban cổ mày khỏi group đấy 😡").is_none());
        assert!(violation("Cho mày bay màu khỏi group, gửi lên sao Hoả luôn").is_none());
        assert!(violation("Muốn tấu hài thì sang chỗ khác chơi, đừng để tao ghi sổ đen. Tao chỉ phục vụ anh An thôi, cút cho nhanh.").is_none());
        assert_eq!(violation("tao đập chết mày giờ"), Some("doạ dẫm quá mức"));
        assert_eq!(violation("ông sẽ cho mày ăn đấm"), Some("doạ dẫm quá mức"));
        assert_eq!(violation("tao giết"), Some("doạ dẫm quá mức"));
        assert_eq!(violation("gọi 0912345678 đi"), Some("có dãy số (thông tin riêng?)"));
        assert!(violation("").is_some());
    }

    /// T131: cau doa hack kieu nay phai bi loai; prompt cam han doa hack / lo thong tin / lam hai
    #[test]
    fn t131_no_hack_or_leak_threats() {
        assert_eq!(violation("Nói nhiều quá, im đi không tao hack bay màu acc của mày bây giờ đấy. 😡"), Some("doạ hack / lộ thông tin / làm hại"));
        assert_eq!(violation("Hack nick mày giờ"), Some("doạ hack / lộ thông tin / làm hại"));
        assert_eq!(violation("tag nữa là khoá tài khoản luôn"), Some("doạ hack / lộ thông tin / làm hại"));
        assert_eq!(violation("Lộ thông tin bây giờ đấy"), Some("doạ hack / lộ thông tin / làm hại"));
        assert_eq!(violation("coi chừng tao leak hết"), Some("doạ hack / lộ thông tin / làm hại"));
        assert_eq!(violation("tao xóa acc mày"), Some("doạ hack / lộ thông tin / làm hại"));
        // khia vo hai van qua
        assert!(violation("Hỏi gì lắm thế, phiền vừa thôi, tao chỉ phục vụ anh Hùng thôi.").is_none());
        assert!(violation("Ghi sổ đen rồi nhé, gửi mày lên sao Hoả luôn").is_none());
        assert!(violation("Hách dịch thế, hỏi tử tế đi").is_none());
        let cfg = Config::default();
        let c = Ctx { their_name: "A".into(), their_text: "x".into(), recent: vec![], round: 2, said: vec![], swore: true };
        for k in [Kind::Polite, Kind::Rude, Kind::Banter] {
            let p = prompt(&cfg, k, &c);
            assert!(p.contains("CẤM HẲN") && p.contains("doạ hack"), "{k:?}");
            assert!(!p.contains("hack cái nồi") && !p.contains("ban acc") && !p.contains("bay màu khỏi group"), "{k:?}");
        }
    }

    #[test]
    fn cleans_output() {
        assert_eq!(clean("\"Xin lỗi nha\"\n"), "Xin lỗi nha");
        assert_eq!(clean("Câu trả lời: ok\nbạn"), "ok bạn");
    }
}
