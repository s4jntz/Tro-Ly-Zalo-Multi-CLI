//! Ma hoa cua Zalo Web, port tu zca-js (MIT) `src/utils.ts`:
//! getSignKey, ParamsEncryptor (zcid + encrypt key), encodeAES/decodeAES (khoa zpw_enk),
//! decryptResp (khoa enk luc getLoginInfo), decodeEventData (AES-GCM + zlib cua websocket).

use aes::cipher::{block_padding::Pkcs7, BlockDecryptMut, BlockEncryptMut, KeyIvInit};
use anyhow::{anyhow, bail, Result};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde_json::Value;

pub fn md5_hex(s: &str) -> String {
    format!("{:x}", md5::compute(s.as_bytes()))
}

/// zca-js getSignKey: md5("zsecure" + type + gia tri cac tham so theo thu tu ten tham so tang dan)
pub fn sign_key(kind: &str, params: &[(String, String)]) -> String {
    let mut keys: Vec<&(String, String)> = params.iter().collect();
    keys.sort_by(|a, b| a.0.cmp(&b.0));
    let mut a = format!("zsecure{kind}");
    for (_, v) in keys {
        a.push_str(v);
    }
    md5_hex(&a)
}

fn cbc_encrypt(key: &[u8], plain: &[u8]) -> Result<Vec<u8>> {
    let iv = [0u8; 16];
    Ok(match key.len() {
        16 => cbc::Encryptor::<aes::Aes128>::new_from_slices(key, &iv)?.encrypt_padded_vec_mut::<Pkcs7>(plain),
        24 => cbc::Encryptor::<aes::Aes192>::new_from_slices(key, &iv)?.encrypt_padded_vec_mut::<Pkcs7>(plain),
        32 => cbc::Encryptor::<aes::Aes256>::new_from_slices(key, &iv)?.encrypt_padded_vec_mut::<Pkcs7>(plain),
        n => bail!("khoa AES dai {n} byte khong hop le"),
    })
}

fn cbc_decrypt(key: &[u8], ct: &[u8]) -> Result<Vec<u8>> {
    let iv = [0u8; 16];
    let r = match key.len() {
        16 => cbc::Decryptor::<aes::Aes128>::new_from_slices(key, &iv)?.decrypt_padded_vec_mut::<Pkcs7>(ct),
        24 => cbc::Decryptor::<aes::Aes192>::new_from_slices(key, &iv)?.decrypt_padded_vec_mut::<Pkcs7>(ct),
        32 => cbc::Decryptor::<aes::Aes256>::new_from_slices(key, &iv)?.decrypt_padded_vec_mut::<Pkcs7>(ct),
        n => bail!("khoa AES dai {n} byte khong hop le"),
    };
    r.map_err(|_| anyhow!("giai ma AES-CBC sai padding (sai khoa?)"))
}

/// decodeURIComponent (khong doi '+' thanh dau cach, giong JS)
pub fn uri_decode(s: &str) -> String {
    percent_encoding::percent_decode_str(s).decode_utf8_lossy().into_owned()
}

/// ParamsEncryptor.encodeAES: khoa la chuoi UTF-8, IV 0, CBC/PKCS7
pub fn encode_aes_strkey(key: &str, msg: &str, hex_out: bool, upper: bool) -> Result<String> {
    let ct = cbc_encrypt(key.as_bytes(), msg.as_bytes())?;
    let s = if hex_out { hex::encode(ct) } else { B64.encode(ct) };
    Ok(if upper { s.to_uppercase() } else { s })
}

/// decryptResp / decodeRespAES: khoa chuoi UTF-8, du lieu base64 (co the bi URI-encode)
pub fn decrypt_resp(key: &str, data: &str) -> Result<String> {
    let ct = B64.decode(uri_decode(data).trim())?;
    Ok(String::from_utf8(cbc_decrypt(key.as_bytes(), &ct)?)?)
}

/// utils.encodeAES: khoa = base64(zpw_enk)
pub fn encode_aes(secret_b64: &str, data: &str) -> Result<String> {
    let key = B64.decode(secret_b64)?;
    Ok(B64.encode(cbc_encrypt(&key, data.as_bytes())?))
}

/// utils.decodeAES
pub fn decode_aes(secret_b64: &str, data: &str) -> Result<String> {
    let key = B64.decode(secret_b64)?;
    let ct = B64.decode(uri_decode(data).trim())?;
    Ok(String::from_utf8(cbc_decrypt(&key, &ct)?)?)
}

/// ParamsEncryptor.randomString(): chuoi hex dai 6..12
pub fn random_hex() -> String {
    let len = 6 + (rand::random::<u8>() % 7) as usize;
    (0..len).map(|_| format!("{:x}", rand::random::<u8>() % 16)).collect()
}

pub struct ParamsEncryptor {
    pub zcid: String,
    pub zcid_ext: String,
    pub enc_ver: &'static str,
    pub encrypt_key: String,
}

impl ParamsEncryptor {
    pub fn new(api_type: u32, imei: &str, first_launch_ms: i64) -> Result<Self> {
        Self::with_ext(api_type, imei, first_launch_ms, random_hex())
    }

    pub fn with_ext(api_type: u32, imei: &str, first_launch_ms: i64, zcid_ext: String) -> Result<Self> {
        let msg = format!("{api_type},{imei},{first_launch_ms}");
        let zcid = encode_aes_strkey("3FC4F0D2AB50057BCE0D90D9187A22B1", &msg, true, true)?;
        let encrypt_key = Self::make_key(&md5_hex(&zcid_ext).to_uppercase(), &zcid).ok_or_else(|| anyhow!("khong tao duoc encrypt key"))?;
        Ok(Self { zcid, zcid_ext, enc_ver: "v2", encrypt_key })
    }

    fn make_key(n: &str, zcid: &str) -> Option<String> {
        let split = |s: &str| {
            let (mut even, mut odd) = (vec![], vec![]);
            for (i, c) in s.chars().enumerate() {
                if i % 2 == 0 { even.push(c) } else { odd.push(c) }
            }
            (even, odd)
        };
        let (n_even, _) = split(n);
        let (a_even, mut a_odd) = split(zcid);
        if n_even.len() < 8 || a_even.len() < 12 || a_odd.len() < 12 {
            return None;
        }
        a_odd.reverse();
        let mut k: String = n_even[..8].iter().collect();
        k.extend(&a_even[..12]);
        k.extend(&a_odd[..12]);
        Some(k)
    }
}

/// decodeEventData: du lieu websocket. encrypt 0 = JSON tho, 1 = base64+zlib,
/// 2 = base64 (URI) + AES-GCM (iv 16B | aad 16B | ciphertext+tag) + zlib, 3 = nhu 2 nhung khong nen.
pub fn decode_event_data(parsed: &Value, cipher_key: Option<&str>) -> Result<Value> {
    let raw = parsed.get("data").and_then(Value::as_str).ok_or_else(|| anyhow!("event thieu data"))?;
    let enc = parsed.get("encrypt").and_then(Value::as_i64).ok_or_else(|| anyhow!("event thieu encrypt"))?;
    if !(0..=3).contains(&enc) {
        bail!("encrypt type {enc} khong hop le");
    }
    if enc == 0 {
        return Ok(serde_json::from_str(raw)?);
    }
    let buf = B64.decode(if enc == 1 { raw.to_string() } else { uri_decode(raw) }.trim())?;
    let plain = if enc == 1 {
        buf
    } else {
        let key = B64.decode(cipher_key.ok_or_else(|| anyhow!("chua co cipher key"))?)?;
        if buf.len() < 48 {
            bail!("du lieu event qua ngan");
        }
        gcm16_decrypt(&key, &buf[0..16], &buf[16..32], &buf[32..])?
    };
    let bytes = if enc == 3 { plain } else { zlib_inflate(&plain)? };
    Ok(serde_json::from_slice(&bytes)?)
}

/// Giong pako.inflate: tu nhan gzip (1f 8b) hoac zlib (78 ..); du phong deflate tho / du lieu khong nen
fn zlib_inflate(data: &[u8]) -> Result<Vec<u8>> {
    use std::io::Read;
    let head = data.iter().take(4).map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ");
    let mut out = vec![];
    let r = if data.starts_with(&[0x1f, 0x8b]) {
        flate2::read::MultiGzDecoder::new(data).read_to_end(&mut out)
    } else {
        flate2::read::ZlibDecoder::new(data).read_to_end(&mut out)
    };
    if r.is_ok() {
        return Ok(out);
    }
    let mut raw = vec![];
    if flate2::read::DeflateDecoder::new(data).read_to_end(&mut raw).is_ok() && !raw.is_empty() {
        return Ok(raw);
    }
    if matches!(data.first(), Some(b'{') | Some(b'[')) {
        return Ok(data.to_vec());
    }
    bail!("giải nén lỗi ({}), {} byte, đầu dữ liệu: {head}", r.unwrap_err(), data.len())
}

/// AES-GCM voi nonce 16 byte (WebCrypto cho phep, J0 tinh bang GHASH)
pub fn gcm16_decrypt(key: &[u8], iv: &[u8], aad: &[u8], ct_tag: &[u8]) -> Result<Vec<u8>> {
    use aes_gcm::{aead::{generic_array::GenericArray, Aead, KeyInit, Payload}, aes::{Aes128, Aes256}, AesGcm};
    use aes_gcm::aead::consts::U16;
    let nonce = GenericArray::from_slice(iv);
    let payload = Payload { msg: ct_tag, aad };
    let r = match key.len() {
        16 => AesGcm::<Aes128, U16>::new_from_slice(key).map_err(|_| anyhow!("khoa"))?.decrypt(nonce, payload),
        32 => AesGcm::<Aes256, U16>::new_from_slice(key).map_err(|_| anyhow!("khoa"))?.decrypt(nonce, payload),
        n => bail!("cipher key dai {n} byte khong ho tro"),
    };
    r.map_err(|_| anyhow!("giai ma AES-GCM that bai (sai cipher key?)"))
}

#[cfg(test)]
mod tests {
    use super::*;
    // Vector tham chieu tao bang Go crypto (xem tests/vectors.go)
    include!("../../tests/vectors.rs");

    #[test]
    fn inflate_formats() {
        use std::io::Write;
        let msg = br#"{"data":{"msgs":[]}}"#;
        let mut z = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::default());
        z.write_all(msg).unwrap();
        let mut g = flate2::write::GzEncoder::new(vec![], flate2::Compression::default());
        g.write_all(msg).unwrap();
        let mut d = flate2::write::DeflateEncoder::new(vec![], flate2::Compression::default());
        d.write_all(msg).unwrap();
        for buf in [z.finish().unwrap(), g.finish().unwrap(), d.finish().unwrap(), msg.to_vec()] {
            assert_eq!(zlib_inflate(&buf).unwrap(), msg);
        }
    }

    #[test]
    fn zcid_matches_reference() {
        let z = encode_aes_strkey("3FC4F0D2AB50057BCE0D90D9187A22B1", "30,abc-imei,1700000000000", true, true).unwrap();
        assert_eq!(z, ZCID_REF);
    }
    #[test]
    fn b64key_roundtrip_matches_reference() {
        assert_eq!(encode_aes(SECRET_B64, r#"{"a":1,"b":"xin chào"}"#).unwrap(), ENC_B64_REF);
        assert_eq!(decode_aes(SECRET_B64, ENC_B64_REF).unwrap(), r#"{"a":1,"b":"xin chào"}"#);
        // du lieu da URI-encode
        let uri = ENC_B64_REF.replace('+', "%2B").replace('/', "%2F").replace('=', "%3D");
        assert_eq!(decode_aes(SECRET_B64, &uri).unwrap(), r#"{"a":1,"b":"xin chào"}"#);
    }
    #[test]
    fn gcm_event_matches_reference() {
        let v = serde_json::json!({"data": GCM_EVENT_REF, "encrypt": 2});
        let out = decode_event_data(&v, Some(GCM_KEY_B64)).unwrap();
        assert_eq!(out["data"]["msgs"][0]["content"], "xin chào bot");
    }
    #[test]
    fn sign_key_sorted() {
        let p = vec![("b".to_string(), "2".to_string()), ("a".to_string(), "1".to_string())];
        assert_eq!(sign_key("t", &p), md5_hex("zsecuret12"));
    }
    #[test]
    fn encrypt_key_shape() {
        let e = ParamsEncryptor::with_ext(30, "abc-imei", 1700000000000, "a1b2c3".into()).unwrap();
        assert_eq!(e.zcid, ZCID_REF);
        assert_eq!(e.encrypt_key, ENCKEY_REF);
        assert_eq!(e.encrypt_key.len(), 32);
    }
}
