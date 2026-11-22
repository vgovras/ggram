//! Sidebar with the live chat list (Unigram's `ChatListViewModel`).

use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::HashSet;
use std::rc::Rc;

use relm4::adw::prelude::*;
use relm4::gtk::{gio, glib};
use relm4::typed_view::list::{RelmListItem, TypedListView};
use relm4::{
    Component, ComponentController, ComponentParts, ComponentSender, Controller, SimpleComponent,
    adw, gtk,
};
use tdlib_rs::enums::ChatList as TdChatList;
use tdlib_rs::functions;

use crate::features::sidebar::global_search::{GlobalSearch, GlobalSearchMsg, GlobalSearchOutput};
use crate::features::sidebar::row_actions::{RowState, ShownList, fill_row_menu, row_actions};
use crate::libs::widgets::add_context_menu;
use crate::modules::chat_tile::{ChatTile, ChatTileData, TileLayout};
use crate::td::{self, SharedStore};

/// Chats requested per `load_chats` call when scrolling to the end of the list.
const CHATS_PAGE_SIZE: i32 = 50;

pub struct ChatRow {
    id: i64,
    order: i64,
    tile: ChatTileData,
    /// "You" or a group member's first name, or "Draft", highlighted before the preview.
    preview_author: Option<String>,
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
    tile: ChatTile,
    mute: gtk::Image,
    date: gtk::Label,
    preview_author: gtk::Label,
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

pub struct ChatList {
    store: SharedStore,
    list: TypedListView<ChatRow, gtk::SingleSelection>,
    /// Trimmed search text; non-empty shows the results page.
    query: String,
    search: Controller<GlobalSearch>,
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
    /// Shared with the row actions, which live outside the model.
    shown: ShownList,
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
    /// Open a chat found by search; it may not be in the list.
    OpenChat(i64),
    Connection(Option<&'static str>),
    ShowArchive(bool),
    /// A chat action failed.
    Failed(String),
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
                    set_title: if model.is_archive_shown() { "Archived Chats" } else { "Chats" },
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
                    connect_activate[search_sender] => move |_| search_sender.emit(GlobalSearchMsg::Activate),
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

                    #[name = "results_page"]
                    add_named[Some("results")] = &gtk::Box {},

                    #[watch]
                    set_visible_child_name: if model.query.is_empty() { "chats" } else { "results" },
                },

                add_overlay = &adw::Spinner {
                    #[watch]
                    set_visible: model.query.is_empty() && model.list.is_empty(),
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
        let search = GlobalSearch::builder().launch(store.clone()).forward(
            sender.input_sender(),
            |output| match output {
                GlobalSearchOutput::Open(chat_id) => ChatListMsg::OpenChat(chat_id),
                GlobalSearchOutput::Toast(text) => ChatListMsg::Failed(text),
            },
        );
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
            search,
            open_chat_id: None,
            is_searching: false,
            connection: None,
            restore: None,
            is_loading_chats: false,
            has_all_chats: false,
            dirty: HashSet::new(),
            is_flush_scheduled: false,
            shown: Rc::new(RefCell::new(TdChatList::Main)),
        };
        let list_view = &model.list.view;
        let search_sender = model.search.sender().clone();
        let widgets = view_output!();
        widgets.results_page.append(model.search.widget());
        // Down in the entry moves into the results.
        let keys = gtk::EventControllerKey::new();
        let results_search = search_sender.clone();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key != gtk::gdk::Key::Down {
                return glib::Propagation::Proceed;
            }
            results_search.emit(GlobalSearchMsg::FocusFirst);
            glib::Propagation::Stop
        });
        widgets.search_entry.add_controller(keys);
        let error_sender = sender.clone();
        root.insert_action_group(
            "chat",
            Some(&row_actions(
                model.store.clone(),
                model.shown.clone(),
                move |error| error_sender.input(ChatListMsg::Failed(error)),
            )),
        );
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
                self.query.clear();
                self.search.emit(GlobalSearchMsg::Clear);
                self.open_chat_id = None;
                self.restore = None;
                self.is_loading_chats = false;
                self.has_all_chats = false;
                *self.shown.borrow_mut() = TdChatList::Main;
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
                self.query = text.trim().to_owned();
                self.search.emit(GlobalSearchMsg::Query(text));
            }
            ChatListMsg::OpenChat(chat_id) => {
                self.select_id(chat_id);
                self.open_chat_id = Some(chat_id);
                let _ = sender.output(ChatListOutput::Open(chat_id));
            }
            ChatListMsg::Connection(text) => self.connection = text,
            ChatListMsg::ShowArchive(is_shown) => self.show_archive(is_shown, &sender),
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
        self.shown.borrow().clone()
    }

    fn is_archive_shown(&self) -> bool {
        *self.shown.borrow() == TdChatList::Archive
    }

    /// Switches between the main list and the archive: the rows are rebuilt from the store
    /// (once, at idle) and the archive's first page is requested.
    fn show_archive(&mut self, is_shown: bool, sender: &ComponentSender<Self>) {
        *self.shown.borrow_mut() = if is_shown {
            TdChatList::Archive
        } else {
            TdChatList::Main
        };
        self.search
            .emit(GlobalSearchMsg::ShowList(self.shown_list()));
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

        let is_typing = activity.is_some();
        Some(ChatRow {
            id: chat_id,
            order,
            tile: ChatTileData {
                subtitle: activity.or(preview).unwrap_or_default(),
                ..ChatTileData::from_chat(&store, chat, true)
            },
            has_mention: chat.unread_mention_count > 0,
            has_reaction: chat.unread_reaction_count > 0,
            is_typing,
            is_draft: draft.is_some(),
            preview_author,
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
