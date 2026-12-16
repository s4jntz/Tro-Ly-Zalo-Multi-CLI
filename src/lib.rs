//! AgentBot — tro ly ca nhan qua Zalo. Thu vien dung chung cho `agentbot` (dong lenh) va `DCB` (app HUD, chi Windows).

pub mod agents;
pub mod brain;
pub mod config;
pub mod daemon;
pub mod groups;
pub mod os;
pub mod weather;
pub mod update;
#[cfg(windows)]
pub mod gui;
#[cfg(windows)]
pub mod hud;
pub mod inbox;
pub mod memory_hooks;
pub mod paths;
pub mod persona;
pub mod primary_cli;
pub mod scheduler;
pub mod secret;
pub mod state;
pub mod zalo;
pub mod zrpc;
#[cfg(windows)]
pub mod winhide;
#[cfg(not(windows))]
#[path = "winhide_stub.rs"]
pub mod winhide;
// ban macOS/Linux cung duoc kiem kieu khi build tren Windows
#[cfg(windows)]
#[allow(dead_code)]
#[path = "winhide_stub.rs"]
mod winhide_stub_check;
pub mod memstore;
pub mod restore;
pub mod tts;
pub mod sentry_voice;
pub mod nag;
pub mod retort;
pub mod unsend;
pub mod typing;
pub mod swear;
pub mod telegram;
pub mod vault;
pub mod backup;
pub mod gdrive;
pub mod voice;
pub mod kb;
pub mod mailbox;
pub mod maildraft;
pub mod fbweb;
pub mod busy;
pub mod fbreply;
pub mod gemweb;
pub mod gemimage;
pub mod recycle;
pub mod imagejob;
pub mod imgintake;
#[cfg(windows)]
pub mod camera;
#[cfg(not(windows))]
#[path = "camera_stub.rs"]
pub mod camera;
#[cfg(windows)]
#[allow(dead_code)]
#[path = "camera_stub.rs"]
mod camera_stub_check;
pub mod sentry;
pub mod ezviz;
pub mod gcal;
pub mod gweb;
pub mod contacts;
pub mod guest;
