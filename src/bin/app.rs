//! DCB.exe — app chay ngam + cua so (khong hien cua so dong lenh).
#![windows_subsystem = "windows"]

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
    agentbot::paths::log_panics();
    if let Err(e) = agentbot::gui::main() {
        agentbot::paths::log_line("agentbot.log", &format!("app lỗi: {e}"));
    }
}
