//! AgentBot — tro ly ca nhan qua Zalo. Daemon Rust nhe, dieu phoi Claude Desktop / Antigravity da dang nhap san.

use agentbot::{agents, brain, config, daemon, groups, inbox, memory_hooks, paths, persona, primary_cli, scheduler, state, zalo};

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use std::os::windows::process::CommandExt;

mod cli_args;
#[allow(unused_imports)]
pub use cli_args::*;
mod cli_extra;
#[allow(unused_imports)]
pub use cli_extra::*;

/// Mo app cua so AgentBotApp.exe (cung thu muc). App tu chay daemon; neu app dang chay thi chi hien cua so len.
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

/// In ket qua lenh rpc cua DCB; ket qua "Lỗi:…" -> thoat ma 1 (Primary/script biet la loi)
fn print_rpc(out: &str, newline: bool) -> Result<()> {
    print!("{out}");
    if newline && !out.ends_with('\n') {
        println!();
    }
    if out.starts_with("Lỗi:") {
        std::process::exit(1);
    }
    Ok(())
}

fn main() -> Result<()> {
    agentbot::paths::log_panics();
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
            println!("Đã mở HUD DCB.");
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
        Cmd::Sticker { to, keyword, id, cate, kind } => {
            let v = match id {
                Some(i) => format!("#id={i}{}{}", cate.map(|c| format!(" cate={c}")).unwrap_or_default(), kind.map(|t| format!(" type={t}")).unwrap_or_default()),
                None if keyword.trim().is_empty() => anyhow::bail!("cần --keyword <từ khoá> hoặc --id <id sticker>"),
                None => keyword,
            };
            primary_cli::media(&to, "sticker", &v, "")
        }
        Cmd::ReplyVoice { to, text } => {
            let cfg = config::Config::load()?;
            if cfg.voice_engine.trim().is_empty() {
                anyhow::bail!("chưa bật giọng nói — trả lời bằng chữ (anh chưa chọn cách đọc)");
            }
            primary_cli::media(&to, "voice", &text, "")
        }
        Cmd::Plugins { action, target, yes } => plugins_cli(&action, target.as_deref(), yes),
        Cmd::Watchdog { action } => watchdog_cli(&action),
        Cmd::PluginCheck { manifest_only: true, dll, out, .. } => std::process::exit(agentbot::plugins::manifest_child(&dll, &out)),
        Cmd::PluginCheck { dll, name, out, .. } => std::process::exit(agentbot::plugins::check_child(&dll, &name, &out)),
        Cmd::External(v) => {
            let cmd = v.first().cloned().unwrap_or_default();
            let arg = serde_json::json!({"cmd": cmd, "args": &v[1..]}).to_string();
            let out = agentbot::zrpc::call_wait("plugin-run", &arg, 1900)?;
            if let Some(e) = out.strip_prefix("Lỗi: ") {
                if e.starts_with("không có plugin nào nhận lệnh") {
                    eprintln!("Lệnh lạ: {cmd}. Xem `agentbot.exe --help` hoặc `agentbot.exe plugins list`.");
                } else {
                    eprintln!("Lỗi: {e}");
                }
                std::process::exit(2);
            }
            println!("{}", out.trim_end());
            Ok(())
        }
        Cmd::GeminiVideo { path, url, ask, from, to, accept_notice, because } => gemini_media(false, path, url, ask, from, to, accept_notice, because),
        Cmd::GeminiAudio { path, url, ask, from, to, accept_notice, because } => gemini_media(true, path, url, ask, from, to, accept_notice, because),
        Cmd::VideoFrames { action: Some(act), target, dry_run, .. } => {
            // t113 P1: xem / dọn video nằm trong plugin media (DLL)
            if act == "clean" {
                print!("{}", agentbot::plugins::invoke("media", &["clean", if dry_run { "dry" } else { "now" }])?);
            } else {
                let t = target.ok_or_else(|| anyhow::anyhow!("cần tên thư mục hoặc all: video-frames keep <20261219-184631|all>"))?;
                println!("{}", agentbot::plugins::invoke("media", &["keep", &t])?);
            }
            Ok(())
        }
        Cmd::VideoFrames { path, url, every, scenes, no_scenes, max, keep_video, .. } => {
            let abs = |p: &str| std::fs::canonicalize(p.trim().trim_matches('"')).map(|c| c.to_string_lossy().trim_start_matches(r"\\?\").to_string()).unwrap_or_else(|_| p.to_string());
            let opt = serde_json::json!({"path": path.as_deref().map(abs), "url": url, "every": every, "scenes": if scenes { Some(true) } else if no_scenes { Some(false) } else { None }, "max": max, "keep_video": keep_video});
            print!("{}", agentbot::plugins::invoke_here("media", &["frames", &opt.to_string()])?);
            Ok(())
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
            print_rpc(&out, false)
        }
        Cmd::ImageJudge { job, originals, result, request } => {
            let abs = |p: &std::path::PathBuf| std::fs::canonicalize(p).map(|c| std::path::PathBuf::from(c.to_string_lossy().trim_start_matches(r"\\?\"))).unwrap_or_else(|_| p.clone());
            let originals: Vec<_> = originals.iter().map(abs).collect();
            // t113 P1: chấm ảnh nằm trong plugin imagejob, chạy ngay trong tiến trình này như trước
            let req = serde_json::json!({"job": job, "originals": originals, "result": abs(&result), "request": request});
            println!("{}", agentbot::plugins::invoke_here("image-job", &["judge", &req.to_string()])?);
            Ok(())
        }
        Cmd::ImageEdit { job, images, request, prompt, rounds } => {
            let job = if job.is_empty() { agentbot::gemimage::new_job_id() } else { job };
            let abs = |p: &std::path::PathBuf| std::fs::canonicalize(p).map(|c| std::path::PathBuf::from(c.to_string_lossy().trim_start_matches(r"\\?\"))).unwrap_or_else(|_| p.clone());
            let images: Vec<_> = images.iter().map(abs).collect();
            let req = serde_json::json!({"job": job, "images": images, "request": request, "prompt": prompt, "rounds": rounds.clamp(1, 3)});
            let rep: serde_json::Value = serde_json::from_str(&agentbot::plugins::invoke_here("image-job", &["edit", &req.to_string()])?)?;
            print!("{}", rep["text"].as_str().unwrap_or(""));
            if rep["ok"].as_bool() != Some(true) {
                std::process::exit(1);
            }
            Ok(())
        }
        Cmd::View { action, kind } => {
            let r = match action.as_str() {
                "open" => agentbot::gui::views::launch(&kind, true),
                "close" => agentbot::gui::views::close(&kind),
                _ => Err(anyhow::anyhow!("action: open | close")),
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
            print_rpc(&out, true)
        }
        Cmd::Busy { cmd } => {
            let (op, arg) = match cmd {
                BusyCmd::On { until, because } => ("busy-on", serde_json::json!({"until": until, "because": because})),
                BusyCmd::Off { because } => ("busy-off", serde_json::json!({"because": because})),
                BusyCmd::Status => ("busy-status", serde_json::json!({})),
            };
            let out = agentbot::zrpc::call(op, &arg.to_string())?;
            print_rpc(&out, true)
        }
        Cmd::Messenger { dev } => {
            let out = if dev.is_empty() { agentbot::zrpc::call("fb-status", "")? } else { agentbot::zrpc::call("fb-dev", &dev.join(" "))? };
            print_rpc(&out, false)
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
            print_rpc(&out, true)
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
                    println!("\nCập nhật theo README, mục \"Cập nhật\".");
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
                                    results.lock().unwrap_or_else(|e| e.into_inner()).push((*i, line));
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
        Cmd::SendTo { to, because, text, voice, group, mention } => {
            if voice && config::Config::load()?.voice_engine.trim().is_empty() {
                anyhow::bail!("chưa bật giọng nói — gửi bằng chữ (bỏ --voice)");
            }
            primary_cli::send_to(&to, &because, &text, voice, group, &mention)
        }
        Cmd::GroupAssist { action, group, because } => primary_cli::group_assist(&action, &group, &because),
        Cmd::HoaDon { cmd } => match cmd {
            HoaDonCmd::Status => {
                print!("{}", agentbot::hoadon::status());
                Ok(())
            }
            HoaDonCmd::Bat { url, phut, toi_da } => {
                let mut c = config::Config::load()?;
                if let Some(u) = url {
                    let p = url::Url::parse(u.trim()).map_err(|_| anyhow::anyhow!("URL không hợp lệ"))?;
                    // http chi cho may nay (server gia khi test)
                    if p.scheme() != "https" && !matches!(p.host_str(), Some("127.0.0.1") | Some("localhost")) {
                        anyhow::bail!("URL web app phải là https");
                    }
                    c.invoice_url = u.trim().to_string();
                }
                if let Some(n) = phut {
                    c.invoice_poll_minutes = n.clamp(1, 1440);
                }
                if let Some(n) = toi_da {
                    c.invoice_max_per_hour = n.clamp(1, 200);
                }
                if c.invoice_url.trim().is_empty() {
                    anyhow::bail!("chưa có URL web app: thêm --url https://script.google.com/macros/s/…/exec");
                }
                c.invoice_enabled = true;
                c.save()?;
                agentbot::paths::log_line("security.log", &format!("Hoá đơn Macbook: BẬT gửi tự động (mỗi {} phút, tối đa {} tin/giờ) bằng lệnh tại máy", c.invoice_poll_minutes, c.invoice_max_per_hour));
                print!("{}", agentbot::hoadon::status());
                Ok(())
            }
            HoaDonCmd::Tat => {
                let mut c = config::Config::load()?;
                c.invoice_enabled = false;
                c.save()?;
                agentbot::paths::log_line("security.log", "Hoá đơn Macbook: TẮT gửi tự động bằng lệnh tại máy");
                println!("Đã tắt gửi hoá đơn tự động.");
                Ok(())
            }
            HoaDonCmd::Key => {
                eprintln!("Dán key web app rồi Enter:");
                let mut k = String::new();
                std::io::stdin().read_line(&mut k)?;
                agentbot::hoadon::set_key(&k)?;
                println!("Đã cất key vào két.");
                Ok(())
            }
            HoaDonCmd::Chay { because } => {
                let out = agentbot::zrpc::call_wait("hoa-don-chay", &serde_json::json!({"because": because}).to_string(), 620)?;
                print_rpc(&out, true)
            }
            HoaDonCmd::Thu { sdt, because } => {
                let out = agentbot::zrpc::call_wait("hoa-don-thu", &serde_json::json!({"sdt": sdt, "because": because}).to_string(), 180)?;
                print_rpc(&out, true)
            }
        },
        Cmd::Primary { cmd } => {
            let arg = match cmd {
                None => serde_json::json!({}),
                Some(PrimaryCmd::Set { to, because }) => serde_json::json!({"to": to, "because": because}),
            };
            let out = agentbot::zrpc::call("primary", &arg.to_string())?;
            print_rpc(&out, true)
        }
        Cmd::WakePrimary { force, stats, report, typed } => {
            use agentbot::primary_watch as pw;
            if let Some(r) = report {
                match r.as_str() {
                    "off" => std::fs::write(pw::report_off_file(), b"off")?,
                    "on" => {
                        let _ = std::fs::remove_file(pw::report_off_file());
                    }
                    _ => anyhow::bail!("--report on | off"),
                }
                println!("Báo số đo qua Zalo: {}", if pw::report_off_file().exists() { "TẮT" } else { "BẬT" });
                return Ok(());
            }
            if stats {
                match pw::current() {
                    Some(e) => println!("ĐANG NGỦ từ {} ({}), {} lần đánh thức", pw::fmt_ms(e.since_ms), e.reason, e.attempts.len()),
                    None => println!("Primary: {}", state::primary().label()),
                }
                let v = pw::stats(10);
                if v.is_empty() {
                    println!("Chưa có lần đo nào.");
                }
                for m in v {
                    println!("- ngủ {} → dậy {}: {} · {} · đánh thức: {}{}", pw::fmt_ms(m.since_ms), pw::fmt_ms(m.woke_ms).split(' ').nth(1).unwrap_or(""), pw::dur(m.secs), m.reason, m.how, if m.desktop_down { " · Claude Desktop có lúc tắt" } else { "" });
                }
                println!("Báo số đo qua Zalo: {} · nhật ký: {}", if pw::report_off_file().exists() { "TẮT" } else { "BẬT" }, agentbot::paths::logs().join("primary-wake.log").display());
                return Ok(());
            }
            println!("{}", if typed { agents::wake_by_typing("lệnh wake-primary --type") } else { agents::open_primary_session("lệnh wake-primary", force) });
            Ok(())
        }
        Cmd::Status { primary } => {
            let st = state::primary();
            if primary {
                // T126: Antigravity dang la Primary -> task danh thuc Claude khong lam gi
                if config::Config::load().is_ok_and(|c| c.primary == "antigravity") {
                    println!("antigravity");
                    return Ok(());
                }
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
                                let p = agentbot::gui::wx_geocode(&value).map_err(|e| anyhow::anyhow!(e))?;
                                println!("tìm thấy: {} ({}) — {:.4}, {:.4}", p.name, p.region, p.lat, p.lon);
                                cfg.weather_city = p.name;
                                cfg.weather_lat = Some(p.lat);
                                cfg.weather_lon = Some(p.lon);
                                match agentbot::plugins::invoke("weather", &["line", &cfg.weather_city, &p.lat.to_string(), &p.lon.to_string(), &cfg.weather_units]) {
                                    Ok(l) => println!("thời tiết bây giờ: {l}"),
                                    Err(_) => println!("(chưa lấy được thời tiết lúc này; HUD sẽ thử lại)"),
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
                        "hud_on_login" => cfg.hud_on_login = matches!(value.as_str(), "true" | "on" | "1"),
                        "update_check" => cfg.update_check = matches!(value.as_str(), "on" | "true" | "1"),
                        "update_notify_zalo" => cfg.update_notify_zalo = matches!(value.as_str(), "on" | "true" | "1"),
                        "update_repo" => {
                            anyhow::ensure!(agentbot::update::valid_repo(value.trim()), "update_repo: dạng chủ/tên-repo, vd s4jntz/Tro-Ly-Zalo-Multi-CLI");
                            cfg.update_repo = value.trim().to_string();
                        }
                        "busy_template" => cfg.busy_template = value.trim().to_string(),
                        "deflect_tag_name" => cfg.deflect_tag_name = value.trim().to_string(),
                        "hud_tagline" => cfg.hud_tagline = value.trim().to_string(),
                        "dev_src_dir" => cfg.dev_src_dir = value.trim().to_string(),
                        "primary_title" => cfg.primary_title = if value.trim().is_empty() { None } else { Some(value.trim().to_string()) },
                        "alarm_max_minutes" => cfg.alarm_max_minutes = value.parse::<u64>()?.clamp(1, 24 * 60),
                        "typing" => cfg.typing = matches!(value.as_str(), "on" | "true" | "1"),
                        "hud_rgb" => cfg.hud_rgb = matches!(value.as_str(), "on" | "true" | "1"),
                        "hud_eye_style" => cfg.hud_eye_style = value.trim().to_lowercase(),
                        "hud_eye_overlay" => cfg.hud_eye_overlay = matches!(value.as_str(), "on" | "true" | "1"),
                        "sentry_voice" => cfg.sentry_voice = matches!(value.as_str(), "on" | "true" | "1"),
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
        Cmd::Gdrive { cmd } => match cmd {
            GdriveCmd::Upload { file, folder, because } => {
                use agentbot::gdrive;
                primary_cli::owner_order(&because)?;
                anyhow::ensure!(file.is_file(), "không thấy file {}", file.display());
                let name = file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                anyhow::ensure!(gdrive::safe_name(&name), "tên file chỉ gồm chữ, số, - _ . (đổi tên trước): {name}");
                anyhow::ensure!(gdrive::safe_name(&folder), "tên thư mục Drive chỉ gồm chữ, số, - _ .: {folder}");
                let dir = gdrive::staging();
                std::fs::create_dir_all(&dir)?;
                let tmp = dir.join(&name);
                anyhow::ensure!(!tmp.exists(), "{} đang có sẵn trong thư mục tạm (đang đẩy dở?)", tmp.display());
                let local = std::fs::metadata(&file)?.len();
                std::fs::copy(&file, &tmp).context("không chép được file vào thư mục tạm")?;
                // ban tam KHONG duoc o lai tren may, ke ca khi loi
                let r = gdrive::upload_plain(&tmp, &folder, &|m| println!("{m}"));
                let _ = std::fs::remove_file(&tmp);
                anyhow::ensure!(!tmp.exists(), "chưa xoá được bản tạm {}", tmp.display());
                let (up, perms) = r?;
                let size = up.size.unwrap_or(0);
                let private = gdrive::owner_only(&perms);
                agentbot::paths::log_line(
                    "security.log",
                    &format!("Đẩy lên Google Drive: {name} → {folder} (ID {}, {size} byte, quyền: {}) (lệnh anh {because})", up.id, perms.join(",")),
                );
                println!("ĐÃ ĐẨY {name} → Drive/{folder}");
                println!("ID: {}", up.id);
                println!("Dung lượng trên Drive: {size} byte; trên máy: {local} byte — {}", if size == local { "KHỚP" } else { "KHÔNG KHỚP" });
                println!("Quyền: {} — {}", perms.join(", "), if private { "chỉ riêng anh" } else { "CÓ NGƯỜI KHÁC / LINK CÔNG KHAI — kiểm tay" });
                println!("Link (chỉ anh mở được): https://drive.google.com/file/d/{}/view", up.id);
                println!("Bản tạm trên máy đã xoá.");
                anyhow::ensure!(size == local, "dung lượng không khớp");
                anyhow::ensure!(private, "quyền chia sẻ không phải chỉ riêng anh");
                Ok(())
            }
        },
        Cmd::Ignore { cmd } => {
            use agentbot::config::{Config, Ignored};
            let mut cfg = Config::load()?;
            match cmd {
                IgnoreCmd::List => {
                    if cfg.ignore_uids.is_empty() {
                        println!("(không bỏ qua nick nào)");
                    }
                    for g in &cfg.ignore_uids {
                        println!("{} {} — thêm {} | lệnh anh: {}", g.uid, if g.name.is_empty() { "(không tên)" } else { &g.name }, g.at, g.because);
                    }
                }
                IgnoreCmd::Add { uid, name, because } => {
                    primary_cli::owner_order(&because)?;
                    anyhow::ensure!(uid.chars().all(|c| c.is_ascii_digit()) && uid.len() >= 6, "uid phải là số uid Zalo");
                    anyhow::ensure!(!cfg.is_owner(&uid), "đây là nick của anh, không bỏ qua được");
                    anyhow::ensure!(!cfg.ignore_uids.iter().any(|g| g.uid == uid), "nick {uid} đã có trong danh sách bỏ qua");
                    let name: String = name.trim().chars().take(60).collect();
                    let at = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();
                    cfg.ignore_uids.push(Ignored { uid: uid.clone(), name: name.clone(), because: because.clone(), at });
                    let guest = cfg.guest(&uid).is_some();
                    cfg.save()?;
                    agentbot::paths::log_line("security.log", &format!("Thêm vào danh sách bỏ qua: {name} ({uid}) (lệnh anh {because})"));
                    println!("đã thêm {} ({uid}) vào danh sách bỏ qua — từ giờ bot im lặng hoàn toàn với nick này{}", if name.is_empty() { "nick" } else { &name }, if guest { ". Lưu ý: nick này cũng là khách tra cứu; bỏ qua được ưu tiên" } else { "" });
                }
                IgnoreCmd::Remove { uid, because } => {
                    primary_cli::owner_order(&because)?;
                    let before = cfg.ignore_uids.len();
                    cfg.ignore_uids.retain(|g| g.uid != uid);
                    anyhow::ensure!(cfg.ignore_uids.len() < before, "nick {uid} không có trong danh sách bỏ qua");
                    cfg.save()?;
                    agentbot::paths::log_line("security.log", &format!("Bỏ khỏi danh sách bỏ qua: {uid} (lệnh anh {because})"));
                    println!("đã bỏ {uid} khỏi danh sách bỏ qua");
                }
            }
            Ok(())
        }
        Cmd::Family { cmd } => {
            use agentbot::config::{Config, Family};
            let mut cfg = Config::load()?;
            match cmd {
                FamilyCmd::List => {
                    if cfg.family.is_empty() {
                        println!("(chưa có người nhà)");
                    }
                    for f in &cfg.family {
                        println!("{} {}{} — thêm {} | lệnh anh: {}", f.uid, f.name, if f.relation.is_empty() { String::new() } else { format!(" ({})", f.relation) }, f.at, f.because);
                    }
                }
                FamilyCmd::Add { uid, name, relation, because } => {
                    primary_cli::owner_order(&because)?;
                    anyhow::ensure!(uid.chars().all(|c| c.is_ascii_digit()) && uid.len() >= 6, "uid phải là số uid Zalo");
                    anyhow::ensure!(!cfg.is_owner(&uid), "đây là nick của anh");
                    anyhow::ensure!(cfg.ignored(&uid).is_none(), "nick {uid} đang trong danh sách bỏ qua — bỏ ra trước (ignore remove)");
                    anyhow::ensure!(!cfg.family.iter().any(|f| f.uid == uid), "người nhà {uid} đã có");
                    let name: String = name.trim().chars().take(60).collect();
                    anyhow::ensure!(!name.is_empty(), "cần --name (tên anh gọi)");
                    let relation: String = relation.trim().chars().take(60).collect();
                    let at = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();
                    let guest = cfg.guests.iter().any(|g| g.uid == uid && g.enabled);
                    cfg.family.push(Family { uid: uid.clone(), name: name.clone(), relation: relation.clone(), because: because.clone(), at });
                    cfg.save()?;
                    agentbot::paths::log_line("security.log", &format!("Thêm người nhà {name} ({uid}){} (lệnh anh {because})", if relation.is_empty() { String::new() } else { format!(", {relation}") }));
                    println!(
                        "đã thêm người nhà {name} ({uid}) — từ giờ tin riêng của họ vào inbox Primary (không phải lệnh), trả lời vào chat riêng của họ{}",
                        if guest { ". Lưu ý: nick này cũng là khách tra cứu; người nhà được ưu tiên" } else { "" }
                    );
                }
                FamilyCmd::Remove { uid, because } => {
                    primary_cli::owner_order(&because)?;
                    let before = cfg.family.len();
                    cfg.family.retain(|f| f.uid != uid);
                    anyhow::ensure!(cfg.family.len() < before, "không có người nhà {uid}");
                    cfg.save()?;
                    agentbot::paths::log_line("security.log", &format!("Bỏ người nhà {uid} (lệnh anh {because})"));
                    println!("đã bỏ {uid} khỏi danh sách người nhà");
                }
            }
            Ok(())
        }
        Cmd::Renew { cmd } => {
            use agentbot::renew;
            let mut cfg = agentbot::config::Config::load()?;
            match cmd {
                RenewCmd::Status => {
                    println!("Giờ làm mới hằng đêm: {}", if cfg.primary_renew_at.trim().is_empty() { "TẮT".to_string() } else { format!("{} (chạy khi Primary rảnh, trong 3 giờ kể từ đó)", cfg.primary_renew_at.trim()) });
                    println!("File bàn giao: {}", renew::handover_path(&cfg).display());
                    println!("Ngữ cảnh Primary hiện tại: {}", renew::context_tokens(&cfg).map(|n| format!("{n} token")).unwrap_or_else(|| "không đọc được".into()));
                    match renew::load() {
                        Some(r) => println!("Lượt đang dở: {} ở bước {} ({})", r.id, r.status, r.why),
                        None => println!("Không có lượt nào đang dở"),
                    }
                    let log = std::fs::read_to_string(agentbot::paths::logs().join("primary-renew.log")).unwrap_or_default();
                    let done: Vec<&str> = log.lines().filter(|l| l.contains(": XONG lúc") || l.contains(": HUỶ")).collect();
                    println!("Gần nhất:");
                    for l in done.iter().rev().take(5).rev() {
                        println!("  {l}");
                    }
                }
                RenewCmd::Now { because } => {
                    primary_cli::owner_order(&because)?;
                    let r = renew::request(&cfg, &format!("lệnh anh {because}"))?;
                    agentbot::paths::log_line("security.log", &format!("Yêu cầu làm mới ngữ cảnh Primary {} (lệnh anh {because})", r.id));
                    println!("Đã tạo yêu cầu {}: lệnh chờ wait của Primary sẽ nhận khi inbox trống.", r.id);
                }
                RenewCmd::Ready => println!("{}", renew::ready(&cfg)?),
                RenewCmd::Cancel { why } => {
                    renew::cancel(&why)?;
                    println!("Đã bỏ lượt làm mới. Chạy lại lệnh chờ wait như thường.");
                }
                RenewCmd::Gio { gio, because } => {
                    primary_cli::owner_order(&because)?;
                    let g = gio.trim();
                    let v = if ["tat", "tắt", "off"].contains(&g.to_lowercase().as_str()) {
                        String::new()
                    } else {
                        let m = renew::parse_hhmm(g).ok_or_else(|| anyhow::anyhow!("giờ phải dạng HH:MM, vd 03:00, hoặc \"tat\""))?;
                        format!("{:02}:{:02}", m / 60, m % 60)
                    };
                    cfg.primary_renew_at = v.clone();
                    cfg.save()?;
                    agentbot::paths::log_line("security.log", &format!("Đổi giờ làm mới Primary thành {} (lệnh anh {because})", if v.is_empty() { "TẮT" } else { &v }));
                    println!("Giờ làm mới Primary: {}", if v.is_empty() { "TẮT" } else { &v });
                }
            }
            Ok(())
        }
        Cmd::BotDuyet { cmd } => {
            let mut cfg = agentbot::config::Config::load()?;
            match cmd {
                BotDuyetCmd::List => {
                    println!("Bot được duyệt (vào inbox Primary dạng dữ liệu ở group cho phép bot khác):");
                    if cfg.peer_bot_uids.is_empty() {
                        println!("  (chưa có)");
                    }
                    for u in &cfg.peer_bot_uids {
                        println!("  {u}");
                    }
                    println!("Group cho phép bot khác: {}", if cfg.peer_bot_groups.is_empty() { "(chưa có)".to_string() } else { cfg.peer_bot_groups.join(", ") });
                    let la = agentbot::botdetect::load();
                    println!("Bot lạ đã nhận ra (bị bỏ qua): {}", if la.is_empty() { "(chưa có)" } else { "" });
                    for (u, f) in &la {
                        println!("  {u} {} — {} ({})", f.name, f.at, f.why);
                    }
                }
                BotDuyetCmd::Add { uid, because } => {
                    primary_cli::owner_order(&because)?;
                    anyhow::ensure!(uid.chars().all(|c| c.is_ascii_digit()) && uid.len() >= 6, "uid phải là số uid Zalo");
                    anyhow::ensure!(!cfg.is_owner(&uid), "đây là nick của anh");
                    let had = cfg.peer_bot_uids.contains(&uid);
                    if !had {
                        cfg.peer_bot_uids.push(uid.clone());
                        cfg.save()?;
                    }
                    let forgot = agentbot::botdetect::forget(&uid);
                    agentbot::paths::log_line("security.log", &format!("{} bot được duyệt {uid} (lệnh anh {because}){}", if had { "Xác nhận" } else { "Thêm" }, if forgot { ", bỏ khỏi danh sách bot lạ" } else { "" }));
                    println!("{} bot được duyệt {uid}. DCB tự đọc lại cấu hình.", if had { "đã có sẵn, đã ghi xác nhận" } else { "đã thêm" });
                }
                BotDuyetCmd::Remove { uid, because } => {
                    primary_cli::owner_order(&because)?;
                    let before = cfg.peer_bot_uids.len();
                    cfg.peer_bot_uids.retain(|u| *u != uid);
                    anyhow::ensure!(cfg.peer_bot_uids.len() < before, "không có bot được duyệt {uid}");
                    cfg.save()?;
                    agentbot::paths::log_line("security.log", &format!("Bỏ duyệt bot {uid} (lệnh anh {because})"));
                    println!("đã bỏ duyệt bot {uid}");
                }
                BotDuyetCmd::Quen { uid, because } => {
                    primary_cli::owner_order(&because)?;
                    anyhow::ensure!(agentbot::botdetect::forget(&uid), "{uid} không có trong danh sách bot lạ");
                    agentbot::paths::log_line("security.log", &format!("Quên bot lạ {uid} (nhận nhầm, lệnh anh {because})"));
                    println!("đã bỏ {uid} khỏi danh sách bot lạ");
                }
            }
            Ok(())
        }
        Cmd::NguoiQuen { cmd } => {
            use agentbot::config::{Acquaintance, Config};
            let mut cfg = Config::load()?;
            match cmd {
                NguoiQuenCmd::List => {
                    if cfg.acquaintances.is_empty() {
                        println!("(chưa có người quen)");
                    }
                    for a in &cfg.acquaintances {
                        println!("{} {} — thêm {} | lệnh anh: {}", a.uid, a.name, a.at, a.because);
                    }
                }
                NguoiQuenCmd::Add { uid, name, because } => {
                    primary_cli::owner_order(&because)?;
                    anyhow::ensure!(uid.chars().all(|c| c.is_ascii_digit()) && uid.len() >= 6, "uid phải là số uid Zalo");
                    anyhow::ensure!(!cfg.is_owner(&uid), "đây là nick của anh");
                    anyhow::ensure!(cfg.ignored(&uid).is_none(), "nick {uid} đang trong danh sách bỏ qua — bỏ ra trước (ignore remove)");
                    anyhow::ensure!(!cfg.acquaintances.iter().any(|a| a.uid == uid), "người quen {uid} đã có");
                    let name: String = name.trim().chars().take(60).collect();
                    anyhow::ensure!(!name.is_empty(), "cần --name (tên gọi)");
                    let at = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();
                    cfg.acquaintances.push(Acquaintance { uid: uid.clone(), name: name.clone(), because: because.clone(), at });
                    cfg.save()?;
                    agentbot::paths::log_line("security.log", &format!("Thêm người quen {name} ({uid}) (lệnh anh {because})"));
                    println!("đã thêm người quen {name} ({uid}) — từ giờ họ tag bot trong group được trả lời lịch sự như trợ lý, không cà khịa; việc riêng của anh vẫn chặn. DCB tự đọc lại cấu hình.");
                }
                NguoiQuenCmd::Remove { uid, because } => {
                    primary_cli::owner_order(&because)?;
                    let before = cfg.acquaintances.len();
                    cfg.acquaintances.retain(|a| a.uid != uid);
                    anyhow::ensure!(cfg.acquaintances.len() < before, "không có người quen {uid}");
                    cfg.save()?;
                    agentbot::paths::log_line("security.log", &format!("Bỏ người quen {uid} (lệnh anh {because})"));
                    println!("đã bỏ {uid} khỏi danh sách người quen");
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
                    cfg.guests.push(Guest { uid: uid.clone(), name: name.clone(), enabled: on, daily_limit: limit, files: !no_files, added_by: because.clone(), ..Default::default() });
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
                GuestCmd::Ask { name, text, download, assist, known } => {
                    if let Some(gid) = known {
                        // giong daemon (T131): nguoi quen khong bao gio di luat chui, khong phan loai gia vo ban
                        let a = agentbot::config::Acquaintance { uid: "test".into(), name: name.clone(), because: String::new(), at: String::new() };
                        let g = Guest { uid: format!("nq-{}", a.uid), name: a.name, enabled: true, daily_limit: 0, files: false, added_by: String::new(), assist_group: gid };
                        if let Some(w) = agentbot::guest::blocked(&cfg, &text) {
                            println!("[chặn: {w}]\n{}", agentbot::guest::block_reply(&cfg));
                            return Ok(());
                        }
                        if agentbot::guest::is_banter(&text) {
                            println!("[nhờ chửi/khịa → từ chối lịch sự]\n{}", agentbot::guest::KNOWN_REFUSED);
                            return Ok(());
                        }
                        let (r, st) = agentbot::guest::answer_with(&cfg, &g, &text, true, false);
                        for s in st {
                            println!("[{s}]");
                        }
                        println!("{}", r?.text);
                        return Ok(());
                    }
                    let assist_group = match assist.as_deref() {
                        None => String::new(),
                        Some("1") => cfg.group_assist.first().cloned().ok_or_else(|| anyhow::anyhow!("chưa bật group-assist group nào"))?,
                        Some(g) => g.to_string(),
                    };
                    let is_assist = !assist_group.is_empty();
                    let g = Guest { uid: "test".into(), name: name.clone(), enabled: true, daily_limit: 0, files: !is_assist, added_by: String::new(), assist_group };
                    // giong daemon: chui (bo loc group bat) -> di luat chui group, khong vao duong tro ly
                    if is_assist && cfg.group_swear_guard && agentbot::swear::is_abusive(&text) {
                        println!("[chửi bot → đi luật chửi group (người lạ), không vào đường trợ lý]");
                        let ctx = agentbot::retort::Ctx { swore: agentbot::swear::is_abusive(&text), their_name: name, their_text: text, recent: vec![], round: 1, said: vec![] };
                        let (r, st) = agentbot::retort::write_traced(&cfg, agentbot::retort::Kind::Rude, &ctx, std::time::Duration::from_secs(20));
                        for s in st {
                            println!("[{s}]");
                        }
                        println!("{}", r?);
                        return Ok(());
                    }
                    if let Some(w) = agentbot::guest::blocked(&cfg, &text) {
                        println!("[chặn: {w}]\n{}", if is_assist { agentbot::guest::ASSIST_BLOCK.to_string() } else { agentbot::guest::block_reply(&cfg) });
                        return Ok(());
                    }
                    // tro ly group: giong daemon (phan loai -> sticker cho + cau cho -> tra loi; nho lam viec -> gia vo ban)
                    let (mut web, mut grumble, mut after) = (true, false, String::new());
                    if is_assist && !agentbot::guest::is_banter(&text) {
                        let (p, st) = agentbot::guest::plan(&cfg, &g, &text);
                        for s in st {
                            println!("[{s}]");
                        }
                        if let Ok(p) = p {
                            if p.loai == agentbot::guest::Loai::Viec {
                                println!("1. → @{name} {}   (không trừ lượt)", p.ban);
                                if !p.sticker.is_empty() {
                                    println!("2. → [sticker \"{}\"]", p.sticker);
                                }
                                return Ok(());
                            }
                            if p.tra_web {
                                println!("1. → [sticker \"{}\"]", agentbot::guest::wait_sticker_kw());
                                if !p.cho.is_empty() {
                                    println!("2. → @{name} {}", p.cho);
                                }
                            } else {
                                after = p.sticker.clone();
                            }
                            web = p.tra_web;
                            grumble = p.loai == agentbot::guest::Loai::Vat;
                        }
                    }
                    let (r, steps) = agentbot::guest::answer_with(&cfg, &g, &text, web, grumble);
                    for s in steps {
                        println!("[{s}]");
                    }
                    let a = r?;
                    println!("{}{}", if is_assist { format!("→ @{name} ") } else { String::new() }, a.text);
                    if !after.is_empty() {
                        println!("→ [sticker \"{after}\"]");
                    }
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
            let k = match kind.as_str() { "polite" => agentbot::retort::Kind::Polite, "banter" => agentbot::retort::Kind::Banter, _ => agentbot::retort::Kind::Rude };
            let ctx = agentbot::retort::Ctx { swore: agentbot::swear::is_abusive(&text), their_name: name, their_text: text, recent: vec![], round, said: vec![] };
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
                ZaloCmd::LeaveGroup { group, because } => ("leave-group", serde_json::json!({"group": group, "because": because}).to_string()),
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
                    // --because <id tin "KB nạp"> de trang KB tren HUD hien tien trinh (anh yeu cau 14/12)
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
                BackupCmd::AddDrive { drive, name, folder, at, keep } => {
                    let (j, new) = backup::ensure_drive_job(drive, &name, &folder, &at, keep)?;
                    println!("{} {} [{}] | nơi lưu: {} | {} | {} | nén .7z có mật khẩu", if new { "✓ đã tạo" } else { "✓ đã có sẵn" }, j.name, j.id, j.dest_text(), j.sched_text(), j.keep_text());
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
        Cmd::SyncNas { task } => match agentbot::restore::sync_nas_guarded() {
            Ok(()) => {
                println!("✓ đồng bộ NAS xong");
                Ok(())
            }
            Err(e) if task => {
                paths::log_line("agentbot.log", &format!("task DongBoNAS: {e}"));
                Ok(())
            }
            Err(e) => Err(e),
        },
        Cmd::AclLock { check, path } => {
            let dir = path.unwrap_or_else(paths::root);
            let before = agentbot::acl::foreign_writers(&dir)?;
            if check {
                if before.is_empty() {
                    println!("✓ {}: chỉ tài khoản này, SYSTEM, Administrators ghi được", dir.display());
                } else {
                    println!("✗ {}: tài khoản khác ghi được: {}", dir.display(), before.join(", "));
                }
                return Ok(());
            }
            agentbot::acl::protect(&dir)?;
            println!("✓ đã khoá {} (trước đó ghi được: {})", dir.display(), if before.is_empty() { "không ai khác".to_string() } else { before.join(", ") });
            Ok(())
        }
        Cmd::PrimarySetup => {
            paths::ensure_all()?;
            let cfg = config::Config::load()?;
            brain::init(&cfg)?;
            agentbot::restore::write_primary_cfg(&cfg)?;
            // T142 B1: khoa quyen thu muc cai (o D:\ mac dinh moi tai khoan dang nhap may deu ghi duoc)
            match agentbot::acl::protect(&paths::root()) {
                Ok(()) => println!("✓ quyền thư mục cài: chỉ tài khoản này, SYSTEM, Administrators"),
                Err(e) => println!("✗ chưa khoá được quyền thư mục cài: {e}"),
            }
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
            println!("Đăng nhập xong: {}. Phiên đã lưu (mã hoá DPAPI).", saved.display_name);
            Ok(())
        }
    }
}
