//! Shared pieces of chat rows and dialogs: the special-chat avatar and the identity mark.

use std::cell::Cell;
use std::rc::Rc;

use relm4::adw::prelude::*;
use relm4::{adw, gtk};
use tdlib_rs::types::File;

use crate::avatars;
use crate::td::{Identity, Special};

/// Shows a special chat's icon, or the photo with initials as a fallback.
pub fn bind_avatar(
    avatar: &adw::Avatar,
    bound_file: &Rc<Cell<i32>>,
    title: &str,
    photo: Option<&File>,
    special: Option<Special>,
) {
    avatar.set_text(Some(title));
    avatar.set_show_initials(special.is_none());
    avatar.set_icon_name(special.map(Special::icon));
    avatars::bind(avatar, bound_file, photo.filter(|_| special.is_none()));
}

/// The mark next to a name: an icon (verified, premium) or an outlined word (scam, fake).
pub struct IdentityBadge {
    pub root: gtk::Box,
    icon: gtk::Image,
    chip: gtk::Label,
}

impl IdentityBadge {
    pub fn new() -> Self {
        let icon = gtk::Image::builder().pixel_size(16).visible(false).build();
        icon.add_css_class("identity-badge");
        let chip = gtk::Label::builder().visible(false).build();
        chip.add_css_class("identity-chip");
        let root = gtk::Box::builder()
            .valign(gtk::Align::Center)
            .visible(false)
            .build();
        root.append(&icon);
        root.append(&chip);

        IdentityBadge { root, icon, chip }
    }

    pub fn set(&self, identity: Option<Identity>) {
        let (icon, word) = match identity {
            Some(Identity::Verified) => (Some("ggram-verified-symbolic"), None),
            Some(Identity::Premium) => (Some("starred-symbolic"), None),
            Some(Identity::Scam) => (None, Some("SCAM")),
            Some(Identity::Fake) => (None, Some("FAKE")),
            None => (None, None),
        };

        self.icon.set_icon_name(icon);
        self.icon.set_visible(icon.is_some());
        self.chip.set_label(word.unwrap_or_default());
        self.chip.set_visible(word.is_some());
        self.root.set_visible(identity.is_some());
    }
}
