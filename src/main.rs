mod app;
mod bench;
mod components;
mod features;
mod libs;
mod modules;

use std::path::PathBuf;

use gettextrs::{LocaleCategory, bind_textdomain_codeset, bindtextdomain, setlocale, textdomain};
use relm4::gtk::prelude::*;
use relm4::gtk::{gdk, glib};

use crate::modules::preferences::{self, Language};

/// Every feature's stylesheet, in cascade order: a new feature adds one line.
const STYLES: &str = concat!(
    include_str!("../data/base.css"),
    "\n",
    include_str!("components/chat_tile.css"),
    "\n",
    include_str!("features/sidebar/chat_list/chat_list.css"),
    "\n",
    include_str!("features/sidebar/sidebar.css"),
    include_str!("components/search_entry.css"),
    include_str!("components/menu.css"),
    include_str!("features/contacts/contacts.css"),
    include_str!("features/sidebar/global_search/global_search.css"),
    include_str!("features/settings/settings.css"),
    "\n",
    include_str!("features/sidebar/folders/folders.css"),
    "\n",
    include_str!("components/chat_header.css"),
    "\n",
    include_str!("features/chat/history/history.css"),
    include_str!("components/message_bubble/message_bubble.css"),
    "\n",
    include_str!("features/chat/selection/selection.css"),
    "\n",
    include_str!("components/composer/composer.css"),
    "\n",
    include_str!("features/chat/pinned/pinned.css"),
    "\n",
    include_str!("features/reactions/reactions.css"),
    "\n",
    "\n",
    include_str!("features/profile/profile.css"),
    "\n",
    include_str!("features/auth/auth.css"),
);

fn main() {
    use_freedesktop_notifications();
    let language = preferences::load().language;
    use_chosen_language(language);
    init_translations(language);
    let app = relm4::RelmApp::new("dev.ggram.Ggram");
    relm4::main_application().connect_startup(|_| load_styles());
    relm4::gtk::gio::resources_register_include!("ggram.gresource")
        .expect("the bundled icons are valid");
    add_adwaita_icon_fallback();
    app.run::<app::App>(());
}

/// Above the user's `~/.config/gtk-4.0/gtk.css` (USER priority): themes like Fluent install a
/// full stylesheet there, which otherwise overrides the design wherever it sets a property.
pub const STYLE_PRIORITY: u32 = relm4::gtk::STYLE_PROVIDER_PRIORITY_USER + 1;

fn load_styles() {
    let provider = relm4::gtk::CssProvider::new();
    provider.load_from_string(STYLES);
    if let Some(display) = gdk::Display::default() {
        relm4::gtk::style_context_add_provider_for_display(&display, &provider, STYLE_PRIORITY);
    }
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

/// gettext reads `LANGUAGE` before the locale, so the Settings choice wins over the system's.
fn use_chosen_language(language: Language) {
    let Some(language) = language.gettext_language() else {
        return;
    };

    // SAFETY: runs in `main` before GTK, TDLib or any other thread starts.
    unsafe { std::env::set_var("LANGUAGE", language) };
}

/// Catalogs are `ggram.mo` in the AppImage's `usr/share/locale`, or in `build/locale` for
/// dev runs (`make po`). The locale comes from the environment, English when there is none.
fn init_translations(language: Language) {
    let locale_dir = match std::env::var_os("APPDIR") {
        Some(appdir) => PathBuf::from(appdir).join("usr/share/locale"),
        None => PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/build/locale")),
    };

    // SAFETY: runs in `main` before GTK, TDLib or any other thread starts.
    unsafe {
        setlocale(LocaleCategory::LcAll, "");
        if let Some(locale) = language.messages_locale() {
            setlocale(LocaleCategory::LcMessages, locale);
        }
    }
    bindtextdomain("ggram", locale_dir).expect("the locale directory is a valid path");
    bind_textdomain_codeset("ggram", "UTF-8").expect("the catalog codeset is valid");
    textdomain("ggram").expect("the text domain is valid");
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
