//! Tách từ main.rs (t113 P4: chia file lớn, không đổi hành vi).
#![allow(unused_imports)]
use super::*;

#[derive(Parser)]
#[command(name = "agentbot", version, about = "AgentBot: trợ lý qua Zalo, điều phối Claude Desktop / Antigravity")]
pub(super) struct Cli {
    #[command(subcommand)]
    pub(super) cmd: Cmd,
}

#[derive(Subcommand)]
pub(super) enum BusyCmd {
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
pub(super) enum SentryCmd {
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
pub(super) enum ContactsCmd {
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
pub(super) enum GwebCmd {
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
pub(super) enum Cmd {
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
    /// Mở HUD của DCB (tự chạy nếu chưa chạy)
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
    /// [Primary] Gửi sticker cho anh: theo từ khoá (--keyword), hoặc đúng 1 sticker (--id, lấy từ dòng "[sticker] id=…" trong inbox)
    Sticker {
        #[arg(long, default_value = "")]
        to: String,
        #[arg(long, default_value = "")]
        keyword: String,
        #[arg(long)]
        id: Option<i64>,
        #[arg(long)]
        cate: Option<i64>,
        #[arg(long = "type")]
        kind: Option<i64>,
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
    /// Plugin DLL (t113): list | reload <tên> | rollback <tên> | enable <tên> | disable <tên> | load <file.dll> [--yes]
    Plugins {
        #[arg(value_parser = ["list", "reload", "rollback", "enable", "disable", "load", "unlock"], default_value = "list")]
        action: String,
        /// tên plugin, hoặc đường dẫn DLL với load
        target: Option<String>,
        /// load: đồng ý nạp DLL nằm ngoài <thư mục app>\plugins và ngoài thư mục build của dev
        #[arg(long)]
        yes: bool,
    },
    /// (nội bộ) kiểm định 1 plugin DLL trong tiến trình riêng — DCB tự gọi trước khi nạp bản mới
    #[command(hide = true)]
    PluginCheck {
        /// chi doc ten + phien ban (T142 B6), khong goi lenh
        #[arg(long)]
        manifest_only: bool,
        #[arg(long)]
        dll: std::path::PathBuf,
        #[arg(long)]
        name: String,
        #[arg(long)]
        out: std::path::PathBuf,
    },
    /// Watchdog: task Windows chạy DCB.exe --watchdog mỗi 2 phút; DCB chết bất thường → tự chạy lại ngầm (t113)
    Watchdog {
        #[arg(value_parser = ["install", "remove", "status"], default_value = "status")]
        action: String,
    },
    /// Lệnh do plugin DLL khai (vd `agentbot.exe hello anh`)
    #[command(external_subcommand)]
    External(Vec<String>),
    /// [Primary] Xem video THẬT bằng Gemini web (online, cả hình và tiếng): trả mốc [mm:ss] + mô tả (t110)
    GeminiVideo {
        /// file video trên máy (vd video anh gửi qua Zalo đã tải về)
        #[arg(long)]
        path: Option<String>,
        /// link video: Zalo hoặc YouTube/Facebook/TikTok... (tải vào thư mục tạm rồi xoá)
        #[arg(long)]
        url: Option<String>,
        /// câu hỏi (trống = liệt kê mọi thứ theo mốc giờ + tóm tắt lời)
        #[arg(long, default_value = "", allow_hyphen_values = true)]
        ask: String,
        /// chỉ hỏi đoạn từ mốc này (mm:ss hoặc hh:mm:ss)
        #[arg(long)]
        from: Option<String>,
        /// đến mốc này
        #[arg(long)]
        to: Option<String>,
        /// bấm Đồng ý hộp nhắc quyền nội dung của Gemini (chỉ khi anh đã cho phép; cần --because)
        #[arg(long)]
        accept_notice: bool,
        /// id tin anh cho phép (với --accept-notice)
        #[arg(long, default_value = "")]
        because: String,
    },
    /// [Primary] Nghe âm thanh THẬT bằng Gemini web (online): chép lời theo mốc, nhận xét nhạc/mix (t110)
    GeminiAudio {
        #[arg(long)]
        path: Option<String>,
        #[arg(long)]
        url: Option<String>,
        #[arg(long, default_value = "", allow_hyphen_values = true)]
        ask: String,
        #[arg(long)]
        from: Option<String>,
        #[arg(long)]
        to: Option<String>,
        #[arg(long)]
        accept_notice: bool,
        #[arg(long, default_value = "")]
        because: String,
    },
    /// [Primary] Xem video THẬT: cắt khung theo đổi cảnh + đều đặn, ghép contact sheet 3x3 có mốc giờ (t110)
    /// `video-frames clean [--dry-run]` dọn khung cũ hơn 3 ngày; `video-frames keep <thư mục|all>` giữ lại
    VideoFrames {
        /// clean | keep (trống = cắt khung video)
        #[arg(value_parser = ["clean", "keep"])]
        action: Option<String>,
        /// với keep: tên thư mục trong files\video (vd 20261219-184631) hoặc all
        target: Option<String>,
        /// với clean: chỉ xem trước
        #[arg(long)]
        dry_run: bool,
        /// file video trên máy
        #[arg(long)]
        path: Option<String>,
        /// link video: Zalo (tải thẳng) hoặc YouTube/Facebook/TikTok... (yt-dlp, tải vào thư mục tạm rồi xoá)
        #[arg(long)]
        url: Option<String>,
        /// lấy 1 khung mỗi N giây (mặc định: tự chia theo thời lượng)
        #[arg(long)]
        every: Option<f64>,
        /// bắt khung ngay sau mỗi lần đổi cảnh (mặc định bật nếu video <= 20 phút)
        #[arg(long, conflicts_with = "no_scenes")]
        scenes: bool,
        #[arg(long)]
        no_scenes: bool,
        /// số khung tối đa (1-90, mặc định 27 = 3 trang lưới 3x3)
        #[arg(long, default_value_t = 27)]
        max: usize,
        /// giữ lại file video đã tải (chép vào thư mục kết quả)
        #[arg(long)]
        keep_video: bool,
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
    /// Cửa sổ xem riêng trên máy: sentry = webcam canh phòng trực tiếp.
    /// Mở không lấy focus và KHÔNG mở khi máy đang chạy app toàn màn hình (game)
    View {
        /// open | close
        action: String,
        /// sentry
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
        /// Tag thật thành viên group (uid hoặc tên, lặp lại được); chỉ dùng với --group
        #[arg(long = "mention")]
        mention: Vec<String>,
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
    /// Trợ lý thật trong group: ai tag bot được trả lời như trợ lý (30 câu/người/ngày), vẫn chặn việc của anh
    GroupAssist {
        /// on | off | list
        action: String,
        /// Group (tên, id hoặc số thứ tự) — cần cho on/off
        #[arg(long, default_value = "")]
        group: String,
        /// Id tin của anh cho phép (cần cho on/off)
        #[arg(long, default_value = "")]
        because: String,
    },
    /// Gửi hoá đơn bán Macbook cho khách qua Zalo (T128): status | bat | tat | key | chay | thu
    #[command(name = "hoa-don")]
    HoaDon {
        #[command(subcommand)]
        cmd: HoaDonCmd,
    },
    /// Xem / đổi Primary ngay (T126): `primary` = xem; `primary set claude|anti --because <id tin anh>`
    Primary {
        #[command(subcommand)]
        cmd: Option<PrimaryCmd>,
    },
    /// Mở đúng phiên Primary trong Claude Desktop để nó sống lại (hoãn nếu anh đang toàn màn hình; tối đa 1 lần/3 phút)
    WakePrimary {
        /// Bỏ giới hạn 3 phút
        #[arg(long)]
        force: bool,
        /// Chỉ in các lần đo Primary ngủ → tự dậy gần nhất (t107), không mở phiên
        #[arg(long)]
        stats: bool,
        /// Mở phiên rồi gửi chữ "AgentBot re-arm" vào phiên (cách dùng lúc máy vừa khởi động)
        #[arg(long = "type")]
        typed: bool,
        /// Bật / tắt tin Zalo báo số đo mỗi lần Primary tự dậy: on | off
        #[arg(long)]
        report: Option<String>,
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
    /// Google Drive của anh (qua plugin gdrive của Antigravity)
    Gdrive {
        #[command(subcommand)]
        cmd: GdriveCmd,
    },
    /// Nick bỏ qua hoàn toàn: tag / trả lời tin bot / nhắn riêng / chửi đều IM LẶNG (chỉ ghi security.log)
    Ignore {
        #[command(subcommand)]
        cmd: IgnoreCmd,
    },
    /// Người nhà nói chuyện với Primary qua tin riêng (tin vào inbox Primary, KHÔNG phải lệnh; trả lời vào chat riêng của họ)
    Family {
        #[command(subcommand)]
        cmd: FamilyCmd,
    },
    /// Người quen trong group (T131): tag bot được trả lời lịch sự như trợ lý, không cà khịa (vẫn chặn việc riêng của anh)
    #[command(name = "nguoi-quen")]
    NguoiQuen {
        #[command(subcommand)]
        cmd: NguoiQuenCmd,
    },
    /// Bot được duyệt (T133): bot lạ không có trong danh sách bị bỏ qua (không trả lời, không vào inbox Primary)
    #[command(name = "bot-duyet")]
    BotDuyet {
        #[command(subcommand)]
        cmd: BotDuyetCmd,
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
    /// Dựng cấu hình Primary trong thư mục app (brain mẫu, CLAUDE.md, hook bộ nhớ), khoá quyền thư mục cài và in đoạn thiết lập phiên Primary
    PrimarySetup,
    /// Đồng bộ thư mục app lên NAS (tools\sync-nas.cmd), bỏ qua nếu nguồn gần rỗng so với NAS (tránh xoá lịch sử)
    SyncNas {
        /// gọi từ task DongBoNAS (lỗi chỉ ghi log)
        #[arg(long)]
        task: bool,
    },
    /// Quyền thư mục cài: chỉ tài khoản đang dùng, SYSTEM, Administrators được ghi (--check: chỉ xem)
    AclLock {
        /// chỉ kiểm tra, không đổi quyền
        #[arg(long)]
        check: bool,
        /// thư mục khác (mặc định: thư mục cài DCB)
        #[arg(long)]
        path: Option<std::path::PathBuf>,
    },
    /// Đăng nhập Zalo bằng QR ngay trong cửa sổ lệnh
    Login,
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
    /// [Primary] T132 làm mới ngữ cảnh Primary hằng đêm: status | now | ready | cancel | gio
    Renew {
        #[command(subcommand)]
        cmd: RenewCmd,
    },
    /// [Claude Code hook] pre-compact | post-compact | session-start: lưu/nạp bộ nhớ trên NAS
    Hook { event: String },
    /// Kiểm tra giao thức Zalo (không cần đăng nhập): API version, tạo mã QR thử
    Diag,
}

#[derive(Subcommand)]
pub(super) enum GdriveCmd {
    /// Đẩy 1 file lên thư mục Drive của anh (không chia sẻ). Cần --because <id tin anh>
    Upload {
        file: std::path::PathBuf,
        #[arg(long)]
        folder: String,
        #[arg(long)]
        because: String,
    },
}

#[derive(Subcommand)]
pub(super) enum IgnoreCmd {
    /// Danh sách nick đang bỏ qua
    List,
    /// Thêm nick (theo tin lệnh của anh)
    Add {
        uid: String,
        #[arg(long, default_value = "")]
        name: String,
        /// id tin lệnh của anh
        #[arg(long)]
        because: String,
    },
    /// Bỏ nick khỏi danh sách (theo tin lệnh của anh)
    Remove {
        uid: String,
        #[arg(long)]
        because: String,
    },
}

#[derive(Subcommand)]
pub(super) enum FamilyCmd {
    /// Danh sách người nhà
    List,
    /// Thêm người nhà (theo tin lệnh của anh)
    Add {
        uid: String,
        /// tên anh gọi, vd "chị Lan"
        #[arg(long)]
        name: String,
        /// quan hệ với anh, vd "vợ anh"
        #[arg(long, default_value = "")]
        relation: String,
        /// id tin lệnh của anh
        #[arg(long)]
        because: String,
    },
    /// Bỏ người nhà khỏi danh sách (theo tin lệnh của anh)
    Remove {
        uid: String,
        #[arg(long)]
        because: String,
    },
}

#[derive(Subcommand)]
pub(super) enum RenewCmd {
    /// Giờ chạy, lượt đang dở, ngữ cảnh hiện tại, 5 lần gần nhất
    Status,
    /// Làm mới ngay khi Primary rảnh (theo tin lệnh của anh)
    Now {
        #[arg(long)]
        because: String,
    },
    /// [Primary] Đã ghi file bàn giao -> DCB kiểm, in "BÀN GIAO XONG"
    Ready,
    /// [Primary] Bỏ lượt làm mới đang dở
    Cancel {
        #[arg(long)]
        why: String,
    },
    /// Đổi giờ chạy hằng đêm (HH:MM, hoặc "tat" để tắt), theo tin lệnh của anh
    Gio {
        gio: String,
        #[arg(long)]
        because: String,
    },
}

#[derive(Subcommand)]
pub(super) enum BotDuyetCmd {
    /// Bot được duyệt, group cho bot khác vào inbox, và bot lạ đã nhận ra
    List,
    /// Duyệt 1 bot (theo tin lệnh của anh)
    Add {
        uid: String,
        #[arg(long)]
        because: String,
    },
    /// Bỏ duyệt 1 bot (theo tin lệnh của anh)
    Remove {
        uid: String,
        #[arg(long)]
        because: String,
    },
    /// Quên 1 nick bị nhận nhầm là bot lạ (theo tin lệnh của anh)
    Quen {
        uid: String,
        #[arg(long)]
        because: String,
    },
}

#[derive(Subcommand)]
pub(super) enum NguoiQuenCmd {
    /// Danh sách người quen
    List,
    /// Thêm người quen (theo tin lệnh của anh)
    Add {
        uid: String,
        /// tên gọi, vd "anh Nam"
        #[arg(long)]
        name: String,
        /// id tin lệnh của anh
        #[arg(long)]
        because: String,
    },
    /// Bỏ người quen (theo tin lệnh của anh)
    Remove {
        uid: String,
        #[arg(long)]
        because: String,
    },
}

#[derive(Subcommand)]
pub(super) enum GuestCmd {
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
        /// thử như TRỢ LÝ GROUP (người lạ tag bot trong group đã bật group-assist): id group; "1" = group bật đầu tiên
        #[arg(long)]
        assist: Option<String>,
        /// thử như NGƯỜI QUEN (T131) tag bot trong group này (id group): giọng lịch sự, kèm tin nhóm gần đây
        #[arg(long)]
        known: Option<String>,
    },
}

#[derive(Subcommand)]
pub(super) enum NagCmd {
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
pub(super) enum SchedCmd {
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
pub(super) enum BackupCmd {
    /// Danh sách bản sao lưu, lịch, lần chạy gần nhất
    List,
    /// Chạy ngay 1 bản (id hoặc tên)
    Run { which: String },
    /// Thêm bản sao lưu Brain + app + két vào USB / ổ riêng (nhận theo mã ổ), hằng ngày, nén .7z bằng mật khẩu file nén đã đặt
    AddDrive {
        /// chữ ổ đang cắm, vd H
        #[arg(long)]
        drive: char,
        #[arg(long, default_value = "Brain app vao USB")]
        name: String,
        /// thư mục trên ổ đó
        #[arg(long, default_value = "DCB-SaoLuu")]
        folder: String,
        /// giờ chạy hằng ngày HH:MM
        #[arg(long, default_value = "03:00")]
        at: String,
        /// giữ N bản gần nhất
        #[arg(long, default_value_t = 7)]
        keep: u32,
    },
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
pub(super) enum TelegramCmd {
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
pub(super) enum VaultCmd {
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
pub(super) enum HoaDonCmd {
    /// Đang bật?, lần hỏi cuối, số chờ gửi, lỗi gần đây (không in URL đầy đủ / key)
    Status,
    /// Bật gửi tự động. --url: URL web app (…/exec); --phut: hỏi mỗi N phút; --toi-da: tối đa N tin/giờ
    Bat {
        #[arg(long)]
        url: Option<String>,
        #[arg(long)]
        phut: Option<u32>,
        #[arg(long = "toi-da")]
        toi_da: Option<u32>,
    },
    /// Tắt gửi tự động
    Tat,
    /// Cất key web app vào két: dán key vào dòng lệnh chờ nhập (không nằm trong lịch sử lệnh)
    Key,
    /// Hỏi script và gửi ngay 1 vòng (cả khi đang tắt). Cần id tin anh ra lệnh
    Chay {
        #[arg(long)]
        because: String,
    },
    /// Gửi thử 1 hoá đơn MẪU cho Zalo của anh (số khác bị từ chối). Cần id tin anh ra lệnh
    Thu {
        #[arg(long)]
        sdt: String,
        #[arg(long)]
        because: String,
    },
}

#[derive(Subcommand)]
pub(super) enum PrimaryCmd {
    /// Đổi Primary: claude | anti. Cần id tin anh ra lệnh (đã ký); DCB đổi ngay, ghi security.log
    Set {
        to: String,
        #[arg(long)]
        because: String,
    },
}

#[derive(Subcommand)]
pub(super) enum ZaloCmd {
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
    /// Rời 1 group (ID hoặc đúng tên); cần id tin anh ra lệnh (đã ký); ghi security.log
    LeaveGroup {
        #[arg(long)]
        group: String,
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
pub(super) struct MailTargets {
    /// mã thư (trong ngoặc vuông của `mail list`), nhiều mã cách nhau dấu cách
    #[arg(required = true, num_args = 1..=200)]
    pub(super) ids: Vec<String>,
    /// id tin lệnh của anh (bắt buộc)
    #[arg(long)]
    pub(super) because: String,
    /// trên 20 thư: id tin anh xác nhận đúng số lượng
    #[arg(long, default_value = "")]
    pub(super) confirmed_by: String,
}

pub(super) fn mail_act(what: &str, label: &str, t: &MailTargets) -> anyhow::Result<()> {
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
pub(super) enum UpdateCmd {
    /// Hỏi GitHub ngay và in kết quả
    Check,
}

#[derive(Subcommand)]
pub(super) enum MailCmd {
    /// Danh sách thư (mặc định: Hộp thư đến). Nội dung in ra bọc là dữ liệu không tin cậy.
    List {
        /// chỉ thư chưa đọc
        #[arg(long)]
        unread: bool,
        /// mục: primary | promo | social | updates | forums
        #[arg(long, default_value = "")]
        cat: String,
        /// từ khoá tìm kiếm kiểu Gmail (vd: from:nganhang sao kê)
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
pub(super) enum VoiceCmd {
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
        #[arg(long, allow_hyphen_values = true, default_value = "Chào anh, em là trợ lý của anh. Sáng nay trời Hà Nội se lạnh, anh nhớ mặc thêm áo ấm nhé.")]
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
        #[arg(long, allow_hyphen_values = true, default_value = "Chào anh, em là trợ lý của anh. Sáng nay trời Hà Nội se lạnh, anh nhớ mặc thêm áo ấm nhé.")]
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
pub(super) enum KbCmd {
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
pub(super) enum TaskCmd {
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
pub(super) enum PersonaCmd {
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
pub(super) enum CfgCmd {
    Show,
    Set { key: String, value: String },
}

pub(super) struct ConsoleProgress;
impl zalo::login_qr::Progress for ConsoleProgress {
    fn status(&self, s: &str) {
        println!("• {s}");
    }
    fn qr_ready(&self, png: &[u8]) {
        let p = paths::zalo().join("qr.png");
        if std::fs::write(&p, png).is_ok() {
            let _ = std::os::windows::process::CommandExt::creation_flags(std::process::Command::new("cmd").args(["/C", "start", "", &p.to_string_lossy()]), 0x0800_0000).spawn();
        }
    }
}
