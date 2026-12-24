//! t113: thử bộ nạp plugin DLL thật (cần DCB_TEST_HELLO = đường dẫn hello.dll, AGENTBOT_HOME = nhà thử)
//! cargo test --release --test plugins -- --test-threads=1
use agentbot::plugins::{self, St};
use std::path::PathBuf;

fn setup() -> Option<PathBuf> {
    let dll = PathBuf::from(std::env::var("DCB_TEST_HELLO").ok()?);
    assert!(std::env::var("AGENTBOT_HOME").is_ok(), "phải chạy trong nhà thử");
    // kiểm định chạy agentbot.exe của chính bản build này, ngâm 3 giây cho nhanh
    std::env::set_var("DCB_PLUGIN_CHECK_EXE", env!("CARGO_BIN_EXE_agentbot"));
    std::env::set_var("DCB_PLUGIN_SOAK", "3");
    let d = plugins::root().join("hello");
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::copy(&dll, d.join("hello.dll")).unwrap();
    Some(dll)
}

fn st() -> St {
    plugins::list().into_iter().find(|p| p.name == "hello").unwrap().st
}

#[test]
fn toan_bo() {
    let Some(dll) = setup() else { eprintln!("bỏ qua: chưa đặt DCB_TEST_HELLO"); return };
    plugins::scan();
    assert_eq!(st(), St::Loaded, "{:?}", plugins::list());
    // bản đầu đã qua kiểm định trong tiến trình riêng
    let p = plugins::list().into_iter().find(|p| p.name == "hello").unwrap();
    let c = p.checks.first().expect("phải có kết quả kiểm định");
    assert!(c.ok && c.step == "xong", "{c:?}");
    // gọi bình thường + kv + hud
    let a = plugins::run("hello", &["anh".into()]).unwrap();
    assert!(a.contains("lần gọi thứ 1"), "{a}");
    let b = plugins::run("hello", &["anh".into()]).unwrap();
    assert!(b.contains("lần gọi thứ 2"), "{b}");
    // panic trong DLL: thành lỗi, plugin vẫn chạy
    let e = plugins::run("hello", &["thu-panic".into()]).unwrap_err().to_string();
    assert!(e.contains("panic"), "{e}");
    assert!(plugins::run("hello", &["anh".into()]).unwrap().contains("lần gọi thứ 3"));
    // quyền không khai bị từ chối
    let q = plugins::run("hello", &["thu-quyen".into()]).unwrap();
    assert!(q.starts_with("đúng"), "{q}");
    // lệnh không ai nhận
    assert!(plugins::run("khong-co", &[]).is_err());
    // thay nóng: bản mới (cùng mã, khác băm) thả vào thư mục → nạp, bản cũ vào lịch sử
    let d = plugins::root().join("hello");
    let mut bytes = std::fs::read(&dll).unwrap();
    bytes.extend_from_slice(b"ban-moi-thu");
    std::fs::write(d.join("hello.dll"), &bytes).unwrap();
    plugins::scan();
    let p = plugins::list().into_iter().find(|p| p.name == "hello").unwrap();
    assert_eq!(p.st, St::Loaded);
    assert!(p.prev.is_some(), "phải có bản cũ để quay về");
    let h_new = p.hash.clone();
    // quay bản cũ: bản mới bị loại, không tự nạp lại dù file vẫn nằm đó
    plugins::act("rollback", "hello").unwrap();
    plugins::scan();
    let p = plugins::list().into_iter().find(|p| p.name == "hello").unwrap();
    assert_ne!(p.hash, h_new);
    assert_eq!(p.st, St::Loaded);
    // tắt / bật / nạp lại
    plugins::act("disable", "hello").unwrap();
    assert_eq!(st(), St::Off);
    assert!(plugins::run("hello", &[]).is_err());
    plugins::act("enable", "hello").unwrap();
    assert_eq!(st(), St::Loaded);
    plugins::act("reload", "hello").unwrap();
    assert!(plugins::run("hello", &["anh".into()]).unwrap().contains("lần gọi thứ"));
    // DLL không phải plugin
    let fake = plugins::root().join("_gia.dll");
    std::fs::copy(std::env::var("SystemRoot").map(|s| PathBuf::from(s).join("System32").join("version.dll")).unwrap(), &fake).unwrap();
    let e = plugins::load_file(&fake, true).unwrap_err().to_string();
    assert!(e.contains("không phải plugin DCB"), "{e}");
    // kiểm định chặn bản làm sập (bản build thử thu-sap + DCB_HELLO_SAP_SELFTEST=1: sập ngay trong selftest)
    if let Ok(sap) = std::env::var("DCB_TEST_HELLO_SAP") {
        let before = plugins::list().into_iter().find(|p| p.name == "hello").unwrap().hash;
        std::env::set_var("DCB_HELLO_SAP_SELFTEST", "1");
        std::fs::copy(&sap, d.join("hello.dll")).unwrap();
        plugins::scan();
        std::env::remove_var("DCB_HELLO_SAP_SELFTEST");
        let p = plugins::list().into_iter().find(|p| p.name == "hello").unwrap();
        assert_eq!(p.st, St::Loaded, "bản cũ phải vẫn chạy: {p:?}");
        assert_eq!(p.hash, before, "bản sập không được nạp");
        let c = p.checks.first().unwrap();
        assert!(!c.ok && c.step == "selftest" && c.reason.contains("SẬP"), "{c:?}");
        assert!(p.err.contains("KHÔNG ĐẠT"), "{}", p.err);
        // vẫn nằm đó nhưng không kiểm định lại mỗi 5 giây
        plugins::scan();
        assert_eq!(plugins::list().into_iter().find(|p| p.name == "hello").unwrap().checks.len(), c_count(&p));
    }
    // TREO: hello timeout 20 giây, lệnh ngủ 30 giây
    let t = plugins::run("hello", &["thu-cham".into(), "30".into()]).unwrap_err().to_string();
    assert!(t.contains("TREO"), "{t}");
    assert_eq!(st(), St::Hung);
    assert!(plugins::act("reload", "hello").is_err());
    // treo 1 lần + văng 1 lần trong 10 phút → KHOÁ
    let hash = plugins::list().into_iter().find(|p| p.name == "hello").unwrap().hash;
    let mk = agentbot::paths::state().join("plugin-dang-goi-hello.json");
    std::fs::write(&mk, serde_json::json!({"name": "hello", "hash": hash, "cmd": "hello", "at": "20:00:00"}).to_string()).unwrap();
    plugins::recover();
    assert!(!mk.exists());
    let p = plugins::list().into_iter().find(|p| p.name == "hello").unwrap();
    assert_eq!(p.st, St::Locked, "{p:?}");
    assert!(!p.locked.is_empty());
    assert_eq!(p.incidents.len(), 2, "{:?}", p.incidents);
    assert!(p.incidents[0].when.contains("hello") && p.incidents[0].kind == "sập");
    let e = plugins::act("enable", "hello").unwrap_err().to_string();
    assert!(e.contains("KHOÁ"), "{e}");
    plugins::scan(); // khoá: không tự nạp gì
    assert_eq!(st(), St::Locked);
    assert!(plugins::act("unlock", "hello").unwrap().contains("mở khoá"));
    assert!(plugins::list().into_iter().find(|p| p.name == "hello").unwrap().locked.is_empty());
}

fn c_count(p: &plugins::Info) -> usize {
    p.checks.len()
}
