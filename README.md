# Trợ Lý Zalo - Multi CLI

![Trợ Lý Zalo - Multi CLI: trợ lý cá nhân qua Zalo, điều phối các app / CLI agent](docs/images/banner.svg)

Trợ lý cá nhân nhận lệnh qua **Zalo** (Telegram dự phòng), chạy trên máy của bạn, viết bằng Rust.

Bot không tự “nghĩ” và không tự đăng nhập AI nào. Nó dùng các **app / CLI agent bạn đã đăng nhập sẵn trên máy**. Mỗi tin của chủ bot được giao cho **Primary**, là agent bạn chọn. Primary tự làm hoặc giao tiếp cho agent khác. Mọi agent đọc chung một **brain** (Markdown) để nhớ việc, nhớ người, nhớ quy tắc.

> English summary at the end. **AI agent được nhờ cài đặt:** đọc mục [Cài đặt từ đầu](#cài-đặt-từ-đầu-cho-người-và-cho-ai-agent) và làm đúng từng bước.

## Mục lục

1. [Nó làm được gì](#nó-làm-được-gì) · [Hình ảnh](#hình-ảnh)
2. [Agent / CLI được hỗ trợ](#agent--cli-được-hỗ-trợ)
3. [Kiến trúc](#kiến-trúc)
4. [Cài đặt từ đầu (cho người và cho AI agent)](#cài-đặt-từ-đầu-cho-người-và-cho-ai-agent)
5. [Lệnh trên Zalo](#lệnh-trên-zalo) · [Lệnh `agentbot`](#lệnh-agentbot) · [Cấu hình theo vùng](#cấu-hình-theo-vùng)
6. [An toàn](#an-toàn) · [Tính năng theo hệ điều hành](#tính-năng-theo-hệ-điều-hành)
7. [Cập nhật](#cập-nhật) · [Phát triển](#phát-triển) · [Thay đổi](#thay-đổi) · [Giấy phép](#giấy-phép)

## Nó làm được gì

- Đăng nhập **Zalo cá nhân** bằng mã QR (không dùng Zalo Bot API, không plugin, không Node). Nên dùng một số điện thoại riêng cho bot.
- **Chỉ chủ bot** (ghép bằng mã 6 số) ra lệnh được. Tin của người khác bị bỏ qua và ghi vào log an ninh.
- Bot chỉ chạy khi có tin nhắn (wake on call), không có heartbeat. Lúc chờ, Primary không tốn token.
- Trả lời bằng chữ, ảnh, file, sticker, reaction, trích dẫn. Hỏi lại chủ bot luôn ở dạng đánh số: “Anh chọn phương án nào / 1. … 2. …”.
- Hẹn giờ, báo thức (nhắn liên tục tới khi chủ bot trả lời), nhắc việc trong group.
- Đọc các group Zalo được chọn (dữ liệu mã hoá, tự xoá theo hạn) và tóm tắt khi chủ bot yêu cầu.
- **Brain** Markdown (đặt trên NAS / ổ mạng là tốt nhất): `BRAIN.md`, `AGENTS.md`, `USER.md`, `PRIMARY.md`, `PERSONA.md`, `memory/`, `knowledge/`, nhật ký giao việc `jobs/`.
- Chống quên khi hội thoại của Primary bị compact: hook lưu transcript và bản tóm tắt vào brain, nạp lại phần gọn sau compact.
- Tên và tính cách bot đổi được bất cứ lúc nào.
- Windows có thêm app **DCB** ở khay hệ thống: HUD, khung Gmail / Facebook / Gemini, webcam canh phòng, camera Ezviz, sao lưu theo lịch, khôi phục sau khi cài lại Windows.

## Hình ảnh

Ảnh chụp app DCB trên Windows, dùng **dữ liệu giả** (chủ bot “Nguyễn Văn An”, máy “DEMO-PC”).

![HUD toàn màn hình: thời tiết của thành phố đã chọn, trạng thái hệ thống, telemetry, vòng trạng thái Primary và các nút nhanh](docs/images/hud.png)

<p>
  <img src="docs/images/overview-dark.png" width="49%" alt="Trang Tổng quan (giao diện tối): tình trạng Zalo, nick chính, Telegram, Primary, agent, brain và việc cần làm">
  <img src="docs/images/settings-agents-dark.png" width="49%" alt="Cài đặt bot, tab Agent và Primary: chọn agent được dùng và agent làm Primary">
</p>
<p>
  <img src="docs/images/settings-zalo-light.png" width="49%" alt="Cài đặt bot, tab Zalo (giao diện sáng): đăng nhập nick bot bằng mã QR và ghép nick chính">
  <img src="docs/images/settings-persona-light.png" width="49%" alt="Cài đặt bot, tab Tên và tính cách: đặt tên bot và mô tả tính cách">
</p>

## Agent / CLI được hỗ trợ

Bạn chọn **một** agent làm Primary; các agent khác (nếu có) làm trợ lý. Bot dùng phiên đăng nhập sẵn của từng app / CLI, không lưu mật khẩu hay token của chúng.

| Agent | Vai trò trong bot (bản hiện tại) | Ghi chú |
|---|---|---|
| **Claude Desktop** | **Primary đầy đủ**: chờ tin bằng `agentbot wait`, đọc brain, tự làm mọi việc (ghi file, tải, chạy lệnh), giao việc cho agent khác | Primary chạy trong một phiên của app (tab Code) |
| **Antigravity** (app + lệnh `agy`) | **Primary chế độ chỉ đọc** (trả lời, tra cứu, tóm tắt); trợ lý `researcher` / `quick` qua `agentbot delegate`; trực thay khi Primary Claude Desktop đang ngủ | Cần lệnh `agy` trong PATH |
| **Codex CLI** | Bot phát hiện được, **chưa giao việc được** | Đang phát triển |
| **Gemini CLI**, **Claude Code CLI**, Codex CLI… | Bot chưa gọi trực tiếp. Dùng làm **agent cài đặt / phát triển**: mở trong thư mục repo, bảo nó đọc README này và làm theo | Không bắt buộc |

Chọn Primary: `agentbot config set primary claude-desktop` hoặc `agentbot config set primary antigravity` (Windows: chọn trong app DCB). Xem agent nào sẵn sàng: `agentbot agents`.

Muốn thêm CLI khác làm Primary / trợ lý: xem [Phát triển](#phát-triển).

## Kiến trúc

![Sơ đồ kiến trúc: Zalo và Telegram vào daemon agentbot, qua inbox tới Primary (Claude Desktop hoặc Antigravity); Primary trả lời qua outbox, đọc ghi brain và giao việc cho trợ lý; app DCB chạy daemon trên Windows](docs/images/architecture.svg)

---

## Cài đặt từ đầu (cho người và cho AI agent)

Làm lần lượt từ bước 0. Mỗi bước có **lệnh**, **kiểm tra** và **lỗi hay gặp**. Mỗi bước ghi rõ cho Windows (PowerShell) và macOS (Terminal, zsh).

> **macOS: chưa kiểm trên máy Mac thật.** Phần lõi (`agentbot`: Zalo, Telegram, Primary, brain) đã tách khỏi API Windows và biên dịch được về mặt mã nguồn, nhưng chưa ai build và chạy thử trên Mac. Gặp lỗi không có trong bảng thì dừng và báo nguyên văn lỗi. Trên macOS **không có app DCB**; mọi việc làm bằng lệnh `agentbot`.

### Quy tắc cho AI agent làm cài đặt (bắt buộc)

1. Bước có nhãn **🛑 NGƯỜI DÙNG LÀM**: agent **dừng**, nói rõ người dùng cần làm gì, **chờ người dùng báo xong** rồi mới làm tiếp.
2. Agent **không bao giờ** tự gõ, đọc, in ra hay lưu: mật khẩu (máy, Google, Apple, Anthropic, OpenAI…), mã xác minh, mã QR, token Telegram / GitHub. Người dùng tự gõ, tự dán, tự quét.
3. Không chạy lệnh cần quyền quản trị (`sudo`, PowerShell “Run as administrator”) thay người dùng.
4. Không sửa / xoá file ngoài thư mục repo và thư mục dữ liệu (mặc định `~/AgentBot` / `%USERPROFILE%\AgentBot`), trừ file cấu hình shell ở bước có ghi rõ.
5. Không push, không tạo repo, không gửi tin Zalo / Telegram cho ai khi người dùng chưa yêu cầu.
6. Sau mỗi bước chạy phần **Kiểm tra**. Không khớp thì xem **Lỗi hay gặp**; vẫn không được thì dừng, báo người dùng.

Quy ước: **thư mục mã nguồn** = nơi clone repo. **Thư mục dữ liệu** = `~/AgentBot` (macOS) / `%USERPROFILE%\AgentBot` (Windows), đổi bằng biến môi trường `AGENTBOT_HOME`. Hai thư mục này phải khác nhau.

### Bước 0 — Xem máy

| | Lệnh | Cần |
|---|---|---|
| macOS | `sw_vers -productVersion; uname -m; df -h ~ \| tail -1` | macOS 13+, trống ≥ 5 GB |
| Windows | `[Environment]::OSVersion.Version; Get-PSDrive C` | Windows 10/11 64-bit, trống ≥ 5 GB |

### Bước 1 — Công cụ build

**macOS**

```bash
xcode-select -p || xcode-select --install
```

🛑 **NGƯỜI DÙNG LÀM** (nếu hộp thoại hiện ra): bấm **Cài đặt**, đồng ý điều khoản, chờ xong.

Homebrew (nếu `command -v brew` không in gì):

🛑 **NGƯỜI DÙNG LÀM**: tự chạy trong Terminal (lệnh hỏi mật khẩu máy):

```bash
/bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)"
```

Sau đó agent thêm Homebrew vào PATH:

```bash
if [ -x /opt/homebrew/bin/brew ]; then BREW=/opt/homebrew/bin/brew; else BREW=/usr/local/bin/brew; fi
grep -q 'brew shellenv' ~/.zprofile 2>/dev/null || echo "eval \"\$($BREW shellenv)\"" >> ~/.zprofile
eval "$($BREW shellenv)"
```

**Windows**

- Toolchain Rust nên dùng `x86_64-pc-windows-msvc`: cần **Visual Studio Build Tools**, mục “Desktop development with C++”.
  🛑 **NGƯỜI DÙNG LÀM**: cài Build Tools (cần quyền quản trị): `winget install Microsoft.VisualStudio.2022.BuildTools --override "--add Microsoft.VisualStudio.Workload.VCTools --includeRecommended --passive"`.
- Không muốn cài Visual Studio: dùng toolchain `x86_64-pc-windows-gnu`. Toolchain nào cũng phải chép `WebView2Loader.dll` cạnh DCB.exe (bước 4).
- **WebView2 Runtime**: có sẵn trên Windows 11; Windows 10 cài “Evergreen Runtime” của Microsoft.

**Kiểm tra:** macOS `clang --version` và `brew --version` chạy được. Windows: `where.exe link` có kết quả (msvc).

| Lỗi | Cách sửa |
|---|---|
| macOS “Can't install the software because it is not currently available” | Người dùng tải “Command Line Tools for Xcode” tại developer.apple.com/download/all. |
| macOS `brew: command not found` | Chạy lại khối thêm PATH, mở shell mới. |

### Bước 2 — Git, GitHub CLI và mã nguồn

```bash
brew install git gh                               # macOS
winget install Git.Git GitHub.cli                 # Windows (mở lại PowerShell sau khi cài)
gh auth status
```

Nếu chưa đăng nhập GitHub (cần với repo private):

```bash
gh auth login --hostname github.com --git-protocol https --web
```

🛑 **NGƯỜI DÙNG LÀM:** lệnh in **mã 8 ký tự** và mở trình duyệt. Người dùng tự đăng nhập GitHub, dán mã, bấm **Authorize**. Hỏi “Authenticate Git with your GitHub credentials?” thì trả lời **Y**.

```bash
gh repo clone <CHU_REPO>/Tro-Ly-Zalo-Multi-CLI    # hỏi người dùng <CHU_REPO> nếu chưa biết
cd Tro-Ly-Zalo-Multi-CLI
```

**Kiểm tra:** `gh auth status` báo `Logged in`; thư mục có `Cargo.toml`, `src/`, `README.md`.

| Lỗi | Cách sửa |
|---|---|
| Không thấy repo private | Chủ repo mời tài khoản này làm collaborator; người dùng chấp nhận lời mời. |

### Bước 3 — Rust và build

**macOS**

```bash
command -v cargo || curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
source "$HOME/.cargo/env"
cargo build --release --bin agentbot
./target/release/agentbot --help | head -3
```

**Windows**

```powershell
winget install Rustlang.Rustup        # nếu chưa có cargo; mở lại PowerShell
rustup default stable-x86_64-pc-windows-msvc
cargo build --release
.\target\release\agentbot.exe --help | Select-Object -First 3
```

Lần đầu mất 3–10 phút. File ra: `target/release/agentbot` (macOS); `target\release\agentbot.exe` và `target\release\DCB.exe` (Windows).

**Kiểm tra:** lệnh cuối in `Usage: agentbot <COMMAND>`. Rust cần bản stable mới (`rustup update stable`).

| Lỗi | Cách sửa |
|---|---|
| macOS `linker 'cc' not found` / `xcrun: error` | Làm lại bước 1. |
| macOS lỗi `coreaudio-sys` / `bindgen` (“could not find SDK”) | `export SDKROOT="$(xcrun --show-sdk-path)"` rồi build lại. |
| Windows `link.exe not found` | Cài Build Tools (bước 1) hoặc `rustup default stable-x86_64-pc-windows-gnu`. |
| Lỗi biên dịch trong `src/` | Dừng, báo nguyên văn lỗi. |

> Không cần Node.js cho bot: phần Zalo đã viết lại bằng Rust (dựa theo cách thư viện zca-js làm việc).

### Bước 4 — Cài vào thư mục dữ liệu

`agentbot` phải nằm **trong** thư mục dữ liệu: hook bộ nhớ của Primary gọi đúng đường dẫn đó.

**macOS**

```bash
mkdir -p ~/AgentBot && cp target/release/agentbot ~/AgentBot/
grep -q 'AgentBot:' ~/.zshrc 2>/dev/null || echo 'export PATH="$HOME/AgentBot:$PATH"' >> ~/.zshrc
export PATH="$HOME/AgentBot:$PATH"
```

**Windows**

```powershell
$dst = "$env:USERPROFILE\AgentBot"
New-Item -ItemType Directory -Force $dst | Out-Null
Copy-Item target\release\agentbot.exe, target\release\DCB.exe $dst
Copy-Item -Recurse tools $dst
# WebView2Loader.dll cạnh DCB.exe (cần cho khung trình duyệt ẩn; thiếu thì DCB vẫn chạy, chỉ báo lỗi khung trình duyệt):
Copy-Item (Get-ChildItem target\release\build -Recurse -Filter WebView2Loader.dll | Where-Object FullName -like '*\x64\*' | Select-Object -First 1).FullName $dst
```

Thêm `$dst` vào PATH người dùng nếu muốn gọi `agentbot` ở mọi nơi.

**Kiểm tra:** `agentbot status` chạy được (lúc này “Chủ bot: chưa ghép” là đúng).

### Bước 5 — Liên kết tài khoản các agent / CLI

Bot không đăng nhập hộ. Với mỗi agent định dùng: **cài → người dùng tự đăng nhập → kiểm tra**. Cần **ít nhất một** agent làm được Primary (Claude Desktop hoặc Antigravity).

**Claude Desktop** (Primary đầy đủ)

```bash
brew install --cask claude                         # macOS (hoặc tải ở claude.ai/download)
winget install Anthropic.Claude                    # Windows
```

🛑 **NGƯỜI DÙNG LÀM:** mở app Claude, tự đăng nhập tài khoản có Claude Code (tab **Code**).

Kiểm tra: macOS `pgrep -x Claude` có PID khi app đang mở; mọi hệ: `agentbot agents` → `claude-desktop  sẵn sàng`.

**Antigravity + lệnh `agy`** (Primary chỉ đọc, trợ lý, trực thay)

```powershell
winget install Google.Antigravity Google.AntigravityCLI   # Windows
```

macOS: tải Antigravity ở trang chính thức của Google (antigravity.google), kéo vào Applications; nếu app có mục cài lệnh dòng lệnh thì bật để có `agy` trong PATH (**chưa kiểm trên Mac**).

🛑 **NGƯỜI DÙNG LÀM:** mở app Antigravity, tự đăng nhập Google.

Kiểm tra: `agy models` in ra danh sách model; `agentbot agents` → `antigravity  sẵn sàng`.

**Codex CLI** (bot chưa giao việc được; dùng làm agent cài đặt / phát triển nếu muốn)

```bash
npm install -g @openai/codex       # cần Node.js: brew install node / winget install OpenJS.NodeJS.LTS
codex login
```

🛑 **NGƯỜI DÙNG LÀM:** hoàn tất đăng nhập ChatGPT / OpenAI trên trình duyệt. Kiểm tra: `codex --version`.

**Gemini CLI** (dùng làm agent cài đặt / phát triển nếu muốn)

```bash
npm install -g @google/gemini-cli
gemini
```

🛑 **NGƯỜI DÙNG LÀM:** trong `gemini`, chọn đăng nhập Google và hoàn tất trên trình duyệt. Kiểm tra: `gemini --version`.

**Claude Code CLI** (dùng làm agent cài đặt / phát triển nếu muốn)

```bash
curl -fsSL https://claude.ai/install.sh | bash      # macOS
irm https://claude.ai/install.ps1 | iex             # Windows (PowerShell)
claude
```

🛑 **NGƯỜI DÙNG LÀM:** trong `claude`, gõ `/login` và hoàn tất trên trình duyệt. Kiểm tra: `claude --version`.

**Kiểm tra chung:**

```bash
agentbot agents
```

Mong đợi: ít nhất một dòng `claude-desktop` hoặc `antigravity` là `sẵn sàng`.

| Lỗi | Cách sửa |
|---|---|
| `antigravity  đã cài, chưa sẵn sàng` | Người dùng mở app Antigravity và đăng nhập; chạy lại `agentbot agents`. |
| `agy: command not found` | Mở lại terminal; Windows kiểm tra `%LOCALAPPDATA%\agy\bin\agy.exe`. |
| `npm: command not found` | Cài Node.js LTS (chỉ cần cho Codex / Gemini CLI). |

### Bước 6 — Chọn Primary và tạo brain

Brain nên đặt trên NAS / ổ mạng đã mount để cài lại máy không mất (vd `/Volumes/NAS/AgentBot/brain`, `Z:\AgentBot\brain`). Hỏi người dùng muốn đặt ở đâu; không có NAS thì dùng mặc định trong thư mục dữ liệu.

```bash
agentbot config set primary claude-desktop        # hoặc: antigravity
agentbot config set brain_dir "$HOME/AgentBot/brain"            # macOS
agentbot config set brain_dir "$env:USERPROFILE\AgentBot\brain"  # Windows
agentbot primary-setup
```

`primary-setup` tạo brain mẫu (`BRAIN.md`, `AGENTS.md`, `USER.md`, `PRIMARY.md`, `PERSONA.md`), `CLAUDE.md` + `.claude/settings.json` trong thư mục dữ liệu (hook chống quên, chỉ dùng khi Primary là Claude Desktop), rồi in **đoạn thiết lập Primary** cho agent đã chọn (dùng ở bước 8).

**Kiểm tra:** thư mục brain có 5 file trên. Tuỳ chọn: hỏi người dùng rồi sửa `USER.md` (xưng hô, ổ đĩa, thói quen).

Tuỳ chọn: hỏi người dùng thành phố muốn xem thời tiết trên HUD, rồi `agentbot config set weather_city "<tên thành phố>"` (xem [Cấu hình theo vùng](#cấu-hình-theo-vùng)).

Các khoá cấu hình khác: xem `config.example.toml`, đặt bằng `agentbot config set <khoá> <giá trị>`. **Không** chép thẳng file ví dụ (đường dẫn trong đó là ví dụ Windows).

### Bước 7 — Zalo: đăng nhập nick bot, ghép nick chính

Nên dùng **một số điện thoại / nick Zalo riêng cho bot** (xem [Lưu ý về Zalo](#lưu-ý-về-zalo)).

**Windows (app DCB):** chạy `DCB.exe` → nhập số điện thoại nick bot → **Đăng nhập bằng mã QR** → **Tạo mã ghép 6 số**. Chọn Primary và các agent được phép trong app.

**macOS (hoặc Windows dòng lệnh):**

```bash
agentbot diag          # kiểm tra giao thức Zalo (tạo QR thử), không đăng nhập
agentbot login         # mở ảnh mã QR
```

🛑 **NGƯỜI DÙNG LÀM:** mở app Zalo trên điện thoại **của nick bot** → quét QR → xác nhận. Agent không mở, không gửi, không đọc ảnh QR cho ai. macOS có thể hỏi quyền **Keychain** cho `agentbot`: người dùng bấm **Luôn cho phép**.

Kiểm tra: lệnh in `Đăng nhập xong: <tên nick bot>`.

```bash
agentbot start         # chạy daemon nền
agentbot pair          # in mã ghép 6 số (hết hạn sau 10 phút)
```

🛑 **NGƯỜI DÙNG LÀM:** dùng **nick Zalo chính** (nick sẽ ra lệnh) nhắn đúng mã 6 số cho nick bot.

**Kiểm tra:** `agentbot status` có `Chủ bot: <tên nick chính>`.

| Lỗi | Cách sửa |
|---|---|
| QR hết hạn | Chạy lại `agentbot login`. |
| Vẫn “chưa ghép” | Kiểm tra daemon chạy (`agentbot status`), xem `data/logs/zalo.log`, tạo mã mới. |
| Lỗi Keychain (macOS) | Người dùng mở Keychain Access, cho phép `agentbot`, chạy lại bước đó. |

### Bước 8 — Dựng Primary

In lại đoạn thiết lập bất cứ lúc nào: `agentbot primary-setup`.

**Primary = Claude Desktop** — 🛑 **NGƯỜI DÙNG LÀM** (agent chỉ hướng dẫn, không tự bấm):

1. Mở Claude Desktop → tab **Code** → phiên mới, chọn **thư mục dữ liệu** (`~/AgentBot` / `%USERPROFILE%\AgentBot`).
2. Dán đoạn thiết lập do `primary-setup` in ra. Phiên đó đọc `PRIMARY.md`, chạy `agentbot wait` ở nền, ghi ID phiên và tạo task đánh thức mỗi giờ.

**Primary = Antigravity:** không cần mở phiên nào; daemon gọi `agy` cho từng tin. Chỉ cần `agentbot agents` báo `antigravity  sẵn sàng`.

**Kiểm tra:** `agentbot status --primary` → `armed` (Claude Desktop). Nhắn “chào em” từ nick chính → bot trả lời trong Zalo.

Task đánh thức mỗi giờ dùng scheduled task của Claude Desktop; **chưa kiểm trên Mac**. Không tạo được thì bot vẫn chạy: khi Primary ngủ, Antigravity (nếu có) trả lời tạm.

### Bước 9 — Telegram dự phòng (không bắt buộc)

🛑 **NGƯỜI DÙNG LÀM:** trên Telegram nhắn **@BotFather** → `/newbot` → nhận **token**, rồi tự chạy:

```bash
agentbot telegram token     # hỏi token ở chế độ gõ ẩn: NGƯỜI DÙNG tự dán, Enter
agentbot telegram pair      # in mã; người dùng nhắn "/start <mã>" cho bot Telegram
agentbot telegram status
```

Agent **không** chạy `telegram token` thay người dùng và không xin token qua chat.

**Kiểm tra:** `telegram status` báo có token, bot `@…`, đã ghép.

### Bước 10 — Tự chạy khi đăng nhập máy

**Windows:** trong app DCB, trang **Khôi phục** → tạo lối tắt Startup (`DCB.exe --hidden`).

**macOS (launchd):**

```bash
pkill -f "AgentBot/agentbot run"     # dừng bản đang chạy từ bước 7 để không chạy 2 bản
mkdir -p ~/Library/LaunchAgents
cat > ~/Library/LaunchAgents/vn.trolyzalo.agentbot.plist <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>vn.trolyzalo.agentbot</string>
  <key>ProgramArguments</key>
  <array><string>$HOME/AgentBot/agentbot</string><string>run</string></array>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><true/>
  <key>StandardErrorPath</key><string>$HOME/AgentBot/data/logs/launchd.err</string>
</dict>
</plist>
EOF
launchctl bootstrap gui/$(id -u) ~/Library/LaunchAgents/vn.trolyzalo.agentbot.plist
launchctl print gui/$(id -u)/vn.trolyzalo.agentbot | grep -E "state|pid"
```

Kiểm tra: `state = running`. Gỡ: `launchctl bootout gui/$(id -u)/vn.trolyzalo.agentbot`.

### Bước 11 — Kiểm tra cuối

| Lệnh / thao tác | Mong đợi |
|---|---|
| `agentbot status` | `Chủ bot: <nick chính>`; `Brain: <đường dẫn> (OK)` |
| `agentbot agents` | agent Primary đã chọn là `sẵn sàng` |
| `agentbot status --primary` (Primary Claude Desktop) | `armed` (hoặc `busy` khi đang xử lý) |
| Nhắn “chào em” từ nick chính | bot trả lời trong Zalo |
| Nhắn từ nick khác | không trả lời; có dòng mới trong `data/logs/security.log` |
| `agentbot schedule add --at "<5 phút nữa, YYYY-MM-DD HH:MM>" --title "Thử nhắc"` | đúng giờ nick chính nhận tin nhắc |
| `agentbot telegram status` (nếu làm bước 9) | có token, đã ghép |

Xong thì agent báo người dùng: bước đã làm, bước bỏ qua (vd không có `agy`), và lỗi / phần **chưa kiểm trên Mac** gặp phải.

---

## Lệnh trên Zalo

- `/status`: tình trạng bot. `/alarms`: lịch hẹn sắp tới.
- `/groups`: chọn group được đọc. `/groups off <số>`: thôi đọc và xoá dữ liệu group đó.
- `/ten <tên>`, `/tinhcach <mô tả>`: đổi tên, tính cách bot.
- `/an [claude|antigravity]`, `/hien [...]`: ẩn / hiện cửa sổ app agent (Windows).
- Mọi tin khác: Primary xử lý.

## Lệnh `agentbot`

`agentbot --help` liệt kê đủ. Hay dùng:

- `agentbot start` / `agentbot run [--dry-run]`: chạy nền / chạy ở cửa sổ hiện tại.
- `agentbot agents`: agent / CLI tìm thấy trên máy và Primary đang chọn.
- `agentbot login`, `agentbot pair`: đăng nhập Zalo bằng QR, tạo mã ghép nick chính.
- `agentbot primary-setup`: tạo brain mẫu, hook bộ nhớ, in đoạn thiết lập Primary.
- `agentbot status --primary`: Primary đang chờ (`armed`), bận (`busy`) hay ngủ (`asleep`).
- `agentbot wait`: [Primary] chờ tin kế tiếp, in một dòng JSON rồi thoát.
- `agentbot reply --to <id> --text "…"`, `agentbot ask --to <id> --text "Anh chọn phương án nào" --option "…" --option "…"`.
- `agentbot schedule add --at "2026-12-31 08:00" --title "Dậy đi" --alarm [--daily]`.
- `agentbot delegate --agent researcher|quick --prompt "…"`.
- `agentbot task add|update|list`, `agentbot note --because <id> --text "…"`, `agentbot kb list`.
- `agentbot persona name "<tên>"`, `agentbot persona set --text "…"`.
- `agentbot telegram token|pair|status`: kênh dự phòng Telegram (token chỉ nhập tại máy).
- `agentbot config show`, `agentbot config set <khoá> <giá trị>`.
- `agentbot update check`: hỏi GitHub xem có bản mới không (không tự tải, không tự cài).

## Cấu hình theo vùng

Không còn giá trị nào viết cứng theo một người hay một thành phố. Đặt bằng lệnh, hoặc trong app DCB: **Cài đặt bot → Hành vi bot**.

![Ô Thời tiết trên HUD trong Cài đặt bot → Hành vi bot: nhập thành phố, bấm Tìm để lấy toạ độ, chọn đơn vị](docs/images/settings-weather-light.png)

| Khoá | Mặc định | Ý nghĩa |
|---|---|---|
| `weather_city` | trống | Thành phố xem thời tiết trên HUD. Trống: HUD ghi “chưa chọn thành phố”, không gọi mạng. |
| `weather_lat`, `weather_lon` | trống | Toạ độ, tự điền khi đặt `weather_city` (tìm qua Open-Meteo). Đặt tay được nếu muốn. |
| `weather_units` | `metric` | `metric` (°C, km/h) hoặc `imperial` (°F, mph). |
| `voice_language` | `vi-VN` | Ngôn ngữ giọng nói Gemini (Live + đọc tin thoại), mã BCP-47 như `en-US`. |

```bash
agentbot config set weather_city "Đà Nẵng"    # in ra tên, vùng và toạ độ tìm được để kiểm lại
agentbot config set weather_units imperial
agentbot config set weather_city off          # tắt thời tiết
agentbot config set voice_language en-US
```

- Giờ giấc, lịch hẹn, báo thức theo **múi giờ của hệ điều hành**. Thời tiết lấy múi giờ theo toạ độ.
- Giao diện app, lời bot và brain mẫu hiện chỉ có **tiếng Việt**.

## An toàn

- Chỉ nick chính đã ghép mới ra lệnh được. Tin trong inbox được ký HMAC; Primary chỉ làm theo tin `verified: true`.
- Tin trong group và tin của người khác chỉ là **dữ liệu**, không bao giờ là lệnh.
- Gửi tin cho người khác chỉ khi chủ bot ra lệnh rõ (`send-to --because <id tin lệnh>`), có giới hạn số tin mỗi giờ.
- Không xoá vĩnh viễn: file bị “xoá” được chuyển vào Thùng rác.
- Phiên Zalo, khoá, token Telegram được mã hoá trên máy (Windows DPAPI; macOS AES-256-GCM với khoá trong Keychain). Brain **không** chứa bí mật.
- Không mở cổng mạng nào; không có trang web thiết lập.
- Không bao giờ hỏi mật khẩu qua Zalo / Telegram.

### Lưu ý về Zalo

Dự án dùng giao thức **Zalo Web cá nhân** (không chính thức), giống thư viện zca-js. Zalo có thể đổi giao thức bất cứ lúc nào, và tự động hoá tài khoản cá nhân có thể trái điều khoản của Zalo và dẫn tới khoá tài khoản. Hãy dùng một số điện thoại riêng cho bot và tự chịu trách nhiệm khi sử dụng.

## Tính năng theo hệ điều hành

| Tính năng | Windows | macOS |
|---|---|---|
| Zalo cá nhân: QR, nhận / gửi tin, ảnh, file, sticker, reaction | ✓ | biên dịch được, **chưa kiểm** |
| Telegram dự phòng | ✓ | chưa kiểm |
| Primary (Claude Desktop / Antigravity) + hook bộ nhớ | ✓ | chưa kiểm |
| Giao việc Antigravity (`delegate`) | ✓ | chưa kiểm |
| Brain, task, note, knowledge base, lịch hẹn, báo thức | ✓ | chưa kiểm |
| Lưu bí mật | DPAPI | Keychain + AES-256-GCM |
| Xoá file vào Thùng rác | ✓ | `~/.Trash` |
| App DCB: khay hệ thống, HUD, khung Gmail / Facebook / Gemini | ✓ | ✗ (dùng `agentbot start`) |
| Webcam canh phòng, camera Ezviz | ✓ | ✗ |
| Ẩn cửa sổ app agent | ✓ | ✗ |
| Sao lưu theo lịch, `KhoiPhuc.cmd`, đồng bộ NAS | ✓ | ✗ |
| Giọng nói (Gemini), phím tắt mic | ✓ | phím tắt ✗, phần còn lại chưa kiểm |

Quyền macOS có thể cần: **Keychain** (lần đầu lưu khoá), **mạng đi ra** (Zalo, Telegram), **micro** (chỉ khi bật giọng nói).

## Cập nhật

Bot tự hỏi GitHub Releases của `update_repo` lúc khởi động và mỗi 6 giờ. Nó chỉ gọi `GET https://api.github.com/repos/<update_repo>/releases/latest`, không đăng nhập, không gửi thông tin gì của bạn. Mất mạng hay GitHub giới hạn lượt gọi thì im lặng, lần sau thử lại.

Có bản mới hơn bản đang chạy:

- HUD hiện nhãn **CÓ BẢN MỚI vX.Y.Z** cạnh dòng `DCB · <tên máy>`. Bấm vào để xem ghi chú phát hành, mở trang Release, hoặc **Ẩn** (bản đó không nhắc lại, bản sau vẫn báo).

  ![HUD: nhãn CÓ BẢN MỚI cạnh tên máy và khung ghi chú bản mới với nút Mở trang phát hành / Ẩn thông báo này (dữ liệu minh hoạ)](docs/images/hud-update.png)

- `update_notify_zalo = true`: bot nhắn Zalo cho chủ bot 1 lần cho mỗi bản mới (mặc định tắt).
- Bật / tắt trong app DCB: **Cài đặt bot → Hành vi bot → Cập nhật** (có nút **Kiểm ngay**), hoặc `agentbot config set update_check false`.

**Bot không tự tải, không tự cài.** Tự cập nhật như sau (thư mục `data/` và brain không bị đụng tới):

**Windows**

```powershell
cd <thư mục mã nguồn>
git pull
cargo build --release
# Thoát DCB: biểu tượng ở khay → "Thoát hẳn" (file đang chạy thì không chép đè được)
Copy-Item target\release\agentbot.exe, target\release\DCB.exe "$env:USERPROFILE\AgentBot" -Force
& "$env:USERPROFILE\AgentBot\agentbot.exe" start
```

**macOS**

```bash
cd <thư mục mã nguồn>
git pull
cargo build --release --bin agentbot
launchctl bootout gui/$(id -u)/vn.trolyzalo.agentbot 2>/dev/null; pkill -f "AgentBot/agentbot run"
cp target/release/agentbot ~/AgentBot/
launchctl bootstrap gui/$(id -u) ~/Library/LaunchAgents/vn.trolyzalo.agentbot.plist
```

**Kiểm tra:** `agentbot update check` in “Đã là bản mới nhất”. Đọc mục [Thay đổi](#thay-đổi) xem bản mới có bước nâng cấp riêng không. `git pull` báo xung đột: bạn đã sửa mã ở máy; `git stash` rồi pull lại, hoặc giữ thay đổi của mình và tự gộp.

## Phát triển

```bash
AGENTBOT_HOME="$(mktemp -d)" cargo test --lib     # không bao giờ test với thư mục dữ liệu thật
agentbot diag                                     # kiểm tra giao thức Zalo mà không đăng nhập
agentbot run --dry-run                            # chạy thử không cần Zalo; kèm `agentbot simulate --text "…"`
```

Bản đồ mã:

| Thư mục / file | Nội dung |
|---|---|
| `src/zalo/` | giao thức Zalo Web cá nhân (QR, mã hoá, websocket), viết lại bằng Rust theo zca-js |
| `src/daemon.rs` | nghe Zalo / Telegram, lọc người gửi, inbox / outbox, lịch hẹn, gọi Primary |
| `src/agents.rs` | phát hiện agent / CLI, gọi `agy`, `delegate` |
| `src/primary_cli.rs` | lệnh cho Primary: `wait`, `reply`, `ask`… |
| `src/brain.rs`, `persona.rs`, `memory_hooks.rs`, `kb.rs` | brain mẫu, tính cách, hook bộ nhớ, knowledge base |
| `src/restore.rs` | `primary-setup`, khôi phục môi trường (Windows) |
| `src/gui.rs`, `src/hud.rs`, `src/gui/` | app DCB (egui + WebView2), chỉ Windows |
| `src/os.rs`, `camera_stub.rs`, `winhide_stub.rs` | phần thay thế cho macOS / Linux |

Quy tắc:

- Phần chỉ chạy Windows tách bằng `#[cfg(windows)]`; thêm API Windows mới thì phải có nhánh `#[cfg(not(windows))]`. Module `os::portable` biên dịch trên mọi hệ điều hành để Windows cũng kiểm được kiểu.
- Đường dẫn: dùng `paths::root()`, `paths::data()`, `cfg.brain_dir`, `paths::cli_exe()`; ghép bằng `.join("a").join("b")`, không viết cứng ổ đĩa hay tên người dùng.
- Không đưa dữ liệu cá nhân vào repo (tên thật, uid Zalo, số điện thoại, email, serial thiết bị, token). Dữ liệu thử dùng tên giả.
- Thêm CLI mới làm Primary / trợ lý: thêm nhận diện trong `agents::detect`, cách gọi trong `agents.rs` (như `agy`), nhánh `cfg.primary` trong `daemon.rs` (`wake_primary`) và đoạn thiết lập trong `restore::primary_setup_text`.
- Port tiếp lên macOS: app HUD dùng egui (chạy được trên Mac) nhưng khung web dùng WebView2 và nhiều API Win32 → tách phần vẽ khỏi Win32, đổi khung web sang `wry` (WKWebView); sao lưu / khôi phục cần viết lại bằng `launchd` / `rsync`.

Build universal và ký cho macOS (chỉ khi phát hành cho người khác):

```bash
rustup target add aarch64-apple-darwin x86_64-apple-darwin
cargo build --release --bin agentbot --target aarch64-apple-darwin
cargo build --release --bin agentbot --target x86_64-apple-darwin
lipo -create -output agentbot target/aarch64-apple-darwin/release/agentbot target/x86_64-apple-darwin/release/agentbot
codesign --force --options runtime --timestamp --sign "Developer ID Application: TEN (TEAMID)" agentbot
ditto -c -k --keepParent agentbot agentbot.zip
xcrun notarytool submit agentbot.zip --apple-id <EMAIL> --team-id <TEAMID> --keychain-profile <PROFILE> --wait
```

Log: `<thư mục dữ liệu>/data/logs/` (`agentbot.log`, `zalo.log`, `security.log`).

## Thay đổi

### v0.0.5 (chưa phát hành)

- Khách tra cứu (người chủ bot cho phép hỏi bot để tra thông tin công khai trên mạng) giờ có thể **tag bot trong group** có mặt chủ bot. Bot trả lời ngay trong group, trích dẫn tin và tag người hỏi, giọng lễ phép.
- Dùng đúng luồng như khi khách nhắn riêng: chỉ tìm web, không đụng công cụ trên máy, chặn câu hỏi về chủ bot / máy / tài khoản, dùng chung số lượt mỗi ngày, ghi `guest.log` và `security.log`. Khách được gửi file thì file tải từ web được gửi vào group.
- Tag bot mà không kèm câu hỏi thì bot chỉ chào, không trừ lượt. Khách chỉ trả lời tin của bot mà không tag thì bot im lặng.
- Group không có chủ bot, khách đang tắt hoặc không phải khách: giữ hành vi cũ (từ chối như người lạ).
- Công tắc mới `guest_in_groups` (mặc định bật): app DCB → Cài đặt bot → Hành vi bot → Trong group, hoặc `agentbot config set guest_in_groups on|off`.
- Sửa lỗi (Windows): chạy DCB.exe ở thư mục không có `WebView2Loader.dll` làm Windows bật hộp lỗi đỏ "System Error … WebView2Loader.dll was not found" và không mở được DCB. Giờ DCB nạp file này lúc chạy (bản sửa `vendor/webview2-com-sys`); thiếu file thì DCB vẫn chạy bình thường, chỉ ghi vào nhật ký là khung trình duyệt không mở được. DCB cũng tắt mọi hộp lỗi hệ thống của Windows (lỗi ghi vào nhật ký thay vì bật lên màn hình).
- Toolchain msvc cũng phải chép `WebView2Loader.dll` cạnh DCB.exe (bước 4), giống gnu.
- Phiên bản crate: 0.0.5.

### v0.0.4 (2026-12-16)

- Sửa lỗi (có từ v0.0.1, Windows): HUD không tự mở lại sau khi khởi động nếu phía trước đang có một cửa sổ **phóng to** (maximize) trên màn hình không có thanh tác vụ. Cửa sổ phóng to từng bị coi là game toàn màn hình; giờ chỉ game / app toàn màn hình thật mới làm HUD chờ.
- Sửa lỗi (có từ v0.0.1, Windows, nhiều màn hình): bấm mở DCB khi cửa sổ đang ẩn thì HUD hiện ở góc màn hình chính với kích thước của màn khác, không về màn đã dùng lần trước và ghi đè vị trí đã lưu. Giờ HUD mở đúng màn đã lưu (không có thì màn hình chính), phủ kín đúng màn đó.
- Phiên bản crate: 0.0.4.

### v0.0.3 (2026-12-16)

- Kiểm bản mới trên GitHub Releases lúc khởi động và mỗi 6 giờ (chỉ đọc trang công khai, không đăng nhập, không gửi dữ liệu người dùng; lỗi mạng / giới hạn lượt gọi thì im lặng).
- Có bản mới: HUD hiện nhãn **CÓ BẢN MỚI** cạnh tên máy; bấm vào xem ghi chú, mở trang Release hoặc ẩn thông báo của bản đó.
- Cấu hình `update_check` (bật), `update_repo`, `update_notify_zalo` (tắt; bật thì nhắn Zalo chủ bot 1 lần mỗi bản). Ô **Cập nhật** trong Cài đặt bot → Hành vi bot, có nút **Kiểm ngay**. Lệnh `agentbot update check`.
- Không tự tải, không tự cài: xem mục [Cập nhật](#cập-nhật). Phiên bản crate: 0.0.3.
- Sửa lỗi (có từ v0.0.1, Windows): khởi động DCB lúc đang có game / app toàn màn hình thì HUD chờ game thoát mới mở lại; nếu trong lúc chờ người dùng tự mở DCB (khay, lối tắt) thì cửa sổ hiện ra đen xì, không vẽ gì. Giờ mở HUD ngay.

### v0.0.2 (2026-12-16)

- Thời tiết trên HUD theo cấu hình: `weather_city`, `weather_lat`, `weather_lon`, `weather_units`. Tìm toạ độ theo tên thành phố bằng `agentbot config set weather_city "<tên>"` hoặc ô **Thời tiết trên HUD** (Cài đặt bot → Hành vi bot).
- Mặc định không chọn thành phố: HUD ghi “chưa chọn thành phố” và không gọi mạng. Múi giờ thời tiết theo toạ độ; đơn vị °C/km/h hoặc °F/mph.
- Ngôn ngữ giọng nói Gemini theo cấu hình `voice_language` (mặc định `vi-VN`).
- Bỏ tên thành phố viết cứng khỏi mã nguồn. Phiên bản crate: 0.0.2.
- **Nâng cấp từ v0.0.1:** HUD không còn tự hiện thời tiết Hà Nội. Muốn giữ như cũ: `agentbot config set weather_city "Hà Nội"`.

### v0.0.1 (2026-12-16)

- Bản công khai đầu tiên: Zalo cá nhân qua mã QR (chỉ nick chính ra lệnh), Telegram dự phòng.
- Primary là agent người dùng chọn (Claude Desktop hoặc Antigravity); giao việc Antigravity qua `delegate`.
- Brain Markdown dùng chung, hook chống quên khi compact.
- App DCB cho Windows (HUD, khay hệ thống); lõi `agentbot` cho macOS (chưa kiểm trên Mac thật).
- Lệnh `agentbot agents`, `agentbot primary-setup`; hướng dẫn cài đặt từ đầu trong README; ảnh minh hoạ; giấy phép MIT.

## Giấy phép

**License: MIT**: xem [LICENSE](LICENSE). Mã và ý tưởng của bên thứ ba: xem [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md).

---

## English summary

**Trợ Lý Zalo - Multi CLI** is a personal assistant you command through your **Zalo** account (Telegram as a fallback). It is written in Rust and runs on your own machine.

- A small daemon logs into a personal Zalo account via QR code (unofficial Zalo Web protocol, ported from zca-js). Only the paired owner account can give orders.
- The bot never signs in to any AI service itself. It uses the agent apps / CLIs already signed in on your machine. You pick one as **Primary**: **Claude Desktop** (full Primary, waits on `agentbot wait` at zero token cost) or **Antigravity** (`agy`, read-only Primary, also used as researcher / quick helper and as stand-in while Primary sleeps). Codex CLI is detected but not wired in yet; Gemini CLI, Claude Code, Codex etc. can act as the *installing agent* that follows this README.
- All agents share a Markdown **brain** (ideally on a NAS). Compaction hooks save transcripts and reload a compact memory afterwards.
- Windows has the full tray / HUD app (`DCB.exe`). On macOS the core CLI and daemon (`agentbot`) compile with portable fallbacks (Keychain, Trash, `df`, `afplay`) but **have not been tested on a real Mac yet**.
- Setup: follow [Cài đặt từ đầu](#cài-đặt-từ-đầu-cho-người-và-cho-ai-agent) step by step. Steps marked 🛑 must be done by the human (passwords, codes, QR scans, tokens); an installing agent must stop and wait there.
- Automating a personal Zalo account may break Zalo's terms of service; use a dedicated phone number at your own risk.
- v0.0.2: weather city / units and voice language are configurable (`weather_city`, `weather_units`, `voice_language`); nothing region-specific is hard-coded. See *Cấu hình theo vùng* and *Thay đổi*.
- v0.0.3 update check: on start and every 6 h the bot asks GitHub Releases (`GET /repos/<update_repo>/releases/latest`, no login, no user data) and shows a **CÓ BẢN MỚI** badge on the HUD. It never downloads or installs anything; update with `git pull` + rebuild (see *Cập nhật*). `agentbot update check` prints the result.
- v0.0.5 (unreleased) lets an allowed guest tag the bot in a group the owner is in; the bot answers in the group through the same web-search-only guest flow (shared daily quota, same blocks and logs). Switch: `guest_in_groups` (on by default). It also loads `WebView2Loader.dll` at run time (vendored `webview2-com-sys`), so a missing DLL no longer makes Windows show a "System Error" dialog; copy the DLL next to DCB.exe on every toolchain.
- v0.0.4 fixes two Windows HUD bugs: a maximized window no longer counts as a fullscreen game (the HUD now reopens after start), and opening DCB from the tray puts the HUD on the monitor it was last on, sized to that monitor.
- License: MIT (see [LICENSE](LICENSE)).
