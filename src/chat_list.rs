//! Sidebar with the live chat list (Unigram's `ChatListViewModel`).

use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::collections::HashSet;
use std::rc::Rc;

use relm4::adw::prelude::*;
use relm4::gtk::glib;
use relm4::typed_view::list::{RelmListItem, TypedListView};
use relm4::{ComponentParts, ComponentSender, SimpleComponent, adw, gtk};
use tdlib_rs::enums::ChatList as TdChatList;
use tdlib_rs::functions;
use tdlib_rs::types::File;

use crate::avatars;
use crate::td::{self, SharedStore};

/// Chats requested per `load_chats` call when scrolling to the end of the list.
const CHATS_PAGE_SIZE: i32 = 50;

pub struct ChatRow {
    id: i64,
    order: i64,
    title: String,
    /// Small chat photo, downloaded when the row is first shown.
    photo: Option<File>,
    is_online: bool,
    /// "You" or a group member's first name, highlighted before the preview.
    preview_author: Option<String>,
    /// Last message text, or "typing…" while someone is.
    preview: String,
    is_typing: bool,
    /// Delivery mark and time of the last message: "✓✓ 14:05".
    date: String,
    unread_count: i32,
    /// Muted chats get a grey unread badge.
    is_muted: bool,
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
    date: gtk::Label,
    preview_author: gtk::Label,
    preview: gtk::Label,
    badge: gtk::Label,
}

impl RelmListItem for ChatRow {
    type Root = gtk::Box;
    type Widgets = ChatRowWidgets;

    fn setup(_item: &gtk::ListItem) -> (gtk::Box, ChatRowWidgets) {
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

        (
            root,
            ChatRowWidgets {
                avatar,
                avatar_file: Rc::default(),
                online,
                title,
                date,
                preview_author,
                preview,
                badge,
            },
        )
    }

    fn bind(&mut self, widgets: &mut ChatRowWidgets, _root: &mut gtk::Box) {
        widgets.avatar.set_text(Some(&self.title));
        avatars::bind(&widgets.avatar, &widgets.avatar_file, self.photo.as_ref());
        widgets.online.set_visible(self.is_online);
        widgets.title.set_label(&self.title);
        widgets.date.set_label(&self.date);
        let author = self.preview_author.as_deref().filter(|_| !self.is_typing);
        widgets
            .preview_author
            .set_label(&format!("{}:", author.unwrap_or_default()));
        widgets.preview_author.set_visible(author.is_some());
        widgets.preview.set_label(&self.preview);
        widgets.preview.set_css_classes(if self.is_typing {
            &["accent"]
        } else {
            &["dim-label"]
        });
        widgets.badge.set_label(&self.unread_count.to_string());
        widgets.badge.set_css_classes(if self.is_muted {
            &["unread-badge", "numeric", "muted"]
        } else {
            &["unread-badge", "numeric"]
        });
        widgets.badge.set_visible(self.unread_count > 0);
    }
}

pub struct ChatList {
    store: SharedStore,
    list: TypedListView<ChatRow, gtk::SingleSelection>,
    query: Rc<RefCell<String>>,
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
    Connection(Option<&'static str>),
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
                set_title_widget = &adw::WindowTitle::new("Chats", ""),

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
                },
            },

            #[wrap(Some)]
            set_content = &gtk::Overlay {
                gtk::ScrolledWindow {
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
                    set_visible: model.list.is_empty(),
                },
            },
        }
    }

    fn init(
        store: SharedStore,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let mut list = TypedListView::<ChatRow, gtk::SingleSelection>::with_sorting();
        let query = Rc::new(RefCell::new(String::new()));
        let filter_query = query.clone();
        list.add_filter(move |row| {
            row.title
                .to_lowercase()
                .contains(filter_query.borrow().as_str())
        });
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
            query,
            open_chat_id: None,
            is_searching: false,
            connection: None,
            restore: None,
            is_loading_chats: false,
            has_all_chats: false,
            dirty: HashSet::new(),
            is_flush_scheduled: false,
        };
        let list_view = &model.list.view;
        let widgets = view_output!();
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
            ChatListMsg::MoreLoaded { has_all_chats } => {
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
                self.open_chat_id = None;
                self.restore = None;
                self.is_loading_chats = false;
                self.has_all_chats = false;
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
            ChatListMsg::Search(text) => {
                *self.query.borrow_mut() = text.to_lowercase();
                self.list.notify_filter_changed(0);
            }
            ChatListMsg::Connection(text) => self.connection = text,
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

        self.is_loading_chats = true;
        let sender = sender.clone();
        relm4::spawn(async move {
            let result =
                functions::load_chats(Some(TdChatList::Main), CHATS_PAGE_SIZE, td::client_id())
                    .await;
            let has_all_chats = result.is_err_and(|error| error.code == 404);
            sender.input(ChatListMsg::MoreLoaded { has_all_chats });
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
        let order = td::main_list_order(chat);

        if order == 0 {
            return None;
        }

        let last_message = chat.last_message.as_ref();
        let activity = store.chat_activity(chat);
        let preview = last_message.map(|m| td::snippet(&td::message_text(&m.content)));
        let preview_author = last_message.and_then(|m| store.preview_author(chat, m));
        let date = last_message
            .map(|m| format!("{} {}", td::receipt(chat, m), td::format_date(m.date)))
            .unwrap_or_default();

        Some(ChatRow {
            id: chat_id,
            order,
            title: chat.title.clone(),
            photo: td::chat_photo(chat).cloned(),
            is_online: store.is_online(chat),
            is_typing: activity.is_some(),
            preview_author,
            preview: activity.or(preview).unwrap_or_default(),
            date: date.trim().to_owned(),
            unread_count: chat.unread_count,
            is_muted: td::is_muted(chat),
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
        !self.query.borrow().is_empty() && self.list.selection_model.n_items() == 0
    }
}

fn primary_menu() -> gtk::gio::Menu {
    let menu = gtk::gio::Menu::new();
    menu.append(Some("Keyboard Shortcuts"), Some("win.shortcuts"));
    menu.append(Some("About ggram"), Some("win.about"));

    let account = gtk::gio::Menu::new();
    account.append(Some("Log Out"), Some("win.log-out"));
    menu.append_section(None, &account);

    menu
}
