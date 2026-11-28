use std::path::PathBuf;

use relm4::gtk::glib;

/// A file in ggram's data directory, next to the TDLib database.
pub fn data_file(name: &str) -> PathBuf {
    glib::user_data_dir().join("ggram").join(name)
}
