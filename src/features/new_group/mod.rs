use gettextrs::gettext;
use std::collections::HashSet;

use relm4::adw::prelude::*;
use relm4::{Component, ComponentParts, ComponentSender, Sender, adw, gtk};
use tdlib_rs::enums;
use tdlib_rs::functions;
use tdlib_rs::types::User;

use crate::components::chat_tile::{ChatTile, ChatTileData, TileLayout};
use crate::features::contacts::load::{self, Fetched};
use crate::libs::tdlib::{self, TdError, call};
use crate::modules::store::{SharedStore, user_name};

const DIALOG_WIDTH: i32 = 360;
const DIALOG_HEIGHT: i32 = 480;
/// The group's own auto-delete timer; 0 turns it off.
const NO_AUTO_DELETE: i32 = 0;
const MEMBER_TILE: TileLayout = TileLayout {
    avatar_size: 48,
    row_spacing: 4,
    has_subtitle: true,
    is_heading: true,
    has_online_dot: true,
};

pub struct NewGroup {
    store: SharedStore,
    members: Vec<Member>,
    /// User ids in the order they were picked.
    picked: Vec<i64>,
    title: String,
    is_creating: bool,
}

struct Member {
    user_id: i64,
    name: String,
    row: gtk::ListBoxRow,
    check: gtk::CheckButton,
}

#[derive(Debug)]
pub enum NewGroupMsg {
    Open,
    Loaded(Result<Fetched, TdError>),
    Search(String),
    Pick { user_id: i64, is_picked: bool },
    Title(String),
    Next,
    Cancel,
    Create,
    Created(Result<i64, TdError>),
}

#[derive(Debug)]
pub enum NewGroupOutput {
    Created(i64),
    Toast(String),
}

#[relm4::component(pub)]
impl Component for NewGroup {
    type Init = SharedStore;
    type Input = NewGroupMsg;
    type Output = NewGroupOutput;
    type CommandOutput = ();

    view! {
        adw::Dialog {
            set_content_width: DIALOG_WIDTH,
            set_content_height: DIALOG_HEIGHT,

            #[wrap(Some)]
            #[name = "navigation"]
            set_child = &adw::NavigationView {
                add = &adw::NavigationPage {
                    set_title: &gettext("New Group"),
                    #[wrap(Some)]
                    set_child = &adw::ToolbarView {
                        add_top_bar = &adw::HeaderBar {
                            pack_start = &gtk::Button {
                                set_label: &gettext("Cancel"),
                                connect_clicked[sender] => move |_| sender.input(NewGroupMsg::Cancel),
                            },
                            pack_end = &gtk::Button {
                                set_label: &gettext("Next"),
                                add_css_class: "suggested-action",
                                #[watch]
                                set_sensitive: !model.picked.is_empty(),
                                connect_clicked[sender] => move |_| sender.input(NewGroupMsg::Next),
                            },
                        },

                        #[name = "search"]
                        add_top_bar = &gtk::SearchEntry {
                            set_placeholder_text: Some(&gettext("Search contacts")),
                            set_margin_start: 12,
                            set_margin_end: 12,
                            set_margin_bottom: 8,
                            connect_search_changed[sender] => move |entry| {
                                sender.input(NewGroupMsg::Search(entry.text().into()));
                            },
                        },

                        #[wrap(Some)]
                        set_content = &gtk::Box {
                            set_orientation: gtk::Orientation::Vertical,

                            gtk::ScrolledWindow {
                                set_hscrollbar_policy: gtk::PolicyType::Automatic,
                                set_vscrollbar_policy: gtk::PolicyType::Never,
                                #[watch]
                                set_visible: !model.picked.is_empty(),

                                #[wrap(Some)]
                                #[name = "chips"]
                                set_child = &gtk::Box {
                                    set_spacing: 8,
                                    set_margin_start: 12,
                                    set_margin_end: 12,
                                    set_margin_top: 8,
                                    set_margin_bottom: 8,
                                },
                            },

                            gtk::ScrolledWindow {
                                set_vexpand: true,
                                set_hscrollbar_policy: gtk::PolicyType::Never,

                                #[wrap(Some)]
                                #[name = "list"]
                                set_child = &gtk::ListBox {
                                    set_selection_mode: gtk::SelectionMode::None,
                                    add_css_class: "boxed-list",
                                    set_margin_start: 12,
                                    set_margin_end: 12,
                                    set_margin_bottom: 12,
                                },
                            },
                        },
                    },
                },

                #[name = "name_page"]
                add = &adw::NavigationPage {
                    set_title: &gettext("New Group"),
                    #[wrap(Some)]
                    set_child = &adw::ToolbarView {
                        add_top_bar = &adw::HeaderBar {
                            pack_end = &gtk::Button {
                                set_label: &gettext("Create"),
                                add_css_class: "suggested-action",
                                #[watch]
                                set_sensitive: !model.title.trim().is_empty() && !model.is_creating,
                                connect_clicked[sender] => move |_| sender.input(NewGroupMsg::Create),
                            },
                        },

                        #[wrap(Some)]
                        set_content = &adw::PreferencesPage {
                            add = &adw::PreferencesGroup {
                                #[name = "title_row"]
                                add = &adw::EntryRow {
                                    set_title: &gettext("Group Name"),
                                    connect_changed[sender] => move |row| {
                                        sender.input(NewGroupMsg::Title(row.text().into()));
                                    },
                                },
                            },
                        },
                    },
                },
            },
        }
    }

    fn init(
        store: SharedStore,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let model = NewGroup {
            store,
            members: Vec::new(),
            picked: Vec::new(),
            title: String::new(),
            is_creating: false,
        };
        let widgets = view_output!();

        ComponentParts { model, widgets }
    }

    fn update_with_view(
        &mut self,
        widgets: &mut Self::Widgets,
        msg: NewGroupMsg,
        sender: ComponentSender<Self>,
        root: &Self::Root,
    ) {
        match msg {
            NewGroupMsg::Open => {
                widgets.navigation.pop();
                widgets.search.set_text("");
                widgets.title_row.set_text("");
                while let Some(row) = widgets.list.first_child() {
                    widgets.list.remove(&row);
                }
                self.members.clear();
                self.picked.clear();
                self.show_chips(&widgets.chips);
                self.is_creating = false;

                let known: HashSet<i64> = self.store.borrow().users.keys().copied().collect();
                relm4::spawn(async move {
                    let fetched = load::fetch(known).await;
                    sender.input(NewGroupMsg::Loaded(fetched));
                });
            }
            NewGroupMsg::Loaded(Ok(fetched)) => {
                let ids = load::cache(&self.store, fetched);
                let store = self.store.borrow();
                self.members = ids
                    .iter()
                    .filter_map(|id| store.users.get(id))
                    .map(|user| member(user, sender.input_sender()))
                    .collect();
                for member in &self.members {
                    widgets.list.append(&member.row);
                }
            }
            NewGroupMsg::Loaded(Err(error)) => {
                let _ = sender.output(NewGroupOutput::Toast(error.to_string()));
            }
            NewGroupMsg::Search(text) => {
                let query = text.trim().to_lowercase();
                for member in &self.members {
                    member
                        .row
                        .set_visible(member.name.to_lowercase().contains(&query));
                }
            }
            NewGroupMsg::Pick { user_id, is_picked } => {
                self.picked.retain(|&id| id != user_id);
                if is_picked {
                    self.picked.push(user_id);
                }
                self.show_chips(&widgets.chips);
            }
            NewGroupMsg::Title(title) => self.title = title,
            NewGroupMsg::Next => widgets.navigation.push(&widgets.name_page),
            NewGroupMsg::Cancel => {
                root.close();
            }
            NewGroupMsg::Create => {
                self.is_creating = true;
                let user_ids = self.picked.clone();
                let title = self.title.trim().to_owned();
                relm4::spawn(async move {
                    let created = call(functions::create_new_basic_group_chat(
                        user_ids,
                        title,
                        NO_AUTO_DELETE,
                        tdlib::client_id(),
                    ))
                    .await
                    .map(
                        |enums::CreatedBasicGroupChat::CreatedBasicGroupChat(created)| {
                            created.chat_id
                        },
                    );
                    sender.input(NewGroupMsg::Created(created));
                });
            }
            NewGroupMsg::Created(Ok(chat_id)) => {
                self.is_creating = false;
                root.close();
                let _ = sender.output(NewGroupOutput::Created(chat_id));
            }
            NewGroupMsg::Created(Err(error)) => {
                self.is_creating = false;
                let _ = sender.output(NewGroupOutput::Toast(error.to_string()));
            }
        }
    }
}

impl NewGroup {
    /// One chip per picked member; a chip's click unchecks its row.
    fn show_chips(&self, chips: &gtk::Box) {
        while let Some(chip) = chips.first_child() {
            chips.remove(&chip);
        }

        for user_id in &self.picked {
            let Some(member) = self
                .members
                .iter()
                .find(|member| member.user_id == *user_id)
            else {
                continue;
            };
            let chip = gtk::Button::builder()
                .label(member.name.as_str())
                .css_classes(["pill"])
                .build();
            let check = member.check.clone();
            chip.connect_clicked(move |_| check.set_active(false));
            chips.append(&chip);
        }
    }
}

fn member(user: &User, input: &Sender<NewGroupMsg>) -> Member {
    let tile = ChatTile::new(MEMBER_TILE);
    tile.bind(&ChatTileData::from_user(user));

    let check = gtk::CheckButton::builder().child(&tile.root).build();
    let user_id = user.id;
    let input = input.clone();
    check.connect_toggled(move |check| {
        input.emit(NewGroupMsg::Pick {
            user_id,
            is_picked: check.is_active(),
        });
    });

    let row = gtk::ListBoxRow::builder().child(&check).build();
    Member {
        user_id,
        name: user_name(user),
        row,
        check,
    }
}
