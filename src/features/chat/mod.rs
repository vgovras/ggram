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
use crate::libs::tdlib;
use crate::libs::widgets::{confirm, id_actions};
use crate::modules::message_body;
use crate::modules::store;
use crate::modules::store::SharedStore;
use history::menu::MESSAGE_ACTIONS;

pub mod composer;
pub mod header;
pub mod history;
pub mod message_search;
pub mod pinned;

/// A chat TDLib answers from its database at once never flashes the spinner.
const SPINNER_DELAY: Duration = Duration::from_millis(300);
/// Chat switch and page fade duration, within the 150–200 ms the design asks for.
const FADE_MS: u32 = 180;

pub struct ChatPage {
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
pub enum ChatPageMsg {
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
pub enum ChatPageOutput {
    Toast(String),
    /// The back button of the narrow layout.
    Back,
    /// The draft is stored (or there was none): TDLib can close.
    DraftSaved,
}

#[derive(Debug)]
pub enum ChatPageCmd {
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
impl Component for ChatPage {
    type Init = SharedStore;
    type Input = ChatPageMsg;
    type Output = ChatPageOutput;
    type CommandOutput = ChatPageCmd;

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
                            connect_clicked => ChatPageMsg::ScrollToBottom,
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
                    ComposerOutput::Toast(text) => ChatPageMsg::Toast(text),
                    ComposerOutput::DraftSaved => ChatPageMsg::DraftSaved,
                });

        let pinned =
            PinnedBar::builder()
                .launch(store.clone())
                .forward(sender.input_sender(), |output| match output {
                    PinnedOutput::JumpTo(message_id) => ChatPageMsg::JumpTo(message_id),
                    PinnedOutput::Toast(text) => ChatPageMsg::Toast(text),
                });

        let header =
            Header::builder()
                .launch(store.clone())
                .forward(sender.input_sender(), |output| match output {
                    HeaderOutput::Back => ChatPageMsg::Back,
                    HeaderOutput::SearchToggled(is_searching) => {
                        ChatPageMsg::SearchToggled(is_searching)
                    }
                });
        let search_page = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let search = ChatSearch::builder()
            .launch(ChatSearchInit {
                store: store.clone(),
                results_page: search_page.clone(),
            })
            .forward(sender.input_sender(), |output| match output {
                ChatSearchOutput::JumpTo(message_id) => ChatPageMsg::SearchJump(message_id),
                ChatSearchOutput::Closed => ChatPageMsg::SearchClosed,
                ChatSearchOutput::HasResults(has_results) => {
                    ChatPageMsg::SearchHasResults(has_results)
                }
                ChatSearchOutput::Toast(text) => ChatPageMsg::Toast(text),
            });

        let model = ChatPage {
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
            .connect_value_changed(move |_| scroll_sender.input(ChatPageMsg::Scrolled));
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
        msg: ChatPageMsg,
        sender: ComponentSender<Self>,
        root: &Self::Root,
    ) {
        // Store changes arrive for every chat; only the open one needs a re-render.
        if let ChatPageMsg::ChatChanged(chat_id) = msg
            && self.chat_id != Some(chat_id)
        {
            return;
        }
        // Fires for every scrolled pixel: re-render only when the view state changes.
        if let ChatPageMsg::Scrolled = msg {
            if self.on_scroll(&sender) {
                self.update_view(widgets, sender);
            }
            return;
        }

        match msg {
            ChatPageMsg::Open(chat_id) => self.open(chat_id, &sender),
            ChatPageMsg::Close => self.close(),
            ChatPageMsg::SetCollapsed(is_collapsed) => {
                self.header.emit(HeaderMsg::SetCollapsed(is_collapsed));
            }
            ChatPageMsg::Back => {
                let _ = sender.output(ChatPageOutput::Back);
            }
            ChatPageMsg::Td(update) => self.apply(*update, &sender),
            ChatPageMsg::ChatChanged(chat_id) if self.chat_id == Some(chat_id) => {
                self.header.emit(HeaderMsg::ChatChanged);
                self.refresh_receipts();
                self.composer.emit(ComposerMsg::ChatChanged);
                self.pinned.emit(PinnedMsg::ChatChanged);
            }
            ChatPageMsg::ChatChanged(_) | ChatPageMsg::Scrolled => {}
            ChatPageMsg::SpinnerDue(generation) => {
                self.shows_spinner =
                    generation == self.generation && self.is_loading && self.messages.is_empty();
            }
            ChatPageMsg::FlushDraft => self.composer.emit(ComposerMsg::FlushDraft),
            ChatPageMsg::Toast(text) => {
                let _ = sender.output(ChatPageOutput::Toast(text));
            }
            ChatPageMsg::DraftSaved => {
                let _ = sender.output(ChatPageOutput::DraftSaved);
            }
            ChatPageMsg::Forward(message_id) => self.pick_forward_target(message_id, root, &sender),
            ChatPageMsg::ForwardTo {
                from_chat_id,
                message_id,
                to_chat_id,
            } => forward(from_chat_id, message_id, to_chat_id, &sender),
            ChatPageMsg::OpenMedia(message_id) => self.open_media(message_id, root),
            ChatPageMsg::MediaAction(message_id) => self.media_action(message_id, root),
            ChatPageMsg::Pin(message_id) => self.pinned.emit(PinnedMsg::Pin(message_id)),
            ChatPageMsg::Unpin(message_id) => self.pinned.emit(PinnedMsg::Unpin(message_id)),
            ChatPageMsg::JumpTo(message_id) => self.jump_to(message_id, &sender),
            ChatPageMsg::ScrollToBottom => self.jump_to_latest(&sender),
            ChatPageMsg::Reply(message_id) => self.start_reply(message_id),
            ChatPageMsg::Edit(message_id) => self.start_edit(message_id),
            ChatPageMsg::Copy(message_id) => self.copy(message_id, root, &sender),
            ChatPageMsg::Delete(message_id) => {
                let sender = sender.clone();
                confirm(
                    root,
                    "Delete Message?",
                    "The message will be deleted for everyone in this chat",
                    "_Delete",
                    move || sender.input(ChatPageMsg::ConfirmDelete(message_id)),
                );
            }
            ChatPageMsg::ConfirmDelete(message_id) => self.delete(message_id, &sender),
            ChatPageMsg::SearchToggled(is_searching) => {
                self.is_searching = is_searching;
                self.search.emit(ChatSearchMsg::Activate(is_searching));
            }
            ChatPageMsg::SearchClosed => self.end_search(),
            ChatPageMsg::SearchHasResults(has_results) => self.has_search_results = has_results,
            ChatPageMsg::SearchJump(message_id) => {
                self.end_search();
                self.jump_to(message_id, &sender);
            }
        }

        self.update_view(widgets, sender);
    }

    fn update_cmd(&mut self, cmd: ChatPageCmd, sender: ComponentSender<Self>, _root: &Self::Root) {
        match cmd {
            ChatPageCmd::History { chat_id, messages } => {
                self.prepend_history(chat_id, messages, &sender)
            }
            ChatPageCmd::Newer { chat_id, messages } => {
                self.append_newer(chat_id, messages, &sender)
            }
            ChatPageCmd::LocalHistory {
                chat_id,
                generation,
                messages,
            } => self.show_local_history(chat_id, generation, messages, &sender),
            ChatPageCmd::SyncHistory {
                chat_id,
                generation,
                messages,
            } => self.merge_history(chat_id, generation, messages, &sender),
            ChatPageCmd::Around {
                chat_id,
                generation,
                target_id,
                messages,
            } => self.show_around(chat_id, generation, target_id, messages, &sender),
            ChatPageCmd::LocalAround {
                chat_id,
                generation,
                target_id,
                messages,
            } => self.show_local_around(chat_id, generation, target_id, messages, &sender),
            ChatPageCmd::SyncAround {
                chat_id,
                generation,
                messages,
            } => self.merge_around(chat_id, generation, messages, &sender),
            ChatPageCmd::ReplyLoaded {
                message_id,
                replied,
            } => self.set_reply(message_id, &replied),
            ChatPageCmd::Notice(text) => {
                let _ = sender.output(ChatPageOutput::Toast(text));
            }
            ChatPageCmd::Failed(error) => {
                self.is_loading = false;
                let _ = sender.output(ChatPageOutput::Toast(error));
            }
            ChatPageCmd::Done => {}
        }
    }
}

impl ChatPage {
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
            functions::open_chat(chat_id, tdlib::client_id()).await
        });
        self.pinned.emit(PinnedMsg::Open(chat_id));
        self.generation += 1;
        self.open_history(chat_id, sender);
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
            sender.input(ChatPageMsg::ForwardTo {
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
        let _ = sender.output(ChatPageOutput::Toast("Message copied".into()));
    }

    fn delete(&self, message_id: i64, sender: &ComponentSender<Self>) {
        let Some(chat_id) = self.chat_id else {
            return;
        };

        run(sender, async move {
            functions::delete_messages(chat_id, vec![message_id], true, tdlib::client_id()).await
        });
    }

    fn end_search(&mut self) {
        self.is_searching = false;
        self.has_search_results = false;
        self.search.emit(ChatSearchMsg::Activate(false));
        self.header.emit(HeaderMsg::SetSearching(false));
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
    sender: &ComponentSender<ChatPage>,
    request: impl Future<Output = Result<T, tdlib_rs::types::Error>> + Send + 'static,
) {
    sender.oneshot_command(async move {
        match request.await {
            Ok(_) => ChatPageCmd::Done,
            Err(error) => ChatPageCmd::Failed(error.message),
        }
    });
}

fn forward(
    from_chat_id: i64,
    message_id: i64,
    to_chat_id: i64,
    sender: &ComponentSender<ChatPage>,
) {
    sender.oneshot_command(async move {
        match forward::request::forward_message(from_chat_id, message_id, to_chat_id).await {
            Ok(()) => ChatPageCmd::Notice("Message forwarded".into()),
            Err(error) => ChatPageCmd::Failed(error.to_string()),
        }
    });
}
