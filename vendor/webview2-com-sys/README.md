# webview2-com-sys 0.39.1 (bản sửa cho DCB)

Bản sao của crate [webview2-com-sys](https://crates.io/crates/webview2-com-sys) 0.39.1
(https://github.com/wravery/webview2-rs, giấy phép MIT theo Cargo.toml của crate), dùng qua
`[patch.crates-io]` trong Cargo.toml gốc của dự án.

Chỉ sửa hai chỗ, `src/bindings.rs` và `src/declared_interfaces.rs` giữ nguyên:

- `src/lib.rs`: 5 hàm của WebView2Loader (`CreateCoreWebView2Environment*`,
  `GetAvailableCoreWebView2BrowserVersionString*`, `CompareBrowserVersions`) được nạp **lúc chạy**
  (LoadLibraryExW chỉ tìm trong thư mục của exe và System32), không còn nhập tĩnh `WebView2Loader.dll`.
  Thiếu DLL thì các hàm trả lỗi `HRESULT 0x8007007E` (không tìm thấy module) thay vì Windows bật hộp
  lỗi "WebView2Loader.dll was not found" và không cho exe chạy. Áp dụng cho cả toolchain gnu và msvc
  (bản gốc trên msvc liên kết tĩnh WebView2LoaderStatic.lib; bản này không kèm file đó), nên luôn chép
  `WebView2Loader.dll` cạnh DCB.exe.
- `build.rs`: chỉ chép `x64/WebView2Loader.dll` vào thư mục build (để bước cài đặt chép nó cạnh DCB.exe);
  bỏ các thư viện liên kết không còn dùng (bản gốc nặng ~33 MB).

`x64/WebView2Loader.dll` là file của Microsoft WebView2 SDK, được phân phối kèm crate gốc.
