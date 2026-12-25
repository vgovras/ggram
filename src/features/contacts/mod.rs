pub mod load;

use gettextrs::gettext;
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use relm4::adw::prelude::*;
use relm4::typed_view::list::{RelmListItem, TypedListView};
use relm4::{Component, ComponentParts, ComponentSender, adw, gtk};
use tdlib_rs::enums;
use tdlib_rs::functions;

use crate::components::chat_tile::{ChatTile, ChatTileData, TileLayout, skeleton_rows};
use crate::libs::tdlib::{self, TdError, call};
use crate::modules::store::SharedStore;
use load::Fetched;

pub struct ContactRow {
    id: i64,
    tile: ChatTileData,
}

impl RelmListItem for ContactRow {
    type Root = gtk::Box;
    type Widgets = ChatTile;

    fn setup(_item: &gtk::ListItem) -> (gtk::Box, ChatTile) {
        let tile = ChatTile::new(TileLayout {
            avatar_size: 48,
            row_spacing: 4,
            has_subtitle: true,
            is_heading: true,
            has_online_dot: false,
        });

        (tile.root.clone(), tile)
    }

    fn bind(&mut self, tile: &mut ChatTile, _root: &mut gtk::Box) {
        tile.bind(&self.tile);
        if self.tile.is_online {
            tile.subtitle.add_css_class("online-status");
        } else {
            tile.subtitle.remove_css_class("online-status");
        }
    }
}

pub struct Contacts {
    store: SharedStore,
    list: TypedListView<ContactRow, gtk::SingleSelection>,
    /// Shared with the list's filter: the lowercase search text.
    query: Rc<RefCell<String>>,
    is_loaded: bool,
    has_contacts: bool,
}

#[derive(Debug)]
pub enum ContactsMsg {
    Load,
    Loaded(Result<Fetched, TdError>),
    Search(String),
    Activate(u32),
    Activated(Result<i64, TdError>),
    Clear,
}

#[derive(Debug)]
pub enum ContactsOutput {
    /// The private chat with a contact, created if needed.
    Open(i64),
    NewGroup,
    Toast(String),
}

#[relm4::component(pub)]
impl Component for Contacts {
    type Init = SharedStore;
    type Input = ContactsMsg;
    type Output = ContactsOutput;
    type CommandOutput = ();

    view! {
        adw::ToolbarView {
            add_top_bar = &adw::HeaderBar {
                #[wrap(Some)]
                set_title_widget = &adw::WindowTitle::new(&gettext("Contacts"), "") {},

                pack_end = &gtk::Button {
                    set_icon_name: "ggram-person-add-symbolic",
                    set_valign: gtk::Align::Center,
                    add_css_class: "flat",
                    set_tooltip_text: Some(&gettext("Add Contact")),
                    update_property: &[gtk::accessible::Property::Label(&gettext("Add Contact"))],
                    connect_clicked[sender] => move |_| {
                        sender.output_sender().emit(ContactsOutput::Toast(not_implemented()));
                    },
                },
            },

            #[name = "search"]
            add_top_bar = &gtk::SearchEntry {
                set_placeholder_text: Some(&gettext("Search contacts")),
                set_margin_start: 12,
                set_margin_end: 12,
                set_margin_bottom: 8,
                connect_search_changed[sender] => move |entry| {
                    sender.input(ContactsMsg::Search(entry.text().into()));
                },
            },

            #[wrap(Some)]
            set_content = &gtk::Stack {
                add_named[Some("list")] = &gtk::ScrolledWindow {
                    set_hscrollbar_policy: gtk::PolicyType::Never,

                    gtk::Box {
                        set_orientation: gtk::Orientation::Vertical,

                        gtk::ListBox {
                            add_css_class: "navigation-sidebar",
                            add_css_class: "contact-actions",
                            set_selection_mode: gtk::SelectionMode::None,
                            connect_row_activated[sender] => move |_, row| {
                                let output = if row.index() == 0 {
                                    ContactsOutput::NewGroup
                                } else {
                                    ContactsOutput::Toast(not_implemented())
                                };
                                sender.output_sender().emit(output);
                            },

                            append = &action_row("ggram-users-symbolic", &gettext("New Group")),
                            append = &action_row("ggram-send-symbolic", &gettext("Invite Friends")),
                        },

                        gtk::Label {
                            set_label: &gettext("Sorted by Name"),
                            set_xalign: 0.0,
                            add_css_class: "contacts-section",
                            #[watch]
                            set_visible: model.has_contacts,
                        },

                        skeleton_rows() -> gtk::Box {
                            #[watch]
                            set_visible: !model.is_loaded,
                        },

                        #[local_ref]
                        list_view -> gtk::ListView {
                            add_css_class: "navigation-sidebar",
                            set_single_click_activate: true,
                            set_vexpand: true,
                            #[watch]
                            set_visible: model.is_loaded,
                            connect_activate[sender] => move |_, position| {
                                sender.input(ContactsMsg::Activate(position));
                            },
                        },
                    },
                },

                add_named[Some("empty")] = &adw::StatusPage {
                    set_icon_name: Some("ggram-users-symbolic"),
                    set_title: &gettext("No Contacts"),
                    set_description: Some(&gettext("Contacts you add in Telegram appear here")),
                },

                #[watch]
                set_visible_child_name: if model.is_loaded && !model.has_contacts {
                    "empty"
                } else {
                    "list"
                },
            },
        }
    }

    fn init(
        store: SharedStore,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let query = Rc::new(RefCell::new(String::new()));
        let filter_query = query.clone();
        let mut list = TypedListView::<ContactRow, gtk::SingleSelection>::new();
        list.add_filter(move |row| {
            row.tile
                .title
                .to_lowercase()
                .contains(filter_query.borrow().as_str())
        });
        list.selection_model.set_autoselect(false);

        let model = Contacts {
            store,
            list,
            query,
            is_loaded: false,
            has_contacts: false,
        };
        let list_view = &model.list.view;
        let widgets = view_output!();

        ComponentParts { model, widgets }
    }

    fn update_with_view(
        &mut self,
        widgets: &mut Self::Widgets,
        msg: ContactsMsg,
        sender: ComponentSender<Self>,
        _root: &Self::Root,
    ) {
        let view_sender = sender.clone();
        match msg {
            ContactsMsg::Load => {
                let known: HashSet<i64> = self.store.borrow().users.keys().copied().collect();
                relm4::spawn(async move {
                    let fetched = load::fetch(known).await;
                    sender.input(ContactsMsg::Loaded(fetched));
                });
            }
            ContactsMsg::Loaded(Ok(fetched)) => {
                let ids = load::cache(&self.store, fetched);
                self.is_loaded = true;
                self.has_contacts = !ids.is_empty();

                self.list.clear();
                let store = self.store.borrow();
                self.list
                    .extend_from_iter(ids.iter().filter_map(|id| store.users.get(id)).map(
                        |user| ContactRow {
                            id: user.id,
                            tile: ChatTileData::from_user(user),
                        },
                    ));
            }
            ContactsMsg::Loaded(Err(error)) => {
                self.is_loaded = true;
                let _ = sender.output(ContactsOutput::Toast(error.to_string()));
            }
            ContactsMsg::Search(text) => {
                *self.query.borrow_mut() = text.trim().to_lowercase();
                self.list.notify_filter_changed(0);
            }
            ContactsMsg::Activate(position) => {
                let Some(user_id) = self.list.get_visible(position).map(|item| item.borrow().id)
                else {
                    return;
                };
                relm4::spawn(async move {
                    let chat = call(functions::create_private_chat(
                        user_id,
                        false,
                        tdlib::client_id(),
                    ))
                    .await
                    .map(|enums::Chat::Chat(chat)| chat.id);
                    sender.input(ContactsMsg::Activated(chat));
                });
            }
            ContactsMsg::Activated(Ok(chat_id)) => {
                let _ = sender.output(ContactsOutput::Open(chat_id));
            }
            ContactsMsg::Activated(Err(error)) => {
                let _ = sender.output(ContactsOutput::Toast(error.to_string()));
            }
            ContactsMsg::Clear => {
                self.list.clear();
                self.is_loaded = false;
                self.has_contacts = false;
                widgets.search.set_text("");
            }
        }
        // `update_with_view` replaces the generated view update: without this the
        // `#[watch]` setters (the skeleton rows, the empty page) never run.
        self.update_view(widgets, view_sender);
    }
}

fn not_implemented() -> String {
    gettext("Not implemented yet")
}

/// A design row above the contacts: an accent icon in a tinted circle and an accent label.
fn action_row(icon: &str, label: &str) -> gtk::ListBoxRow {
    let icon = gtk::Image::builder()
        .icon_name(icon)
        .pixel_size(16)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .hexpand(true)
        .build();
    let circle = gtk::Box::builder()
        .css_classes(["contact-action-icon"])
        .valign(gtk::Align::Center)
        .hexpand(false)
        .build();
    circle.set_size_request(44, 44);
    circle.append(&icon);
    let label = gtk::Label::builder()
        .label(label)
        .css_classes(["contact-action-label"])
        .xalign(0.0)
        .build();
    let content = gtk::Box::builder().spacing(12).build();
    content.append(&circle);
    content.append(&label);
    gtk::ListBoxRow::builder().child(&content).build()
}
