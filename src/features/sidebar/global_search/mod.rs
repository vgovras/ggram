mod collect;
mod row;

use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

use relm4::adw::prelude::*;
use relm4::gtk::glib;
use relm4::{ComponentParts, ComponentSender, SimpleComponent, adw, gtk};
use tdlib_rs::enums::{self, ChatList};
use tdlib_rs::functions;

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
    /// Bumped by every query and by `Clear`: answers for an older id are dropped.
    search_id: u64,
    pending: u8,
    found_local: Vec<i64>,
    found_server: Vec<i64>,
    found_public: Vec<i64>,
    found_contacts: Vec<i64>,
    results: gtk::ListBox,
    entries: Entries,
}

#[derive(Debug)]
pub enum GlobalSearchMsg {
    Query(String),
    /// The chat list switched between the main list and the archive.
    ShowList(ChatList),
    Clear,
    Activate,
    FocusFirst,
    Run(u64),
    Found {
        id: u64,
        kind: Kind,
        ids: Vec<i64>,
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
    Toast(String),
}

#[relm4::component(pub)]
impl SimpleComponent for GlobalSearch {
    type Init = SharedStore;
    type Input = GlobalSearchMsg;
    type Output = GlobalSearchOutput;

    view! {
        gtk::Overlay {
            set_hexpand: true,
            set_vexpand: true,

            gtk::ScrolledWindow {
                set_hscrollbar_policy: gtk::PolicyType::Never,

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
                set_icon_name: Some("system-search-symbolic"),
                set_title: "No Results Found",
                set_description: Some("Try a different search"),
                add_css_class: "compact",
                #[watch]
                set_visible: model.is_empty(),
            },

            add_overlay = &adw::Spinner {
                #[watch]
                set_visible: model.is_loading(),
            },
        }
    }

    fn init(
        store: SharedStore,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let results = gtk::ListBox::new();
        let entries = Entries::default();
        row::set_headers(&results, &entries);

        let model = GlobalSearch {
            store,
            list: ChatList::Main,
            query: String::new(),
            search_id: 0,
            pending: 0,
            found_local: Vec::new(),
            found_server: Vec::new(),
            found_public: Vec::new(),
            found_contacts: Vec::new(),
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
            GlobalSearchMsg::OpenResult(index) => self.open_result(index, &sender),
        }
    }
}

impl GlobalSearch {
    fn is_empty(&self) -> bool {
        !self.query.is_empty() && self.pending == 0 && self.entries.borrow().is_empty()
    }

    fn is_loading(&self) -> bool {
        self.pending > 0 && self.entries.borrow().is_empty()
    }

    fn reset(&mut self) {
        self.search_id += 1;
        self.pending = 0;
        self.found_local.clear();
        self.found_server.clear();
        self.found_public.clear();
        self.found_contacts.clear();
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

    fn run(&mut self, id: u64, sender: &ComponentSender<Self>) {
        if id != self.search_id || self.query.is_empty() {
            return;
        }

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

    fn fill(&mut self) {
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
