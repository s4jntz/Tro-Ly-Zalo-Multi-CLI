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

## ITACHI (bản nguồn anh cung cấp, giấy phép MIT)

HUD của DCB từ T137 (src/hud/eye.rs, src/hud/draw.rs, src/hud/view.rs) lấy theo bố cục và phong cách của ITACHI: khung viền có rãnh giữa cạnh trên, hộp đồng hồ, bảng kính nghiêng, mắt giữa nhìn theo chuột, thanh nút tròn dưới cùng. Khung, bảng và thanh nút DCB vẽ lại bằng egui. Con mắt thì CHÉP và chuyển ngữ mã của ITACHI: `src/hud/eye3d.frag` chuyển từ `src/Itachi.Spatial/Fx.hlsl` (ps_iris, ps_metal, env, ps_arc, ps_glow, ps_disc, ps_flare, ps_voice) sang GLSL; `src/hud/oculus.rs` chuyển từ `Oculus.cs` và `Motion.cs` (lò xo, mốc giờ trong `assets/cues.json`). Không dùng tên hay logo ITACHI; tên bot là tên chủ bot tự đặt.
Phông Oxanium (OFL) của ITACHI: từ T137V5 dùng bản sửa đổi có đủ dấu tiếng Việt, đổi tên "DCB Oxa VN" (xem mục Font HUD bên dưới).
Hoa văn Sharingan / Mangekyō (3 dấu phẩy, bánh xe 3 cánh) trong `eye3d.frag` lấy từ mã ITACHI nhưng hình này thuộc truyện Naruto, KHÔNG nằm trong giấy phép MIT của ITACHI hay của DCB. Ai dùng lại hoặc phân phối lại phần hoa văn này tự chịu trách nhiệm về bản quyền. Muốn bỏ thì đặt `hud_eye_style = "goc"` (mắt vàng là hoa văn riêng của ITACHI, MIT) hoặc `"tat"`; muốn gỡ hẳn khỏi mã thì xoá hàm `marks`/`wheel`/`melt` trong shader.
- Kính bảng và khung kim loại: `src/hud/fx2d.frag` chuyển từ `ps_glass` và nhánh khung visor của `ps_metal` trong `Fx.hlsl`.
- Âm thanh `assets/sounds/advanced.wav`, `relax.wav`, `panel.wav`, `dismiss.wav` (T137), `startup.wav`, `listen.wav`, `done.wav`, `warning.wav` (T137V5, bảng ĐIỀU KHIỂN): chép nguyên từ ITACHI `assets/sounds/v2/` (NOTICE.md của ITACHI: MIT phủ cả "the generated sounds"; không có âm từ anime / phim / game). Khi cài, chép thư mục `assets\sounds` cạnh DCB.exe.


```
MIT License

Copyright (c) 2026 the ITACHI project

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

## Font HUD "DCB Oxa VN" (T137V5)
- Nguồn: Oxanium, Copyright 2019 The Oxanium Project Authors (https://github.com/sevmeyer/oxanium), SIL Open Font License 1.1. Lấy từ ITACHI `assets/fonts/Oxanium.ttf`.
- Bản sửa đổi (Modified Version theo OFL): tách bản tĩnh Medium và SemiBold, thêm đủ 134 chữ có dấu tiếng Việt (ghép dấu sẵn có; vẽ thêm dấu hỏi, dấu nặng, móc ơ/ư theo nét vuông của font), chỉnh ascent cho dấu chồng chữ hoa, bỏ hinting. Đổi tên thành "DCB Oxa VN" (không dùng tên Oxanium).
- File: `assets/fonts/DCBOxaVN-Medium.ttf`, `assets/fonts/DCBOxaVN-SemiBold.ttf` (nhúng trong DCB.exe), giấy phép kèm theo: `assets/fonts/OFL.txt`.
- Dựng lại: `python -I tools/build_font_vn.py <Oxanium.ttf> assets/fonts` (cần fonttools); ảnh bảng chữ: `tools/font_chart.py`.
