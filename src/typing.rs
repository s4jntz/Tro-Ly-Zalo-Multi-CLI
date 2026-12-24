//! Trang thai "dang soan tin" tren Zalo khi bot chuan bi tra loi anh.
//! DCB bat khi giao tin anh cho Primary, gui lai moi 5 giay, tat khi da gui tra loi vao cuoc tro chuyen do
//! hoac het han (mac dinh 2 phut; Primary keo dai bang `agentbot.exe typing --to <id tin anh>`).

use std::{collections::HashMap, sync::Mutex, time::{Duration, Instant}};

static ACTIVE: Mutex<Option<HashMap<(String, bool), Instant>>> = Mutex::new(None);

/// Bat (hoac keo dai) typing trong `secs` giay
pub fn start(thread: &str, is_group: bool, secs: u64) {
    if thread.is_empty() {
        return;
    }
    if let Ok(mut g) = ACTIVE.lock() {
        g.get_or_insert_with(HashMap::new).insert((thread.to_string(), is_group), Instant::now() + Duration::from_secs(secs.clamp(5, 1800)));
    }
}

pub fn stop(thread: &str, is_group: bool) {
    if let Ok(mut g) = ACTIVE.lock() {
        if let Some(m) = g.as_mut() {
            m.remove(&(thread.to_string(), is_group));
        }
    }
}

/// Cac cuoc tro chuyen con dang typing (bo cai het han)
pub fn due() -> Vec<(String, bool)> {
    let now = Instant::now();
    let Ok(mut g) = ACTIVE.lock() else { return vec![] };
    let m = g.get_or_insert_with(HashMap::new);
    m.retain(|_, t| *t > now);
    m.keys().cloned().collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn start_stop() {
        super::start("t1", false, 60);
        assert!(super::due().contains(&("t1".to_string(), false)));
        super::stop("t1", false);
        assert!(!super::due().contains(&("t1".to_string(), false)));
    }
}
