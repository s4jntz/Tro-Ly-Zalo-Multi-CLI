# Hướng dẫn port DCB v0.0.8 sang macOS

> **v0.0.8 chỉ chạy trên Windows.** Đây là **hướng dẫn để port**, chưa phải bản Mac.
> Chưa ai build hay chạy mã v0.0.8 trên máy Mac. Mọi bước dưới đây ghi **chưa kiểm** nếu chưa ai chạy nó với bản này.
> Phần "Đã gặp khi thử trên Mac" lấy từ một lần thử bản cũ hơn (có HUD egui) trên MacBook Apple Silicon. Đó là kinh nghiệm thật, nhưng là của mã cũ.

Tài liệu viết cho người hoặc AI agent muốn đưa DCB lên Mac. Đọc hết mục 1–3 trước khi sửa mã.

## Mục lục
1. [Bức tranh chung](#1-bức-tranh-chung)
2. [Bảng từng module](#2-bảng-từng-module)
3. [Từng phần cần thay](#3-từng-phần-cần-thay)
4. [Các mốc port, lệnh và cách kiểm](#4-các-mốc-port-lệnh-và-cách-kiểm)
5. [Đã gặp khi thử trên Mac (bản cũ) và cách xử lý](#5-đã-gặp-khi-thử-trên-mac-bản-cũ-và-cách-xử-lý)
6. [Quy tắc khi port](#6-quy-tắc-khi-port)

---

## 1. Bức tranh chung

DCB gồm 2 file chạy và 7 plugin:

| Thành phần | Vai trò | Ghi chú port |
|---|---|---|
| `agentbot` (`src/main.rs`) | CLI cho Primary và lệnh quản trị, daemon Zalo / Telegram (`agentbot run`) | Lõi Rust thuần, dễ port nhất |
| `DCB` (`src/bin/app.rs`, `src/gui.rs`, `src/hud/`) | App khay + HUD toàn màn hình (egui 0.38 + glow), chạy daemon bên trong | Nhiều API Win32, khó nhất |
| `plugins/*` (cdylib) | thời tiết, lịch, knowledge base, xem video, ảnh, sao lưu, hello | DLL → dylib, đổi cách nạp |

Ba nhóm mã:
- **Rust thuần, không phụ thuộc Windows:** Zalo (`src/zalo/`), inbox / outbox, brain, lịch hẹn, nhắc việc, khách / người lạ / người quen trong group, Telegram, Gemini qua HTTP, phần lớn HUD (vẽ bằng egui). Port gần như nguyên.
- **Có lớp Windows mỏng, thay bằng crate đa nền tảng:** thông số máy (CPU, RAM, mạng, đĩa), âm thanh, thùng rác, kiểm tiến trình, phím tắt toàn cục.
- **Gắn chặt Windows, phải viết lại:** bí mật DPAPI, khung web WebView2 + DevTools Protocol, webcam Media Foundation, cửa sổ trong suốt xuyên chuột, ẩn cửa sổ app khác, gõ chữ đánh thức Primary bằng UI Automation, Task Scheduler, khôi phục bằng winget / `.cmd`.

`Cargo.toml` hiện kéo `windows`, `windows-sys`, `webview2-com` và bản vendor `vendor/webview2-com-sys` vô điều kiện. Việc đầu tiên khi port là đưa chúng vào `[target.'cfg(windows)'.dependencies]`.

## 2. Bảng từng module

Độ khó: **dễ** = đổi đường dẫn / lệnh, vài giờ · **vừa** = viết lại 1 module nhỏ · **khó** = đổi công nghệ, phải thử thật nhiều. Cột "Thứ tự" khớp với các mốc ở mục 4.

| Thứ tự | Module / file | API Windows đang dùng | Thay trên macOS | Khó |
|---|---|---|---|---|
| M1 | `Cargo.toml`, `build.rs` | `windows`, `windows-sys`, `webview2-com`; `build.rs` gọi `windres` nhúng biểu tượng + VERSIONINFO | Đưa dependency vào `cfg(windows)`; `build.rs` bỏ qua `windres` khi không phải Windows; biểu tượng + phiên bản đi vào `Info.plist` / `.icns` của gói `.app` | dễ |
| M1 | `src/paths.rs` | gốc app suy từ chỗ đặt exe, mặc định `%USERPROFILE%\AgentBot` | `~/AgentBot` hoặc `~/Library/Application Support/AgentBot`; vẫn đổi được bằng `AGENTBOT_HOME` | dễ |
| M1 | `main.rs`, `cli_args.rs`, `devrain.rs`, `plugins.rs`, `agents.rs`, plugin `backup` / `gcal` / `media` | `std::os::windows::process::CommandExt` (`CREATE_NO_WINDOW`), `cmd /C`, `powershell` | Bọc `creation_flags` trong `#[cfg(windows)]`; `cmd /C start x` → `open x`; script PowerShell → shell / AppleScript | dễ |
| M1 | `src/secret.rs` | DPAPI `CryptProtectData` / `CryptUnprotectData` | Keychain (crate `security-framework` / `keyring`) **hoặc** khoá chủ trong file `data/secrets/.master` quyền 0600 (xem mục 5) | vừa |
| M1 | `src/state.rs` | `OpenProcess`, `GetExitCodeProcess`, `QueryFullProcessImageNameW` (kiểm PID còn sống) | `libc::kill(pid, 0)` + `proc_pidpath` (crate `libproc`) hoặc crate `sysinfo` | dễ |
| M1 | `src/recycle.rs` | `SHFileOperation` vào Thùng rác | crate `trash` (đa nền tảng) | dễ |
| M2 | `src/vault.rs` | giải DPAPI rồi mã hoá lại bằng mật khẩu (Argon2id + AES-256-GCM); đường dẫn ghi kiểu `data\zalo\…`, dùng `USERPROFILE` | Thêm nhánh nhập két ghi vào lớp bí mật của Mac; đổi `\` thành `/`; `HOME` thay `USERPROFILE` | vừa |
| M2 | `src/zalo/*`, `daemon.rs`, `inbox.rs`, `groups.rs`, `telegram.rs`, `scheduler.rs`, `nag.rs`, `guest.rs`, `retort.rs`, `brain.rs`, `persona.rs`, `memstore.rs`, `kb.rs` | không trực tiếp (bí mật đi qua `secret.rs`) | Giữ nguyên | dễ |
| M3 | `src/gui.rs` | `EnumWindows`, `ShowWindow`, `SetWindowSubclass`, `SetWindowLongPtrW`, `MessageBoxW`, `SetCurrentProcessExplicitAppUserModelID` | winit / eframe chạy trên Mac; `tray-icon` thành biểu tượng menu bar; app không hiện Dock: `NSApplicationActivationPolicyAccessory`; hộp lỗi: `rfd` hoặc ghi log | vừa |
| M3 | `src/hud/persist.rs` | `GetForegroundWindow`, `SetForegroundWindow`, `GetWindowRect`, `GetClassNameW`, `MonitorFromPoint` / `GetMonitorInfoW`, `SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION)` (giảm chuyển động), nhận biết app toàn màn hình, `CreateToolhelp32Snapshot` | App phía trước: `NSWorkspace.frontmostApplication` (crate `objc2-app-kit`); toàn màn hình: `CGWindowListCopyWindowInfo`; màn hình: `NSScreen` (**nhân hệ số Retina**, mục 5); giảm chuyển động: `NSWorkspace.accessibilityDisplayShouldReduceMotion` | khó |
| M3 | `src/hud/sysinfo.rs`, `src/hud/sysmon.rs` | `GetSystemTimes`, `GlobalMemoryStatusEx`, `GetIfTable2`, `GetTickCount64`, `GetDiskFreeSpaceExW`, `GetLogicalDrives`, `GetDriveTypeW`, `LoadLibraryExW` | crate `sysinfo` (CPU, RAM, mạng, đĩa, uptime). Ổ đĩa kiểu chữ ổ (`D:\`, `Z:\`) → điểm gắn (`/`, `/Volumes/<tên>`) | vừa |
| M3 | `src/hud/eye3d.rs`, `src/hud/fx2d.rs` + `eye3d.frag`, `fx2d.frag` | không gọi Win32; shader GLSL dịch bằng `#version 330 core`, lùi về `#version 140` | macOS có OpenGL 4.1 core (Apple đánh dấu lỗi thời nhưng còn chạy). eframe glow trên Mac phải xin ngữ cảnh core 3.2+. Nếu glow không lên: chuyển sang backend `wgpu` (Metal) và viết lại 2 shader bằng WGSL | khó |
| M3 | `src/hud/sound.rs` | `PlaySoundW` từ bộ nhớ (WAV) | crate `rodio` hoặc `cpal` (đã có `cpal` trong dự án) | dễ |
| M3 | `src/hud/overlay.rs` (mắt trên desktop) | `FindWindowW`, `SetWindowLongPtrW` với `WS_EX_NOACTIVATE \| WS_EX_TOOLWINDOW \| WS_EX_TOPMOST`, xuyên chuột, `GetCursorPos` | winit: `with_window_level(AlwaysOnTop)`, `set_cursor_hittest(false)`, `with_transparent(true)`; thêm `NSWindow.collectionBehavior` = có ở mọi Space, `ignoresMouseEvents`. Mặc định tính năng này đang **tắt** | khó |
| M3 | `src/hud/controls.rs`, `draw.rs`, `eye.rs`, `view.rs`, `oculus.rs`, `guide.rs`, `inkcheck.rs`, `telemetry.rs`, `events.rs` | không | Giữ nguyên | dễ |
| M4 | `plugin-sdk/`, `src/plugins.rs`, `plugins/*` | `libloading` nạp `plugins\<tên>\<tên>.dll`, đo RAM bằng `K32GetProcessMemoryInfo`, `GetCurrentProcess` | cdylib trên Mac ra `lib<tên>.dylib`: đổi tên file khi nạp và khi chép; RAM qua `sysinfo`. Gói `.app` đã ký thì dylib cũng phải ký cùng chứng chỉ | vừa |
| M5 | `src/voice.rs`, `src/tts.rs` | `cpal` (WASAPI), phím tắt đọc bằng `GetAsyncKeyState`; `tts.rs` gọi PowerShell đổi WAV → M4A | `cpal` tự dùng CoreAudio; phím tắt: crate `global-hotkey` (cần quyền Input Monitoring / Accessibility); M4A: `afconvert -f m4af -d aac` có sẵn trên Mac | vừa |
| M5 | `src/sentry_voice.rs` | `IMMDeviceEnumerator`, `IAudioEndpointVolume` (đọc / đặt âm lượng, mute), `PlaySoundW` | CoreAudio `AudioObjectGetPropertyData` / `SetPropertyData` hoặc `osascript -e "set volume …"` | vừa |
| M6 | `src/agents.rs` (gõ chữ đánh thức Primary, mở Claude Desktop, gọi `agy`) | PowerShell + UI Automation (`ValuePattern`) gõ vào ô nhập của Claude Desktop; `SetForegroundWindow`, `ShowWindow`; `cmd /C start claude://`; `tasklist`; `%LOCALAPPDATA%\agy\bin\agy.exe` | AppleScript `System Events` hoặc AXUIElement (cần quyền **Accessibility**); `open claude://`; `pgrep`; `which agy` | khó |
| M6 | `src/winhide.rs` | `EnumWindows`, `ShowWindow(SW_HIDE)` để giấu cửa sổ Claude Desktop / Antigravity | macOS không cho giấu cửa sổ app khác như vậy. Dùng `NSRunningApplication.hide()` (giống Cmd+H) hoặc bỏ tính năng | vừa |
| M6 | `src/primary_watch.rs`, `src/renew.rs`, `src/memory_hooks.rs` | đường dẫn transcript của Claude Code dưới `%USERPROFILE%\.claude\projects\<thư mục>` | `~/.claude/projects/…`; tên thư mục dự án do Claude Code tự đổi từ đường dẫn (`/Users/a/AgentBot` → `-Users-a-AgentBot`): **chưa kiểm** cách đổi tên trên Mac | dễ |
| M7 | `src/gui/browser.rs`, `src/gui/views.rs`, `fbreply.rs`, `fbweb.rs`, `gemweb.rs`, `gemimage.rs`, `gemmedia.rs`, `gweb.rs`, `mailbox.rs`, `maildraft.rs`, `contacts.rs` | wry 0.58 trên WebView2, `webview2-com` (quyền cam / mic, cửa sổ mới), **Chrome DevTools Protocol** (`Input.insertText`, `Input.dispatchKeyEvent`, `DOM.setFileInputFiles`) để gõ phím và chọn file không lấy focus | wry dùng WKWebView trên Mac (API wry giống). **WKWebView không có CDP**: thay bằng `evaluateJavaScript` + sự kiện giả (một số trang chặn) hoặc chạy Chrome headless riêng điều khiển bằng CDP (crate `chromiumoxide`). Quyền cam / mic: `WKUIDelegate`. Cookie WebView2 không mang sang được: đăng nhập lại từng trang | khó |
| M7 | `src/camera.rs`, `src/sentry.rs` | Media Foundation + COM: đọc khung BGRA, ghi MP4 H.264 | AVFoundation (crate `nokhwa` đọc khung; ghi MP4 bằng `AVAssetWriter` hoặc `ffmpeg`) | khó |
| M8 | `src/backup.rs`, `src/cli_extra.rs`, plugin `backup` | `schtasks` (Task Scheduler), PowerShell đo ổ / nén | LaunchAgent với `StartCalendarInterval`, hoặc tự hẹn giờ trong daemon; nén bằng `7zz` / `tar` | vừa |
| M8 | `src/restore.rs` | winget, lối tắt `Startup\DCB.lnk`, `KhoiPhuc.cmd`, `SaoLuuTruocCaiWin.cmd`, robocopy | Homebrew, LaunchAgent `~/Library/LaunchAgents/*.plist`, script shell `.command`, `rsync` | vừa |
| M9 | đóng gói | `DCB.exe` + `WebView2Loader.dll` cạnh nhau | Gói `DCB.app` (crate `cargo-bundle` hoặc tự dựng), `Info.plist` có các dòng xin quyền, ký `codesign`, notarize | vừa |

## 3. Từng phần cần thay

### Cửa sổ và khay
- eframe 0.38 + winit 0.30 chạy được trên Mac. `tray-icon` hiện biểu tượng ở menu bar (phải tạo trên luồng chính, sau khi vòng sự kiện chạy).
- Bỏ phần HWND trong `gui.rs` (tìm cửa sổ, subclass, đổi kiểu cửa sổ) sau `#[cfg(windows)]`.
- App chỉ ở menu bar, không có biểu tượng Dock: đặt activation policy = accessory (crate `objc2-app-kit`) hoặc `LSUIElement = true` trong `Info.plist`.
- Quy tắc "không lấy focus, không bật lên khi đang chơi game" vẫn phải giữ: không gọi `activate` khi tự khởi động.

### HUD và shader
- Phần vẽ egui giữ nguyên. Đo màn hình phải dùng **pixel thật** (điểm × `backingScaleFactor`), không thì HUD chỉ chiếm ¼ màn Retina (mục 5).
- Hai shader `eye3d.frag`, `fx2d.frag` là GLSL. Thử glow trước (macOS hỗ trợ OpenGL 4.1 core). Lỗi dịch shader thì xem log `agentbot.log`: DCB ghi cả lỗi của `#version 330 core` lẫn `#version 140`.
- Nhận biết app toàn màn hình (để không bật HUD đè game, và để FOCUS MODE chỉ chạy lúc chuyển): `CGWindowListCopyWindowInfo` lấy cửa sổ phía trước, so khung với khung màn hình.
- Font: `DCB Oxa VN` nhúng trong exe, dùng được trên Mac. Ký hiệu ⚙ ⚠ ⟳ không có trong font của Mac: thêm font dự phòng `Apple Symbols` (mục 5).

### Mắt nổi trên desktop
- Cửa sổ trong suốt, luôn trên cùng, xuyên chuột, không lấy focus, có mặt ở mọi Space.
- winit có `WindowLevel::AlwaysOnTop`, `set_cursor_hittest(false)`. Phần "mọi Space" và "không hiện trong Mission Control" phải chỉnh `NSWindow.collectionBehavior` qua `objc2`.
- Tính năng này mặc định tắt (`hud_eye_overlay = false`). Nên port sau cùng trong nhóm HUD.

### Plugin (DLL sang dylib)
- `crate-type = ["cdylib"]` giữ nguyên; Mac ra `target/release/lib<tên>.dylib`.
- `src/plugins.rs` đang tìm `plugins/<tên>/<tên>.dll` và chép bản đã duyệt sang `plugins/<tên>/ban/<băm>/<tên>.dll`: thêm hằng phần mở rộng theo hệ (`std::env::consts::DLL_PREFIX`, `DLL_EXTENSION`).
- ABI C của `plugin-sdk` không đổi. Kiểm lại plugin `media` (gọi `ffmpeg.exe`, `yt-dlp.exe`): trên Mac là `ffmpeg`, `yt-dlp` không đuôi, cài bằng Homebrew.

### WebView2 (khung web ẩn)
- Khó nhất, nên để sau cùng. Gmail, Facebook / Messenger, Gemini web, danh bạ Google đều đi qua đây.
- Nhiều thao tác gõ phím và chọn file dựa vào CDP của WebView2. WKWebView không có CDP. Hai hướng: (1) `evaluateJavaScript` + sự kiện tổng hợp, thử lại từng trang; (2) Chrome headless riêng + `chromiumoxide`.
- Bỏ `WebView2Loader.dll` và `vendor/webview2-com-sys` trên Mac.

### Âm thanh
- Âm HUD (`assets/sounds/*.wav`): `rodio` phát từ bộ nhớ, thay `PlaySoundW`.
- Âm lượng / mute hệ thống (giọng cảnh báo canh phòng): CoreAudio.

### Giọng nói
- `cpal` tự dùng CoreAudio. Gemini Live (websocket) giữ nguyên.
- Phải có `NSMicrophoneUsageDescription` trong `Info.plist`, app phải ký thì macOS mới hỏi quyền micro.
- Đổi thoại sang M4A cho Zalo: `afconvert -f m4af -d aac in.wav out.m4a`; phần tách ADTS bằng Rust giữ nguyên.

### Phím tắt
- `voice.rs` đọc phím bằng `GetAsyncKeyState` (không hook). Trên Mac dùng crate `global-hotkey` (đăng ký phím, cần quyền Input Monitoring hoặc Accessibility tuỳ cách).

### Tự khởi động
- Thay lối tắt Startup bằng LaunchAgent `~/Library/LaunchAgents/<tên>.plist` với `RunAtLoad`, `KeepAlive`, chạy `DCB.app/Contents/MacOS/DCB --hidden`.
- Bật / tắt: `launchctl bootstrap gui/$(id -u) <plist>` và `launchctl bootout gui/$(id -u)/<nhãn>`.

### Đánh thức Primary
- Windows: DCB gõ chữ vào ô nhập của phiên Primary trong Claude Desktop bằng UI Automation; task đánh thức mỗi giờ là scheduled task của chính Claude Desktop.
- Mac: gõ chữ qua AppleScript `System Events` (`keystroke`) hoặc AXUIElement đặt giá trị ô nhập. Cần quyền **Accessibility** cho DCB. Không được lấy focus khi người dùng đang làm việc: kiểm app phía trước trước khi gõ.
- Primary là Antigravity (`primary = "antigravity"`) thì không cần phần này.

### Quyền macOS
Người dùng tự bấm cho phép trong **Cài đặt hệ thống → Quyền riêng tư & Bảo mật**. Agent không tự cấp.

| Quyền | Cần cho | Khi nào hỏi |
|---|---|---|
| Accessibility | gõ chữ đánh thức Primary, phím tắt, ẩn app khác | lần đầu gọi API |
| Screen Recording | chụp HUD để tự kiểm, đọc tên cửa sổ app khác (nhận biết toàn màn hình) | lần đầu chụp / đọc |
| Microphone | giọng nói | lần đầu mở mic (cần `NSMicrophoneUsageDescription`) |
| Camera | canh phòng webcam | lần đầu mở cam (cần `NSCameraUsageDescription`) |
| Input Monitoring | phím tắt toàn cục (tuỳ crate) | lần đầu đăng ký phím |
| Network Volumes / Full Disk | brain trên NAS, sao lưu ra ổ ngoài | lần đầu đọc `/Volumes/…` |

### Đường dẫn
- Không viết cứng chữ ổ. Brain đặt bằng `brain_dir` (NAS trên Mac gắn ở `/Volumes/<share>`; tự gắn khi đăng nhập bằng LaunchAgent hoặc autofs).
- Trong brain dùng `{brain}` thay đường dẫn tuyệt đối (đã có từ v0.0.8).
- Ghép đường dẫn bằng `Path::join`, không ghép chuỗi có `\`.

### Ký và notarize
```bash
rustup target add aarch64-apple-darwin x86_64-apple-darwin
cargo build --release --workspace --target aarch64-apple-darwin
cargo build --release --workspace --target x86_64-apple-darwin
lipo -create -output DCB target/aarch64-apple-darwin/release/DCB target/x86_64-apple-darwin/release/DCB
codesign --force --options runtime --timestamp --sign "Developer ID Application: <TÊN> (<TEAMID>)" DCB.app
ditto -c -k --keepParent DCB.app DCB.zip
xcrun notarytool submit DCB.zip --apple-id <EMAIL> --team-id <TEAMID> --keychain-profile <HỒ_SƠ> --wait
xcrun stapler staple DCB.app
```
**Chưa kiểm** với v0.0.8. Chỉ dùng máy của mình thì ký ad-hoc là đủ: `codesign --force --deep --sign - DCB.app`.

## 4. Các mốc port, lệnh và cách kiểm

Làm từng mốc trên một nhánh riêng. Mỗi mốc phải: build được trên Mac, test chạy với `AGENTBOT_HOME` tạm, và **Windows vẫn build + test đạt** (không làm hỏng bản đang chạy).

Chuẩn bị máy Mac (**chưa kiểm** với v0.0.8):
```bash
xcode-select --install                     # người dùng bấm Cài đặt
# tai ve, xem qua roi moi chay (khong noi thang "curl | sh")
curl --proto '=https' --tlsv1.2 -sSf -o rustup-init.sh https://sh.rustup.rs
less rustup-init.sh                        # doc luot: script chinh thuc cua rustup.rs
sh rustup-init.sh -y
source "$HOME/.cargo/env"
git clone <repo> && cd Tro-Ly-Zalo-Multi-CLI && git checkout v0.0.8
```

| Mốc | Làm gì | Lệnh kiểm | Mong đợi | Trạng thái |
|---|---|---|---|---|
| M1 | Đưa dependency Windows vào `cfg(windows)`; bọc `CommandExt`; `build.rs` bỏ `windres` ngoài Windows; `paths`, `secret`, `state`, `recycle` có nhánh Mac | `cargo build --release --bin agentbot` | ra `target/release/agentbot` | chưa kiểm |
| M1 | | `AGENTBOT_HOME="$(mktemp -d)" cargo test --release --lib` | không test nào hỏng vì đường dẫn / bí mật | chưa kiểm |
| M2 | Lõi chạy: Zalo, inbox, brain, Telegram, lịch hẹn | `AGENTBOT_HOME="$(mktemp -d)" ./target/release/agentbot diag` | tạo được QR thử, không đăng nhập | chưa kiểm |
| M2 | | `agentbot run --dry-run` + `agentbot simulate --text "chào"` | tin giả đi vào inbox | chưa kiểm |
| M2 | Nhập két (`vault import`) vào lớp bí mật Mac | `agentbot vault import --file <bản chép két>` (người dùng gõ mật khẩu) | có lại phiên Zalo, khoá nhóm, token Telegram | chưa kiểm |
| M3 | App DCB: cửa sổ, menu bar, HUD egui, 2 shader, âm thanh, thông số máy | `cargo build --release --bin DCB`; `AGENTBOT_HOME=<tạm> ./target/release/DCB --preview` | HUD phủ kín màn hình, chữ rõ, mắt 3D vẽ được, không lỗi shader trong log | chưa kiểm |
| M3 | | `screencapture -x hud.png` (người dùng cấp quyền Screen Recording cho Terminal) | ảnh HUD phủ kín, đúng pixel màn hình Retina | chưa kiểm |
| M4 | Plugin dylib | `cargo build --release --workspace`; chép `lib<tên>.dylib` vào `plugins/<tên>/`; `agentbot plugins list` | 7 dòng `ĐÃ NẠP` | chưa kiểm |
| M5 | Giọng nói, phím tắt, âm lượng | mở phiên giọng trong HUD (người dùng bấm cho phép micro) | nghe và trả lời được; phím dừng nói chạy | chưa kiểm |
| M6 | Đánh thức Primary, mở Claude Desktop, gọi `agy` | `agentbot restore`; `agentbot status --primary` | agent được nhận; Primary `armed` sau khi đánh thức | chưa kiểm |
| M7 | Khung web (WKWebView), webcam | đăng nhập lại từng trang trong DCB | đọc được hộp thư / Messenger; cam ra hình | chưa kiểm |
| M8 | Sao lưu theo lịch, tự khởi động, khôi phục | `launchctl print gui/$(id -u)/<nhãn>` | `state = running` sau khi đăng nhập lại máy | chưa kiểm |
| M9 | Gói `.app`, ký, notarize | `codesign --verify --deep --strict DCB.app`; `spctl -a -vv DCB.app` | hợp lệ | chưa kiểm |

Thứ tự khuyên dùng: M1 → M2 → M3 → M4 → M6 → M5 → M8 → M9 → M7. M7 (khung web, webcam) nặng nhất và không cần để bot nhận lệnh Zalo.

**Zalo chỉ cho một máy giữ phiên của nick bot.** Đăng nhập trên Mac sẽ làm Windows mất phiên. Chỉ bật Zalo trên Mac khi đã chốt chuyển hẳn sang Mac.

## 5. Đã gặp khi thử trên Mac (bản cũ) và cách xử lý

Ghi lại từ lần thử một nhánh port của bản cũ hơn (HUD egui cũ, chưa có mắt 3D hay plugin), ngày 17/12/2026, MacBook Apple Silicon, màn Retina. Những lỗi này sẽ gặp lại khi port v0.0.8.

| Hiện tượng | Nguyên nhân | Cách xử lý đã làm |
|---|---|---|
| HUD chỉ chiếm ¼ màn hình (756×491), chữ bị kẹp cỡ nhỏ nhất và đè nhau | Hàm lấy kích thước màn hình trả **điểm** thay **pixel** | Nhân với hệ số Retina (`backingScaleFactor`) |
| Ô ⚙ ⚠ ⟳ hiện ô vuông | Font mặc định của Mac thiếu các ký hiệu này | Thêm `Apple Symbols` làm font dự phòng; ký hiệu ⛶ đổi thành ▣ |
| DCB treo khi chạy qua SSH | Keychain khoá khi không có phiên đăng nhập giao diện, lệnh đọc Keychain chờ mãi | Bỏ Keychain, mã hoá bí mật bằng khoá chủ trong `data/secrets/.master` (quyền 0600) |
| Kiểm "đã đăng nhập CLI chưa" qua SSH luôn báo chưa | Cùng lý do Keychain | Chỉ tin trạng thái đọc từ trong app đang chạy ở phiên giao diện |
| Nhập két Windows ra sai chỗ | Két lưu đường dẫn kiểu `data\zalo\…`; mã dùng `USERPROFILE` | Đổi `\` thành `/` khi giải két; dùng `HOME` |
| CPU của DCB 25–40% | Vẽ đủ độ phân giải Retina mỗi khung | Chấp nhận lúc thử; nên giảm tần số vẽ khi HUD đứng yên |
| Ảnh chụp HUD bằng điện thoại trông "nhoè" | Ảnh rung, không phải lỗi vẽ (biểu tượng Dock cũng lặp) | Kiểm bằng ảnh tự chụp từ DCB thay ảnh điện thoại |
| Nút "Đăng nhập CLI" | Script mở Terminal để người dùng tự đăng nhập Claude / Antigravity | Chạy đúng khi người dùng bấm thật (đã kiểm hôm đó) |
| Zalo QR trên Mac | Windows đang giữ phiên Zalo | Chỉ sinh QR thử trong thư mục tạm, không quét; quét thật lúc chuyển máy |

Những phần hôm đó **chưa kiểm**: giọng nói (không mở mic khi thử), lịch sao lưu, webcam, khung web, quyền Screen Recording / Accessibility.

## 6. Quy tắc khi port

- Mỗi thay đổi Windows để sau `#[cfg(windows)]`, bản Mac sau `#[cfg(target_os = "macos")]`. Không xoá mã Windows.
- Test luôn với `AGENTBOT_HOME` tạm, không bao giờ trỏ vào thư mục dữ liệu thật.
- Không đưa dữ liệu cá nhân vào repo (tên thật, uid Zalo, số điện thoại, email, đường dẫn máy, token).
- Bước nào chưa chạy thật trên Mac thì ghi "chưa kiểm" trong tài liệu này; chạy xong thì sửa thành kết quả thật (ngày, máy, lệnh, kết quả).
- Quyền macOS, đăng nhập tài khoản, mật khẩu két: người dùng tự làm.
