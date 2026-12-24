//! Plugin `backup` (t113 P2): phần CHẠY sao lưu và đẩy Google Drive, chuyển nguyên từ lõi.
//! Cấu hình bản sao lưu, lịch Task Scheduler, mật khẩu file nén (DPAPI) vẫn nằm trong lõi (agentbot::backup).
//! Lõi gọi bằng plugins::invoke_here_progress: chạy ngay trong tiến trình gọi như trước, không giới hạn 30 phút.
//!   backup-engine run <id>                    → JSON Status
//!   backup-engine gdrive-plain <file> <thư mục> → JSON {up, perms}
pub mod drive;
pub mod engine;

use dcb_plugin_sdk::{export_plugin, HostHandle, Manifest, Plugin};
use serde_json::json;

const USAGE: &str = "backup-engine run <id> | backup-engine gdrive-plain <file trong thư mục tạm> <thư mục Drive>";

struct Backup;

impl Plugin for Backup {
    fn manifest() -> Manifest {
        Manifest::new("backup", env!("CARGO_PKG_VERSION"))
            .commands(&["backup-engine"])
            .timeout(1800)
            .about("Chạy sao lưu (nén zip / 7z AES-256, kiểm lại, giữ N bản) và đẩy lên Google Drive qua Antigravity")
    }
    fn new(_host: HostHandle) -> Self {
        Backup
    }
    fn call(&self, _cmd: &str, a: &[String]) -> Result<String, String> {
        let arg = |i: usize| a.get(i).cloned().unwrap_or_default();
        match a.first().map(|s| s.as_str()) {
            Some("run") => {
                let id = arg(1);
                let p = agentbot::plugins::progress_writer(&format!("backup-{id}"));
                let st = engine::run(&id, &p).map_err(|e| format!("{e:#}"))?;
                serde_json::to_string(&st).map_err(|e| e.to_string())
            }
            Some("gdrive-plain") => {
                let p = agentbot::plugins::progress_writer("gdrive-plain");
                let (up, perms) = drive::upload_plain(std::path::Path::new(&arg(1)), &arg(2), &p).map_err(|e| format!("{e:#}"))?;
                Ok(json!({"up": up, "perms": perms}).to_string())
            }
            _ => Ok(USAGE.into()),
        }
    }
    fn selftest(&self) -> Result<String, String> {
        if !agentbot::gdrive::safe_name("DCB-SaoLuu") || agentbot::gdrive::safe_name("a b") {
            return Err("kiểm tên Drive sai".into());
        }
        if !drive::quota_hit("Quota exceeded") {
            return Err("nhận lỗi hết lượt Drive sai".into());
        }
        Ok("ok".into())
    }
}

export_plugin!(Backup);
