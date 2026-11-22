//! Conversation pane: history, live messages, in-chat search and message actions
//! (Unigram's `DialogViewModel`).

use std::cell::Cell;
use std::future::Future;
use std::rc::Rc;
use std::time::Duration;

use relm4::adw::prelude::*;
use relm4::gtk::{gdk, gio, glib};
use relm4::typed_view::list::TypedListView;
use relm4::{
    Component, ComponentController, ComponentParts, ComponentSender, Controller, RelmWidgetExt,
    adw, gtk,
};
use tdlib_rs::enums::{
    self, FoundChatMessages, MessageReplyTo, Messages, SearchMessagesFilter, Update,
};
use tdlib_rs::functions;
use tdlib_rs::types::Message;

use crate::features::chat::composer::{Composer, ComposerMsg, ComposerOutput};
use crate::libs::widgets::{
    IdAction, MenuEntry, PlainAction, add_context_menu, confirm, fill_menu, id_actions,
    plain_actions,
};
use crate::media::{self, Media, MediaKind, MediaState};
use crate::message_row::{MessageRow, Reply, SearchResultRow};
use crate::td::{self, SharedStore};
use crate::{avatars, bench, chat_info, forward_dialog, media_viewer};

const PAGE_SIZE: i32 = 50;
/// Keep loading history until the viewport has at least this many messages.
const MIN_LOADED: u32 = 30;
const SEARCH_LIMIT: i32 = 50;
const PINNED_LIMIT: i32 = 100;
/// A chat TDLib answers from its database at once never flashes the spinner.
const SPINNER_DELAY: Duration = Duration::from_millis(300);
const PINNED_LINE_WIDTH: i32 = 3;
const PINNED_LINE_HEIGHT: i32 = 36;
const PINNED_SEGMENT_GAP: f64 = 3.0;
/// Segment height once there are four or more pinned messages.
const PINNED_SEGMENT_MAX: f64 = 12.0;
const PINNED_LIST_HEIGHT: i32 = 400;
/// Chat switch and page fade duration, within the 150–200 ms the design asks for.
const FADE_MS: u32 = 180;

/// The chat's pinned messages, newest first, and the one the bar shows.
struct Pinned {
    /// Message id and one-line text.
    messages: Vec<(i64, String)>,
    index: usize,
}

impl Pinned {
    fn current(&self) -> &(i64, String) {
        &self.messages[self.index]
    }
}

pub struct ChatView {
    store: SharedStore,
    chat_id: Option<i64>,
    title: String,
    subtitle: String,
    header_avatar: Option<gdk::Texture>,
    messages: TypedListView<MessageRow, gtk::NoSelection>,
    search_results: TypedListView<SearchResultRow, gtk::SingleSelection>,
    /// The in-chat search bar is open.
    is_searching: bool,
    /// A query ran: the results page replaces the history.
    has_search_results: bool,
    composer: Controller<Composer>,
    pinned: Option<Pinned>,
    /// "Hide" on a bar the user can't unpin: gone until the chat is opened again.
    is_pinned_hidden: bool,
    /// The segment line of the pinned bar and what it draws: (current from the top, count).
    pinned_line: gtk::DrawingArea,
    pinned_line_state: Rc<Cell<(usize, usize)>>,
    pinned_menu: gio::Menu,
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
    /// The window shows one pane at a time: the header gets a back button.
    is_collapsed: bool,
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
    JumpToPinned,
    JumpToPinnedAt(usize),
    /// The bar's right button: unpin or hide for one message, the list for several.
    PinnedButton,
    RequestUnpin,
    RequestUnpinAll,
    HidePinned,
    ConfirmUnpin(i64),
    ConfirmUnpinAll,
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
    ShowProfile,
    SetSearching(bool),
    Search(String),
    SearchResultSelected,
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
    SearchResults {
        chat_id: i64,
        messages: Vec<Message>,
    },
    ReplyLoaded {
        message_id: i64,
        replied: Box<Message>,
    },
    /// The chat's pinned messages, newest first.
    Pinned {
        chat_id: i64,
        messages: Vec<Message>,
    },
    ReloadPinned(i64),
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

            // Chat identity sits at the start, left-aligned, like other messengers.
            add_top_bar = &adw::HeaderBar {
                set_show_title: false,

                pack_start = &gtk::Button {
                    set_icon_name: "go-previous-symbolic",
                    set_tooltip_text: Some("Back"),
                    update_property: &[gtk::accessible::Property::Label("Back")],
                    #[watch]
                    set_visible: model.is_collapsed,
                    connect_clicked => ChatViewMsg::Back,
                },

                pack_start = &gtk::Button {
                    add_css_class: "flat",
                    set_tooltip_text: Some("Chat Info"),
                    update_property: &[gtk::accessible::Property::Label("Chat Info")],
                    #[watch]
                    set_visible: model.chat_id.is_some(),
                    connect_clicked => ChatViewMsg::ShowProfile,

                    gtk::Box {
                        set_spacing: 8,

                        adw::Avatar {
                            set_size: 32,
                            set_show_initials: true,
                            #[watch]
                            set_text: Some(&model.title),
                            #[watch]
                            set_custom_image: model.header_avatar.as_ref(),
                        },

                        gtk::Box {
                            set_orientation: gtk::Orientation::Vertical,
                            set_valign: gtk::Align::Center,

                            gtk::Label {
                                add_css_class: "heading",
                                set_xalign: 0.0,
                                set_ellipsize: gtk::pango::EllipsizeMode::End,
                                #[watch]
                                set_label: &model.title,
                            },

                            gtk::Label {
                                add_css_class: "chat-status",
                                add_css_class: "dim-label",
                                set_xalign: 0.0,
                                set_ellipsize: gtk::pango::EllipsizeMode::End,
                                #[watch]
                                set_label: &model.subtitle,
                            },
                        },
                    },
                },

                pack_end = &gtk::MenuButton {
                    set_icon_name: "view-more-symbolic",
                    set_tooltip_text: Some("Chat Menu"),
                    update_property: &[gtk::accessible::Property::Label("Chat Menu")],
                    #[watch]
                    set_visible: model.chat_id.is_some(),
                    set_menu_model: Some(&chat_menu()),
                },

                pack_end = &gtk::ToggleButton {
                    set_icon_name: "system-search-symbolic",
                    set_tooltip_text: Some("Search in Chat"),
                    update_property: &[gtk::accessible::Property::Label("Search in Chat")],
                    #[watch]
                    set_visible: model.chat_id.is_some(),
                    #[watch]
                    set_active: model.is_searching,
                    connect_toggled[sender] => move |button| {
                        sender.input(ChatViewMsg::SetSearching(button.is_active()));
                    },
                },
            },

            #[name = "search_bar"]
            add_top_bar = &gtk::SearchBar {
                #[watch]
                set_search_mode: model.is_searching,
                connect_search_mode_enabled_notify[sender] => move |bar| {
                    sender.input(ChatViewMsg::SetSearching(bar.is_search_mode()));
                },

                #[wrap(Some)]
                #[name = "search_entry"]
                set_child = &gtk::SearchEntry {
                    set_placeholder_text: Some("Search messages"),
                    set_hexpand: true,
                    connect_search_changed[sender] => move |entry| {
                        sender.input(ChatViewMsg::Search(entry.text().into()));
                    },
                },
            },

            // Unigram's pinned bar: segment line, the message, a hide or list button.
            #[name = "pinned_bar"]
            add_top_bar = &gtk::Box {
                add_css_class: "pinned-bar",
                set_spacing: 8,
                #[watch]
                set_visible: model.is_pinned_bar_visible(),

                #[local_ref]
                pinned_line -> gtk::DrawingArea {
                    add_css_class: "accent",
                    set_content_width: PINNED_LINE_WIDTH,
                    set_content_height: PINNED_LINE_HEIGHT,
                    set_valign: gtk::Align::Center,
                },

                gtk::Button {
                    add_css_class: "flat",
                    add_css_class: "pinned-content",
                    set_hexpand: true,
                    connect_clicked => ChatViewMsg::JumpToPinned,

                    gtk::Box {
                        set_orientation: gtk::Orientation::Vertical,
                        set_valign: gtk::Align::Center,

                        gtk::Label {
                            add_css_class: "pinned-title",
                            add_css_class: "accent",
                            set_xalign: 0.0,
                            #[watch]
                            set_label: &model.pinned_title(),
                        },

                        gtk::Label {
                            add_css_class: "pinned-text",
                            set_xalign: 0.0,
                            set_ellipsize: gtk::pango::EllipsizeMode::End,
                            set_single_line_mode: true,
                            #[watch]
                            set_label: model.pinned.as_ref().map_or("", |p| p.current().1.as_str()),
                        },
                    },
                },

                #[name = "pinned_button"]
                gtk::Button {
                    add_css_class: "flat",
                    add_css_class: "circular",
                    set_valign: gtk::Align::Center,
                    set_margin_end: 12,
                    #[watch]
                    set_icon_name: model.pinned_button_icon(),
                    #[watch]
                    set_tooltip_text: Some(model.pinned_button_label()),
                    #[watch]
                    update_property: &[gtk::accessible::Property::Label(model.pinned_button_label())],
                    connect_clicked => ChatViewMsg::PinnedButton,
                },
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

                add_named[Some("search")] = &gtk::Overlay {
                    gtk::ScrolledWindow {
                        set_hscrollbar_policy: gtk::PolicyType::Never,

                        #[local_ref]
                        search_list -> gtk::ListView {
                            add_css_class: "navigation-sidebar",
                            set_single_click_activate: true,
                        },
                    },

                    add_overlay = &adw::StatusPage {
                        set_icon_name: Some("system-search-symbolic"),
                        set_title: "No Results Found",
                        set_description: Some("Try a different search"),
                        #[watch]
                        set_visible: model.search_results.is_empty(),
                    },
                },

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
        let pinned_line = gtk::DrawingArea::new();
        let pinned_line_state = Rc::new(Cell::new((0, 0)));
        let draw_state = pinned_line_state.clone();
        pinned_line.set_draw_func(move |area, cr, width, height| {
            draw_pinned_line(area, cr, width, height, draw_state.get());
        });

        let composer =
            Composer::builder()
                .launch(store.clone())
                .forward(sender.input_sender(), |output| match output {
                    ComposerOutput::Toast(text) => ChatViewMsg::Toast(text),
                    ComposerOutput::DraftSaved => ChatViewMsg::DraftSaved,
                });

        let model = ChatView {
            store,
            chat_id: None,
            title: String::new(),
            subtitle: String::new(),
            header_avatar: None,
            messages: TypedListView::new(),
            search_results: TypedListView::new(),
            is_searching: false,
            has_search_results: false,
            composer,
            pinned: None,
            is_pinned_hidden: false,
            pinned_line,
            pinned_line_state,
            pinned_menu: gio::Menu::new(),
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
            is_collapsed: false,
        };
        let pinned_line = &model.pinned_line;
        let message_list = &model.messages.view;
        let search_list = &model.search_results.view;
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
        root.insert_action_group("msg", Some(&id_actions(MESSAGE_ACTIONS, emit.clone())));
        widgets
            .pinned_bar
            .insert_action_group("pinbar", Some(&plain_actions(PINNED_ACTIONS, emit)));
        add_context_menu(&widgets.pinned_bar, &model.pinned_menu);
        widgets.search_bar.connect_entry(&widgets.search_entry);
        clear_entry_on_close(&widgets.search_bar, &widgets.search_entry);

        model.search_results.selection_model.set_autoselect(false);
        model.search_results.selection_model.set_can_unselect(true);
        let result_sender = sender.clone();
        model
            .search_results
            .selection_model
            .connect_selected_notify(move |_| {
                result_sender.input(ChatViewMsg::SearchResultSelected)
            });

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
            ChatViewMsg::SetCollapsed(is_collapsed) => self.is_collapsed = is_collapsed,
            ChatViewMsg::Back => {
                let _ = sender.output(ChatViewOutput::Back);
            }
            ChatViewMsg::Td(update) => self.apply(*update, &sender),
            ChatViewMsg::ChatChanged(chat_id) if self.chat_id == Some(chat_id) => {
                self.refresh_header(&sender);
                self.refresh_receipts();
                self.composer.emit(ComposerMsg::ChatChanged);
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
            ChatViewMsg::Pin(message_id) => self.pin(message_id, true, &sender),
            ChatViewMsg::Unpin(message_id) => self.pin(message_id, false, &sender),
            ChatViewMsg::JumpToPinned => {
                if let Some(pinned) = &mut self.pinned {
                    let message_id = pinned.current().0;
                    pinned.index = next_pinned_index(pinned.index, pinned.messages.len());
                    self.jump_to(message_id, &sender);
                    self.sync_pinned();
                }
            }
            ChatViewMsg::JumpToPinnedAt(index) => {
                let Some(pinned) = &mut self.pinned else {
                    return;
                };
                if index >= pinned.messages.len() {
                    return;
                }

                pinned.index = index;
                let message_id = pinned.current().0;
                self.jump_to(message_id, &sender);
                self.sync_pinned();
            }
            ChatViewMsg::PinnedButton => match self.pinned.as_ref().map(|p| p.messages.len()) {
                Some(1) => self.request_unpin(root, &sender),
                Some(_) => self.show_pinned_list(&widgets.pinned_button, &sender),
                None => {}
            },
            ChatViewMsg::RequestUnpin => self.request_unpin(root, &sender),
            ChatViewMsg::RequestUnpinAll => {
                let sender = sender.clone();
                confirm(
                    root,
                    "Unpin All Messages?",
                    "All pinned messages will be unpinned for everyone in this chat",
                    "_Unpin",
                    move || sender.input(ChatViewMsg::ConfirmUnpinAll),
                );
            }
            ChatViewMsg::HidePinned => self.is_pinned_hidden = true,
            ChatViewMsg::ConfirmUnpin(message_id) => self.pin(message_id, false, &sender),
            ChatViewMsg::ConfirmUnpinAll => self.unpin_all(&sender),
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
            ChatViewMsg::ShowProfile => self.show_profile(root),
            ChatViewMsg::SetSearching(is_searching) => self.set_searching(is_searching),
            ChatViewMsg::Search(query) => self.search(query, &sender),
            ChatViewMsg::SearchResultSelected => self.open_search_result(&sender),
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
            ChatViewCmd::SearchResults { chat_id, messages } => {
                self.show_search_results(chat_id, &messages)
            }
            ChatViewCmd::ReplyLoaded {
                message_id,
                replied,
            } => self.set_reply(message_id, &replied),
            ChatViewCmd::Pinned { chat_id, messages } => {
                if self.chat_id == Some(chat_id) {
                    self.set_pinned(&messages);
                }
            }
            ChatViewCmd::ReloadPinned(chat_id) => {
                if self.chat_id == Some(chat_id) {
                    self.load_pinned(chat_id, &sender);
                }
            }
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
        self.refresh_header(sender);
        self.composer.emit(ComposerMsg::Open(chat_id));
        run(sender, async move {
            functions::open_chat(chat_id, td::client_id()).await
        });
        self.load_pinned(chat_id, sender);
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
        self.pinned = None;
        self.is_pinned_hidden = false;
        self.sync_pinned();
        self.set_searching(false);
        self.reset_history();
        self.title.clear();
        self.subtitle.clear();
        self.header_avatar = None;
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

    fn refresh_header(&mut self, sender: &ComponentSender<Self>) {
        let store = self.store.borrow();
        let Some(chat) = self.chat_id.and_then(|id| store.chats.get(&id)) else {
            return;
        };

        self.title = store.display_title(chat);
        self.subtitle = store
            .chat_activity(chat)
            .unwrap_or_else(|| store.chat_subtitle(chat));
        let chat_id = chat.id;
        let sender = sender.clone();
        self.header_avatar = td::chat_photo(chat).and_then(|file| {
            avatars::get(file, move || {
                sender.input(ChatViewMsg::ChatChanged(chat_id))
            })
        });
    }

    fn show_profile(&self, root: &adw::ToolbarView) {
        let store = self.store.borrow();
        let Some(chat) = self.chat_id.and_then(|id| store.chats.get(&id)) else {
            return;
        };

        chat_info::present(root, &store, chat, self.header_avatar.as_ref());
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
            kind if kind.is_visual() => media_viewer::present(root, &media),
            _ => self.media_action(message_id, root),
        }
    }

    /// The media's button: download, cancel the transfer, or open the finished file.
    fn media_action(&self, message_id: i64, root: &adw::ToolbarView) {
        let Some(media) = self.media_of(message_id) else {
            return;
        };

        let file = media::latest(&media.file);
        match media::media_state(&file) {
            MediaState::Download => media::download(&media.file),
            MediaState::Active => media::cancel(&media.file),
            MediaState::Open => match media.kind {
                MediaKind::Document => {
                    let window = root.root().and_downcast::<gtk::Window>();
                    media::open_with_default_app(window.as_ref(), &file.local.path);
                }
                MediaKind::Audio | MediaKind::VoiceNote => {
                    media::toggle_play(&file).iter().for_each(media::touch);
                }
                _ => media_viewer::present(root, &media),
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

    fn load_pinned(&self, chat_id: i64, sender: &ComponentSender<Self>) {
        sender.oneshot_command(async move {
            let result = functions::search_chat_messages(
                chat_id,
                None,
                String::new(),
                None,
                0,
                0,
                PINNED_LIMIT,
                Some(SearchMessagesFilter::Pinned),
                td::client_id(),
            )
            .await;
            let messages = match result {
                Ok(FoundChatMessages::FoundChatMessages(found)) => found.messages,
                Err(_) => Vec::new(),
            };
            ChatViewCmd::Pinned { chat_id, messages }
        });
    }

    /// Replaces the pinned list; the bar stays on the same message if it is still pinned.
    fn set_pinned(&mut self, messages: &[Message]) {
        let current_id = self.pinned.as_ref().map(|p| p.current().0);
        let entries: Vec<(i64, String)> = messages
            .iter()
            .map(|m| (m.id, td::snippet(&td::message_text(&m.content))))
            .collect();
        let index = current_id
            .and_then(|id| entries.iter().position(|(entry_id, _)| *entry_id == id))
            .unwrap_or_default();

        self.pinned = (!entries.is_empty()).then_some(Pinned {
            messages: entries,
            index,
        });
        self.sync_pinned();
    }

    fn can_pin_here(&self) -> bool {
        let store = self.store.borrow();
        self.chat_id
            .and_then(|id| store.chats.get(&id))
            .is_some_and(|chat| store.can_pin(chat))
    }

    fn is_pinned_bar_visible(&self) -> bool {
        self.pinned.is_some() && !self.is_pinned_hidden && self.page() == "chat"
    }

    fn pinned_button_icon(&self) -> &'static str {
        match self.pinned.as_ref().map(|p| p.messages.len()) {
            Some(count) if count > 1 => "view-list-symbolic",
            _ => "window-close-symbolic",
        }
    }

    fn pinned_button_label(&self) -> &'static str {
        match self.pinned.as_ref().map(|p| p.messages.len()) {
            Some(count) if count > 1 => "Pinned Messages",
            _ if self.can_pin_here() => "Unpin Message",
            _ => "Hide Pinned Message",
        }
    }

    /// Redraws the segment line and refills the bar's context menu. Only the bar's own
    /// changes call it, never scrolling.
    fn sync_pinned(&self) {
        let state = self.pinned.as_ref().map_or((0, 0), |p| {
            let count = p.messages.len();
            (count - 1 - p.index, count)
        });
        if self.pinned_line_state.replace(state) != state {
            self.pinned_line.queue_draw();
        }

        let Some(pinned) = &self.pinned else {
            fill_menu(&self.pinned_menu, &[]);
            return;
        };
        let (label, action) = match (self.can_pin_here(), pinned.messages.len() == 1) {
            (true, true) => ("Unpin Message", "pinbar.unpin"),
            (true, false) => ("Unpin All Messages", "pinbar.unpin-all"),
            (false, true) => ("Hide Pinned Message", "pinbar.hide"),
            (false, false) => ("Hide Pinned Messages", "pinbar.hide"),
        };
        let entry = MenuEntry {
            label,
            action,
            target: None,
            is_visible: true,
        };
        fill_menu(&self.pinned_menu, &[entry]);
    }

    /// Unpins the only pinned message after a confirmation, or hides the bar when the
    /// user may not unpin.
    fn request_unpin(&mut self, root: &adw::ToolbarView, sender: &ComponentSender<Self>) {
        let Some(message_id) = self.pinned.as_ref().map(|p| p.current().0) else {
            return;
        };
        if !self.can_pin_here() {
            self.is_pinned_hidden = true;
            return;
        }

        let sender = sender.clone();
        confirm(
            root,
            "Unpin Message?",
            "The message will be unpinned for everyone in this chat",
            "_Unpin",
            move || sender.input(ChatViewMsg::ConfirmUnpin(message_id)),
        );
    }

    fn unpin_all(&self, sender: &ComponentSender<Self>) {
        let Some(chat_id) = self.chat_id else {
            return;
        };

        sender.oneshot_command(async move {
            match functions::unpin_all_chat_messages(chat_id, td::client_id()).await {
                Ok(()) => ChatViewCmd::ReloadPinned(chat_id),
                Err(error) => ChatViewCmd::Failed(error.message),
            }
        });
    }

    /// A popover with every pinned message, built when it opens.
    fn show_pinned_list(&self, button: &gtk::Button, sender: &ComponentSender<Self>) {
        let Some(pinned) = &self.pinned else {
            return;
        };

        let count = pinned.messages.len();
        let list = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["navigation-sidebar"])
            .build();
        for (index, (_, text)) in pinned.messages.iter().enumerate() {
            let number = gtk::Label::builder()
                .label(format!("#{}", count - index))
                .css_classes(["accent", "numeric"])
                .build();
            let text = gtk::Label::builder()
                .label(text)
                .xalign(0.0)
                .hexpand(true)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .single_line_mode(true)
                .max_width_chars(36)
                .build();
            let row = gtk::Box::builder().spacing(12).build();
            row.append(&number);
            row.append(&text);
            list.append(&row);
        }

        let popover = gtk::Popover::new();
        let scrolled = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .max_content_height(PINNED_LIST_HEIGHT)
            .child(&list)
            .build();
        popover.set_child(Some(&scrolled));
        popover.set_parent(button);

        let row_sender = sender.clone();
        let weak_popover = popover.downgrade();
        list.connect_row_activated(move |_, row| {
            row_sender.input(ChatViewMsg::JumpToPinnedAt(
                usize::try_from(row.index()).unwrap_or_default(),
            ));
            if let Some(popover) = weak_popover.upgrade() {
                popover.popdown();
            }
        });
        popover.connect_closed(|popover| {
            let popover = popover.clone();
            glib::idle_add_local_once(move || popover.unparent());
        });
        popover.popup();
    }

    /// "Pinned Message", or "Pinned Message #2" when there are several.
    fn pinned_title(&self) -> String {
        let Some(pinned) = &self.pinned else {
            return String::new();
        };
        pinned_title(pinned.index, pinned.messages.len())
    }

    fn pin(&self, message_id: i64, is_pinned: bool, sender: &ComponentSender<Self>) {
        let Some(chat_id) = self.chat_id else {
            return;
        };

        run(sender, async move {
            let id = td::client_id();
            if is_pinned {
                return functions::pin_chat_message(chat_id, message_id, false, false, id).await;
            }
            functions::unpin_chat_message(chat_id, message_id, id).await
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
        forward_dialog::present(root, &self.store.borrow(), move |to_chat_id| {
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

    fn set_searching(&mut self, is_searching: bool) {
        self.is_searching = is_searching;
        if is_searching {
            return;
        }

        self.has_search_results = false;
        self.search_results.clear();
    }

    fn search(&mut self, query: String, sender: &ComponentSender<Self>) {
        let Some(chat_id) = self.chat_id else {
            return;
        };
        if query.trim().is_empty() {
            self.has_search_results = false;
            self.search_results.clear();
            return;
        }

        sender.oneshot_command(async move {
            let result = functions::search_chat_messages(
                chat_id,
                None,
                query,
                None,
                0,
                0,
                SEARCH_LIMIT,
                None,
                td::client_id(),
            )
            .await;
            match result {
                Ok(FoundChatMessages::FoundChatMessages(found)) => ChatViewCmd::SearchResults {
                    chat_id,
                    messages: found.messages,
                },
                Err(error) => ChatViewCmd::Failed(error.message),
            }
        });
    }

    fn show_search_results(&mut self, chat_id: i64, messages: &[Message]) {
        if self.chat_id != Some(chat_id) || !self.is_searching {
            return;
        }

        let store = self.store.borrow();
        let rows: Vec<SearchResultRow> = messages
            .iter()
            .map(|message| SearchResultRow {
                message_id: message.id,
                author: store.message_author(message),
                date: format!(
                    "{}, {}",
                    td::format_day(message.date),
                    td::format_time(message.date)
                ),
                text: td::snippet(&td::message_text(&message.content)),
            })
            .collect();
        drop(store);

        self.search_results.clear();
        self.search_results.extend_from_iter(rows);
        self.has_search_results = true;
    }

    /// Closes the search and jumps to the picked message.
    fn open_search_result(&mut self, sender: &ComponentSender<Self>) {
        let position = self.search_results.selection_model.selected();
        let Some(message_id) = self
            .search_results
            .get_visible(position)
            .map(|item| item.borrow().message_id)
        else {
            return;
        };

        self.set_searching(false);
        self.jump_to(message_id, sender);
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
                if self
                    .pinned
                    .as_ref()
                    .is_some_and(|p| p.messages.iter().any(|(id, _)| u.message_ids.contains(id)))
                {
                    self.load_pinned(u.chat_id, sender);
                }
            }
            Update::MessageIsPinned(u) if self.chat_id == Some(u.chat_id) => {
                self.update_row(u.message_id, |row| row.is_pinned = u.is_pinned);
                self.load_pinned(u.chat_id, sender);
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
            day: td::format_day(message.date),
            time: td::format_time(message.date),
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

/// Closing the search bar (button or Escape) also clears the query.
fn clear_entry_on_close(bar: &gtk::SearchBar, entry: &gtk::SearchEntry) {
    let entry = entry.clone();
    bar.connect_search_mode_enabled_notify(move |bar| {
        if !bar.is_search_mode() {
            entry.set_text("");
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

/// The next older pinned message; after the oldest, the newest again (list is newest first).
fn next_pinned_index(index: usize, count: usize) -> usize {
    if index + 1 >= count { 0 } else { index + 1 }
}

/// Like Unigram: "Pinned Message #1" is the oldest of several; the newest has no number.
fn pinned_title(index: usize, count: usize) -> String {
    if count <= 1 || index == 0 {
        return "Pinned Message".into();
    }
    format!("Pinned Message #{}", count - index)
}

/// Segments of the pinned bar's line as (top, height), oldest first. Up to three messages
/// fill the line; more get 12 px segments scrolled so the current one is centered. Callers
/// clip to the line's height.
fn pinned_segments(count: usize, current: usize) -> Vec<(f64, f64)> {
    if count == 0 {
        return Vec::new();
    }

    let line = f64::from(PINNED_LINE_HEIGHT);
    let gap = PINNED_SEGMENT_GAP;
    let (height, offset) = if count < 4 {
        ((line - (count - 1) as f64 * gap) / count as f64, 0.0)
    } else {
        let step = PINNED_SEGMENT_MAX + gap;
        let total = count as f64 * step - gap;
        let centered = (line - PINNED_SEGMENT_MAX) / 2.0 - current as f64 * step;
        (PINNED_SEGMENT_MAX, centered.clamp(line - total, 0.0))
    };

    (0..count)
        .map(|i| (offset + i as f64 * (height + gap), height))
        .collect()
}

fn draw_pinned_line(
    area: &gtk::DrawingArea,
    cr: &gtk::cairo::Context,
    width: i32,
    height: i32,
    (current, count): (usize, usize),
) {
    let color = area.color();
    cr.rectangle(0.0, 0.0, f64::from(width), f64::from(height));
    cr.clip();

    for (index, (top, segment)) in pinned_segments(count, current).into_iter().enumerate() {
        let alpha = if index == current { 1.0 } else { 0.3 };
        cr.set_source_rgba(
            f64::from(color.red()),
            f64::from(color.green()),
            f64::from(color.blue()),
            f64::from(color.alpha()) * alpha,
        );
        cr.rectangle(0.0, top, f64::from(width), segment);
        let _ = cr.fill();
    }
}

const PINNED_ACTIONS: &[PlainAction<ChatViewMsg>] = &[
    PlainAction {
        name: "unpin",
        msg: || ChatViewMsg::RequestUnpin,
    },
    PlainAction {
        name: "unpin-all",
        msg: || ChatViewMsg::RequestUnpinAll,
    },
    PlainAction {
        name: "hide",
        msg: || ChatViewMsg::HidePinned,
    },
];

/// Forwards one message; TDLib answers with `null` for a message it can't forward.
fn forward(
    from_chat_id: i64,
    message_id: i64,
    to_chat_id: i64,
    sender: &ComponentSender<ChatView>,
) {
    sender.oneshot_command(async move {
        let result = functions::forward_messages(
            to_chat_id,
            None,
            from_chat_id,
            vec![message_id],
            None,
            false,
            false,
            td::client_id(),
        )
        .await;

        match result {
            Ok(Messages::Messages(sent)) if sent.messages.iter().all(Option::is_some) => {
                ChatViewCmd::Notice("Message forwarded".into())
            }
            Ok(_) => ChatViewCmd::Failed("This message can't be forwarded".into()),
            Err(error) => ChatViewCmd::Failed(error.message),
        }
    });
}

fn mark_read(chat_id: i64, message_ids: Vec<i64>) {
    relm4::spawn(async move {
        let _ = functions::view_messages(chat_id, message_ids, None, true, td::client_id()).await;
    });
}

fn chat_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    menu.append(Some("Close Chat"), Some("win.close-chat"));
    menu
}

#[cfg(test)]
mod tests {
    use super::{
        Missing, middle_runs, next_pinned_index, pinned_segments, pinned_title, split_missing,
    };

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

    #[test]
    fn pinned_bar_cycles_to_older_messages_and_wraps() {
        assert_eq!(next_pinned_index(0, 3), 1);
        assert_eq!(next_pinned_index(2, 3), 0);
        assert_eq!(next_pinned_index(0, 1), 0);
    }

    #[test]
    fn pinned_numbers_count_from_the_oldest() {
        assert_eq!(pinned_title(0, 1), "Pinned Message");
        assert_eq!(pinned_title(0, 3), "Pinned Message");
        assert_eq!(pinned_title(1, 3), "Pinned Message #2");
        assert_eq!(pinned_title(2, 3), "Pinned Message #1");
    }

    #[test]
    fn pinned_line_fills_up_to_three_segments() {
        assert_eq!(pinned_segments(1, 0), vec![(0.0, 36.0)]);
        assert_eq!(pinned_segments(2, 0), vec![(0.0, 16.5), (19.5, 16.5)]);
        assert_eq!(
            pinned_segments(3, 1),
            vec![(0.0, 10.0), (13.0, 10.0), (26.0, 10.0)]
        );
        assert!(pinned_segments(0, 0).is_empty());
    }

    #[test]
    fn pinned_line_scrolls_to_the_current_segment() {
        let top_of = |count, current| pinned_segments(count, current)[current].0;

        assert_eq!(top_of(5, 0), 0.0);
        assert_eq!(top_of(5, 2), 12.0);
        // The last segment is clamped to the line's bottom edge.
        assert_eq!(top_of(5, 4), 24.0);
    }
}
