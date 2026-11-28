mod chat_list;
mod folders;
mod global_search;
mod nav;
mod row_actions;

use gettextrs::gettext;
use relm4::adw::prelude::*;
use relm4::gtk::glib;
use relm4::{
    Component, ComponentController, ComponentParts, ComponentSender, Controller, SimpleComponent,
    adw, gtk,
};
use tdlib_rs::enums::ChatList as TdChatList;

use crate::features::contacts::{Contacts, ContactsMsg, ContactsOutput};
use crate::features::settings::{Settings, SettingsMsg, SettingsOutput};
use crate::modules::store::SharedStore;
use chat_list::{ChatList, ChatListMsg, ChatListOutput};
use folders::{Folders, FoldersMsg, FoldersOutput};
use global_search::{GlobalSearch, GlobalSearchMsg, GlobalSearchOutput};
use nav::{Page, PageButtons};

/// The icon rail at the sidebar's start; the chat list keeps the rest of the sidebar's width.
const RAIL_WIDTH: i32 = 56;

#[derive(Debug)]
pub enum SelectDirection {
    Next,
    Previous,
}

pub struct Sidebar {
    chat_list: Controller<ChatList>,
    folders: Controller<Folders>,
    search: Controller<GlobalSearch>,
    contacts: Controller<Contacts>,
    settings: Controller<Settings>,
    rail: PageButtons,
    bottom_bar: PageButtons,
    page: Page,
    is_collapsed: bool,
    query: String,
    is_searching: bool,
    connection: Option<String>,
    is_archive_shown: bool,
    /// The main list or the folder picked in the tabs; the archive shows instead while open.
    list: TdChatList,
}

#[derive(Debug)]
pub enum SidebarMsg {
    Changed(i64),
    FoldersChanged,
    SelectList(TdChatList),
    Restore(Option<i64>),
    Loaded,
    Show(i64),
    Unselect,
    Select(SelectDirection),
    ShowArchive(bool),
    ShowPage(Page),
    Collapsed(bool),
    NewGroup,
    Clear,
    Connection(Option<String>),
    SetSearching(bool),
    Search(String),
    OpenFound(i64),
    OpenMessage { chat_id: i64, message_id: i64 },
    Toast(String),
}

#[derive(Debug)]
pub enum SidebarOutput {
    Open(i64),
    OpenMessage { chat_id: i64, message_id: i64 },
    Restore(i64),
    NewGroup,
    Toast(String),
}

#[relm4::component(pub)]
impl SimpleComponent for Sidebar {
    type Init = SharedStore;
    type Input = SidebarMsg;
    type Output = SidebarOutput;

    view! {
        gtk::Box {
            set_orientation: gtk::Orientation::Vertical,

            gtk::Box {
                set_vexpand: true,

                #[name = "rail"]
                gtk::Box {
                    set_width_request: RAIL_WIDTH,
                    set_margin_top: 12,
                    #[watch]
                    set_visible: !model.is_collapsed,
                },

                // No transition: opacity animations on large widgets drop frames.
                // Not homogeneous: only the shown page is measured on a resize.
                gtk::Stack {
                    set_hexpand: true,
                    set_hhomogeneous: false,
                    set_vhomogeneous: false,
                    set_transition_type: gtk::StackTransitionType::None,

                    add_named[Some("chats")] = &adw::ToolbarView {
                        add_top_bar = &adw::HeaderBar {
                            #[wrap(Some)]
                            set_title_widget = &adw::WindowTitle::new(&gettext("Chats"), "") {
                                #[watch]
                                set_title: &if model.is_archive_shown { gettext("Archived Chats") } else { gettext("Chats") },
                            },

                            pack_start = &gtk::Button {
                                set_icon_name: "document-edit-symbolic",
                                set_tooltip_text: Some(&gettext("New Message")),
                                update_property: &[gtk::accessible::Property::Label(&gettext("New Message"))],
                                set_sensitive: false,
                            },

                            pack_end = &gtk::MenuButton {
                                set_icon_name: "open-menu-symbolic",
                                set_tooltip_text: Some(&gettext("Main Menu")),
                                update_property: &[gtk::accessible::Property::Label(&gettext("Main Menu"))],
                                set_primary: true,
                                set_menu_model: Some(&primary_menu()),
                            },

                            pack_end = &gtk::ToggleButton {
                                set_icon_name: "system-search-symbolic",
                                set_tooltip_text: Some(&gettext("Search")),
                                update_property: &[gtk::accessible::Property::Label(&gettext("Search"))],
                                #[watch]
                                set_active: model.is_searching,
                                connect_toggled[sender] => move |button| {
                                    sender.input(SidebarMsg::SetSearching(button.is_active()));
                                },
                            },
                        },

                        add_top_bar = &adw::Banner {
                            #[watch]
                            set_title: model.connection.as_deref().unwrap_or_default(),
                            #[watch]
                            set_revealed: model.connection.is_some(),
                        },

                        #[name = "search_bar"]
                        add_top_bar = &gtk::SearchBar {
                            #[watch]
                            set_search_mode: model.is_searching,
                            connect_search_mode_enabled_notify[sender] => move |bar| {
                                sender.input(SidebarMsg::SetSearching(bar.is_search_mode()));
                            },

                            #[wrap(Some)]
                            #[name = "search_entry"]
                            set_child = &gtk::SearchEntry {
                                set_placeholder_text: Some(&gettext("Search chats")),
                                set_hexpand: true,
                                connect_search_changed[sender] => move |entry| {
                                    sender.input(SidebarMsg::Search(entry.text().into()));
                                },
                                connect_activate[search_sender] => move |_| search_sender.emit(GlobalSearchMsg::Activate),
                            },
                        },

                        // No transition: opacity animations on large widgets drop frames.
                        #[wrap(Some)]
                        set_content = &gtk::Stack {
                            set_transition_type: gtk::StackTransitionType::None,

                            #[name = "chats_page"]
                            add_named[Some("chats")] = &gtk::Box {
                                set_orientation: gtk::Orientation::Vertical,
                            },

                            #[name = "results_page"]
                            add_named[Some("results")] = &gtk::Box {},

                            #[watch]
                            set_visible_child_name: if model.query.is_empty() { "chats" } else { "results" },
                        },
                    },

                    add_named: (model.contacts.widget(), Some("contacts")),

                    add_named: (model.settings.widget(), Some("settings")),

                    #[watch]
                    set_visible_child_name: model.page.stack_name(),
                },
            },

            #[name = "bottom_bar"]
            gtk::Box {
                #[watch]
                set_visible: model.is_collapsed,
            },
        }
    }

    fn init(
        store: SharedStore,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let chat_list =
            ChatList::builder()
                .launch(store.clone())
                .forward(sender.output_sender(), |output| match output {
                    ChatListOutput::Open(chat_id) => SidebarOutput::Open(chat_id),
                    ChatListOutput::Restore(chat_id) => SidebarOutput::Restore(chat_id),
                    ChatListOutput::Toast(text) => SidebarOutput::Toast(text),
                });
        let folders =
            Folders::builder()
                .launch(store.clone())
                .forward(sender.input_sender(), |output| match output {
                    FoldersOutput::Select(list) => SidebarMsg::SelectList(list),
                });
        let contacts =
            Contacts::builder()
                .launch(store.clone())
                .forward(sender.input_sender(), |output| match output {
                    ContactsOutput::Open(chat_id) => SidebarMsg::OpenFound(chat_id),
                    ContactsOutput::NewGroup => SidebarMsg::NewGroup,
                    ContactsOutput::Toast(text) => SidebarMsg::Toast(text),
                });
        let settings =
            Settings::builder()
                .launch(store.clone())
                .forward(sender.input_sender(), |output| match output {
                    SettingsOutput::Toast(text) => SidebarMsg::Toast(text),
                });
        let search =
            GlobalSearch::builder()
                .launch(store)
                .forward(sender.input_sender(), |output| match output {
                    GlobalSearchOutput::Open(chat_id) => SidebarMsg::OpenFound(chat_id),
                    GlobalSearchOutput::OpenMessage {
                        chat_id,
                        message_id,
                    } => SidebarMsg::OpenMessage {
                        chat_id,
                        message_id,
                    },
                    GlobalSearchOutput::Toast(text) => SidebarMsg::Toast(text),
                });

        let input = sender.input_sender().clone();
        let pick_page = move |page| input.emit(SidebarMsg::ShowPage(page));
        let rail = PageButtons::new(gtk::Orientation::Vertical, pick_page.clone());
        let bottom_bar = PageButtons::new(gtk::Orientation::Horizontal, pick_page);

        let model = Sidebar {
            chat_list,
            folders,
            search,
            contacts,
            settings,
            rail,
            bottom_bar,
            page: Page::Chats,
            is_collapsed: false,
            query: String::new(),
            is_searching: false,
            connection: None,
            is_archive_shown: false,
            list: TdChatList::Main,
        };
        let search_sender = model.search.sender().clone();
        let widgets = view_output!();
        widgets.rail.append(&model.rail.root);
        widgets.bottom_bar.append(&model.bottom_bar.root);
        widgets.chats_page.append(model.folders.widget());
        widgets.chats_page.append(model.chat_list.widget());
        widgets.results_page.append(model.search.widget());

        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key != gtk::gdk::Key::Down {
                return glib::Propagation::Proceed;
            }
            search_sender.emit(GlobalSearchMsg::FocusFirst);
            glib::Propagation::Stop
        });
        widgets.search_entry.add_controller(keys);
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

    fn update(&mut self, msg: SidebarMsg, sender: ComponentSender<Self>) {
        match msg {
            SidebarMsg::Changed(chat_id) => self.chat_list.emit(ChatListMsg::Changed(chat_id)),
            SidebarMsg::FoldersChanged => {
                self.folders.emit(FoldersMsg::Refresh);
                self.settings.emit(SettingsMsg::FoldersChanged);
            }
            SidebarMsg::SelectList(list) => {
                if self.list != list {
                    self.list = list;
                    self.show_list();
                }
            }
            SidebarMsg::Restore(chat_id) => self.chat_list.emit(ChatListMsg::Restore(chat_id)),
            SidebarMsg::Loaded => self.chat_list.emit(ChatListMsg::Loaded),
            SidebarMsg::Show(chat_id) => {
                self.show_page(Page::Chats);
                self.chat_list.emit(ChatListMsg::Show(chat_id));
            }
            SidebarMsg::Unselect => self.chat_list.emit(ChatListMsg::Unselect),
            SidebarMsg::Select(direction) => self.chat_list.emit(ChatListMsg::Select(direction)),
            SidebarMsg::ShowArchive(is_shown) => {
                self.is_archive_shown = is_shown;
                self.folders.emit(FoldersMsg::ArchiveShown(is_shown));
                self.show_list();
            }
            SidebarMsg::ShowPage(page) => self.show_page(page),
            SidebarMsg::Collapsed(is_collapsed) => self.is_collapsed = is_collapsed,
            SidebarMsg::NewGroup => {
                let _ = sender.output(SidebarOutput::NewGroup);
            }
            SidebarMsg::Clear => {
                self.query.clear();
                self.is_archive_shown = false;
                self.list = TdChatList::Main;
                self.folders.emit(FoldersMsg::ArchiveShown(false));
                self.folders.emit(FoldersMsg::Clear);
                self.chat_list.emit(ChatListMsg::Clear);
                self.search.emit(GlobalSearchMsg::Clear);
                self.search
                    .emit(GlobalSearchMsg::ShowList(TdChatList::Main));
                self.contacts.emit(ContactsMsg::Clear);
                self.show_page(Page::Chats);
            }
            SidebarMsg::Connection(text) => self.connection = text,
            SidebarMsg::SetSearching(is_searching) => self.is_searching = is_searching,
            SidebarMsg::Search(text) => {
                self.query = text.trim().to_owned();
                self.search.emit(GlobalSearchMsg::Query(text));
            }
            SidebarMsg::OpenFound(chat_id) => {
                self.show_page(Page::Chats);
                self.chat_list.emit(ChatListMsg::OpenChat(chat_id));
            }
            SidebarMsg::OpenMessage {
                chat_id,
                message_id,
            } => {
                let _ = sender.output(SidebarOutput::OpenMessage {
                    chat_id,
                    message_id,
                });
            }
            SidebarMsg::Toast(text) => {
                let _ = sender.output(SidebarOutput::Toast(text));
            }
        }
    }
}

impl Sidebar {
    /// The list the rows and the global search show: the archive while it's open, else the
    /// main list or the picked folder.
    fn shown_list(&self) -> TdChatList {
        if self.is_archive_shown {
            TdChatList::Archive
        } else {
            self.list.clone()
        }
    }

    fn show_list(&self) {
        let list = self.shown_list();
        self.chat_list.emit(ChatListMsg::ShowList(list.clone()));
        self.search.emit(GlobalSearchMsg::ShowList(list));
    }

    fn show_page(&mut self, page: Page) {
        if self.page == page {
            return;
        }

        self.page = page;
        self.rail.show(page);
        self.bottom_bar.show(page);
        match page {
            Page::Contacts => self.contacts.emit(ContactsMsg::Load),
            Page::Settings => self.settings.emit(SettingsMsg::Load),
            Page::Chats => {}
        }
    }
}

fn primary_menu() -> gtk::gio::Menu {
    let menu = gtk::gio::Menu::new();
    menu.append(Some(&gettext("New Group")), Some("win.new-group"));
    menu.append(Some(&gettext("Archived Chats")), Some("win.archived"));
    menu.append(Some(&gettext("Keyboard Shortcuts")), Some("win.shortcuts"));
    menu.append(Some(&gettext("About ggram")), Some("win.about"));

    let account = gtk::gio::Menu::new();
    account.append(Some(&gettext("Log Out")), Some("win.log-out"));
    menu.append_section(None, &account);

    menu
}
