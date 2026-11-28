use std::cmp::Ordering;

use relm4::adw::prelude::*;
use relm4::gtk;
use relm4::gtk::gio;
use relm4::typed_view::list::RelmListItem;

use crate::features::sidebar::row_actions::{RowState, fill_row_menu};
use crate::libs::widgets::add_context_menu;
use crate::modules::chat_tile::{ChatTile, ChatTileData, TileLayout};

pub(super) struct ChatRow {
    pub(super) id: i64,
    pub(super) order: i64,
    pub(super) tile: ChatTileData,
    /// "You" or a group member's first name, or "Draft", highlighted before the preview.
    pub(super) preview_author: Option<String>,
    pub(super) is_typing: bool,
    pub(super) is_draft: bool,
    /// Delivery mark and time of the last message: "✓✓ 14:05".
    pub(super) date: String,
    pub(super) unread_count: i32,
    /// Muted chats get a grey unread badge.
    pub(super) is_muted: bool,
    pub(super) is_pinned: bool,
    pub(super) is_archived: bool,
    /// Marked as unread by hand: a dot instead of a count.
    pub(super) is_marked_unread: bool,
    pub(super) has_mention: bool,
    pub(super) has_reaction: bool,
}

impl ChatRow {
    pub(super) fn has_unread(&self) -> bool {
        self.unread_count > 0 || self.is_marked_unread
    }
}

impl PartialEq for ChatRow {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for ChatRow {}

impl PartialOrd for ChatRow {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ChatRow {
    fn cmp(&self, other: &Self) -> Ordering {
        other.order.cmp(&self.order)
    }
}

pub struct ChatRowWidgets {
    tile: ChatTile,
    mute: gtk::Image,
    date: gtk::Label,
    preview_author: gtk::Label,
    pin: gtk::Image,
    badge: gtk::Label,
    mention: gtk::Label,
    reaction: gtk::Image,
    menu: gio::Menu,
}

impl RelmListItem for ChatRow {
    type Root = gtk::Box;
    type Widgets = ChatRowWidgets;

    fn setup(_item: &gtk::ListItem) -> (gtk::Box, ChatRowWidgets) {
        let tile = ChatTile::new(TileLayout {
            avatar_size: 48,
            row_spacing: 4,
            has_subtitle: true,
            is_heading: true,
            has_online_dot: true,
        });

        let mute = gtk::Image::builder()
            .icon_name("audio-volume-muted-symbolic")
            .pixel_size(16)
            .css_classes(["dim-label"])
            .build();
        tile.add_after_title(&mute);
        let date = gtk::Label::builder()
            .css_classes(["caption", "dim-label", "numeric"])
            .build();
        tile.add_title_end(&date);

        let preview_author = gtk::Label::builder()
            .css_classes(["accent"])
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .max_width_chars(16)
            .build();
        tile.add_subtitle_start(&preview_author);
        let pin = gtk::Image::builder()
            .icon_name("view-pin-symbolic")
            .pixel_size(16)
            .css_classes(["dim-label"])
            .build();
        let mention = gtk::Label::builder()
            .label("@")
            .css_classes(["unread-badge", "mention"])
            .valign(gtk::Align::Center)
            .margin_start(4)
            .build();
        let reaction = gtk::Image::builder()
            .icon_name("emote-love-symbolic")
            .css_classes(["unread-badge", "reaction"])
            .valign(gtk::Align::Center)
            .margin_start(4)
            .build();
        let badge = gtk::Label::builder()
            .css_classes(["unread-badge", "numeric"])
            .valign(gtk::Align::Center)
            .margin_start(4)
            .build();
        tile.add_subtitle_end(&pin);
        tile.add_subtitle_end(&mention);
        tile.add_subtitle_end(&reaction);
        tile.add_subtitle_end(&badge);

        let menu = gio::Menu::new();
        add_context_menu(&tile.root, &menu);

        (
            tile.root.clone(),
            ChatRowWidgets {
                tile,
                mute,
                date,
                preview_author,
                pin,
                badge,
                mention,
                reaction,
                menu,
            },
        )
    }

    fn bind(&mut self, widgets: &mut ChatRowWidgets, _root: &mut gtk::Box) {
        widgets.tile.bind(&self.tile);
        widgets.mention.set_visible(self.has_mention);
        widgets.mention.set_css_classes(if self.is_muted {
            &["unread-badge", "mention", "muted"]
        } else {
            &["unread-badge", "mention"]
        });
        widgets.reaction.set_visible(self.has_reaction);
        widgets.reaction.set_css_classes(if self.is_muted {
            &["unread-badge", "reaction", "muted"]
        } else {
            &["unread-badge", "reaction"]
        });
        widgets.mute.set_visible(self.is_muted);
        widgets.date.set_label(&self.date);
        let author = self.preview_author.as_deref().filter(|_| !self.is_typing);
        widgets
            .preview_author
            .set_label(&format!("{}:", author.unwrap_or_default()));
        widgets.preview_author.set_visible(author.is_some());
        widgets.preview_author.set_css_classes(if self.is_draft {
            &["draft"]
        } else {
            &["accent"]
        });
        widgets.tile.subtitle.set_css_classes(if self.is_typing {
            &["accent"]
        } else {
            &["dim-label"]
        });
        let is_dot = self.unread_count == 0 && self.is_marked_unread;
        widgets.badge.set_label(&if is_dot {
            String::new()
        } else {
            self.unread_count.to_string()
        });
        let mut badge_classes = vec!["unread-badge", "numeric"];
        badge_classes.extend(self.is_muted.then_some("muted"));
        badge_classes.extend(is_dot.then_some("dot"));
        widgets.badge.set_css_classes(&badge_classes);
        widgets.badge.set_visible(self.has_unread());
        widgets
            .pin
            .set_visible(self.is_pinned && !self.has_unread());
        fill_row_menu(
            &widgets.menu,
            self.id,
            RowState {
                is_pinned: self.is_pinned,
                is_muted: self.is_muted,
                has_unread: self.has_unread(),
                is_archived: self.is_archived,
            },
        );
    }
}
