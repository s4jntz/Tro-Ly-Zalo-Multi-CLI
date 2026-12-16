//! An cua so app agent tren macOS / Linux: CHUA HO TRO (ban Windows: winhide.rs).
//! Cung API voi winhide.rs; cac ham khong lam gi.

/// (id, ten hien thi)
pub const APPS: &[(&str, &str)] = &[("claude-desktop", "Claude Desktop (Primary)"), ("antigravity", "Antigravity")];

pub fn enforce(_apps: &[String]) {}

pub fn restore(_app: Option<&str>) {}

/// Tinh trang tung app: (dang chay, so cua so dang hien, so cua so DCB dang an)
pub fn status() -> Vec<(&'static str, &'static str, bool, usize, usize)> {
    APPS.iter().map(|(id, name)| (*id, *name, false, 0, 0)).collect()
}

pub fn agy_jobs() -> usize {
    0
}
