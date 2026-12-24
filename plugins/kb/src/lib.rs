//! Plugin `kb` (t113 P1): kho Knowledge Base trên NAS. Lõi (HUD trang KB, `agentbot.exe kb ...`, hook phiên
//! Claude, kiểm lại hằng tuần) gọi qua lệnh `kb-store`; trả JSON hoặc chữ.
//!   kb-store list | index | weekly | log
//!   kb-store read <rel>
//!   kb-store save <rel> <who> <why> <text>
//!   kb-store delete|reject <rel> <who> <why>
//!   kb-store approve <rel> <who>
//!   kb-store state <id> <replies JSON>
//!   kb-store replies <ids JSON>
pub mod store;

use agentbot::config::Config;
use dcb_plugin_sdk::{export_plugin, HostHandle, Manifest, Plugin};

const USAGE: &str = "kb-store list | index | weekly | log | read <rel> | save <rel> <who> <why> <text> | delete|reject <rel> <who> <why> | approve <rel> <who> | state <id> <replies JSON> | replies <ids JSON>";

struct Kb;

fn arg(a: &[String], i: usize) -> Result<&str, String> {
    a.get(i).map(|s| s.as_str()).ok_or_else(|| format!("thiếu tham số. {USAGE}"))
}

fn cfg() -> Result<Config, String> {
    Config::load().map_err(|e| format!("không đọc được cấu hình: {e}"))
}

fn e2s(e: anyhow::Error) -> String {
    format!("{e:#}")
}

impl Plugin for Kb {
    fn manifest() -> Manifest {
        Manifest::new("kb", env!("CARGO_PKG_VERSION"))
            .commands(&["kb-store"])
            .timeout(60)
            .about("Knowledge Base trên NAS: đọc, ghi, duyệt, bản cũ vào _history, nhật ký _log.md")
    }
    fn new(_host: HostHandle) -> Self {
        Kb
    }
    fn call(&self, _cmd: &str, a: &[String]) -> Result<String, String> {
        let Some(op) = a.first().map(|s| s.as_str()) else { return Ok(USAGE.into()) };
        match op {
            "list" => serde_json::to_string(&store::list(&cfg()?)).map_err(|e| e.to_string()),
            "index" => Ok(store::index(&cfg()?)),
            "weekly" => Ok(store::weekly_review(&cfg()?).unwrap_or_default()),
            "log" => Ok(store::log_text(&cfg()?)),
            "read" => store::read(&cfg()?, arg(a, 1)?).map_err(e2s),
            "save" => store::save(&cfg()?, arg(a, 1)?, arg(a, 4)?, arg(a, 2)?, arg(a, 3)?).map(|_| String::new()).map_err(e2s),
            "delete" => store::delete(&cfg()?, arg(a, 1)?, arg(a, 2)?, arg(a, 3)?).map(|_| String::new()).map_err(e2s),
            "reject" => store::reject(&cfg()?, arg(a, 1)?, arg(a, 2)?, arg(a, 3)?).map(|_| String::new()).map_err(e2s),
            "approve" => store::approve(&cfg()?, arg(a, 1)?, arg(a, 2)?).map_err(e2s),
            "state" => {
                let c = cfg()?;
                let replies: Vec<String> = serde_json::from_str(a.get(2).map(|s| s.as_str()).unwrap_or("[]")).unwrap_or_default();
                let st = store::intake_state(&c, arg(a, 1)?, &store::log_text(&c), &replies);
                serde_json::to_string(&st).map_err(|e| e.to_string())
            }
            "replies" => {
                let ids: Vec<String> = serde_json::from_str(arg(a, 1)?).map_err(|e| format!("ids JSON sai: {e}"))?;
                serde_json::to_string(&store::replies_for(&ids)).map_err(|e| e.to_string())
            }
            _ => Ok(USAGE.into()),
        }
    }
    fn selftest(&self) -> Result<String, String> {
        store::check_rel("rieng/a.md").map_err(e2s)?;
        if store::check_rel("../x.md").is_ok() {
            return Err("kiểm tên file KB hỏng".into());
        }
        Ok("ok".into())
    }
}

export_plugin!(Kb);
