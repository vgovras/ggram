//! Chat info dialog: avatar, name, status, username, phone, and the bio or description.

use std::future::Future;
use std::pin::Pin;

use relm4::adw::prelude::*;
use relm4::gtk::gdk;
use relm4::{RelmWidgetExt, adw, gtk};
use tdlib_rs::enums::{self, ChatType};
use tdlib_rs::functions;
use tdlib_rs::types::Chat;

use crate::badges::IdentityBadge;
use crate::td::{self, Store};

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

/// Mute switch: the same `mute_for` change as the chat list's menu.
fn notifications_row(chat: &Chat) -> adw::SwitchRow {
    let row = adw::SwitchRow::builder()
        .title("Notifications")
        .active(!td::is_muted(chat))
        .build();
    let (chat_id, settings) = (chat.id, chat.notification_settings.clone());
    row.connect_active_notify(move |row| {
        let mut settings = settings.clone();
        settings.use_default_mute_for = false;
        settings.mute_for = if row.is_active() { 0 } else { i32::MAX };
        relm4::spawn_local(async move {
            let _ =
                functions::set_chat_notification_settings(chat_id, settings, td::client_id()).await;
        });
    });
    row
}

/// "+380671234567" → "+380 67 123 45 67", once TDLib answers.
fn spawn_phone_format(row: &adw::ActionRow, phone: &str) {
    let digits: String = phone.chars().filter(char::is_ascii_digit).collect();
    let row = row.clone();
    relm4::spawn_local(async move {
        let Ok(enums::PhoneNumberInfo::PhoneNumberInfo(info)) =
            functions::get_phone_number_info(digits, td::client_id()).await
        else {
            return;
        };
        if !info.formatted_phone_number.is_empty() {
            row.set_subtitle(&format!("+{}", info.formatted_phone_number));
        }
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
    special: Option<td::Special>,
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
                                set_icon_name: special.map(td::Special::icon),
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

/// A label over a value with an icon; a click copies `copy` and shows a toast.
fn copy_row(
    icon: &str,
    label: &str,
    value: &str,
    copy: &str,
    toasts: &adw::ToastOverlay,
) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title(label)
        .subtitle(value)
        .use_markup(false)
        .activatable(true)
        .build();
    row.add_css_class("property");
    row.add_prefix(&gtk::Image::from_icon_name(icon));

    let (copy, toasts) = (copy.to_owned(), toasts.clone());
    row.connect_activated(move |row| {
        row.clipboard().set_text(&copy);
        toasts.add_toast(adw::Toast::new("Copied to clipboard"));
    });
    row
}
