use std::cell::Cell;
use std::rc::Rc;

use relm4::adw::prelude::*;
use relm4::{Sender, adw, gtk};
use tdlib_rs::enums;
use tdlib_rs::functions;
use tdlib_rs::types::User;

use super::{SettingsMsg, toast_error};
use crate::components::avatar;
use crate::components::chat_tile::avatar_text;
use crate::libs::tdlib::{self, call};
use crate::modules::phone;
use crate::modules::store::{SharedStore, user_name};

const AVATAR_SIZE: i32 = 96;

#[derive(Clone)]
pub struct Profile {
    group: adw::PreferencesGroup,
    avatar: adw::Avatar,
    avatar_file: Rc<Cell<i32>>,
    name: gtk::Label,
    username: gtk::Label,
    phone: gtk::Label,
    separator: gtk::Label,
    store: SharedStore,
    toast: Sender<SettingsMsg>,
}

impl Profile {
    pub fn new(store: SharedStore, toast: Sender<SettingsMsg>) -> Self {
        let avatar = adw::Avatar::builder()
            .size(AVATAR_SIZE)
            .show_initials(true)
            .halign(gtk::Align::Center)
            .build();
        let name = gtk::Label::builder().css_classes(["profile-name"]).build();
        let username = gtk::Label::builder().css_classes(["dim-label"]).build();
        let phone = gtk::Label::builder().css_classes(["dim-label"]).build();
        let separator = gtk::Label::builder()
            .label("·")
            .css_classes(["dim-label"])
            .visible(false)
            .build();
        // "phone · @username" on one line, as in the design.
        let contact = gtk::Box::builder()
            .spacing(6)
            .halign(gtk::Align::Center)
            .build();
        contact.append(&phone);
        contact.append(&separator);
        contact.append(&username);

        let header = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(8)
            .halign(gtk::Align::Center)
            .margin_top(12)
            .build();
        // adw::Avatar clips its own shadow, so the accent ring is a box around it.
        let ring = gtk::Box::builder()
            .css_classes(["profile-avatar-ring"])
            .halign(gtk::Align::Center)
            .build();
        ring.append(&avatar);
        header.append(&ring);
        header.append(&name);
        header.append(&contact);

        let group = adw::PreferencesGroup::new();
        group.add(&header);

        Self {
            group,
            avatar,
            avatar_file: Rc::default(),
            name,
            username,
            phone,
            separator,
            store,
            toast,
        }
    }

    pub fn widget(&self) -> &adw::PreferencesGroup {
        &self.group
    }

    /// The signed-in user from the store, or `getMe` when the store doesn't have it yet.
    pub fn load(&self) {
        let known = self.store.borrow().my_user().cloned();
        if let Some(user) = known {
            self.show(&user);
            return;
        }

        let profile = self.clone();
        relm4::spawn_local(async move {
            match call(functions::get_me(tdlib::client_id())).await {
                Ok(enums::User::User(user)) => profile.show(&user),
                Err(error) => toast_error(&profile.toast, &error),
            }
        });
    }

    fn show(&self, user: &User) {
        let name = user_name(user);
        self.avatar.set_text(Some(&avatar_text(&name)));
        self.name.set_label(&name);
        avatar::bind(
            &self.avatar,
            &self.avatar_file,
            user.profile_photo.as_ref().map(|photo| &photo.small),
        );

        let username = user
            .usernames
            .as_ref()
            .and_then(|usernames| usernames.active_usernames.first());
        self.username.set_visible(username.is_some());
        if let Some(username) = username {
            self.username.set_label(&format!("@{username}"));
        }

        let has_phone = !user.phone_number.is_empty();
        self.separator.set_visible(has_phone && username.is_some());
        self.phone.set_visible(has_phone);
        if has_phone {
            self.phone.set_label(&format!("+{}", user.phone_number));
            let (label, number) = (self.phone.clone(), user.phone_number.clone());
            relm4::spawn_local(async move { label.set_label(&phone::format(&number).await) });
        }
    }
}
