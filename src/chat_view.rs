//! Conversation pane: history, live messages, in-chat search and message actions
//! (Unigram's `DialogViewModel`).

use std::future::Future;
use std::time::Duration;

use relm4::adw::prelude::*;
use relm4::gtk::{gio, glib};
use relm4::typed_view::list::TypedListView;
use relm4::{
    Component, ComponentController, ComponentParts, ComponentSender, Controller, RelmWidgetExt,
    adw, gtk,
};
use tdlib_rs::enums::{self, MessageReplyTo, Messages, Update};
use tdlib_rs::functions;
use tdlib_rs::types::Message;

use crate::bench;
use crate::features::chat::composer::{Composer, ComposerMsg, ComposerOutput};
use crate::features::chat::header::{Header, HeaderMsg, HeaderOutput};
use crate::features::chat::history::row::{MessageRow, Reply};
use crate::features::chat::message_search::{
    ChatSearch, ChatSearchInit, ChatSearchMsg, ChatSearchOutput,
};
use crate::features::chat::pinned::{PinnedBar, PinnedMsg, PinnedOutput};
use crate::features::forward;
use crate::features::media::{self, Media, MediaKind, MediaState, viewer};
use crate::libs::format;
use crate::libs::widgets::{IdAction, confirm, id_actions};
use crate::td::{self, SharedStore};

const PAGE_SIZE: i32 = 50;
/// Keep loading history until the viewport has at least this many messages.
const MIN_LOADED: u32 = 30;
/// A chat TDLib answers from its database at once never flashes the spinner.
const SPINNER_DELAY: Duration = Duration::from_millis(300);
/// Chat switch and page fade duration, within the 150–200 ms the design asks for.
const FADE_MS: u32 = 180;

pub struct ChatView {
    store: SharedStore,
    chat_id: Option<i64>,
    header: Controller<Header>,
    search: Controller<ChatSearch>,
    messages: TypedListView<MessageRow, gtk::NoSelection>,
    /// The in-chat search bar is open.
    is_searching: bool,
    /// A query ran: the results page replaces the history.
    has_search_results: bool,
    composer: Controller<Composer>,
    pinned: Controller<PinnedBar>,
    is_loading: bool,
    shows_spinner: bool,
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
}

#[derive(Debug)]
pub enum ChatViewMsg {
    Open(i64),
    Close,
    SetCollapsed(bool),
    Back,
    Td(Box<Update>),
    /// Quitting: store the draft, then answer with `DraftSaved`.
    FlushDraft,
    Forward(i64),
    ForwardTo {
        from_chat_id: i64,
        message_id: i64,
        to_chat_id: i64,
    },
    Pin(i64),
    /// A click on a message's picture: the viewer.
    OpenMedia(i64),
    /// A click on a card's button, or a video's: download, cancel, play or open.
    MediaAction(i64),
    Unpin(i64),
    JumpTo(i64),
    /// Title, status, typing or read state of a chat changed in the store.
    ChatChanged(i64),
    Scrolled,
    SpinnerDue(u64),
    ScrollToBottom,
    Reply(i64),
    Edit(i64),
    Copy(i64),
    Delete(i64),
    ConfirmDelete(i64),
    Toast(String),
    SearchToggled(bool),
    SearchClosed,
    SearchHasResults(bool),
    SearchJump(i64),
    DraftSaved,
}

#[derive(Debug)]
pub enum ChatViewOutput {
    Toast(String),
    /// The back button of the narrow layout.
    Back,
    /// The draft is stored (or there was none): TDLib can close.
    DraftSaved,
}

#[derive(Debug)]
pub enum ChatViewCmd {
    /// An older page, newest first.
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
        message_id: i64,
        replied: Box<Message>,
    },
    /// A one-off result for a toast.
    Notice(String),
    Failed(String),
    Done,
}

#[relm4::component(pub)]
impl Component for ChatView {
    type Init = SharedStore;
    type Input = ChatViewMsg;
    type Output = ChatViewOutput;
    type CommandOutput = ChatViewCmd;

    view! {
        adw::ToolbarView {
            // The composer floats on the chat background (flat bar, no separator line),
            // so the gap above it reads as space, not as a stripe.
            add_css_class: "chat-pane",
            set_bottom_bar_style: adw::ToolbarStyle::Flat,

            add_top_bar: model.header.widget(),
            add_top_bar: model.search.widget(),

            add_top_bar = &gtk::Box {
                #[watch]
                set_visible: model.page() == "chat",
                append: model.pinned.widget(),
            },

            #[wrap(Some)]
            set_content = &gtk::Stack {
                set_transition_type: gtk::StackTransitionType::Crossfade,
                set_transition_duration: FADE_MS,

                add_named[Some("empty")] = &adw::StatusPage {
                    set_icon_name: Some("chat-message-new-symbolic"),
                    set_title: "No Chat Selected",
                    set_description: Some("Select a chat to start messaging"),
                },

                add_named[Some("chat")] = &gtk::Overlay {
                    add_css_class: "messages",

                    #[name = "scroller"]
                    gtk::ScrolledWindow {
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
                        set_margin_top: 8,
                        set_can_target: false,
                        #[watch]
                        set_label: &model.sticky_day,
                        #[watch]
                        set_visible: !model.sticky_day.is_empty(),
                    },

                    add_overlay = &adw::Spinner {
                        #[watch]
                        set_visible: model.shows_spinner && model.messages.is_empty(),
                    },

                    add_overlay = &gtk::Overlay {
                        set_halign: gtk::Align::End,
                        set_valign: gtk::Align::End,
                        set_margin_all: 16,
                        #[watch]
                        set_visible: !model.is_at_bottom || model.has_newer,

                        gtk::Button {
                            set_icon_name: "go-bottom-symbolic",
                            set_tooltip_text: Some("Scroll to Bottom"),
                            update_property: &[gtk::accessible::Property::Label("Scroll to Bottom")],
                            add_css_class: "circular",
                            add_css_class: "osd",
                            set_margin_top: 8,
                            connect_clicked => ChatViewMsg::ScrollToBottom,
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
                },

                add_named: (&search_page, Some("search")),

                // After the pages, so the names exist when first applied.
                #[watch]
                set_visible_child_name: model.page(),
            },

            add_bottom_bar: model.composer.widget(),
        }
    }

    fn init(
        store: SharedStore,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let composer =
            Composer::builder()
                .launch(store.clone())
                .forward(sender.input_sender(), |output| match output {
                    ComposerOutput::Toast(text) => ChatViewMsg::Toast(text),
                    ComposerOutput::DraftSaved => ChatViewMsg::DraftSaved,
                });

        let pinned =
            PinnedBar::builder()
                .launch(store.clone())
                .forward(sender.input_sender(), |output| match output {
                    PinnedOutput::JumpTo(message_id) => ChatViewMsg::JumpTo(message_id),
                    PinnedOutput::Toast(text) => ChatViewMsg::Toast(text),
                });

        let header =
            Header::builder()
                .launch(store.clone())
                .forward(sender.input_sender(), |output| match output {
                    HeaderOutput::Back => ChatViewMsg::Back,
                    HeaderOutput::SearchToggled(is_searching) => {
                        ChatViewMsg::SearchToggled(is_searching)
                    }
                });
        let search_page = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let search = ChatSearch::builder()
            .launch(ChatSearchInit {
                store: store.clone(),
                results_page: search_page.clone(),
            })
            .forward(sender.input_sender(), |output| match output {
                ChatSearchOutput::JumpTo(message_id) => ChatViewMsg::SearchJump(message_id),
                ChatSearchOutput::Closed => ChatViewMsg::SearchClosed,
                ChatSearchOutput::HasResults(has_results) => {
                    ChatViewMsg::SearchHasResults(has_results)
                }
                ChatSearchOutput::Toast(text) => ChatViewMsg::Toast(text),
            });

        let model = ChatView {
            store,
            chat_id: None,
            header,
            search,
            messages: TypedListView::new(),
            is_searching: false,
            has_search_results: false,
            composer,
            pinned,
            is_loading: false,
            shows_spinner: false,
            generation: 0,
            reveals_unread: None,
            pending_target: None,
            has_more: true,
            has_newer: false,
            is_at_bottom: true,
            unseen_count: 0,
            sticky_day: String::new(),
        };
        let message_list = &model.messages.view;
        let widgets = view_output!();

        let scroll_sender = sender.clone();
        widgets
            .scroller
            .vadjustment()
            .connect_value_changed(move |_| scroll_sender.input(ChatViewMsg::Scrolled));
        let emit = {
            let sender = sender.clone();
            move |msg| sender.input(msg)
        };
        root.insert_action_group("msg", Some(&id_actions(MESSAGE_ACTIONS, emit)));

        ComponentParts { model, widgets }
    }

    fn update_with_view(
        &mut self,
        widgets: &mut Self::Widgets,
        msg: ChatViewMsg,
        sender: ComponentSender<Self>,
        root: &Self::Root,
    ) {
        // Store changes arrive for every chat; only the open one needs a re-render.
        if let ChatViewMsg::ChatChanged(chat_id) = msg
            && self.chat_id != Some(chat_id)
        {
            return;
        }
        // Fires for every scrolled pixel: re-render only when the view state changes.
        if let ChatViewMsg::Scrolled = msg {
            if self.on_scroll(&sender) {
                self.update_view(widgets, sender);
            }
            return;
        }

        match msg {
            ChatViewMsg::Open(chat_id) => self.open(chat_id, &sender),
            ChatViewMsg::Close => self.close(),
            ChatViewMsg::SetCollapsed(is_collapsed) => {
                self.header.emit(HeaderMsg::SetCollapsed(is_collapsed));
            }
            ChatViewMsg::Back => {
                let _ = sender.output(ChatViewOutput::Back);
            }
            ChatViewMsg::Td(update) => self.apply(*update, &sender),
            ChatViewMsg::ChatChanged(chat_id) if self.chat_id == Some(chat_id) => {
                self.header.emit(HeaderMsg::ChatChanged);
                self.refresh_receipts();
                self.composer.emit(ComposerMsg::ChatChanged);
                self.pinned.emit(PinnedMsg::ChatChanged);
            }
            ChatViewMsg::ChatChanged(_) | ChatViewMsg::Scrolled => {}
            ChatViewMsg::SpinnerDue(generation) => {
                self.shows_spinner =
                    generation == self.generation && self.is_loading && self.messages.is_empty();
            }
            ChatViewMsg::FlushDraft => self.composer.emit(ComposerMsg::FlushDraft),
            ChatViewMsg::Toast(text) => {
                let _ = sender.output(ChatViewOutput::Toast(text));
            }
            ChatViewMsg::DraftSaved => {
                let _ = sender.output(ChatViewOutput::DraftSaved);
            }
            ChatViewMsg::Forward(message_id) => self.pick_forward_target(message_id, root, &sender),
            ChatViewMsg::ForwardTo {
                from_chat_id,
                message_id,
                to_chat_id,
            } => forward(from_chat_id, message_id, to_chat_id, &sender),
            ChatViewMsg::OpenMedia(message_id) => self.open_media(message_id, root),
            ChatViewMsg::MediaAction(message_id) => self.media_action(message_id, root),
            ChatViewMsg::Pin(message_id) => self.pinned.emit(PinnedMsg::Pin(message_id)),
            ChatViewMsg::Unpin(message_id) => self.pinned.emit(PinnedMsg::Unpin(message_id)),
            ChatViewMsg::JumpTo(message_id) => self.jump_to(message_id, &sender),
            ChatViewMsg::ScrollToBottom => self.jump_to_latest(&sender),
            ChatViewMsg::Reply(message_id) => self.start_reply(message_id),
            ChatViewMsg::Edit(message_id) => self.start_edit(message_id),
            ChatViewMsg::Copy(message_id) => self.copy(message_id, root, &sender),
            ChatViewMsg::Delete(message_id) => {
                let sender = sender.clone();
                confirm(
                    root,
                    "Delete Message?",
                    "The message will be deleted for everyone in this chat",
                    "_Delete",
                    move || sender.input(ChatViewMsg::ConfirmDelete(message_id)),
                );
            }
            ChatViewMsg::ConfirmDelete(message_id) => self.delete(message_id, &sender),
            ChatViewMsg::SearchToggled(is_searching) => {
                self.is_searching = is_searching;
                self.search.emit(ChatSearchMsg::Activate(is_searching));
            }
            ChatViewMsg::SearchClosed => self.end_search(),
            ChatViewMsg::SearchHasResults(has_results) => self.has_search_results = has_results,
            ChatViewMsg::SearchJump(message_id) => {
                self.end_search();
                self.jump_to(message_id, &sender);
            }
        }

        self.update_view(widgets, sender);
    }

    fn update_cmd(&mut self, cmd: ChatViewCmd, sender: ComponentSender<Self>, _root: &Self::Root) {
        match cmd {
            ChatViewCmd::History { chat_id, messages } => {
                self.prepend_history(chat_id, messages, &sender)
            }
            ChatViewCmd::Newer { chat_id, messages } => {
                self.append_newer(chat_id, messages, &sender)
            }
            ChatViewCmd::LocalHistory {
                chat_id,
                generation,
                messages,
            } => self.show_local_history(chat_id, generation, messages, &sender),
            ChatViewCmd::SyncHistory {
                chat_id,
                generation,
                messages,
            } => self.merge_history(chat_id, generation, messages, &sender),
            ChatViewCmd::Around {
                chat_id,
                generation,
                target_id,
                messages,
            } => self.show_around(chat_id, generation, target_id, messages, &sender),
            ChatViewCmd::LocalAround {
                chat_id,
                generation,
                target_id,
                messages,
            } => self.show_local_around(chat_id, generation, target_id, messages, &sender),
            ChatViewCmd::SyncAround {
                chat_id,
                generation,
                messages,
            } => self.merge_around(chat_id, generation, messages, &sender),
            ChatViewCmd::ReplyLoaded {
                message_id,
                replied,
            } => self.set_reply(message_id, &replied),
            ChatViewCmd::Notice(text) => {
                let _ = sender.output(ChatViewOutput::Toast(text));
            }
            ChatViewCmd::Failed(error) => {
                self.is_loading = false;
                let _ = sender.output(ChatViewOutput::Toast(error));
            }
            ChatViewCmd::Done => {}
        }
    }
}

impl ChatView {
    fn page(&self) -> &'static str {
        if self.chat_id.is_none() {
            return "empty";
        }
        if self.is_searching && self.has_search_results {
            return "search";
        }
        "chat"
    }

    fn open(&mut self, chat_id: i64, sender: &ComponentSender<Self>) {
        if self.chat_id == Some(chat_id) {
            return;
        }

        self.close();

        if !self.store.borrow().chats.contains_key(&chat_id) {
            return;
        }

        self.chat_id = Some(chat_id);
        self.header.emit(HeaderMsg::Open(chat_id));
        self.search.emit(ChatSearchMsg::Open(chat_id));
        self.composer.emit(ComposerMsg::Open(chat_id));
        run(sender, async move {
            functions::open_chat(chat_id, td::client_id()).await
        });
        self.pinned.emit(PinnedMsg::Open(chat_id));
        self.generation += 1;
        self.open_history(chat_id, sender);
    }

    fn open_history(&mut self, chat_id: i64, sender: &ComponentSender<Self>) {
        let (unread_count, last_read_id) = self
            .store
            .borrow()
            .chats
            .get(&chat_id)
            .map_or((0, 0), |chat| {
                (chat.unread_count, chat.last_read_inbox_message_id)
            });

        if unread_count > 0 && last_read_id != 0 {
            self.jump_to(last_read_id, sender);
            self.reveals_unread = Some(unread_count);
            return;
        }
        if bench::is_enabled() {
            self.load_older(sender);
            return;
        }

        self.begin_loading(sender);
        self.request_local_page(chat_id, 0, sender);
    }

    fn begin_loading(&mut self, sender: &ComponentSender<Self>) {
        self.is_loading = true;
        if !self.messages.is_empty() {
            return;
        }

        let (generation, sender) = (self.generation, sender.clone());
        glib::timeout_add_local_once(SPINNER_DELAY, move || {
            sender.input(ChatViewMsg::SpinnerDue(generation));
        });
    }

    fn request_local_page(
        &self,
        chat_id: i64,
        from_message_id: i64,
        sender: &ComponentSender<Self>,
    ) {
        let generation = self.generation;
        request_history(
            sender,
            chat_id,
            from_message_id,
            0,
            true,
            move |chat_id, messages| ChatViewCmd::LocalHistory {
                chat_id,
                generation,
                messages,
            },
        );
    }

    fn request_sync_page(&self, chat_id: i64, sender: &ComponentSender<Self>) {
        let generation = self.generation;
        request_history(sender, chat_id, 0, 0, false, move |chat_id, messages| {
            ChatViewCmd::SyncHistory {
                chat_id,
                generation,
                messages,
            }
        });
    }

    fn show_local_history(
        &mut self,
        chat_id: i64,
        generation: u64,
        messages: Vec<Message>,
        sender: &ComponentSender<Self>,
    ) {
        if self.chat_id != Some(chat_id) || self.generation != generation {
            return;
        }

        if messages.is_empty() {
            if self.messages.is_empty() {
                self.is_loading = false;
                self.load_older(sender);
            } else {
                self.request_sync_page(chat_id, sender);
            }
            return;
        }

        let is_first_page = self.messages.is_empty();
        self.insert_messages(0, &messages, true, sender);
        if is_first_page {
            self.scroll_to_bottom();
        }

        if self.messages.len() < MIN_LOADED {
            let oldest_id = self.messages.get(0).map_or(0, |item| item.borrow().id);
            self.request_local_page(chat_id, oldest_id, sender);
        } else {
            self.request_sync_page(chat_id, sender);
        }
    }

    fn merge_history(
        &mut self,
        chat_id: i64,
        generation: u64,
        page: Vec<Message>,
        sender: &ComponentSender<Self>,
    ) {
        if self.chat_id != Some(chat_id) || self.generation != generation {
            return;
        }

        self.is_loading = false;
        self.has_more = !page.is_empty();
        let was_at_bottom = self.is_at_bottom();

        if self.merge_page(&page, sender) && was_at_bottom {
            self.scroll_to_bottom();
        }
        if self.has_more && self.messages.len() < MIN_LOADED {
            self.load_older(sender);
        }
    }

    /// Returns whether newer messages were added.
    fn merge_page(&mut self, page: &[Message], sender: &ComponentSender<Self>) -> bool {
        let loaded = self.message_ids();
        let page_ids: Vec<i64> = page.iter().map(|message| message.id).collect();
        let missing = split_missing(&loaded, &page_ids);
        let pick = |ids: &[i64]| -> Vec<Message> {
            page.iter()
                .filter(|message| ids.contains(&message.id))
                .cloned()
                .collect()
        };

        // Latest position first, so the earlier ones stay valid.
        for (position, ids) in middle_runs(&loaded, &missing.middle) {
            let position = u32::try_from(position).unwrap_or_default();
            self.insert_messages(position, &pick(&ids), true, sender);
        }
        if !missing.older.is_empty() {
            self.insert_messages(0, &pick(&missing.older), true, sender);
        }
        if missing.newer.is_empty() {
            return false;
        }

        let end = self.messages.len();
        self.insert_messages(end, &pick(&missing.newer), true, sender);
        true
    }

    /// The database page may lack the target itself: then the view scrolls once it arrives.
    fn merge_around(
        &mut self,
        chat_id: i64,
        generation: u64,
        page: Vec<Message>,
        sender: &ComponentSender<Self>,
    ) {
        if self.chat_id != Some(chat_id) || self.generation != generation {
            return;
        }

        self.is_loading = false;
        self.merge_page(&page, sender);
        self.has_newer = self.newest_id() < Some(self.last_message_id());
        if let Some(target_id) = self.pending_target {
            self.scroll_to_target(target_id);
        }
    }

    fn message_ids(&self) -> Vec<i64> {
        (0..self.messages.len())
            .filter_map(|position| self.messages.get(position).map(|item| item.borrow().id))
            .collect()
    }

    fn close(&mut self) {
        let Some(chat_id) = self.chat_id.take() else {
            return;
        };

        self.composer.emit(ComposerMsg::Close);
        relm4::spawn(async move {
            let _ = functions::close_chat(chat_id, td::client_id()).await;
        });
        self.pinned.emit(PinnedMsg::Close);
        self.end_search();
        self.reset_history();
        self.header.emit(HeaderMsg::Close);
    }

    fn reset_history(&mut self) {
        self.messages.clear();
        self.generation += 1;
        self.shows_spinner = false;
        self.reveals_unread = None;
        self.pending_target = None;
        self.is_loading = false;
        self.has_more = true;
        self.has_newer = false;
        self.is_at_bottom = true;
        self.unseen_count = 0;
        self.sticky_day.clear();
    }

    /// Turns ✓ into ✓✓ for outgoing messages up to the last one the peer read.
    /// Walks from the newest message and stops at the first one already marked read.
    fn refresh_receipts(&mut self) {
        let last_read_id = self
            .chat_id
            .and_then(|id| {
                self.store
                    .borrow()
                    .chats
                    .get(&id)
                    .map(|c| c.last_read_outbox_message_id)
            })
            .unwrap_or_default();

        for position in (0..self.messages.len()).rev() {
            let Some(row) = self.row_at(position) else {
                continue;
            };

            if row.receipt == td::RECEIPT_READ {
                break;
            }
            if row.receipt != td::RECEIPT_SENT || row.id > last_read_id {
                continue;
            }

            self.set_row(
                position,
                MessageRow {
                    receipt: td::RECEIPT_READ,
                    ..row
                },
            );
        }
    }

    fn load_older(&mut self, sender: &ComponentSender<Self>) {
        let Some(chat_id) = self.chat_id else {
            return;
        };
        if self.is_loading || !self.has_more {
            return;
        }

        self.begin_loading(sender);
        let from_message_id = self.messages.get(0).map_or(0, |item| item.borrow().id);
        request_history(
            sender,
            chat_id,
            from_message_id,
            0,
            false,
            |chat_id, messages| ChatViewCmd::History { chat_id, messages },
        );
    }

    /// After a jump: the next page below the newest loaded message.
    fn load_newer(&mut self, sender: &ComponentSender<Self>) {
        let Some(chat_id) = self.chat_id else {
            return;
        };
        let Some(newest_id) = self.newest_id() else {
            return;
        };
        if self.is_loading || !self.has_newer {
            return;
        }

        self.is_loading = true;
        request_history(
            sender,
            chat_id,
            newest_id,
            1 - PAGE_SIZE,
            false,
            |chat_id, messages| ChatViewCmd::Newer { chat_id, messages },
        );
    }

    fn prepend_history(
        &mut self,
        chat_id: i64,
        messages: Vec<Message>,
        sender: &ComponentSender<Self>,
    ) {
        if self.chat_id != Some(chat_id) {
            return;
        }

        self.is_loading = false;
        self.has_more = !messages.is_empty();
        let is_first_page = self.messages.is_empty();

        self.insert_messages(0, &messages, true, sender);

        if is_first_page {
            self.scroll_to_bottom();
        }
        if self.has_more && self.messages.len() < MIN_LOADED {
            self.load_older(sender);
        }
    }

    fn append_newer(
        &mut self,
        chat_id: i64,
        messages: Vec<Message>,
        sender: &ComponentSender<Self>,
    ) {
        if self.chat_id != Some(chat_id) {
            return;
        }

        self.is_loading = false;
        let newest_id = self.newest_id().unwrap_or_default();
        let newer: Vec<Message> = messages.into_iter().filter(|m| m.id > newest_id).collect();
        if newer.is_empty() {
            self.has_newer = false;
            return;
        }

        // Messages below the viewport stay unread until the user scrolls to the bottom.
        let reaches_latest = newer.iter().any(|m| m.id >= self.last_message_id());
        self.insert_messages(self.messages.len(), &newer, reaches_latest, sender);
        self.has_newer = self.newest_id() < Some(self.last_message_id());
    }

    /// The page around a search hit replaces the history; the hit scrolls into view.
    fn show_around(
        &mut self,
        chat_id: i64,
        generation: u64,
        target_id: i64,
        messages: Vec<Message>,
        sender: &ComponentSender<Self>,
    ) {
        if self.chat_id != Some(chat_id) || self.generation != generation {
            return;
        }

        self.show_around_page(target_id, &messages, sender);
    }

    fn show_local_around(
        &mut self,
        chat_id: i64,
        generation: u64,
        target_id: i64,
        messages: Vec<Message>,
        sender: &ComponentSender<Self>,
    ) {
        if self.chat_id != Some(chat_id) || self.generation != generation {
            return;
        }

        if messages.is_empty() {
            self.request_around(chat_id, target_id, AroundKind::Network, sender);
            return;
        }

        self.show_around_page(target_id, &messages, sender);
        self.is_loading = true;
        self.request_around(chat_id, target_id, AroundKind::Sync, sender);
    }

    fn show_around_page(
        &mut self,
        target_id: i64,
        messages: &[Message],
        sender: &ComponentSender<Self>,
    ) {
        self.is_loading = false;
        self.insert_messages(0, messages, false, sender);
        self.has_newer = self.newest_id() < Some(self.last_message_id());
        self.is_at_bottom = !self.has_newer;
        self.scroll_to_target(target_id);
    }

    fn scroll_to_target(&mut self, target_id: i64) -> bool {
        let Some(position) = self.messages.find(|row| row.id == target_id) else {
            return false;
        };
        self.pending_target = None;
        // Opened at the last read message: its successor, the first unread, shows.
        let scroll_to = match self.reveals_unread.take() {
            Some(unread_count) => {
                self.unseen_count = u32::try_from(unread_count).unwrap_or_default();
                (position + 1).min(self.messages.len() - 1)
            }
            None => position,
        };
        self.messages
            .view
            .scroll_to(scroll_to, gtk::ListScrollFlags::NONE, None);
        true
    }

    /// Inserts a TDLib page (newest first) at `position`, oldest first so replies inside
    /// the page find the message they quote, then regroups the touched range.
    /// Inserts a TDLib page (newest first) at `position` with one `items-changed`: rows are
    /// built oldest first (so replies find quotes inside the page), grouped, then spliced
    /// in. Only the two neighbours outside the page are regrouped afterwards.
    ///
    /// A page that opens below unread messages must not mark them read: the user has not
    /// scrolled to them.
    fn insert_messages(
        &mut self,
        position: u32,
        messages: &[Message],
        marks_read: bool,
        sender: &ComponentSender<Self>,
    ) {
        let mut rows: Vec<MessageRow> = Vec::with_capacity(messages.len());
        for message in messages.iter().rev() {
            let row = self.build_row(message, sender, false, &rows);
            rows.push(row);
        }

        let previous = position.checked_sub(1).and_then(|p| self.row_at(p));
        let next = self.row_at(position);
        group_rows(&mut rows, previous.as_ref(), next.as_ref());
        let count = u32::try_from(rows.len()).unwrap_or_default();
        splice_rows(&self.messages, position, 0, rows);

        if let Some(previous) = position.checked_sub(1) {
            self.regroup(previous);
        }
        self.regroup(position + count);

        let Some(chat_id) = self.chat_id else {
            return;
        };
        if marks_read {
            mark_read(chat_id, messages.iter().map(|m| m.id).collect());
        }
    }

    fn media_of(&self, message_id: i64) -> Option<Media> {
        self.find_row(message_id)?.1.media
    }

    /// A click on a picture: photos and videos open in the viewer.
    fn open_media(&self, message_id: i64, root: &adw::ToolbarView) {
        let Some(media) = self.media_of(message_id) else {
            return;
        };

        match media.kind {
            MediaKind::Sticker => {}
            kind if kind.is_visual() => viewer::present(root, &media),
            _ => self.media_action(message_id, root),
        }
    }

    /// The media's button: download, cancel the transfer, or open the finished file.
    fn media_action(&self, message_id: i64, root: &adw::ToolbarView) {
        let Some(media) = self.media_of(message_id) else {
            return;
        };

        let file = media::downloads::latest(&media.file);
        match media::media_state(&file) {
            MediaState::Download => media::downloads::download(&media.file),
            MediaState::Active => media::downloads::cancel(&media.file),
            MediaState::Open => match media.kind {
                MediaKind::Document => {
                    let window = root.root().and_downcast::<gtk::Window>();
                    media::playback::open_with_default_app(window.as_ref(), &file.local.path);
                }
                MediaKind::Audio | MediaKind::VoiceNote => {
                    media::player::toggle_play(&file)
                        .iter()
                        .for_each(media::downloads::touch);
                }
                _ => viewer::present(root, &media),
            },
        }
    }

    fn start_reply(&self, message_id: i64) {
        let Some((_, row)) = self.find_row(message_id) else {
            return;
        };

        self.composer.emit(ComposerMsg::Reply {
            message_id,
            author: row.author,
            summary: row.summary,
        });
    }

    fn start_edit(&self, message_id: i64) {
        let Some((_, row)) = self.find_row(message_id) else {
            return;
        };
        let Some(formatted) = row.formatted else {
            return;
        };

        self.composer.emit(ComposerMsg::Edit {
            message_id,
            plain: row.plain,
            formatted,
        });
    }

    fn pick_forward_target(
        &self,
        message_id: i64,
        root: &adw::ToolbarView,
        sender: &ComponentSender<Self>,
    ) {
        let Some(from_chat_id) = self.chat_id else {
            return;
        };

        let sender = sender.clone();
        forward::present(root, &self.store.borrow(), move |to_chat_id| {
            sender.input(ChatViewMsg::ForwardTo {
                from_chat_id,
                message_id,
                to_chat_id,
            });
        });
    }

    fn copy(&self, message_id: i64, root: &adw::ToolbarView, sender: &ComponentSender<Self>) {
        let Some((_, row)) = self.find_row(message_id) else {
            return;
        };

        root.clipboard().set_text(&row.plain);
        let _ = sender.output(ChatViewOutput::Toast("Message copied".into()));
    }

    fn delete(&self, message_id: i64, sender: &ComponentSender<Self>) {
        let Some(chat_id) = self.chat_id else {
            return;
        };

        run(sender, async move {
            functions::delete_messages(chat_id, vec![message_id], true, td::client_id()).await
        });
    }

    fn end_search(&mut self) {
        self.is_searching = false;
        self.has_search_results = false;
        self.search.emit(ChatSearchMsg::Activate(false));
        self.header.emit(HeaderMsg::SetSearching(false));
    }

    /// Replaces the history with the page around `message_id`.
    fn jump_to(&mut self, message_id: i64, sender: &ComponentSender<Self>) {
        let Some(chat_id) = self.chat_id else {
            return;
        };

        self.reset_history();
        self.begin_loading(sender);
        self.pending_target = Some(message_id);
        // The bench has no database to ask first.
        let kind = if bench::is_enabled() {
            AroundKind::Network
        } else {
            AroundKind::Local
        };
        self.request_around(chat_id, message_id, kind, sender);
    }

    fn request_around(
        &self,
        chat_id: i64,
        target_id: i64,
        kind: AroundKind,
        sender: &ComponentSender<Self>,
    ) {
        let generation = self.generation;
        request_history(
            sender,
            chat_id,
            target_id,
            -PAGE_SIZE / 2,
            kind == AroundKind::Local,
            move |chat_id, messages| match kind {
                AroundKind::Local => ChatViewCmd::LocalAround {
                    chat_id,
                    generation,
                    target_id,
                    messages,
                },
                AroundKind::Network => ChatViewCmd::Around {
                    chat_id,
                    generation,
                    target_id,
                    messages,
                },
                AroundKind::Sync => ChatViewCmd::SyncAround {
                    chat_id,
                    generation,
                    messages,
                },
            },
        );
    }

    /// The scroll-down button: after a jump it reloads the latest page.
    fn jump_to_latest(&mut self, sender: &ComponentSender<Self>) {
        if !self.has_newer {
            self.scroll_to_bottom();
            return;
        }

        self.reset_history();
        self.load_older(sender);
    }

    fn apply(&mut self, update: Update, sender: &ComponentSender<Self>) {
        match update {
            Update::NewMessage(u) => self.append_message(&u.message, sender),
            Update::MessageSendSucceeded(u) => {
                self.replace_message(u.old_message_id, &u.message, sender)
            }
            Update::MessageContent(u) if self.chat_id == Some(u.chat_id) => {
                self.update_row(u.message_id, |row| row.set_content(&u.new_content));
            }
            Update::MessageEdited(u) if self.chat_id == Some(u.chat_id) => {
                self.update_row(u.message_id, |row| row.is_edited = true);
            }
            Update::DeleteMessages(u) if u.is_permanent && self.chat_id == Some(u.chat_id) => {
                u.message_ids.iter().for_each(|&id| self.remove_message(id));
                self.pinned.emit(PinnedMsg::Deleted(u.message_ids));
            }
            Update::MessageIsPinned(u) if self.chat_id == Some(u.chat_id) => {
                self.update_row(u.message_id, |row| row.is_pinned = u.is_pinned);
                self.pinned.emit(PinnedMsg::PinChanged);
            }
            _ => {}
        }
    }

    fn append_message(&mut self, message: &Message, sender: &ComponentSender<Self>) {
        if self.chat_id != Some(message.chat_id) {
            return;
        }
        // The loaded page ends before the newest messages: appending would leave a gap.
        if self.has_newer {
            self.unseen_count += 1;
            return;
        }

        let should_scroll = message.is_outgoing || self.is_at_bottom();
        let row = self.build_row(message, sender, true, &[]);
        let position = self.messages.len();
        self.messages.insert(position, row);
        self.regroup(position.saturating_sub(1));
        self.regroup(position);
        mark_read(message.chat_id, vec![message.id]);

        if should_scroll {
            self.scroll_to_bottom();
            return;
        }
        self.unseen_count += 1;
    }

    /// A sent message gets its server id; it keeps its place and grouping.
    fn replace_message(&mut self, old_id: i64, message: &Message, sender: &ComponentSender<Self>) {
        let Some((position, old)) = self.find_row(old_id) else {
            return;
        };

        let row = self.build_row(message, sender, false, &[]);
        self.set_row(
            position,
            MessageRow {
                starts_day: old.starts_day,
                starts_group: old.starts_group,
                ends_group: old.ends_group,
                ..row
            },
        );
    }

    fn remove_message(&mut self, id: i64) {
        let Some(position) = self.messages.find(|row| row.id == id) else {
            return;
        };

        self.messages.remove(position);
        if let Some(previous) = position.checked_sub(1) {
            self.regroup(previous);
        }
        self.regroup(position);
    }

    fn set_reply(&mut self, message_id: i64, replied: &Message) {
        let reply = Reply {
            author: self.store.borrow().message_author(replied),
            text: td::snippet(&td::message_text(&replied.content)),
        };
        self.update_row(message_id, |row| row.reply = Some(reply));
    }

    /// `pending` holds rows of a page that are built but not inserted yet.
    fn build_row(
        &self,
        message: &Message,
        sender: &ComponentSender<Self>,
        is_new: bool,
        pending: &[MessageRow],
    ) -> MessageRow {
        let store = self.store.borrow();
        let chat = store.chats.get(&message.chat_id);
        let reply = match &message.reply_to {
            Some(MessageReplyTo::Message(r)) => {
                Some(self.find_reply(message, r.message_id, sender, pending))
            }
            _ => None,
        };
        let shows_author = chat.is_some_and(td::is_group) && !message.is_outgoing;
        let photo = shows_author
            .then(|| store.sender_photo(&message.sender_id).cloned())
            .flatten();

        let mut row = MessageRow {
            id: message.id,
            is_outgoing: message.is_outgoing,
            sender_key: td::sender_key(&message.sender_id),
            author: store.message_author(message),
            shows_author,
            reply,
            forwarded_from: message
                .forward_info
                .as_ref()
                .map(|info| td::snippet(&store.origin_name(&info.origin))),
            markup: String::new(),
            plain: String::new(),
            summary: String::new(),
            media: None,
            formatted: None,
            date_unix: message.date,
            day: format::format_day(message.date),
            time: format::format_time(message.date),
            is_edited: message.edit_date > 0,
            is_pinned: message.is_pinned,
            can_pin: chat.is_some_and(|chat| store.can_pin(chat)),
            can_forward: chat.is_some_and(|chat| !chat.has_protected_content),
            receipt: chat.map_or("", |chat| td::receipt(chat, message)),
            starts_day: true,
            starts_group: true,
            ends_group: true,
            photo,
            accent: store.sender_accent(&message.sender_id),
            is_new,
        };
        row.set_content(&message.content);
        row
    }

    /// The quoted message from the loaded rows, or a placeholder while TDLib fetches it.
    fn find_reply(
        &self,
        message: &Message,
        replied_id: i64,
        sender: &ComponentSender<Self>,
        pending: &[MessageRow],
    ) -> Reply {
        let loaded = pending
            .iter()
            .find(|row| row.id == replied_id)
            .cloned()
            .or_else(|| self.find_row(replied_id).map(|(_, row)| row));
        if let Some(row) = loaded {
            return Reply {
                author: row.author,
                text: td::snippet(&row.summary),
            };
        }

        let (chat_id, message_id) = (message.chat_id, message.id);
        sender.oneshot_command(async move {
            match functions::get_replied_message(chat_id, message_id, td::client_id()).await {
                Ok(enums::Message::Message(replied)) => ChatViewCmd::ReplyLoaded {
                    message_id,
                    replied: Box::new(replied),
                },
                Err(_) => ChatViewCmd::Done,
            }
        });
        Reply {
            author: String::new(),
            text: "…".into(),
        }
    }

    fn row_at(&self, position: u32) -> Option<MessageRow> {
        self.messages
            .get(position)
            .map(|item| item.borrow().clone())
    }

    fn find_row(&self, id: i64) -> Option<(u32, MessageRow)> {
        let position = self.messages.find(|row| row.id == id)?;
        Some((position, self.row_at(position)?))
    }

    fn newest_id(&self) -> Option<i64> {
        let last = self.messages.len().checked_sub(1)?;
        self.row_at(last).map(|row| row.id)
    }

    fn last_message_id(&self) -> i64 {
        let store = self.store.borrow();
        self.chat_id
            .and_then(|id| store.chats.get(&id))
            .and_then(|chat| chat.last_message.as_ref())
            .map_or(0, |message| message.id)
    }

    fn update_row(&mut self, id: i64, change: impl FnOnce(&mut MessageRow)) {
        let Some((position, mut row)) = self.find_row(id) else {
            return;
        };

        change(&mut row);
        self.set_row(position, row);
    }

    /// Rows are immutable once bound: remove and insert to show a change.
    fn set_row(&mut self, position: u32, row: MessageRow) {
        splice_rows(&self.messages, position, 1, vec![row]);
    }

    /// Recomputes the day separator and grouping flags from both neighbours.
    fn regroup(&mut self, position: u32) {
        let Some(mut row) = self.row_at(position) else {
            return;
        };
        let previous = position.checked_sub(1).and_then(|p| self.row_at(p));
        let next = self.row_at(position + 1);

        if row.regroup(previous.as_ref(), next.as_ref()) {
            self.set_row(position, row);
        }
    }

    /// Prefetches a screen ahead in both directions, tracks the jump button and the sticky
    /// day. Returns whether the visible state changed.
    fn on_scroll(&mut self, sender: &ComponentSender<Self>) -> bool {
        let Some(adjustment) = self.messages.view.vadjustment() else {
            return false;
        };
        let (value, page) = (adjustment.value(), adjustment.page_size());
        if value < page {
            self.load_older(sender);
        }
        if value + 2.0 * page > adjustment.upper() {
            self.load_newer(sender);
        }

        let is_at_bottom = self.is_at_bottom();
        let sticky_day = if value > 0.0 {
            self.top_day()
        } else {
            String::new()
        };
        let has_unseen = is_at_bottom && self.unseen_count > 0;
        if is_at_bottom == self.is_at_bottom && !has_unseen && sticky_day == self.sticky_day {
            return false;
        }

        let reached_bottom = is_at_bottom && !self.is_at_bottom && !self.has_newer;
        self.is_at_bottom = is_at_bottom;
        self.sticky_day = sticky_day;
        if is_at_bottom {
            self.unseen_count = 0;
        }
        if reached_bottom {
            self.mark_unread_loaded();
        }
        true
    }

    fn mark_unread_loaded(&self) {
        let Some(chat_id) = self.chat_id else {
            return;
        };
        let last_read_id = self
            .store
            .borrow()
            .chats
            .get(&chat_id)
            .map_or(0, |chat| chat.last_read_inbox_message_id);
        let unread: Vec<i64> = self
            .message_ids()
            .into_iter()
            .filter(|&id| id > last_read_id)
            .collect();

        if !unread.is_empty() {
            mark_read(chat_id, unread);
        }
    }

    /// Day of the row under the top edge; rows store it as their widget name.
    fn top_day(&self) -> String {
        let view = &self.messages.view;
        let x = f64::from(view.width()) / 2.0;

        view.pick(x, 8.0, gtk::PickFlags::DEFAULT)
            .and_then(|widget| row_root(&widget, view))
            .map(|row| row.widget_name().to_string())
            .unwrap_or_default()
    }

    fn is_at_bottom(&self) -> bool {
        let Some(adjustment) = self.messages.view.vadjustment() else {
            return true;
        };
        adjustment.value() + adjustment.page_size() >= adjustment.upper() - 48.0
    }

    fn scroll_to_bottom(&self) {
        let count = self.messages.len();
        if count == 0 {
            return;
        }

        self.messages
            .view
            .scroll_to(count - 1, gtk::ListScrollFlags::NONE, None);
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

/// Sets grouping flags inside a page, against its neighbours in the list.
fn group_rows(rows: &mut [MessageRow], previous: Option<&MessageRow>, next: Option<&MessageRow>) {
    for index in 0..rows.len() {
        let (before, rest) = rows.split_at_mut(index);
        let Some((current, after)) = rest.split_first_mut() else {
            continue;
        };
        current.regroup(before.last().or(previous), after.first().or(next));
    }
}

/// Replaces `removed` rows at `position` with `rows` in one `items-changed`.
/// `TypedListView` has no splice; unsorted and unfiltered, its selection model wraps the
/// `gio::ListStore` of `BoxedAnyObject`s directly.
fn splice_rows(
    list: &TypedListView<MessageRow, gtk::NoSelection>,
    position: u32,
    removed: u32,
    rows: Vec<MessageRow>,
) {
    let Some(store) = list
        .selection_model
        .model()
        .and_downcast::<gio::ListStore>()
    else {
        return;
    };
    let objects: Vec<glib::BoxedAnyObject> =
        rows.into_iter().map(glib::BoxedAnyObject::new).collect();
    store.splice(position, removed, &objects);
}

/// `get_chat_history` page from `from_message_id`; a negative `offset` reaches newer messages.
fn request_history(
    sender: &ComponentSender<ChatView>,
    chat_id: i64,
    from_message_id: i64,
    offset: i32,
    only_local: bool,
    into_cmd: impl FnOnce(i64, Vec<Message>) -> ChatViewCmd + Send + 'static,
) {
    if bench::is_enabled() {
        let page = bench::history_page(chat_id, from_message_id, offset, PAGE_SIZE);
        sender.spawn_oneshot_command(move || {
            std::thread::sleep(bench::HISTORY_LATENCY);
            into_cmd(chat_id, page)
        });
        return;
    }

    sender.oneshot_command(async move {
        let result = functions::get_chat_history(
            chat_id,
            from_message_id,
            offset,
            PAGE_SIZE,
            only_local,
            td::client_id(),
        )
        .await;
        match result {
            Ok(Messages::Messages(page)) => {
                into_cmd(chat_id, page.messages.into_iter().flatten().collect())
            }
            Err(error) => ChatViewCmd::Failed(error.message),
        }
    });
}

const MESSAGE_ACTIONS: &[IdAction<ChatViewMsg>] = &[
    IdAction {
        name: "reply",
        msg: ChatViewMsg::Reply,
    },
    IdAction {
        name: "open-media",
        msg: ChatViewMsg::OpenMedia,
    },
    IdAction {
        name: "media-action",
        msg: ChatViewMsg::MediaAction,
    },
    IdAction {
        name: "forward",
        msg: ChatViewMsg::Forward,
    },
    IdAction {
        name: "pin",
        msg: ChatViewMsg::Pin,
    },
    IdAction {
        name: "unpin",
        msg: ChatViewMsg::Unpin,
    },
    IdAction {
        name: "edit",
        msg: ChatViewMsg::Edit,
    },
    IdAction {
        name: "copy",
        msg: ChatViewMsg::Copy,
    },
    IdAction {
        name: "delete",
        msg: ChatViewMsg::Delete,
    },
];

/// Fires a request whose only interesting result is an error.
fn run<T: Send + 'static>(
    sender: &ComponentSender<ChatView>,
    request: impl Future<Output = Result<T, tdlib_rs::types::Error>> + Send + 'static,
) {
    sender.oneshot_command(async move {
        match request.await {
            Ok(_) => ChatViewCmd::Done,
            Err(error) => ChatViewCmd::Failed(error.message),
        }
    });
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AroundKind {
    Local,
    Network,
    Sync,
}

/// Latest index first, so inserting one run doesn't shift the next. `loaded` is ascending.
fn middle_runs(loaded: &[i64], middle: &[i64]) -> Vec<(usize, Vec<i64>)> {
    let mut runs: Vec<(usize, Vec<i64>)> = Vec::new();

    for &id in middle {
        let index = loaded.partition_point(|&loaded_id| loaded_id < id);
        match runs.iter_mut().find(|(run_index, _)| *run_index == index) {
            Some((_, ids)) => ids.push(id),
            None => runs.push((index, vec![id])),
        }
    }
    runs.sort_by_key(|(index, _)| std::cmp::Reverse(*index));
    runs
}

#[derive(Debug, Default, PartialEq)]
struct Missing {
    older: Vec<i64>,
    /// Inside the loaded range (a gap in TDLib's database).
    middle: Vec<i64>,
    newer: Vec<i64>,
}

/// `loaded` is ascending.
fn split_missing(loaded: &[i64], page: &[i64]) -> Missing {
    let (first, last) = (loaded.first().copied(), loaded.last().copied());
    let mut missing = Missing::default();

    for &id in page {
        if loaded.binary_search(&id).is_ok() {
            continue;
        }
        match (first, last) {
            (Some(first), _) if id < first => missing.older.push(id),
            (_, Some(last)) if id < last => missing.middle.push(id),
            _ => missing.newer.push(id),
        }
    }
    missing
}

fn forward(
    from_chat_id: i64,
    message_id: i64,
    to_chat_id: i64,
    sender: &ComponentSender<ChatView>,
) {
    sender.oneshot_command(async move {
        match forward::request::forward_message(from_chat_id, message_id, to_chat_id).await {
            Ok(()) => ChatViewCmd::Notice("Message forwarded".into()),
            Err(error) => ChatViewCmd::Failed(error.to_string()),
        }
    });
}

fn mark_read(chat_id: i64, message_ids: Vec<i64>) {
    relm4::spawn(async move {
        let _ = functions::view_messages(chat_id, message_ids, None, true, td::client_id()).await;
    });
}

#[cfg(test)]
mod tests {
    use super::{Missing, middle_runs, split_missing};

    #[test]
    fn network_page_adds_only_the_missing_messages_where_they_belong() {
        // The page is newest first, as TDLib returns it.
        let page = [9, 8, 7, 6, 5, 4, 3];

        assert_eq!(
            split_missing(&[4, 5, 7, 8], &page),
            Missing {
                older: vec![3],
                middle: vec![6],
                newer: vec![9],
            }
        );
        assert_eq!(
            split_missing(&[3, 4, 5, 6, 7, 8, 9], &page),
            Missing::default()
        );
        assert_eq!(
            split_missing(&[], &[2, 1]),
            Missing {
                newer: vec![2, 1],
                ..Missing::default()
            }
        );
    }

    #[test]
    fn missing_messages_inside_the_range_go_in_one_run_per_gap() {
        let runs = middle_runs(&[1, 5, 9], &[8, 7, 3, 2]);

        assert_eq!(runs, vec![(2, vec![8, 7]), (1, vec![3, 2])]);
        assert!(middle_runs(&[1, 5], &[]).is_empty());
    }
}
