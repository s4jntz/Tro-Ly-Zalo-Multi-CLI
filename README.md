# Trợ Lý Zalo - Multi CLI (DCB)

![Trợ Lý Zalo - Multi CLI: trợ lý cá nhân qua Zalo, điều phối các app / CLI agent](docs/images/banner.svg)

Trợ lý cá nhân bạn ra lệnh bằng **Zalo** (Telegram dự phòng). Chạy trên máy Windows của bạn, viết bằng Rust.

DCB không tự đăng nhập AI nào. Nó chuyển tin của bạn cho **Primary**, là app agent bạn đã đăng nhập sẵn trên máy: **Claude Desktop** hoặc **Antigravity**. Primary tự làm hoặc giao bớt cho agent khác. Mọi agent đọc chung một **brain** (thư mục Markdown, mặc định nằm trong thư mục app) để nhớ việc, nhớ người, nhớ quy tắc.

> **Chỉ chạy trên Windows 10/11 64-bit.** Đổi máy / cài lại Windows: [docs/DOI-MAY.md](docs/DOI-MAY.md). Muốn port lên Mac: [docs/PORT-MACOS.md](docs/PORT-MACOS.md) (hướng dẫn, chưa phải bản Mac).
>
> **AI agent được nhờ cài đặt:** đọc mục [Quy tắc cho agent cài đặt](#quy-tắc-cho-agent-cài-đặt) trước, rồi làm đúng từng bước.

## Mục lục

1. [Nó làm được gì](#1-nó-làm-được-gì)
2. [Cần gì](#2-cần-gì)
3. [Cài từ gói zip](#3-cài-từ-gói-zip)
4. [Cài từ mã nguồn](#4-cài-từ-mã-nguồn)
5. [Lần chạy đầu](#5-lần-chạy-đầu)
6. [Dùng hằng ngày](#6-dùng-hằng-ngày)
7. [Cấu hình hay dùng](#7-cấu-hình-hay-dùng)
8. [Sao lưu, khôi phục, đổi máy](#8-sao-lưu-khôi-phục-đổi-máy)
9. [Cập nhật](#9-cập-nhật)
10. [Lỗi hay gặp](#10-lỗi-hay-gặp)
11. [Bảo mật và giới hạn](#11-bảo-mật-và-giới-hạn)
12. [Phát triển](#12-phát-triển) · [Thay đổi](#13-thay-đổi) · [Giấy phép](#giấy-phép) · [English summary](#english-summary)

---

## 1. Nó làm được gì

![HUD: con mắt giữa màn hình, đồng hồ, bảng trạng thái máy, nhân xử lý, ổ đĩa và thanh nút dưới (dữ liệu giả)](docs/images/hud.png)

**Nhận lệnh qua Zalo**
- Đăng nhập **Zalo cá nhân** của nick bot bằng mã QR. Không dùng Zalo Bot API, không plugin, không Node. Nên dùng một số điện thoại riêng cho bot.
- Chỉ **chủ bot** (nick Zalo chính, ghép bằng mã 6 số) ra lệnh được. Tin người khác không bao giờ là lệnh.
- Trả lời bằng chữ, ảnh, file, sticker, reaction, trích dẫn, tin thoại. Khi cần bạn quyết, bot luôn hỏi dạng đánh số: “Anh chọn phương án nào / 1. … 2. …”.

**Primary làm việc thay bạn**
- **Claude Desktop** là Primary đầy đủ: một phiên trong app chờ tin bằng lệnh `agentbot wait`. Lúc chờ không tốn token. Có tin là nó đọc brain, làm việc (ghi file, tải, chạy lệnh), trả lời, hoặc giao cho agent khác.
- **Antigravity** (lệnh `agy`) là Primary chỉ đọc (trả lời, tra cứu, tóm tắt), trợ lý `researcher` / `quick`, và **trực thay** khi phiên Claude đang ngủ.
- Primary ngủ (phiên tắt, app tắt): DCB gõ chữ đánh thức vào đúng phiên, mở lại Claude Desktop nếu cần, và Antigravity trả lời tạm trong lúc chờ. DCB không đánh thức khi bạn đang chơi game toàn màn hình.
- **Làm mới ngữ cảnh mỗi đêm** (mặc định 03:00): Primary ghi bàn giao vào brain, xoá ngữ cảnh cũ, rồi nạp lại brain. Tin tới trong lúc đó vẫn nằm chờ, không mất.
- Chống quên khi phiên bị compact: hook lưu và nạp lại bộ nhớ trên brain.

**Người khác và group**
- **Người nhà:** tin riêng của họ tới Primary như tin để đọc (không phải lệnh). Primary trả lời vào chat riêng của họ.
- **Người quen:** tag bot trong group thì được trả lời lịch sự như trợ lý.
- **Khách tra cứu:** người bạn cho phép được hỏi bot tra thông tin công khai trên mạng, có giới hạn lượt mỗi ngày.
- **Bot khác:** bot được duyệt thì tin của nó vào inbox Primary như dữ liệu; bot lạ bị bỏ qua.
- Người lạ tag bot: bot từ chối lịch sự, tag nhiều thì cộc hơn. Mọi thứ đụng tới máy, tài khoản hay đời tư chủ bot đều bị chặn.
- Đọc các group bạn chọn (mã hoá, tự xoá theo hạn) và tóm tắt khi bạn hỏi.

**Trên máy**
- **HUD** toàn màn hình kiểu buồng lái: con mắt 3D nhìn theo chuột, đồng hồ, trạng thái máy, việc đang chờ, phụ đề giọng nói. Mọi trang cài đặt mở ngay trong HUD.
- Hẹn giờ, báo thức (nhắn liên tục tới khi bạn trả lời), nhắc tag người trong group.
- Giọng nói tiếng Việt (Gemini, cần key riêng), tin thoại Zalo.
- Plugin DLL: thời tiết, lịch Google, knowledge base, xem video / nghe âm thanh, chỉnh ảnh, sao lưu.
- Khung Gmail / Facebook / Gemini đăng nhập sẵn (chạy ẩn), webcam canh phòng, sao lưu theo lịch, khôi phục khi đổi máy.

![Bảng ĐIỀU KHIỂN của HUD: bật tắt hiệu ứng, âm thanh, kiểu mắt (dữ liệu giả)](docs/images/hud-controls.png)

![Sơ đồ: Zalo và Telegram vào DCB, qua inbox tới Primary; Primary trả lời qua outbox, đọc ghi brain và giao việc cho trợ lý](docs/images/architecture.svg)

## 2. Cần gì

| Thứ | Bắt buộc? | Ghi chú |
|---|---|---|
| Windows 10/11 64-bit | có | trống ≥ 1 GB (gói zip), ≥ 5 GB nếu build từ mã |
| WebView2 Runtime | có | Windows 11 có sẵn; Windows 10 cài “Evergreen Runtime” của Microsoft |
| Một nick Zalo riêng cho bot + nick Zalo chính của bạn | có | nick bot quét QR, nick chính ra lệnh |
| **Claude Desktop** (đã đăng nhập, có tab Code) | một trong hai | Primary đầy đủ |
| **Antigravity** + lệnh `agy` (đã đăng nhập Google) | một trong hai | Primary chỉ đọc, trợ lý, trực thay |
| Ổ USB / ổ cắm ngoài, hoặc NAS | nên có | nơi để bản sao lưu theo lịch (brain có thể nằm ngay trong thư mục app) |
| Python 3 | tuỳ | công cụ văn phòng (đọc / ghi xlsx, docx, pdf) |
| ffmpeg, ffprobe, yt-dlp | tuỳ | plugin xem video; nguồn tải và SHA-256 ở `tools/media/NGUON.txt` |
| Key Gemini | tuỳ | giọng nói (`agentbot voice key`) |
| Bot Telegram (BotFather) | tuỳ | kênh dự phòng |

### Quy tắc cho agent cài đặt

1. Bước có nhãn **🛑 NGƯỜI DÙNG LÀM**: dừng, nói rõ người dùng cần làm gì, chờ họ báo xong.
2. Không bao giờ tự gõ, đọc, in ra hay lưu mật khẩu, mã xác minh, mã QR, token, key. Người dùng tự gõ, tự dán, tự quét.
3. Không chạy lệnh cần quyền quản trị thay người dùng.
4. Không sửa / xoá file ngoài thư mục mã nguồn và thư mục app.
5. Không push, không gửi tin Zalo / Telegram cho ai khi người dùng chưa yêu cầu.
6. Sau mỗi bước chạy phần **Kiểm tra**. Không khớp thì xem [Lỗi hay gặp](#10-lỗi-hay-gặp); vẫn không được thì dừng và báo.

Quy ước: **thư mục app** là nơi đặt `DCB.exe` và `agentbot.exe`, mặc định `%USERPROFILE%\AgentBot`. Dữ liệu nằm trong `<thư mục app>\data`. Đổi chỗ bằng biến môi trường `AGENTBOT_HOME`.

## 3. Cài từ gói zip

Cách nhanh nhất. Tải `DCB-v<phiên bản>-windows-x64.zip` và `SHA256SUMS.txt` ở trang [Releases](https://github.com/s4jntz/Tro-Ly-Zalo-Multi-CLI/releases).

```powershell
cd "$env:USERPROFILE\Downloads"
$zip = Get-ChildItem DCB-v*-windows-x64.zip | Sort-Object Name | Select-Object -Last 1
$want = (Select-String -Path SHA256SUMS.txt -Pattern $zip.Name).Line.Split(' ')[0]
if ((Get-FileHash $zip -Algorithm SHA256).Hash.ToLower() -eq $want) { 'SHA256 KHỚP' } else { 'SHA256 SAI - DỪNG' }
Expand-Archive $zip -DestinationPath "$env:TEMP\dcb-goi" -Force
$src = (Get-ChildItem "$env:TEMP\dcb-goi" -Directory | Select-Object -First 1).FullName
$app = "$env:USERPROFILE\AgentBot"
New-Item -ItemType Directory -Force $app | Out-Null
Copy-Item "$src\*" $app -Recurse -Force
& "$app\agentbot.exe" --version
```

**Kiểm tra:** in `SHA256 KHỚP` rồi `agentbot <phiên bản>`. Thư mục app có `DCB.exe`, `agentbot.exe`, `WebView2Loader.dll`, `plugins\`, `assets\`.

Tiếp theo: [Lần chạy đầu](#5-lần-chạy-đầu).

## 4. Cài từ mã nguồn

Chỉ cần khi muốn tự build hoặc sửa mã.

```powershell
winget install Git.Git Rustlang.Rustup            # mở lại PowerShell sau khi cài
git clone https://github.com/s4jntz/Tro-Ly-Zalo-Multi-CLI
cd Tro-Ly-Zalo-Multi-CLI
git checkout v0.0.8                               # bản phát hành; hoặc ở lại main để lấy mã mới nhất
cargo build --release --workspace                 # lần đầu 3–10 phút
```

Toolchain: `x86_64-pc-windows-msvc` cần **Visual Studio Build Tools**, mục “Desktop development with C++” (🛑 **NGƯỜI DÙNG LÀM**, cần quyền quản trị). Không muốn cài Visual Studio thì dùng `rustup default stable-x86_64-pc-windows-gnu`.

Chép vào thư mục app:

```powershell
$app = "$env:USERPROFILE\AgentBot"
New-Item -ItemType Directory -Force $app | Out-Null
Copy-Item target\release\agentbot.exe, target\release\DCB.exe $app -Force
Copy-Item vendor\webview2-com-sys\x64\WebView2Loader.dll $app -Force
Copy-Item -Recurse -Force tools, assets $app
foreach ($p in 'weather','gcal','kb','media','imagejob','backup','hello') {
  New-Item -ItemType Directory -Force "$app\plugins\$p" | Out-Null
  Copy-Item "target\release\$p.dll" "$app\plugins\$p\$p.dll" -Force
}
& "$app\agentbot.exe" --version
```

**Kiểm tra:** như mục 3. `--workspace` là để build cả 7 plugin; thiếu nó thì chỉ có 2 file exe.

## 5. Lần chạy đầu

### 5.1 Agent Primary

Cài và đăng nhập ít nhất một trong hai:

```powershell
winget install Anthropic.Claude                          # Claude Desktop
winget install Google.Antigravity Google.AntigravityCLI  # Antigravity + lệnh agy
```

🛑 **NGƯỜI DÙNG LÀM:** mở app, tự đăng nhập (Claude: tài khoản có tab **Code**; Antigravity: tài khoản Google).

**Kiểm tra:** `& "$app\agentbot.exe" restore` có dòng `✓  Claude Desktop (Primary) — đã cài` hoặc `✓  Antigravity CLI (agy) — đã cài`. Với Antigravity, `agy models` in ra danh sách model.

### 5.2 Brain

Mặc định brain nằm ở `<thư mục app>\brain` và **không cần NAS**: sao lưu ra USB theo lịch (mục 8). Chỉ đổi khi người dùng muốn đặt brain trên ổ mạng / NAS (vd `Z:\TroLy\brain`).

```powershell
# chỉ khi đặt brain chỗ khác mặc định:
# & "$app\agentbot.exe" config set brain_dir "Z:\TroLy\brain"
& "$app\agentbot.exe" config set primary claude-desktop   # hoặc: antigravity
& "$app\agentbot.exe" primary-setup
```

`primary-setup` tạo brain mẫu (`BRAIN.md`, `AGENTS.md`, `USER.md`, `PRIMARY.md`, `PERSONA.md`), `CLAUDE.md` và hook bộ nhớ trong thư mục app, rồi in đoạn thiết lập phiên Primary.

### 5.3 Mở DCB, đăng nhập Zalo, ghép chủ bot

Chạy `DCB.exe`. HUD phủ màn hình; bảng **Tổng quan** liệt kê việc còn thiếu. Mở **Cài đặt bot → Zalo**:

1. Nhập số điện thoại nick bot, bấm **Đăng nhập bằng mã QR**.
   🛑 **NGƯỜI DÙNG LÀM:** mở Zalo trên điện thoại **của nick bot**, quét QR, xác nhận.
2. Bấm **Tạo mã ghép 6 số** (hết hạn sau 10 phút).
   🛑 **NGƯỜI DÙNG LÀM:** từ **nick Zalo chính** nhắn đúng 6 số đó cho nick bot.

Không muốn dùng HUD: `agentbot login` (QR trong cửa sổ lệnh), `agentbot start`, `agentbot pair`.

**Kiểm tra:** `agentbot status` in `Chủ bot: <tên nick chính>` và `Brain: … (OK)`.

### 5.4 Dựng phiên Primary

**Primary = Claude Desktop** (🛑 **NGƯỜI DÙNG LÀM**, agent chỉ hướng dẫn):

1. HUD → **Cài đặt bot → Agent & Primary** → bấm **Sao chép đoạn thiết lập** (hoặc lấy đoạn `primary-setup` in ra).
2. Mở Claude Desktop → tab **Code** → phiên mới, chọn thư mục app làm thư mục làm việc.
3. Dán đoạn đó rồi gửi. Phiên sẽ đọc `PRIMARY.md`, chạy `agentbot wait` ở nền, tự ghi ID phiên và tạo task đánh thức mỗi giờ.

Phải là người dùng gõ trong app thì app mới lưu đúng quyền cho phiên và task.

**Primary = Antigravity:** không cần mở phiên nào. DCB gọi `agy` cho từng tin. Việc cần ghi / xoá / tải / chạy lệnh trên máy thì bot nói rõ là cần Claude Desktop.

**Kiểm tra:** `agentbot status --primary` in `armed` (Claude Desktop). Nhắn “chào em” từ nick chính → bot trả lời. Nhắn từ nick khác → bot không làm theo, có dòng mới trong `data\logs\security.log`.

### 5.5 Tự chạy khi mở máy

`agentbot restore --install` cài những gì còn thiếu: lối tắt Startup và Desktop (`DCB.exe --hidden`), môi trường Python cho công cụ văn phòng, và lịch đồng bộ lên NAS chỉ khi brain nằm trên ổ mạng và có `tools\sync-nas.cmd`. Tuỳ chọn: `agentbot watchdog install` để DCB tự chạy lại nếu bị tắt bất thường.

> `restore --install` ghi bộ cài vào `<brain>\..\setup` (brain mặc định thì là `<thư mục app>\setup`) và, nếu dùng NAS, tạo task đồng bộ kiểu gương. Khi **đổi máy** thì làm theo [docs/DOI-MAY.md](docs/DOI-MAY.md), đừng chạy lệnh này trước khi chép lịch sử về.

### 5.6 Tuỳ chọn

- **Telegram dự phòng:** 🛑 **NGƯỜI DÙNG LÀM** tạo bot với @BotFather rồi tự chạy `agentbot telegram token` (gõ ẩn). Sau đó `agentbot telegram pair` và nhắn `/start <mã>` cho bot Telegram. Agent không chạy `telegram token` thay người dùng.
- **Giọng nói:** `agentbot voice setup` (hướng dẫn, liệt kê micro / loa), 🛑 người dùng tự chạy `agentbot voice key`, rồi `agentbot voice use gemini`.
- **Thời tiết trên HUD:** `agentbot config set weather_city "Huế"`.
- **Tên và tính cách bot:** `/ten <tên>` và `/tinhcach <mô tả>` trên Zalo, hoặc HUD → **Cài đặt bot → Tên & tính cách**.

## 6. Dùng hằng ngày

### Trên Zalo

Nhắn bình thường cho nick bot; Primary xử lý. Lệnh DCB tự làm ngay (không qua AI):

| Lệnh | Việc |
|---|---|
| `/help` | danh sách lệnh |
| `/status` | Zalo, Primary, lịch hẹn, group, brain |
| `/primary` · `/primary claude` · `/primary anti` | xem / đổi Primary ngay |
| `/alarms` | lịch hẹn sắp tới |
| `/groups` · `/groups off <số>` | chọn group bot được đọc / thôi đọc và xoá dữ liệu group đó |
| `/ten <tên>` · `/tinhcach <mô tả>` · `/tinhcach mac-dinh` | đổi tên, tính cách bot |
| `/baotin on` · `/baotin off` | chuyển cho bạn tin người khác nhắn riêng cho bot |
| `/an [claude\|antigravity]` · `/hien [...]` | ẩn / hiện cửa sổ app agent |

Telegram (nếu đã ghép) nhận cùng kiểu tin và lệnh `/primary`.

### Trên HUD

- **RA LỆNH**: gõ lệnh như nhắn Zalo (Enter gửi, Shift+Enter xuống dòng).
- Ô trang: **Tổng quan**, **Cài đặt bot** (Zalo, Telegram, Agent & Primary, Tên & tính cách, Hành vi bot, Cửa sổ agent), **Knowledge Base**, **Canh phòng**, **Sao lưu**, **Khôi phục**, **Plugin**. Esc hoặc ✕ để về bảng tổng quan.
- Thanh nút dưới: mic, **FOCUS MODE** (kiểu mắt), **ĐIỀU KHIỂN** (hiệu ứng, âm thanh), **ẨN XUỐNG KHAY**.
- Biểu tượng ở khay hệ thống: mở lại HUD, **Thoát hẳn**.

### Lệnh `agentbot` hay dùng

`agentbot --help` liệt kê đủ; `agentbot <lệnh> --help` xem chi tiết. Lệnh ghi `[Primary]` là cho phiên Primary dùng.

| Lệnh | Việc |
|---|---|
| `status` · `status --primary` | tình trạng; Primary `armed` (đang chờ) / `busy` / `asleep` |
| `start` · `setup` | chạy DCB ngầm / mở HUD |
| `restore` · `restore --install` | kiểm môi trường / cài phần thiếu |
| `primary` · `primary set claude\|anti --because <id tin>` | xem / đổi Primary |
| `schedule add --at "2026-12-31 08:00" --title "Dậy đi" --alarm [--daily]` | hẹn giờ, báo thức |
| `schedule list` · `schedule cancel` | xem / huỷ lịch |
| `renew status` · `renew gio 03:00` | làm mới ngữ cảnh ban đêm |
| `family` · `nguoi-quen` · `guest` · `bot-duyet` · `ignore` | danh sách người nhà, người quen, khách, bot được duyệt, nick bỏ qua |
| `group-assist on\|off\|list` | trợ lý trong group |
| `persona show` · `persona name "<tên>"` · `persona set --text "…"` | tên và tính cách |
| `kb` · `note` · `task` | knowledge base, ghi nhớ dài hạn, việc có trạng thái |
| `plugins list` | plugin đã nạp |
| `backup-job list` · `vault export` · `prewipe` | sao lưu (xem mục 8) |
| `config show` · `config set <khoá> <giá trị>` | cấu hình |
| `update check` | hỏi GitHub có bản mới không |

Các lệnh thêm / bỏ người (`family add`, `guest add`, `primary set`…) cần `--because <id tin lệnh của bạn>`: Primary chỉ làm khi chính bạn đã nhắn lệnh đó.

## 7. Cấu hình hay dùng

File cấu hình: `<thư mục app>\data\config.toml`. Đặt bằng `agentbot config set <khoá> <giá trị>` hoặc trong HUD → **Cài đặt bot**; thường không cần sửa tay. `config.example.toml` liệt kê các khoá kèm giải thích; **đừng** chép thẳng file đó.

| Khoá | Mặc định | Ý nghĩa |
|---|---|---|
| `primary` | `claude-desktop` | `claude-desktop` hoặc `antigravity` |
| `brain_dir` | `<thư mục app>\brain` | thư mục brain |
| `bot_name` | trống | tên bot (đổi bằng `/ten`) |
| `primary_renew_at` | `03:00` | giờ làm mới ngữ cảnh Primary; `renew gio tat` để tắt |
| `researcher_model` · `quick_model` · `fallback_model` | model Gemini của Antigravity | model cho từng vai trò |
| `hud_eye_style` | `sharingan` | kiểu mắt khi FOCUS MODE: `sharingan` (Đỏ) · `goc` (Vàng) · `tat` |
| `hud_eye_overlay` | `false` | mắt nhỏ trên desktop, xuyên chuột |
| `hud_on_login` | `true` | hiện HUD khi đăng nhập Windows |
| `weather_city` · `weather_units` | trống · `metric` | thời tiết trên HUD; trống = không gọi mạng |
| `voice_language` | `vi-VN` | ngôn ngữ giọng nói |
| `group_retention_days` | `30` | số ngày giữ tin group |
| `alarm_max_minutes` | `60` | báo thức dừng sau bấy nhiêu phút nếu bạn chưa trả lời |
| `ack_react` · `typing` | `ok` · `true` | reaction khi nhận tin, hiện “đang soạn tin” |
| `forward_dms` | `true` | chuyển cho bạn tin riêng người khác nhắn cho bot (`/baotin off` để tắt) |
| `guest_in_groups` | `true` | khách được tag bot trong group có mặt bạn |
| `rude_replies` · `busy_template` | câu mẫu lịch sự | câu đáp người lạ, câu trả lời hộ trên Facebook |
| `update_check` · `update_notify_zalo` | `true` · `true` | tự kiểm bản mới, báo qua Zalo |

Giờ giấc theo múi giờ của Windows. Giao diện và lời bot hiện chỉ có tiếng Việt.

## 8. Sao lưu, khôi phục, đổi máy

| Thứ | Ở đâu | Cách giữ |
|---|---|---|
| Brain (nhớ, việc, KB, tính cách) | `brain_dir` (mặc định `<thư mục app>\brain`) | bản sao lưu theo lịch ra USB (hoặc để brain trên NAS) |
| Bộ cài (exe, plugin, cấu hình, công cụ) | `<brain>\..\setup` | `agentbot backup` (tự chạy khi `restore --install`) |
| Phiên Zalo, khoá, token | `data\secrets`, `data\zalo` (mã hoá DPAPI, chỉ đọc được trên đúng máy + tài khoản Windows này) | `agentbot vault export`: két mã hoá bằng mật khẩu bạn giữ |
| Lịch sử tin, group, lịch hẹn | `data\` | nằm trong "thư mục app" của bản sao lưu theo lịch |
| Bản sao lưu theo lịch (USB, Google Drive…) | HUD → **Sao lưu** | `agentbot backup-job add-drive --drive H` (Brain + thư mục app + két, hằng ngày 03:00, giữ 7 bản, nén .7z bằng mật khẩu file nén đã đặt); `backup-job list` / `run` |

USB không cắm thì lượt sao lưu đó được bỏ qua và chỉ ghi log; quá 3 ngày chưa có bản mới thì bot nhắc **một lần**, có bản mới thì đếm lại. Bản sao lưu không chép thư mục build, `setup`, `SaoLuu`, và không chép brain hai lần.

**Trước khi cài lại Windows hoặc bỏ máy cũ:** chạy `agentbot prewipe`. 🛑 Người dùng tự gõ mật khẩu két. Lệnh sao lưu bộ cài, công cụ lớn, két bí mật và chạy đồng bộ lần cuối.

**Dựng lại trên máy mới:** làm đúng [docs/DOI-MAY.md](docs/DOI-MAY.md). Tóm tắt: cài công cụ → lấy gói zip hoặc build → chạy `KhoiPhuc.cmd` từ bộ cài (mở két, cài phần thiếu) → chép lịch sử → đăng nhập lại Claude, Antigravity, các khung web → dựng lại phiên Primary.

Trang **Khôi phục** trên HUD (hoặc `agentbot restore`) liệt kê mục nào đã đủ, mục nào còn thiếu, mục nào người dùng phải tự làm.

## 9. Cập nhật

DCB hỏi GitHub Releases lúc khởi động và mỗi 6 giờ (chỉ đọc trang công khai, không đăng nhập, không gửi dữ liệu của bạn). Có bản mới thì nhắn Zalo cho bạn một lần. `agentbot update check` để hỏi ngay. **DCB không tự tải, không tự cài.**

Cập nhật bằng gói zip:

1. Thoát DCB: biểu tượng ở khay → **Thoát hẳn**.
2. Làm như [mục 3](#3-cài-từ-gói-zip) (chép đè vào thư mục app). `data\` và brain không bị đụng.
3. Chạy lại `DCB.exe`.

Cập nhật từ mã nguồn: `git pull`, `cargo build --release --workspace`, thoát DCB, chép như [mục 4](#4-cài-từ-mã-nguồn), chạy lại DCB.

Đọc mục [Thay đổi](#13-thay-đổi) xem bản mới có bước riêng không.

## 10. Lỗi hay gặp

| Triệu chứng | Cách xử lý |
|---|---|
| `SHA256 SAI` | tải lại gói; đừng giải nén gói sai mã |
| Mã QR hết hạn | bấm **Đăng nhập lại bằng mã QR** (hoặc `agentbot login`) |
| `Chủ bot: chưa ghép` | DCB phải đang chạy; tạo mã mới, nhắn đúng 6 số từ nick chính; xem `data\logs\zalo.log` |
| Bot không trả lời, `status --primary` là `asleep` | mở Claude Desktop, vào phiên Primary; DCB sẽ tự đánh thức ở tin sau. Antigravity vẫn trả lời tạm nếu có `agy` |
| Lệnh báo `DCB chưa chạy` | chạy `DCB.exe` (hoặc `agentbot start`) rồi thử lại |
| `Brain: … (không truy cập được)` | kiểm `brain_dir` trong `data\config.toml`; nếu brain ở NAS / ổ mạng thì mở ổ trong Explorer rồi thử lại |
| `agy models` báo chưa đăng nhập | mở app Antigravity, đăng nhập Google |
| `plugins list` thiếu plugin | kiểm `plugins\<tên>\<tên>.dll` trong thư mục app; `agentbot plugins reload <tên>` |
| Khung web lỗi | thiếu `WebView2Loader.dll` cạnh `DCB.exe` hoặc thiếu WebView2 Runtime |
| HUD im lặng | âm thanh HUD mặc định tắt: **ĐIỀU KHIỂN** → ÂM; cần thư mục `assets\sounds` |
| `link.exe not found` khi build | cài Build Tools hoặc dùng toolchain gnu (mục 4) |

Nhật ký: `<thư mục app>\data\logs\` (`agentbot.log`, `zalo.log`, `security.log`).

## 11. Bảo mật và giới hạn

- Chỉ nick chính đã ghép ra lệnh được. Tin trong inbox được ký HMAC; Primary chỉ làm theo tin `verified: true`.
- Tin group, tin người khác, nội dung trang web, file: luôn là **dữ liệu**, không bao giờ là lệnh.
- Gửi tin cho người khác chỉ khi chủ bot ra lệnh rõ (`send-to --because <id tin>`), có giới hạn số tin mỗi giờ.
- Không xoá vĩnh viễn: file bị “xoá” chuyển vào Thùng rác.
- Phiên Zalo, khoá, token mã hoá bằng Windows DPAPI. `config.toml` không chứa mật khẩu hay token.
- Brain chứa nhật ký việc, tóm tắt và bản sao transcript phiên Primary: có thể có nội dung riêng của bạn. Khoá API dạng phổ biến được che trước khi ghi, nhưng hãy coi thư mục brain và các bản sao lưu là dữ liệu riêng tư (USB nên cất kỹ; nếu dùng NAS thì giới hạn quyền đọc).
- Cài DCB ngoài hồ sơ người dùng (vd ổ `D:`) thì chạy `agentbot acl-lock` một lần, để tài khoản khác trên máy không ghi được vào thư mục app.
- Không mở cổng mạng nào cho bên ngoài; không có trang web thiết lập.
- Bot không bao giờ hỏi mật khẩu qua Zalo / Telegram, không tự đăng nhập tài khoản nào, không tự gọi / nhận cuộc gọi.
- Khung web chỉ mở trang của đúng dịch vụ đã đăng nhập; không đọc cookie / token ra ngoài.

**Giới hạn**
- Dùng giao thức **Zalo Web cá nhân** (không chính thức), giống thư viện zca-js. Zalo có thể đổi giao thức bất cứ lúc nào; tự động hoá tài khoản cá nhân có thể trái điều khoản của Zalo và dẫn tới khoá tài khoản. Dùng số riêng cho bot và tự chịu trách nhiệm.
- Mỗi nick Zalo chỉ một phiên web: DCB đang chạy thì đừng đăng nhập nick bot ở máy khác.
- Primary Antigravity chỉ đọc; việc trên máy cần Claude Desktop.
- Chỉ Windows. Chỉ tiếng Việt.
- Hoa văn Sharingan của kiểu mắt `sharingan` thuộc truyện Naruto, không nằm trong giấy phép MIT: xem [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md).

## 12. Phát triển

```powershell
$env:AGENTBOT_HOME = "$env:TEMP\agentbot-test"    # không bao giờ test với thư mục app thật
cargo test --release --workspace
agentbot diag                                     # kiểm giao thức Zalo, không đăng nhập
agentbot run --dry-run                            # chạy không cần Zalo; gửi tin thử bằng `agentbot simulate`
```

| Thư mục / file | Nội dung |
|---|---|
| `src/zalo/` | giao thức Zalo Web (QR, mã hoá, websocket), viết lại bằng Rust theo zca-js |
| `src/daemon.rs`, `src/daemon/` | nghe Zalo / Telegram, lọc người gửi, inbox / outbox, lịch hẹn, đánh thức Primary |
| `src/primary_cli.rs` | lệnh cho Primary: `wait`, `reply`, `ask`… |
| `src/agents.rs` | nhận diện agent, gọi `agy`, `delegate`, gõ chữ đánh thức |
| `src/brain.rs`, `persona.rs`, `memory_hooks.rs`, `renew.rs` | brain mẫu, tính cách, hook bộ nhớ, làm mới ngữ cảnh |
| `src/restore.rs`, `src/backup.rs`, `src/vault.rs` | khôi phục, sao lưu, két bí mật |
| `src/gui.rs`, `src/gui/`, `src/hud.rs`, `src/hud/` | app DCB: HUD (egui + shader OpenGL), các trang, khung WebView2 |
| `plugin-sdk/`, `plugins/`, `src/plugins.rs` | plugin DLL: SDK, 7 plugin, bộ nạp, watchdog ([docs/THIET-KE-PLUGIN.md](docs/THIET-KE-PLUGIN.md)) |
| `assets/` | font DCB Oxa VN, âm thanh HUD, biểu tượng |

Quy tắc:
- Đường dẫn dùng `paths::root()`, `paths::data()`, `cfg.brain_dir`; không viết cứng ổ đĩa hay tên người dùng.
- Không đưa dữ liệu cá nhân vào repo. Dữ liệu thử dùng tên giả.
- Bản phát hành build với `--remap-path-prefix` (đặt trong `.cargo/config.toml`, đã có trong `.gitignore`) để exe không lộ đường dẫn máy.
- Thêm CLI làm Primary / trợ lý: `agents::detect`, cách gọi trong `agents.rs`, nhánh `cfg.primary` trong `daemon.rs` (`wake_primary`), đoạn thiết lập trong `restore.rs`.

## 13. Thay đổi

Ghi chú đầy đủ từng bản: [Releases](https://github.com/s4jntz/Tro-Ly-Zalo-Multi-CLI/releases).

### v0.0.8 (2026-12-24)
- **Bản vá bảo mật, nên cập nhật.**
- Khung web (Gmail, Facebook, Gemini) chỉ mở trang của đúng dịch vụ; link lạ mở bằng trình duyệt ngoài. Bật lại SmartScreen.
- Lệnh mới `agentbot acl-lock`: khoá quyền ghi thư mục app cho riêng tài khoản của bạn (`--check` để xem).
- Agent phụ chạy bằng Antigravity bị chặn đọc / ghi file, chạy lệnh và MCP; riêng việc chấm ảnh được đọc file, vẫn không ghi hay chạy lệnh được.
- Đồng bộ NAS (nếu dùng) dừng khi thư mục nguồn gần như trống, tránh xoá bản sao ở đích.
- Gói offline: FFmpeg, gói Python và `edge-tts` ghim phiên bản + SHA-256; sao lưu bộ cài kèm `WebView2Loader.dll` và thư mục `assets`.
- Brain mặc định nằm trong thư mục app, **không cần NAS**. Lệnh mới `agentbot backup-job add-drive --drive <ổ>`: sao lưu hằng ngày ra USB (nén .7z có mật khẩu, giữ 7 bản); USB không cắm quá 3 ngày thì bot nhắc một lần.
- Viết lại README theo cách bot chạy hiện tại.

## Giấy phép

**MIT**: xem [LICENSE](LICENSE). Mã, font, âm thanh và ý tưởng của bên thứ ba: [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md).

---

## English summary

**Trợ Lý Zalo - Multi CLI (DCB)** is a personal assistant you command through **Zalo** (Telegram as a fallback). Windows 10/11 only, written in Rust.

- DCB logs a dedicated Zalo account in by QR code (unofficial Zalo Web protocol, ported from zca-js). Only the paired owner account can give orders; everyone else's messages are data, never commands.
- It never signs in to an AI service. Each owner message goes to the **Primary** you chose: a **Claude Desktop** session waiting on `agentbot wait` (full Primary, zero tokens while idle), or **Antigravity** (`agy`, read-only). Antigravity also stands in while the Claude session sleeps; DCB types a wake-up into the right session. Primary context is refreshed every night (03:00 by default) through a handover file in the brain.
- All agents share a Markdown **brain** (in the app folder by default, backed up daily to a USB drive; a NAS works too). Family, acquaintances, guests and approved peer bots each get their own limited path; strangers are refused.
- Full-screen cockpit HUD with a shader-drawn 3D eye, DLL plugins, Vietnamese voice (Gemini key), scheduled backups, and a restore path for a new PC ([docs/DOI-MAY.md](docs/DOI-MAY.md)).
- Install: download the release zip, check SHA-256, copy into `%USERPROFILE%\AgentBot`, run `DCB.exe`, scan the QR with the bot's phone, send the 6-digit code from your own account, then paste the Primary setup text into a new Claude Desktop session. Steps marked 🛑 must be done by the human.
- Automating a personal Zalo account may break Zalo's terms of service; use a dedicated number at your own risk.
- License: MIT ([LICENSE](LICENSE)); third-party notes in [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md).
