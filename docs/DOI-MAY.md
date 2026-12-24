# Đổi máy / cài lại Windows: dựng lại DCB y như cũ

Viết cho **AI agent** (Claude Code, Antigravity, Codex…) đọc và làm theo từng bước trên một **máy Windows 10/11 64-bit mới cài**. Người dùng chỉ làm các bước có nhãn **🛑 NGƯỜI DÙNG LÀM**.

> **Mac:** DCB chưa chạy trên macOS. Phải port trước theo [PORT-MACOS.md](PORT-MACOS.md); tài liệu này chỉ cho Windows.

## Quy tắc cho agent (bắt buộc)

1. **Bản sao lưu gốc chỉ được đọc.** Không ghi, không xoá, không chạy lệnh nào ghi vào thư mục sao lưu trên NAS / USB. Chép ra máy rồi mới dùng.
2. Không tự gõ, đọc, in hay lưu mật khẩu, mã QR, mã xác minh, token. Mật khẩu két, mật khẩu file nén `.7z` và mật khẩu NAS do người dùng tự gõ.
3. Bước 🛑: dừng, nói rõ người dùng cần làm gì, chờ người dùng báo xong.
4. **Zalo chỉ cho một máy giữ phiên** của nick bot. Máy cũ còn chạy DCB thì người dùng tắt hẳn DCB ở máy cũ trước bước 7.
5. Mỗi bước chạy phần **Kiểm tra**. Không khớp thì xem **Lỗi hay gặp**; vẫn không được thì dừng và báo nguyên văn lỗi.
6. Chạy mọi việc ngầm, không bật cửa sổ đè lên việc người dùng đang làm.

Quy ước trong tài liệu:
- `<APP>` = thư mục app trên máy mới (chứa `DCB.exe`, `agentbot.exe`, `data\`). **Nên dùng đúng đường dẫn của máy cũ** (xem `app_dir` trong `manifest.json` của bản sao lưu): script khôi phục và lịch sao lưu đã ghi sẵn đường dẫn đó.
- `<USB>` = file sao lưu `.7z` mới nhất trên USB / ổ cắm ngoài, do lịch `agentbot backup-job add-drive` tạo (mặc định `<ổ USB>\DCB-SaoLuu\<tên bản sao lưu>-<ngày giờ>.7z`). Bên trong có `brain\`, `app\` (thư mục app, trừ bí mật DPAPI, bản build, `setup`) và `ket-bi-mat\vault.dcb`. Mở bằng 7-Zip với **mật khẩu file nén**. Đây là đường chính khi không dùng NAS.
- `<SETUP>` = thư mục bộ cài trong bản sao lưu: nằm **cạnh thư mục brain**, tên `setup` (ví dụ brain ở `<ổ NAS>\<thư mục bot>\brain` thì bộ cài ở `<ổ NAS>\<thư mục bot>\setup`).
- `<MIRROR>` = bản đồng bộ toàn bộ thư mục app lên NAS (chỉ khi brain nằm trên NAS và có bật lịch đồng bộ; script `tools\sync-nas.cmd` của máy cũ ghi đích của nó).
- `<REPO>` = thư mục clone mã nguồn.
- `<VER>` = phiên bản đang chạy ở máy cũ, vd `v0.0.8` (xem `agentbot --version` trên máy cũ, hoặc bản mới nhất ở trang Releases).

## Cái gì nằm ở đâu

| Thứ | Có trên GitHub | Chỉ có trong bản sao lưu riêng (NAS / USB) | Phải đăng nhập lại (không bao giờ nằm trên GitHub) |
|---|---|---|---|
| Mã nguồn, tài liệu, plugin (mã), font, âm thanh HUD, biểu tượng, `WebView2Loader.dll` | ✓ | | |
| File chạy `DCB.exe`, `agentbot.exe`, plugin `.dll` | ✓ (Release: gói zip + SHA256SUMS) | ✓ (`<SETUP>`: bản đang chạy ở máy cũ; `<USB>`: `app\`) | |
| Cấu hình `config.toml` (tên bot, tên chủ, nick được phép, group, người nhà, người quen…) | chỉ có file mẫu `config.example.toml` | ✓ `<USB>`: `app\data\config.toml`, `app\data\modules\`; hoặc `<SETUP>\config.toml`, `<SETUP>\modules\*.toml` | |
| Brain: ghi nhớ, tính cách, việc, lịch hẹn, knowledge base, bàn giao của Primary | | ✓ `<USB>`: `brain\` (brain mặc định nằm ở `<APP>\brain`); hoặc thư mục brain trên NAS, bản dự phòng `<APP>-BrainBackup\brain` ở máy cũ | |
| Két bí mật `vault.dcb`: phiên Zalo, khoá HMAC, khoá đọc tin group, token Telegram, khoá Gemini, dữ liệu n8n, token MCP | | ✓ `<USB>`: `ket-bi-mat\vault.dcb` (mã hoá bằng mật khẩu file nén); hoặc `<SETUP>\vault.dcb` (mã hoá bằng mật khẩu két) | Không có két hoặc quên mật khẩu: quét QR Zalo lại, nhập lại token Telegram và khoá Gemini |
| Lịch sử: inbox / outbox, tin group đã lưu (mã hoá), trạng thái, log, ảnh, file | | ✓ `<USB>`: `app\data`, `app\files`; hoặc `<MIRROR>\data`, `<MIRROR>\files` | |
| Công cụ lớn: Node 24 + n8n, Android SDK / CLI | | ✓ `<SETUP>\apps\` | |
| Python venv công cụ Office | | (tạo lại, không chép) | |
| `ffmpeg.exe`, `ffprobe.exe`, `yt-dlp.exe` cho plugin xem video | nguồn + SHA-256 trong `tools/media/NGUON.txt` | có thể có trong `<USB>` `app\tools\media` hoặc `<MIRROR>\tools\media` | |
| Claude Desktop, phiên Primary, task đánh thức mỗi giờ | | | ✓ đăng nhập Claude; tạo phiên Primary mới |
| Antigravity + `agy` + quyền plugin Google (Lịch, Drive, Gmail) | | | ✓ đăng nhập Google trong Antigravity |
| Khung web ẩn trong DCB (Gmail, Facebook / Messenger, Gemini, Google) | | | ✓ đăng nhập lại từng trang trong DCB (cookie không mang sang máy khác) |
| GitHub (`gh`) | | | ✓ chỉ khi cần đẩy mã |

**Vì sao không chép thẳng `data\secrets` và `data\zalo` từ máy cũ:** chúng mã hoá bằng Windows DPAPI, gắn với tài khoản Windows và máy cũ. Sang máy mới là không giải được. Đường duy nhất là két `vault.dcb`.

---

## Bước 0 — Xem máy và bản sao lưu

```powershell
[Environment]::OSVersion.Version; Get-PSDrive -PSProvider FileSystem | Select-Object Name, Used, Free
```

Cần Windows 10/11 64-bit, trống ≥ 10 GB (cộng thêm dung lượng lịch sử nếu chép `<MIRROR>`).

🛑 **NGƯỜI DÙNG LÀM:** cắm USB chứa bản sao lưu (hoặc gắn NAS nếu dùng NAS). Ổ NAS nên ánh xạ **đúng chữ ổ như máy cũ** (vì `brain_dir` trong cấu hình là đường dẫn tuyệt đối). Người dùng tự gõ mật khẩu NAS.

**Kiểm tra (USB):**
```powershell
Get-ChildItem "<ổ USB>:\DCB-SaoLuu\*.7z" | Sort-Object LastWriteTime | Select-Object -Last 3 Name, Length, LastWriteTime
```
Mong đợi: có file `.7z`; bản mới nhất là `<USB>`, dùng bước **4C**. Báo người dùng nếu bản mới nhất cũ hơn vài ngày.

**Kiểm tra (NAS, có bộ cài):**
```powershell
$SETUP = "<đường dẫn bộ cài>"          # hỏi người dùng nếu chưa biết
Test-Path "$SETUP\manifest.json", "$SETUP\config.toml", "$SETUP\KhoiPhuc.cmd", "$SETUP\vault.dcb"
Get-Content "$SETUP\manifest.json" -Raw | ConvertFrom-Json | Select-Object time, app_dir
```
Mong đợi: 4 dòng `True` (thiếu `vault.dcb` thì vẫn làm được, chỉ phải đăng nhập Zalo lại). `time` cho biết bản sao lưu cũ bao lâu; báo người dùng nếu cũ hơn vài ngày.

| Lỗi | Cách sửa |
|---|---|
| Không thấy ổ NAS | Người dùng ánh xạ lại ổ mạng (File Explorer → This PC → Map network drive). |
| Không có `<SETUP>` | Có `<USB>` thì dùng bước 4C; có `<MIRROR>` thì 4B; không có gì thì dựng mới theo README mục 3–5. |

## Bước 1 — Cài công cụ

```powershell
winget install --silent Git.Git GitHub.cli Python.Python.3.12
winget install --silent Anthropic.Claude Google.Antigravity Google.AntigravityCLI
```
Chỉ khi build từ mã nguồn (bước 3B):
```powershell
winget install --silent Rustlang.Rustup
```
Toolchain `x86_64-pc-windows-msvc` cần Visual Studio Build Tools: 🛑 **NGƯỜI DÙNG LÀM** (cần quyền quản trị):
`winget install Microsoft.VisualStudio.2022.BuildTools --override "--add Microsoft.VisualStudio.Workload.VCTools --includeRecommended --passive"`.
Không cài được thì dùng `rustup default stable-x86_64-pc-windows-gnu`.

Mở lại PowerShell sau khi cài.

**Kiểm tra:** `git --version`, `python --version` chạy được.

| Lỗi | Cách sửa |
|---|---|
| `winget` không có | Người dùng cài "App Installer" từ Microsoft Store. |
| Gói Antigravity không có trên winget | Tải ở trang chính thức của Google; người dùng tự cài. |

## Bước 2 — Lấy mã nguồn

```powershell
git clone https://github.com/<CHU_REPO>/Tro-Ly-Zalo-Multi-CLI "<REPO>"     # hỏi người dùng <CHU_REPO>
cd "<REPO>"
git checkout <VER>           # đúng bản đang chạy ở máy cũ; xem README mục Thay đổi
```

**Kiểm tra:** có `Cargo.toml`, `assets\`, `docs\`, `vendor\webview2-com-sys\x64\WebView2Loader.dll`.

## Bước 3 — Có file chạy

Chọn **3A** (nhanh) hoặc **3B** (build). Cả hai cho ra cùng bộ file.

### 3A — Gói zip trên GitHub Release

Tải `DCB-<VER>-windows-x64.zip` và `SHA256SUMS.txt` ở trang Releases của repo, đặt vào một thư mục trống `<TAI>`.

```powershell
cd "<TAI>"
$want = (Select-String -Path SHA256SUMS.txt -Pattern 'DCB-<VER>-windows-x64.zip').Line.Split(' ')[0]
$got  = (Get-FileHash DCB-<VER>-windows-x64.zip -Algorithm SHA256).Hash.ToLower()
if ($want -eq $got) { 'SHA256 KHỚP' } else { 'SHA256 SAI - DỪNG' }
Expand-Archive DCB-<VER>-windows-x64.zip -DestinationPath "<TAI>"
cd "<TAI>\DCB-<VER>-windows-x64"
(Get-Content SHA256SUMS.txt | ForEach-Object { $h,$f = $_ -split '\s+\*?',2; if ((Get-FileHash $f -Algorithm SHA256).Hash.ToLower() -ne $h) { "SAI: $f" } })
```
**Kiểm tra:** in `SHA256 KHỚP`, dòng kiểm từng file không in `SAI:`; trong `<TAI>\DCB-<VER>-windows-x64\` có `DCB.exe`, `agentbot.exe`, `WebView2Loader.dll`, `plugins\<tên>\<tên>.dll` (7 plugin), `assets\`.

### 3B — Build từ mã nguồn

```powershell
cd "<REPO>"
cargo build --release --workspace
.\target\release\agentbot.exe --version
```
Mong đợi: `agentbot 0.0.8`. File ra: `target\release\agentbot.exe`, `DCB.exe`, 7 plugin `{weather,gcal,kb,media,imagejob,backup,hello}.dll`.

| Lỗi | Cách sửa |
|---|---|
| `link.exe not found` | Cài Build Tools (bước 1) hoặc toolchain gnu. |
| `windres` không có (toolchain gnu) | Build vẫn xong nhưng exe không có biểu tượng; cài MinGW-w64 có `windres` nếu cần biểu tượng. |

## Bước 4 — Dựng thư mục app

> ⚠️ **Chỉ khi brain nằm trên NAS.** Brain ở `<APP>\brain` (mặc định, bước 4C) thì `restore --install` không tạo task đồng bộ NAS, bỏ qua khung này.
>
> **Đọc trước khi chạy.** `agentbot restore --install` (bước 4A gọi nó qua `KhoiPhuc.cmd`) làm 3 việc **ghi ngược lên NAS**:
> - Chép bộ cài hiện tại vào `<SETUP>`.
> - Tạo task Windows `\AgentBot\DongBoNAS`, chạy 06:00 và 18:00. Task này đồng bộ **kiểu gương** (`robocopy /MIR`) thư mục app lên `<MIRROR>`.
> - Lịch sao lưu (nếu có) cũng ghi ra đích cũ.
>
> Lần đồng bộ đầu tiên mà `<APP>` chưa có lịch sử (bước 6) thì **lịch sử trên `<MIRROR>` bị xoá theo**. Vì vậy:
> 1. **Làm bước 6 ngay sau bước 4**, trước 06:00 / 18:00 kế tiếp.
> 2. Hoặc tắt task tới khi xong bước 6: `Disable-ScheduledTask -TaskPath '\AgentBot\' -TaskName DongBoNAS`, xong thì `Enable-ScheduledTask` lại.
> 3. Kiểm task: `Get-ScheduledTask -TaskPath '\AgentBot\'`.

### 4A — Có `<SETUP>` (đường chính)

Chép bộ cài ra máy (bản gốc chỉ đọc), rồi chạy bản chép:

```powershell
$TMP = "$env:TEMP\dcb-khoiphuc"
robocopy "$SETUP" "$TMP" /E /XD apps /R:1 /W:1 /NP /NFL /NDL
Select-String -Path "$TMP\KhoiPhuc.cmd" -Pattern '^set DST='     # phải là <APP>
```

Nếu `set DST=` khác `<APP>` (ví dụ máy mới không có ổ đó), agent sửa dòng này **trong bản chép** `$TMP\KhoiPhuc.cmd`, không sửa bản gốc.

**Thay file chạy trong bản chép TRƯỚC khi chạy `KhoiPhuc.cmd`.** File `.exe` / `.dll` / `.ps1` trong `<SETUP>` nằm trên NAS, ai ghi được NAS cũng tráo được. Chỉ dùng bộ file đã kiểm SHA256 ở bước 3:
```powershell
$SRC = "<TAI>\DCB-<VER>-windows-x64"            # 3B: $SRC = "<REPO>\target\release" (không có SHA256SUMS: bỏ dòng kiểm cuối)
Copy-Item "$SRC\DCB.exe", "$SRC\agentbot.exe", "$SRC\WebView2Loader.dll" $TMP -Force
foreach ($p in 'weather','gcal','kb','media','imagejob','backup','hello') {
  New-Item -ItemType Directory -Force "$TMP\plugins\$p" | Out-Null
  Copy-Item "$SRC\plugins\$p\$p.dll" "$TMP\plugins\$p\$p.dll" -Force   # 3B: "$SRC\$p.dll"
}
Copy-Item -Recurse -Force "$SRC\tools\voice" "$TMP\tools\"
# kiem lai: moi file trong SHA256SUMS ma ban chep co, phai khop
(Get-Content "$SRC\SHA256SUMS.txt" | ForEach-Object { $h,$f = $_ -split '\s+\*?',2; $t = Join-Path $TMP $f; if ((Test-Path $t) -and (Get-FileHash $t -Algorithm SHA256).Hash.ToLower() -ne $h) { "SAI: $f" } })
```
**Kiểm tra:** dòng cuối không in `SAI:`. In `SAI:` thì **dừng**, không chạy `KhoiPhuc.cmd`.

`KhoiPhuc.cmd` làm (chạy lại nhiều lần không sao, không ghi đè dữ liệu đã có):
1. Chép `DCB.exe`, `agentbot.exe`, `CLAUDE.md`, `.claude\settings.json`, `data\config.toml`, `data\modules\`, `tools\`, `plugins\` vào `<APP>`.
2. Có `vault.dcb` và chưa có phiên Zalo: hỏi **mật khẩu két**.
3. Bỏ ID phiên Primary cũ (`primary_session none`).
4. `agentbot restore --install`: cài phần còn thiếu (Python venv Office, lối tắt Startup + Desktop, cấu hình Primary…).
5. Mở `DCB.exe --restore` ở trang Khôi phục.

🛑 **NGƯỜI DÙNG LÀM:** chạy `"$TMP\KhoiPhuc.cmd"`. Khi hỏi mật khẩu két: **người dùng tự gõ** (không nhớ thì Enter để bỏ qua, sẽ quét QR Zalo ở bước 7).

Sau đó chép lại bộ file đã kiểm ở bước 3 vào `<APP>` (phòng khi `KhoiPhuc.cmd` giữ file cũ), cùng `assets` và `WebView2Loader.dll`:
```powershell
$APP = "<APP>"; $SRC = "<TAI>\DCB-<VER>-windows-x64"            # 3B: $SRC = "<REPO>\target\release"
# Thoát DCB nếu đang mở: biểu tượng ở khay → "Thoát hẳn"
Copy-Item "$SRC\DCB.exe", "$SRC\agentbot.exe" $APP -Force
Copy-Item "$SRC\WebView2Loader.dll" $APP -Force      # 3B: lấy ở "<REPO>\vendor\webview2-com-sys\x64\WebView2Loader.dll"
Copy-Item -Recurse -Force "<REPO>\assets" $APP
foreach ($p in 'weather','gcal','kb','media','imagejob','backup','hello') {
  New-Item -ItemType Directory -Force "$APP\plugins\$p" | Out-Null
  Copy-Item "$SRC\plugins\$p\$p.dll" "$APP\plugins\$p\$p.dll" -Force   # 3B: "$SRC\$p.dll"
}
```

Công cụ lớn (Node 24 + n8n, Android) nằm ở `<SETUP>\apps\`. `restore --install` tự chép về nếu người dùng cần; không cần thì bỏ qua.

**Kiểm tra:**
```powershell
& "$APP\agentbot.exe" --version
& "$APP\agentbot.exe" status
& "$APP\agentbot.exe" restore
```
Mong đợi: `agentbot 0.0.8`; `Brain: <đường dẫn> (OK)`; trong `restore` không còn `✗ thiếu` nào ngoài các mục 🛑 người dùng làm.

### 4B — Không có `<SETUP>`, chỉ có `<MIRROR>` (hoặc USB chép thư mục app)

```powershell
$APP = "<APP>"
robocopy "<MIRROR>" "$APP" /E /XD "code*" "backup" /XF "*.pid" /R:1 /W:1 /NP /NFL /NDL
```
Rồi chép file chạy, `assets`, `WebView2Loader.dll`, plugin như cuối bước 4A.

Sau đó:
- `data\secrets\` và `data\zalo\` chép từ máy cũ **không dùng được** (DPAPI). Có két thì: `& "$APP\agentbot.exe" vault import --file "<đường dẫn bản chép vault.dcb>" --force` (🛑 người dùng gõ mật khẩu).
- `& "$APP\agentbot.exe" config set primary_session none`
- `& "$APP\agentbot.exe" restore --install`

**Kiểm tra:** như 4A.

### 4C — Có bản `.7z` trên USB (không dùng NAS)

1. Chép `<USB>` ra máy (bản gốc trên USB chỉ đọc):
```powershell
$TAI = "$env:TEMP\dcb-khoiphuc"; New-Item -ItemType Directory -Force $TAI | Out-Null
Copy-Item "<đường dẫn file .7z trên USB>" "$TAI\saoluu.7z"
winget install --id 7zip.7zip -e     # nếu máy chưa có 7-Zip
```
2. 🛑 **NGƯỜI DÙNG LÀM:** mở `$TAI\saoluu.7z` bằng 7-Zip, gõ **mật khẩu file nén**, giải nén vào `$TAI\giai-nen`. Agent không gõ mật khẩu.
3. Dựng thư mục app và brain:
```powershell
$APP = "<APP>"; $X = "$TAI\giai-nen"
Test-Path "$X\app\data\config.toml", "$X\brain\PRIMARY.md", "$X\ket-bi-mat\vault.dcb"
robocopy "$X\app" "$APP" /E /XF "*.pid" primary.busy /R:1 /W:1 /NP /NFL /NDL
robocopy "$X\brain" "$APP\brain" /E /R:1 /W:1 /NP /NFL /NDL
```
4. Chép file chạy, `assets`, `WebView2Loader.dll`, plugin như cuối bước 4A (bộ đã kiểm SHA256 ở bước 3, **không** dùng exe / dll trong file nén).
5. Két (🛑 người dùng gõ mật khẩu, chính là mật khẩu file nén): `& "$APP\agentbot.exe" vault import --file "$X\ket-bi-mat\vault.dcb" --force`
6. `& "$APP\agentbot.exe" config set brain_dir "$APP\brain"`, `& "$APP\agentbot.exe" config set primary_session none`, rồi `& "$APP\agentbot.exe" restore --install`.
7. Đặt lại lịch sao lưu ra USB trên máy mới (ổ nhận theo mã ổ, chạy lại không tạo trùng): `& "$APP\agentbot.exe" backup-job add-drive --drive <chữ ổ USB>`.
8. Xong thì xoá thư mục giải nén `$TAI` (vào Thùng rác) vì nó chứa dữ liệu riêng không mã hoá.

**Kiểm tra:** như 4A; thêm `Brain: <APP>\brain (OK)`.

## Bước 5 — Brain

Brain mặc định nằm ở `<APP>\brain` (bước 4C đã chép về). Nếu dùng NAS thì brain nằm trên NAS, cấu hình chỉ trỏ tới (`brain_dir`).

```powershell
& "$APP\agentbot.exe" status          # dòng Brain phải là (OK)
```

| Lỗi | Cách sửa |
|---|---|
| `Brain: … (không truy cập được)` | Brain ở `<APP>\brain`: kiểm đã chép `brain\` ở bước 4C. Brain trên NAS: ổ NAS chưa gắn hoặc khác chữ ổ. Gắn đúng chữ ổ, hoặc `agentbot config set brain_dir "<đường dẫn brain>"`. |
| Mất brain (NAS hỏng, USB hỏng) | Lấy bản dự phòng `<APP>-BrainBackup\brain` của máy cũ (nếu còn) hoặc `brain\` trong một file `.7z` cũ hơn trên USB, chép về rồi trỏ `brain_dir` tới đó. Không có bản nào thì `restore --install` tạo brain mẫu (mất ghi nhớ cũ). |

## Bước 6 — Lịch sử và dữ liệu phụ

Dùng bước 4C thì lịch sử đã nằm trong `app\data` và `app\files` của file nén: **bỏ qua bước này**.

Dùng NAS: bot chạy được mà không cần phần này, **nhưng phải làm trước lần đồng bộ NAS đầu tiên** (xem cảnh báo ở bước 4), nếu không lịch sử trên `<MIRROR>` bị xoá. Chép từ `<MIRROR>\data` (không ghi đè file đã có):

| Thư mục | Ý nghĩa | Ghi chú |
|---|---|---|
| `inbox\processed`, `outbox\sent` | tin đã xử lý / đã gửi | tin ký HMAC chỉ kiểm được khi két đã nhập khoá HMAC |
| `groups\` | tin group đã lưu (mã hoá) | đọc được chỉ khi két đã nhập khoá group |
| `state\` | bộ nhớ đệm (sticker, thư mục Drive, offset Telegram…) | **bỏ** các file `*.pid`, `primary.busy`, `waiter.pid` |
| `logs\`, `screens\`, `sentry\` | log, ảnh chụp, ảnh canh phòng | tuỳ người dùng |
| `backup_jobs.json` | lịch sao lưu | đường dẫn nguồn / đích phải còn đúng trên máy mới |

```powershell
robocopy "<MIRROR>\data" "$APP\data" /E /XC /XN /XO /XD secrets zalo webview /XF *.pid primary.busy /R:1 /W:1 /NP /NFL /NDL
robocopy "<MIRROR>\files" "$APP\files" /E /XC /XN /XO /R:1 /W:1 /NP /NFL /NDL
```

Xong thì bật lại task đồng bộ nếu đã tắt: `Enable-ScheduledTask -TaskPath '\AgentBot\' -TaskName DongBoNAS`.

Plugin xem video cần `ffmpeg.exe`, `ffprobe.exe`, `yt-dlp.exe` trong `<APP>\tools\media`: chép từ `<MIRROR>\tools\media` (4C: đã có nếu máy cũ có) hoặc tải theo `tools/media/NGUON.txt` (kiểm SHA-256).

## Bước 7 — Đăng nhập lại

🛑 **NGƯỜI DÙNG LÀM** từng mục, agent chỉ hướng dẫn:

1. **Claude Desktop:** mở app, đăng nhập tài khoản Claude (có tab Code).
2. **Antigravity:** mở app, đăng nhập Google. Chạy `agy models` một lần; khi plugin Google (Lịch, Drive, Gmail) hỏi quyền thì cho phép trong Antigravity.
3. **Zalo** (chỉ khi không nhập được két): **tắt DCB ở máy cũ trước.** Mở DCB → Cài đặt bot → Zalo → **Đăng nhập bằng mã QR** → quét bằng Zalo của **nick bot** → **Tạo mã ghép 6 số** → nhắn mã đó từ nick chính.
4. **Telegram** (chỉ khi không có két): `agentbot telegram token` (người dùng tự dán token, gõ ẩn), rồi `agentbot telegram pair`.
5. **Khoá Gemini** (giọng nói, khách tra cứu; chỉ khi không có két): nhập lại trong DCB → Cài đặt.
6. **Khung web trong DCB:** đăng nhập lại Gmail, Facebook / Messenger, Gemini, Google trong DCB khi cần.

**Kiểm tra:** `agentbot status` có `Chủ bot: <nick chính>`; `agentbot telegram status` có token và đã ghép (nếu dùng Telegram).

## Bước 8 — Đưa Primary vào chạy

```powershell
& "$APP\agentbot.exe" primary-setup
```

- **Primary = Claude Desktop:** 🛑 **NGƯỜI DÙNG LÀM:** Claude Desktop → tab **Code** → phiên mới ở thư mục `<APP>` → dán đoạn thiết lập do `primary-setup` in ra. Phiên đó đọc `PRIMARY.md`, chạy `agentbot wait` ở nền, ghi ID phiên (`primary_session`) và tạo task đánh thức mỗi giờ.
- **Primary = Antigravity:** không cần phiên nào; chỉ cần `agy models` chạy được.

**Kiểm tra:** `agentbot status --primary` → `armed` (Claude Desktop).

## Bước 9 — Kiểm tra cuối

| Lệnh / thao tác | Mong đợi |
|---|---|
| `agentbot --version` | `agentbot 0.0.8` |
| `agentbot status` | Chủ bot đã ghép; Brain (OK); AgentBot đang chạy |
| `agentbot plugins list` (DCB đang chạy) | 7 dòng `ĐÃ NẠP` |
| `agentbot restore` | không còn `✗ thiếu` |
| Nick chính nhắn "chào em" | bot trả lời trên Zalo |
| Đăng xuất / đăng nhập lại Windows | DCB tự chạy ngầm (lối tắt Startup) |
| Trên HUD | ZALO đã kết nối, Primary chờ lệnh |

Báo người dùng: bước đã làm, bước bỏ qua, bước nào còn chờ người dùng.

## Lỗi hay gặp (chung)

| Lỗi | Cách sửa |
|---|---|
| `DCB chưa chạy (app chạy ngầm giữ kết nối Zalo)` | Mở `DCB.exe` (hoặc `agentbot start`) rồi chạy lại lệnh. |
| `vault import` báo sai mật khẩu | Người dùng gõ lại; không nhớ thì bỏ qua và quét QR Zalo (bước 7). |
| Zalo đăng nhập xong lại mất phiên | Máy cũ vẫn đang chạy DCB với cùng nick bot. Tắt hẳn ở máy cũ. |
| HUD không có âm thanh | Thiếu `<APP>\assets\sounds`; chép lại thư mục `assets`. Âm thanh HUD mặc định tắt, bật trong bảng CONTROLS. |
| Khung trình duyệt báo lỗi | Thiếu `WebView2Loader.dll` cạnh `DCB.exe`, hoặc máy chưa có WebView2 Runtime (Windows 10: cài Evergreen Runtime). |
| Plugin báo `bị khoá` | `agentbot plugins enable <tên>` rồi `agentbot plugins reload <tên>`. |

## Trước khi bỏ máy cũ (làm ở máy cũ, nếu còn dùng được)

Chạy `SaoLuuTruocCaiWin.cmd` trong thư mục app (hoặc `agentbot prewipe`). Lệnh này:
- sao lưu bộ cài lên NAS;
- chép công cụ lớn;
- **tạo lại két** (🛑 người dùng gõ mật khẩu két);
- đồng bộ thư mục app;
- kiểm đủ file trên NAS.

**Dùng USB (không NAS):** cắm USB rồi chạy ngay một lượt sao lưu để có bản mới nhất, kèm két làm mới: `agentbot backup-job run "Brain app vao USB"` (hoặc tên bản đã đặt; xem `agentbot backup-job list`). Kiểm có file `.7z` mới trên USB, rồi cất USB.

Két cũ không có những gì thêm sau lần tạo két gần nhất, nên tạo lại két ngay trước khi đổi máy.
