//! T142 A4/A5: tai tu web ma KHONG cham vao may, NAS, mang noi bo.
//! - `check_url`: kiem tra link truoc khi goi (scheme, tai khoan trong link, ten noi bo, IP viet thang, phan giai DNS).
//! - `guard`: gan vao reqwest ClientBuilder: bo phan giai DNS tu choi dia chi noi bo NGAY LUC KET NOI
//!   (chan DNS rebinding: lan kiem tra ra IP cong khai, lan ket noi lai ra 127.0.0.1), va moi lan chuyen huong
//!   deu kiem tra lai (ke ca IP viet thang, vi IP viet thang khong qua bo phan giai).
use anyhow::{bail, Result};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, ToSocketAddrs};
use std::sync::Arc;

fn internal_v4(v: &Ipv4Addr) -> bool {
    let o = v.octets();
    v.is_private()
        || v.is_loopback()
        || v.is_link_local()
        || v.is_unspecified()
        || v.is_broadcast()
        || v.is_multicast()
        || v.is_documentation()
        || o[0] == 0
        || (o[0] == 100 && (64..128).contains(&o[1])) // CGNAT 100.64/10
        || (o[0] == 198 && (o[1] & 0xfe) == 18) // benchmark 198.18/15
        || (o[0] == 192 && o[1] == 0 && o[2] == 0) // 192.0.0/24
        || o[0] >= 240
}

fn v4_in(s: &[u16], from: usize) -> Ipv4Addr {
    Ipv4Addr::new((s[from] >> 8) as u8, s[from] as u8, (s[from + 1] >> 8) as u8, s[from + 1] as u8)
}

fn internal_v6(v: &Ipv6Addr) -> bool {
    if let Some(m) = v.to_ipv4_mapped() {
        return internal_v4(&m);
    }
    let s = v.segments();
    // NAT64 64:ff9b::/96 (va 64:ff9b:1::/48 noi bo): IPv4 nam o 32 bit cuoi
    if s[0] == 0x64 && s[1] == 0xff9b {
        return s[2] == 1 || internal_v4(&v4_in(&s, 6));
    }
    // 6to4 2002::/16: IPv4 nam o bit 16..48
    if s[0] == 0x2002 {
        return internal_v4(&v4_in(&s, 1));
    }
    // IPv4-compatible cu ::a.b.c.d
    if s[..6].iter().all(|&x| x == 0) && !(s[6] == 0 && s[7] <= 1) {
        return internal_v4(&v4_in(&s, 6));
    }
    v.is_loopback()
        || v.is_unspecified()
        || v.is_multicast()
        || (s[0] & 0xfe00) == 0xfc00 // ULA fc00::/7
        || (s[0] & 0xffc0) == 0xfe80 // link-local fe80::/10
        || (s[0] & 0xffc0) == 0xfec0 // site-local cu fec0::/10
        || (s[0] == 0x2001 && s[1] == 0) // Teredo 2001::/32 (dia chi that an ben trong)
        || (s[0] == 0x2001 && s[1] == 0xdb8) // tai lieu
        || (s[0] == 0x100 && s[1..4].iter().all(|&x| x == 0)) // discard 100::/64
}

/// Dia chi trong may / mang noi bo / dac biet (khong phai Internet cong khai)
pub fn internal_ip(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => internal_v4(v),
        IpAddr::V6(v) => internal_v6(v),
    }
}

/// Kiem tra phan tinh cua link (khong phan giai DNS): scheme, tai khoan, ten noi bo, IP viet thang
pub fn check_static(u: &url::Url) -> Result<()> {
    if !matches!(u.scheme(), "http" | "https") {
        bail!("chỉ nhận link http/https");
    }
    if !u.username().is_empty() || u.password().is_some() {
        bail!("link có kèm tài khoản");
    }
    match u.host() {
        Some(url::Host::Ipv4(v)) if internal_v4(&v) => bail!("địa chỉ trỏ vào mạng nội bộ"),
        Some(url::Host::Ipv6(v)) if internal_v6(&v) => bail!("địa chỉ trỏ vào mạng nội bộ"),
        Some(url::Host::Domain(d)) => {
            let h = d.trim_end_matches('.').to_ascii_lowercase();
            if h.is_empty() || h == "localhost" || !h.contains('.') || [".local", ".lan", ".home", ".internal", ".localdomain", ".arpa", ".localhost"].iter().any(|s| h.ends_with(s)) {
                bail!("không phải địa chỉ web công khai");
            }
        }
        None => bail!("link không có tên miền"),
        _ => {}
    }
    Ok(())
}

/// Kiem tra day du: phan tinh + phan giai DNS khong ra dia chi noi bo
pub fn check_url(u: &url::Url) -> Result<()> {
    check_static(u)?;
    if let Some(url::Host::Domain(d)) = u.host() {
        let port = u.port_or_known_default().unwrap_or(443);
        let addrs: Vec<SocketAddr> = (d, port).to_socket_addrs().map_err(|e| anyhow::anyhow!("không phân giải được tên miền: {e}"))?.collect();
        if addrs.is_empty() || addrs.iter().any(|a| internal_ip(&a.ip())) {
            bail!("địa chỉ trỏ vào mạng nội bộ");
        }
    }
    Ok(())
}

/// Bo phan giai DNS cho reqwest: bo moi dia chi noi bo; khong con dia chi nao -> loi (khong ket noi)
struct PublicOnly;

impl reqwest::dns::Resolve for PublicOnly {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let host = name.as_str().to_string();
        Box::pin(async move {
            let found = tokio::task::spawn_blocking(move || (host.as_str(), 0u16).to_socket_addrs().map(|i| i.collect::<Vec<_>>()))
                .await
                .map_err(|e| -> Box<dyn std::error::Error + Send + Sync> { Box::new(e) })??;
            if found.iter().any(|a| internal_ip(&a.ip())) {
                return Err(Box::new(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "tên miền trỏ vào mạng nội bộ")) as Box<dyn std::error::Error + Send + Sync>);
            }
            if found.is_empty() {
                return Err(Box::new(std::io::Error::new(std::io::ErrorKind::NotFound, "không phân giải được tên miền")) as Box<dyn std::error::Error + Send + Sync>);
            }
            Ok(Box::new(found.into_iter()) as reqwest::dns::Addrs)
        })
    }
}

fn redirect_policy() -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(|a| {
        if a.previous().len() >= 5 {
            return a.error("chuyển hướng quá nhiều");
        }
        match check_static(a.url()) {
            Ok(()) => a.follow(),
            Err(e) => a.error(e.to_string()),
        }
    })
}

/// Gan chan noi bo vao client blocking (DNS luc ket noi + moi lan chuyen huong). Khong dung proxy he thong
/// (proxy se tu phan giai ten, vuot qua bo chan).
pub fn guard(b: reqwest::blocking::ClientBuilder) -> reqwest::blocking::ClientBuilder {
    b.dns_resolver(Arc::new(PublicOnly)).redirect(redirect_policy()).no_proxy()
}

/// Nhu `guard`, cho client async
pub fn guard_async(b: reqwest::ClientBuilder) -> reqwest::ClientBuilder {
    b.dns_resolver(Arc::new(PublicOnly)).redirect(redirect_policy()).no_proxy()
}

/// T142 A4: link file tren CDN Zalo (https, ten mien dung CDN Zalo, chi ky tu an toan) — moi duoc in thanh lenh goi y
pub fn zalo_cdn_url(s: &str) -> bool {
    const CDN: [&str; 3] = ["dlmd.me", "zdn.vn", "zadn.vn"];
    if s.len() > 2000 || !s.chars().all(|c| c.is_ascii_alphanumeric() || "-._~/?=&:+,".contains(c)) {
        return false;
    }
    let Ok(u) = url::Url::parse(s) else { return false };
    if u.scheme() != "https" || !u.username().is_empty() || u.password().is_some() || u.port().is_some() {
        return false;
    }
    let Some(url::Host::Domain(h)) = u.host() else { return false };
    let h = h.to_ascii_lowercase();
    CDN.iter().any(|d| h == *d || h.ends_with(&format!(".{d}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }
    #[test]
    fn internal_addresses() {
        for s in [
            "127.0.0.1", "10.1.2.3", "172.16.0.1", "192.168.1.50", "169.254.169.254", "100.64.0.1", "0.0.0.0", "198.18.0.1", "255.255.255.255", "224.0.0.1",
            "::1", "::", "fc00::1", "fd12::1", "fe80::1", "fec0::1", "::ffff:127.0.0.1", "::ffff:192.168.1.1",
            "64:ff9b::7f00:1", "64:ff9b::c0a8:101", "64:ff9b:1::1", "2002:7f00:1::1", "2002:c0a8:0101::1", "2001:0:4136:e378::1", "::7f00:1", "2001:db8::1",
        ] {
            assert!(internal_ip(&ip(s)), "{s}");
        }
        for s in ["8.8.8.8", "1.1.1.1", "2606:4700:4700::1111", "64:ff9b::808:808", "2002:808:808::1", "::ffff:8.8.8.8"] {
            assert!(!internal_ip(&ip(s)), "{s}");
        }
    }
    #[test]
    fn static_checks() {
        for u in ["http://192.168.1.50/x", "http://localhost/a", "file:///C:/a", "http://nas/a", "http://[::1]/a", "http://[64:ff9b::a00:1]/a", "http://user:pw@example.com/a", "http://router.lan/", "http://x.localhost/", "ftp://example.com/a"] {
            assert!(check_static(&url::Url::parse(u).unwrap()).is_err(), "{u}");
        }
        assert!(check_static(&url::Url::parse("https://example.com/a").unwrap()).is_ok());
    }
    #[test]
    fn zalo_cdn() {
        assert!(zalo_cdn_url("https://video-stal-26.dlmd.me/x/y/abc"));
        assert!(zalo_cdn_url("https://f21-zpc.zdn.vn/a/b.mp4?x=1&y=2"));
        for s in [
            "http://video.dlmd.me/a",                       // khong https
            "https://evildlmd.me/a",                        // khong dung duoi ten mien
            "https://dlmd.me.evil.com/a",
            "https://video.dlmd.me/a\" & calc & \"",        // chen lenh
            "https://video.dlmd.me/a$(whoami)",
            "https://video.dlmd.me/a`id`",
            "https://video.dlmd.me:8443/a",
            "https://u@video.dlmd.me/a",
            "https://example.com/a.mp4",
        ] {
            assert!(!zalo_cdn_url(s), "{s}");
        }
    }
    #[test]
    fn guarded_client_refuses_loopback() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let r = rt.block_on(async {
            let c = guard_async(reqwest::Client::builder().timeout(std::time::Duration::from_secs(5))).build().unwrap();
            c.get("http://localhost.:9/").send().await
        });
        assert!(r.is_err());
    }
}
