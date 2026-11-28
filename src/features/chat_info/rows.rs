use std::future::Future;
use std::pin::Pin;

use gettextrs::gettext;
use relm4::adw::prelude::*;
use relm4::{adw, gtk};
use tdlib_rs::enums::{self, ChatType};
use tdlib_rs::functions;
use tdlib_rs::types::Chat;

use crate::libs::tdlib;
use crate::libs::tdlib::fire;
use crate::modules::store;
use crate::modules::{chats, phone};

pub fn notifications_row(chat: &Chat) -> adw::SwitchRow {
    let row = adw::SwitchRow::builder()
        .title(gettext("Notifications"))
        .active(!store::is_muted(chat))
        .build();
    let (chat_id, settings) = (chat.id, chat.notification_settings.clone());
    row.connect_active_notify(move |row| {
        let (settings, is_muted) = (settings.clone(), !row.is_active());
        fire(chats::set_muted(chat_id, settings, is_muted));
    });
    row
}

/// A profile detail row: username (copies its link), phone (formatted once TDLib answers), or
/// any other value (copies itself).
pub fn detail_row(key: &str, value: &str, toasts: &adw::ToastOverlay) -> adw::ActionRow {
    let row = match key {
        "Username" => copy_row(
            "avatar-default-symbolic",
            &gettext("Username"),
            value,
            &format!("https://t.me/{}", value.trim_start_matches('@')),
            toasts,
        ),
        _ => copy_row(
            "call-start-symbolic",
            &gettext("Phone"),
            value,
            value,
            toasts,
        ),
    };
    if key == "Phone" {
        spawn_phone_format(&row, value);
    }
    row
}

/// Adds the bio or description once TDLib answers; the group may already be off screen.
pub fn add_about(group: &adw::PreferencesGroup, chat: &Chat, toasts: &adw::ToastOverlay) {
    let Some((label, request)) = about_request(&chat.r#type) else {
        return;
    };
    let (group, toasts) = (group.clone(), toasts.clone());
    relm4::spawn_local(async move {
        let Some(text) = request.await.filter(|text| !text.is_empty()) else {
            return;
        };
        group.add(&copy_row(
            "dialog-information-symbolic",
            &label,
            &text,
            &text,
            &toasts,
        ));
    });
}

fn spawn_phone_format(row: &adw::ActionRow, phone: &str) {
    let (row, phone) = (row.clone(), phone.to_owned());
    relm4::spawn_local(async move { row.set_subtitle(&phone::format(&phone).await) });
}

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
        toasts.add_toast(adw::Toast::new(&gettext("Copied to clipboard")));
    });
    row
}

type AboutRequest = Pin<Box<dyn Future<Output = Option<String>>>>;

fn about_request(chat_type: &ChatType) -> Option<(String, AboutRequest)> {
    let client_id = tdlib::client_id();

    match *chat_type {
        ChatType::Private(ref t) => {
            let user_id = t.user_id;
            Some((
                gettext("Bio"),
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
                gettext("Description"),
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
                gettext("Description"),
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
