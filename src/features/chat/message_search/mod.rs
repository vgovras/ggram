mod row;

use gettextrs::gettext;
use relm4::adw::prelude::*;
use relm4::typed_view::list::TypedListView;
use relm4::{Component, ComponentParts, ComponentSender, adw, gtk};
use tdlib_rs::enums::FoundChatMessages;
use tdlib_rs::functions;
use tdlib_rs::types::Message;

use crate::libs::format;
use crate::libs::tdlib;
use crate::modules::message_body;
use crate::modules::store::SharedStore;
use row::SearchResultRow;

const SEARCH_LIMIT: i32 = 50;

pub struct ChatSearch {
    store: SharedStore,
    chat_id: Option<i64>,
    is_active: bool,
    results: TypedListView<SearchResultRow, gtk::SingleSelection>,
    no_results: adw::StatusPage,
}

pub struct ChatSearchInit {
    pub store: SharedStore,
    /// Where the results page goes: the chat page's stack shows it in place of the history.
    pub results_page: gtk::Box,
}

#[derive(Debug)]
pub enum ChatSearchMsg {
    Open(i64),
    Activate(bool),
    BarChanged(bool),
    Search(String),
    ResultSelected,
}

#[derive(Debug)]
pub enum ChatSearchOutput {
    JumpTo(i64),
    Closed,
    /// The results page has rows to show.
    HasResults(bool),
    Toast(String),
}

#[derive(Debug)]
pub enum ChatSearchCmd {
    Found {
        chat_id: i64,
        messages: Vec<Message>,
    },
    Failed(String),
}

#[relm4::component(pub)]
impl Component for ChatSearch {
    type Init = ChatSearchInit;
    type Input = ChatSearchMsg;
    type Output = ChatSearchOutput;
    type CommandOutput = ChatSearchCmd;

    view! {
        gtk::SearchBar {
            #[watch]
            set_search_mode: model.is_active,
            connect_search_mode_enabled_notify[sender] => move |bar| {
                sender.input(ChatSearchMsg::BarChanged(bar.is_search_mode()));
            },

            #[wrap(Some)]
            #[name = "entry"]
            set_child = &gtk::SearchEntry {
                set_placeholder_text: Some(&gettext("Search messages")),
                set_hexpand: true,
                connect_search_changed[sender] => move |entry| {
                    sender.input(ChatSearchMsg::Search(entry.text().into()));
                },
            },
        }
    }

    fn init(
        init: ChatSearchInit,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let results = TypedListView::<SearchResultRow, gtk::SingleSelection>::new();
        results.selection_model.set_autoselect(false);
        results.selection_model.set_can_unselect(true);
        let selection_sender = sender.clone();
        results.selection_model.connect_selected_notify(move |_| {
            selection_sender.input(ChatSearchMsg::ResultSelected);
        });

        let no_results = adw::StatusPage::builder()
            .icon_name("ggram-search-symbolic")
            .title(gettext("No Results Found"))
            .description(gettext("Try a different search"))
            .build();
        results.view.add_css_class("navigation-sidebar");
        results.view.add_css_class("search-results");
        results.view.set_single_click_activate(true);
        let scrolled = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&results.view)
            .build();
        let page = gtk::Overlay::builder()
            .child(&scrolled)
            .hexpand(true)
            .vexpand(true)
            .build();
        page.add_overlay(&no_results);
        init.results_page.append(&page);

        let model = ChatSearch {
            store: init.store,
            chat_id: None,
            is_active: false,
            results,
            no_results,
        };
        let widgets = view_output!();
        root.connect_entry(&widgets.entry);

        ComponentParts { model, widgets }
    }

    fn update_with_view(
        &mut self,
        widgets: &mut Self::Widgets,
        msg: ChatSearchMsg,
        sender: ComponentSender<Self>,
        _root: &Self::Root,
    ) {
        match msg {
            ChatSearchMsg::Open(chat_id) => self.chat_id = Some(chat_id),
            ChatSearchMsg::Activate(is_active) => {
                self.is_active = is_active;
                if !is_active {
                    widgets.entry.set_text("");
                    self.clear(&sender);
                }
            }
            ChatSearchMsg::BarChanged(is_active) => {
                if is_active == self.is_active {
                    return;
                }

                self.is_active = is_active;
                if !is_active {
                    widgets.entry.set_text("");
                    self.clear(&sender);
                    let _ = sender.output(ChatSearchOutput::Closed);
                }
            }
            ChatSearchMsg::Search(query) => self.search(query, &sender),
            ChatSearchMsg::ResultSelected => self.pick_result(&*widgets, &sender),
        }

        self.update_view(widgets, sender);
    }

    fn update_cmd(
        &mut self,
        cmd: ChatSearchCmd,
        sender: ComponentSender<Self>,
        _root: &Self::Root,
    ) {
        match cmd {
            ChatSearchCmd::Found { chat_id, messages } => {
                if self.chat_id == Some(chat_id) && self.is_active {
                    self.show(&messages, &sender);
                }
            }
            ChatSearchCmd::Failed(error) => {
                let _ = sender.output(ChatSearchOutput::Toast(error));
            }
        }
    }
}

impl ChatSearch {
    fn clear(&mut self, sender: &ComponentSender<Self>) {
        self.results.clear();
        self.no_results.set_visible(true);
        let _ = sender.output(ChatSearchOutput::HasResults(false));
    }

    fn search(&mut self, query: String, sender: &ComponentSender<Self>) {
        let Some(chat_id) = self.chat_id else {
            return;
        };
        if query.trim().is_empty() {
            self.clear(sender);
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
                tdlib::client_id(),
            )
            .await;
            match result {
                Ok(FoundChatMessages::FoundChatMessages(found)) => ChatSearchCmd::Found {
                    chat_id,
                    messages: found.messages,
                },
                Err(error) => ChatSearchCmd::Failed(error.message),
            }
        });
    }

    fn show(&mut self, messages: &[Message], sender: &ComponentSender<Self>) {
        let store = self.store.borrow();
        let rows: Vec<SearchResultRow> = messages
            .iter()
            .map(|message| SearchResultRow {
                message_id: message.id,
                author: store.message_author(message),
                date: format!(
                    "{}, {}",
                    format::format_day(message.date),
                    format::format_time(message.date)
                ),
                text: message_body::snippet(&message_body::message_text(&message.content)),
            })
            .collect();
        drop(store);

        self.results.clear();
        self.results.extend_from_iter(rows);
        self.no_results.set_visible(self.results.is_empty());
        let _ = sender.output(ChatSearchOutput::HasResults(true));
    }

    fn pick_result(&mut self, widgets: &ChatSearchWidgets, sender: &ComponentSender<Self>) {
        let position = self.results.selection_model.selected();
        let Some(message_id) = self
            .results
            .get_visible(position)
            .map(|item| item.borrow().message_id)
        else {
            return;
        };

        self.is_active = false;
        widgets.entry.set_text("");
        self.clear(sender);
        let _ = sender.output(ChatSearchOutput::JumpTo(message_id));
    }
}
