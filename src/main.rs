//! AgentBot — tro ly ca nhan qua Zalo. Daemon Rust nhe, dieu phoi Claude Desktop / Antigravity da dang nhap san.

use agentbot::{agents, brain, config, daemon, groups, inbox, memory_hooks, paths, persona, primary_cli, scheduler, state, zalo};

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use agentbot::os::CommandExt;

#[derive(Parser)]
#[command(name = "agentbot", version, about = "AgentBot: trợ lý qua Zalo, điều phối Claude Desktop / Antigravity")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum BusyCmd {
    /// Bật (hoặc đổi giờ kết thúc). Không --until: tối đa 8 tiếng rồi tự tắt và báo anh
    On {
        /// Giờ kết thúc: 21:30 | 2h | 90m | "2026-12-15 21:30" (tối đa 24 tiếng)
        #[arg(long)]
        until: Option<String>,
        /// Id tin lệnh của anh
        #[arg(long)]
        because: String,
    },
    /// Tắt và báo anh danh sách người đã được trả lời thay
    Off {
        #[arg(long)]
        because: String,
    },
    /// Đang bận không, tới mấy giờ, đã trả lời ai
    Status,
}

#[derive(Subcommand)]
enum SentryCmd {
    /// Bật canh phòng bằng webcam (15 giây sau mới bắt đầu canh)
    On {
        /// Kêu còi trên loa máy khi có chuyển động
        #[arg(long)]
        siren: bool,
        /// Id tin lệnh của anh
        #[arg(long)]
        because: String,
    },
    /// Tắt canh phòng
    Off {
        #[arg(long)]
        because: String,
    },
    /// Tắt ngay giọng cảnh báo đang đọc qua loa (canh phòng vẫn bật)
    Silence,
    /// Tạo sẵn / kiểm tra file giọng cảnh báo (không phát ra loa)
    VoiceCheck,
    /// Đang canh không, bao nhiêu lần báo
    Status,
    /// (kiểm tra) chụp thử 1 ảnh + clip ngắn, không gửi đi đâu
    #[command(hide = true)]
    Test {
        #[arg(long)]
        out: std::path::PathBuf,
        #[arg(long, default_value_t = 3)]
        secs: u64,
    },
}

#[derive(Subcommand)]
enum ContactsCmd {
    /// Tìm người liên hệ theo tên / số / email
    Find { query: String },
    /// Xem tên + ngày sinh (id people/c… hoặc tên)
    Show { who: String },
    /// Chỉ xoá NGÀY SINH của 1 người liên hệ (không xoá người liên hệ); cần --because <id tin anh>
    ClearBirthday {
        who: String,
        #[arg(long)]
        because: String,
    },
}

#[derive(Subcommand)]
enum GwebCmd {
    /// Mở 1 trang https://…google.com trong khung ẩn (đợi tải xong)
    Open { url: String },
    /// Đọc chữ của trang đang mở (hoặc của phần tử khớp --sel)
    Text {
        #[arg(long)]
        sel: Option<String>,
        #[arg(long, default_value_t = 15000)]
        max: usize,
    },
    /// Liệt kê phần tử khớp bộ chọn CSS (lọc theo chữ / aria-label bằng --text)
    Find {
        sel: String,
        #[arg(long)]
        text: Option<String>,
        /// khớp đúng nhãn aria-label
        #[arg(long)]
        aria: Option<String>,
        /// trả thêm giá trị các thuộc tính này (lặp lại được)
        #[arg(long = "attr")]
        attrs: Vec<String>,
        #[arg(long, default_value_t = 40)]
        max: usize,
    },
    /// Bấm 1 phần tử (thay đổi: cần --because <id tin anh>)
    Click {
        sel: String,
        #[arg(long)]
        text: Option<String>,
        /// khớp đúng nhãn aria-label
        #[arg(long)]
        aria: Option<String>,
        #[arg(long)]
        nth: Option<usize>,
        #[arg(long)]
        because: String,
    },
    /// Điền chữ vào 1 ô (không bao giờ ô mật khẩu / thẻ; cần --because)
    Fill {
        sel: String,
        value: String,
        #[arg(long)]
        nth: Option<usize>,
        #[arg(long)]
        because: String,
    },
    /// Xoá trống 1 ô (cần --because)
    Clear {
        sel: String,
        #[arg(long)]
        text: Option<String>,
        #[arg(long)]
        nth: Option<usize>,
        #[arg(long)]
        because: String,
    },
    /// Bấm phím trên phần tử đang chọn: Enter / Escape / Tab / Backspace / Delete / ArrowUp / ArrowDown (cần --because)
    Key {
        key: String,
        #[arg(long)]
        because: String,
    },
    /// Tình trạng khung: địa chỉ, tiêu đề
    State,
}

#[derive(Subcommand)]
enum EzvizCmd {
    /// Danh sách camera Ezviz (tên, online, đang canh, mã hoá ảnh)
    List,
    /// Chụp nhanh 1 ảnh từ cam (theo tên hoặc serial), in ra đường dẫn ảnh
    Snap {
        cam: String,
        /// góc xem (kênh) của cam 2 mắt: 1 hoặc 2
        #[arg(long, default_value_t = 1)]
        channel: u32,
    },
    /// Báo động gần đây của 1 cam (hoặc mọi cam)
    Alarms {
        #[arg(long)]
        cam: Option<String>,
        #[arg(long, default_value_t = 5)]
        limit: u32,
        /// tải luôn ảnh báo động về máy
        #[arg(long)]
        images: bool,
    },
    /// Tình trạng đăng nhập Ezviz
    Status,
}

#[derive(Subcommand)]
enum Cmd {
    /// Chạy daemon ở cửa sổ hiện tại
    Run {
        /// Không kết nối Zalo; tin thử qua `simulate`, tin gửi đi ghi vào data\logs\dryrun-sent.log
        #[arg(long)]
        dry_run: bool,
    },
    /// Chạy AgentBot ngầm (app ở khay hệ thống)
    Start {
        #[arg(long)]
        dry_run: bool,
    },
    /// Mở app AgentBot (cửa sổ thiết lập; tự chạy nếu chưa chạy)
    Setup,
    /// Tạo mã ghép 6 số cho nick chính (giống nút trong app)
    Pair,
    /// [Primary] Chờ tin kế tiếp của anh (chạy nền), in 1 dòng JSON rồi thoát
    Wait {
        #[arg(long, default_value_t = 0)]
        timeout: u64,
    },
    /// [Primary] Trả lời anh
    Reply {
        #[arg(long, default_value = "")]
        to: String,
        #[arg(long, allow_hyphen_values = true)]
        text: String,
        /// trich dan tin cua anh (--to) trong cau tra loi
        #[arg(long)]
        quote: bool,
        /// Tag that thanh vien group (uid hoac ten, lap duoc); chi khi anh ra lenh. Co --mention thi khong tu tag anh.
        #[arg(long)]
        mention: Vec<String>,
    },
    /// [Primary] Thả reaction vào tin của anh: heart, like, haha, wow, cry, angry, ok, thanks, rose, pray, dislike
    React {
        #[arg(long)]
        to: String,
        #[arg(long)]
        icon: String,
    },
    /// [Primary] Thả reaction vào tin riêng người khác nhắn cho bot (chỉ theo lệnh anh)
    ReactTo {
        /// tên hoặc uid người nhắn
        #[arg(long)]
        to: String,
        /// id tin của họ (xem `zalo chat`); bỏ trống = tin mới nhất
        #[arg(long, default_value = "")]
        msg: String,
        #[arg(long)]
        icon: String,
        /// id tin lệnh của anh
        #[arg(long)]
        because: String,
    },
    /// [Primary] Gửi sticker cho anh (tìm theo từ khoá)
    Sticker {
        #[arg(long, default_value = "")]
        to: String,
        #[arg(long)]
        keyword: String,
    },
    /// Việc có trạng thái (memory/tasks.jsonl trên NAS)
    Task {
        #[command(subcommand)]
        cmd: TaskCmd,
    },
    /// Knowledge Base (brain/knowledge): mục lục, thêm (chờ duyệt / anh dạy), duyệt, bỏ
    Kb {
        #[command(subcommand)]
        cmd: KbCmd,
    },
    /// Ghi nhớ dài hạn (vùng tin cậy ghi-nho.md) — chỉ từ tin của anh
    Note {
        /// id tin Zalo của anh dặn nhớ
        #[arg(long)]
        because: String,
        #[arg(long, allow_hyphen_values = true)]
        text: String,
    },
    /// Sinh lại memory/INDEX.md và in ra
    MemIndex,
    /// Kiểm tra môi trường (cài lại Windows / chuyển máy); --install: cài những gì còn thiếu
    Restore {
        #[arg(long)]
        install: bool,
    },
    /// Sao lưu bộ cài đặt (exe, cấu hình, công cụ) lên NAS; --full: kèm công cụ lớn (Node 24 + n8n, Android)
    Backup {
        #[arg(long)]
        full: bool,
    },
    /// Sao lưu ĐẦY ĐỦ trước khi cài lại Windows (hỏi mật khẩu két): bộ cài + công cụ lớn + két bí mật + đồng bộ
    Prewipe,
    /// Sao lưu theo lịch (tab "Sao lưu" trong app DCB): xem danh sách / chạy ngay 1 bản
    BackupJob {
        #[command(subcommand)]
        cmd: BackupCmd,
    },
    /// Kênh dự phòng Telegram (token nhập tại máy, ghép bằng mã 6 số)
    Telegram {
        #[command(subcommand)]
        cmd: TelegramCmd,
    },
    /// Két bí mật (phiên Zalo, khoá, n8n, token MCP) mã hoá bằng mật khẩu anh giữ
    Vault {
        #[command(subcommand)]
        cmd: VaultCmd,
    },
    /// [Primary] Trả lời anh bằng giọng nói (tin thoại Zalo); lỗi thì DCB tự gửi chữ thay
    ReplyVoice {
        #[arg(long, default_value = "")]
        to: String,
        #[arg(long, allow_hyphen_values = true)]
        text: String,
    },
    /// [Primary] Hiện "đang soạn tin" trong cuộc trò chuyện của tin anh (DCB tự tắt khi em gửi trả lời)
    Typing {
        /// id tin anh (m... hoặc tin anh tag trong group); trống = chat riêng với anh
        #[arg(long, default_value = "")]
        to: String,
        /// số giây giữ trạng thái (mặc định 120); 0 = tắt
        #[arg(long, default_value_t = 120)]
        secs: u64,
    },
    /// [Primary] Thu hồi tin bot đã gửi anh (chat 1-1) theo tên file outbox\sent; ghi security.log
    Unsend {
        /// tên file trong data\outbox\sent (có hoặc không có .json), nhiều file cách nhau dấu cách
        #[arg(long, num_args = 1.., required = true)]
        sent: Vec<String>,
        /// id tin lệnh của anh — bắt buộc khi thu hồi tin send-to (gửi người khác / group)
        #[arg(long, default_value = "")]
        because: String,
    },
    /// Chỉnh ảnh bằng Gemini web trong khung ẩn của DCB (1 vòng). In đường dẫn ảnh kết quả ở dòng đầu.
    GeminiImage {
        /// Mã việc (thư mục files\anh-tam\<job>); bỏ trống = tạo mới theo giờ
        #[arg(long, default_value = "")]
        job: String,
        /// Ảnh đầu vào (lặp lại được)
        #[arg(long = "image")]
        images: Vec<std::path::PathBuf>,
        /// Yêu cầu bằng tiếng Anh cho Gemini
        #[arg(long, default_value = "")]
        prompt: String,
        /// Sửa tiếp trên cùng cuộc Gemini của việc này
        #[arg(long = "continue")]
        cont: bool,
        /// Tự kiểm tra (đổi hình tròn đỏ thành xanh)
        #[arg(long)]
        selftest: bool,
    },
    /// Chấm ảnh kết quả so với ảnh gốc bằng Antigravity (in JSON: dat, diem, loi, sua_tiep, mo_ta)
    ImageJudge {
        #[arg(long)]
        job: String,
        /// Ảnh gốc (lặp lại được; bỏ trống nếu ảnh tạo mới)
        #[arg(long = "original")]
        originals: Vec<std::path::PathBuf>,
        #[arg(long)]
        result: std::path::PathBuf,
        /// Yêu cầu của anh (tiếng Việt, nguyên văn)
        #[arg(long)]
        request: String,
    },
    /// Chỉnh ảnh tự động: Gemini sửa → Antigravity chấm → sửa tiếp, tối đa 3 vòng; in ảnh tốt nhất
    ImageEdit {
        /// Mã việc; bỏ trống = tạo mới theo giờ
        #[arg(long, default_value = "")]
        job: String,
        #[arg(long = "image")]
        images: Vec<std::path::PathBuf>,
        /// Yêu cầu của anh (tiếng Việt, nguyên văn) — dùng để chấm
        #[arg(long)]
        request: String,
        /// Prompt tiếng Anh cho Gemini
        #[arg(long)]
        prompt: String,
        #[arg(long, default_value_t = 3)]
        rounds: usize,
    },
    /// Cửa sổ xem riêng trên máy: cams = cam Ezviz (ảnh tự làm mới 30 giây), sentry = webcam canh phòng trực tiếp.
    /// Mở không lấy focus và KHÔNG mở khi máy đang chạy app toàn màn hình (game)
    View {
        /// open | close
        action: String,
        /// cams | sentry
        kind: String,
    },
    /// Danh bạ Google (qua khung Google đã đăng nhập của DCB)
    Contacts {
        #[command(subcommand)]
        cmd: ContactsCmd,
    },
    /// Việc Google trên web qua phiên ĐÃ ĐĂNG NHẬP của DCB (khung ẩn): chỉ *.google.com, không bao giờ trang đăng nhập / tài khoản / thanh toán
    Gweb {
        #[command(subcommand)]
        cmd: GwebCmd,
    },
    /// (phiên dev) lệnh thử trong khung Gemini ẩn — chỉ khi DCB chạy với DCB_MAIL_DEV=1
    #[command(hide = true)]
    GemDev {
        #[arg(num_args = 1.., allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Camera Ezviz (tài khoản anh nhập trên app DCB, trang Camera)
    Ezviz {
        #[command(subcommand)]
        cmd: EzvizCmd,
    },
    /// Canh phòng bằng webcam (Sentry)
    Sentry {
        #[command(subcommand)]
        cmd: SentryCmd,
    },
    /// Chế độ bận: bot trả lời thay trên Facebook cá nhân bằng mẫu anh đã duyệt (1-1, mỗi người 1 lần, ≤10 người/giờ)
    Busy {
        #[command(subcommand)]
        cmd: BusyCmd,
    },
    /// Messenger: anh đã chọn đồng bộ chưa, đã đồng bộ chưa, trang hiện tại của khung Facebook (chỉ đếm, không đọc tin)
    Messenger {
        /// (phiên dev) lệnh thử trong khung Facebook — chỉ khi DCB chạy với DCB_MAIL_DEV=1
        #[arg(long, hide = true, num_args = 1..)]
        dev: Vec<String>,
    },
    /// Gmail của anh (qua khung Gmail ẩn của DCB, anh đã đăng nhập cho bot): xem danh sách, đọc thư
    Mail {
        #[command(subcommand)]
        cmd: MailCmd,
    },
    /// Kiểm bản mới trên GitHub Releases (không tự tải, không tự cài)
    Update {
        #[command(subcommand)]
        cmd: UpdateCmd,
    },
    /// Giọng nói: xem trạng thái, cài, chọn giọng, thử
    Voice {
        #[command(subcommand)]
        cmd: VoiceCmd,
    },
    /// [Primary] Gửi file (pdf, xlsx, docx, zip…) cho anh; --text gửi kèm 1 tin chữ
    SendFile {
        #[arg(long, default_value = "")]
        to: String,
        #[arg(long)]
        path: String,
        #[arg(long, default_value = "", allow_hyphen_values = true)]
        text: String,
    },
    /// [Primary] Gửi ảnh (jpg/png/webp) cho anh, kèm chú thích
    SendImage {
        #[arg(long, default_value = "")]
        to: String,
        #[arg(long)]
        path: String,
        #[arg(long, default_value = "", allow_hyphen_values = true)]
        text: String,
    },
    /// [Primary] Gửi tin cho 1 người trong danh bạ nick bot, CHỈ khi anh ra lệnh (id tin của anh ở --because)
    SendTo {
        #[arg(long, allow_hyphen_values = true)]
        to: String,
        #[arg(long)]
        because: String,
        #[arg(long, allow_hyphen_values = true)]
        text: String,
        /// gửi bằng tin thoại (đọc giọng Gemini như reply-voice); lỗi thì DCB gửi chữ thay
        #[arg(long)]
        voice: bool,
        /// --to là group (tên hoặc id) trong các group anh đã cho bot đọc, không phải người trong danh bạ
        #[arg(long)]
        group: bool,
    },
    /// [Primary] Hỏi anh dạng đánh số
    Ask {
        #[arg(long, default_value = "")]
        to: String,
        #[arg(long, default_value = "Anh chọn phương án nào")]
        text: String,
        #[arg(long = "option", required = true)]
        options: Vec<String>,
    },
    /// Tình trạng
    Status {
        /// Chỉ in trạng thái Primary: armed | busy | asleep
        #[arg(long)]
        primary: bool,
    },
    /// Hẹn giờ / báo thức
    Schedule {
        #[command(subcommand)]
        cmd: SchedCmd,
    },
    /// [Primary] Nhắc dai: hẹn giờ tag người trong group, gửi lại tới khi họ trả lời
    Nag {
        #[command(subcommand)]
        cmd: NagCmd,
    },
    /// [Primary] Giao việc cho agent Antigravity (researcher | quick); prompt luôn kèm brain
    Delegate {
        #[arg(long)]
        agent: String,
        #[arg(long)]
        prompt: Option<String>,
        #[arg(long)]
        prompt_file: Option<std::path::PathBuf>,
    },
    /// [Primary] Ghi nhật ký giao việc (vd việc giao cho phiên Claude developer)
    Joblog {
        #[arg(long)]
        agent: String,
        #[arg(long)]
        prompt: String,
        #[arg(long, default_value = "")]
        result: String,
        #[arg(long, default_value = "Primary")]
        source: String,
    },
    /// [Primary] In tin của 1 group (dạng trích dẫn) để tóm tắt
    GroupMessages {
        /// Tên (một phần), số thứ tự trong danh sách, hoặc ID group
        #[arg(long)]
        group: String,
        /// vd "2026-12-14 08:00" (mặc định: 24 giờ qua)
        #[arg(long)]
        since: Option<String>,
        #[arg(long)]
        until: Option<String>,
        #[arg(long, default_value_t = 500)]
        limit: usize,
    },
    /// Xem / đặt cấu hình
    Config {
        #[command(subcommand)]
        cmd: CfgCmd,
    },
    /// Khách tra cứu: người anh cho phép nhắn riêng để tra cứu / lấy tài liệu online (không đụng máy, NAS, tài khoản)
    Guest {
        #[command(subcommand)]
        cmd: GuestCmd,
    },
    /// [Thử nghiệm] Xem câu Gemini viết để đáp người lạ trong group (chỉ in ra, không gửi)
    Retort {
        /// polite | rude
        #[arg(long, default_value = "rude")]
        kind: String,
        #[arg(long, default_value = "Người lạ")]
        name: String,
        #[arg(long)]
        text: String,
        #[arg(long, default_value_t = 1)]
        round: u32,
        /// chỉ liệt kê model sẽ dùng
        #[arg(long)]
        models: bool,
    },
    /// [Thử nghiệm] Giả lập 1 tin Zalo tới daemon đang chạy --dry-run
    Simulate {
        #[arg(long)]
        text: String,
        #[arg(long, default_value = "")]
        from_uid: String,
        #[arg(long, default_value = "Anh")]
        name: String,
        #[arg(long)]
        group: Option<String>,
        /// gia lap tag bot o dau tin (chi trong --dry-run)
        #[arg(long)]
        tag_bot: bool,
    },
    /// Đăng nhập Zalo bằng QR ngay trong cửa sổ lệnh
    Login,
    /// Liệt kê app/CLI agent tìm thấy trên máy (đã cài, đã đăng nhập) và Primary đang chọn
    Agents,
    /// Dựng cấu hình Primary trong thư mục app (brain mẫu, CLAUDE.md, hook bộ nhớ) và in đoạn thiết lập phiên Primary
    PrimarySetup,
    /// [Primary] Xem Zalo của nick bot (chỉ đọc): danh bạ, group, thông tin người/group
    Zalo {
        #[command(subcommand)]
        cmd: ZaloCmd,
    },
    /// Tên và tính cách bot (lưu ở brain/PERSONA.md trên NAS)
    Persona {
        #[command(subcommand)]
        cmd: PersonaCmd,
    },
    /// [Claude Code hook] pre-compact | post-compact | session-start: lưu/nạp bộ nhớ trên NAS
    Hook { event: String },
    /// Kiểm tra giao thức Zalo (không cần đăng nhập): API version, tạo mã QR thử
    Diag,
}

#[derive(Subcommand)]
enum GuestCmd {
    /// Danh sách khách
    List,
    /// Thêm khách (theo tin lệnh của anh). Mặc định chưa bật: thêm --on để bật luôn
    Add {
        uid: String,
        #[arg(long)]
        name: String,
        /// số câu hỏi tối đa mỗi ngày
        #[arg(long, default_value_t = agentbot::guest::DEFAULT_LIMIT)]
        limit: u32,
        /// không cho gửi file tải từ web (chỉ trả lời chữ)
        #[arg(long)]
        no_files: bool,
        #[arg(long)]
        on: bool,
        #[arg(long)]
        because: String,
    },
    /// Bật khách (theo tin lệnh của anh)
    On {
        uid: String,
        #[arg(long)]
        because: String,
    },
    /// Tắt khách ngay (không cần tin lệnh)
    Off { uid: String },
    /// Xoá khách khỏi danh sách (theo tin lệnh của anh)
    Remove {
        uid: String,
        #[arg(long)]
        because: String,
    },
    /// [Thử nghiệm] Xem bot sẽ trả lời khách thế nào (chỉ in ra, không gửi, không trừ lượt)
    Ask {
        #[arg(long, default_value = "Khách thử")]
        name: String,
        #[arg(long)]
        text: String,
        /// thử tải file nếu câu trả lời có link file
        #[arg(long)]
        download: bool,
    },
}

#[derive(Subcommand)]
enum NagCmd {
    /// Tạo lịch nhắc dai (chỉ theo tin lệnh của anh)
    Add {
        /// id hoặc tên group (trong danh sách group anh cho bot vào)
        #[arg(long)]
        group: String,
        /// uid hoặc tên người cần tag (lặp lại được)
        #[arg(long = "mention", required = true)]
        mentions: Vec<String>,
        #[arg(long)]
        text: String,
        /// giờ bắt đầu, vd "2026-12-16 08:00"
        #[arg(long)]
        at: String,
        /// gửi lại mỗi N giây (ít nhất 60)
        #[arg(long, default_value_t = 300)]
        every: u64,
        /// dừng sau N phút nếu chưa ai trả lời
        #[arg(long, default_value_t = 120)]
        max_minutes: u64,
        /// kèm tin thoại (giọng Gemini đọc nội dung) sau mỗi tin chữ
        #[arg(long)]
        voice: bool,
        #[arg(long)]
        because: String,
    },
    /// Các lịch nhắc dai
    List {
        /// cả lịch đã dừng
        #[arg(long)]
        all: bool,
    },
    /// Huỷ 1 lịch
    Cancel { id: String },
    /// Sửa lịch: bật/tắt tin thoại kèm mỗi lần nhắc (đọc sẵn giọng ngay)
    Set {
        id: String,
        #[arg(long)]
        voice: bool,
        #[arg(long)]
        no_voice: bool,
    },
}

#[derive(Subcommand)]
enum SchedCmd {
    Add {
        #[arg(long)]
        at: String,
        #[arg(long)]
        title: String,
        #[arg(long)]
        alarm: bool,
        #[arg(long)]
        daily: bool,
        /// lặp hằng tuần (cùng thứ, cùng giờ với --at)
        #[arg(long)]
        weekly: bool,
        /// báo thức: nhắn lại mỗi N giây (đều) tới khi anh trả lời (mặc định: 1 phút × 10 phút rồi 3 phút)
        #[arg(long)]
        every: Option<u64>,
        /// báo thức: dừng sau N phút nếu anh chưa trả lời (mặc định alarm_max_minutes)
        #[arg(long)]
        max_minutes: Option<u64>,
    },
    /// Sửa lịch đã có (không tạo lại nhắc Zalo trên điện thoại)
    Set {
        id: String,
        #[arg(long)]
        title: Option<String>,
        #[arg(long)]
        daily: Option<bool>,
        #[arg(long)]
        weekly: Option<bool>,
        /// 0 = về mặc định
        #[arg(long)]
        every: Option<u64>,
        /// 0 = về mặc định
        #[arg(long)]
        max_minutes: Option<u64>,
    },
    List,
    Cancel { id: String },
}

#[derive(Subcommand)]
enum BackupCmd {
    /// Danh sách bản sao lưu, lịch, lần chạy gần nhất
    List,
    /// Chạy ngay 1 bản (id hoặc tên)
    Run { which: String },
    /// Thêm bản sao lưu Brain + app + két lên Google Drive qua Antigravity (nén .7z có mật khẩu, chạy tay)
    AddGdrive {
        #[arg(long, default_value = "Brain app len Drive")]
        name: String,
        /// thư mục trên Drive (chữ, số, - _ .)
        #[arg(long, default_value = "DCB-SaoLuu")]
        folder: String,
        /// giữ N bản gần nhất trên Drive (bản cũ vào thùng rác Drive)
        #[arg(long, default_value_t = 1)]
        keep: u32,
    },
}

#[derive(Subcommand)]
enum TelegramCmd {
    /// Nhập token bot (BotFather) — gõ ẩn, lưu mã hoá DPAPI, không hiện trên màn hình/log
    Token,
    /// Tạo mã ghép 6 số: nhắn "/start <mã>" cho bot trên Telegram
    Pair,
    /// Tình trạng: token, bot, tài khoản đã ghép
    Status,
    /// Bỏ ghép tài khoản Telegram của anh
    Unpair,
    /// Xoá token (ngắt Telegram)
    ClearToken,
}

#[derive(Subcommand)]
enum VaultCmd {
    /// Tạo két (hỏi mật khẩu 2 lần)
    Export {
        #[arg(long)]
        file: Option<String>,
    },
    /// Mở két, ghi lại phiên Zalo/khoá/n8n/MCP (không ghi đè file đang có trừ khi --force)
    Import {
        #[arg(long)]
        file: Option<String>,
        #[arg(long)]
        force: bool,
    },
}

#[derive(Subcommand)]
enum ZaloCmd {
    /// Danh bạ (bạn bè) của nick bot; lọc theo tên nếu có
    Contacts { filter: Option<String> },
    /// Mọi group nick bot đang ở (tên, số thành viên, id)
    Groups,
    /// Thông tin 1 người (uid hoặc tên trong danh bạ)
    User { who: String },
    /// Thông tin 1 group (id hoặc tên)
    Group { which: String },
    /// Chuyển 1 tin thoại Zalo (link file âm thanh) thành chữ bằng tính năng của Zalo
    V2t { url: String },
    /// Hồ sơ Zalo của nick bot (tên, ngày sinh, giới tính)
    Me,
    /// Liệt kê "Nhắc hẹn" native của Zalo trong chat riêng với anh
    Reminders,
    /// Xoá "Nhắc hẹn" native theo id (lấy từ `zalo reminders`), cách nhau dấu phẩy; ghi security.log
    ReminderRm { ids: String },
    /// Đổi tên hiển thị Zalo của nick bot (cần id tin anh ra lệnh); ghi security.log
    SetName {
        #[arg(long, allow_hyphen_values = true)]
        name: String,
        #[arg(long)]
        because: String,
    },
    /// Xin Zalo gửi lại thêm tin riêng cũ (để tìm mã tin cần thu hồi); last_id = mốc phân trang
    History { #[arg(default_value = "")] last_id: String },
    /// Thử tải 1 file .m4a lên như tin thoại (không gửi tin, chỉ kiểm tra)
    VoiceUpload { path: String },
    /// Ai đã nhắn riêng cho nick bot (chỉ đọc; bot không trả lời họ)
    Inbox {
        #[arg(long, default_value_t = 7)]
        days: i64,
    },
    /// Đọc tin riêng 1 người đã nhắn cho nick bot (tên hoặc uid)
    Chat {
        who: String,
        #[arg(long, default_value_t = 7)]
        days: i64,
        #[arg(long, default_value_t = 50)]
        limit: usize,
    },
}

#[derive(clap::Args)]
struct MailTargets {
    /// mã thư (trong ngoặc vuông của `mail list`), nhiều mã cách nhau dấu cách
    #[arg(required = true, num_args = 1..=200)]
    ids: Vec<String>,
    /// id tin lệnh của anh (bắt buộc)
    #[arg(long)]
    because: String,
    /// trên 20 thư: id tin anh xác nhận đúng số lượng
    #[arg(long, default_value = "")]
    confirmed_by: String,
}

fn mail_act(what: &str, label: &str, t: &MailTargets) -> anyhow::Result<()> {
    primary_cli::owner_order(&t.because)?;
    let mut ids: Vec<String> = vec![];
    for i in &t.ids {
        let i = i.trim().trim_matches(['[', ']']).to_string();
        if !i.is_empty() && !ids.contains(&i) {
            ids.push(i);
        }
    }
    let n = ids.len();
    if n > agentbot::mailbox::BULK {
        let c = primary_cli::owner_order(&t.confirmed_by).map_err(|_| anyhow::anyhow!("{n} thư (trên {}) cần --confirmed-by <id tin anh xác nhận đúng số {n}>", agentbot::mailbox::BULK))?;
        if !agentbot::mailbox::confirms_count(&c.text, n) {
            anyhow::bail!("tin {} của anh không ghi đúng số {n} thư", t.confirmed_by);
        }
    }
    let (mut ok, mut bad) = (0, 0);
    for id in &ids {
        let arg = serde_json::json!({"id": id, "do": what, "label": label, "because": t.because, "n": n, "confirmed_by": t.confirmed_by}).to_string();
        let out = agentbot::zrpc::call("mail-act", &arg).unwrap_or_else(|e| format!("Lỗi: {e:#}\n"));
        if out.starts_with("Lỗi") {
            bad += 1;
            println!("✗ {id}: {}", out.trim_start_matches("Lỗi: ").trim_end());
        } else {
            ok += 1;
            print!("{out}");
        }
    }
    println!("Xong: {ok} thư được, {bad} thư lỗi.");
    if bad > 0 {
        std::process::exit(1);
    }
    Ok(())
}

#[derive(Subcommand)]
enum MailCmd {
    /// Danh sách thư (mặc định: Hộp thư đến). Nội dung in ra bọc là dữ liệu không tin cậy.
    List {
        /// chỉ thư chưa đọc
        #[arg(long)]
        unread: bool,
        /// mục: primary | promo | social | updates | forums
        #[arg(long, default_value = "")]
        cat: String,
        /// từ khoá tìm kiếm kiểu Gmail (vd: from:vietcombank sao kê)
        #[arg(long, default_value = "")]
        q: String,
        /// số thư tối đa (1-100)
        #[arg(long, default_value_t = 20)]
        n: usize,
    },
    /// Đọc 1 luồng thư theo mã trong ngoặc vuông của `mail list`
    Read { id: String },
    /// Đánh dấu đã đọc
    MarkRead(MailTargets),
    /// Đánh dấu chưa đọc
    MarkUnread(MailTargets),
    /// Lưu trữ (bỏ khỏi Hộp thư đến, vẫn còn trong Tất cả thư)
    Archive(MailTargets),
    /// Chuyển về Hộp thư đến
    Inbox(MailTargets),
    /// Chuyển vào Thùng rác (khôi phục được 30 ngày). Không có xoá vĩnh viễn.
    Trash(MailTargets),
    /// Gắn nhãn có sẵn (bot không tạo nhãn mới)
    Label {
        #[arg(long)]
        label: String,
        #[command(flatten)]
        t: MailTargets,
    },
    /// Gỡ nhãn
    Unlabel {
        #[arg(long)]
        label: String,
        #[command(flatten)]
        t: MailTargets,
    },
    /// Soạn thư nháp (KHÔNG gửi): trả về bản xem trước + mã nháp để chuyển cho anh
    Draft {
        /// người nhận, cách nhau dấu phẩy (thư mới)
        #[arg(long, default_value = "")]
        to: String,
        #[arg(long, default_value = "")]
        cc: String,
        #[arg(long, default_value = "")]
        subject: String,
        /// nội dung (hoặc --body-file)
        #[arg(long, default_value = "")]
        body: String,
        /// đọc nội dung từ file UTF-8
        #[arg(long, default_value = "")]
        body_file: String,
        /// trả lời luồng thư (mã trong `mail list`) — người nhận do Gmail điền
        #[arg(long, default_value = "")]
        reply_to: String,
        /// sửa nháp có sẵn (mã D1234) — sửa xong phải hỏi anh lại
        #[arg(long, default_value = "")]
        edit: String,
        #[arg(long)]
        because: String,
    },
    /// Liệt kê thư nháp chờ gửi
    Drafts,
    /// Gửi thư nháp SAU KHI anh xác nhận đúng bản xem trước
    Send {
        code: String,
        /// id tin anh xác nhận gửi (đến sau bản xem trước, có mã nháp nếu nhiều nháp chờ)
        #[arg(long)]
        confirmed_by: String,
    },
    /// Huỷ thư nháp
    Cancel {
        code: String,
        #[arg(long)]
        because: String,
    },
    /// (phiên dev) gọi 1 lệnh thử trong khung Gmail — chỉ chạy khi DCB bật DCB_MAIL_DEV=1
    #[command(hide = true)]
    Dev { op: String, #[arg(default_value = "")] arg: String },
}

#[derive(Subcommand)]
enum UpdateCmd {
    /// Hỏi GitHub ngay và in kết quả
    Check,
}

#[derive(Subcommand)]
enum VoiceCmd {
    /// Đang dùng giọng nào
    Status,
    /// Đang có phiên thoại (Gemini Live) mở không — bản cài mới chờ phiên xong (mã thoát 0 = đang có, 1 = không)
    Live,
    /// Chọn kiểu giọng: gemini | off (--name tên giọng Gemini, vd Aoede, Kore)
    Use {
        engine: String,
        #[arg(long)]
        name: Option<String>,
    },
    /// Hướng dẫn bật giọng Gemini + liệt kê micro / loa của Windows
    Setup {
        #[arg(default_value = "gemini")]
        engine: String,
    },
    /// Dán key Gemini (gõ ẩn, lưu mã hoá DPAPI trên máy, không ghi log)
    Key,
    /// [Primary] Gửi anh tin thoại cùng 1 câu bằng nhiều giọng Gemini để so sánh
    Compare {
        #[arg(long, allow_hyphen_values = true, default_value = "Chào anh, em là trợ lý của anh. Đây là câu thử giọng nói.")]
        text: String,
        /// danh sách giọng, cách nhau dấu phẩy
        #[arg(long, default_value = "Aoede,Zephyr,Leda,Charon,Orus")]
        voices: String,
        /// thêm tối đa N giọng tiếng Việt trong thư viện mở rộng (nếu có)
        #[arg(long, default_value_t = 3)]
        extra_vi: usize,
        /// phong cách / tốc độ bằng lời, vd "speaking rapidly, cheerful"; trống = theo cài đặt tốc độ
        #[arg(long, default_value = "", allow_hyphen_values = true)]
        style: String,
    },
    /// Đo thời lượng cùng 1 câu ở 3 tốc độ (không phát loa, không gửi Zalo)
    SpeedTest {
        #[arg(long, allow_hyphen_values = true, default_value = "Chào anh, em là trợ lý của anh. Đây là câu thử giọng nói.")]
        text: String,
        #[arg(long, default_value = "")]
        voice: String,
    },
    /// Liệt kê giọng tiếng Việt trong thư viện mở rộng của Gemini
    ViVoices,
    /// Đo đọc tin thoại bằng phiên Live: N câu liên tiếp (chỉ tạo file, không gửi Zalo, không phát loa)
    LiveBench {
        #[arg(long, default_value_t = 10)]
        n: usize,
        /// số câu đọc cùng lúc
        #[arg(long, default_value_t = 1)]
        parallel: usize,
        /// dùng bộ câu khó (có câu hỏi / yêu cầu bên trong)
        #[arg(long)]
        hard: bool,
    },
    /// Dò model Gemini Live của key: thử 1 câu chữ ngắn với từng model (không mở micro)
    Probe {
        /// chỉ thử các model này (cách nhau dấu phẩy); trống = mọi model Live của key
        #[arg(long, default_value = "")]
        models: String,
        /// thử từng phần cấu hình phiên thật (Search, hàm, chỉ dẫn, nén, VAD)
        #[arg(long)]
        parts: bool,
    },
    /// Đọc thử thành file tin thoại .aac (không gửi Zalo)
    Test {
        #[arg(long, allow_hyphen_values = true)]
        text: String,
        #[arg(long)]
        out: String,
    },
}

#[derive(Subcommand)]
enum KbCmd {
    /// Mục lục (như phần nạp đầu phiên)
    List,
    /// Các mục đến hạn "xem lại"
    Due,
    /// Thêm/sửa 1 mục từ file nội dung. Mặc định vào _cho-duyet (tri thức tự tìm, chờ anh duyệt);
    /// --direct chỉ khi ANH trực tiếp dạy (phải có --because <id tin verified của anh>).
    /// Nạp từ tin "KB nạp" trên HUD: luôn kèm --because <id tin đó> để HUD hiện tiến trình.
    Add {
        /// tên file, vd apple-macbook.md (hoặc rieng/gia-net.md)
        #[arg(long)]
        name: String,
        /// file chứa nội dung (có dòng đầu "> mô tả" và các dòng nguồn:/kiểm lúc:/mức tin cậy:/xem lại:)
        #[arg(long)]
        file: std::path::PathBuf,
        #[arg(long)]
        direct: bool,
        #[arg(long, default_value = "")]
        because: String,
        #[arg(long, default_value = "", allow_hyphen_values = true)]
        why: String,
    },
    /// Anh duyệt mục chờ (chỉ khi anh bảo, kèm id tin)
    Approve {
        /// vd _cho-duyet/x.md
        rel: String,
        #[arg(long)]
        because: String,
    },
    /// Anh bỏ mục chờ (chuyển vào _history)
    Reject {
        rel: String,
        #[arg(long)]
        because: String,
        #[arg(long, default_value = "", allow_hyphen_values = true)]
        why: String,
    },
}

#[derive(Subcommand)]
enum TaskCmd {
    /// Thêm việc mới (in ra id, vd t004)
    Add {
        #[arg(long, allow_hyphen_values = true)]
        text: String,
        /// id tin Zalo của anh giao việc
        #[arg(long, default_value = "")]
        msg: String,
        /// agent phụ trách: primary, developer, researcher, quick…
        #[arg(long, default_value = "primary")]
        agent: String,
        #[arg(long, default_value = "moi")]
        status: String,
    },
    /// Đổi trạng thái / ghi tiến độ: moi, dang_lam, cho_anh, xong, huy
    Update {
        id: String,
        #[arg(long)]
        status: Option<String>,
        #[arg(long, default_value = "", allow_hyphen_values = true)]
        note: String,
        #[arg(long)]
        agent: Option<String>,
    },
    /// Liệt kê việc chưa xong (--all: cả việc đã xong/huỷ)
    List {
        #[arg(long)]
        all: bool,
    },
    /// Xem chi tiết + nhật ký 1 việc
    Show { id: String },
    /// Chuyển viec-dang-cho.md (định dạng cũ) sang tasks.jsonl
    Migrate,
}

#[derive(Subcommand)]
enum PersonaCmd {
    /// Xem tên + tính cách
    Show,
    /// Đổi tên bot
    Name {
        #[arg(allow_hyphen_values = true)]
        name: String,
    },
    /// Đặt lại toàn bộ phần tính cách
    Set {
        #[arg(long, allow_hyphen_values = true)]
        text: String,
    },
    /// [Primary] Ghi thêm 1 điều học được về cách anh thích được nói chuyện
    Learn {
        #[arg(long, allow_hyphen_values = true)]
        text: String,
    },
    /// Về tính cách mặc định
    Reset,
    /// [Primary] Ghi / cập nhật 1 kỹ năng đã luyện (cùng chủ đề trước dấu ":" thì thay dòng cũ)
    Skill {
        #[arg(long, allow_hyphen_values = true)]
        text: Option<String>,
        /// Xoá kỹ năng có chủ đề bắt đầu bằng chuỗi này
        #[arg(long, allow_hyphen_values = true)]
        remove: Option<String>,
    },
}

#[derive(Subcommand)]
enum CfgCmd {
    Show,
    Set { key: String, value: String },
}

struct ConsoleProgress;
impl zalo::login_qr::Progress for ConsoleProgress {
    fn status(&self, s: &str) {
        println!("• {s}");
    }
    fn qr_ready(&self, png: &[u8]) {
        let p = paths::zalo().join("qr.png");
        if std::fs::write(&p, png).is_ok() {
            println!("• Mã QR: {}", p.display());
            #[cfg(windows)]
            let _ = std::process::Command::new("cmd").args(["/C", "start", "", &p.to_string_lossy()]).spawn();
            #[cfg(target_os = "macos")]
            let _ = std::process::Command::new("open").arg(&p).spawn();
        }
    }
}


/// Mo app cua so AgentBotApp.exe (cung thu muc). App tu chay daemon; neu app dang chay thi chi hien cua so len.
/// macOS / Linux: chua co app HUD (DCB) -> chay daemon nen `agentbot run`
#[cfg(not(windows))]
fn launch_app(_hidden: bool) -> Result<()> {
    let exe = std::env::current_exe()?;
    std::process::Command::new(exe).arg("run").stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn()?;
    Ok(())
}

#[cfg(windows)]
fn launch_app(hidden: bool) -> Result<()> {
    let exe = std::env::current_exe()?.with_file_name("DCB.exe");
    if !exe.exists() {
        bail!("không thấy {}", exe.display());
    }
    let mut c = std::process::Command::new(exe);
    if hidden {
        c.arg("--hidden");
    }
    c.creation_flags(0x0000_0008 | 0x0000_0200).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    c.spawn()?;
    Ok(())
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let rt = || tokio::runtime::Builder::new_multi_thread().enable_all().build();
    match cli.cmd {
        Cmd::Run { dry_run } => rt()?.block_on(daemon::run(dry_run)),
        Cmd::Start { dry_run } => {
            if let Some((k, pid)) = daemon::running_instance() {
                println!("AgentBot đang chạy ({k}, PID {pid}).");
                return Ok(());
            }
            if dry_run {
                let exe = std::env::current_exe()?;
                std::process::Command::new(exe).args(["run", "--dry-run"]).creation_flags(0x0000_0008 | 0x0800_0000 | 0x0000_0200).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn()?;
            } else {
                launch_app(true)?;
            }
            println!("Đã chạy AgentBot ngầm (biểu tượng ở khay hệ thống).");
            Ok(())
        }
        Cmd::Setup => {
            launch_app(false)?;
            println!("Đã mở app DCB.");
            Ok(())
        }
        Cmd::Pair => {
            let code = daemon::new_pair_code();
            println!("Mã ghép: {code} (hết hạn sau 10 phút). Dùng nick Zalo chính nhắn mã này cho nick bot.");
            Ok(())
        }
        Cmd::Wait { timeout } => primary_cli::wait(timeout),
        Cmd::Reply { to, text, quote, mention } => primary_cli::reply(&to, &text, quote, &mention),
        Cmd::React { to, icon } => primary_cli::media(&to, "react", &icon, ""),
        Cmd::ReactTo { to, msg, icon, because } => primary_cli::react_to(&to, &msg, &icon, &because),
        Cmd::Sticker { to, keyword } => primary_cli::media(&to, "sticker", &keyword, ""),
        Cmd::ReplyVoice { to, text } => {
            let cfg = config::Config::load()?;
            if cfg.voice_engine.trim().is_empty() {
                anyhow::bail!("chưa bật giọng nói — trả lời bằng chữ (anh chưa chọn cách đọc)");
            }
            primary_cli::media(&to, "voice", &text, "")
        }
        Cmd::Typing { to, secs } => {
            print!("{}", agentbot::zrpc::call("typing", &serde_json::json!({"to": to, "secs": secs}).to_string())?);
            Ok(())
        }
        Cmd::Unsend { sent, because } => {
            let mut arg = sent.join(" ");
            if !because.trim().is_empty() {
                agentbot::primary_cli::owner_order(&because)?;
                arg.push_str(&format!(" because={}", because.trim()));
            }
            print!("{}", agentbot::zrpc::call("unsend", &arg)?);
            Ok(())
        }
        Cmd::GeminiImage { job, images, prompt, cont, selftest } => {
            let job = if job.is_empty() { agentbot::gemimage::new_job_id() } else { job };
            let images: Vec<String> = images.iter().map(|p| std::fs::canonicalize(p).map(|c| c.to_string_lossy().trim_start_matches(r"\\?\").to_string()).unwrap_or_else(|_| p.to_string_lossy().into_owned())).collect();
            let arg = serde_json::json!({"job": job, "images": images, "prompt": prompt, "continue": cont, "selftest": selftest}).to_string();
            let out = agentbot::zrpc::call_wait("gem-image", &arg, 1500)?;
            print!("{out}");
            if out.starts_with("Lỗi:") {
                std::process::exit(1);
            }
            Ok(())
        }
        Cmd::ImageJudge { job, originals, result, request } => {
            let abs = |p: &std::path::PathBuf| std::fs::canonicalize(p).map(|c| std::path::PathBuf::from(c.to_string_lossy().trim_start_matches(r"\\?\"))).unwrap_or_else(|_| p.clone());
            let originals: Vec<_> = originals.iter().map(abs).collect();
            let v = rt()?.block_on(agentbot::imagejob::judge(&job, &originals, &abs(&result), &request))?;
            println!("{}", serde_json::to_string(&v)?);
            Ok(())
        }
        Cmd::ImageEdit { job, images, request, prompt, rounds } => {
            let job = if job.is_empty() { agentbot::gemimage::new_job_id() } else { job };
            let abs = |p: &std::path::PathBuf| std::fs::canonicalize(p).map(|c| std::path::PathBuf::from(c.to_string_lossy().trim_start_matches(r"\\?\"))).unwrap_or_else(|_| p.clone());
            let images: Vec<_> = images.iter().map(abs).collect();
            let rep = rt()?.block_on(agentbot::imagejob::edit_loop(&job, &images, &request, &prompt, rounds.clamp(1, 3)));
            print!("{}", agentbot::imagejob::render(&rep));
            if rep.best.is_none() {
                std::process::exit(1);
            }
            Ok(())
        }
        Cmd::View { action, kind } => {
            #[cfg(windows)]
            let r = match action.as_str() {
                "open" => agentbot::gui::views::launch(&kind, true),
                "close" => agentbot::gui::views::close(&kind),
                _ => Err(anyhow::anyhow!("action: open | close")),
            };
            #[cfg(not(windows))]
            let r: anyhow::Result<String> = {
                let _ = (&action, &kind);
                Err(anyhow::anyhow!("cửa sổ camera / canh phòng hiện chỉ có trên Windows"))
            };
            match r {
                Ok(m) => {
                    println!("{m}");
                    Ok(())
                }
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
        }
        Cmd::Contacts { cmd } => {
            let (op, j) = match cmd {
                ContactsCmd::Find { query } => ("contacts-find", serde_json::json!({"who": query})),
                ContactsCmd::Show { who } => ("contacts-show", serde_json::json!({"who": who})),
                ContactsCmd::ClearBirthday { who, because } => ("contacts-clear-birthday", serde_json::json!({"who": who, "because": because})),
            };
            print!("{}", agentbot::zrpc::call_wait(op, &j.to_string(), 200)?);
            Ok(())
        }
        Cmd::Gweb { cmd } => {
            let j = match cmd {
                GwebCmd::Open { url } => serde_json::json!({"op": "open", "url": url}),
                GwebCmd::Text { sel, max } => serde_json::json!({"op": "text", "sel": sel, "max": max}),
                GwebCmd::Find { sel, text, aria, attrs, max } => serde_json::json!({"op": "find", "sel": sel, "text": text, "aria": aria, "attrs": attrs, "max": max}),
                GwebCmd::Click { sel, text, aria, nth, because } => serde_json::json!({"op": "click", "sel": sel, "text": text, "aria": aria, "nth": nth, "because": because}),
                GwebCmd::Fill { sel, value, nth, because } => serde_json::json!({"op": "fill", "sel": sel, "value": value, "nth": nth, "because": because}),
                GwebCmd::Clear { sel, text, nth, because } => serde_json::json!({"op": "clear", "sel": sel, "text": text, "nth": nth, "because": because}),
                GwebCmd::Key { key, because } => serde_json::json!({"op": "key", "key": key, "because": because}),
                GwebCmd::State => serde_json::json!({"op": "state"}),
            };
            // bo cac truong null (JS: nth undefined = chua chon)
            let j: serde_json::Map<String, serde_json::Value> = j.as_object().cloned().unwrap_or_default().into_iter().filter(|(_, v)| !v.is_null()).collect();
            print!("{}", agentbot::zrpc::call_wait("gweb", &serde_json::Value::Object(j).to_string(), 90)?);
            Ok(())
        }
        Cmd::GemDev { args } => {
            let out = agentbot::zrpc::call_wait("gem-dev", &args.join(" "), 90)?;
            print!("{out}");
            Ok(())
        }
        Cmd::Ezviz { cmd } => {
            use agentbot::ezviz;
            let r: anyhow::Result<String> = (|| match cmd {
                EzvizCmd::Status => Ok(ezviz::status_text()),
                EzvizCmd::List => {
                    let cams = ezviz::list()?;
                    let dual = config::Config::load().map(|c| c.ezviz_dual).unwrap_or_default();
                    let mut s = format!("{} camera:\n", cams.len());
                    for c in &cams {
                        let v = c.views(&dual);
                        s += &format!(
                            "- {} ({}){}: {}, {}{}{}\n",
                            c.name,
                            c.serial,
                            if v > 1 { format!(" [{v} góc xem]") } else { String::new() },
                            if c.online { "online" } else { "MẤT KẾT NỐI" },
                            if c.defence { "đang canh" } else { "không canh" },
                            if c.encrypted { ", MÃ HOÁ ẢNH" } else { "" },
                            c.last_alarm_time.as_ref().map(|t| format!(", báo động gần nhất {t}")).unwrap_or_default()
                        );
                    }
                    Ok(s)
                }
                EzvizCmd::Snap { cam, channel } => {
                    let cams = ezviz::list()?;
                    let c = ezviz::pick(&cams, &cam)?;
                    let p = ezviz::snap_path(&c.serial);
                    if channel <= 1 {
                        ezviz::snap(&c.serial, &p)?;
                    } else {
                        let p = p.with_file_name(p.file_name().unwrap_or_default().to_string_lossy().replace(".jpg", &format!("-goc{channel}.jpg")));
                        ezviz::snap_ch(&c.serial, channel, &p)?;
                        return Ok(format!("ẢNH: {}\nCam {} góc {channel} lúc {}\n", p.display(), c.name, chrono::Local::now().format("%H:%M:%S")));
                    }
                    Ok(format!("ẢNH: {}\nCam {} lúc {}\n", p.display(), c.name, chrono::Local::now().format("%H:%M:%S")))
                }
                EzvizCmd::Alarms { cam, limit, images } => {
                    let cams = ezviz::list()?;
                    let sel: Vec<&ezviz::Cam> = match &cam {
                        Some(q) => vec![ezviz::pick(&cams, q)?],
                        None => cams.iter().collect(),
                    };
                    let mut s = String::new();
                    for c in sel {
                        let al = ezviz::alarms(&c.serial, limit)?;
                        s += &format!("{} ({} báo động):\n", c.name, al.len());
                        for (i, a) in al.iter().enumerate() {
                            s += &format!("  - {}", ezviz::alarm_text(a));
                            if images && !a.pic.is_empty() {
                                let p = agentbot::sentry::local_dir().join("ezviz-alarms").join(format!("{}-{}.jpg", c.serial, i + 1));
                                match ezviz::image(&c.serial, &a.pic, &p) {
                                    Ok(()) => s += &format!(" — ẢNH: {}", p.display()),
                                    Err(e) => s += &format!(" — không lấy được ảnh: {e}"),
                                }
                            }
                            s += "\n";
                        }
                    }
                    Ok(s)
                }
            })();
            match r {
                Ok(s) => print!("{s}"),
                Err(e) => {
                    println!("Lỗi: {e:#}");
                    std::process::exit(1);
                }
            }
            Ok(())
        }
        Cmd::Sentry { cmd } => {
            let (op, arg) = match cmd {
                SentryCmd::On { siren, because } => ("sentry-on", serde_json::json!({"siren": siren, "because": because})),
                SentryCmd::Off { because } => ("sentry-off", serde_json::json!({"because": because})),
                SentryCmd::Status => ("sentry-status", serde_json::json!({})),
                SentryCmd::VoiceCheck => {
                    let cfg = agentbot::config::Config::load()?;
                    println!("bật: {} · câu: \"{}\"", cfg.sentry_voice, agentbot::sentry_voice::text(&cfg));
                    agentbot::sentry_voice::prepare(&cfg)?;
                    println!("{}", agentbot::sentry_voice::describe()?);
                    match agentbot::sentry_voice::speaker_state() {
                        Some((m, v)) => println!("loa mặc định: âm lượng {:.0}%, tắt tiếng: {} (chỉ đọc, không đổi)", v * 100.0, if m { "có" } else { "không" }),
                        None => println!("loa mặc định: không đọc được trạng thái âm lượng"),
                    }
                    return Ok(());
                }
                SentryCmd::Silence => {
                    let was = agentbot::sentry_voice::silence("lệnh sentry silence");
                    println!("{}", if was { "Đã tắt giọng cảnh báo." } else { "Lúc này không đọc giọng cảnh báo (đã ghi lệnh tắt)." });
                    return Ok(());
                }
                SentryCmd::Test { out, secs } => {
                    agentbot::camera::init_thread()?;
                    println!("webcam: {:?}", agentbot::camera::list()?);
                    let mut cam = agentbot::camera::Cam::open("")?;
                    println!("mở {} {}x{}", cam.name, cam.w, cam.h);
                    std::fs::create_dir_all(&out)?;
                    let mut clip = agentbot::camera::Clip::create(&out.join("clip.mp4"), cam.w, cam.h, 30)?;
                    let t = std::time::Instant::now();
                    let (mut n, mut last) = (0, None);
                    let mut motion = agentbot::sentry::Motion::new();
                    let mut fr: Vec<f32> = vec![];
                    while t.elapsed() < std::time::Duration::from_secs(secs) {
                        if let Some(f) = cam.frame()? {
                            let v = motion.step(&agentbot::sentry::small_gray(&f.bgra, f.w as usize, f.h as usize));
                            if t.elapsed() > std::time::Duration::from_secs(2) {
                                fr.push(v);
                            }
                            clip.write(&f)?;
                            n += 1;
                            last = Some(f);
                        }
                    }
                    println!("cách đọc khung: {} (bước {})", cam.layout, cam.stride_seen);
                    fr.sort_by(|a, b| a.total_cmp(b));
                    println!("thay đổi khung khi đứng yên: lớn nhất {:.4}, trung vị {:.4} (ngưỡng báo {:.2}, cần 2 lần liền)", fr.last().copied().unwrap_or(0.0), fr.get(fr.len() / 2).copied().unwrap_or(0.0), agentbot::sentry::THRESH);
                    let frames = clip.frames;
                    clip.finish()?;
                    drop(cam);
                    if let Some(f) = last {
                        agentbot::camera::save_jpeg(&f, &out.join("anh.jpg"))?;
                    }
                    let back = agentbot::camera::first_frame_of(&out.join("clip.mp4"))?;
                    println!("{n} khung trong {secs} giây, clip {frames} khung, đọc lại clip {}x{}", back.w, back.h);
                    agentbot::camera::save_jpeg(&back, &out.join("clip-khung-dau.jpg"))?;
                    return Ok(());
                }
            };
            let out = agentbot::zrpc::call(op, &arg.to_string())?;
            print!("{}", if out.ends_with('\n') { out.clone() } else { format!("{out}\n") });
            if out.starts_with("Lỗi:") {
                std::process::exit(1);
            }
            Ok(())
        }
        Cmd::Busy { cmd } => {
            let (op, arg) = match cmd {
                BusyCmd::On { until, because } => ("busy-on", serde_json::json!({"until": until, "because": because})),
                BusyCmd::Off { because } => ("busy-off", serde_json::json!({"because": because})),
                BusyCmd::Status => ("busy-status", serde_json::json!({})),
            };
            let out = agentbot::zrpc::call(op, &arg.to_string())?;
            print!("{}", if out.ends_with('\n') { out.clone() } else { format!("{out}\n") });
            if out.starts_with("Lỗi:") {
                std::process::exit(1);
            }
            Ok(())
        }
        Cmd::Messenger { dev } => {
            let out = if dev.is_empty() { agentbot::zrpc::call("fb-status", "")? } else { agentbot::zrpc::call("fb-dev", &dev.join(" "))? };
            print!("{out}");
            if out.starts_with("Lỗi:") {
                std::process::exit(1);
            }
            Ok(())
        }
        Cmd::Mail { cmd } => {
            let out = match cmd {
                MailCmd::List { unread, cat, q, n } => {
                    let q = agentbot::mailbox::query(unread, &cat, &q)?;
                    agentbot::zrpc::call("mail-list", &serde_json::json!({"q": q, "n": n}).to_string())?
                }
                MailCmd::Read { id } => agentbot::zrpc::call("mail-read", id.trim())?,
                MailCmd::Dev { op, arg } => agentbot::zrpc::call("mail-dev", &format!("{op} {arg}"))?,
                MailCmd::Draft { to, cc, subject, body, body_file, reply_to, edit, because } => {
                    primary_cli::owner_order(&because)?;
                    let body = if body_file.is_empty() { body } else { std::fs::read_to_string(&body_file).with_context(|| format!("không đọc được {body_file}"))? };
                    let arg = serde_json::json!({"to": to, "cc": cc, "subject": subject, "body": body.replace("\\n", "\n"), "reply": reply_to, "edit": edit, "because": because});
                    agentbot::zrpc::call("mail-draft", &arg.to_string())?
                }
                MailCmd::Drafts => agentbot::zrpc::call("mail-drafts", "")?,
                MailCmd::Send { code, confirmed_by } => {
                    primary_cli::owner_order(&confirmed_by)?;
                    agentbot::zrpc::call("mail-send", &serde_json::json!({"code": code, "confirmed_by": confirmed_by}).to_string())?
                }
                MailCmd::Cancel { code, because } => {
                    primary_cli::owner_order(&because)?;
                    agentbot::zrpc::call("mail-cancel", &serde_json::json!({"code": code, "because": because}).to_string())?
                }
                MailCmd::MarkRead(t) => return mail_act("read", "", &t),
                MailCmd::MarkUnread(t) => return mail_act("unread", "", &t),
                MailCmd::Archive(t) => return mail_act("archive", "", &t),
                MailCmd::Inbox(t) => return mail_act("inbox", "", &t),
                MailCmd::Trash(t) => return mail_act("trash", "", &t),
                MailCmd::Label { label, t } => return mail_act("label", &label, &t),
                MailCmd::Unlabel { label, t } => return mail_act("unlabel", &label, &t),
            };
            print!("{out}");
            if !out.ends_with('\n') {
                println!();
            }
            if out.starts_with("Lỗi:") {
                std::process::exit(1);
            }
            Ok(())
        }
        Cmd::Update { cmd: UpdateCmd::Check } => {
            let cfg = config::Config::load()?;
            println!("Đang chạy: v{} · repo: {}{}", agentbot::update::current(), cfg.update_repo, if cfg.update_check { "" } else { " (tự kiểm đang TẮT: update_check = false)" });
            match rt()?.block_on(agentbot::update::check_now(&cfg)) {
                Ok(Some(r)) => {
                    println!("CÓ BẢN MỚI: {} ({}{})", r.tag, r.name, if r.published.is_empty() { String::new() } else { format!(", {}", r.published) });
                    println!("Trang phát hành: {}", r.url);
                    if !r.notes.is_empty() {
                        println!("\n{}", r.notes);
                    }
                    println!("\nCập nhật: git pull rồi build lại (README, mục \"Cập nhật\").");
                }
                Ok(None) => {
                    let st = agentbot::update::load();
                    println!("Đã là bản mới nhất (bản phát hành mới nhất: {}).", st.latest.map(|r| r.tag).unwrap_or_else(|| "?".into()));
                }
                Err(e) => println!("Chưa kiểm được: {e}"),
            }
            Ok(())
        }
        Cmd::Voice { cmd } => {
            let mut cfg = config::Config::load()?;
            match cmd {
                VoiceCmd::Live => match agentbot::voice::live_active() {
                    Some(t) => println!("đang có phiên thoại (mở lúc {t})"),
                    None => {
                        println!("không có phiên thoại");
                        std::process::exit(1);
                    }
                },
                VoiceCmd::Status => {
                    println!("kiểu giọng: {}", if cfg.voice_engine.is_empty() { "(chưa bật)" } else { &cfg.voice_engine });
                    println!("tên giọng: {}", if cfg.voice_name.is_empty() { agentbot::voice::DEFAULT_VOICE } else { &cfg.voice_name });
                    println!("key Gemini: {}", if agentbot::voice::has_key() { "đã có (lưu mã hoá trên máy)" } else { "CHƯA CÓ — anh dán trong app DCB" });
                    println!("micro: {} | phím tắt: {} | vào: {} | ra: {}", if cfg.voice_mic_mode == "ptt" { "giữ để nói" } else { "bấm bật/tắt" }, if cfg.voice_hotkey.is_empty() { agentbot::voice::DEFAULT_HOTKEY } else { &cfg.voice_hotkey }, if cfg.voice_in.is_empty() { "mặc định" } else { &cfg.voice_in }, if cfg.voice_out.is_empty() { "mặc định" } else { &cfg.voice_out });
                }
                VoiceCmd::Use { engine, name } => {
                    if !matches!(engine.as_str(), "gemini" | "off") {
                        anyhow::bail!("kiểu giọng phải là gemini | off (giọng Microsoft đã bỏ)");
                    }
                    cfg.voice_engine = if engine == "off" { String::new() } else { engine };
                    cfg.voice_name = name.unwrap_or_default();
                    cfg.save()?;
                    println!("đã đặt giọng: {} {}", if cfg.voice_engine.is_empty() { "tắt" } else { &cfg.voice_engine }, cfg.voice_name);
                }
                VoiceCmd::Compare { text, voices, extra_vi, style } => {
                    anyhow::ensure!(agentbot::voice::has_key(), "chưa có key Gemini — anh dán trong app DCB (Hành vi bot → Giọng nói)");
                    let mut list: Vec<String> = voices.split(',').map(|v| v.trim().to_string()).filter(|v| !v.is_empty()).collect();
                    if extra_vi > 0 {
                        match agentbot::voice::vi_voices() {
                            Ok(vs) if vs.is_empty() => println!("thư viện mở rộng: không thấy giọng ghi tiếng Việt"),
                            Ok(vs) => {
                                println!("giọng tiếng Việt trong thư viện mở rộng: {}", vs.join(", "));
                                list.extend(vs.into_iter().filter(|v| !list.contains(v)).take(extra_vi).collect::<Vec<_>>());
                            }
                            Err(e) => println!("không đọc được thư viện giọng mở rộng: {e}"),
                        }
                    }
                    for v in &list {
                        let body = format!("Giọng {v}. {}", text.trim());
                        let mut opts = vec![format!("voice={v}")];
                        if !style.trim().is_empty() {
                            opts.push(format!("style={}", style.trim()));
                        }
                        let p = agentbot::inbox::OutMsg::new("", "voice", &body, opts).write()?;
                        println!("đã xếp gửi giọng {v}: {}", p.file_name().unwrap().to_string_lossy());
                    }
                }
                VoiceCmd::Probe { models, parts } => {
                    let found = agentbot::voice::live_models();
                    match &found {
                        Ok(l) => println!("model Live của key ({}): {}", l.len(), l.join(", ")),
                        Err(e) => println!("models.list: {e}"),
                    }
                    let mut list: Vec<String> = models.split(',').map(|m| m.trim().to_string()).filter(|m| !m.is_empty()).collect();
                    if list.is_empty() {
                        list = found.unwrap_or_default();
                    }
                    let rt = rt()?;
                    use agentbot::voice::LiveParts;
                    let all = LiveParts::ALL;
                    let variants: Vec<(&str, Option<LiveParts>)> = if parts {
                        vec![
                            ("tối giản", None),
                            ("đầy đủ như phiên thật", Some(all)),
                            ("bỏ Google Search", Some(LiveParts { search: false, ..all })),
                            ("bỏ hàm giao việc", Some(LiveParts { func: false, ..all })),
                            ("bỏ chỉ dẫn hệ thống", Some(LiveParts { system: false, ..all })),
                            ("bỏ nén ngữ cảnh", Some(LiveParts { compress: false, ..all })),
                            ("bỏ tắt VAD tự động", Some(LiveParts { manual_vad: false, ..all })),
                            ("phiên thật toggle: không Search, VAD tự động", Some(LiveParts { search: false, manual_vad: false, ..all })),
                            ("phiên thật giữ để nói: không Search, VAD tay", Some(LiveParts { search: false, ..all })),
                        ]
                    } else {
                        vec![("tối giản", None)]
                    };
                    for m in &list {
                        for (name, p) in &variants {
                            agentbot::voice::clear_resume();
                            let r = rt.block_on(agentbot::voice::probe_live(&cfg, m, *p));
                            println!("{m} [{name}]: {r}");
                            // thu noi lai phien bang handle vua nhan
                            if parts && agentbot::voice::has_resume() && name.starts_with("phiên thật toggle") {
                                let r2 = rt.block_on(agentbot::voice::probe_live(&cfg, m, *p));
                                println!("{m} [nối lại bằng handle]: {r2}");
                            }
                        }
                    }
                }
                VoiceCmd::SpeedTest { text, voice } => {
                    let dir = agentbot::paths::state().join("voice");
                    std::fs::create_dir_all(&dir)?;
                    let v = if voice.trim().is_empty() { None } else { Some(voice.trim()) };
                    for (code, name, style, _) in agentbot::voice::SPEEDS {
                        let f = dir.join(format!("speedtest-{code}.wav"));
                        match agentbot::voice::tts_wav_style(&cfg, &text, &f, v, Some(style)) {
                            Ok(()) => println!("{name}: {:.2} giây", agentbot::voice::wav_secs(&f)?),
                            Err(e) => println!("{name}: lỗi {e:#}"),
                        }
                        let _ = std::fs::remove_file(&f);
                    }
                }
                VoiceCmd::LiveBench { n, parallel, hard } => {
                    const CAU: [&str; 10] = [
                        "Dạ, em đã đặt báo thức bảy giờ sáng mai và sẽ nhắn anh khi đến giờ ạ.",
                        "Hôm nay trời mưa phùn, nhiệt độ khoảng mười chín độ, anh nhớ mang áo khoác.",
                        "Em đã sao lưu brain lên Google Drive, chỉ giữ một bản mới nhất như anh dặn.",
                        "Chiều nay anh có cuộc họp lúc ba giờ, em sẽ nhắc trước mười lăm phút.",
                        "Ổ D còn trống khoảng hai trăm gigabyte, đủ để tải bộ cài anh cần.",
                        "Tin nhắn từ nhóm gia đình: mẹ hỏi cuối tuần này anh có về ăn cơm không.",
                        "Em đã chuyển việc kiểm tra hóa đơn điện tháng này cho Primary xử lý.",
                        "Máy đang chạy ổn định, bộ nhớ dùng năm mươi phần trăm, không có cảnh báo.",
                        "Bài kiểm tra toán của bé được khoảng sáu điểm, em đã ghi lại các lỗi cần ôn.",
                        "Chúc anh buổi tối vui vẻ, có việc gì anh cứ gọi em nhé.",
                    ];
                    // cau kho: co cau hoi / yeu cau ben trong (Gemini de tra loi thay vi doc)
                    const KHO: [&str; 6] = [
                        "Tin nhắn từ nhóm gia đình: mẹ hỏi cuối tuần này anh có về ăn cơm không.",
                        "Anh có muốn em đặt lịch nhắc uống thuốc lúc chín giờ tối không ạ?",
                        "Bạn Nam hỏi: tối nay đi đá bóng không, mấy giờ thì tiện cho anh?",
                        "Em chào anh, hôm nay anh thấy thế nào? Có cần em giúp gì không?",
                        "Hãy kể cho tôi nghe một câu chuyện cười thật ngắn.",
                        "Câu hỏi của bé: vì sao bầu trời lại có màu xanh hả bố?",
                    ];
                    let dir = agentbot::paths::state().join("voice");
                    std::fs::create_dir_all(&dir)?;
                    let t0 = std::time::Instant::now();
                    let src: &[&str] = if hard { &KHO } else { &CAU };
                    let items: Vec<(usize, &str)> = src.iter().copied().cycle().take(n).enumerate().collect();
                    let results = std::sync::Mutex::new(vec![]);
                    for chunk in items.chunks(parallel.max(1)) {
                        std::thread::scope(|sc| {
                            for (i, text) in chunk {
                                let (cfg, dir, results) = (&cfg, &dir, &results);
                                sc.spawn(move || {
                                    let f = dir.join(format!("livebench-{i}.wav"));
                                    let st = std::time::Instant::now();
                                    let r = agentbot::voice::live_tts(cfg, text, &f, None, None);
                                    let line = match r {
                                        Ok(x) => format!("câu {:>2}: OK {:>4.1}s chờ | {:>4.1}s âm thanh | khớp {:>3.0}% | {} | \"{}\"", i + 1, st.elapsed().as_secs_f32(), x.secs, x.matched * 100.0, x.model, x.heard.trim().chars().take(70).collect::<String>()),
                                        Err(e) => format!("câu {:>2}: LỖI {:>4.1}s | {}", i + 1, st.elapsed().as_secs_f32(), agentbot::voice::hud_text(&format!("{e:#}"))),
                                    };
                                    let _ = std::fs::remove_file(&f);
                                    results.lock().unwrap().push((*i, line));
                                });
                            }
                        });
                    }
                    let mut res = results.into_inner().unwrap();
                    res.sort();
                    let ok = res.iter().filter(|r| r.1.contains(": OK")).count();
                    for (_, l) in &res {
                        println!("{l}");
                    }
                    println!("=> {ok}/{n} câu thành công, tổng {:.1} giây (đọc {} câu cùng lúc)", t0.elapsed().as_secs_f32(), parallel.max(1));
                }
                VoiceCmd::ViVoices => {
                    let vs = agentbot::voice::vi_voices()?;
                    println!("{}", if vs.is_empty() { "không thấy giọng ghi tiếng Việt".to_string() } else { vs.join("\n") });
                }
                VoiceCmd::Key => {
                    let k = rpassword::prompt_password("Dán key Gemini (gõ ẩn) rồi Enter: ")?;
                    agentbot::voice::save_key(&k)?;
                    println!("✓ đã lưu key Gemini (mã hoá trên máy)");
                }
                VoiceCmd::Setup { engine: _ } => {
                    println!("Giọng Gemini không cần cài: anh dán key Gemini trong app DCB (trang Hành vi bot → Giọng nói), rồi chạy: agentbot.exe voice use gemini");
                    println!("Thiết bị micro: {:?}", agentbot::voice::input_devices());
                    println!("Thiết bị loa: {:?}", agentbot::voice::output_devices());
                }
                VoiceCmd::Test { text, out } => {
                    let f = agentbot::tts::synth(&cfg, &text)?;
                    let dst = std::path::PathBuf::from(out);
                    std::fs::copy(&f, &dst)?;
                    let _ = std::fs::remove_file(&f);
                    println!("đã tạo {} ({} byte)", dst.display(), std::fs::metadata(&dst)?.len());
                }
            }
            Ok(())
        }
        Cmd::SendFile { to, path, text } => primary_cli::media(&to, "file", &path, &text),
        Cmd::SendImage { to, path, text } => primary_cli::media(&to, "image", &path, &text),
        Cmd::Ask { to, text, options } => primary_cli::ask(&to, &text, options),
        Cmd::SendTo { to, because, text, voice, group } => {
            if voice && config::Config::load()?.voice_engine.trim().is_empty() {
                anyhow::bail!("chưa bật giọng nói — gửi bằng chữ (bỏ --voice)");
            }
            primary_cli::send_to(&to, &because, &text, voice, group)
        }
        Cmd::Status { primary } => {
            let st = state::primary();
            if primary {
                println!("{}", match st { state::Primary::Armed => "armed", state::Primary::Busy => "busy", state::Primary::Asleep => "asleep" });
                return Ok(());
            }
            let cfg = config::Config::load()?;
            println!("Primary: {} ({})", cfg.primary, st.label());
            println!("Chủ bot: {}", cfg.owner_name.clone().unwrap_or_else(|| "chưa ghép".into()));
            println!("Brain: {} ({})", cfg.brain_dir.display(), if brain::available(&cfg) { "OK" } else { "không truy cập được" });
            println!("Tin chờ trong inbox: {}", inbox::pending().len());
            println!("Tin chờ gửi: {}", inbox::outbox_pending().len());
            println!("AgentBot: {}", match daemon::running_instance() { Some((k, pid)) => format!("đang chạy ({k}, PID {pid})"), None => "không chạy".into() });
            Ok(())
        }
        Cmd::Nag { cmd } => {
            match cmd {
                NagCmd::Add { group, mentions, text, at, every, max_minutes, voice, because } => {
                    let mut n = agentbot::nag::add(&group, &mentions, &text, &at, every, max_minutes, &because)?;
                    if voice {
                        n = agentbot::nag::set_voice(&n.id, true)?;
                        match agentbot::nag::prepare_voice(&n) {
                            Ok(p) => println!("Đã đọc sẵn giọng: {}", p.display()),
                            Err(e) => println!("Chưa đọc sẵn được giọng ({e}); lúc gửi DCB sẽ đọc lại, lỗi thì chỉ gửi chữ."),
                        }
                    }
                    println!("Đã tạo: {}", agentbot::nag::describe(&n));
                }
                NagCmd::List { all } => {
                    let v: Vec<_> = agentbot::nag::load().into_iter().filter(|n| all || n.state != "xong").collect();
                    if v.is_empty() {
                        println!("Không có lịch nhắc dai nào{}.", if all { "" } else { " đang chạy" });
                    }
                    for n in v {
                        println!("- {}", agentbot::nag::describe(&n));
                    }
                }
                NagCmd::Set { id, voice, no_voice } => {
                    anyhow::ensure!(voice != no_voice, "chọn --voice HOẶC --no-voice");
                    let n = agentbot::nag::set_voice(&id, voice)?;
                    if voice {
                        match agentbot::nag::prepare_voice(&n) {
                            Ok(p) => println!("Đã đọc sẵn giọng: {}", p.display()),
                            Err(e) => println!("Chưa đọc sẵn được giọng ({e}); lúc gửi DCB sẽ đọc lại, lỗi thì chỉ gửi chữ."),
                        }
                    }
                    println!("Đã sửa: {}", agentbot::nag::describe(&agentbot::nag::load().into_iter().find(|x| x.id == n.id).unwrap_or(n)));
                }
                NagCmd::Cancel { id } => {
                    let n = agentbot::nag::cancel(&id, "Primary (lệnh nag cancel)")?;
                    println!("Đã dừng: {}", agentbot::nag::describe(&n));
                }
            }
            Ok(())
        }
        Cmd::Schedule { cmd } => {
            let cfg = config::Config::load()?;
            brain::init(&cfg)?;
            match cmd {
                SchedCmd::Add { at, title, alarm, daily, weekly, every, max_minutes } => {
                    if daily && weekly {
                        anyhow::bail!("chọn --daily HOẶC --weekly");
                    }
                    let s = scheduler::add(&cfg, &title, &at, alarm, daily)?;
                    let s = if weekly || every.is_some() || max_minutes.is_some() {
                        scheduler::update(&cfg, &s.id, None, None, Some(weekly), every, max_minutes)?
                    } else {
                        s
                    };
                    println!("Đã hẹn {} lúc {} ({}). ID: {}", s.title, s.due_at().format("%H:%M %a %d/%m/%Y"), describe(&s), s.id);
                }
                SchedCmd::Set { id, title, daily, weekly, every, max_minutes } => {
                    let s = scheduler::update(&cfg, &id, title.as_deref(), daily, weekly, every, max_minutes)?;
                    println!("Đã sửa {}: {} lúc {} ({})", s.id, s.title, s.due_at().format("%H:%M %a %d/%m/%Y"), describe(&s));
                }
                SchedCmd::List => {
                    for s in scheduler::list(&cfg) {
                        println!("{}  {}  {:<9} {} [{}]", s.id, s.due_at().format("%Y-%m-%d %a %H:%M"), s.state, s.title, describe(&s));
                    }
                }
                SchedCmd::Cancel { id } => {
                    scheduler::cancel(&cfg, &id)?;
                    println!("Đã huỷ {id}");
                }
            }
            Ok(())
        }
        Cmd::Delegate { agent, prompt, prompt_file } => {
            let task = match (prompt, prompt_file) {
                (Some(p), _) => p,
                (None, Some(f)) => std::fs::read_to_string(f)?,
                _ => bail!("cần --prompt hoặc --prompt-file"),
            };
            let cfg = config::Config::load()?;
            let r = rt()?.block_on(agents::delegate(&cfg, &agent, &task))?;
            println!("{r}");
            Ok(())
        }
        Cmd::Joblog { agent, prompt, result, source } => {
            let cfg = config::Config::load()?;
            brain::joblog(&cfg, &agent, &source, &prompt, &result);
            println!("đã ghi nhật ký");
            Ok(())
        }
        Cmd::GroupMessages { group, since, until, limit } => {
            let cfg = config::Config::load()?;
            let found = groups::resolve(&cfg, &group);
            match found.len() {
                0 => bail!("không có group nào khớp \"{group}\" trong danh sách được đọc ({} group). Anh cần chọn group bằng lệnh /groups trên Zalo.", cfg.groups_allowed.len()),
                1 => {}
                _ => {
                    println!("Có {} group khớp, cần hỏi anh chọn:", found.len());
                    for (i, g) in found.iter().enumerate() {
                        println!("{}. {}", i + 1, g.name);
                    }
                    return Ok(());
                }
            }
            let g = found[0];
            let s = match since { Some(s) => scheduler_parse_past(&s)?, None => chrono::Local::now().timestamp_millis() - 24 * 3600 * 1000 };
            let u = match until { Some(s) => scheduler_parse_past(&s)?, None => i64::MAX };
            let msgs = groups::read(&g.id, s, u, limit)?;
            print!("{}", groups::render_quoted(&g.name, &msgs));
            println!("({} tin)", msgs.len());
            Ok(())
        }
        Cmd::Config { cmd } => {
            let mut cfg = config::Config::load()?;
            match cmd {
                CfgCmd::Show => println!("{}", toml::to_string_pretty(&cfg)?),
                CfgCmd::Set { key, value } => {
                    match key.as_str() {
                        "primary_session" => cfg.primary_session = if matches!(value.as_str(), "" | "none" | "off") { None } else { Some(value.clone()) },
                        "zalo_reminder" => cfg.zalo_reminder = matches!(value.as_str(), "on" | "true" | "1"),
                        "brain_dir" => cfg.brain_dir = value.clone().into(),
                        "primary" if value == "claude-desktop" || value == "antigravity" => cfg.primary = value.clone(),
                        "fallback_model" => cfg.fallback_model = value.clone(),
                        "researcher_model" => cfg.researcher_model = value.clone(),
                        "quick_model" => cfg.quick_model = value.clone(),
                        "agy_project" => cfg.agy_project = if matches!(value.as_str(), "none" | "off") { String::new() } else { value.trim().to_string() },
                        "bot_phone" => cfg.bot_phone = Some(value.clone()),
                        "weather_city" => {
                            if matches!(value.trim(), "" | "none" | "off") {
                                cfg.weather_city.clear();
                                cfg.weather_lat = None;
                                cfg.weather_lon = None;
                                println!("đã tắt thời tiết trên HUD");
                            } else {
                                let p = agentbot::weather::geocode(&value)?;
                                println!("tìm thấy: {} ({}) — {:.4}, {:.4}", p.name, p.region, p.lat, p.lon);
                                cfg.weather_city = p.name;
                                cfg.weather_lat = Some(p.lat);
                                cfg.weather_lon = Some(p.lon);
                                match agentbot::weather::current_line(&cfg.weather_city, p.lat, p.lon, &cfg.weather_units) {
                                    Some(l) => println!("thời tiết bây giờ: {l}"),
                                    None => println!("(chưa lấy được thời tiết lúc này; HUD sẽ thử lại)"),
                                }
                            }
                        }
                        "weather_lat" => {
                            let v: f64 = value.trim().parse()?;
                            anyhow::ensure!((-90.0..=90.0).contains(&v), "vĩ độ phải trong -90..90");
                            cfg.weather_lat = Some(v);
                        }
                        "weather_lon" => {
                            let v: f64 = value.trim().parse()?;
                            anyhow::ensure!((-180.0..=180.0).contains(&v), "kinh độ phải trong -180..180");
                            cfg.weather_lon = Some(v);
                        }
                        "weather_units" => {
                            anyhow::ensure!(matches!(value.as_str(), "metric" | "imperial"), "weather_units: metric | imperial");
                            cfg.weather_units = value.clone();
                        }
                        "voice_language" => {
                            anyhow::ensure!(value.len() >= 2 && value.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'), "voice_language: mã ngôn ngữ, vd vi-VN, en-US");
                            cfg.voice_language = value.clone();
                        }
                        "rude_after_tags" => cfg.rude_after_tags = value.parse()?,
                        "ack_react" => cfg.ack_react = value.clone(),
                        "alarm_fast_secs" => cfg.alarm_fast_secs = value.parse::<u64>()?.max(30),
                        "alarm_fast_minutes" => cfg.alarm_fast_minutes = value.parse()?,
                        "alarm_slow_secs" => cfg.alarm_slow_secs = value.parse::<u64>()?.max(30),
                        "alarm_max_minutes" => cfg.alarm_max_minutes = value.parse::<u64>()?.clamp(1, 24 * 60),
                        "typing" => cfg.typing = matches!(value.as_str(), "on" | "true" | "1"),
                        "hud_rgb" => cfg.hud_rgb = matches!(value.as_str(), "on" | "true" | "1"),
                        "update_check" => cfg.update_check = matches!(value.as_str(), "on" | "true" | "1"),
                        "update_notify_zalo" => cfg.update_notify_zalo = matches!(value.as_str(), "on" | "true" | "1"),
                        "update_repo" => {
                            anyhow::ensure!(agentbot::update::valid_repo(value.trim()), "update_repo: dạng chủ/tên-repo, vd s4jntz/Tro-Ly-Zalo-Multi-CLI");
                            cfg.update_repo = value.trim().to_string();
                        }
                        "sentry_voice" => cfg.sentry_voice = matches!(value.as_str(), "on" | "true" | "1"),
                        "ezviz_dual" => cfg.ezviz_dual = value.trim().to_string(),
                        "group_swear_guard" => cfg.group_swear_guard = matches!(value.as_str(), "on" | "true" | "1"),
                        "guest_in_groups" => cfg.guest_in_groups = matches!(value.as_str(), "on" | "true" | "1"),
                        "swear_mode" => {
                            anyhow::ensure!(matches!(value.as_str(), "ai" | "script"), "swear_mode: ai | script");
                            cfg.swear_mode = value.clone();
                        }
                        // cau dau cua chuoi chui lai
                        "swear_reply" => {
                            cfg.swear_reply = value.clone();
                            if cfg.swear_replies.is_empty() {
                                cfg.swear_replies.push(value.clone());
                            } else {
                                cfg.swear_replies[0] = value.clone();
                            }
                        }
                        // ca chuoi, ngan bang "|"; "default" = ve danh sach mac dinh
                        "swear_replies" => {
                            cfg.swear_replies = if value == "default" {
                                config::default_swear_replies()
                            } else {
                                value.split('|').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect()
                            };
                            anyhow::ensure!(!cfg.swear_replies.is_empty(), "danh sách câu trống");
                        }
                        "telegram_owner_id" | "telegram_owner_name" => bail!("Telegram chỉ được ghép bằng mã 6 số (nút trong app hoặc `agentbot telegram pair`)"),
                        "owner_uid" => bail!("chủ bot chỉ được ghép bằng mã 6 số (nút trong app hoặc lệnh `agentbot pair`)"),
                        k => bail!("không đặt được '{k}' bằng lệnh này"),
                    }
                    cfg.save()?;
                    println!("đã lưu {key}");
                }
            }
            Ok(())
        }
        Cmd::Guest { cmd } => {
            use agentbot::config::{Config, Guest};
            let mut cfg = Config::load()?;
            match cmd {
                GuestCmd::List => {
                    if cfg.guests.is_empty() {
                        println!("(chưa có khách)");
                    }
                    for g in &cfg.guests {
                        let lim = if g.daily_limit == 0 { agentbot::guest::DEFAULT_LIMIT } else { g.daily_limit };
                        println!("{} {} — {} | hôm nay {}/{} câu | gửi file: {} | lệnh anh: {}", g.uid, g.name, if g.enabled { "ĐANG BẬT" } else { "tắt" }, agentbot::guest::used_today(&g.uid), lim, if g.files { "có" } else { "không" }, g.added_by);
                    }
                }
                GuestCmd::Add { uid, name, limit, no_files, on, because } => {
                    primary_cli::owner_order(&because)?;
                    anyhow::ensure!(uid.chars().all(|c| c.is_ascii_digit()) && uid.len() >= 6, "uid phải là số uid Zalo");
                    anyhow::ensure!(!cfg.is_owner(&uid), "đây là nick của anh");
                    anyhow::ensure!(!cfg.guests.iter().any(|g| g.uid == uid), "khách {uid} đã có, dùng guest on/off");
                    cfg.guests.push(Guest { uid: uid.clone(), name: name.clone(), enabled: on, daily_limit: limit, files: !no_files, added_by: because.clone() });
                    cfg.save()?;
                    agentbot::paths::log_line("security.log", &format!("Thêm khách tra cứu {name} ({uid}), {} (lệnh anh {because})", if on { "bật luôn" } else { "chưa bật" }));
                    println!("đã thêm khách {name} ({uid}) — {}", if on { "ĐANG BẬT" } else { "chưa bật (guest on để bật)" });
                }
                GuestCmd::On { uid, because } => {
                    primary_cli::owner_order(&because)?;
                    let g = cfg.guests.iter_mut().find(|g| g.uid == uid).ok_or_else(|| anyhow::anyhow!("không có khách {uid}"))?;
                    g.enabled = true;
                    let n = g.name.clone();
                    cfg.save()?;
                    agentbot::paths::log_line("security.log", &format!("Bật khách tra cứu {n} ({uid}) (lệnh anh {because})"));
                    println!("đã bật khách {n}");
                }
                GuestCmd::Off { uid } => {
                    let g = cfg.guests.iter_mut().find(|g| g.uid == uid).ok_or_else(|| anyhow::anyhow!("không có khách {uid}"))?;
                    g.enabled = false;
                    let n = g.name.clone();
                    cfg.save()?;
                    agentbot::paths::log_line("security.log", &format!("Tắt khách tra cứu {n} ({uid})"));
                    println!("đã tắt khách {n}");
                }
                GuestCmd::Remove { uid, because } => {
                    primary_cli::owner_order(&because)?;
                    let before = cfg.guests.len();
                    cfg.guests.retain(|g| g.uid != uid);
                    anyhow::ensure!(cfg.guests.len() < before, "không có khách {uid}");
                    cfg.save()?;
                    agentbot::paths::log_line("security.log", &format!("Xoá khách tra cứu {uid} (lệnh anh {because})"));
                    println!("đã xoá khách {uid}");
                }
                GuestCmd::Ask { name, text, download } => {
                    let g = Guest { uid: "test".into(), name, enabled: true, daily_limit: 0, files: true, added_by: String::new() };
                    if let Some(w) = agentbot::guest::blocked(&cfg, &text) {
                        println!("[chặn: {w}]\n{}", agentbot::guest::block_reply(&cfg));
                        return Ok(());
                    }
                    let (r, steps) = agentbot::guest::answer(&cfg, &g, &text);
                    for s in steps {
                        println!("[{s}]");
                    }
                    let a = r?;
                    println!("{}", a.text);
                    if let Some(u) = a.file_url {
                        println!("[FILE: {u}] muốn file: {}", agentbot::guest::wants_file(&text));
                        if download {
                            match agentbot::guest::download("test", &u) {
                                Ok(p) => println!("[đã tải: {} ({} byte)]", p.display(), std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0)),
                                Err(e) => println!("[không tải được: {e}]"),
                            }
                        }
                    }
                }
            }
            Ok(())
        }
        Cmd::Retort { kind, name, text, round, models } => {
            if models {
                println!("{}", agentbot::retort::models()?.join("\n"));
                return Ok(());
            }
            let cfg = config::Config::load()?;
            let k = if kind == "polite" { agentbot::retort::Kind::Polite } else { agentbot::retort::Kind::Rude };
            let ctx = agentbot::retort::Ctx { their_name: name, their_text: text, recent: vec![], round, said: vec![] };
            let t = std::time::Instant::now();
            let (r, steps) = agentbot::retort::write_traced(&cfg, k, &ctx, std::time::Duration::from_secs(12));
            for s in steps {
                println!("  · {s}");
            }
            match r {
                Ok(l) => println!("[AI {:.1}s] {l}", t.elapsed().as_secs_f32()),
                Err(e) => println!("[dùng câu soạn sẵn sau {:.1}s] {e}", t.elapsed().as_secs_f32()),
            }
            Ok(())
        }
        Cmd::Simulate { text, from_uid, name, group, tag_bot } => {
            let cfg = config::Config::load()?;
            let uid = if from_uid.is_empty() { cfg.owner_uid.clone().unwrap_or_else(|| "SIM-OWNER".into()) } else { from_uid };
            let (text, mentions) = if tag_bot {
                let tag = "@DCB";
                (format!("{tag} {text}"), vec![(daemon::SIM_BOT_UID.to_string(), 0usize, tag.encode_utf16().count())])
            } else {
                (text, vec![])
            };
            let m = daemon::SimMsg { from_uid: uid, from_name: name, text, group_id: group, mentions, content: None, msg_type: None };
            let p = daemon::sim_dir().join(format!("{}-{}.json", chrono::Local::now().format("%H%M%S%3f"), rand::random::<u16>()));
            paths::write_atomic(&p, &serde_json::to_vec(&m)?)?;
            println!("đã gửi tin giả lập");
            Ok(())
        }
        Cmd::Diag => rt()?.block_on(diag()),
        Cmd::Zalo { cmd: ZaloCmd::Inbox { days } } => {
            let since = (chrono::Local::now() - chrono::Duration::days(days)).timestamp_millis();
            let t = agentbot::groups::dm_threads(since);
            if t.is_empty() {
                println!("Không có ai nhắn riêng cho nick bot trong {days} ngày qua (bot chỉ lưu từ khi có tính năng, kèm tin Zalo gửi lại lúc kết nối).");
            }
            for (uid, name, n, last) in t {
                let when = last.as_ref().and_then(|m| chrono::DateTime::from_timestamp_millis(m.ts_ms)).map(|d| d.with_timezone(&chrono::Local).format("%d/%m %H:%M").to_string()).unwrap_or_default();
                println!("{} (uid {uid}) — {n} tin, mới nhất {when}", if name.is_empty() { "?" } else { &name });
            }
            Ok(())
        }
        Cmd::Zalo { cmd: ZaloCmd::Chat { who, days, limit } } => {
            let since = (chrono::Local::now() - chrono::Duration::days(days)).timestamp_millis();
            let q = who.trim().to_lowercase();
            let t = agentbot::groups::dm_threads(since);
            let hits: Vec<_> = t.iter().filter(|(uid, name, ..)| *uid == who.trim() || name.to_lowercase() == q).collect();
            let hits = if hits.is_empty() { t.iter().filter(|(_, name, ..)| name.to_lowercase().contains(&q)).collect() } else { hits };
            match hits.as_slice() {
                [] => anyhow::bail!("không thấy tin riêng nào từ \"{who}\" trong {days} ngày qua (xem `agentbot.exe zalo inbox`)"),
                [(uid, name, ..)] => {
                    let msgs = agentbot::groups::read(&agentbot::groups::dm_key(uid), since, i64::MAX, limit)?;
                    print!("{}", agentbot::groups::render_dm(if name.is_empty() { uid } else { name }, &msgs));
                    Ok(())
                }
                many => anyhow::bail!("\"{who}\" khớp nhiều người: {}", many.iter().map(|(u, n, ..)| format!("{n} ({u})")).collect::<Vec<_>>().join(", ")),
            }
        }
        Cmd::Zalo { cmd } => {
            let (op, arg) = match cmd {
                ZaloCmd::Inbox { .. } | ZaloCmd::Chat { .. } => unreachable!(),
                ZaloCmd::Contacts { filter } => ("contacts", filter.unwrap_or_default()),
                ZaloCmd::Groups => ("groups", String::new()),
                ZaloCmd::User { who } => ("user", who),
                ZaloCmd::Group { which } => ("group", which),
                ZaloCmd::V2t { url } => ("v2t", url),
                ZaloCmd::Me => ("me", String::new()),
                ZaloCmd::Reminders => ("reminders", String::new()),
                ZaloCmd::ReminderRm { ids } => ("reminder-rm", ids),
                ZaloCmd::SetName { name, because } => ("set-name", serde_json::json!({"name": name, "because": because}).to_string()),
                ZaloCmd::History { last_id } => ("history", last_id),
                ZaloCmd::VoiceUpload { path } => ("voice-upload", path),
            };
            print!("{}", agentbot::zrpc::call(op, &arg)?);
            Ok(())
        }
        Cmd::Kb { cmd } => {
            use agentbot::kb;
            let cfg = config::Config::load()?;
            match cmd {
                KbCmd::List => print!("{}", kb::index(&cfg)),
                KbCmd::Due => {
                    let v: Vec<_> = kb::list(&cfg).into_iter().filter(|e| e.due && !e.pending).collect();
                    if v.is_empty() {
                        println!("(không có mục nào đến hạn xem lại)");
                    }
                    for e in v {
                        println!("{} — xem lại: {} · nguồn: {}", e.rel, e.review, e.source);
                    }
                }
                KbCmd::Add { name, file, direct, because, why } => {
                    let text = std::fs::read_to_string(&file)?;
                    let name = name.trim().trim_start_matches(&format!("{}/", kb::PENDING)).to_string();
                    let rel = if direct {
                        if because.trim().is_empty() {
                            anyhow::bail!("--direct chỉ dùng khi anh trực tiếp dạy: cần --because <id tin của anh>");
                        }
                        name
                    } else {
                        if name.contains('/') {
                            anyhow::bail!("mục chờ duyệt chỉ là tên file (vd x.md); mục riêng tư thì anh duyệt xong mới chuyển vào rieng/");
                        }
                        format!("{}/{name}", kb::PENDING)
                    };
                    // --because <id tin "KB nạp"> de trang KB tren HUD hien tien trinh
                    let who = if direct {
                        format!("Primary (anh dạy, tin {})", because.trim())
                    } else if !because.trim().is_empty() {
                        format!("Primary (tự tìm, chờ duyệt, nạp từ tin {})", because.trim())
                    } else {
                        "Primary (tự tìm, chờ duyệt)".to_string()
                    };
                    kb::save(&cfg, &rel, &text, &who, &why)?;
                    println!("đã ghi {rel}");
                }
                KbCmd::Approve { rel, because } => println!("đã duyệt → {}", kb::approve(&cfg, &rel, &format!("Primary theo lệnh anh (tin {})", because.trim()))?),
                KbCmd::Reject { rel, because, why } => {
                    kb::reject(&cfg, &rel, &format!("Primary theo lệnh anh (tin {})", because.trim()), &why)?;
                    println!("đã bỏ {rel}");
                }
            }
            Ok(())
        }
        Cmd::Task { cmd } => {
            use agentbot::memstore as ms;
            let cfg = config::Config::load()?;
            match cmd {
                TaskCmd::Add { text, msg, agent, status } => {
                    let t = ms::task_add(&cfg, &text, &msg, &agent, &status)?;
                    println!("đã thêm {}", ms::render_task(&t, false));
                }
                TaskCmd::Update { id, status, note, agent } => {
                    let t = ms::task_update(&cfg, &id, status.as_deref(), &note, agent.as_deref())?;
                    println!("đã cập nhật {}", ms::render_task(&t, false));
                }
                TaskCmd::List { all } => {
                    let v = if all { ms::load_tasks(&cfg) } else { ms::open_tasks(&cfg) };
                    if v.is_empty() {
                        println!("(không có việc{})", if all { "" } else { " chưa xong" });
                    }
                    for t in v {
                        println!("{}", ms::render_task(&t, false));
                    }
                }
                TaskCmd::Show { id } => match ms::load_tasks(&cfg).into_iter().find(|t| t.id == id.trim()) {
                    Some(t) => println!("{}", ms::render_task(&t, true)),
                    None => anyhow::bail!("không có task {id}"),
                },
                TaskCmd::Migrate => println!("đã chuyển {} việc từ viec-dang-cho.md (file cũ đổi tên thành viec-dang-cho.old.md)", ms::migrate_old(&cfg)?),
            }
            Ok(())
        }
        Cmd::Note { because, text } => {
            let cfg = config::Config::load()?;
            agentbot::memstore::note(&cfg, &because, &text)?;
            println!("đã ghi vào ghi-nho.md");
            Ok(())
        }
        Cmd::Restore { install } => {
            let cfg = config::Config::load()?;
            let items = if install {
                agentbot::restore::install(&cfg, &mut |l| println!("{l}"))
            } else {
                agentbot::restore::check(&cfg)
            };
            print!("{}", agentbot::restore::render(&items));
            Ok(())
        }
        Cmd::Backup { full } => {
            let cfg = config::Config::load()?;
            println!("đã sao lưu bộ cài đặt vào {}", agentbot::restore::backup(&cfg)?.display());
            if full {
                agentbot::restore::backup_apps(&cfg, &mut |l| println!("{l}"))?;
            }
            Ok(())
        }
        Cmd::BackupJob { cmd } => {
            use agentbot::backup;
            let jobs = backup::load_jobs();
            match cmd {
                BackupCmd::List => {
                    if jobs.is_empty() {
                        println!("Chưa có bản sao lưu nào (thêm trong app DCB, tab Sao lưu).");
                    }
                    let st = backup::load_status();
                    let tasks = backup::tasks();
                    for j in &jobs {
                        println!("{} [{}] {}", j.name, j.id, if j.enabled { "bật" } else { "TẮT" });
                        println!("  nguồn: {} | nơi lưu: {} | lịch: {} | {}", j.sources_text(), j.dest_text(), j.sched_text(), j.keep_text());
                        if let Some(t) = tasks.get(&backup::task_name(&j.id)) {
                            println!("  Task Scheduler: {} | lần tới {} | lần trước {} ({})", t.state, t.next, t.last, t.result_text());
                        }
                        match st.get(&j.id) {
                            Some(s) => println!("  lần chạy gần nhất {}: {} {}{}", s.at, if s.ok { "OK" } else { "LỖI" }, s.msg, if s.file.is_empty() { String::new() } else { format!(" → {}", s.file) }),
                            None => println!("  chưa chạy lần nào"),
                        }
                    }
                }
                BackupCmd::Run { which } => {
                    let w = which.trim();
                    let j = jobs.iter().find(|j| j.id == w).or_else(|| jobs.iter().find(|j| j.name.to_lowercase() == w.to_lowercase())).ok_or_else(|| anyhow::anyhow!("không có bản sao lưu \"{w}\" (xem `agentbot backup-job list`)"))?;
                    println!("Đang sao lưu \"{}\"…", j.name);
                    let s = backup::run(&j.id, &|m| if !m.is_empty() { println!("  {m}") })?;
                    println!("✓ {} → {}", s.msg, s.file);
                }
                BackupCmd::AddGdrive { name, folder, keep } => {
                    let j = backup::ensure_gdrive_job(&name, &folder, keep)?;
                    println!("✓ {} [{}] | nơi lưu: {} | {} | {}", j.name, j.id, j.dest_text(), j.sched_text(), j.keep_text());
                }
            }
            Ok(())
        }
        Cmd::Prewipe => {
            let cfg = config::Config::load()?;
            println!("SAO LƯU TRƯỚC KHI CÀI LẠI WINDOWS");
            println!("Két bí mật dùng chung MẬT KHẨU FILE NÉN anh đặt trong app DCB (tab Sao lưu). Cài Win xong, KhoiPhuc.cmd hỏi đúng mật khẩu này.");
            let pw = agentbot::vault::confirm_shared()?;
            let todo = agentbot::restore::prewipe(&cfg, &pw, &mut |l| println!("{l}"))?;
            println!("\nXONG. Sau khi cài Win: chép thư mục {} về máy, chạy KhoiPhuc.cmd, nhập mật khẩu két.", agentbot::restore::setup_dir(&cfg).display());
            println!("Những thứ anh vẫn phải tự đăng nhập lại:");
            for (i, t) in todo.iter().enumerate() {
                println!("  {}. {t}", i + 1);
            }
            Ok(())
        }
        Cmd::Telegram { cmd } => {
            let mut cfg = config::Config::load()?;
            match cmd {
                TelegramCmd::Token => {
                    let t = rpassword::prompt_password("Dán token bot Telegram (gõ ẩn) rồi Enter: ")?;
                    agentbot::telegram::save_token(&t)?;
                    match rt()?.block_on(agentbot::telegram::get_me(t.trim())) {
                        Ok(u) => println!("✓ đã lưu token, bot @{u}. Tiếp theo: agentbot telegram pair (hoặc nút trong app)"),
                        Err(e) => println!("đã lưu token nhưng chưa kiểm tra được với Telegram: {e}"),
                    }
                }
                TelegramCmd::Pair => {
                    if cfg.owner_uid.is_none() {
                        bail!("ghép nick Zalo chính trước");
                    }
                    if agentbot::telegram::token().is_none() {
                        bail!("chưa có token: chạy `agentbot telegram token` trước");
                    }
                    if cfg.telegram_owner_id.is_some() {
                        bail!("đã ghép Telegram rồi; muốn ghép lại thì `agentbot telegram unpair` trước");
                    }
                    let code = agentbot::telegram::new_pair_code();
                    println!("Mã ghép Telegram: {code} (hết hạn sau 10 phút). Trên Telegram mở bot, nhắn: /start {code}");
                }
                TelegramCmd::Status => {
                    match agentbot::telegram::token() {
                        None => println!("token: chưa có"),
                        Some(t) => match rt()?.block_on(agentbot::telegram::get_me(&t)) {
                            Ok(u) => println!("token: có, bot @{u}"),
                            Err(e) => println!("token: có, nhưng Telegram báo lỗi: {e}"),
                        },
                    }
                    match (cfg.telegram_owner_id, &cfg.telegram_owner_name) {
                        (Some(id), n) => println!("đã ghép: {} (id {id})", n.clone().unwrap_or_default()),
                        _ => println!("chưa ghép tài khoản Telegram của anh"),
                    }
                }
                TelegramCmd::Unpair => {
                    cfg.telegram_owner_id = None;
                    cfg.telegram_owner_name = None;
                    cfg.save()?;
                    agentbot::paths::log_line("security.log", "Đã bỏ ghép Telegram của anh (lệnh tại máy)");
                    println!("đã bỏ ghép Telegram");
                }
                TelegramCmd::ClearToken => {
                    agentbot::telegram::clear_token();
                    println!("đã xoá token Telegram");
                }
            }
            Ok(())
        }
        Cmd::Vault { cmd } => {
            let cfg = config::Config::load()?;
            match cmd {
                VaultCmd::Export { file } => {
                    let f = file.map(std::path::PathBuf::from).unwrap_or_else(|| agentbot::vault::vault_path(&cfg));
                    let pw = agentbot::vault::confirm_shared()?;
                    let names = agentbot::vault::export(&pw, &f)?;
                    println!("đã tạo két {} ({} mục, đã mở thử lại được)", f.display(), names.len());
                }
                VaultCmd::Import { file, force } => {
                    let f = file.map(std::path::PathBuf::from).unwrap_or_else(|| agentbot::vault::vault_path(&cfg));
                    for lan in 1..=3 {
                        let pw = agentbot::vault::ask_password(false)?;
                        if pw.is_empty() {
                            println!("bỏ qua két (sẽ quét QR Zalo lại trong app)");
                            return Ok(());
                        }
                        match agentbot::vault::import(&pw, &f, force) {
                            Ok((wrote, kept, when)) => {
                                println!("✓ mở két tạo lúc {when}: ghi lại {} mục{}", wrote.len(), if kept.is_empty() { String::new() } else { format!(", giữ nguyên {} mục đã có", kept.len()) });
                                // mat khau vua mo duoc ket = mat khau file nen: luu lai (DPAPI may moi) de lich sao luu chay tiep
                                match agentbot::backup::pass::adopt(&pw) {
                                    Ok(true) => println!("✓ đã đặt lại mật khẩu file nén từ két (lịch sao lưu mã hoá chạy tiếp được)"),
                                    Ok(false) => {}
                                    Err(e) => println!("chưa đặt lại được mật khẩu file nén: {e:#} — tạo trong app DCB, tab Sao lưu"),
                                }
                                return Ok(());
                            }
                            Err(e) if lan < 3 => println!("✗ {e:#} — thử lại ({lan}/3)"),
                            Err(e) => return Err(e),
                        }
                    }
                }
            }
            Ok(())
        }
        Cmd::MemIndex => {
            let cfg = config::Config::load()?;
            print!("{}", agentbot::memstore::rebuild_index(&cfg));
            Ok(())
        }
        Cmd::Persona { cmd } => {
            let cfg = config::Config::load()?;
            match cmd {
                PersonaCmd::Show => {
                    let p = persona::load(&cfg);
                    println!(
                        "Tên: {}\n\nTính cách:\n{}\n\nHọc từ anh:\n{}\n\nKỹ năng đã luyện:\n{}",
                        p.name,
                        p.traits,
                        if p.learned.is_empty() { "(chưa có)" } else { &p.learned },
                        if p.skills.is_empty() { "(chưa có)" } else { &p.skills }
                    );
                }
                PersonaCmd::Name { name } => println!("Đã đổi tên bot: {}", persona::set_name(&name)?),
                PersonaCmd::Set { text } => {
                    persona::set_traits(&text)?;
                    println!("Đã lưu tính cách mới");
                }
                PersonaCmd::Learn { text } => {
                    persona::learn(&text)?;
                    println!("Đã ghi nhớ");
                }
                PersonaCmd::Skill { text, remove } => match (text, remove) {
                    (Some(t), None) => {
                        persona::skill(&t)?;
                        println!("Đã ghi kỹ năng");
                    }
                    (None, Some(r)) => println!("{}", if persona::skill_remove(&r)? { "Đã xoá kỹ năng" } else { "Không có kỹ năng khớp" }),
                    _ => anyhow::bail!("dùng --text \"...\" hoặc --remove \"chủ đề\""),
                },
                PersonaCmd::Reset => {
                    persona::reset_traits()?;
                    println!("Đã về tính cách mặc định");
                }
            }
            Ok(())
        }
        Cmd::Hook { event } => {
            // khong bao gio lam hong compact: nuot moi loi
            if let Err(e) = memory_hooks::run(&event) {
                paths::log_line("hooks.log", &format!("hook {event} lỗi: {e}"));
            }
            Ok(())
        }
        Cmd::Agents => {
            let cfg = config::Config::load()?;
            let list = rt()?.block_on(agents::detect_and_cache());
            for a in &list {
                let st = if a.ready { "sẵn sàng" } else if a.installed { "đã cài, chưa sẵn sàng" } else { "chưa cài" };
                println!("{:<15} {:<22} {}", a.id, st, a.note);
            }
            println!("\nPrimary đang chọn: {}  (đổi: agentbot config set primary claude-desktop|antigravity)", cfg.primary);
            Ok(())
        }
        Cmd::PrimarySetup => {
            paths::ensure_all()?;
            let cfg = config::Config::load()?;
            brain::init(&cfg)?;
            agentbot::restore::write_primary_cfg(&cfg)?;
            println!("✓ brain: {}", cfg.brain_dir.display());
            println!("✓ {}", paths::root().join("CLAUDE.md").display());
            println!("✓ {}", paths::root().join(".claude").join("settings.json").display());
            println!("\nPrimary: {}\n", cfg.primary);
            println!("{}", agentbot::restore::primary_setup_text(&cfg));
            Ok(())
        }
        Cmd::Login => {
            paths::ensure_all()?;
            let saved = rt()?.block_on(async { zalo::login_qr::ZaloLogin::new()?.login(&ConsoleProgress, 5).await })?;
            println!("Đăng nhập xong: {}. Phiên đã lưu (đã mã hoá trên máy).", saved.display_name);
            Ok(())
        }
    }
}

struct DiagProgress(std::sync::atomic::AtomicBool);
impl zalo::login_qr::Progress for DiagProgress {
    fn status(&self, _s: &str) {}
    fn qr_ready(&self, png: &[u8]) {
        println!("• Tạo mã QR: OK ({} byte PNG)", png.len());
        self.0.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

async fn diag() -> Result<()> {
    use std::sync::Arc;
    let jar = Arc::new(reqwest_cookie_store::CookieStoreMutex::new(Default::default()));
    let http = zalo::session::client(&jar, zalo::session::USER_AGENT)?;
    match zalo::session::detect_api_version(&http).await {
        Ok((t, v)) => println!("• API Zalo Web: type {t}, version {v}"),
        Err(e) => println!("• API version: LỖI {e} (sẽ dùng mặc định 30/695)"),
    }
    let p = Arc::new(DiagProgress(Default::default()));
    let login = zalo::login_qr::ZaloLogin::new()?;
    let p2 = Arc::clone(&p);
    let r = tokio::time::timeout(std::time::Duration::from_secs(20), async move { login.login(p2.as_ref(), 1).await }).await;
    if !p.0.load(std::sync::atomic::Ordering::SeqCst) {
        println!("• Tạo mã QR: LỖI {:?}", r.err().map(|_| "quá thời gian".to_string()).or_else(|| None));
    }
    println!("• Antigravity: {}", agents::agy_path().map(|p| p.display().to_string()).unwrap_or_else(|| "không thấy".into()));
    println!("• Claude Desktop đang chạy: {}", agents::claude_desktop_running());
    Ok(())
}

fn scheduler_parse_past(s: &str) -> Result<i64> {
    let s = s.trim();
    for f in ["%Y-%m-%d %H:%M", "%Y-%m-%d %H:%M:%S", "%d/%m/%Y %H:%M", "%Y-%m-%d"] {
        if let Ok(n) = chrono::NaiveDateTime::parse_from_str(s, f).or_else(|_| chrono::NaiveDate::parse_from_str(s, f).map(|d| d.and_hms_opt(0, 0, 0).unwrap())) {
            use chrono::TimeZone;
            if let Some(d) = chrono::Local.from_local_datetime(&n).single() {
                return Ok(d.timestamp_millis());
            }
        }
    }
    bail!("không hiểu thời gian '{s}'")
}

fn describe(s: &scheduler::Schedule) -> String {
    let mut v = vec![if s.alarm { "báo thức".to_string() } else { "nhắc".to_string() }];
    if s.daily {
        v.push("hằng ngày".into());
    }
    if s.weekly {
        v.push("hằng tuần".into());
    }
    if let Some(e) = s.every_secs {
        v.push(format!("nhắc lại mỗi {e} giây"));
    }
    if let Some(m) = s.max_minutes {
        v.push(format!("tối đa {m} phút"));
    }
    v.join(", ")
}
