use relm4::gtk::{self, gio, prelude::*};

/// A stream for a local audio or video file. When GTK's backend can't play it (a missing
/// codec), the file opens in the default application and `on_failed` runs.
pub fn open_stream(
    path: &str,
    window: Option<gtk::Window>,
    on_failed: impl Fn() + 'static,
) -> gtk::MediaFile {
    let stream = gtk::MediaFile::for_filename(path);
    let path = path.to_owned();
    stream.connect_error_notify(move |stream| {
        if stream.error().is_none() {
            return;
        }
        on_failed();
        open_with_default_app(window.as_ref(), &path);
    });
    stream
}

pub fn open_with_default_app(window: Option<&gtk::Window>, path: &str) {
    let launcher = gtk::FileLauncher::new(Some(&gio::File::for_path(path)));
    launcher.launch(window, gio::Cancellable::NONE, |_| {});
}
