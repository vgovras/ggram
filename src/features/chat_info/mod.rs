mod rows;

use relm4::adw::prelude::*;
use relm4::gtk::gdk;
use relm4::{RelmWidgetExt, adw, gtk};
use tdlib_rs::types::Chat;

use crate::modules::chat_tile::IdentityBadge;
use crate::modules::identity::Special;
use crate::modules::store::Store;
use rows::{about_request, copy_row, notifications_row, spawn_phone_format};

/// Shows the dialog at once; the bio or description row appears when TDLib answers.
pub fn present(
    parent: &impl IsA<gtk::Widget>,
    store: &Store,
    chat: &Chat,
    avatar: Option<&gdk::Texture>,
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
        &details,
    );
    details.add(&notifications_row(chat));
    for (label, value) in store.profile_details(chat) {
        let row = match label {
            "Username" => copy_row(
                "avatar-default-symbolic",
                label,
                &value,
                &format!("https://t.me/{}", value.trim_start_matches('@')),
                &toasts,
            ),
            _ => copy_row("call-start-symbolic", label, &value, &value, &toasts),
        };
        if label == "Phone" {
            spawn_phone_format(&row, &value);
        }
        details.add(&row);
    }
    fit_to_window(&dialog, parent);
    dialog.present(Some(parent));

    let Some((label, request)) = about_request(&chat.r#type) else {
        return;
    };
    relm4::spawn_local(async move {
        let Some(text) = request.await.filter(|text| !text.is_empty()) else {
            return;
        };
        details.add(&copy_row(
            "dialog-information-symbolic",
            label,
            &text,
            &text,
            &toasts,
        ));
    });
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
    details: &adw::PreferencesGroup,
) -> (adw::Dialog, adw::ToastOverlay) {
    let badge_root = &badge.root;
    relm4::view! {
        dialog = adw::Dialog {
            set_title: "Chat Info",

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
                                set_text: Some(title),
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
