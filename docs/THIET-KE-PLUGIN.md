# DCB: kiến trúc plugin DLL

Mục tiêu: mỗi lần thêm tính năng chỉ build plugin, không build cả DCB.exe.

## 1. Lõi và plugin
- **Lõi (DCB.exe), ít khi đổi:**
  - Zalo và Telegram, inbox và outbox;
  - bảo mật: chữ ký "lệnh anh", security.log, két mật;
  - cấu hình;
  - khung HUD và app;
  - khung web ẩn;
  - bộ nạp plugin và watchdog.
- **Plugin là một DLL** đặt ở `<thư mục app>\plugins\<tên>\<tên>.dll` (mặc định `%USERPROFILE%\AgentBot\plugins`), nạp thẳng vào DCB.
- **Mã nguồn:**
  - `plugin-sdk/` là crate SDK;
  - `plugins/<tên>` là mỗi plugin, kiểu `cdylib`.
- **Build một plugin:** `cargo build -p dcb-<tên> --release`. Không build lại DCB.exe, không khởi động lại DCB.

## 2. Ranh giới DLL an toàn (C ABI ổn định)
- **Hàm plugin xuất ra:** tất cả đều là `extern "C"`, chỉ truyền chuỗi JSON UTF-8 và struct `#[repr(C)]`, không truyền kiểu Rust qua ranh giới.
  - `dcb_abi() -> u32`
  - `dcb_manifest() -> *mut c_char`
  - `dcb_init(*const Host) -> i32`
  - `dcb_call(*const c_char) -> *mut c_char`
  - `dcb_stop()`
  - `dcb_free(*mut c_char)`
- **Phiên bản ABI:** hiện là `ABI_VERSION = 1`. DLL lệch phiên bản thì bị từ chối ngay, trước khi gọi bất cứ hàm nào khác.
- **Lõi đưa cho plugin:** struct `Host`, gồm `abi`, `ctx` (mã riêng của plugin) và `call(ctx, json)`. Mọi việc plugin nhờ lõi làm đều đi qua `call`.
- **Chặn panic:** mọi hàm xuất ra đều bọc `catch_unwind` trong SDK. Panic bị biến thành lỗi JSON, không bao giờ vượt ra khỏi DLL. Build để `panic = "unwind"`.
- **Luồng riêng và giới hạn thời gian:** mỗi plugin có một luồng riêng. Lõi chờ mỗi lệnh tối đa `timeout_secs` (mặc định 60 giây, tối đa 30 phút). Quá giờ thì plugin bị đánh dấu TREO và tắt. Luồng treo thì không thể giết an toàn, nên DLL treo được để nguyên tới lần khởi động lại DCB, không dỡ.

## 3. Manifest (plugin tự khai, trả từ `dcb_manifest`)
`name`, `version`, `sdk`, `commands` (lệnh `agentbot.exe <lệnh>`), `perms`, `service` (chạy thường trực), `timeout_secs`, `about`.

Quyền đợt đầu:
- `hud.event`: đẩy dòng lên luồng sự kiện
- `zalo.owner`: nhắn anh
- `kv`: bộ nhớ riêng của plugin
- `log`: luôn được

Gọi `Host.call` ngoài phần đã khai thì bị từ chối và ghi security.log. Gửi tin cho người khác vẫn phải qua lõi kiểm "lệnh anh".

**Nói thật với anh:** plugin DLL chạy chung tiến trình và chung quyền Windows với DCB.
- Phần quyền chặn lỗi và chặn gọi nhầm, không chặn được một DLL cố ý làm bậy.
- DLL lỗi bộ nhớ (không phải panic) vẫn có thể kéo sập DCB, kể cả khi đã làm hết các lớp bảo vệ ở trên. Lưới an toàn cho trường hợp này là watchdog ở mục 5.
- Vì vậy chỉ nạp DLL do chính bạn build từ mã nguồn này.

## 4. Thay nóng và quay về bản cũ
- **Thay nóng:** dev thả `<tên>.dll` mới vào `plugins\<tên>\`. Lõi kiểm thư mục mỗi 5 giây và thấy mã băm đổi.
  1. Chép DLL sang `plugins\<tên>\ban\<băm8>\`. Lõi nạp bản chép, nên file thả vào không bị khoá.
  2. Kiểm ABI, đọc manifest, chạy `init` rồi `selftest`.
  3. Đạt thì dừng luồng bản cũ, gọi `dcb_stop`, chờ luồng kết thúc rồi mới dỡ DLL cũ. Bản cũ được giữ trong lịch sử.
  4. Hỏng thì giữ bản đang chạy, báo lỗi lên HUD và Zalo.
- **Lệnh:** `agentbot.exe plugins list | reload <tên> | rollback <tên> | enable <tên> | disable <tên> | load <đường dẫn DLL>`.
- **Lệnh của plugin:** `agentbot.exe <lệnh plugin> ...` tự chuyển sang plugin đã khai lệnh đó.

## 5. Watchdog
- **Đánh dấu trước khi gọi:** trước khi nạp hoặc selftest một DLL, lõi ghi `plugin-dang-nap.json`. Trong 10 phút đầu sau khi nạp bản mới, lõi ghi thêm `plugin-dang-goi.json` trước mỗi lệnh gọi vào bản đó.
- **Tự khởi động lại DCB:** một task Windows "DCB · watchdog" chạy `DCB.exe --watchdog` mỗi 2 phút.
  - DCB đang chạy thì nó thoát ngay.
  - DCB đã chết thì nó khởi động lại ngầm: không cửa sổ, không hộp thoại, không lấy focus.
  - Anh tự bấm "Thoát hẳn" thì watchdog để yên.
- **Khi DCB khởi động lại:** còn dấu ở trên tức là DLL đó vừa làm sập DCB. Lõi tắt bản đó, quay về bản trước, ghi security.log và nhắn anh.

## 6. Trang PLUGIN trong app và HUD
- **Danh sách plugin:** mỗi plugin hiện tên, phiên bản, trạng thái, lệnh và quyền đã khai.
  - Trạng thái gồm ĐÃ NẠP / LỖI / TẮT / TREO, luôn kèm chữ chứ không chỉ màu.
  - Nút cho mỗi plugin: Bật/Tắt, Nạp lại, Quay bản cũ.
- **Ô "Nạp plugin":** dán đường dẫn DLL rồi bấm Nạp.
  - File ngoài thư mục `plugins` của app hoặc ngoài thư mục build của dev thì phải bấm xác nhận lần hai.
  - Chỉ nhận DLL có đúng ABI và đúng chữ ký SDK của dev.
  - Mã băm của file được ghi vào security.log.
- **Giao diện:** theo KB "UI Design": dùng bộ màu chung, chỉ 1 nút chính, Esc đóng hộp xác nhận.

## 7. Lộ trình (bot chạy suốt, mỗi bước báo anh kèm ảnh thật)

| Bước | Việc |
|---|---|
| P0 | SDK, bộ nạp, watchdog, lệnh `plugins`, trang PLUGIN, plugin mẫu `hello` |
| P1 | weather, gcal, kb, media (video-frames, dọn khung), gemmedia, imagejob |
| P2 | sentry (plugin thường trực), backup/restore, gdrive, mail. Camera chờ anh trả lời |
| P3 | guest, group-assist, retort, nag, unsend, fbreply |
| P4 | tách hud, gui, main, daemon thành các file nhỏ |
| P5 | lõi chỉ còn Zalo, Telegram, inbox, outbox, bảo mật, HUD khung, web ẩn |

## Bổ sung 19/12 20:50 — kiểm định trước khi nạp + nhật ký + khoá (anh)

1. **Kiểm định ngoài DCB.** Bản mới dev thả vào được chạy trong tiến trình riêng
   `agentbot.exe plugin-check` (ẩn, không cửa sổ). Lõi là lõi giả: nhắn anh / HUD / log chỉ ghi vào hộp cát,
   kv nằm trong hộp cát.
   - Các bước:
     1. nạp DLL, kiểm ABI và manifest;
     2. selftest;
     3. gọi từng lệnh đã khai, không tham số (gọi không tham số phải an toàn, in hướng dẫn);
     4. chạy ngâm 30 giây, cứ 2 giây chạy selftest một lần;
     5. đo bộ nhớ (tăng quá 256 MB tính là rò);
     6. dừng và dỡ DLL.
   - Tiến trình con chết là DLL làm sập. Kết quả ghi "LỖI ở bước X" kèm mã thoát, ví dụ 0xC0000005.
   - ĐẠT thì mới nạp vào DCB. KHÔNG ĐẠT thì không nạp, báo HUD + Zalo anh (plugin, bản, bước, lỗi), bản cũ vẫn chạy.
2. **Nhật ký.** Trước khi nạp, lõi ghi `state\plugin-dang-nap.json`. Trước MỖI lệnh, lõi ghi
   `state\plugin-dang-goi-<tên>.json` (plugin, mã băm, lệnh, giờ).
   - DCB văng thì watchdog chạy lại. Lần khởi động sau đọc dấu này để biết đúng plugin và lệnh đang chạy.
   - Sau đó lõi tắt bản đó, quay về bản trước, báo anh: "DCB vừa văng do plugin X v… (lúc đang chạy lệnh …)…".
   - Ghi cả vào security.log và luồng sự kiện HUD.
3. **Khoá.** Văng hoặc treo 2 lần trong 10 phút thì KHOÁ: không tự nạp lại bản nào.
   - Dev thả bản sửa (băm mới) thì bản đó được kiểm định, ĐẠT là tự mở khoá.
   - Mở tay: `plugins unlock <tên>` hoặc nút "Mở khoá".
4. **Trang Plugin.** Hiện 3 lần kiểm định gần nhất (ĐẠT / LỖI, bước, lý do, giờ), 3 lần văng / treo gần nhất,
   và dòng "Đang kiểm định…" trong lúc chạy thử.
