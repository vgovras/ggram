//! Sidebar with the live chat list (Unigram's `ChatListViewModel`).

use std::cell::Cell;
use std::cmp::Ordering;
use std::collections::HashSet;
use std::future::Future;
use std::rc::Rc;
use std::time::Duration;

use relm4::adw::prelude::*;
use relm4::gtk::{gio, glib};
use relm4::typed_view::list::{RelmListItem, TypedListView};
use relm4::{ComponentParts, ComponentSender, SimpleComponent, adw, gtk};
use tdlib_rs::enums::ChatList as TdChatList;
use tdlib_rs::functions;
use tdlib_rs::types::{Error, File};

use crate::badges::{self, IdentityBadge};
use crate::global_search::{self, Entries, Found};
use crate::message_row::add_context_menu;
use crate::td::{self, SharedStore};
use crate::td::{Identity, Special};

/// Chats requested per `load_chats` call when scrolling to the end of the list.
const CHATS_PAGE_SIZE: i32 = 50;

/// Results requested per search call.
const SEARCH_LIMIT: i32 = 50;

pub struct ChatRow {
    id: i64,
    order: i64,
    title: String,
    /// Small chat photo, downloaded when the row is first shown.
    photo: Option<File>,
    is_online: bool,
    /// "You" or a group member's first name, or "Draft", highlighted before the preview.
    preview_author: Option<String>,
    /// Last message text, or "typing…" while someone is, or the draft.
    preview: String,
    is_typing: bool,
    is_draft: bool,
    /// Delivery mark and time of the last message: "✓✓ 14:05".
    date: String,
    unread_count: i32,
    /// Muted chats get a grey unread badge.
    is_muted: bool,
    /// Pinned to the top of the shown list.
    is_pinned: bool,
    is_archived: bool,
    /// Marked as unread by hand: a dot instead of a count.
    is_marked_unread: bool,
    special: Option<Special>,
    identity: Option<Identity>,
    has_mention: bool,
    has_reaction: bool,
}

impl ChatRow {
    fn has_unread(&self) -> bool {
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
    /// Highest TDLib order first, the same order Telegram shows.
    fn cmp(&self, other: &Self) -> Ordering {
        other.order.cmp(&self.order)
    }
}

pub struct ChatRowWidgets {
    avatar: adw::Avatar,
    avatar_file: Rc<Cell<i32>>,
    online: gtk::Box,
    title: gtk::Label,
    identity: IdentityBadge,
    mute: gtk::Image,
    date: gtk::Label,
    preview_author: gtk::Label,
    preview: gtk::Label,
    pin: gtk::Image,
    badge: gtk::Label,
    mention: gtk::Label,
    reaction: gtk::Image,
    /// Context menu items; refilled for each bound chat.
    menu: gio::Menu,
}

impl RelmListItem for ChatRow {
    type Root = gtk::Box;
    type Widgets = ChatRowWidgets;

    fn setup(_item: &gtk::ListItem) -> (gtk::Box, ChatRowWidgets) {
        let identity = IdentityBadge::new();
        let identity_root = &identity.root;
        relm4::view! {
            root = gtk::Box {
                set_spacing: 12,

                gtk::Overlay {
                    #[name = "avatar"]
                    adw::Avatar {
                        set_size: 48,
                        set_show_initials: true,
                    },

                    #[name = "online"]
                    add_overlay = &gtk::Box {
                        add_css_class: "online-dot",
                        set_halign: gtk::Align::End,
                        set_valign: gtk::Align::End,
                    },
                },

                gtk::Box {
                    set_orientation: gtk::Orientation::Vertical,
                    set_valign: gtk::Align::Center,
                    set_spacing: 4,
                    set_hexpand: true,

                    gtk::Box {
                        set_spacing: 8,

                        #[name = "title"]
                        gtk::Label {
                            add_css_class: "heading",
                            set_xalign: 0.0,
                            set_hexpand: true,
                            set_ellipsize: gtk::pango::EllipsizeMode::End,
                        },

                        #[local_ref]
                        identity_root -> gtk::Box {},

                        #[name = "mute"]
                        gtk::Image {
                            set_icon_name: Some("audio-volume-muted-symbolic"),
                            set_pixel_size: 16,
                            add_css_class: "dim-label",
                        },

                        #[name = "date"]
                        gtk::Label {
                            add_css_class: "caption",
                            add_css_class: "dim-label",
                            add_css_class: "numeric",
                        },
                    },

                    gtk::Box {
                        set_spacing: 4,

                        #[name = "preview_author"]
                        gtk::Label {
                            add_css_class: "accent",
                            set_ellipsize: gtk::pango::EllipsizeMode::End,
                            set_max_width_chars: 16,
                        },

                        #[name = "preview"]
                        gtk::Label {
                            add_css_class: "dim-label",
                            set_xalign: 0.0,
                            set_hexpand: true,
                            set_ellipsize: gtk::pango::EllipsizeMode::End,
                            set_single_line_mode: true,
                        },

                        #[name = "pin"]
                        gtk::Image {
                            set_icon_name: Some("view-pin-symbolic"),
                            set_pixel_size: 16,
                            add_css_class: "dim-label",
                        },

                        #[name = "mention"]
                        gtk::Label {
                            set_label: "@",
                            add_css_class: "unread-badge",
                            add_css_class: "mention",
                            set_valign: gtk::Align::Center,
                            set_margin_start: 4,
                        },

                        #[name = "reaction"]
                        gtk::Image {
                            set_icon_name: Some("emote-love-symbolic"),
                            add_css_class: "unread-badge",
                            add_css_class: "reaction",
                            set_valign: gtk::Align::Center,
                            set_margin_start: 4,
                        },

                        #[name = "badge"]
                        gtk::Label {
                            add_css_class: "unread-badge",
                            add_css_class: "numeric",
                            set_valign: gtk::Align::Center,
                            set_margin_start: 4,
                        },
                    },
                },
            }
        }

        let menu = gio::Menu::new();
        add_context_menu(&root, &menu);

        (
            root,
            ChatRowWidgets {
                avatar,
                avatar_file: Rc::default(),
                online,
                title,
                identity,
                mute,
                date,
                preview_author,
                preview,
                pin,
                badge,
                mention,
                reaction,
                menu,
            },
        )
    }

    fn bind(&mut self, widgets: &mut ChatRowWidgets, _root: &mut gtk::Box) {
        badges::bind_avatar(
            &widgets.avatar,
            &widgets.avatar_file,
            &self.title,
            self.photo.as_ref(),
            self.special,
        );
        widgets.identity.set(self.identity);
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
        widgets.online.set_visible(self.is_online);
        widgets.title.set_label(&self.title);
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
        widgets.preview.set_label(&self.preview);
        widgets.preview.set_css_classes(if self.is_typing {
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
        fill_chat_menu(&widgets.menu, self);
    }
}

fn fill_chat_menu(menu: &gio::Menu, row: &ChatRow) {
    let id = row.id.to_variant();
    let items = [
        (if row.is_pinned { "Unpin" } else { "Pin" }, "chat.pin"),
        (if row.is_muted { "Unmute" } else { "Mute" }, "chat.mute"),
        (
            if row.has_unread() {
                "Mark as Read"
            } else {
                "Mark as Unread"
            },
            "chat.read",
        ),
        (
            if row.is_archived {
                "Unarchive"
            } else {
                "Archive"
            },
            "chat.archive",
        ),
    ];

    menu.remove_all();
    for (label, action) in items {
        let item = gio::MenuItem::new(Some(label), None);
        item.set_action_and_target_value(Some(action), Some(&id));
        menu.append_item(&item);
    }
}

pub struct ChatList {
    store: SharedStore,
    list: TypedListView<ChatRow, gtk::SingleSelection>,
    /// Trimmed search text; non-empty shows the results page.
    query: String,
    /// Bumped on every keystroke and on `Clear`; answers for an older id are dropped.
    search_id: u64,
    /// Search requests still in flight.
    pending_searches: u8,
    found_local: Vec<i64>,
    found_server: Vec<i64>,
    found_public: Vec<i64>,
    found_contacts: Vec<i64>,
    results: gtk::ListBox,
    entries: Entries,
    open_chat_id: Option<i64>,
    is_searching: bool,
    connection: Option<&'static str>,
    /// Chat to open once the list has loaded: the last one, or the first if `None`.
    restore: Option<Option<i64>>,
    is_loading_chats: bool,
    /// TDLib answered 404: every chat of the main list is loaded.
    has_all_chats: bool,
    /// Chats changed since the last flush. TDLib sends bursts (hundreds of updates at
    /// startup or when a chat opens); each row is rebuilt and re-sorted once per burst.
    dirty: HashSet<i64>,
    is_flush_scheduled: bool,
    /// The "Archived Chats" menu item is checked: the list shows the archive.
    showing_archive: bool,
}

#[derive(Debug)]
pub enum ChatListMsg {
    Changed(i64),
    /// Rebuild the rows marked dirty since the last flush.
    Flush,
    /// Open this chat (or the first one) as soon as it's in the list.
    Restore(Option<i64>),
    /// `load_chats` finished: restore now, falling back to the first chat.
    Loaded,
    /// Scrolled to the end: load the next page of chats.
    LoadMore,
    MoreLoaded {
        /// The list the request was for; the view may have switched since.
        list: TdChatList,
        has_all_chats: bool,
    },
    /// Select and open a chat, e.g. from a notification.
    Show(i64),
    Clear,
    SelectionChanged,
    Unselect,
    Select(SelectDirection),
    SetSearching(bool),
    Search(String),
    /// The debounce of search `id` elapsed: send the requests.
    RunSearch(u64),
    SearchFound {
        id: u64,
        kind: SearchKind,
        ids: Vec<i64>,
    },
    /// A result row was activated.
    OpenResult(usize),
    /// Open a chat found by search; it may not be in the list.
    OpenChat(i64),
    Connection(Option<&'static str>),
    ShowArchive(bool),
    Pin(i64),
    Mute(i64),
    MarkRead(i64),
    Archive(i64),
    /// A chat action failed.
    Failed(String),
}

#[derive(Debug)]
pub enum SearchKind {
    Local,
    Server,
    Public,
    Contacts,
}

#[derive(Debug)]
pub enum SelectDirection {
    Next,
    Previous,
}

#[derive(Debug)]
pub enum ChatListOutput {
    Open(i64),
    /// Opened automatically at startup, without leaving the list on narrow windows.
    Restore(i64),
    Toast(String),
}

#[relm4::component(pub)]
impl SimpleComponent for ChatList {
    type Init = SharedStore;
    type Input = ChatListMsg;
    type Output = ChatListOutput;

    view! {
        adw::ToolbarView {
            add_top_bar = &adw::HeaderBar {
                #[wrap(Some)]
                set_title_widget = &adw::WindowTitle::new("Chats", "") {
                    #[watch]
                    set_title: if model.showing_archive { "Archived Chats" } else { "Chats" },
                },

                pack_start = &gtk::Button {
                    set_icon_name: "document-edit-symbolic",
                    set_tooltip_text: Some("New Message"),
                    update_property: &[gtk::accessible::Property::Label("New Message")],
                    set_sensitive: false,
                },

                pack_end = &gtk::MenuButton {
                    set_icon_name: "open-menu-symbolic",
                    set_tooltip_text: Some("Main Menu"),
                    update_property: &[gtk::accessible::Property::Label("Main Menu")],
                    set_primary: true,
                    set_menu_model: Some(&primary_menu()),
                },

                pack_end = &gtk::ToggleButton {
                    set_icon_name: "system-search-symbolic",
                    set_tooltip_text: Some("Search"),
                    update_property: &[gtk::accessible::Property::Label("Search")],
                    #[watch]
                    set_active: model.is_searching,
                    connect_toggled[sender] => move |button| {
                        sender.input(ChatListMsg::SetSearching(button.is_active()));
                    },
                },
            },

            add_top_bar = &adw::Banner {
                #[watch]
                set_title: model.connection.unwrap_or_default(),
                #[watch]
                set_revealed: model.connection.is_some(),
            },

            #[name = "search_bar"]
            add_top_bar = &gtk::SearchBar {
                #[watch]
                set_search_mode: model.is_searching,
                connect_search_mode_enabled_notify[sender] => move |bar| {
                    sender.input(ChatListMsg::SetSearching(bar.is_search_mode()));
                },

                #[wrap(Some)]
                #[name = "search_entry"]
                set_child = &gtk::SearchEntry {
                    set_placeholder_text: Some("Search chats"),
                    set_hexpand: true,
                    connect_search_changed[sender] => move |entry| {
                        sender.input(ChatListMsg::Search(entry.text().into()));
                    },
                    connect_activate[results] => move |_| {
                        if let Some(row) = results.row_at_index(0) {
                            row.activate();
                        }
                    },
                },
            },

            #[wrap(Some)]
            set_content = &gtk::Overlay {
                // No transition: opacity animations on large widgets drop frames.
                gtk::Stack {
                    set_transition_type: gtk::StackTransitionType::None,

                    add_named[Some("chats")] = &gtk::ScrolledWindow {
                        set_hscrollbar_policy: gtk::PolicyType::Never,
                        connect_edge_reached[sender] => move |_, edge| {
                            if edge == gtk::PositionType::Bottom {
                                sender.input(ChatListMsg::LoadMore);
                            }
                        },

                        #[local_ref]
                        list_view -> gtk::ListView {
                            add_css_class: "navigation-sidebar",
                            add_css_class: "chat-list",
                        },
                    },

                    add_named[Some("results")] = &gtk::ScrolledWindow {
                        set_hscrollbar_policy: gtk::PolicyType::Never,

                        #[local_ref]
                        results -> gtk::ListBox {
                            add_css_class: "navigation-sidebar",
                            set_selection_mode: gtk::SelectionMode::Single,
                            connect_row_activated[sender] => move |_, row| {
                                if let Ok(index) = usize::try_from(row.index()) {
                                    sender.input(ChatListMsg::OpenResult(index));
                                }
                            },
                        },
                    },

                    #[watch]
                    set_visible_child_name: if model.query.is_empty() { "chats" } else { "results" },
                },

                add_overlay = &adw::StatusPage {
                    set_icon_name: Some("system-search-symbolic"),
                    set_title: "No Results Found",
                    set_description: Some("Try a different search"),
                    add_css_class: "compact",
                    #[watch]
                    set_visible: model.is_search_empty(),
                },

                add_overlay = &adw::Spinner {
                    #[watch]
                    set_visible: model.is_spinning(),
                },
            },
        }
    }

    fn init(
        store: SharedStore,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let list = TypedListView::<ChatRow, gtk::SingleSelection>::with_sorting();
        let results = gtk::ListBox::new();
        let entries = Entries::default();
        global_search::set_headers(&results, &entries);
        list.selection_model.set_autoselect(false);
        list.selection_model.set_can_unselect(true);
        list.selection_model
            .set_selected(gtk::INVALID_LIST_POSITION);
        let selection_sender = sender.clone();
        list.selection_model.connect_selected_notify(move |_| {
            selection_sender.input(ChatListMsg::SelectionChanged)
        });

        let model = ChatList {
            store,
            list,
            query: String::new(),
            search_id: 0,
            pending_searches: 0,
            found_local: Vec::new(),
            found_server: Vec::new(),
            found_public: Vec::new(),
            found_contacts: Vec::new(),
            results: results.clone(),
            entries,
            open_chat_id: None,
            is_searching: false,
            connection: None,
            restore: None,
            is_loading_chats: false,
            has_all_chats: false,
            dirty: HashSet::new(),
            is_flush_scheduled: false,
            showing_archive: false,
        };
        let list_view = &model.list.view;
        let widgets = view_output!();
        // Down in the entry moves into the results.
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key != gtk::gdk::Key::Down {
                return glib::Propagation::Proceed;
            }
            match results.row_at_index(0) {
                Some(row) => {
                    row.grab_focus();
                    glib::Propagation::Stop
                }
                None => glib::Propagation::Proceed,
            }
        });
        widgets.search_entry.add_controller(keys);
        root.insert_action_group("chat", Some(&chat_actions(&sender)));
        widgets.search_bar.connect_entry(&widgets.search_entry);
        // Closing the bar (button or Escape) also clears the query.
        let entry = widgets.search_entry.clone();
        widgets
            .search_bar
            .connect_search_mode_enabled_notify(move |bar| {
                if !bar.is_search_mode() {
                    entry.set_text("");
                }
            });

        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: ChatListMsg, sender: ComponentSender<Self>) {
        match msg {
            ChatListMsg::LoadMore => self.load_more(&sender),
            ChatListMsg::MoreLoaded {
                list,
                has_all_chats,
            } => {
                if list != self.shown_list() {
                    return;
                }

                self.is_loading_chats = false;
                self.has_all_chats = has_all_chats;
            }
            ChatListMsg::Changed(chat_id) => self.mark_dirty(chat_id, &sender),
            ChatListMsg::Flush => self.flush(&sender),
            ChatListMsg::Restore(chat_id) => self.restore = Some(chat_id),
            ChatListMsg::Loaded => {
                let Some(saved) = self.restore else {
                    return;
                };
                let chat_id = saved
                    .filter(|&id| self.list.find(|row| row.id == id).is_some())
                    .or_else(|| self.list.get_visible(0).map(|item| item.borrow().id));
                if let Some(chat_id) = chat_id {
                    self.restore_chat(chat_id, &sender);
                }
            }
            ChatListMsg::Show(chat_id) => {
                self.select_id(chat_id);
                if self.open_chat_id == Some(chat_id) {
                    return;
                }

                // Also covers a chat hidden by the search filter.
                self.open_chat_id = Some(chat_id);
                let _ = sender.output(ChatListOutput::Open(chat_id));
            }
            ChatListMsg::Clear => {
                self.list.clear();
                self.reset_search();
                self.open_chat_id = None;
                self.restore = None;
                self.is_loading_chats = false;
                self.has_all_chats = false;
                self.showing_archive = false;
            }
            ChatListMsg::SelectionChanged => {
                let Some(chat_id) = self.selected_id() else {
                    return;
                };
                if self.open_chat_id == Some(chat_id) {
                    return;
                }

                self.open_chat_id = Some(chat_id);
                let _ = sender.output(ChatListOutput::Open(chat_id));
            }
            ChatListMsg::Unselect => {
                self.open_chat_id = None;
                self.list
                    .selection_model
                    .set_selected(gtk::INVALID_LIST_POSITION);
            }
            ChatListMsg::Select(direction) => self.select_neighbour(direction),
            ChatListMsg::SetSearching(is_searching) => self.is_searching = is_searching,
            ChatListMsg::Search(text) => self.search(text.trim().to_owned(), &sender),
            ChatListMsg::RunSearch(id) => self.run_search(id, &sender),
            ChatListMsg::SearchFound { id, kind, ids } => {
                if id != self.search_id {
                    return;
                }

                self.pending_searches = self.pending_searches.saturating_sub(1);
                match kind {
                    SearchKind::Local => self.found_local = ids,
                    SearchKind::Server => self.found_server = ids,
                    SearchKind::Public => self.found_public = ids,
                    SearchKind::Contacts => self.found_contacts = ids,
                }
                self.fill_results();
            }
            ChatListMsg::OpenResult(index) => self.open_result(index, &sender),
            ChatListMsg::OpenChat(chat_id) => {
                self.select_id(chat_id);
                self.open_chat_id = Some(chat_id);
                let _ = sender.output(ChatListOutput::Open(chat_id));
            }
            ChatListMsg::Connection(text) => self.connection = text,
            ChatListMsg::ShowArchive(is_shown) => self.show_archive(is_shown, &sender),
            ChatListMsg::Pin(chat_id) => self.toggle_pin(chat_id, &sender),
            ChatListMsg::Mute(chat_id) => self.toggle_mute(chat_id, &sender),
            ChatListMsg::MarkRead(chat_id) => self.toggle_read(chat_id, &sender),
            ChatListMsg::Archive(chat_id) => self.toggle_archive(chat_id, &sender),
            ChatListMsg::Failed(error) => {
                let _ = sender.output(ChatListOutput::Toast(error));
            }
        }
    }
}

impl ChatList {
    /// Rebuilds a chat's row from the store. Remove + append lets the sorter move it.
    fn refresh_row(&mut self, chat_id: i64) {
        if !self.store.borrow().chats.contains_key(&chat_id) {
            return;
        }

        let was_selected = self.open_chat_id == Some(chat_id);
        let is_at_top = self
            .list
            .view
            .vadjustment()
            .is_none_or(|adjustment| adjustment.value() <= 0.0);

        if let Some(position) = self.list.find(|row| row.id == chat_id) {
            self.list.remove(position);
        }

        let Some(row) = self.build_row(chat_id) else {
            return;
        };
        self.list.append(row);

        if was_selected {
            self.select_id(chat_id);
        }
        // ListView keeps its anchor row in view: a row sorted in above it at the top
        // would push the list down.
        let is_first = self
            .list
            .get_visible(0)
            .is_some_and(|item| item.borrow().id == chat_id);
        if is_at_top && is_first {
            self.list
                .view
                .scroll_to(0, gtk::ListScrollFlags::NONE, None);
        }
    }

    /// Queues a row rebuild. The flush runs at idle priority, after the main loop has
    /// drained the pending TDLib updates, so a burst costs one rebuild per chat.
    fn mark_dirty(&mut self, chat_id: i64, sender: &ComponentSender<Self>) {
        self.dirty.insert(chat_id);
        if self.is_flush_scheduled {
            return;
        }

        self.is_flush_scheduled = true;
        let sender = sender.clone();
        glib::idle_add_local_once(move || sender.input(ChatListMsg::Flush));
    }

    fn flush(&mut self, sender: &ComponentSender<Self>) {
        self.is_flush_scheduled = false;

        for chat_id in std::mem::take(&mut self.dirty) {
            self.refresh_row(chat_id);
            if self.restore == Some(Some(chat_id)) {
                self.restore_chat(chat_id, sender);
            }
        }
    }

    fn load_more(&mut self, sender: &ComponentSender<Self>) {
        if self.is_loading_chats || self.has_all_chats || self.list.is_empty() {
            return;
        }

        self.request_chats(sender);
    }

    /// Loads the next page of the shown list; the rows arrive as updates.
    fn request_chats(&mut self, sender: &ComponentSender<Self>) {
        self.is_loading_chats = true;
        let list = self.shown_list();
        let sender = sender.clone();
        relm4::spawn(async move {
            let result =
                functions::load_chats(Some(list.clone()), CHATS_PAGE_SIZE, td::client_id()).await;
            let has_all_chats = result.is_err_and(|error| error.code == 404);
            sender.input(ChatListMsg::MoreLoaded {
                list,
                has_all_chats,
            });
        });
    }

    fn shown_list(&self) -> TdChatList {
        if self.showing_archive {
            TdChatList::Archive
        } else {
            TdChatList::Main
        }
    }

    /// Switches between the main list and the archive: the rows are rebuilt from the store
    /// (once, at idle) and the archive's first page is requested.
    fn show_archive(&mut self, is_shown: bool, sender: &ComponentSender<Self>) {
        self.showing_archive = is_shown;
        self.list.clear();
        self.has_all_chats = false;
        self.is_loading_chats = false;

        let chat_ids: Vec<i64> = self.store.borrow().chats.keys().copied().collect();
        for chat_id in chat_ids {
            self.mark_dirty(chat_id, sender);
        }
        if is_shown {
            self.request_chats(sender);
        }
    }

    /// Runs a chat action; a TDLib error becomes a toast.
    fn request(
        &self,
        sender: &ComponentSender<Self>,
        action: impl Future<Output = Result<(), Error>> + Send + 'static,
    ) {
        let sender = sender.clone();
        relm4::spawn(async move {
            if let Err(error) = action.await {
                sender.input(ChatListMsg::Failed(error.message));
            }
        });
    }

    fn toggle_pin(&self, chat_id: i64, sender: &ComponentSender<Self>) {
        let list = self.shown_list();
        let Some(is_pinned) = self
            .store
            .borrow()
            .chats
            .get(&chat_id)
            .map(|chat| td::is_pinned(chat, &list))
        else {
            return;
        };

        self.request(sender, async move {
            functions::toggle_chat_is_pinned(list, chat_id, !is_pinned, td::client_id()).await
        });
    }

    /// Mutes for good, or unmutes.
    fn toggle_mute(&self, chat_id: i64, sender: &ComponentSender<Self>) {
        let Some((mut settings, is_muted)) = self
            .store
            .borrow()
            .chats
            .get(&chat_id)
            .map(|chat| (chat.notification_settings.clone(), td::is_muted(chat)))
        else {
            return;
        };

        settings.use_default_mute_for = false;
        settings.mute_for = if is_muted { 0 } else { i32::MAX };
        self.request(sender, async move {
            functions::set_chat_notification_settings(chat_id, settings, td::client_id()).await
        });
    }

    /// Reads the chat up to its last message and drops the unread mark, or marks it unread.
    fn toggle_read(&self, chat_id: i64, sender: &ComponentSender<Self>) {
        let Some((last_unread_id, is_marked)) =
            self.store.borrow().chats.get(&chat_id).map(|chat| {
                let last_message_id = chat.last_message.as_ref().map(|m| m.id);
                (
                    last_message_id.filter(|_| chat.unread_count > 0),
                    chat.is_marked_as_unread,
                )
            })
        else {
            return;
        };
        let has_unread = last_unread_id.is_some() || is_marked;

        self.request(sender, async move {
            let id = td::client_id();
            if !has_unread {
                return functions::toggle_chat_is_marked_as_unread(chat_id, true, id).await;
            }
            if let Some(message_id) = last_unread_id {
                functions::view_messages(chat_id, vec![message_id], None, true, id).await?;
            }
            if is_marked {
                functions::toggle_chat_is_marked_as_unread(chat_id, false, id).await?;
            }
            Ok(())
        });
    }

    fn toggle_archive(&self, chat_id: i64, sender: &ComponentSender<Self>) {
        let Some(is_archived) = self
            .store
            .borrow()
            .chats
            .get(&chat_id)
            .map(|chat| td::list_order(chat, &TdChatList::Archive) != 0)
        else {
            return;
        };
        let list = if is_archived {
            TdChatList::Main
        } else {
            TdChatList::Archive
        };

        self.request(sender, async move {
            functions::add_chat_to_list(chat_id, list, td::client_id()).await
        });
    }

    /// Opens the chat picked at startup, unless the user already opened one.
    fn restore_chat(&mut self, chat_id: i64, sender: &ComponentSender<Self>) {
        self.restore = None;
        if self.open_chat_id.is_some() {
            return;
        }

        self.open_chat_id = Some(chat_id);
        self.select_id(chat_id);
        let _ = sender.output(ChatListOutput::Restore(chat_id));
    }

    fn build_row(&self, chat_id: i64) -> Option<ChatRow> {
        let store = self.store.borrow();
        let chat = store.chats.get(&chat_id)?;
        let list = self.shown_list();
        let order = td::list_order(chat, &list);

        if order == 0 {
            return None;
        }

        let last_message = chat.last_message.as_ref();
        let activity = store.chat_activity(chat);
        let draft = td::draft_text(chat).filter(|_| activity.is_none());
        let (preview_author, preview, date) = match draft {
            Some((text, date)) => (
                Some("Draft".to_owned()),
                Some(td::snippet(text)),
                td::format_date(date),
            ),
            None => (
                last_message.and_then(|m| store.preview_author(chat, m)),
                last_message.map(|m| td::snippet(&td::message_text(&m.content))),
                last_message
                    .map(|m| format!("{} {}", td::receipt(chat, m), td::format_date(m.date)))
                    .unwrap_or_default(),
            ),
        };

        Some(ChatRow {
            id: chat_id,
            order,
            title: store.display_title(chat),
            photo: td::chat_photo(chat).cloned(),
            special: store.special(chat),
            identity: store.identity(chat, true),
            has_mention: chat.unread_mention_count > 0,
            has_reaction: chat.unread_reaction_count > 0,
            is_online: store.is_online(chat),
            is_typing: activity.is_some(),
            is_draft: draft.is_some(),
            preview_author,
            preview: activity.or(preview).unwrap_or_default(),
            date: date.trim().to_owned(),
            unread_count: chat.unread_count,
            is_muted: td::is_muted(chat),
            is_pinned: td::is_pinned(chat, &list),
            is_archived: td::list_order(chat, &TdChatList::Archive) != 0,
            is_marked_unread: chat.is_marked_as_unread,
        })
    }

    fn selected_id(&self) -> Option<i64> {
        let position = self.list.selection_model.selected();
        self.list.get_visible(position).map(|item| item.borrow().id)
    }

    fn select_id(&self, chat_id: i64) {
        let count = self.list.selection_model.n_items();
        let position = (0..count).find(|&i| {
            self.list
                .get_visible(i)
                .is_some_and(|item| item.borrow().id == chat_id)
        });

        if let Some(position) = position {
            self.list.selection_model.set_selected(position);
        }
    }

    fn select_neighbour(&self, direction: SelectDirection) {
        let count = self.list.selection_model.n_items();
        let selected = self.list.selection_model.selected();

        if count == 0 {
            return;
        }

        let position = match (direction, selected == gtk::INVALID_LIST_POSITION) {
            (_, true) => 0,
            (SelectDirection::Next, false) => (selected + 1).min(count - 1),
            (SelectDirection::Previous, false) => selected.saturating_sub(1),
        };
        self.list.selection_model.set_selected(position);
        self.list
            .view
            .scroll_to(position, gtk::ListScrollFlags::FOCUS, None);
    }

    fn is_search_empty(&self) -> bool {
        !self.query.is_empty() && self.pending_searches == 0 && self.entries.borrow().is_empty()
    }

    /// Loading: the chat list at startup, or a search without any result yet.
    fn is_spinning(&self) -> bool {
        if self.query.is_empty() {
            self.list.is_empty()
        } else {
            self.pending_searches > 0 && self.entries.borrow().is_empty()
        }
    }

    fn reset_search(&mut self) {
        self.search_id += 1;
        self.pending_searches = 0;
        self.found_local.clear();
        self.found_server.clear();
        self.found_public.clear();
        self.found_contacts.clear();
        self.entries.borrow_mut().clear();
        self.results.remove_all();
    }

    /// Shows local matches at once and asks the server after a 300 ms pause.
    fn search(&mut self, query: String, sender: &ComponentSender<Self>) {
        self.reset_search();
        self.query = query;
        if self.query.is_empty() {
            return;
        }

        self.fill_results();
        let id = self.search_id;
        let sender = sender.clone();
        glib::timeout_add_local_once(Duration::from_millis(300), move || {
            sender.input(ChatListMsg::RunSearch(id));
        });
    }

    fn run_search(&mut self, id: u64, sender: &ComponentSender<Self>) {
        if id != self.search_id || self.query.is_empty() {
            return;
        }

        self.pending_searches = 4;
        let query = self.query.clone();
        let limit = SEARCH_LIMIT;
        let send = move |kind: SearchKind, ids: Vec<i64>, sender: &ComponentSender<Self>| {
            sender.input(ChatListMsg::SearchFound { id, kind, ids });
        };

        // Chats already known to TDLib; the results arrive as updates for `Store`.
        let (q, s) = (query.clone(), sender.clone());
        relm4::spawn(async move {
            let ids = functions::search_chats(q, limit, td::client_id()).await;
            let ids = ids.map(|tdlib_rs::enums::Chats::Chats(c)| c.chat_ids);
            send(SearchKind::Local, ids.unwrap_or_default(), &s);
        });
        let (q, s) = (query.clone(), sender.clone());
        relm4::spawn(async move {
            let ids = functions::search_chats_on_server(q, limit, td::client_id()).await;
            let ids = ids.map(|tdlib_rs::enums::Chats::Chats(c)| c.chat_ids);
            send(SearchKind::Server, ids.unwrap_or_default(), &s);
        });
        let (q, s) = (query.clone(), sender.clone());
        relm4::spawn(async move {
            let ids = functions::search_public_chats(q, td::client_id()).await;
            let ids = ids.map(|tdlib_rs::enums::Chats::Chats(c)| c.chat_ids);
            send(SearchKind::Public, ids.unwrap_or_default(), &s);
        });
        let s = sender.clone();
        relm4::spawn(async move {
            let ids = functions::search_contacts(query, limit, td::client_id()).await;
            let ids = ids.map(|tdlib_rs::enums::Users::Users(u)| u.user_ids);
            send(SearchKind::Contacts, ids.unwrap_or_default(), &s);
        });
    }

    /// Rebuilds the results page: one pass, ≤ 100 rows.
    fn fill_results(&mut self) {
        let store = self.store.borrow();
        let local = global_search::local_matches(&store, &self.shown_list(), &self.query);
        let found = global_search::collect(
            &global_search::Answers {
                local: &local,
                known: &self.found_local,
                server: &self.found_server,
                public: &self.found_public,
                contacts: &self.found_contacts,
            },
            |id| store.chats.contains_key(&id),
        );

        self.results.remove_all();
        let mut entries = Vec::with_capacity(found.len());
        for item in found {
            if let Some(row) = global_search::row(&store, item) {
                self.results.append(&row);
                entries.push(item);
            }
        }
        *self.entries.borrow_mut() = entries;
    }

    fn open_result(&mut self, index: usize, sender: &ComponentSender<Self>) {
        let Some(&Found { id, is_user, .. }) = self.entries.borrow().get(index) else {
            return;
        };

        if !is_user {
            sender.input(ChatListMsg::OpenChat(id));
            return;
        }

        // A contact without a chat: create it first, then open it.
        let sender = sender.clone();
        relm4::spawn(async move {
            match functions::create_private_chat(id, false, td::client_id()).await {
                Ok(tdlib_rs::enums::Chat::Chat(chat)) => {
                    sender.input(ChatListMsg::OpenChat(chat.id));
                }
                Err(error) => sender.input(ChatListMsg::Failed(error.message)),
            }
        });
    }
}

/// A `chat.*` action name and the input it sends with the chat id.
struct RowAction {
    name: &'static str,
    msg: fn(i64) -> ChatListMsg,
}

const ROW_ACTIONS: &[RowAction] = &[
    RowAction {
        name: "pin",
        msg: ChatListMsg::Pin,
    },
    RowAction {
        name: "mute",
        msg: ChatListMsg::Mute,
    },
    RowAction {
        name: "read",
        msg: ChatListMsg::MarkRead,
    },
    RowAction {
        name: "archive",
        msg: ChatListMsg::Archive,
    },
];

/// `chat.pin(id)`, `chat.mute(id)`, … used by the per-row context menu.
fn chat_actions(sender: &ComponentSender<ChatList>) -> gio::SimpleActionGroup {
    let group = gio::SimpleActionGroup::new();

    for &RowAction { name, msg } in ROW_ACTIONS {
        let action = gio::SimpleAction::new(name, Some(glib::VariantTy::INT64));
        let sender = sender.clone();
        action.connect_activate(move |_, id| {
            let Some(id) = id.and_then(|v| v.get::<i64>()) else {
                return;
            };
            sender.input(msg(id));
        });
        group.add_action(&action);
    }
    group
}

fn primary_menu() -> gtk::gio::Menu {
    let menu = gtk::gio::Menu::new();
    menu.append(Some("Archived Chats"), Some("win.archived"));
    menu.append(Some("Keyboard Shortcuts"), Some("win.shortcuts"));
    menu.append(Some("About ggram"), Some("win.about"));

    let account = gtk::gio::Menu::new();
    account.append(Some("Log Out"), Some("win.log-out"));
    menu.append_section(None, &account);

    menu
}
