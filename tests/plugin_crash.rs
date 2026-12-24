//! t113: DLL làm sập hẳn tiến trình → lần khởi động sau `recover()` loại bản đó, quay về bản trước, báo anh.
//! Pha 1 (DCB_CRASH_PHASE=1): nạp bản tốt, rồi bản "thu-sap", gọi lệnh sập → tiến trình chết.
//! Pha 2 (DCB_CRASH_PHASE=2): recover() + scan() → đang chạy lại bản tốt, bản sập nằm trong danh sách loại.
use agentbot::plugins::{self, St};
use std::path::PathBuf;

#[test]
fn sap_va_phuc_hoi() {
    let Ok(phase) = std::env::var("DCB_CRASH_PHASE") else { return };
    let good = PathBuf::from(std::env::var("DCB_TEST_HELLO").unwrap());
    let bad = PathBuf::from(std::env::var("DCB_TEST_HELLO_SAP").unwrap());
    let d = plugins::root().join("hello");
    if phase == "1" {
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::copy(&good, d.join("hello.dll")).unwrap();
        plugins::scan();
        std::fs::copy(&bad, d.join("hello.dll")).unwrap();
        plugins::scan();
        let p = plugins::list().into_iter().find(|p| p.name == "hello").unwrap();
        std::fs::write(plugins::root().join("_hash_sap.txt"), &p.hash).unwrap();
        let _ = plugins::run("hello", &["thu-sap".into()]);
        panic!("không sập — sai");
    } else {
        let hash_sap = std::fs::read_to_string(plugins::root().join("_hash_sap.txt")).unwrap();
        plugins::recover();
        plugins::scan();
        let p = plugins::list().into_iter().find(|p| p.name == "hello").unwrap();
        assert_eq!(p.st, St::Loaded, "{p:?}");
        assert_ne!(p.hash, hash_sap, "vẫn chạy bản làm sập");
        let st: serde_json::Value = serde_json::from_slice(&std::fs::read(d.join("state.json")).unwrap()).unwrap();
        assert!(st["bad"].as_array().unwrap().iter().any(|h| h.as_str() == Some(hash_sap.as_str())), "{st}");
        assert!(plugins::run("hello", &["anh".into()]).is_ok());
    }
}
