//! SDK plugin DLL cho DCB (t113, anh chọn DLL 19/12/2026).
//!
//! Ranh giới DLL chỉ dùng C ABI: hàm `extern "C"`, chuỗi JSON UTF-8 (`*const c_char`), struct `#[repr(C)]`.
//! Không có kiểu Rust nào đi qua ranh giới, nên lõi và plugin build khác lúc vẫn nói chuyện được,
//! miễn `ABI_VERSION` khớp. Mọi hàm xuất ra đều bọc `catch_unwind`: panic thành lỗi JSON, không vượt DLL.
//!
//! Viết plugin:
//! ```ignore
//! struct Hello { host: dcb_plugin_sdk::HostHandle }
//! impl dcb_plugin_sdk::Plugin for Hello {
//!     fn manifest() -> Manifest { Manifest::new("hello", env!("CARGO_PKG_VERSION")).commands(&["hello"]).perms(&["hud.event"]) }
//!     fn new(host: HostHandle) -> Self { Hello { host } }
//!     fn call(&self, cmd: &str, args: &[String]) -> Result<String, String> { Ok("xin chào".into()) }
//! }
//! dcb_plugin_sdk::export_plugin!(Hello);
//! ```
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::ffi::{c_char, c_void, CStr, CString};

/// Phiên bản giao diện DLL. Đổi bất cứ thứ gì ở `Host` hoặc chữ ký các hàm `dcb_*` thì phải tăng số này;
/// lõi từ chối DLL lệch số.
pub const ABI_VERSION: u32 = 1;
/// Chữ ký SDK ghi trong manifest (lõi chỉ nhận đúng chuỗi này)
pub const SDK_SIG: &str = "dcb-plugin-sdk/1";

/// Lõi đưa cho plugin lúc `dcb_init`. Sống tới khi plugin bị dỡ.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Host {
    pub abi: u32,
    /// mã riêng của plugin (lõi dùng để biết ai gọi và kiểm quyền)
    pub ctx: *const c_void,
    /// gửi yêu cầu JSON cho lõi, nhận JSON {"ok":bool,"out":..,"err":..}; chuỗi trả về phải trả lại bằng `free`
    pub call: unsafe extern "C" fn(ctx: *const c_void, req: *const c_char) -> *mut c_char,
    pub free: unsafe extern "C" fn(s: *mut c_char),
}

/// Bản khai của plugin
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Manifest {
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub sdk: String,
    /// lệnh con: `agentbot.exe <lệnh> ...` chuyển cho plugin này
    #[serde(default)]
    pub commands: Vec<String>,
    /// quyền xin lõi: hud.event, zalo.owner, kv (log luôn được)
    #[serde(default)]
    pub perms: Vec<String>,
    /// chạy thường trực (plugin tự mở luồng trong `new`, dừng trong `stop`)
    #[serde(default)]
    pub service: bool,
    /// lõi chờ mỗi lệnh tối đa bấy nhiêu giây (0 = mặc định 60)
    #[serde(default)]
    pub timeout_secs: u64,
    #[serde(default)]
    pub about: String,
}

impl Manifest {
    pub fn new(name: &str, version: &str) -> Self {
        Manifest { name: name.into(), version: version.into(), sdk: SDK_SIG.into(), ..Default::default() }
    }
    pub fn commands(mut self, c: &[&str]) -> Self {
        self.commands = c.iter().map(|s| s.to_string()).collect();
        self
    }
    pub fn perms(mut self, p: &[&str]) -> Self {
        self.perms = p.iter().map(|s| s.to_string()).collect();
        self
    }
    pub fn about(mut self, a: &str) -> Self {
        self.about = a.into();
        self
    }
    pub fn timeout(mut self, secs: u64) -> Self {
        self.timeout_secs = secs;
        self
    }
    pub fn service(mut self, on: bool) -> Self {
        self.service = on;
        self
    }
}

/// Tay cầm gọi lõi, giữ trong plugin
#[derive(Clone, Copy)]
pub struct HostHandle(Host);
// Host chỉ chứa con trỏ hàm của lõi + ctx bất biến; lõi đảm bảo gọi được từ mọi luồng
unsafe impl Send for HostHandle {}
unsafe impl Sync for HostHandle {}

impl HostHandle {
    /// Gửi yêu cầu bất kỳ cho lõi
    pub fn request(&self, req: Value) -> Result<String, String> {
        let s = CString::new(req.to_string()).map_err(|e| e.to_string())?;
        let r = unsafe { (self.0.call)(self.0.ctx, s.as_ptr()) };
        if r.is_null() {
            return Err("lõi không trả lời".into());
        }
        let text = unsafe { CStr::from_ptr(r) }.to_string_lossy().into_owned();
        unsafe { (self.0.free)(r) };
        let v: Value = serde_json::from_str(&text).map_err(|e| format!("lõi trả JSON sai: {e}"))?;
        if v["ok"].as_bool() == Some(true) {
            Ok(v["out"].as_str().unwrap_or("").to_string())
        } else {
            Err(v["err"].as_str().unwrap_or("lỗi không rõ").to_string())
        }
    }
    pub fn log(&self, text: &str) {
        let _ = self.request(json!({"op": "log", "text": text}));
    }
    /// Dòng lên luồng sự kiện HUD (quyền hud.event)
    pub fn hud_event(&self, text: &str) -> Result<String, String> {
        self.request(json!({"op": "hud.event", "text": text}))
    }
    /// Nhắn anh qua Zalo (quyền zalo.owner)
    pub fn notify_owner(&self, text: &str) -> Result<String, String> {
        self.request(json!({"op": "zalo.owner", "text": text}))
    }
    /// Bộ nhớ riêng của plugin (quyền kv)
    pub fn kv_get(&self, key: &str) -> Result<String, String> {
        self.request(json!({"op": "kv.get", "key": key}))
    }
    pub fn kv_set(&self, key: &str, val: &str) -> Result<String, String> {
        self.request(json!({"op": "kv.set", "key": key, "val": val}))
    }
}

pub trait Plugin: Send + Sync + 'static {
    fn manifest() -> Manifest
    where
        Self: Sized;
    fn new(host: HostHandle) -> Self
    where
        Self: Sized;
    /// Chạy 1 lệnh. Ok = chữ in cho người gọi
    fn call(&self, cmd: &str, args: &[String]) -> Result<String, String>;
    /// Lõi chạy ngay sau khi nạp; lỗi = không nhận bản này
    fn selftest(&self) -> Result<String, String> {
        Ok("ok".into())
    }
    /// Trước khi dỡ: dừng mọi luồng plugin tự mở
    fn stop(&self) {}
}

// ───────────── phần dưới dành cho macro `export_plugin!` ─────────────

#[doc(hidden)]
pub type Slot<T> = std::sync::Mutex<Option<std::sync::Arc<T>>>;

fn panic_text(e: Box<dyn std::any::Any + Send>) -> String {
    e.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| e.downcast_ref::<String>().cloned()).unwrap_or_else(|| "panic".into())
}

#[doc(hidden)]
pub fn __out(v: Value) -> *mut c_char {
    CString::new(v.to_string().replace('\0', "")).map(|c| c.into_raw()).unwrap_or(std::ptr::null_mut())
}

#[doc(hidden)]
pub fn __manifest<T: Plugin>() -> *mut c_char {
    match std::panic::catch_unwind(T::manifest) {
        Ok(mut m) => {
            m.sdk = SDK_SIG.into();
            __out(serde_json::to_value(&m).unwrap_or(Value::Null))
        }
        Err(e) => __out(json!({"error": panic_text(e)})),
    }
}

/// # Safety
/// `h` phải là con trỏ hợp lệ tới `Host` lõi giữ sống tới khi dỡ plugin
#[doc(hidden)]
pub unsafe fn __init<T: Plugin>(slot: &Slot<T>, h: *const Host) -> i32 {
    if h.is_null() {
        return -1;
    }
    let host = *h;
    if host.abi != ABI_VERSION {
        return -2;
    }
    // panic trong plugin: ghi vào nhật ký DCB (qua lõi) thay vì stderr (DCB không có cửa sổ dòng lệnh)
    let hh = HostHandle(host);
    std::panic::set_hook(Box::new(move |info| {
        hh.log(&format!("panic: {info}").replace(['\r', '\n'], " "));
    }));
    match std::panic::catch_unwind(|| T::new(HostHandle(host))) {
        Ok(p) => {
            *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(std::sync::Arc::new(p));
            0
        }
        Err(_) => -3,
    }
}

/// # Safety
/// `req` là chuỗi C kết thúc 0 (JSON {"cmd":..,"args":[..]})
#[doc(hidden)]
pub unsafe fn __call<T: Plugin>(slot: &Slot<T>, req: *const c_char) -> *mut c_char {
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Result<String, String> {
        if req.is_null() {
            return Err("yêu cầu rỗng".into());
        }
        let v: Value = serde_json::from_str(&CStr::from_ptr(req).to_string_lossy()).map_err(|e| format!("yêu cầu JSON sai: {e}"))?;
        let cmd = v["cmd"].as_str().unwrap_or("").to_string();
        let args: Vec<String> = v["args"].as_array().map(|a| a.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect()).unwrap_or_default();
        let p = slot.lock().unwrap_or_else(|e| e.into_inner()).clone().ok_or("plugin chưa init")?;
        if cmd == "__selftest" {
            p.selftest()
        } else {
            p.call(&cmd, &args)
        }
    }));
    match r {
        Ok(Ok(s)) => __out(json!({"ok": true, "out": s})),
        Ok(Err(e)) => __out(json!({"ok": false, "err": e})),
        Err(e) => __out(json!({"ok": false, "err": format!("plugin panic: {}", panic_text(e)), "panic": true})),
    }
}

#[doc(hidden)]
pub fn __stop<T: Plugin>(slot: &Slot<T>) {
    let p = slot.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(p) = p {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| p.stop()));
    }
}

/// # Safety
/// `s` phải do chính DLL này cấp (`dcb_manifest` / `dcb_call`)
#[doc(hidden)]
pub unsafe fn __free(s: *mut c_char) {
    if !s.is_null() {
        drop(CString::from_raw(s));
    }
}

/// Xuất 6 hàm C cho lõi DCB nạp
#[macro_export]
macro_rules! export_plugin {
    ($t:ty) => {
        static __DCB_SLOT: $crate::Slot<$t> = std::sync::Mutex::new(None);
        #[no_mangle]
        pub extern "C" fn dcb_abi() -> u32 {
            $crate::ABI_VERSION
        }
        #[no_mangle]
        pub extern "C" fn dcb_manifest() -> *mut std::ffi::c_char {
            $crate::__manifest::<$t>()
        }
        /// # Safety
        /// lõi DCB gọi với Host hợp lệ
        #[no_mangle]
        pub unsafe extern "C" fn dcb_init(h: *const $crate::Host) -> i32 {
            $crate::__init::<$t>(&__DCB_SLOT, h)
        }
        /// # Safety
        /// lõi DCB gọi với chuỗi JSON kết thúc 0
        #[no_mangle]
        pub unsafe extern "C" fn dcb_call(req: *const std::ffi::c_char) -> *mut std::ffi::c_char {
            $crate::__call::<$t>(&__DCB_SLOT, req)
        }
        #[no_mangle]
        pub extern "C" fn dcb_stop() {
            $crate::__stop::<$t>(&__DCB_SLOT)
        }
        /// # Safety
        /// chỉ trả lại chuỗi do DLL này cấp
        #[no_mangle]
        pub unsafe extern "C" fn dcb_free(s: *mut std::ffi::c_char) {
            $crate::__free(s)
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn manifest_builder() {
        let m = Manifest::new("a", "1.0.0").commands(&["x"]).perms(&["kv"]).timeout(5);
        assert_eq!(m.sdk, SDK_SIG);
        let s = serde_json::to_string(&m).unwrap();
        let back: Manifest = serde_json::from_str(&s).unwrap();
        assert_eq!(back, m);
    }
}
