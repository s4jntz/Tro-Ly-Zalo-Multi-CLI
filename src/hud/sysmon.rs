//! T137 (lệnh 01:09, 24/12): bảng theo dõi máy kiểu buồng lái — TRẠNG THÁI MÁY, NHÂN XỬ LÝ, Ổ ĐĨA.
//! Số liệu đọc thẳng từ Windows (không chạy tiến trình phụ): tải từng nhân (NtQuerySystemInformation),
//! GPU + nhiệt độ (nvml.dll của driver NVIDIA, nạp từ System32), ổ đĩa (GetDiskFreeSpaceExW, luồng riêng).
//! Đọc không được thì vẽ "–", không bịa số.
#![allow(unused_imports)]
use super::*;

/// số giây giữ lại cho chiều sâu của cột 3D
pub(super) const CORE_DEPTH: usize = 10;

#[derive(Clone, Default, Debug)]
pub struct GpuInfo {
    pub name: String,
    pub util: f32,
    pub temp: Option<f32>,
    pub mem: Option<(u64, u64)>,
}

#[derive(Clone, Debug)]
pub struct DriveInfo {
    pub letter: char,
    pub free: u64,
    pub total: u64,
    pub remote: bool,
}

#[derive(Clone, Default)]
pub struct SysMon {
    /// tải từng luồng CPU, mỗi luồng giữ CORE_DEPTH giây gần nhất (cũ trước)
    pub cores: Vec<Vec<f32>>,
    pub gpu: Option<GpuInfo>,
    pub drives: Vec<DriveInfo>,
    /// RAM đã dùng / tổng (byte)
    pub ram: Option<(u64, u64)>,
    prev: Vec<(i64, i64)>,
}

fn sys32_proc(dll: &str, name: &[u8]) -> Option<usize> {
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
    let w: Vec<u16> = dll.encode_utf16().chain([0]).collect();
    // SAFETY: chỉ nạp DLL từ System32 (không theo thư mục app, tránh DLL giả); tên hàm kết thúc 0
    unsafe {
        let h = LoadLibraryExW(w.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if h.is_null() {
            return None;
        }
        GetProcAddress(h, name.as_ptr()).map(|f| f as usize)
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Sppi {
    idle: i64,
    kernel: i64,
    user: i64,
    dpc: i64,
    intr: i64,
    cnt: u32,
    _pad: u32,
}

/// (idle, kernel+user) của từng luồng CPU
fn core_times() -> Option<Vec<(i64, i64)>> {
    type NtQ = unsafe extern "system" fn(u32, *mut core::ffi::c_void, u32, *mut u32) -> i32;
    static F: std::sync::OnceLock<Option<usize>> = std::sync::OnceLock::new();
    let f = (*F.get_or_init(|| sys32_proc("ntdll.dll", b"NtQuerySystemInformation\0")))?;
    // SAFETY: địa chỉ hàm lấy từ ntdll, đúng chữ ký NtQuerySystemInformation
    let f: NtQ = unsafe { std::mem::transmute::<usize, NtQ>(f) };
    let mut buf = vec![Sppi::default(); 256];
    let mut ret = 0u32;
    let sz = std::mem::size_of::<Sppi>();
    // SAFETY: bộ đệm đủ 256 phần tử, độ dài truyền đúng byte
    let st = unsafe { f(8, buf.as_mut_ptr() as *mut _, (buf.len() * sz) as u32, &mut ret) };
    if st < 0 {
        return None;
    }
    let n = (ret as usize / sz).min(buf.len());
    (n > 0).then(|| buf[..n].iter().map(|s| (s.idle, s.kernel + s.user)).collect())
}

struct Nvml {
    dev: usize,
    util: unsafe extern "C" fn(usize, *mut [u32; 2]) -> i32,
    temp: unsafe extern "C" fn(usize, u32, *mut u32) -> i32,
    mem: unsafe extern "C" fn(usize, *mut [u64; 3]) -> i32,
    name: String,
}

fn nvml() -> Option<&'static Nvml> {
    static N: std::sync::OnceLock<Option<Nvml>> = std::sync::OnceLock::new();
    N.get_or_init(|| {
        let g = |n: &[u8]| sys32_proc("nvml.dll", n);
        let init = g(b"nvmlInit_v2\0")?;
        let by_index = g(b"nvmlDeviceGetHandleByIndex_v2\0")?;
        let util = g(b"nvmlDeviceGetUtilizationRates\0")?;
        let temp = g(b"nvmlDeviceGetTemperature\0")?;
        let mem = g(b"nvmlDeviceGetMemoryInfo\0")?;
        let name = g(b"nvmlDeviceGetName\0");
        // SAFETY: các hàm lấy từ nvml.dll của driver, chữ ký theo tài liệu NVML; con trỏ ra là biến cục bộ
        unsafe {
            let init: unsafe extern "C" fn() -> i32 = std::mem::transmute(init);
            if init() != 0 {
                return None;
            }
            let by_index: unsafe extern "C" fn(u32, *mut usize) -> i32 = std::mem::transmute(by_index);
            let mut dev = 0usize;
            if by_index(0, &mut dev) != 0 || dev == 0 {
                return None;
            }
            let mut nm = String::new();
            if let Some(f) = name {
                let f: unsafe extern "C" fn(usize, *mut u8, u32) -> i32 = std::mem::transmute(f);
                let mut b = [0u8; 96];
                if f(dev, b.as_mut_ptr(), b.len() as u32) == 0 {
                    let e = b.iter().position(|x| *x == 0).unwrap_or(b.len());
                    nm = String::from_utf8_lossy(&b[..e]).trim().to_string();
                }
            }
            Some(Nvml {
                dev,
                util: std::mem::transmute::<usize, unsafe extern "C" fn(usize, *mut [u32; 2]) -> i32>(util),
                temp: std::mem::transmute::<usize, unsafe extern "C" fn(usize, u32, *mut u32) -> i32>(temp),
                mem: std::mem::transmute::<usize, unsafe extern "C" fn(usize, *mut [u64; 3]) -> i32>(mem),
                name: nm,
            })
        }
    })
    .as_ref()
}

fn gpu_now() -> Option<GpuInfo> {
    let n = nvml()?;
    let mut u = [0u32; 2];
    let mut t = 0u32;
    let mut m = [0u64; 3];
    // SAFETY: dev hợp lệ từ nvmlDeviceGetHandleByIndex; con trỏ ra là biến cục bộ đúng kiểu
    unsafe {
        if (n.util)(n.dev, &mut u) != 0 {
            return None;
        }
        let temp = ((n.temp)(n.dev, 0, &mut t) == 0).then_some(t as f32);
        let mem = ((n.mem)(n.dev, &mut m) == 0 && m[0] > 0).then_some((m[2], m[0]));
        Some(GpuInfo { name: n.name.clone(), util: u[0] as f32 / 100.0, temp, mem })
    }
}

fn ram_bytes() -> Option<(u64, u64)> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut m: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    // SAFETY: cấu trúc đã đặt dwLength
    (unsafe { GlobalMemoryStatusEx(&mut m) } != 0 && m.ullTotalPhys > 0).then_some((m.ullTotalPhys - m.ullAvailPhys, m.ullTotalPhys))
}

/// Các ổ cứng trong máy + ổ mạng đã gắn (NAS). Chạy trong luồng riêng: ổ mạng rớt có thể treo vài giây.
fn drives_now() -> Vec<DriveInfo> {
    use windows_sys::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives};
    let mask = unsafe { GetLogicalDrives() };
    let mut out = Vec::new();
    for i in 2..26u32 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let letter = (b'A' + i as u8) as char;
        let root: Vec<u16> = format!("{letter}:\\").encode_utf16().chain([0]).collect();
        // SAFETY: chuỗi UTF-16 kết thúc 0
        let ty = unsafe { GetDriveTypeW(root.as_ptr()) };
        if ty != 3 && ty != 4 {
            continue; // chỉ ổ cứng (3) và ổ mạng (4); bỏ USB / CD
        }
        let (mut free, mut total, mut tfree) = (0u64, 0u64, 0u64);
        // SAFETY: như trên, con trỏ tới biến cục bộ
        if unsafe { GetDiskFreeSpaceExW(root.as_ptr(), &mut free, &mut total, &mut tfree) } == 0 || total == 0 {
            continue;
        }
        out.push(DriveInfo { letter, free: tfree, total, remote: ty == 4 });
    }
    out
}

static DRIVES: std::sync::Mutex<(Option<Instant>, bool, Vec<DriveInfo>)> = std::sync::Mutex::new((None, false, Vec::new()));

/// Mẫu xem trước (chụp ảnh không cần máy thật): số cố định, ghi rõ trong báo cáo
fn preview_sample(m: &mut SysMon) {
    let n = 16;
    m.cores = (0..n).map(|i| (0..CORE_DEPTH).map(|j| (0.12 + 0.75 * (((i * 7 + j * 3) % 11) as f32 / 10.0).powf(1.6)).min(0.97)).collect()).collect();
    m.gpu = Some(GpuInfo { name: "NVIDIA GeForce RTX 5060 Ti".into(), util: 0.34, temp: Some(52.0), mem: Some((3_200_000_000, 16_000_000_000)) });
    let g = 1_000_000_000u64;
    m.drives = vec![
        DriveInfo { letter: 'C', free: 18 * g, total: 476 * g, remote: false },
        DriveInfo { letter: 'D', free: 742 * g, total: 1863 * g, remote: false },
        DriveInfo { letter: 'E', free: 1210 * g, total: 1863 * g, remote: false },
        DriveInfo { letter: 'Z', free: 5400 * g, total: 7800 * g, remote: true },
    ];
    m.ram = Some((21 * g, 32 * g));
}

impl SysMon {
    /// gọi mỗi giây (cùng nhịp TELEMETRY)
    pub(super) fn tick(&mut self) {
        if crate::gui::preview() && std::env::var("DCB_PREVIEW_SYS").is_ok() {
            preview_sample(self);
            return;
        }
        if let Some(now) = core_times() {
            if self.prev.len() == now.len() {
                if self.cores.len() != now.len() {
                    self.cores = vec![Vec::new(); now.len()];
                }
                for (k, ((i0, t0), (i1, t1))) in self.prev.iter().zip(now.iter()).enumerate() {
                    let dt = (t1 - t0).max(1) as f32;
                    let v = (1.0 - (i1 - i0) as f32 / dt).clamp(0.0, 1.0);
                    let h = &mut self.cores[k];
                    h.push(v);
                    if h.len() > CORE_DEPTH {
                        h.remove(0);
                    }
                }
            }
            self.prev = now;
        }
        self.gpu = gpu_now();
        self.ram = ram_bytes();
        let mut g = DRIVES.lock().unwrap_or_else(|e| e.into_inner());
        if !g.1 && g.0.is_none_or(|t| t.elapsed() >= Duration::from_secs(20)) {
            g.1 = true;
            std::thread::spawn(|| {
                let v = drives_now();
                let mut g = DRIVES.lock().unwrap_or_else(|e| e.into_inner());
                *g = (Some(Instant::now()), false, v);
            });
        }
        self.drives = g.2.clone();
    }
}

pub(super) fn gb(b: u64) -> String {
    let g = b as f64 / 1e9;
    if g >= 1000.0 {
        format!("{:.1} TB", g / 1000.0)
    } else if g >= 10.0 {
        format!("{g:.0} GB")
    } else {
        format!("{g:.1} GB")
    }
}

/// thanh chia đốt (kiểu buồng lái): `n` đốt, sáng theo tỉ lệ; gần đầy -> vàng
fn seg_bar(p: &egui::Painter, r: Rect, v: Option<f32>, warn: f32) {
    let n = 24usize;
    let g = (r.width() / n as f32 * 0.22).max(1.0);
    let w = (r.width() - g * (n - 1) as f32) / n as f32;
    let lit = v.map(|v| (v.clamp(0.0, 1.0) * n as f32).round() as usize).unwrap_or(0);
    let hot = v.is_some_and(|v| v >= warn);
    for i in 0..n {
        let x = r.left() + i as f32 * (w + g);
        let sr = Rect::from_min_size(Pos2::new(x, r.top()), Vec2::new(w, r.height()));
        let on = i < lit;
        let col = if !on {
            c(28)
        } else if hot {
            rgb(WARM, 235)
        } else {
            c((150.0 + 100.0 * i as f32 / n as f32) as u8)
        };
        p.rect_filled(sr, 1.0, col);
    }
}

pub(super) fn machine_h(ty: Ty) -> f32 {
    ty.panel_h(5.0 * ty.row() * 1.05)
}

/// TRẠNG THÁI MÁY: CPU, RAM, GPU + nhiệt, ổ C, mạng
pub(super) fn draw_machine(p: &egui::Painter, r: Rect, ty: Ty, d: &HudData) {
    let inn = frame(p, r, "TRẠNG THÁI MÁY", false, ty);
    let m = &d.sys;
    let pct = |v: Option<f32>| v.map(|v| format!("{:.0}%", v * 100.0)).unwrap_or_else(|| "–".into());
    let c_drive = m.drives.iter().find(|x| x.letter == 'C');
    let gpu_v = m.gpu.as_ref().map(|g| g.util);
    let gpu_t = match &m.gpu {
        Some(g) => match g.temp {
            Some(t) => format!("{:.0}% · {t:.0}°C", g.util * 100.0),
            None => format!("{:.0}% · –°C", g.util * 100.0),
        },
        None => "–".into(),
    };
    let ram_t = m.ram.map(|(u, t)| format!("{} / {}", gb(u), gb(t))).unwrap_or_else(|| pct(Some(d.ram)));
    let rows: [(&str, Option<f32>, String, f32); 5] = [
        ("CPU", Some(d.cpu), pct(Some(d.cpu)), 0.9),
        ("RAM", Some(m.ram.map(|(u, t)| u as f32 / t as f32).unwrap_or(d.ram)), ram_t, 0.88),
        ("GPU", gpu_v, gpu_t, if m.gpu.as_ref().and_then(|g| g.temp).is_some_and(|t| t >= 80.0) { 0.0 } else { 0.9 }),
        ("Ổ C", c_drive.map(|x| 1.0 - x.free as f32 / x.total as f32), c_drive.map(|x| format!("trống {}", gb(x.free))).unwrap_or_else(|| "–".into()), 0.9),
        ("MẠNG", Some((d.net_down / 12_500_000.0).min(1.0)), format!("↓ {}  ↑ {}", human_rate(d.net_down), human_rate(d.net_up)), 2.0),
    ];
    let dy = inn.height() / rows.len() as f32;
    let kw = ty.b * 4.2;
    let vw = (inn.width() * 0.38).max(ty.b * 9.0);
    for (i, (k, v, t, warn)) in rows.iter().enumerate() {
        let y = inn.top() + dy * (i as f32 + 0.5);
        let hot = v.is_some_and(|v| v >= *warn);
        spaced(p, Pos2::new(inn.left(), y), Align2::LEFT_CENTER, k, ty.small(), c(230), ty.gap());
        let br = Rect::from_min_max(Pos2::new(inn.left() + kw, y - ty.b * 0.32), Pos2::new(inn.right() - vw - ty.b * 0.6, y + ty.b * 0.32));
        if br.width() > ty.b * 2.0 {
            seg_bar(p, br, *v, *warn);
        }
        put_shrink(p, Pos2::new(inn.right(), y), Align2::RIGHT_CENTER, t, ty.small(), if hot { rgb(WARM, 245) } else { white(235) }, ty.gap() * 0.5, vw);
    }
}

/// hộp 3D (mặt trước + nóc + hông phải) theo phép chiếu xiên; a = độ đậm 0..1
/// T137V3: cot kinh phat sang nhu ITACHI (truoc: hop phang, duc): quang, mat truoc chuyen sac sang dan len tren,
/// van ngang min, mat tren gan trang, canh sang
fn box3d(p: &egui::Painter, base: Pos2, w: f32, h: f32, dep: Vec2, col: Color32, a: f32) {
    let f = Rect::from_min_max(Pos2::new(base.x, base.y - h), Pos2::new(base.x + w, base.y));
    let lit = lighten(col, 0.18);
    // quang (2 lop) - lam cot "phat sang" tren nen toi
    p.rect_filled(f.expand(w * 0.5), w * 0.45, col.gamma_multiply(0.08 * a));
    p.rect_filled(f.expand(w * 0.2), w * 0.18, col.gamma_multiply(0.2 * a));
    let top = vec![f.left_top(), f.left_top() + dep, f.right_top() + dep, f.right_top()];
    let side = vec![f.right_top(), f.right_top() + dep, f.right_bottom() + dep, f.right_bottom()];
    p.add(Shape::convex_polygon(side, col.gamma_multiply(0.5 * a), Stroke::NONE));
    // mat truoc: mau dam o 2 mep, giua sang (soc sang doc giua nhu cot kinh goc), sang dan len tren
    let mut m = egui::Mesh::default();
    let xs = [f.left(), f.left() + f.width() * 0.5, f.right()];
    for (k, x) in xs.iter().enumerate() {
        let (lo, hi) = if k == 1 { (lighten(col, 0.35).gamma_multiply(0.9 * a), lighten(col, 0.7).gamma_multiply(a)) } else { (col.gamma_multiply(0.8 * a), lit.gamma_multiply(a)) };
        m.colored_vertex(Pos2::new(*x, f.bottom()), lo);
        m.colored_vertex(Pos2::new(*x, f.top()), hi);
    }
    for k in 0..2u32 {
        let i = k * 2;
        m.add_triangle(i, i + 1, i + 3);
        m.add_triangle(i, i + 3, i + 2);
    }
    p.add(Shape::mesh(m));
    // van ngang
    let gap = (w * 0.2).max(3.0);
    let mut y = f.bottom() - gap;
    while y > f.top() + 1.0 {
        p.line_segment([Pos2::new(f.left() + 0.5, y), Pos2::new(f.right() - 0.5, y)], Stroke::new(1.0, Color32::from_black_alpha((26.0 * a) as u8)));
        y -= gap;
    }
    p.add(Shape::convex_polygon(top, Color32::from_rgba_unmultiplied(235, 250, 255, (235.0 * a) as u8), Stroke::NONE));
    let edge = Stroke::new(1.0, Color32::from_rgba_unmultiplied(235, 250, 255, (200.0 * a) as u8));
    p.line_segment([f.left_top(), f.left_bottom()], edge);
    p.line_segment([f.right_top(), f.right_bottom()], edge);
}

fn lighten(c: Color32, k: f32) -> Color32 {
    let m = |v: u8| (v as f32 + (255.0 - v as f32) * k) as u8;
    Color32::from_rgb(m(c.r()), m(c.g()), m(c.b()))
}

pub(super) fn cores_h(ty: Ty) -> f32 {
    ty.panel_h(ty.b * 11.0)
}

/// NHÂN XỬ LÝ: mỗi luồng 1 cột, cao = tải, sâu = các giây vừa qua (cũ ở xa, mờ dần)
pub(super) fn draw_cores(p: &egui::Painter, r: Rect, ty: Ty, d: &HudData) {
    let n = d.sys.cores.len();
    let title = if n > 0 { format!("NHÂN XỬ LÝ · {n} LUỒNG") } else { "NHÂN XỬ LÝ".into() };
    let inn = frame(p, r, &title, false, ty);
    let foot = inn.bottom() - ty.b * 0.5;
    put_shrink(p, Pos2::new(inn.left(), foot), Align2::LEFT_CENTER, "Cao là tải · sâu là các giây vừa qua", ty.small() * 0.9, c(170), 0.0, inn.width());
    if n == 0 {
        put_shrink(p, inn.center(), Align2::CENTER_CENTER, "–", ty.head(), c(150), 0.0, inn.width());
        return;
    }
    let area = Rect::from_min_max(inn.min, Pos2::new(inn.right(), foot - ty.b * 0.9));
    let depth = CORE_DEPTH as f32;
    // chiều sâu: mỗi giây lùi lên-phải 1 bước
    let step = Vec2::new(area.width() * 0.022, -area.height() * 0.045);
    let span = area.width() - step.x * depth;
    let cw = span / n as f32;
    let bw = cw * 0.82;
    let hmax = area.height() + step.y * depth - ty.b * 0.4;
    let base0 = Pos2::new(area.left(), area.bottom());
    // sàn lưới
    for j in 0..=CORE_DEPTH {
        let o = base0 + step * j as f32;
        p.line_segment([o, o + Vec2::new(span, 0.0)], Stroke::new(1.0, c(if j == 0 { 90 } else { 30 })));
    }
    for i in 0..=n {
        let o = base0 + Vec2::new(cw * i as f32, 0.0);
        p.line_segment([o, o + step * depth], Stroke::new(1.0, c(26)));
    }
    // vẽ từ xa tới gần, từ phải qua trái để mặt hông không đè sai
    let acc = c(255);
    for j in (0..CORE_DEPTH).rev() {
        for i in (0..n).rev() {
            let h = &d.sys.cores[i];
            let k = h.len() as isize - 1 - j as isize;
            if k < 0 {
                continue;
            }
            let v = h[k as usize];
            let a = 1.0 - j as f32 / depth * 0.72;
            let col = if v >= 0.9 { rgb(WARM, 255) } else { acc };
            let base = base0 + step * j as f32 + Vec2::new(cw * i as f32 + (cw - bw) / 2.0, 0.0);
            // cot thap van hien 1 khoi nho (nhu goc: luon co hang hop)
            box3d(p, base, bw, (v * hmax).max(ty.b * 0.35), step * 0.7, col, a);
        }
    }
}

pub(super) fn storage_h(ty: Ty) -> f32 {
    ty.panel_h(ty.b * 10.0)
}

/// Ổ ĐĨA: mỗi ổ 1 cột kính 3D, phần đặc = đã dùng; còn dưới 10% -> vàng
pub(super) fn draw_storage(p: &egui::Painter, r: Rect, ty: Ty, d: &HudData) {
    let ds = &d.sys.drives;
    let free: u64 = ds.iter().filter(|x| !x.remote).map(|x| x.free).sum();
    let inn = frame_r(p, r, "Ổ ĐĨA", false, ty, ty.b * 9.0);
    let yt = r.top() + ty.head_h() * 0.45;
    if !ds.is_empty() {
        put_shrink(p, Pos2::new(r.right() - ty.pad(), yt), Align2::RIGHT_CENTER, &format!("trống {}", gb(free)), ty.small(), c(220), 0.0, ty.b * 8.5);
    }
    if ds.is_empty() {
        put_shrink(p, inn.center(), Align2::CENTER_CENTER, "–", ty.head(), c(150), 0.0, inn.width());
        return;
    }
    let n = ds.len().min(8);
    let lab_h = ty.b * 2.6;
    let area = Rect::from_min_max(inn.min, Pos2::new(inn.right(), inn.bottom() - lab_h));
    let cw = area.width() / n as f32;
    let bw = (cw * 0.34).min(ty.b * 2.4);
    let dep = Vec2::new(bw * 0.38, -bw * 0.32);
    let hmax = area.height() + dep.y - ty.b * 0.3;
    for (i, x) in ds.iter().take(n).enumerate() {
        let used = 1.0 - x.free as f32 / x.total as f32;
        let low = (x.free as f32 / x.total as f32) < 0.10;
        let col = if low { rgb(WARM, 255) } else { c(255) };
        let cx = area.left() + cw * (i as f32 + 0.5);
        let base = Pos2::new(cx - bw / 2.0, area.bottom());
        // be luoi duoi chan cot
        let pad = bw * 0.45;
        let fl = [Pos2::new(base.x - pad, base.y + pad * 0.25), Pos2::new(base.x + bw + pad, base.y + pad * 0.25)];
        for k in 0..3 {
            let o = dep * (k as f32 / 2.0) * 1.6;
            p.line_segment([fl[0] + o, fl[1] + o], Stroke::new(1.0, col.gamma_multiply(0.22)));
        }
        for k in 0..4 {
            let x = fl[0].x + (fl[1].x - fl[0].x) * k as f32 / 3.0;
            p.line_segment([Pos2::new(x, fl[0].y), Pos2::new(x, fl[0].y) + dep * 1.6], Stroke::new(1.0, col.gamma_multiply(0.18)));
        }
        // vỏ kính (rỗng): đủ 12 cạnh, cạnh sau mờ hơn
        let shell = Rect::from_min_max(Pos2::new(base.x, base.y - hmax), Pos2::new(base.x + bw, base.y));
        let sk = Stroke::new(1.2, lighten(col, 0.55).gamma_multiply(0.85));
        let sb = Stroke::new(1.0, col.gamma_multiply(0.3));
        p.rect_filled(shell, 0.0, col.gamma_multiply(0.04));
        p.line_segment([shell.left_bottom() + dep, shell.left_top() + dep], sb);
        p.line_segment([shell.left_bottom(), shell.left_bottom() + dep], sb);
        p.line_segment([shell.left_bottom() + dep, shell.right_bottom() + dep], sb);
        p.rect_stroke(shell, 0.0, sk, egui::StrokeKind::Inside);
        p.add(Shape::closed_line(vec![shell.left_top(), shell.left_top() + dep, shell.right_top() + dep, shell.right_top()], sk));
        p.line_segment([shell.right_bottom(), shell.right_bottom() + dep], sk);
        p.line_segment([shell.right_top() + dep, shell.right_bottom() + dep], sk);
        // phan dac hoi nho hon vo (nam trong kinh)
        let ins = bw * 0.12;
        box3d(p, base + Vec2::new(ins, -ins * 0.5), bw - ins * 2.0, (used * (hmax - ins * 1.5)).max(2.0), dep * 0.8, col, 1.0);
        let ly = area.bottom() + ty.b * 0.85;
        put_shrink(p, Pos2::new(cx, ly), Align2::CENTER_CENTER, &format!("{}{}", x.letter, if x.remote { " · NAS" } else { "" }), ty.b, white(240), ty.gap(), cw);
        put_shrink(p, Pos2::new(cx, ly + ty.b * 1.2), Align2::CENTER_CENTER, &gb(x.free), ty.small() * 0.9, if low { rgb(WARM, 245) } else { c(200) }, 0.0, cw);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_read() {
        assert_eq!(gb(18_000_000_000), "18 GB");
        assert_eq!(gb(1_500_000_000_000), "1.5 TB");
        assert_eq!(gb(4_200_000_000), "4.2 GB");
    }

    #[test]
    fn real_core_times_and_ram() {
        // máy Windows nào cũng phải đọc được tải từng nhân và RAM
        let t = core_times().expect("đọc tải từng nhân");
        assert!(!t.is_empty());
        assert!(t.iter().all(|(i, tot)| *tot >= *i));
        let (u, tot) = ram_bytes().expect("đọc RAM");
        assert!(u <= tot && tot > 0);
    }
}
