//! Tách từ hud.rs (t113 P4: chia file lớn, không đổi hành vi).
#![allow(unused_imports)]
use super::*;

/// Trang thai HUD luu lai (data/state/hud.json): dang mo? o man hinh nao (diem giua cua so, pixel that)
#[derive(serde::Serialize, serde::Deserialize, Default, Clone, Copy, PartialEq, Debug)]
pub struct Saved {
    pub open: bool,
    pub x: i32,
    pub y: i32,
}

pub(super) fn saved_path() -> PathBuf {
    paths::state().join("hud.json")
}

/// Vừa đăng nhập Windows (explorer.exe của phiên này mới chạy chưa quá 5 phút)
pub fn just_logged_in() -> bool {
    // thu that "vua dang nhap" ma khong phai dang xuat (dev 20/12)
    if std::env::var("DCB_TEST_LOGIN").is_ok_and(|v| v == "1") {
        return true;
    }
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
    use windows_sys::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
    use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
    use windows_sys::Win32::System::Threading::{GetCurrentProcessId, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    let ft = |f: FILETIME| ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
    // SAFETY: chi doc danh sach tien trinh va gio tao cua explorer.exe; handle tu mo va tu dong
    unsafe {
        let mut my_sess = 0u32;
        ProcessIdToSessionId(GetCurrentProcessId(), &mut my_sess);
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return false;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut oldest: Option<u64> = None;
        let mut ok = Process32FirstW(snap, &mut e) != 0;
        while ok {
            let n = String::from_utf16_lossy(&e.szExeFile[..e.szExeFile.iter().position(|c| *c == 0).unwrap_or(0)]);
            let mut sess = u32::MAX;
            if n.eq_ignore_ascii_case("explorer.exe") && ProcessIdToSessionId(e.th32ProcessID, &mut sess) != 0 && sess == my_sess {
                let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, e.th32ProcessID);
                if !h.is_null() {
                    let (mut c, mut x, mut k, mut u): (FILETIME, FILETIME, FILETIME, FILETIME) = std::mem::zeroed();
                    if GetProcessTimes(h, &mut c, &mut x, &mut k, &mut u) != 0 {
                        let t = ft(c);
                        oldest = Some(oldest.map_or(t, |o| o.min(t)));
                    }
                    CloseHandle(h);
                }
            }
            ok = Process32NextW(snap, &mut e) != 0;
        }
        CloseHandle(snap);
        let mut now: FILETIME = std::mem::zeroed();
        GetSystemTimeAsFileTime(&mut now);
        // FILETIME: don vi 100 ns
        oldest.is_some_and(|t| ft(now).saturating_sub(t) < 5 * 60 * 10_000_000)
    }
}

pub fn load_saved() -> Option<Saved> {
    serde_json::from_slice(&std::fs::read(saved_path()).ok()?).ok()
}

pub fn store(s: Saved) {
    let p = saved_path();
    let tmp = p.with_extension("json.tmp");
    if let Ok(b) = serde_json::to_vec(&s) {
        if std::fs::write(&tmp, b).is_ok() {
            let _ = std::fs::rename(&tmp, &p);
        }
    }
}

/// Vung man hinh (trai, tren, rong, cao; pixel that) chua diem (x, y).
/// Man hinh do da rut ra -> man hinh chinh.
pub fn monitor_at(x: i32, y: i32) -> (i32, i32, i32, i32) {
    use windows_sys::Win32::{
        Foundation::POINT,
        Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTOPRIMARY},
    };
    // SAFETY: goi Win32 voi cau truc khoi tao day du
    unsafe {
        let m = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTOPRIMARY);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(m, &mut mi) == 0 {
            return (0, 0, 1920, 1080);
        }
        let r = mi.rcMonitor;
        (r.left, r.top, r.right - r.left, r.bottom - r.top)
    }
}

/// Anh dang choi game / trinh chieu / app toan man hinh o phia truoc? (khi do KHONG duoc tu mo HUD)
/// Cua so dang duoc dung (khong phai cua DCB), 0 = khong co / la cua DCB
pub fn foreground_other() -> isize {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    // SAFETY: chi doc handle cua so dang focus
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_null() {
            return 0;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(fg, &mut pid);
        if pid == std::process::id() {
            0
        } else {
            fg as isize
        }
    }
}

/// DCB lo lay focus (vd HUD mo lai sau khi cai) -> tra focus ve cua so anh dang dung. true = da tra
pub fn give_focus_back(prev: isize) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId, IsWindow, SetForegroundWindow};
    if prev == 0 {
        return false;
    }
    // SAFETY: handle lay tu GetForegroundWindow, kiem IsWindow truoc khi dung
    unsafe {
        let fg = GetForegroundWindow();
        let mut pid = 0u32;
        GetWindowThreadProcessId(fg, &mut pid);
        if fg.is_null() || pid != std::process::id() {
            return false;
        }
        let h = prev as windows_sys::Win32::Foundation::HWND;
        IsWindow(h) != 0 && SetForegroundWindow(h) != 0
    }
}

/// Chuyen dong NEN (mua chu, xoay lien tuc, vong RGB, nhay dau ":"...): dung khi anh giam chuyen dong
/// HOAC dang co game / app toan man hinh phia truoc (nhuong GPU).
pub fn reduce_motion() -> bool {
    user_reduce_motion() || fullscreen_cached()
}

/// T137V6: GIAM CHUYEN DONG cua anh (bang DIEU KHIEN) hoac Windows tat "Animation effects".
/// Chi cai nay moi bo doan chuyen ngan (vao / ra FOCUS MODE): co game thi doan chuyen van chay
/// (anh 24/12 12:23: "Chuyen doi tu mode binh thuong sang focus chua co animation"). Hoi Windows toi da 1 lan / 2 giay.
pub fn user_reduce_motion() -> bool {
    use std::sync::atomic::{AtomicI64, AtomicBool, Ordering};
    static AT: AtomicI64 = AtomicI64::new(0);
    static VAL: AtomicBool = AtomicBool::new(false);
    if let Ok(v) = std::env::var("DCB_PREVIEW_REDUCE") {
        return v == "1";
    }
    // T137V5: anh bat GIAM CHUYEN DONG trong bang DIEU KHIEN
    if super::controls::still() {
        return true;
    }
    let now = Local::now().timestamp_millis();
    if now - AT.load(Ordering::Relaxed) > 2000 {
        AT.store(now, Ordering::Relaxed);
        let mut on: i32 = 1;
        // SPI_GETCLIENTAREAANIMATION = 0x1042
        let ok = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::SystemParametersInfoW(0x1042, 0, &mut on as *mut i32 as *mut _, 0) };
        VAL.store(ok != 0 && on == 0, Ordering::Relaxed);
    }
    VAL.load(Ordering::Relaxed)
}

/// game / app toan man hinh, hoi toi da 1 lan / 2 giay. Xem truoc: DCB_PREVIEW_FULLSCREEN=1 gia lap dang choi game
fn fullscreen_cached() -> bool {
    use std::sync::atomic::{AtomicI64, AtomicBool, Ordering};
    static AT: AtomicI64 = AtomicI64::new(0);
    static VAL: AtomicBool = AtomicBool::new(false);
    if crate::gui::preview() {
        if let Ok(v) = std::env::var("DCB_PREVIEW_FULLSCREEN") {
            return v == "1";
        }
    }
    let now = Local::now().timestamp_millis();
    if now - AT.load(Ordering::Relaxed) > 2000 {
        AT.store(now, Ordering::Relaxed);
        VAL.store(fullscreen_app_active(), Ordering::Relaxed);
    }
    VAL.load(Ordering::Relaxed)
}

pub fn fullscreen_app_active() -> bool {
    use windows_sys::Win32::{
        Foundation::RECT,
        Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST},
        UI::{
            Shell::{SHQueryUserNotificationState, QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN},
            WindowsAndMessaging::{GetClassNameW, GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId, IsZoomed},
        },
    };
    // SAFETY: chi doc trang thai cua so, cau truc khoi tao day du
    unsafe {
        let mut st = 0;
        if SHQueryUserNotificationState(&mut st) == 0 && matches!(st, QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE) {
            return true;
        }
        let fg = GetForegroundWindow();
        if fg.is_null() {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(fg, &mut pid);
        if pid == std::process::id() {
            return false;
        }
        let mut cls = [0u16; 64];
        let n = GetClassNameW(fg, cls.as_mut_ptr(), cls.len() as i32).max(0) as usize;
        let cls = String::from_utf16_lossy(&cls[..n]);
        if cls == "Progman" || cls == "WorkerW" || cls == "Shell_TrayWnd" {
            return false; // man hinh nen / thanh tac vu
        }
        // cua so phong to (maximize) khong phai game: vien an 8px lam no trum kin man khong co taskbar
        // -> HUD cho mai khong mo lai (16/12, Firefox phong to o man doc)
        if IsZoomed(fg) != 0 {
            return false;
        }
        let mut wr: RECT = std::mem::zeroed();
        if GetWindowRect(fg, &mut wr) == 0 {
            return false;
        }
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 {
            return false;
        }
        let m = mi.rcMonitor;
        wr.left <= m.left && wr.top <= m.top && wr.right >= m.right && wr.bottom >= m.bottom
    }
}

/// Font HUD "DCB Oxa VN" (T137V5): Oxanium nhu ITACHI, them du 134 chu co dau tieng Viet (tools/build_font_vn.py, OFL 1.1).
/// Nhung san trong exe. Chu ngoai font (ky hieu) roi xuong Bahnschrift / Segoe UI.
pub const OXA_MEDIUM: &[u8] = include_bytes!("../../assets/fonts/DCBOxaVN-Medium.ttf");
pub const OXA_SEMIBOLD: &[u8] = include_bytes!("../../assets/fonts/DCBOxaVN-SemiBold.ttf");

/// Font HUD: DCB Oxa VN (nhan, so: Medium; tieu de: SemiBold), du phong Bahnschrift, Segoe UI
pub fn add_font(fonts: &mut egui::FontDefinitions) {
    let dir = std::path::Path::new("C:\\Windows\\Fonts");
    fonts.font_data.insert("oxavn".into(), std::sync::Arc::new(egui::FontData::from_static(OXA_MEDIUM)));
    fonts.font_data.insert("oxavn-sb".into(), std::sync::Arc::new(egui::FontData::from_static(OXA_SEMIBOLD)));
    let mut fam = vec!["oxavn".to_string()];
    if let Ok(b) = std::fs::read(dir.join("bahnschrift.ttf")) {
        fonts.font_data.insert("bahn".into(), std::sync::Arc::new(egui::FontData::from_owned(b)));
        fam.push("bahn".to_string());
    }
    fam.extend(fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default());
    // font so (dong ho, telemetry): chu so Oxanium deu chieu rong (578/1000); du phong Segoe UI
    let mut num = vec!["oxavn".to_string()];
    if let Ok(b) = std::fs::read(dir.join("segoeui.ttf")) {
        fonts.font_data.insert("segnum".into(), std::sync::Arc::new(egui::FontData::from_owned(b)));
        num.push("segnum".to_string());
    }
    num.extend(fam.iter().cloned());
    let mut title = vec!["oxavn-sb".to_string()];
    title.extend(fam.iter().cloned());
    fonts.families.insert(FontFamily::Name("hudtitle".into()), title);
    fonts.families.insert(FontFamily::Name("hud".into()), fam);
    fonts.families.insert(FontFamily::Name("hudnum".into()), num);
}

#[cfg(test)]
mod tests {
    #[test]
    pub(super) fn title_no_trailing_dot() {
        assert_eq!(super::dotted("Nova"), "N. O. V. A");
        assert_eq!(super::dotted("Bot A"), "B. O. T. A");
    }

    #[test]
    pub(super) fn saved_roundtrip_and_monitor_fallback() {
        let sv = super::Saved { open: true, x: -1200, y: 400 };
        let back: super::Saved = serde_json::from_str(&serde_json::to_string(&sv).unwrap()).unwrap();
        assert_eq!(back, sv);
        // man hinh khong ton tai -> man hinh chinh (co kich thuoc that)
        let (_, _, w, h) = super::monitor_at(-999_999, -999_999);
        assert!(w > 0 && h > 0);
        let _ = super::fullscreen_app_active(); // khong duoc loi
    }

    /// Chi de chup thu: ghi 1 tin (da ky) cua anh vao hop thu da xu ly cua AGENTBOT_HOME hien tai
    #[test]
    #[ignore]
    pub(super) fn write_sample_cmd() {
        let text = std::env::var("AGENTBOT_SAMPLE_TEXT").unwrap();
        let cfg = crate::config::Config::load().unwrap();
        let k = crate::inbox::hmac_key().unwrap();
        let m = crate::inbox::InMsg::signed(&k, cfg.owner_uid.as_deref().unwrap(), "Anh", &text);
        let p = crate::paths::inbox_processed().join(format!("{}.json", m.id));
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, serde_json::to_vec(&m).unwrap()).unwrap();
    }

    #[test]
    pub(super) fn photos_only_from_zalo_https() {
        let (l, u) = super::split_photo("[Ảnh] https://photo-stal-18.zdn.vn/a/b.jpg\nChú thích: Check lại giao diện");
        assert_eq!(l, "[Ảnh] Check lại giao diện");
        assert_eq!(u.as_deref(), Some("https://photo-stal-18.zdn.vn/a/b.jpg"));
        assert_eq!(super::split_photo("[Ảnh] https://evil.example/x.jpg").1, None);
        assert_eq!(super::split_photo("[Ảnh] http://photo-stal-1.zdn.vn/x.jpg").1, None);
        assert_eq!(super::split_photo("[Ảnh] https://zdn.vn.evil.com/x.jpg").1, None);
        assert_eq!(super::split_photo("chào"), ("chào".to_string(), None));
    }

    #[test]
    pub(super) fn short_titles() {
        assert_eq!(super::short_title("Telegram: tự thả reaction; sửa PRIMARY"), "Telegram: tự thả reaction");
        assert_eq!(super::short_title("Sau kỳ quay Power 6/55. Dữ liệu 60 kỳ"), "Sau kỳ quay Power 6/55");
        assert_eq!(super::short_title("Giao diện HUD"), "Giao diện HUD");
    }
}

#[cfg(test)]
mod fx_tests {
    use super::*;

    #[test]
    pub(super) fn pick_distinct_and_no_repeat() {
        for seed in 1..200u64 {
            let last: Vec<u8> = (0..9).map(|i| ((seed as u8).wrapping_add(i * 3)) % FX_N).collect();
            let v = fx_pick(&last, seed * 7919);
            assert_eq!(v.len(), 9);
            let mut u = v.clone();
            u.sort();
            u.dedup();
            assert_eq!(u.len(), 9, "trung hieu ung trong cung lan: {v:?}");
            for (a, b) in v.iter().zip(&last) {
                assert_ne!(a, b, "lap hieu ung vua dung");
                assert!(*a < FX_N);
            }
        }
        // 1 o: khong lap kieu cu
        for seed in 1..100u64 {
            assert_ne!(fx_pick(&[5], seed)[0], 5);
        }
    }

    #[test]
    pub(super) fn alpha_ends_full() {
        for k in 0..FX_N {
            assert!((fx_alpha(k, 1.0) - 1.0).abs() < 1e-4);
            assert!(fx_alpha(k, 0.0) <= 0.36);
        }
    }
}

#[cfg(test)]
mod font_tests {
    /// T137V5: font HUD phai co du 134 chu co dau tieng Viet, khong de 1 tu bi tron 2 font
    #[test]
    fn oxa_has_all_vietnamese() {
        let lower = "àáãảạăằắẵẳặâầấẫẩậèéẽẻẹêềếễểệìíĩỉịòóõỏọôồốỗổộơờớỡởợùúũủụưừứữửựỳýỹỷỵđ";
        let all: Vec<char> = lower.chars().chain(lower.to_uppercase().chars()).collect();
        assert_eq!(all.len(), 134);
        for (name, data) in [("Medium", super::OXA_MEDIUM), ("SemiBold", super::OXA_SEMIBOLD)] {
            let f = ab_glyph::FontRef::try_from_slice(data).expect(name);
            use ab_glyph::Font;
            let miss: String = all.iter().filter(|c| f.glyph_id(**c).0 == 0).collect();
            assert!(miss.is_empty(), "{name} thieu: {miss}");
        }
    }
}
