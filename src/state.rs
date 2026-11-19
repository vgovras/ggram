//! UI state kept between runs, next to the TDLib database: the last opened chat.

use std::path::PathBuf;

use relm4::gtk::glib;

fn last_chat_path() -> PathBuf {
    glib::user_data_dir().join("ggram").join("last-chat")
}

pub fn last_chat() -> Option<i64> {
    std::fs::read_to_string(last_chat_path())
        .ok()?
        .trim()
        .parse()
        .ok()
}

pub fn save_last_chat(chat_id: i64) {
    let _ = std::fs::write(last_chat_path(), chat_id.to_string());
}

pub fn forget_last_chat() {
    let _ = std::fs::remove_file(last_chat_path());
}
