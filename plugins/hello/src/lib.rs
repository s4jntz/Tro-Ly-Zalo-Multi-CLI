//! Plugin mẫu `hello` (t113 P0): chào, đẩy dòng lên HUD, và các lệnh thử độ an toàn của bộ nạp.
//!   agentbot.exe hello [tên]          → chào + 1 dòng "PLUGIN" trên luồng sự kiện HUD
//!   agentbot.exe hello thu-panic      → panic trong DLL: lõi phải nhận lỗi, DCB không sập
//!   agentbot.exe hello thu-quyen      → gọi quyền không khai (zalo.owner): lõi phải từ chối
//!   agentbot.exe hello thu-cham <giây> → chạy lâu: quá timeout thì lõi đánh dấu TREO
use dcb_plugin_sdk::{export_plugin, HostHandle, Manifest, Plugin};

struct Hello {
    host: HostHandle,
}

impl Plugin for Hello {
    fn manifest() -> Manifest {
        Manifest::new("hello", env!("CARGO_PKG_VERSION"))
            .commands(&["hello"])
            .perms(&["hud.event", "kv"])
            .timeout(20)
            .about("Plugin mẫu: chào và thử độ an toàn của bộ nạp")
    }
    fn new(host: HostHandle) -> Self {
        host.log("khởi tạo");
        Hello { host }
    }
    fn call(&self, _cmd: &str, args: &[String]) -> Result<String, String> {
        match args.first().map(|s| s.as_str()) {
            Some("thu-panic") => panic!("thử panic trong plugin hello"),
            #[cfg(feature = "thu-sap")]
            Some("thu-sap") => unsafe {
                std::ptr::write_volatile(std::ptr::null_mut::<u32>(), 1);
                Ok(String::new())
            },
            Some("thu-quyen") => match self.host.notify_owner("thử") {
                Ok(_) => Err("LỖI: lõi cho gọi quyền không khai".into()),
                Err(e) => Ok(format!("đúng: lõi từ chối — {e}")),
            },
            Some("thu-cham") => {
                let s: u64 = args.get(1).and_then(|x| x.parse().ok()).unwrap_or(30);
                std::thread::sleep(std::time::Duration::from_secs(s));
                Ok(format!("xong sau {s} giây"))
            }
            other => {
                let name = other.unwrap_or("anh");
                let n: u64 = self.host.kv_get("dem").ok().and_then(|s| s.parse().ok()).unwrap_or(0) + 1;
                let _ = self.host.kv_set("dem", &n.to_string());
                let _ = self.host.hud_event(&format!("chào {name} (lần {n})"));
                Ok(format!("Xin chào {name}! Plugin hello {} chạy trong DCB, lần gọi thứ {n}.", env!("CARGO_PKG_VERSION")))
            }
        }
    }
    fn selftest(&self) -> Result<String, String> {
        // CHỈ bản build thử thu-sap: DCB_HELLO_SAP_SELFTEST=1 → sập ngay trong selftest (thử kiểm định bắt DLL làm sập)
        #[cfg(feature = "thu-sap")]
        if std::env::var("DCB_HELLO_SAP_SELFTEST").as_deref() == Ok("1") {
            unsafe { std::ptr::write_volatile(std::ptr::null_mut::<u32>(), 1) };
        }
        self.host.kv_get("dem").map(|_| "ok".into())
    }
}

export_plugin!(Hello);
