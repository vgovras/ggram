mod collect;
mod row;

use gettextrs::gettext;
use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

use relm4::adw::prelude::*;
use relm4::gtk::glib;
use relm4::{ComponentParts, ComponentSender, SimpleComponent, adw, gtk};
use tdlib_rs::enums::{self, ChatList, FoundMessages, SearchMessagesFilter};
use tdlib_rs::functions;
use tdlib_rs::types::Message;

use crate::components::chat_tile::skeleton_rows;
use crate::libs::tdlib;
use crate::libs::tdlib::call;
use crate::modules::store::SharedStore;
use collect::{Answers, Entries, Found};

const DEBOUNCE: Duration = Duration::from_millis(300);
const SEARCH_LIMIT: i32 = 50;
const SEARCH_REQUESTS: u8 = 4;

pub struct GlobalSearch {
    store: SharedStore,
    list: ChatList,
    query: String,
    /// Bumped by every query, tab change and `Clear`: answers for an older id are dropped.
    search_id: u64,
    pending: u8,
    tab: SearchTab,
    found_local: Vec<i64>,
    found_server: Vec<i64>,
    found_public: Vec<i64>,
    found_contacts: Vec<i64>,
    /// Messages of a message tab, one per result row.
    hits: Vec<Message>,
    /// Offset of the next page of messages; empty once the last page is loaded.
    next_offset: String,
    results: gtk::ListBox,
    entries: Entries,
}

/// The tabs above the results: the chat search, or a global message search with a filter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchTab {
    Chats,
    Messages,
    Media,
    Links,
    Files,
    Voice,
}

impl SearchTab {
    pub const ALL: [SearchTab; 6] = [
        SearchTab::Chats,
        SearchTab::Messages,
        SearchTab::Media,
        SearchTab::Links,
        SearchTab::Files,
        SearchTab::Voice,
    ];

    fn label(self) -> String {
        match self {
            SearchTab::Chats => gettext("Chats"),
            SearchTab::Messages => gettext("Messages"),
            SearchTab::Media => gettext("Media"),
            SearchTab::Links => gettext("Links"),
            SearchTab::Files => gettext("Files"),
            SearchTab::Voice => gettext("Voice"),
        }
    }

    /// The `searchMessages` filter of a message tab; `None` for the chat search.
    fn filter(self) -> Option<SearchMessagesFilter> {
        match self {
            SearchTab::Chats => None,
            SearchTab::Messages => Some(SearchMessagesFilter::Empty),
            SearchTab::Media => Some(SearchMessagesFilter::PhotoAndVideo),
            SearchTab::Links => Some(SearchMessagesFilter::Url),
            SearchTab::Files => Some(SearchMessagesFilter::Document),
            SearchTab::Voice => Some(SearchMessagesFilter::VoiceNote),
        }
    }
}

#[derive(Debug)]
pub enum GlobalSearchMsg {
    Query(String),
    /// The chat list switched between the main list and the archive.
    ShowList(ChatList),
    Clear,
    Activate,
    FocusFirst,
    SetTab(SearchTab),
    /// The results reached their end: the next page of messages, if any.
    LoadMore,
    Run(u64),
    Found {
        id: u64,
        kind: Kind,
        ids: Vec<i64>,
    },
    Messages {
        id: u64,
        messages: Vec<Message>,
        next_offset: String,
    },
    MessagesFailed {
        id: u64,
        error: String,
    },
    OpenResult(usize),
}

#[derive(Debug)]
pub enum Kind {
    Local,
    Server,
    Public,
    Contacts,
}

#[derive(Debug)]
pub enum GlobalSearchOutput {
    Open(i64),
    /// Open the chat and jump to the message.
    OpenMessage {
        chat_id: i64,
        message_id: i64,
    },
    Toast(String),
}

#[relm4::component(pub)]
impl SimpleComponent for GlobalSearch {
    type Init = SharedStore;
    type Input = GlobalSearchMsg;
    type Output = GlobalSearchOutput;

    view! {
        gtk::Box {
            set_orientation: gtk::Orientation::Vertical,
            set_hexpand: true,
            set_vexpand: true,

            gtk::ScrolledWindow {
                set_vscrollbar_policy: gtk::PolicyType::Never,
                set_hscrollbar_policy: gtk::PolicyType::External,

                #[local_ref]
                tabs -> gtk::Box {
                    add_css_class: "search-filters",
                },
            },

            gtk::Label {
                add_css_class: "caption-heading",
                add_css_class: "search-heading",
                set_xalign: 0.0,
                #[watch]
                set_label: &model.heading(),
                #[watch]
                set_visible: model.has_rows(),
            },

            gtk::Overlay {
                set_vexpand: true,

                gtk::ScrolledWindow {
                    set_hscrollbar_policy: gtk::PolicyType::Never,
                    connect_edge_reached[sender] => move |_, edge| {
                        if edge == gtk::PositionType::Bottom {
                            sender.input(GlobalSearchMsg::LoadMore);
                        }
                    },

                    #[local_ref]
                    results -> gtk::ListBox {
                        add_css_class: "navigation-sidebar",
                        set_selection_mode: gtk::SelectionMode::Single,
                        connect_row_activated[sender] => move |_, row| {
                            if let Ok(index) = usize::try_from(row.index()) {
                                sender.input(GlobalSearchMsg::OpenResult(index));
                            }
                        },
                    },
                },

                add_overlay = &adw::StatusPage {
                    set_icon_name: Some("ggram-search-symbolic"),
                    set_title: &gettext("No Results Found"),
                    set_description: Some(&gettext("Try a different search")),
                    add_css_class: "compact",
                    #[watch]
                    set_visible: model.is_empty(),
                },

                add_overlay = &skeleton_rows() -> gtk::Box {
                    #[watch]
                    set_visible: model.is_loading(),
                },
            },
        }
    }

    fn init(
        store: SharedStore,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let tabs = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let mut first: Option<gtk::ToggleButton> = None;
        for tab in SearchTab::ALL {
            let pill = gtk::ToggleButton::builder().label(tab.label()).build();
            pill.set_group(first.as_ref());
            let sender = sender.clone();
            pill.connect_toggled(move |pill| {
                if pill.is_active() {
                    sender.input(GlobalSearchMsg::SetTab(tab));
                }
            });
            tabs.append(&pill);
            first.get_or_insert(pill);
        }
        if let Some(first) = first {
            first.set_active(true);
        }

        let results = gtk::ListBox::new();
        let entries = Entries::default();
        row::set_headers(&results, &entries);

        let model = GlobalSearch {
            store,
            list: ChatList::Main,
            query: String::new(),
            search_id: 0,
            pending: 0,
            tab: SearchTab::Chats,
            found_local: Vec::new(),
            found_server: Vec::new(),
            found_public: Vec::new(),
            found_contacts: Vec::new(),
            hits: Vec::new(),
            next_offset: String::new(),
            results: results.clone(),
            entries,
        };
        let widgets = view_output!();

        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: GlobalSearchMsg, sender: ComponentSender<Self>) {
        match msg {
            GlobalSearchMsg::Query(text) => self.search(text.trim().to_owned(), &sender),
            GlobalSearchMsg::ShowList(list) => self.list = list,
            GlobalSearchMsg::Clear => {
                self.reset();
                self.query.clear();
            }
            GlobalSearchMsg::Activate => self.open_result(0, &sender),
            GlobalSearchMsg::FocusFirst => {
                if let Some(row) = self.results.row_at_index(0) {
                    row.grab_focus();
                }
            }
            GlobalSearchMsg::SetTab(tab) => self.set_tab(tab, &sender),
            GlobalSearchMsg::LoadMore => self.load_more(&sender),
            GlobalSearchMsg::Run(id) => self.run(id, &sender),
            GlobalSearchMsg::Found { id, kind, ids } => {
                if id != self.search_id {
                    return;
                }

                self.pending = self.pending.saturating_sub(1);
                match kind {
                    Kind::Local => self.found_local = ids,
                    Kind::Server => self.found_server = ids,
                    Kind::Public => self.found_public = ids,
                    Kind::Contacts => self.found_contacts = ids,
                }
                self.fill();
            }
            GlobalSearchMsg::Messages {
                id,
                messages,
                next_offset,
            } => {
                if id != self.search_id {
                    return;
                }

                self.pending = 0;
                self.append_messages(messages, next_offset);
            }
            GlobalSearchMsg::MessagesFailed { id, error } => {
                if id != self.search_id {
                    return;
                }

                self.pending = 0;
                let _ = sender.output(GlobalSearchOutput::Toast(error));
            }
            GlobalSearchMsg::OpenResult(index) => self.open_result(index, &sender),
        }
    }
}

impl GlobalSearch {
    fn has_rows(&self) -> bool {
        !self.entries.borrow().is_empty() || !self.hits.is_empty()
    }

    fn is_empty(&self) -> bool {
        !self.query.is_empty() && self.pending == 0 && !self.has_rows()
    }

    fn heading(&self) -> String {
        let (title, count) = if self.tab == SearchTab::Chats {
            (gettext("Chats · {count}"), self.entries.borrow().len())
        } else {
            (gettext("Messages · {count}"), self.hits.len())
        };
        title.replace("{count}", &count.to_string())
    }

    fn is_loading(&self) -> bool {
        self.pending > 0 && !self.has_rows()
    }

    fn reset(&mut self) {
        self.search_id += 1;
        self.pending = 0;
        self.found_local.clear();
        self.found_server.clear();
        self.found_public.clear();
        self.found_contacts.clear();
        self.hits.clear();
        self.next_offset.clear();
        self.entries.borrow_mut().clear();
        self.results.remove_all();
    }

    fn search(&mut self, query: String, sender: &ComponentSender<Self>) {
        self.reset();
        self.query = query;
        if self.query.is_empty() {
            return;
        }

        self.fill();
        let id = self.search_id;
        let sender = sender.clone();
        glib::timeout_add_local_once(DEBOUNCE, move || sender.input(GlobalSearchMsg::Run(id)));
    }

    /// A new tab runs the query again at once; the previous tab's answers are dropped.
    fn set_tab(&mut self, tab: SearchTab, sender: &ComponentSender<Self>) {
        if self.tab == tab {
            return;
        }

        self.tab = tab;
        self.reset();
        if self.query.is_empty() {
            return;
        }

        self.fill();
        sender.input(GlobalSearchMsg::Run(self.search_id));
    }

    fn run(&mut self, id: u64, sender: &ComponentSender<Self>) {
        if id != self.search_id || self.query.is_empty() {
            return;
        }

        match self.tab.filter() {
            Some(filter) => self.request_messages(id, filter, sender),
            None => self.run_chats(id, sender),
        }
    }

    fn run_chats(&mut self, id: u64, sender: &ComponentSender<Self>) {
        self.pending = SEARCH_REQUESTS;
        let query = self.query.clone();
        let spawn_request = |kind: Kind, request: Pin<Box<dyn Future<Output = Vec<i64>>>>| {
            let sender = sender.clone();
            relm4::spawn_local(async move {
                let ids = request.await;
                sender.input(GlobalSearchMsg::Found { id, kind, ids });
            });
        };

        let client_id = tdlib::client_id();
        let q = query.clone();
        spawn_request(
            Kind::Local,
            Box::pin(async move {
                let chats = functions::search_chats(q, SEARCH_LIMIT, client_id).await;
                chats.map_or_else(|_| Vec::new(), |enums::Chats::Chats(c)| c.chat_ids)
            }),
        );
        let q = query.clone();
        spawn_request(
            Kind::Server,
            Box::pin(async move {
                let chats = functions::search_chats_on_server(q, SEARCH_LIMIT, client_id).await;
                chats.map_or_else(|_| Vec::new(), |enums::Chats::Chats(c)| c.chat_ids)
            }),
        );
        let q = query.clone();
        spawn_request(
            Kind::Public,
            Box::pin(async move {
                let chats = functions::search_public_chats(q, client_id).await;
                chats.map_or_else(|_| Vec::new(), |enums::Chats::Chats(c)| c.chat_ids)
            }),
        );
        spawn_request(
            Kind::Contacts,
            Box::pin(async move {
                let users = functions::search_contacts(query, SEARCH_LIMIT, client_id).await;
                users.map_or_else(|_| Vec::new(), |enums::Users::Users(u)| u.user_ids)
            }),
        );
    }

    /// One page of messages across all chats, from `next_offset`.
    fn request_messages(
        &mut self,
        id: u64,
        filter: SearchMessagesFilter,
        sender: &ComponentSender<Self>,
    ) {
        self.pending = 1;
        let query = self.query.clone();
        let offset = self.next_offset.clone();
        let sender = sender.clone();
        relm4::spawn_local(async move {
            let found = call(functions::search_messages(
                None,
                query,
                offset,
                SEARCH_LIMIT,
                Some(filter),
                None,
                0,
                0,
                tdlib::client_id(),
            ))
            .await;
            match found {
                Ok(FoundMessages::FoundMessages(found)) => {
                    sender.input(GlobalSearchMsg::Messages {
                        id,
                        messages: found.messages,
                        next_offset: found.next_offset,
                    })
                }
                Err(error) => sender.input(GlobalSearchMsg::MessagesFailed {
                    id,
                    error: error.to_string(),
                }),
            }
        });
    }

    fn load_more(&mut self, sender: &ComponentSender<Self>) {
        let Some(filter) = self.tab.filter() else {
            return;
        };
        if self.pending > 0 || self.next_offset.is_empty() || self.query.is_empty() {
            return;
        }

        let id = self.search_id;
        self.request_messages(id, filter, sender);
    }

    fn append_messages(&mut self, messages: Vec<Message>, next_offset: String) {
        let store = self.store.borrow();
        for message in messages {
            let Some(row) = row::message_row(&store, &message, &self.query) else {
                continue;
            };
            self.results.append(&row);
            self.hits.push(message);
        }
        self.next_offset = next_offset;
    }

    fn fill(&mut self) {
        if self.tab != SearchTab::Chats {
            return;
        }

        let store = self.store.borrow();
        let local = collect::local_matches(&store, &self.list, &self.query);
        let found = collect::collect(
            &Answers {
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
            if let Some(row) = row::row(&store, item) {
                self.results.append(&row);
                entries.push(item);
            }
        }
        *self.entries.borrow_mut() = entries;
    }

    fn open_result(&self, index: usize, sender: &ComponentSender<Self>) {
        if self.tab != SearchTab::Chats {
            if let Some(message) = self.hits.get(index) {
                let _ = sender.output(GlobalSearchOutput::OpenMessage {
                    chat_id: message.chat_id,
                    message_id: message.id,
                });
            }
            return;
        }

        let Some(&Found { id, is_user, .. }) = self.entries.borrow().get(index) else {
            return;
        };

        if !is_user {
            let _ = sender.output(GlobalSearchOutput::Open(id));
            return;
        }

        let sender = sender.clone();
        relm4::spawn(async move {
            match call(functions::create_private_chat(
                id,
                false,
                tdlib::client_id(),
            ))
            .await
            {
                Ok(enums::Chat::Chat(chat)) => {
                    let _ = sender.output(GlobalSearchOutput::Open(chat.id));
                }
                Err(error) => {
                    let _ = sender.output(GlobalSearchOutput::Toast(error.to_string()));
                }
            }
        });
    }
}
