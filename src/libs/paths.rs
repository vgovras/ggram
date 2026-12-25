use std::os::unix::fs::DirBuilderExt;
use std::path::PathBuf;
use std::time::Duration;

use relm4::gtk::glib;

const STALE_AFTER: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// A file in ggram's data directory, next to the TDLib database.
pub fn data_file(name: &str) -> PathBuf {
    glib::user_data_dir().join("ggram").join(name)
}

fn cache_directory(name: &str) -> PathBuf {
    glib::user_cache_dir().join("ggram").join(name)
}

/// A new file name in a private cache directory, for a file about to be sent.
pub fn new_cache_file(directory: &str, extension: &str) -> std::io::Result<PathBuf> {
    let path = cache_directory(directory);
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&path)?;
    Ok(path.join(format!("{directory}-{}.{extension}", glib::real_time())))
}

/// Deletes files left behind by a crash or never sent.
pub fn remove_stale_cache_files(directory: &str) {
    let Ok(entries) = std::fs::read_dir(cache_directory(directory)) else {
        return;
    };
    for entry in entries.flatten() {
        let is_stale = entry
            .metadata()
            .and_then(|metadata| metadata.modified())
            .and_then(|modified| modified.elapsed().map_err(std::io::Error::other))
            .is_ok_and(|age| age > STALE_AFTER);
        if is_stale {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}
