//! Chat info dialog: avatar, name, status, username, phone, and the bio or description.

use std::future::Future;
use std::pin::Pin;

use relm4::adw::prelude::*;
use relm4::gtk::gdk;
use relm4::{RelmWidgetExt, adw, gtk};
use tdlib_rs::enums::{self, ChatType};
use tdlib_rs::functions;
use tdlib_rs::types::Chat;

use crate::td::{self, Store};

/// Shows the dialog at once; the bio or description row appears when TDLib answers.
pub fn present(
    parent: &impl IsA<gtk::Widget>,
    store: &Store,
    chat: &Chat,
    avatar: Option<&gdk::Texture>,
) {
    let details = adw::PreferencesGroup::new();
    for (label, value) in store.profile_details(chat) {
        details.add(&property_row(label, &value));
    }

    let dialog = dialog(&chat.title, &store.chat_subtitle(chat), avatar, &details);
    fit_to_window(&dialog, parent);
    dialog.present(Some(parent));

    let Some((label, request)) = about_request(&chat.r#type) else {
        return;
    };
    relm4::spawn_local(async move {
        let Some(text) = request.await.filter(|text| !text.is_empty()) else {
            return;
        };
        details.add(&property_row(label, &text));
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

type AboutRequest = Pin<Box<dyn Future<Output = Option<String>>>>;

/// The profile's long text: a user's bio or a group's description, with its row label.
fn about_request(chat_type: &ChatType) -> Option<(&'static str, AboutRequest)> {
    let client_id = td::client_id();

    match *chat_type {
        ChatType::Private(ref t) => {
            let user_id = t.user_id;
            Some((
                "Bio",
                Box::pin(async move {
                    let Ok(enums::UserFullInfo::UserFullInfo(info)) =
                        functions::get_user_full_info(user_id, client_id).await
                    else {
                        return None;
                    };
                    info.bio.map(|bio| bio.text)
                }),
            ))
        }
        ChatType::Supergroup(ref t) => {
            let supergroup_id = t.supergroup_id;
            Some((
                "Description",
                Box::pin(async move {
                    let Ok(enums::SupergroupFullInfo::SupergroupFullInfo(info)) =
                        functions::get_supergroup_full_info(supergroup_id, client_id).await
                    else {
                        return None;
                    };
                    Some(info.description)
                }),
            ))
        }
        ChatType::BasicGroup(ref t) => {
            let basic_group_id = t.basic_group_id;
            Some((
                "Description",
                Box::pin(async move {
                    let Ok(enums::BasicGroupFullInfo::BasicGroupFullInfo(info)) =
                        functions::get_basic_group_full_info(basic_group_id, client_id).await
                    else {
                        return None;
                    };
                    Some(info.description)
                }),
            ))
        }
        ChatType::Secret(_) => None,
    }
}

fn dialog(
    title: &str,
    subtitle: &str,
    avatar: Option<&gdk::Texture>,
    details: &adw::PreferencesGroup,
) -> adw::Dialog {
    relm4::view! {
        dialog = adw::Dialog {
            set_title: "Chat Info",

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
                            set_show_initials: true,
                            set_text: Some(title),
                            set_custom_image: avatar,
                            set_margin_bottom: 8,
                        },

                        gtk::Label {
                            set_label: title,
                            add_css_class: "title-2",
                            set_wrap: true,
                            set_justify: gtk::Justification::Center,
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
        }
    }
    dialog
}

/// A small label over a selectable value, libadwaita's `property` row style.
fn property_row(label: &str, value: &str) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title(label)
        .subtitle(value)
        .use_markup(false)
        .subtitle_selectable(true)
        .build();
    row.add_css_class("property");
    row
}
