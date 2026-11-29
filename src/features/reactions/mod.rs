use gettextrs::gettext;
use relm4::adw::prelude::*;
use relm4::gtk;
use relm4::gtk::{gio, glib};
use tdlib_rs::enums::{AvailableReactions, ChatAvailableReactions, ReactionType};
use tdlib_rs::functions;
use tdlib_rs::types::{Chat, MessageInteractionInfo, ReactionTypeEmoji};

use crate::components::widgets::MenuEntry;
use crate::libs::tdlib;

const PILL_COUNT: usize = 4;
const QUICK_COUNT: usize = 6;
const ROW_SIZE: i32 = 8;
const QUICK_ROW: &str = "reactions";
const TOGGLE_ACTION: &str = "reaction.toggle";

/// One emoji reaction of a message, as a pill shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Reaction {
    pub emoji: String,
    pub count: i32,
    pub is_chosen: bool,
}

/// Custom emoji and paid reactions have no pill.
pub fn from_info(info: Option<&MessageInteractionInfo>) -> Vec<Reaction> {
    let Some(reactions) = info.and_then(|info| info.reactions.as_ref()) else {
        return Vec::new();
    };

    reactions
        .reactions
        .iter()
        .filter_map(|reaction| match &reaction.r#type {
            ReactionType::Emoji(ReactionTypeEmoji { emoji }) => Some(Reaction {
                emoji: emoji.clone(),
                count: reaction.total_count,
                is_chosen: reaction.is_chosen,
            }),
            _ => None,
        })
        .collect()
}

/// A chat whose reactions are an empty set shows no quick reactions.
pub fn allowed_in(chat: &Chat) -> bool {
    !matches!(
        &chat.available_reactions,
        ChatAvailableReactions::Some(some) if some.reactions.is_empty()
    )
}

/// A reaction picked on a message, from a pill or a quick reaction. `is_chosen` removes it.
#[derive(Debug)]
pub struct Pick {
    pub message_id: i64,
    pub emoji: String,
    pub is_chosen: bool,
}

/// The `reaction.toggle` action of a pill or a quick reaction, its target `(message id, emoji, is chosen)`.
pub fn actions(emit: impl Fn(Pick) + 'static) -> gio::SimpleActionGroup {
    let parameter_type = <(i64, String, bool)>::static_variant_type();
    let action = gio::SimpleAction::new("toggle", Some(&parameter_type));
    action.connect_activate(move |_, parameter| {
        let Some((message_id, emoji, is_chosen)) =
            parameter.and_then(|value| value.get::<(i64, String, bool)>())
        else {
            return;
        };
        emit(Pick {
            message_id,
            emoji,
            is_chosen,
        });
    });

    let group = gio::SimpleActionGroup::new();
    group.add_action(&action);
    group
}

pub async fn toggle(chat_id: i64, pick: Pick) -> Result<(), tdlib_rs::types::Error> {
    let reaction_type = ReactionType::Emoji(ReactionTypeEmoji { emoji: pick.emoji });
    if pick.is_chosen {
        functions::remove_message_reaction(
            chat_id,
            pick.message_id,
            reaction_type,
            tdlib::client_id(),
        )
        .await
        .map(|_| ())
    } else {
        functions::add_message_reaction(
            chat_id,
            pick.message_id,
            reaction_type,
            false,
            false,
            tdlib::client_id(),
        )
        .await
        .map(|_| ())
    }
}

/// The pills under a bubble: a fixed set of buttons, filled in `bind`.
pub struct Pills {
    pub root: gtk::Box,
    buttons: Vec<gtk::Button>,
}

impl Pills {
    pub fn new() -> Self {
        let root = gtk::Box::builder()
            .spacing(4)
            .margin_top(4)
            .visible(false)
            .build();
        let buttons = (0..PILL_COUNT)
            .map(|_| {
                let button = gtk::Button::new();
                button.add_css_class("reaction-pill");
                root.append(&button);
                button
            })
            .collect();
        Self { root, buttons }
    }

    pub fn bind(&self, message_id: i64, reactions: &[Reaction], align: gtk::Align) {
        self.root.set_visible(!reactions.is_empty());
        self.root.set_halign(align);

        for (index, button) in self.buttons.iter().enumerate() {
            let reaction = reactions.get(index);
            button.set_visible(reaction.is_some());
            let Some(reaction) = reaction else {
                button.set_action_name(None);
                continue;
            };

            button.set_label(&format!("{} {}", reaction.emoji, reaction.count));
            // The target comes first: GtkActionable checks it against the action's type.
            button.set_action_target_value(Some(
                &(message_id, reaction.emoji.as_str(), reaction.is_chosen).to_variant(),
            ));
            button.set_action_name(Some(TOGGLE_ACTION));
            if reaction.is_chosen {
                button.add_css_class("chosen");
            } else {
                button.remove_css_class("chosen");
            }
        }
    }
}

/// Built when the message menu opens: the chat's top emoji reactions, one button each.
pub fn open_quick_row(popover: &gtk::Popover, slot: &gtk::Box, target: Option<(i64, i64)>) {
    let Some((chat_id, message_id)) = target else {
        return;
    };

    let (popover, slot) = (popover.downgrade(), slot.clone());
    glib::spawn_future_local(async move {
        let Ok(available) = tdlib::call(functions::get_message_available_reactions(
            chat_id,
            message_id,
            ROW_SIZE,
            tdlib::client_id(),
        ))
        .await
        else {
            return;
        };

        for emoji in top_emojis(&available) {
            slot.append(&quick_button(&popover, message_id, &emoji));
        }
        if slot.first_child().is_some() {
            slot.append(&more_button(&popover, message_id));
            slot.set_visible(true);
        }
    });
}

/// The design's chevron at the row's end: any emoji, from GTK's emoji chooser.
fn more_button(popover: &glib::WeakRef<gtk::Popover>, message_id: i64) -> gtk::MenuButton {
    let chooser = gtk::EmojiChooser::new();
    let button = gtk::MenuButton::builder()
        .icon_name("ggram-down-symbolic")
        .css_classes(["flat", "reaction-more"])
        .tooltip_text(gettext("More Reactions"))
        .valign(gtk::Align::Center)
        .popover(&chooser)
        .build();
    let popover = popover.clone();
    chooser.connect_emoji_picked(move |chooser, emoji| {
        let target = (message_id, emoji, false).to_variant();
        let _ = chooser.activate_action(TOGGLE_ACTION, Some(&target));
        if let Some(popover) = popover.upgrade() {
            popover.popdown();
        }
    });
    button
}

fn top_emojis(available: &AvailableReactions) -> Vec<String> {
    let AvailableReactions::AvailableReactions(available) = available;
    available
        .top_reactions
        .iter()
        .filter_map(|reaction| match &reaction.r#type {
            ReactionType::Emoji(ReactionTypeEmoji { emoji }) => Some(emoji.clone()),
            _ => None,
        })
        .take(QUICK_COUNT)
        .collect()
}

fn quick_button(
    popover: &glib::WeakRef<gtk::Popover>,
    message_id: i64,
    emoji: &str,
) -> gtk::Button {
    let button = gtk::Button::with_label(emoji);
    button.add_css_class("flat");
    button.add_css_class("reaction-quick");
    button.set_action_target_value(Some(&(message_id, emoji, false).to_variant()));
    button.set_action_name(Some(TOGGLE_ACTION));

    let popover = popover.clone();
    button.connect_clicked(move |_| {
        if let Some(popover) = popover.upgrade() {
            popover.popdown();
        }
    });
    button
}

/// The quick row is the menu's first item, shown only where the chat allows reactions.
pub fn menu_entry(can_react: bool) -> Option<MenuEntry> {
    can_react.then_some(MenuEntry {
        label: String::new(),
        action: "",
        target: None,
        custom: Some(QUICK_ROW),
    })
}
