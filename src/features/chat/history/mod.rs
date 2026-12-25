use gettextrs::{gettext, ngettext};
use std::collections::HashSet;
use std::future::Future;
use std::time::Duration;

use relm4::adw::prelude::*;
use relm4::gtk::{gio, glib};
use relm4::typed_view::list::TypedListView;
use relm4::{Component, ComponentParts, ComponentSender, RelmWidgetExt, adw, gtk};
use tdlib_rs::enums::{self, InputMessageContent, MessageReplyTo, MessageSender, Messages, Update};
use tdlib_rs::functions;
use tdlib_rs::types::{FormattedText, InputMessageText, Message};

use crate::bench;
use crate::components::avatar;
use crate::components::message_bubble::{MessageRow, Reply};
use crate::components::widgets::{confirm, id_actions};
use crate::features::chat::selection::{self, Summary};
use crate::features::chat_info;
use crate::features::forward;
use crate::features::media::{self, Media, MediaKind, MediaState, viewer};
use crate::features::reactions::{self, Pick};
use crate::libs::format;
use crate::libs::tdlib::{self, TdError, call};
use crate::modules::message_body;
use crate::modules::store;
use crate::modules::store::SharedStore;
use cache::HistoryCache;
use menu::MESSAGE_ACTIONS;

mod cache;
mod live;
pub mod menu;
mod paging;
mod source;

/// A chat TDLib answers from its database at once never flashes the placeholder bubbles.
const SKELETON_DELAY: Duration = Duration::from_millis(300);
/// The one-tap greeting an empty private chat offers.
const GREETING: &str = "👋";

pub struct MessageHistory {
    store: SharedStore,
    chat_id: Option<i64>,
    messages: TypedListView<MessageRow, gtk::NoSelection>,
    is_loading: bool,
    shows_skeleton: bool,
    generation: u64,
    /// The unread count of a chat opened at its first unread message.
    reveals_unread: Option<i32>,
    pending_target: Option<i64>,
    has_more: bool,
    /// After jumping to an old message: newer messages exist below the loaded ones.
    has_newer: bool,
    is_at_bottom: bool,
    /// Messages that arrived while scrolled up.
    unseen_count: u32,
    /// Day of the topmost visible message, pinned over the list while scrolled.
    sticky_day: String,
    cache: HistoryCache<MessageRow>,
    /// Deleted from the list, deleted in TDLib once the Undo toast ends.
    pending_delete: Option<PendingDelete>,
    /// Selection mode: the picked message ids. `None` outside selection mode.
    selection: Option<HashSet<i64>>,
    /// The selection summary the page was last told about.
    announced_selection: Option<Summary>,
}

struct PendingDelete {
    chat_id: i64,
    row: MessageRow,
}

#[derive(Debug)]
pub enum HistoryMsg {
    Open(i64),
    Close,
    /// Log out: close and forget the cached history of every chat.
    Reset,
    Td(Box<Update>),
    /// Read state of the open chat changed in the store.
    ChatChanged,
    JumpTo(i64),
    Scrolled,
    SkeletonDue(u64),
    ScrollToBottom,
    Reply(i64),
    Edit(i64),
    Forward(i64),
    ForwardTo {
        from_chat_id: i64,
        message_ids: Vec<i64>,
        to_chat_id: i64,
    },
    /// A click on the sender's name or photo: their profile.
    OpenSender(i64),
    ShowProfile(Result<i64, TdError>),
    Pin(i64),
    Unpin(i64),
    /// A click on a message's picture: the viewer.
    OpenMedia(i64),
    /// A click on a card's button, or a video's: download, cancel, play or open.
    MediaAction(i64),
    Copy(i64),
    Delete(i64),
    ConfirmDelete(i64),
    UndoDelete(i64),
    /// The Undo toast ended without Undo.
    FinishDelete(i64),
    /// Quitting: the pending deletion goes through before TDLib closes.
    FlushDelete,
    /// Sends a failed outgoing message again.
    Retry(i64),
    SendGreeting,
    /// A pill or a quick reaction: adds the reaction, or removes it when chosen.
    React(Pick),
    /// The message menu's Select: enters selection mode with the message picked.
    Select(i64),
    /// A click on a bubble: toggles it in selection mode, ignored elsewhere.
    ToggleSelect(i64),
    CancelSelection,
    ForwardSelected,
    CopySelected,
    DeleteSelected,
    ConfirmDeleteSelected,
}

#[derive(Debug)]
pub enum HistoryOutput {
    Toast(String),
    OpenChat(i64),
    /// The message is hidden; the Undo toast decides whether it is deleted.
    DeletePending(i64),
    Reply {
        message_id: i64,
        author: String,
        summary: String,
    },
    Edit {
        message_id: i64,
        plain: String,
        formatted: FormattedText,
    },
    Pin(i64),
    Unpin(i64),
    PinChanged,
    PinnedDeleted(Vec<i64>),
    /// `None` once selection mode ends.
    Selection(Option<Summary>),
}

#[derive(Debug)]
pub enum HistoryCmd {
    History {
        chat_id: i64,
        messages: Vec<Message>,
    },
    LocalHistory {
        chat_id: i64,
        generation: u64,
        messages: Vec<Message>,
    },
    SyncHistory {
        chat_id: i64,
        generation: u64,
        messages: Vec<Message>,
    },
    /// A newer page after a jump, newest first.
    Newer {
        chat_id: i64,
        messages: Vec<Message>,
    },
    Around {
        chat_id: i64,
        generation: u64,
        target_id: i64,
        messages: Vec<Message>,
    },
    LocalAround {
        chat_id: i64,
        generation: u64,
        target_id: i64,
        messages: Vec<Message>,
    },
    SyncAround {
        chat_id: i64,
        generation: u64,
        messages: Vec<Message>,
    },
    ReplyLoaded {
        chat_id: i64,
        message_id: i64,
        replied: Box<Message>,
    },
    Notice(String),
    Failed(String),
    Done,
}

#[relm4::component(pub)]
impl Component for MessageHistory {
    type Init = SharedStore;
    type Input = HistoryMsg;
    type Output = HistoryOutput;
    type CommandOutput = HistoryCmd;

    view! {
        gtk::Overlay {
            add_css_class: "messages",


        #[name = "scroller"]
        gtk::ScrolledWindow {
            add_css_class: "history-scroller",
            set_hscrollbar_policy: gtk::PolicyType::Never,
            set_vexpand: true,
            set_margin_bottom: 12,

            // Width limit around the whole list (not a Clamp per row): rows
            // stay simple and wide windows resize without re-wrapping text.
            adw::ClampScrollable {
                set_maximum_size: 800,

                #[local_ref]
                message_list -> gtk::ListView {
                    add_css_class: "messages",
                },
            },
        },

        add_overlay = &gtk::Label {
            add_css_class: "day-separator",
            add_css_class: "sticky-day",
            set_halign: gtk::Align::Center,
            set_valign: gtk::Align::Start,
            set_can_target: false,
            #[watch]
            set_label: &model.sticky_day,
            #[watch]
            set_visible: !model.sticky_day.is_empty(),
        },

        add_overlay = &gtk::Box {
            add_css_class: "skeleton",
            set_orientation: gtk::Orientation::Vertical,
            set_spacing: 8,
            set_valign: gtk::Align::End,
            set_margin_start: 12,
            set_margin_end: 12,
            set_margin_bottom: 12,
            set_can_target: false,
            #[watch]
            set_visible: model.shows_skeleton && model.messages.is_empty(),

            gtk::Box {
                add_css_class: "skeleton-bubble",
                add_css_class: "incoming",
                set_halign: gtk::Align::Start,
                set_size_request: (240, 44),
            },
            gtk::Box {
                add_css_class: "skeleton-bubble",
                add_css_class: "outgoing",
                set_halign: gtk::Align::End,
                set_size_request: (160, 36),
            },
            gtk::Box {
                add_css_class: "skeleton-bubble",
                add_css_class: "incoming",
                set_halign: gtk::Align::Start,
                set_size_request: (300, 60),
            },
            gtk::Box {
                add_css_class: "skeleton-bubble",
                add_css_class: "outgoing",
                set_halign: gtk::Align::End,
                set_size_request: (200, 36),
            },
        },

        add_overlay = &adw::StatusPage {
            set_title: &gettext("No Messages Yet"),
            set_description: Some(&gettext("Say hello to start the conversation")),
            #[watch]
            set_visible: model.shows_greeting(),

            gtk::Button {
                set_label: GREETING,
                set_tooltip_text: Some(&gettext("Say Hello")),
                update_property: &[gtk::accessible::Property::Label(&gettext("Say Hello"))],
                add_css_class: "pill",
                connect_clicked => HistoryMsg::SendGreeting,
            },
        },

        add_overlay = &gtk::Overlay {
            set_halign: gtk::Align::End,
            set_valign: gtk::Align::End,
            set_margin_all: 16,
            #[watch]
            set_visible: !model.is_at_bottom || model.has_newer,

            gtk::Button {
                set_icon_name: "ggram-down-symbolic",
                set_tooltip_text: Some(&gettext("Scroll to Bottom")),
                update_property: &[gtk::accessible::Property::Label(&gettext("Scroll to Bottom"))],
                add_css_class: "circular",
                add_css_class: "jump-button",
                set_margin_top: 8,
                connect_clicked => HistoryMsg::ScrollToBottom,
            },

            add_overlay = &gtk::Label {
                add_css_class: "unread-badge",
                add_css_class: "numeric",
                set_halign: gtk::Align::Center,
                set_valign: gtk::Align::Start,
                set_can_target: false,
                #[watch]
                set_label: &model.unseen_count.to_string(),
                #[watch]
                set_visible: model.unseen_count > 0,
            },
        },
        }
    }

    fn init(
        store: SharedStore,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let model = MessageHistory {
            store,
            chat_id: None,
            messages: TypedListView::new(),
            is_loading: false,
            shows_skeleton: false,
            generation: 0,
            reveals_unread: None,
            pending_target: None,
            has_more: true,
            has_newer: false,
            is_at_bottom: true,
            unseen_count: 0,
            sticky_day: String::new(),
            cache: HistoryCache::default(),
            pending_delete: None,
            selection: None,
            announced_selection: None,
        };
        let message_list = &model.messages.view;
        let widgets = view_output!();

        let scroll_sender = sender.clone();
        widgets
            .scroller
            .vadjustment()
            .connect_value_changed(move |_| scroll_sender.input(HistoryMsg::Scrolled));
        let emit = {
            let sender = sender.clone();
            move |msg| sender.input(msg)
        };
        root.insert_action_group("msg", Some(&id_actions(MESSAGE_ACTIONS, emit)));
        root.insert_action_group(
            "reaction",
            Some(&reactions::actions(move |pick| {
                sender.input(HistoryMsg::React(pick))
            })),
        );

        ComponentParts { model, widgets }
    }

    fn update_with_view(
        &mut self,
        widgets: &mut Self::Widgets,
        msg: HistoryMsg,
        sender: ComponentSender<Self>,
        root: &Self::Root,
    ) {
        // Fires for every scrolled pixel: re-render only when the view state changes.
        if let HistoryMsg::Scrolled = msg {
            if self.on_scroll(&sender) {
                self.update_view(widgets, sender);
            }
            return;
        }

        match msg {
            HistoryMsg::Open(chat_id) => self.open(chat_id, &sender),
            HistoryMsg::Close => self.close(&sender),
            HistoryMsg::Reset => {
                self.close(&sender);
                self.cache.clear();
            }
            HistoryMsg::Td(update) => self.apply(*update, &sender),
            HistoryMsg::ChatChanged => self.refresh_receipts(),
            HistoryMsg::Scrolled => {}
            HistoryMsg::SkeletonDue(generation) => {
                self.shows_skeleton =
                    generation == self.generation && self.is_loading && self.messages.is_empty();
            }
            HistoryMsg::JumpTo(message_id) => self.jump_to(message_id, &sender),
            HistoryMsg::ScrollToBottom => self.jump_to_latest(&sender),
            HistoryMsg::Reply(message_id) => self.start_reply(message_id, &sender),
            HistoryMsg::Edit(message_id) => self.start_edit(message_id, &sender),
            HistoryMsg::Forward(message_id) => {
                self.pick_forward_target(vec![message_id], root, &sender)
            }
            HistoryMsg::ForwardTo {
                from_chat_id,
                message_ids,
                to_chat_id,
            } => {
                self.end_selection();
                forward(from_chat_id, message_ids, to_chat_id, &sender);
            }
            HistoryMsg::OpenSender(message_id) => self.open_sender(message_id, &sender),
            HistoryMsg::ShowProfile(Ok(chat_id)) => self.show_profile(chat_id, root, &sender),
            HistoryMsg::ShowProfile(Err(error)) => {
                let _ = sender.output(HistoryOutput::Toast(error.to_string()));
            }
            HistoryMsg::Pin(message_id) => {
                let _ = sender.output(HistoryOutput::Pin(message_id));
            }
            HistoryMsg::Unpin(message_id) => {
                let _ = sender.output(HistoryOutput::Unpin(message_id));
            }
            HistoryMsg::OpenMedia(message_id) => self.open_media(message_id, root),
            HistoryMsg::MediaAction(message_id) => self.media_action(message_id, root),
            HistoryMsg::Copy(message_id) => self.copy(message_id, root, &sender),
            HistoryMsg::Delete(message_id) => {
                let sender = sender.clone();
                confirm(
                    root,
                    &gettext("Delete Message?"),
                    &gettext("The message will be deleted for everyone in this chat"),
                    &gettext("_Delete"),
                    move || sender.input(HistoryMsg::ConfirmDelete(message_id)),
                );
            }
            HistoryMsg::ConfirmDelete(message_id) => self.hide_for_delete(message_id, &sender),
            HistoryMsg::UndoDelete(message_id) => self.undo_delete(message_id),
            HistoryMsg::FinishDelete(message_id) => self.finish_delete_of(message_id, &sender),
            HistoryMsg::FlushDelete => self.finish_delete(&sender),
            HistoryMsg::Retry(message_id) => self.retry(message_id, &sender),
            HistoryMsg::SendGreeting => self.send_greeting(&sender),
            HistoryMsg::React(pick) => self.react(pick, &sender),
            HistoryMsg::Select(message_id) => self.select(message_id),
            HistoryMsg::ToggleSelect(message_id) => self.toggle_select(message_id),
            HistoryMsg::CancelSelection => self.end_selection(),
            HistoryMsg::ForwardSelected => {
                self.pick_forward_target(self.picked_ids(), root, &sender)
            }
            HistoryMsg::CopySelected => {
                self.copy_selected(root, &sender);
                self.end_selection();
            }
            HistoryMsg::DeleteSelected => {
                let count = self.picked_ids().len();
                let heading = ngettext(
                    "Delete {count} message?",
                    "Delete {count} messages?",
                    count as u32,
                )
                .replace("{count}", &count.to_string());
                let sender = sender.clone();
                confirm(
                    root,
                    &heading,
                    &gettext("The messages will be deleted for everyone in this chat"),
                    &gettext("_Delete"),
                    move || sender.input(HistoryMsg::ConfirmDeleteSelected),
                );
            }
            HistoryMsg::ConfirmDeleteSelected => self.delete_selected(&sender),
        }

        self.announce_selection(&sender);
        self.update_view(widgets, sender);
    }

    fn update_cmd(&mut self, cmd: HistoryCmd, sender: ComponentSender<Self>, _root: &Self::Root) {
        match cmd {
            HistoryCmd::History { chat_id, messages } => {
                self.prepend_history(chat_id, messages, &sender)
            }
            HistoryCmd::Newer { chat_id, messages } => {
                self.append_newer(chat_id, messages, &sender)
            }
            HistoryCmd::LocalHistory {
                chat_id,
                generation,
                messages,
            } => self.show_local_history(chat_id, generation, messages, &sender),
            HistoryCmd::SyncHistory {
                chat_id,
                generation,
                messages,
            } => self.merge_history(chat_id, generation, messages, &sender),
            HistoryCmd::Around {
                chat_id,
                generation,
                target_id,
                messages,
            } => self.show_around(chat_id, generation, target_id, messages, &sender),
            HistoryCmd::LocalAround {
                chat_id,
                generation,
                target_id,
                messages,
            } => self.show_local_around(chat_id, generation, target_id, messages, &sender),
            HistoryCmd::SyncAround {
                chat_id,
                generation,
                messages,
            } => self.merge_around(chat_id, generation, messages, &sender),
            HistoryCmd::ReplyLoaded {
                chat_id,
                message_id,
                replied,
            } => self.set_reply(chat_id, message_id, &replied),
            HistoryCmd::Notice(text) => {
                let _ = sender.output(HistoryOutput::Toast(text));
            }
            HistoryCmd::Failed(error) => {
                self.is_loading = false;
                let _ = sender.output(HistoryOutput::Toast(error));
            }
            HistoryCmd::Done => {}
        }
    }
}

impl MessageHistory {
    fn open(&mut self, chat_id: i64, sender: &ComponentSender<Self>) {
        self.close(sender);
        self.chat_id = Some(chat_id);
        self.generation += 1;
        self.open_history(chat_id, sender);
    }

    fn close(&mut self, sender: &ComponentSender<Self>) {
        self.finish_delete(sender);
        self.end_selection();
        let Some(chat_id) = self.chat_id.take() else {
            return;
        };

        // A range away from the latest message would leave a gap above the next sync page;
        // a quote still loading would stay a placeholder, its answer finds no open row.
        if !self.has_newer && !self.has_pending_reply() {
            let rows = (0..self.messages.len())
                .filter_map(|position| self.row_at(position))
                .map(|row| MessageRow {
                    is_new: false,
                    ..row
                })
                .collect();
            self.cache.put(chat_id, rows);
        }
        self.reset_history();
    }

    fn has_pending_reply(&self) -> bool {
        (0..self.messages.len())
            .filter_map(|position| self.row_at(position))
            .any(|row| row.reply.is_some_and(|reply| reply.author.is_empty()))
    }

    fn media_of(&self, message_id: i64) -> Option<Media> {
        self.find_row(message_id)?.1.media
    }

    fn present_viewer(&self, message_id: i64, media: &Media, root: &gtk::Overlay) {
        let (Some(chat_id), Some((_, row))) = (self.chat_id, self.find_row(message_id)) else {
            return;
        };
        viewer::present(root, chat_id, message_id, media, &row.plain);
    }

    /// A click on a picture: photos and videos open in the viewer.
    fn open_media(&self, message_id: i64, root: &gtk::Overlay) {
        if self.selection.is_some() {
            return;
        }
        let Some(media) = self.media_of(message_id) else {
            return;
        };

        match media.kind {
            MediaKind::Sticker => {}
            kind if kind.is_visual() => self.present_viewer(message_id, &media, root),
            _ => self.media_action(message_id, root),
        }
    }

    /// The media's button: download, cancel the transfer, or open the finished file.
    fn media_action(&self, message_id: i64, root: &gtk::Overlay) {
        let Some(media) = self.media_of(message_id) else {
            return;
        };

        let file = media::downloads::latest(&media.file);
        match media::media_state(&file) {
            MediaState::Download => media::downloads::download(&media.file),
            MediaState::Active => media::downloads::cancel(&media.file),
            MediaState::Open => match media.kind {
                MediaKind::Document => {
                    media::playback::open_file(root, &file.local.path);
                }
                MediaKind::Audio | MediaKind::VoiceNote => {
                    media::player::toggle_play(&file, root)
                        .iter()
                        .for_each(media::downloads::touch);
                }
                _ => self.present_viewer(message_id, &media, root),
            },
        }
    }

    fn start_reply(&self, message_id: i64, sender: &ComponentSender<Self>) {
        let Some((_, row)) = self.find_row(message_id) else {
            return;
        };

        let _ = sender.output(HistoryOutput::Reply {
            message_id,
            author: row.author,
            summary: row.summary,
        });
    }

    fn open_sender(&self, message_id: i64, sender: &ComponentSender<Self>) {
        if self.selection.is_some() {
            return;
        }
        let Some((_, row)) = self.find_row(message_id) else {
            return;
        };

        // A private chat's id is its user's id.
        let (chat_id, user_id) = match row.sender {
            MessageSender::User(user) => (user.user_id, user.user_id),
            MessageSender::Chat(chat) => (chat.chat_id, 0),
        };
        if user_id == 0 || self.store.borrow().chats.contains_key(&chat_id) {
            sender.input(HistoryMsg::ShowProfile(Ok(chat_id)));
            return;
        }
        let sender = sender.clone();
        relm4::spawn(async move {
            let chat = call(functions::create_private_chat(
                user_id,
                false,
                tdlib::client_id(),
            ))
            .await
            .map(|enums::Chat::Chat(chat)| chat.id);
            sender.input(HistoryMsg::ShowProfile(chat));
        });
    }

    fn show_profile(&self, chat_id: i64, root: &gtk::Overlay, sender: &ComponentSender<Self>) {
        let store = self.store.borrow();
        let Some(chat) = store.chats.get(&chat_id) else {
            return;
        };

        // The message's own photo is this one, so it is decoded already.
        let photo = store::chat_photo(chat).and_then(|file| avatar::get(file, || ()));
        let sender = sender.clone();
        chat_info::present_with_message(root, &store, chat, photo.as_ref(), move || {
            let _ = sender.output(HistoryOutput::OpenChat(chat_id));
        });
    }

    fn start_edit(&self, message_id: i64, sender: &ComponentSender<Self>) {
        let Some((_, row)) = self.find_row(message_id) else {
            return;
        };
        let Some(formatted) = row.formatted else {
            return;
        };

        let _ = sender.output(HistoryOutput::Edit {
            message_id,
            plain: row.plain,
            formatted,
        });
    }

    fn pick_forward_target(
        &self,
        message_ids: Vec<i64>,
        root: &gtk::Overlay,
        sender: &ComponentSender<Self>,
    ) {
        let Some(from_chat_id) = self.chat_id else {
            return;
        };

        let sender = sender.clone();
        forward::present(root, &self.store.borrow(), move |to_chat_id| {
            sender.input(HistoryMsg::ForwardTo {
                from_chat_id,
                message_ids: message_ids.clone(),
                to_chat_id,
            });
        });
    }

    fn copy(&self, message_id: i64, root: &gtk::Overlay, sender: &ComponentSender<Self>) {
        let Some((_, row)) = self.find_row(message_id) else {
            return;
        };

        root.clipboard().set_text(&row.plain);
        let _ = sender.output(HistoryOutput::Toast(gettext("Message copied")));
    }

    fn select(&mut self, message_id: i64) {
        self.selection.get_or_insert_default().insert(message_id);
        self.update_row(message_id, |row| row.is_selected = true);
    }

    fn toggle_select(&mut self, message_id: i64) {
        let Some(picked) = self.selection.as_mut() else {
            return;
        };
        let is_selected = selection::toggle(picked, message_id);
        self.update_row(message_id, |row| row.is_selected = is_selected);
    }

    fn end_selection(&mut self) {
        let Some(picked) = self.selection.take() else {
            return;
        };
        for message_id in picked {
            self.update_row(message_id, |row| row.is_selected = false);
        }
    }

    /// The picked rows in list order, which is chronological.
    fn picked_rows(&self) -> Vec<MessageRow> {
        let Some(picked) = &self.selection else {
            return Vec::new();
        };
        (0..self.messages.len())
            .filter_map(|position| self.row_at(position))
            .filter(|row| picked.contains(&row.id))
            .collect()
    }

    fn picked_ids(&self) -> Vec<i64> {
        self.picked_rows().iter().map(|row| row.id).collect()
    }

    fn selection_summary(&self) -> Option<Summary> {
        self.selection.as_ref()?;
        let rows = self.picked_rows();
        Some(Summary {
            count: rows.len(),
            can_forward: !rows.is_empty() && rows.iter().all(|row| row.can_forward),
            can_copy: rows.iter().any(|row| !row.plain.is_empty()),
        })
    }

    fn announce_selection(&mut self, sender: &ComponentSender<Self>) {
        let summary = self.selection_summary();
        if summary != self.announced_selection {
            self.announced_selection = summary;
            let _ = sender.output(HistoryOutput::Selection(summary));
        }
    }

    fn copy_selected(&self, root: &gtk::Overlay, sender: &ComponentSender<Self>) {
        let rows = self.picked_rows();
        let text = selection::join_texts(rows.iter().map(|row| row.plain.as_str()));
        root.clipboard().set_text(&text);
        let _ = sender.output(HistoryOutput::Toast(gettext("Messages copied")));
    }

    fn delete_selected(&mut self, sender: &ComponentSender<Self>) {
        let Some(chat_id) = self.chat_id else {
            return;
        };

        self.finish_delete(sender);
        let message_ids = self.picked_ids();
        self.end_selection();
        message_ids
            .iter()
            .for_each(|&message_id| self.remove_message(message_id));
        run(sender, async move {
            functions::delete_messages(chat_id, message_ids, true, tdlib::client_id()).await
        });
    }

    fn retry(&self, message_id: i64, sender: &ComponentSender<Self>) {
        let Some(chat_id) = self.chat_id else {
            return;
        };

        run(sender, async move {
            functions::resend_messages(chat_id, vec![message_id], None, 0, tdlib::client_id()).await
        });
    }

    fn react(&self, pick: Pick, sender: &ComponentSender<Self>) {
        let Some(chat_id) = self.chat_id else {
            return;
        };

        run(sender, reactions::toggle(chat_id, pick));
    }

    fn send_greeting(&self, sender: &ComponentSender<Self>) {
        let Some(chat_id) = self.chat_id else {
            return;
        };
        let content = InputMessageContent::InputMessageText(InputMessageText {
            text: FormattedText {
                text: GREETING.into(),
                entities: Vec::new(),
            },
            link_preview_options: None,
            clear_draft: false,
        });

        run(sender, async move {
            functions::send_message(chat_id, None, None, None, content, tdlib::client_id()).await
        });
    }

    /// An empty private chat, answered by TDLib: the greeting replaces the placeholders.
    fn shows_greeting(&self) -> bool {
        let is_private = self.chat_id.is_some_and(|id| {
            self.store
                .borrow()
                .chats
                .get(&id)
                .is_some_and(store::is_private)
        });
        is_private && paging::answered_empty(self.messages.len(), self.is_loading, self.has_more)
    }
}

/// The bound row widget under `widget`: the child of the list item cell, a direct
/// child of the list view.
fn row_root(widget: &gtk::Widget, view: &gtk::ListView) -> Option<gtk::Widget> {
    let mut cell = widget.clone();
    loop {
        let parent = cell.parent()?;
        if parent == *view.upcast_ref::<gtk::Widget>() {
            return cell.first_child();
        }
        cell = parent;
    }
}

/// Fires a request whose only interesting result is an error.
fn run<T: Send + 'static>(
    sender: &ComponentSender<MessageHistory>,
    request: impl Future<Output = Result<T, tdlib_rs::types::Error>> + Send + 'static,
) {
    sender.oneshot_command(async move {
        match request.await {
            Ok(_) => HistoryCmd::Done,
            Err(error) => HistoryCmd::Failed(error.message),
        }
    });
}

fn forward(
    from_chat_id: i64,
    message_ids: Vec<i64>,
    to_chat_id: i64,
    sender: &ComponentSender<MessageHistory>,
) {
    let notice = if message_ids.len() == 1 {
        gettext("Message forwarded")
    } else {
        gettext("Messages forwarded")
    };
    sender.oneshot_command(async move {
        match forward::request::forward_messages(from_chat_id, message_ids, to_chat_id).await {
            Ok(()) => HistoryCmd::Notice(notice),
            Err(error) => HistoryCmd::Failed(error.to_string()),
        }
    });
}
