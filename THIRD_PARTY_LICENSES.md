# Giấy phép bên thứ ba

## A.L.I.C.E. (https://github.com/texas0418/ALICE)

Màn hình HUD toàn màn hình của DCB (src/hud.rs) lấy cảm hứng bố cục và phong cách từ giao diện A.L.I.C.E. DCB vẽ lại bằng egui, không chép mã HTML/JS của dự án.

```
MIT License

Copyright (c) 2026 Simon Shih

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

```

## zca-js (https://github.com/RFS-ADRENO/zca-js)

Phần kết nối Zalo cá nhân (src/zalo/) viết lại bằng Rust theo cách thư viện zca-js làm việc với web Zalo (đăng nhập QR, mã hoá, websocket). Không chép mã TypeScript nguyên văn.

```
MIT License

Copyright (c) 2024 - 2025 RFS-ADRENO, truong9c2208, JustKemForFun

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## webview2-com-sys 0.39.1 (https://github.com/wravery/webview2-rs)

Bản sao trong `vendor/webview2-com-sys` (giấy phép MIT theo Cargo.toml của crate), sửa để nạp `WebView2Loader.dll` lúc chạy; chi tiết trong `vendor/webview2-com-sys/README.md`.
`vendor/webview2-com-sys/x64/WebView2Loader.dll` là file của Microsoft WebView2 SDK, được phân phối kèm crate gốc.
