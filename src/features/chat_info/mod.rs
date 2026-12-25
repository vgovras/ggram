pub mod rows;

use gettextrs::gettext;
use relm4::adw::prelude::*;
use relm4::gtk::gdk;
use relm4::{RelmWidgetExt, adw, gtk};
use tdlib_rs::types::Chat;

use crate::components::chat_tile::{IdentityBadge, avatar_text};
use crate::modules::identity::Special;
use crate::modules::store::Store;
use rows::{add_about, detail_row, notifications_row};

/// Shows the dialog at once; the bio or description row appears when TDLib answers.
pub fn present(
    parent: &impl IsA<gtk::Widget>,
    store: &Store,
    chat: &Chat,
    avatar: Option<&gdk::Texture>,
) {
    show(parent, store, chat, avatar, None);
}

/// The same for someone else than the open chat, with a button that opens the chat with them.
pub fn present_with_message(
    parent: &impl IsA<gtk::Widget>,
    store: &Store,
    chat: &Chat,
    avatar: Option<&gdk::Texture>,
    on_message: impl Fn() + 'static,
) {
    let button = gtk::Button::builder()
        .label(gettext("Message"))
        .halign(gtk::Align::Center)
        .margin_top(8)
        .css_classes(["pill", "suggested-action"])
        .build();
    button.connect_clicked(move |button| {
        if let Some(dialog) = button.ancestor(adw::Dialog::static_type()) {
            dialog.downcast::<adw::Dialog>().unwrap().close();
        }
        on_message();
    });
    show(parent, store, chat, avatar, Some(&button));
}

fn show(
    parent: &impl IsA<gtk::Widget>,
    store: &Store,
    chat: &Chat,
    avatar: Option<&gdk::Texture>,
    message: Option<&gtk::Button>,
) {
    let special = store.special(chat);
    let title = store.display_title(chat);
    let badge = IdentityBadge::new();
    badge.set(store.identity(chat, false));

    let details = adw::PreferencesGroup::new();
    let (dialog, toasts) = dialog(
        &title,
        &store.chat_subtitle(chat),
        avatar.filter(|_| special.is_none()),
        special,
        &badge,
        message,
        &details,
    );
    details.add(&notifications_row(chat));
    for (label, value) in store.profile_details(chat) {
        details.add(&detail_row(label, &value, &toasts));
    }
    fit_to_window(&dialog, parent);
    dialog.present(Some(parent));

    add_about(&details, chat, &toasts);
}

/// Two thirds of the window wide and most of its height, within readable bounds.
/// On narrow windows libadwaita turns the dialog into a bottom sheet anyway.
fn fit_to_window(dialog: &adw::Dialog, parent: &impl IsA<gtk::Widget>) {
    let Some(window) = parent.root() else {
        return;
    };

    dialog.set_content_width((window.width() * 2 / 3).clamp(360, 600));
    dialog.set_content_height((window.height() * 4 / 5).clamp(360, 800));
}

fn dialog(
    title: &str,
    subtitle: &str,
    avatar: Option<&gdk::Texture>,
    special: Option<Special>,
    badge: &IdentityBadge,
    message: Option<&gtk::Button>,
    details: &adw::PreferencesGroup,
) -> (adw::Dialog, adw::ToastOverlay) {
    let badge_root = &badge.root;
    let actions = gtk::Box::new(gtk::Orientation::Vertical, 0);
    actions.set_visible(message.is_some());
    if let Some(message) = message {
        actions.append(message);
    }
    relm4::view! {
        dialog = adw::Dialog {
            set_title: &gettext("Chat Info"),

            #[wrap(Some)]
            #[name = "toasts"]
            set_child = &adw::ToastOverlay {
                #[wrap(Some)]
                set_child = &adw::ToolbarView {
                    add_top_bar = &adw::HeaderBar {},

                    #[wrap(Some)]
                    set_content = &gtk::ScrolledWindow {
                        set_propagate_natural_height: true,
                        set_hscrollbar_policy: gtk::PolicyType::Never,

                        gtk::Box {
                            set_orientation: gtk::Orientation::Vertical,
                            set_spacing: 8,
                            set_margin_horizontal: 24,
                            set_margin_bottom: 24,

                            adw::Avatar {
                                set_size: 96,
                                set_show_initials: special.is_none(),
                                set_icon_name: special.map(Special::icon),
                                set_text: Some(&avatar_text(title)),
                                set_custom_image: avatar,
                                set_margin_bottom: 8,
                            },

                            gtk::Box {
                                set_halign: gtk::Align::Center,

                                gtk::Label {
                                    set_label: title,
                                    add_css_class: "title-2",
                                    set_wrap: true,
                                    set_justify: gtk::Justification::Center,
                                },

                                #[local_ref]
                                badge_root -> gtk::Box {},
                            },

                            gtk::Label {
                                set_label: subtitle,
                                add_css_class: "dim-label",
                            },

                            #[local_ref]
                            actions -> gtk::Box {},

                            #[local_ref]
                            details -> adw::PreferencesGroup {
                                set_margin_top: 16,
                            },
                        },
                    },
                },
            },
        }
    }
    (dialog, toasts)
}
