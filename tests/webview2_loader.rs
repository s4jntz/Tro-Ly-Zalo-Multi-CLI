//! WebView2Loader nap luc chay (vendor/webview2-com-sys). Khong mo cua so nao.
    //! - `cargo test --test webview2_loader`: exe test chay khi CHUA co WebView2Loader.dll canh no
    //!   -> ham tra HRESULT 0x8007007E, tien trinh van chay (khong hop loi Windows).
    //! - Co DLL canh exe test (tests/README hoac script kiem): dat AGENTBOT_WV2_EXPECT=ok -> tao duoc moi truong WebView2.
    #![cfg(windows)]

    use webview2_com::Microsoft::Web::WebView2::Win32::{CreateCoreWebView2EnvironmentWithOptions, GetAvailableCoreWebView2BrowserVersionString, ICoreWebView2Environment};

    fn dll_next_to_exe() -> bool {
        std::env::current_exe().unwrap().parent().unwrap().join("WebView2Loader.dll").exists()
    }

    #[test]
    fn loader_missing_or_present_never_aborts() {
        let mut v = windows::core::PWSTR::null();
        let r = unsafe { GetAvailableCoreWebView2BrowserVersionString(windows::core::PCWSTR::null(), &mut v) };
        if dll_next_to_exe() {
            assert!(r.is_ok(), "co DLL nhung goi loi: {r:?}");
            let s = unsafe { v.to_string() }.unwrap_or_default();
            assert!(!s.is_empty(), "khong doc duoc phien ban WebView2 Runtime");
            eprintln!("WebView2 Runtime {s}");
        } else {
            let e = r.expect_err("thieu DLL ma van goi duoc?");
            assert_eq!(e.code().0, 0x8007_007Eu32 as i32, "ma loi khi thieu DLL");
        }
    }

    #[test]
    fn environment_created_when_dll_present() {
        if std::env::var("AGENTBOT_WV2_EXPECT").as_deref() != Ok("ok") {
            return;
        }
        assert!(dll_next_to_exe(), "AGENTBOT_WV2_EXPECT=ok nhung khong co DLL canh exe test");
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
        }
        let dir = std::env::temp_dir().join(format!("wv2-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let wdir: Vec<u16> = dir.as_os_str().to_string_lossy().encode_utf16().chain(Some(0)).collect();
        let (tx, rx) = std::sync::mpsc::channel::<Option<ICoreWebView2Environment>>();
        webview2_com::CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
            Box::new(move |h| unsafe {
                CreateCoreWebView2EnvironmentWithOptions(windows::core::PCWSTR::null(), windows::core::PCWSTR(wdir.as_ptr()), None, &h).map_err(webview2_com::Error::WindowsError)
            }),
            Box::new(move |r, env| {
                r?;
                let _ = tx.send(env);
                Ok(())
            }),
        )
        .expect("tao moi truong WebView2");
        assert!(rx.recv().unwrap().is_some(), "khong co moi truong WebView2");
        let _ = std::fs::remove_dir_all(&dir);
    }
    