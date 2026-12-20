use gettextrs::gettext;
use relm4::gtk::{self, gio, glib, prelude::*};

use crate::components::widgets::confirm;

const ALLOWED_SCHEMES: [&str; 5] = ["http", "https", "tg", "mailto", "tel"];

pub fn open(parent: &impl IsA<gtk::Widget>, uri: &str) {
    let allowed = glib::Uri::peek_scheme(uri)
        .is_some_and(|scheme| ALLOWED_SCHEMES.contains(&scheme.to_ascii_lowercase().as_str()));
    if !allowed {
        return;
    }
    let window = parent.root().and_downcast::<gtk::Window>();
    let uri_owned = uri.to_owned();
    confirm(
        parent,
        &gettext("Open This Link?"),
        uri,
        &gettext("_Open"),
        move || {
            gtk::UriLauncher::new(&uri_owned).launch(
                window.as_ref(),
                gio::Cancellable::NONE,
                |_| {},
            );
        },
    );
}
