use relm4::adw::prelude::*;
use relm4::gtk;
use relm4::gtk::{gio, glib};
use tdlib_rs::enums::{AvailableReactions, ChatAvailableReactions, ReactionType};
use tdlib_rs::functions;
use tdlib_rs::types::{Chat, MessageInteractionInfo, ReactionTypeEmoji};

use crate::libs::tdlib;
use crate::libs::widgets::MenuEntry;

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
pub fn open_quick_row(popover: &gtk::PopoverMenu, target: Option<(i64, i64)>) {
    let Some((chat_id, message_id)) = target else {
        return;
    };

    let row = gtk::Box::builder().spacing(4).visible(false).build();
    popover.add_child(&row, QUICK_ROW);

    let popover = popover.downgrade();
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
            row.append(&quick_button(&popover, message_id, &emoji));
        }
        row.set_visible(row.first_child().is_some());
    });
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
    popover: &glib::WeakRef<gtk::PopoverMenu>,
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

#[cfg(test)]
mod tests {
    use tdlib_rs::enums::{AvailableReactions as Available, ChatAvailableReactions, ReactionType};
    use tdlib_rs::types::{
        AvailableReaction, AvailableReactions, ChatAvailableReactionsSome, MessageInteractionInfo,
        MessageReaction, MessageReactions, ReactionTypeCustomEmoji, ReactionTypeEmoji,
    };

    use super::{QUICK_COUNT, Reaction, allowed_in, from_info, top_emojis};
    use crate::bench::fixtures;

    fn emoji_type(emoji: &str) -> ReactionType {
        ReactionType::Emoji(ReactionTypeEmoji {
            emoji: emoji.into(),
        })
    }

    fn reaction(r#type: ReactionType, total_count: i32, is_chosen: bool) -> MessageReaction {
        MessageReaction {
            r#type,
            total_count,
            is_chosen,
            used_sender_id: None,
            recent_sender_ids: Vec::new(),
        }
    }

    fn info(reactions: Vec<MessageReaction>) -> MessageInteractionInfo {
        MessageInteractionInfo {
            reactions: Some(MessageReactions {
                reactions,
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    #[test]
    fn pills_keep_emoji_reactions_only() {
        let info = info(vec![
            reaction(emoji_type("🔥"), 2, true),
            reaction(
                ReactionType::CustomEmoji(ReactionTypeCustomEmoji { custom_emoji_id: 7 }),
                1,
                false,
            ),
            reaction(ReactionType::Paid, 3, false),
            reaction(emoji_type("👍"), 1, false),
        ]);

        assert_eq!(
            from_info(Some(&info)),
            vec![
                Reaction {
                    emoji: "🔥".into(),
                    count: 2,
                    is_chosen: true,
                },
                Reaction {
                    emoji: "👍".into(),
                    count: 1,
                    is_chosen: false,
                },
            ]
        );
    }

    #[test]
    fn no_interaction_info_has_no_pills() {
        assert!(from_info(None).is_empty());
        assert!(from_info(Some(&MessageInteractionInfo::default())).is_empty());
    }

    #[test]
    fn a_chat_with_an_empty_reaction_set_allows_no_reactions() {
        let mut chat = fixtures::private_chat(5);
        assert!(allowed_in(&chat));

        chat.available_reactions = ChatAvailableReactions::Some(ChatAvailableReactionsSome {
            reactions: Vec::new(),
            max_reaction_count: 1,
        });
        assert!(!allowed_in(&chat));

        chat.available_reactions = ChatAvailableReactions::Some(ChatAvailableReactionsSome {
            reactions: vec![emoji_type("👍")],
            max_reaction_count: 1,
        });
        assert!(allowed_in(&chat));
    }

    #[test]
    fn quick_row_takes_the_first_emoji_reactions() {
        let top = ["🔥", "😍", "👍", "❤️", "😂", "🎉", "😢", "🤔"]
            .into_iter()
            .map(|emoji| AvailableReaction {
                r#type: emoji_type(emoji),
                needs_premium: false,
            })
            .collect();
        let available = Available::AvailableReactions(AvailableReactions {
            top_reactions: top,
            ..Default::default()
        });

        let emojis = top_emojis(&available);
        assert_eq!(emojis.len(), QUICK_COUNT);
        assert_eq!(emojis[0], "🔥");
    }
}
