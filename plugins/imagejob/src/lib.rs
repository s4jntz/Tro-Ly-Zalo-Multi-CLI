//! Plugin `imagejob` (t113 P1): chấm ảnh bằng Antigravity và vòng tự sửa ảnh tối đa 3 lượt.
//! CLI chạy plugin ngay trong agentbot.exe (plugins::invoke_here) như trước; phần Gemini vẫn nhờ DCB qua zrpc.
//!   image-job judge <JSON {job, originals, result, request}>  → JSON chấm điểm
//!   image-job edit  <JSON {job, images, request, prompt, rounds}> → JSON {text, ok}
pub mod job;

use dcb_plugin_sdk::{export_plugin, HostHandle, Manifest, Plugin};
use serde_json::{json, Value};
use std::path::PathBuf;

const USAGE: &str = "image-job judge <JSON {job, originals, result, request}> | image-job edit <JSON {job, images, request, prompt, rounds}>";

fn paths(v: &Value) -> Vec<PathBuf> {
    v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(PathBuf::from)).collect()).unwrap_or_default()
}

fn rt() -> Result<tokio::runtime::Runtime, String> {
    tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())
}

struct ImageJob;

impl Plugin for ImageJob {
    fn manifest() -> Manifest {
        Manifest::new("imagejob", env!("CARGO_PKG_VERSION"))
            .commands(&["image-job"])
            .timeout(1800)
            .about("Chấm ảnh (Antigravity) và vòng tự sửa ảnh tối đa 3 lượt (Gemini → chấm → sửa tiếp)")
    }
    fn new(_host: HostHandle) -> Self {
        ImageJob
    }
    fn call(&self, _cmd: &str, a: &[String]) -> Result<String, String> {
        let arg = || -> Result<Value, String> { serde_json::from_str(a.get(1).map(|s| s.as_str()).unwrap_or("")).map_err(|e| format!("tham số JSON sai: {e}. {USAGE}")) };
        let s = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
        match a.first().map(|s| s.as_str()) {
            Some("judge") => {
                let v = arg()?;
                let r = rt()?.block_on(job::judge(&s(&v, "job"), &paths(&v["originals"]), &PathBuf::from(s(&v, "result")), &s(&v, "request"))).map_err(|e| format!("{e:#}"))?;
                serde_json::to_string(&r).map_err(|e| e.to_string())
            }
            Some("edit") => {
                let v = arg()?;
                let rounds = v["rounds"].as_u64().unwrap_or(3).clamp(1, 3) as usize;
                let rep = rt()?.block_on(job::edit_loop(&s(&v, "job"), &paths(&v["images"]), &s(&v, "request"), &s(&v, "prompt"), rounds));
                Ok(json!({"text": job::render(&rep), "ok": rep.best.is_some()}).to_string())
            }
            _ => Ok(USAGE.into()),
        }
    }
    fn selftest(&self) -> Result<String, String> {
        job::parse_verdict(r#"x {"dat":true,"diem":8} y"#).filter(job::passed).map(|_| "ok".to_string()).ok_or_else(|| "đọc kết quả chấm sai".into())
    }
}

export_plugin!(ImageJob);
