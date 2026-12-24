//! Tách từ daemon.rs (t113 P4: chia file lớn, không đổi hành vi).
#![allow(unused_imports)]
use super::*;

pub(super) async fn handle_command(sh: &Arc<Shared>, cfg: &mut Config, t: &str) -> bool {
    let mut parts = t.split_whitespace();
    let cmd = parts.next().unwrap_or("").to_lowercase();
    match cmd.as_str() {
        "/help" => {
            let name = crate::persona::load(cfg).name;
            notify_owner(&format!("Lệnh của {name}:\n/status — tình trạng bot\n/primary — xem ai đang là Primary; /primary claude | /primary anti — đổi ngay\n/groups — chọn group bot được đọc\n/groups off <số> — thôi đọc 1 group và xoá dữ liệu đã lưu\n/alarms — lịch hẹn sắp tới\n/ten <tên mới> — đổi tên bot\n/an [claude|antigravity] — ẩn cửa sổ app agent (đỡ Alt+Tab nhầm)\n/hien [claude|antigravity] — hiện lại\n/baotin on|off — tự chuyển cho anh tin người khác nhắn riêng cho bot\n/tinhcach — xem tính cách hiện tại\n/tinhcach <mô tả> — đặt tính cách mới (vd: vui vẻ, hay đùa, trả lời thật ngắn)\n/tinhcach mac-dinh — về tính cách mặc định\nCòn lại: nhắn bình thường, Primary sẽ xử lý. Anh cũng có thể nói kiểu \"từ giờ nói chuyện nghiêm túc hơn\", bot sẽ tự ghi nhớ."));
            true
        }
        "/baotin" | "/báotin" => {
            let arg = t.split_once(char::is_whitespace).map(|(_, r)| r.trim().to_lowercase()).unwrap_or_default();
            match arg.as_str() {
                "on" | "bat" | "bật" => cfg.forward_dms = true,
                "off" | "tat" | "tắt" => cfg.forward_dms = false,
                _ => {}
            }
            let _ = cfg.save();
            notify_owner(if cfg.forward_dms {
                "Báo tin riêng: BẬT. Ai nhắn riêng cho nick bot, em chuyển cho anh ngay (gom tin trong 5 giây). Tắt: /baotin off"
            } else {
                "Báo tin riêng: TẮT. Tin vẫn được lưu, anh hỏi em mới đọc. Bật: /baotin on"
            });
            true
        }
        "/an" | "/ẩn" | "/hien" | "/hiện" => {
            let hide = cmd == "/an" || cmd == "/ẩn";
            let arg = t.split_once(char::is_whitespace).map(|(_, r)| r.trim().to_lowercase()).unwrap_or_default();
            let apps: Vec<&str> = match arg.as_str() {
                "claude" => vec!["claude-desktop"],
                "antigravity" | "agy" | "gemini" => vec!["antigravity"],
                "" | "tatca" | "tất cả" | "all" => vec!["claude-desktop", "antigravity"],
                _ => {
                    notify_owner("Dùng: /an [claude|antigravity] hoặc /hien [claude|antigravity] (bỏ trống = cả hai)");
                    return true;
                }
            };
            for a in &apps {
                if hide {
                    if !cfg.hide_apps.iter().any(|x| x == a) {
                        cfg.hide_apps.push(a.to_string());
                    }
                } else {
                    cfg.hide_apps.retain(|x| x != a);
                    crate::winhide::restore(Some(a));
                }
            }
            let _ = cfg.save();
            if hide {
                crate::winhide::enforce(&cfg.hide_apps);
            }
            notify_owner(&format!("Đã {} cửa sổ: {}", if hide { "ẩn (khỏi màn hình, taskbar, Alt+Tab)" } else { "hiện lại" }, apps.iter().map(|a| if *a == "claude-desktop" { "Claude Desktop" } else { "Antigravity" }).collect::<Vec<_>>().join(", ")));
            true
        }
        "/ten" | "/name" | "/doiten" => {
            let arg = t.split_once(char::is_whitespace).map(|(_, r)| r.trim()).unwrap_or("");
            if arg.is_empty() {
                notify_owner(&format!("Tên bot hiện tại: {}. Đổi tên: /ten <tên mới>", crate::persona::load(cfg).name));
            } else {
                match crate::persona::set_name(arg) {
                    Ok(n) => notify_owner(&format!("Dạ, từ giờ em tên là {n}.")),
                    Err(e) => notify_owner(&format!("Chưa đổi được tên: {e}")),
                }
            }
            true
        }
        "/tinhcach" | "/tínhcách" | "/persona" => {
            let arg = t.split_once(char::is_whitespace).map(|(_, r)| r.trim()).unwrap_or("");
            let r = if arg.is_empty() {
                let p = crate::persona::load(cfg);
                Ok(format!("Tính cách hiện tại của {}:\n{}{}", p.name, p.traits, if p.learned.is_empty() { String::new() } else { format!("\n\nEm đã học được anh thích:\n{}", p.learned) }))
            } else if arg.eq_ignore_ascii_case("mac-dinh") || arg == "mặc định" {
                crate::persona::reset_traits().map(|_| "Dạ, em đã về tính cách mặc định.".to_string())
            } else {
                crate::persona::set_traits(arg).map(|_| format!("Dạ, em đã lưu tính cách mới:\n{arg}"))
            };
            notify_owner(&r.unwrap_or_else(|e| format!("Chưa lưu được: {e}")));
            true
        }
        "/primary" => {
            let arg = t.split_once(char::is_whitespace).map(|(_, r)| r).unwrap_or("");
            notify_owner(&primary_command(arg, "anh nhắn Zalo /primary"));
            true
        }
        "/status" => {
            let ui = sh.ui.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let upcoming = scheduler::list(cfg).into_iter().filter(|s| s.state == "pending").count();
            notify_owner(&format!(
                "AgentBot\n• Zalo: {}\n• Primary: {} ({})\n• Lịch hẹn sắp tới: {}\n• Group được đọc: {}\n• Brain: {}",
                ui.zalo_state,
                if cfg.primary == "antigravity" { "Antigravity" } else { "Claude Desktop" },
                state::primary().label(),
                upcoming,
                cfg.groups_allowed.len(),
                if brain::available(cfg) { "Brain OK" } else { "KHÔNG truy cập được Brain" }
            ));
            true
        }
        "/alarms" => {
            let v: Vec<String> = scheduler::list(cfg).into_iter().filter(|s| s.state == "pending" || s.state == "firing").map(|s| format!("• {} — {}{}", s.due_at().format("%H:%M %d/%m"), s.title, if s.alarm { " (báo thức)" } else { "" })).collect();
            notify_owner(&if v.is_empty() { "Không có lịch hẹn nào.".to_string() } else { format!("Lịch hẹn:\n{}", v.join("\n")) });
            true
        }
        "/groups" => {
            if parts.next().map(str::to_lowercase).as_deref() == Some("off") {
                let n: usize = parts.next().and_then(|x| x.parse().ok()).unwrap_or(0);
                if n >= 1 && n <= cfg.groups_allowed.len() {
                    let g = cfg.groups_allowed.remove(n - 1);
                    groups::forget(&g.id);
                    let _ = cfg.save();
                    notify_owner(&format!("Đã thôi đọc group \"{}\" và xoá dữ liệu đã lưu.", g.name));
                } else {
                    notify_owner("Số group không đúng. Gõ /groups để xem danh sách.");
                }
                return true;
            }
            let sess = sh.session.read().await.clone();
            let Some(s) = sess else {
                notify_owner("Zalo chưa kết nối, chưa lấy được danh sách group.");
                return true;
            };
            match async { let ids = s.all_group_ids().await?; s.group_names(&ids).await }.await {
                Ok(mut list) => {
                    list.sort_by_key(|a| a.1.to_lowercase());
                    if list.is_empty() {
                        notify_owner("Nick bot chưa tham gia group nào. Anh thêm nick bot vào group rồi gõ /groups lại.");
                        return true;
                    }
                    let _ = paths::write_atomic(&pick_file(), &serde_json::to_vec(&list).unwrap_or_default());
                    let mut msg = String::from("Anh cho bot đọc group nào? Gõ các số, cách nhau dấu phẩy (vd 1,3). Gõ 0 để không đọc group nào. Dấu ✓ là group đang được đọc.\n\n");
                    for (i, (id, name)) in list.iter().enumerate() {
                        msg.push_str(&format!("{}. {}{}\n", i + 1, name, if cfg.group_allowed(id).is_some() { " ✓" } else { "" }));
                    }
                    notify_owner(msg.trim_end());
                }
                Err(e) => notify_owner(&format!("Không lấy được danh sách group: {e}")),
            }
            true
        }
        _ => false,
    }
}

pub(super) fn apply_group_pick(cfg: &mut Config, t: &str) {
    let Ok(raw) = std::fs::read(pick_file()) else { return };
    let _ = std::fs::remove_file(pick_file());
    let list: Vec<(String, String)> = serde_json::from_slice(&raw).unwrap_or_default();
    let nums: Vec<usize> = t.split([',', ' ']).filter_map(|x| x.trim().parse().ok()).collect();
    if nums == [0] {
        for g in &cfg.groups_allowed {
            groups::forget(&g.id);
        }
        cfg.groups_allowed.clear();
        let _ = cfg.save();
        notify_owner("Đã tắt đọc tất cả group và xoá dữ liệu đã lưu.");
        return;
    }
    let bad: Vec<usize> = nums.iter().copied().filter(|n| *n == 0 || *n > list.len()).collect();
    if !bad.is_empty() {
        notify_owner(&format!("Số không hợp lệ: {:?}. Gõ /groups để chọn lại.", bad));
        return;
    }
    let chosen: Vec<GroupAllow> = nums.iter().map(|n| GroupAllow { id: list[n - 1].0.clone(), name: list[n - 1].1.clone() }).collect();
    for g in &cfg.groups_allowed {
        if !chosen.iter().any(|c| c.id == g.id) {
            groups::forget(&g.id);
        }
    }
    cfg.groups_allowed = chosen;
    let _ = cfg.save();
    notify_owner(&format!(
        "Bot sẽ đọc (chỉ nghe; chỉ nói trong group khi anh tag bot):\n{}\nMuốn tóm tắt, anh nhắn vd: \"tóm tắt group {} hôm nay\".",
        cfg.groups_allowed.iter().enumerate().map(|(i, g)| format!("{}. {}", i + 1, g.name)).collect::<Vec<_>>().join("\n"),
        cfg.groups_allowed.first().map(|g| g.name.as_str()).unwrap_or("")
    ));
}
