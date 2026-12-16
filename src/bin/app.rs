//! DCB — app HUD chay ngam + cua so (khong hien cua so dong lenh). Hien chi co tren Windows.
#![windows_subsystem = "windows"]

#[cfg(windows)]
fn main() {
    // khong bao gio de Windows bat hop loi (thieu DLL / o dia loi...) len man hinh anh: loi -> ghi nhat ky
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn SetErrorMode(mode: u32) -> u32;
        }
        // SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX
        unsafe { SetErrorMode(0x0001 | 0x8000) };
    }
    if let Err(e) = agentbot::gui::main() {
        agentbot::paths::log_line("agentbot.log", &format!("app lỗi: {e}"));
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("DCB (HUD) hiện chỉ có trên Windows. Trên macOS / Linux dùng: agentbot start (chạy nền) hoặc agentbot run (chạy ở cửa sổ này).");
    std::process::exit(2);
}
