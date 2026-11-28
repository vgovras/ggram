use std::path::PathBuf;

use crate::libs::paths::data_file;

fn path() -> PathBuf {
    data_file("last-chat")
}

pub fn load() -> Option<i64> {
    std::fs::read_to_string(path()).ok()?.trim().parse().ok()
}

pub fn save(chat_id: i64) {
    let _ = std::fs::write(path(), chat_id.to_string());
}

pub fn forget() {
    let _ = std::fs::remove_file(path());
}
