//! Nhan dien tin chui bay / xuc pham (tieng Viet co dau, khong dau, viet tat).
//! Dung cho tin NGUOI KHAC tag bot / tra loi tin bot trong group.
//! Tranh bat nham: tu khong dau de nham nghia (ngu = ngủ, lon = lớn, cac = các, deo = đeo, buoi = buổi)
//! chi tinh khi viet CO DAU dung tu tuc.

/// Bo dau tieng Viet (đ -> d), chu thuong
pub fn strip(s: &str) -> String {
    const SRC: &str = "àáạảãâầấậẩẫăằắặẳẵèéẹẻẽêềếệểễìíịỉĩòóọỏõôồốộổỗơờớợởỡùúụủũưừứựửữỳýỵỷỹđ";
    const DST: &str = "aaaaaaaaaaaaaaaaaeeeeeeeeeeeiiiiiooooooooooooooooouuuuuuuuuuuyyyyyd";
    s.to_lowercase()
        .chars()
        .map(|c| match SRC.chars().position(|x| x == c) {
            Some(i) => DST.chars().nth(i).unwrap_or(c),
            None => c,
        })
        .collect()
}

fn tokens(s: &str) -> Vec<String> {
    s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|t| !t.is_empty()).map(String::from).collect()
}

/// Tu tuc chi tinh khi viet co dau dung (tranh nham voi tu thuong khi bo dau)
const ACCENTED: &[&str] = &["địt", "đéo", "đếch", "đụ", "lồn", "buồi", "cặc", "đĩ", "điếm"];
/// Viet tat / khong dau khong nham nghia (so sanh sau khi bo dau)
const PLAIN: &[&str] = &[
    "dm", "dmm", "dcm", "dkm", "dmcs", "dmml", "vl", "vcl", "vkl", "vcc", "vler", "cl", "clm", "cmm", "cmn", "cc", "dit", "ditme", "dume", "dcmm", "occho",
];
/// Cum tu (sau khi bo dau), khop tron tu
const PHRASES: &[&str] = &[
    "dit me", "dit con me", "du ma", "du me", "do cho", "oc cho", "thang cho", "con cho chet", "cho chet", "me may", "bo may", "con di", "mat day",
    "khon nan", "im mom", "cam mom", "cut di", "do ngu", "may ngu", "bot ngu", "thang ngu", "con ngu", "vai lon", "vai l", "deo hieu", "deo biet", "deo can", "o lon", "mat lon",
];

pub fn is_abusive(text: &str) -> bool {
    let acc = tokens(text);
    if acc.iter().any(|t| ACCENTED.contains(&t.as_str())) {
        return true;
    }
    // "ngu" khong dau trung voi "ngủ" bo dau: chi tinh la chui khi ca cau go co dau (nguoi go co dau ma viet "ngu" = ngu)
    if strip(text) != text.to_lowercase() && acc.iter().any(|t| t == "ngu") {
        return true;
    }
    let plain: Vec<String> = acc.iter().map(|t| strip(t)).collect();
    if plain.iter().any(|t| PLAIN.contains(&t.as_str())) {
        return true;
    }
    // Cum tu: tu go CO DAU so voi ban co dau ("thằng chó"); chi cac tu go KHONG DAU moi so voi ban bo dau.
    // Truoc 19/12 so ca cau sau khi bo dau -> "3 tháng cho shop" thanh "thang cho" = chui (sai, t108 simulate).
    let joined_acc = format!(" {} ", acc.join(" "));
    if PHRASES_ACC.iter().any(|p| joined_acc.contains(&format!(" {p} "))) {
        return true;
    }
    let bare: Vec<&str> = acc.iter().zip(plain.iter()).map(|(a, p)| if a == p { p.as_str() } else { "\u{1}" }).collect();
    let joined = format!(" {} ", bare.join(" "));
    PHRASES.iter().any(|p| joined.contains(&format!(" {p} ")))
}

/// Cum tu chui viet co dau (khop tron tu, chu thuong)
const PHRASES_ACC: &[&str] = &[
    "địt mẹ", "địt con mẹ", "đụ má", "đụ mẹ", "đồ chó", "óc chó", "thằng chó", "con chó chết", "chó chết", "mẹ mày", "bố mày", "con đĩ", "mất dạy",
    "khốn nạn", "im mồm", "câm mồm", "cút đi", "đồ ngu", "mày ngu", "bot ngu", "thằng ngu", "con ngu", "vãi lồn", "vãi l", "đéo hiểu", "đéo biết", "đéo cần", "mặt lồn",
];

#[cfg(test)]
mod tests {
    use super::is_abusive;

    #[test]
    fn khong_bat_nham_cau_co_dau() {
        for t in ["lập giúp tao kế hoạch marketing 3 tháng cho shop quần áo", "bộ máy nhà nước", "con đi học chưa", "đỗ cho tôi cái xe", "mặt dày thật", "cụt đi một nửa"] {
            assert!(!is_abusive(t), "không phải chửi: {t}");
        }
        assert!(is_abusive("thang cho nay"));
        assert!(is_abusive("thằng chó này"));
    }

    #[test]
    fn bat_chui() {
        for t in [
            "@Lê Văn C đm bot", "ĐM con bot này", "bot ngu vl", "đéo hiểu gì", "deo hieu gi luon", "dit me may", "mày ngu thế",
            "óc chó à", "oc cho", "đồ chó", "vcl thật", "cút đi", "câm mồm", "im mồm đi", "ngu như bò", "con bot mất dạy", "clm", "vãi lồn",
        ] {
            assert!(is_abusive(t), "phải bắt: {t}");
        }
    }

    #[test]
    fn khong_bat_nham() {
        for t in [
            "@Lê Văn C em ơi giúp chị với", "đi ngủ thôi", "di ngu thoi", "các bạn ơi", "cac ban oi", "đeo kính vào", "deo kinh",
            "buổi sáng", "buoi sang", "lớn rồi", "lon roi", "con chó nhà tôi dễ thương", "cảm ơn bot nhé", "đủ rồi", "du lich da lat", "ok bot", "ngủ như chết", "ngu nhu chet", "sao ngủ thế",
        ] {
            assert!(!is_abusive(t), "không được bắt: {t}");
        }
    }
}
