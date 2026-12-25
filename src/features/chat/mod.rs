use gettextrs::gettext;
use relm4::adw::prelude::*;
use relm4::gtk::gio;
use relm4::{
    Component, ComponentController, ComponentParts, ComponentSender, Controller, adw, gtk,
};
use tdlib_rs::enums::Update;
use tdlib_rs::functions;

use crate::components::chat_header::{Header, HeaderMsg, HeaderOutput};
use crate::components::composer::{Composer, ComposerMsg, ComposerOutput};
use crate::components::widgets::close_only_layout;
use crate::features::profile::{PANEL_WIDTH, Profile, ProfileMsg, ProfileOutput};
use crate::libs::tdlib;
use crate::modules::store::SharedStore;
use history::{HistoryMsg, HistoryOutput, MessageHistory};
use message_search::{ChatSearch, ChatSearchInit, ChatSearchMsg, ChatSearchOutput};
use pinned::{PinnedBar, PinnedMsg, PinnedOutput};
use selection::{SelectionBar, SelectionMsg, SelectionOutput, Summary};

pub mod history;
pub mod message_search;
pub mod pinned;
pub mod selection;
pub mod wallpaper;

/// Chat switch and page fade duration, within the 150–200 ms the design asks for.
const FADE_MS: u32 = 180;
/// On the chat overlay while the pinned card shows: the history and its day chip move below it.
const PINNED_SHOWN_CLASS: &str = "pinned-shown";
/// On the chat overlay while the search bar shows: the insets grow by its card.
const SEARCH_SHOWN_CLASS: &str = "search-shown";

pub struct ChatPage {
    store: SharedStore,
    chat_id: Option<i64>,
    /// The profile panel's split view, the root of this page.
    panel: adw::OverlaySplitView,
    profile: Controller<Profile>,
    header: Controller<Header>,
    search: Controller<ChatSearch>,
    history: Controller<MessageHistory>,
    /// The in-chat search bar is open.
    is_searching: bool,
    /// A query ran: the results page replaces the history.
    has_search_results: bool,
    composer: Controller<Composer>,
    pinned: Controller<PinnedBar>,
    selection: Controller<SelectionBar>,
    /// Escape leaves selection mode; disabled elsewhere, so Escape reaches the window.
    leave_selection: gio::SimpleAction,
}

#[derive(Debug)]
pub enum ChatPageMsg {
    Open(i64),
    Close,
    /// Log out: also drops the cached history.
    Reset,
    SetCollapsed(bool),
    Back,
    /// The header's profile button: shows or hides the panel, or the dialog when collapsed.
    ToggleProfile,
    Profile(ProfileOutput),
    Td(Box<Update>),
    /// Quitting: store the draft and finish a pending deletion, then answer with `DraftSaved`.
    FlushDraft,
    /// Title, status, typing or read state of a chat changed in the store.
    ChatChanged(i64),
    History(HistoryOutput),
    JumpTo(i64),
    Toast(String),
    SearchToggled(bool),
    SearchClosed,
    SearchHasResults(bool),
    SearchJump(i64),
    UndoDelete(i64),
    FinishDelete(i64),
    DraftSaved,
    Selection(SelectionOutput),
}

#[derive(Debug)]
pub enum ChatPageOutput {
    Toast(String),
    /// A message is hidden until its Undo toast ends.
    DeletePending(i64),
    /// The back button of the narrow layout.
    Back,
    /// The draft is stored (or there was none): TDLib can close.
    DraftSaved,
}

#[relm4::component(pub)]
impl Component for ChatPage {
    type Init = SharedStore;
    type Input = ChatPageMsg;
    type Output = ChatPageOutput;
    type CommandOutput = ();

    view! {
        // The profile panel is a sibling of the chat pane: the message list keeps its parent.
        adw::OverlaySplitView {
            set_sidebar_position: gtk::PackType::End,
            // Fixed width, like the chat list: resizing the window never re-lays out the panel.
            set_min_sidebar_width: PANEL_WIDTH,
            set_max_sidebar_width: PANEL_WIDTH,
            set_show_sidebar: false,
            // Unpinned, uncollapsing would open the panel on its own.
            set_pin_sidebar: true,
            set_sidebar: Some(model.profile.widget()),

            #[wrap(Some)]
            set_content = &adw::ToolbarView {
                // The composer floats on the chat background (flat bar, no separator line),
                // so the gap above it reads as space, not as a stripe.
                add_css_class: "chat-pane",
                // The wallpaper spans the whole pane: the composer floats on it too.
                add_css_class: "chat-wallpaper",
                set_bottom_bar_style: adw::ToolbarStyle::Flat,
                // The header cards float over the history, which scrolls under them.
                set_extend_content_to_top_edge: true,

                add_top_bar: model.header.widget(),
                add_top_bar: model.selection.widget(),
                add_top_bar: model.search.widget(),

                // The pinned bar floats over the history, inset from the edges.
                #[wrap(Some)]
                #[name = "content"]
                set_content = &gtk::Overlay {
                #[wrap(Some)]
                set_child = &gtk::Stack {
                    set_transition_type: gtk::StackTransitionType::Crossfade,
                    set_transition_duration: FADE_MS,

                    add_named[Some("empty")] = &adw::StatusPage {
                        set_icon_name: Some("ggram-compose-symbolic"),
                        set_title: &gettext("No Chat Selected"),
                        set_description: Some(&gettext("Select a chat to start messaging")),
                    },

                    add_named: (model.history.widget(), Some("chat")),
                    add_named: (&search_page, Some("search")),

                    // After the pages, so the names exist when first applied.
                    #[watch]
                    set_visible_child_name: model.page(),
                },

                add_overlay = &gtk::Box {
                    set_valign: gtk::Align::Start,
                    set_margin_start: 16,
                    set_margin_end: 16,
                    add_css_class: "pinned-slot",
                    #[watch]
                    set_visible: model.page() == "chat",
                    append: model.pinned.widget(),
                },
                },

                add_bottom_bar: model.composer.widget(),
            },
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

        let profile = Profile::builder()
            .launch(store.clone())
            .forward(sender.input_sender(), ChatPageMsg::Profile);

        let header =
            Header::builder()
                .launch(store.clone())
                .forward(sender.input_sender(), |output| match output {
                    HeaderOutput::Back => ChatPageMsg::Back,
                    HeaderOutput::Profile => ChatPageMsg::ToggleProfile,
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
        let history = MessageHistory::builder()
            .launch(store.clone())
            .forward(sender.input_sender(), ChatPageMsg::History);

        let selection = SelectionBar::builder()
            .launch(())
            .forward(sender.input_sender(), ChatPageMsg::Selection);
        let leave_selection = gio::SimpleAction::new("cancel", None);
        leave_selection.set_enabled(false);
        let input = sender.input_sender().clone();
        leave_selection.connect_activate(move |_, _| {
            input.emit(ChatPageMsg::Selection(SelectionOutput::Cancel));
        });

        let model = ChatPage {
            store,
            chat_id: None,
            panel: root.clone(),
            profile,
            header,
            search,
            history,
            is_searching: false,
            has_search_results: false,
            composer,
            pinned,
            selection,
            leave_selection: leave_selection.clone(),
        };
        let widgets = view_output!();
        model.search.widget().set_visible(false);
        let content = widgets.content.clone();
        mirror_visibility(model.pinned.widget(), &content, PINNED_SHOWN_CLASS);
        mirror_visibility(model.search.widget(), &content, SEARCH_SHOWN_CLASS);

        let actions = gio::SimpleActionGroup::new();
        actions.add_action(&leave_selection);
        root.insert_action_group("selection", Some(&actions));
        let escape = gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string("Escape"),
            Some(gtk::NamedAction::new("selection.cancel")),
        );
        let controller = gtk::ShortcutController::new();
        controller.add_shortcut(escape);
        root.add_controller(controller);

        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: ChatPageMsg, sender: ComponentSender<Self>, _root: &Self::Root) {
        match msg {
            ChatPageMsg::Open(chat_id) => self.open(chat_id),
            ChatPageMsg::Close => self.close(),
            ChatPageMsg::Reset => {
                self.close();
                self.history.emit(HistoryMsg::Reset);
            }
            ChatPageMsg::SetCollapsed(is_collapsed) => {
                self.header.emit(HeaderMsg::SetCollapsed(is_collapsed));
                // Three window buttons leave no room for the chat title in a narrow window.
                let layout = is_collapsed.then(close_only_layout).flatten();
                for bar in [self.header.widget(), self.selection.widget()] {
                    bar.set_decoration_layout(layout.as_deref());
                }
            }
            ChatPageMsg::Back => {
                let _ = sender.output(ChatPageOutput::Back);
            }
            ChatPageMsg::Td(update) => self.history.emit(HistoryMsg::Td(update)),
            ChatPageMsg::ChatChanged(chat_id) if self.chat_id == Some(chat_id) => {
                self.header.emit(HeaderMsg::ChatChanged);
                self.profile.emit(ProfileMsg::ChatChanged);
                self.history.emit(HistoryMsg::ChatChanged);
                self.composer.emit(ComposerMsg::ChatChanged);
                self.pinned.emit(PinnedMsg::ChatChanged);
            }
            ChatPageMsg::ChatChanged(_) => {}
            ChatPageMsg::History(output) => self.on_history(output, &sender),
            ChatPageMsg::ToggleProfile => self.toggle_profile(),
            ChatPageMsg::Profile(output) => self.on_profile(output, &sender),
            ChatPageMsg::JumpTo(message_id) => self.history.emit(HistoryMsg::JumpTo(message_id)),
            ChatPageMsg::FlushDraft => {
                self.history.emit(HistoryMsg::FlushDelete);
                self.composer.emit(ComposerMsg::FlushDraft);
            }
            ChatPageMsg::Toast(text) => {
                let _ = sender.output(ChatPageOutput::Toast(text));
            }
            ChatPageMsg::DraftSaved => {
                let _ = sender.output(ChatPageOutput::DraftSaved);
            }
            ChatPageMsg::UndoDelete(message_id) => {
                self.history.emit(HistoryMsg::UndoDelete(message_id));
            }
            ChatPageMsg::FinishDelete(message_id) => {
                self.history.emit(HistoryMsg::FinishDelete(message_id));
            }
            ChatPageMsg::SearchToggled(is_searching) => {
                self.is_searching = is_searching;
                self.search.widget().set_visible(is_searching);
                self.search.emit(ChatSearchMsg::Activate(is_searching));
            }
            ChatPageMsg::SearchClosed => self.end_search(),
            ChatPageMsg::SearchHasResults(has_results) => self.has_search_results = has_results,
            ChatPageMsg::SearchJump(message_id) => {
                self.end_search();
                self.history.emit(HistoryMsg::JumpTo(message_id));
            }
            ChatPageMsg::Selection(output) => self.history.emit(match output {
                SelectionOutput::Cancel => HistoryMsg::CancelSelection,
                SelectionOutput::Forward => HistoryMsg::ForwardSelected,
                SelectionOutput::Copy => HistoryMsg::CopySelected,
                SelectionOutput::Delete => HistoryMsg::DeleteSelected,
            }),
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

    fn open(&mut self, chat_id: i64) {
        if self.chat_id == Some(chat_id) {
            return;
        }

        self.close();

        if !self.store.borrow().chats.contains_key(&chat_id) {
            return;
        }

        self.chat_id = Some(chat_id);
        self.profile.emit(ProfileMsg::Open(chat_id));
        self.header.emit(HeaderMsg::Open(chat_id));
        self.search.emit(ChatSearchMsg::Open(chat_id));
        self.composer.emit(ComposerMsg::Open(chat_id));
        tdlib::fire(functions::open_chat(chat_id, tdlib::client_id()));
        self.pinned.emit(PinnedMsg::Open(chat_id));
        self.history.emit(HistoryMsg::Open(chat_id));
    }

    fn close(&mut self) {
        let Some(chat_id) = self.chat_id.take() else {
            return;
        };

        self.composer.emit(ComposerMsg::Close);
        self.profile.emit(ProfileMsg::Close);
        self.panel.set_show_sidebar(false);
        tdlib::fire(functions::close_chat(chat_id, tdlib::client_id()));
        self.pinned.emit(PinnedMsg::Close);
        self.end_search();
        self.history.emit(HistoryMsg::Close);
        self.header.emit(HeaderMsg::Close);
    }

    fn on_history(&self, output: HistoryOutput, sender: &ComponentSender<Self>) {
        match output {
            HistoryOutput::Toast(text) => {
                let _ = sender.output(ChatPageOutput::Toast(text));
            }
            HistoryOutput::DeletePending(message_id) => {
                let _ = sender.output(ChatPageOutput::DeletePending(message_id));
            }
            HistoryOutput::Reply {
                message_id,
                author,
                summary,
            } => self.composer.emit(ComposerMsg::Reply {
                message_id,
                author,
                summary,
            }),
            HistoryOutput::Edit {
                message_id,
                plain,
                formatted,
            } => self.composer.emit(ComposerMsg::Edit {
                message_id,
                plain,
                formatted,
            }),
            HistoryOutput::Pin(message_id) => self.pinned.emit(PinnedMsg::Pin(message_id)),
            HistoryOutput::Unpin(message_id) => self.pinned.emit(PinnedMsg::Unpin(message_id)),
            HistoryOutput::PinChanged => self.pinned.emit(PinnedMsg::PinChanged),
            HistoryOutput::PinnedDeleted(ids) => self.pinned.emit(PinnedMsg::Deleted(ids)),
            HistoryOutput::Selection(summary) => self.show_selection(summary),
        }
    }

    /// The dialog replaces the panel where the panel is collapsed (narrow windows).
    fn toggle_profile(&self) {
        if self.panel.is_collapsed() {
            self.header.emit(HeaderMsg::ShowProfile);
        } else {
            self.panel.set_show_sidebar(!self.panel.shows_sidebar());
        }
    }

    fn on_profile(&self, output: ProfileOutput, sender: &ComponentSender<Self>) {
        match output {
            ProfileOutput::Message => {
                self.panel.set_show_sidebar(false);
                self.composer.emit(ComposerMsg::Focus);
            }
            ProfileOutput::Search => self.header.emit(HeaderMsg::SetSearching(true)),
            ProfileOutput::Hide => self.panel.set_show_sidebar(false),
            ProfileOutput::Toast(text) => {
                let _ = sender.output(ChatPageOutput::Toast(text));
            }
        }
    }

    fn show_selection(&self, summary: Option<Summary>) {
        self.selection.emit(SelectionMsg::Set(summary));
        self.header.emit(HeaderMsg::SetSelecting(summary.is_some()));
        self.leave_selection.set_enabled(summary.is_some());
    }

    fn end_search(&mut self) {
        self.is_searching = false;
        self.has_search_results = false;
        // Hidden, not just collapsed: the top-bar box adds its 6 px spacing before any
        // visible child, so a closed search bar made the header 53 px instead of 47.
        self.search.widget().set_visible(false);
        self.search.emit(ChatSearchMsg::Activate(false));
        self.header.emit(HeaderMsg::SetSearching(false));
    }
}

fn mirror_visibility(widget: &impl IsA<gtk::Widget>, target: &gtk::Overlay, class: &'static str) {
    let target = target.clone();
    widget.connect_visible_notify(move |widget| {
        if widget.is_visible() {
            target.add_css_class(class);
        } else {
            target.remove_css_class(class);
        }
    });
}
