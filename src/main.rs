mod app;
mod auth;
mod avatars;
mod bench;
mod chat_info;
mod chat_list;
mod chat_view;
mod markup;
mod message_row;
mod state;
mod td;

use relm4::gtk::{gdk, glib};

fn main() {
    use_freedesktop_notifications();
    let app = relm4::RelmApp::new("dev.ggram.Ggram");
    relm4::set_global_css(include_str!("../data/style.css"));
    add_adwaita_icon_fallback();
    app.run::<app::App>(());
}

/// GNOME Shell drops notifications from GLib's default `gtk` backend unless the
/// app id has an installed `.desktop` file, which the container and AppImage lack.
fn use_freedesktop_notifications() {
    if std::env::var_os("GNOTIFICATION_BACKEND").is_some() {
        return;
    }

    // SAFETY: runs first in `main`, before GTK, TDLib or any other thread starts.
    unsafe { std::env::set_var("GNOTIFICATION_BACKEND", "freedesktop") };
}

/// GTK only falls back from the user's icon theme to hicolor, not Adwaita, so a
/// theme like Fluent lacks icons libadwaita uses (`avatar-default-symbolic`).
/// Adwaita's symbolic folders become unthemed icons, looked up after the theme.
fn add_adwaita_icon_fallback() {
    let Some(display) = gdk::Display::default() else {
        return;
    };
    let theme = relm4::gtk::IconTheme::for_display(&display);

    for data_dir in glib::system_data_dirs() {
        let Ok(folders) = std::fs::read_dir(data_dir.join("icons/Adwaita/symbolic")) else {
            continue;
        };
        for folder in folders.flatten() {
            theme.add_search_path(folder.path());
        }
    }
}
