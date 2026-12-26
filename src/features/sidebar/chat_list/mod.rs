mod lists;
mod row;

use gettextrs::gettext;
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use relm4::adw::prelude::*;
use relm4::gtk::glib;
use relm4::typed_view::list::TypedListView;
use relm4::{ComponentParts, ComponentSender, SimpleComponent, adw, gtk};
use tdlib_rs::enums::ChatList as TdChatList;
use tdlib_rs::functions;

use super::SelectDirection;
use super::row_actions::{ShownList, row_actions};
use crate::components::chat_tile::ChatTileData;
use crate::features::media;
use crate::libs::format::format_date;
use crate::libs::tdlib;
use crate::libs::tdlib::{TdError, call};
use crate::modules::message_body;
use crate::modules::store;
use crate::modules::store::SharedStore;
use row::ChatRow;

const CHATS_PAGE_SIZE: i32 = 50;

pub struct ChatList {
    store: SharedStore,
    list: TypedListView<ChatRow, gtk::SingleSelection>,
    open_chat_id: Option<i64>,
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
    Flush,
    /// Open this chat (or the first one) as soon as it's in the list.
    Restore(Option<i64>),
    /// `load_chats` finished: restore now, falling back to the first chat.
    Loaded,
    LoadMore,
    MoreLoaded {
        /// The list the request was for; the view may have switched since.
        list: TdChatList,
        has_all_chats: bool,
    },
    Show(i64),
    Clear,
    SelectionChanged,
    /// A click on the chat that is open already.
    ClickedOpen,
    Unselect,
    Select(SelectDirection),
    /// Open a chat found by search; it may not be in the list.
    OpenChat(i64),
    ShowList(TdChatList),
    Failed(String),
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
        gtk::Overlay {
            set_hexpand: true,
            set_vexpand: true,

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

            add_overlay = &adw::Spinner {
                #[watch]
                set_visible: model.list.is_empty(),
            },
        }
    }

    fn init(
        store: SharedStore,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let list = TypedListView::<ChatRow, gtk::SingleSelection>::with_sorting();
        list.selection_model.set_autoselect(false);
        list.selection_model.set_can_unselect(true);
        list.selection_model
            .set_selected(gtk::INVALID_LIST_POSITION);
        let selection_sender = sender.clone();
        list.selection_model.connect_selected_notify(move |_| {
            selection_sender.input(ChatListMsg::SelectionChanged)
        });

        list.view.add_controller(open_row_click(sender.clone()));

        let model = ChatList {
            store,
            list,
            open_chat_id: None,
            restore: None,
            is_loading_chats: false,
            has_all_chats: false,
            dirty: HashSet::new(),
            is_flush_scheduled: false,
            shown: Rc::new(RefCell::new(TdChatList::Main)),
        };
        let list_view = &model.list.view;
        let widgets = view_output!();
        let error_sender = sender.clone();
        root.insert_action_group(
            "chat",
            Some(&row_actions(
                model.store.clone(),
                model.shown.clone(),
                move |error| error_sender.input(ChatListMsg::Failed(error)),
            )),
        );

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

                self.open_chat_id = Some(chat_id);
                let _ = sender.output(ChatListOutput::Open(chat_id));
            }
            ChatListMsg::Clear => {
                self.list.clear();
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
            ChatListMsg::ClickedOpen => {
                if let Some(chat_id) = self.open_chat_id {
                    let _ = sender.output(ChatListOutput::Open(chat_id));
                }
            }
            ChatListMsg::Unselect => {
                self.open_chat_id = None;
                self.list
                    .selection_model
                    .set_selected(gtk::INVALID_LIST_POSITION);
            }
            ChatListMsg::Select(direction) => self.select_neighbour(direction),
            ChatListMsg::OpenChat(chat_id) => {
                self.select_id(chat_id);
                self.open_chat_id = Some(chat_id);
                let _ = sender.output(ChatListOutput::Open(chat_id));
            }
            ChatListMsg::ShowList(list) => self.show_list(list, &sender),
            ChatListMsg::Failed(error) => {
                let _ = sender.output(ChatListOutput::Toast(error));
            }
        }
    }
}

/// The selection doesn't change on a click on the selected row, so the list doesn't tell.
fn open_row_click(sender: ComponentSender<ChatList>) -> gtk::GestureClick {
    // Capture phase: the row isn't selected by this very click yet.
    let click = gtk::GestureClick::builder()
        .propagation_phase(gtk::PropagationPhase::Capture)
        .build();
    click.connect_released(move |gesture, presses, x, y| {
        let Some(view) = gesture.widget().filter(|_| presses == 1) else {
            return;
        };
        let picked = view.pick(x, y, gtk::PickFlags::DEFAULT);
        let is_selected = std::iter::successors(picked, |widget| widget.parent())
            .find(|widget| widget.parent().as_ref() == Some(&view))
            .is_some_and(|row| row.state_flags().contains(gtk::StateFlags::SELECTED));
        if is_selected {
            sender.input(ChatListMsg::ClickedOpen);
        }
    });
    click
}

impl ChatList {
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

        let dirty = std::mem::take(&mut self.dirty);
        for chat_id in dirty {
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

    fn request_chats(&mut self, sender: &ComponentSender<Self>) {
        self.is_loading_chats = true;
        let list = self.shown_list();
        let sender = sender.clone();
        relm4::spawn(async move {
            let result = call(functions::load_chats(
                Some(list.clone()),
                CHATS_PAGE_SIZE,
                tdlib::client_id(),
            ))
            .await;
            let has_all_chats = result == Err(TdError::NotFound);
            sender.input(ChatListMsg::MoreLoaded {
                list,
                has_all_chats,
            });
        });
    }

    fn shown_list(&self) -> TdChatList {
        self.shown.borrow().clone()
    }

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
        let order = store::list_order(chat, &list);

        if order == 0 {
            return None;
        }

        let last_message = chat.last_message.as_ref();
        let activity = store.chat_activity(chat);
        let draft = store::draft_text(chat).filter(|_| activity.is_none());
        let (preview_author, preview, date) = match draft {
            Some((text, date)) => (
                Some(gettext("Draft")),
                Some(message_body::two_line_snippet(text)),
                format_date(date),
            ),
            None => (
                last_message.and_then(|m| store.preview_author(chat, m)),
                last_message.map(|m| {
                    message_body::two_line_snippet(&message_body::message_text(&m.content))
                }),
                last_message
                    .map(|m| format!("{} {}", message_body::receipt(chat, m), format_date(m.date)))
                    .unwrap_or_default(),
            ),
        };

        let is_typing = activity.is_some();
        let thumbnail = last_message
            .filter(|_| draft.is_none() && !is_typing)
            .and_then(|m| media::preview_thumbnail(&m.content));
        let is_pinned = store::is_pinned(chat, &list);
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
            thumbnail,
            date: date.trim().to_owned(),
            unread_count: chat.unread_count,
            is_muted: store::is_muted(chat),
            is_pinned,
            is_archived: store::list_order(chat, &TdChatList::Archive) != 0,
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
