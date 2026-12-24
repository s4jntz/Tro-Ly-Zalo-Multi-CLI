//! webview2-com-sys 0.39.1 — ban sua cho DCB (xem README.md).
//! WebView2Loader.dll nap LUC CHAY (thieu DLL -> HRESULT loi, khong bat hop loi Windows).
#[allow(
    non_snake_case,
    non_upper_case_globals,
    non_camel_case_types,
    dead_code,
    clippy::all
)]
pub mod Microsoft {
    pub mod Web {
        pub mod WebView2 {
            pub mod Win32 {
                mod windows_core {
                    macro_rules! link_webview2 {
                        ($library:literal $abi:literal fn $name:ident ($($arg:ident : $argty:ty),* $(,)?) -> $ret:ty) => (
                            unsafe fn $name($($arg: $argty),*) -> $ret {
                                match crate::loader::symbol(concat!(stringify!($name), "\0")) {
                                    Some(p) => {
                                        let f: unsafe extern $abi fn($($argty),*) -> $ret = unsafe { ::core::mem::transmute(p) };
                                        unsafe { f($($arg),*) }
                                    }
                                    None => crate::loader::missing(),
                                }
                            }
                        )
                    }

                    pub(crate) use ::windows_core::*;
                    pub(crate) use link_webview2 as link;
                }

                include!("bindings.rs");
            }
        }
    }
}

pub mod declared_interfaces;

/// Nap WebView2Loader.dll luc chay: chi tim trong thu muc cua exe va System32 (khong tim thu muc
/// hien hanh / PATH de tranh nap nham DLL). Tat hop loi Windows trong luc nap.
pub mod loader {
    use std::sync::OnceLock;

    pub type Proc = unsafe extern "system" fn() -> isize;

    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryExW(name: *const u16, file: isize, flags: u32) -> isize;
        fn GetProcAddress(module: isize, name: *const u8) -> Option<Proc>;
        fn SetThreadErrorMode(new: u32, old: *mut u32) -> i32;
    }

    const SEM_FAILCRITICALERRORS: u32 = 0x0001;
    const SEM_NOOPENFILEERRORBOX: u32 = 0x8000;
    const LOAD_LIBRARY_SEARCH_APPLICATION_DIR: u32 = 0x0000_0200;
    const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x0000_0800;
    /// HRESULT_FROM_WIN32(ERROR_MOD_NOT_FOUND)
    pub const E_MOD_NOT_FOUND: i32 = 0x8007_007Eu32 as i32;

    static MODULE: OnceLock<isize> = OnceLock::new();

    fn module() -> isize {
        *MODULE.get_or_init(|| unsafe {
            let mut old = 0u32;
            SetThreadErrorMode(SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX, &mut old);
            let name: Vec<u16> = "WebView2Loader.dll\0".encode_utf16().collect();
            let h = LoadLibraryExW(name.as_ptr(), 0, LOAD_LIBRARY_SEARCH_APPLICATION_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32);
            SetThreadErrorMode(old, std::ptr::null_mut());
            h
        })
    }

    /// Co nap duoc WebView2Loader.dll khong (ket qua giu cho ca tien trinh)
    pub fn available() -> bool {
        module() != 0
    }

    /// `name` ket thuc bang \0
    pub fn symbol(name: &str) -> Option<Proc> {
        debug_assert!(name.ends_with('\0'));
        let h = module();
        if h == 0 {
            return None;
        }
        unsafe { GetProcAddress(h, name.as_ptr()) }
    }

    pub fn missing() -> ::windows_core::HRESULT {
        ::windows_core::HRESULT(E_MOD_NOT_FOUND)
    }
}
