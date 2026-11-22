mod app;
mod auth;
mod avatars;
mod bench;
mod chat_info;
mod chat_list;
mod chat_view;
mod features;
mod forward_dialog;
mod libs;
mod markup;
mod media;
mod media_viewer;
mod message_row;
mod modules;
mod state;
mod td;

use relm4::gtk::{gdk, glib};

fn main() {
    use_freedesktop_notifications();
    let app = relm4::RelmApp::new("dev.ggram.Ggram");
    relm4::set_global_css(include_str!("../data/style.css"));
    relm4::gtk::gio::resources_register_include!("ggram.gresource")
        .expect("the bundled icons are valid");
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
    theme.add_resource_path("/dev/ggram/Ggram/icons");

    for data_dir in glib::system_data_dirs() {
        let Ok(folders) = std::fs::read_dir(data_dir.join("icons/Adwaita/symbolic")) else {
            continue;
        };
        for folder in folders.flatten() {
            theme.add_search_path(folder.path());
        }
    }
}
