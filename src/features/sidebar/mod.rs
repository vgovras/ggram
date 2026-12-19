mod chat_list;
mod folders;
mod global_search;
mod nav;
mod row_actions;

use std::cell::Cell;
use std::rc::Rc;

use gettextrs::gettext;
use relm4::adw::prelude::*;
use relm4::gtk::glib;
use relm4::{
    Component, ComponentController, ComponentParts, ComponentSender, Controller, SimpleComponent,
    adw, gtk,
};
use tdlib_rs::enums::ChatList as TdChatList;

use crate::components::chat_tile::bind_avatar;
use crate::features::contacts::{Contacts, ContactsMsg, ContactsOutput};
use crate::modules::store::{SharedStore, user_name};
use chat_list::{ChatList, ChatListMsg, ChatListOutput};
use folders::{Folders, FoldersMsg, FoldersOutput};
use global_search::{GlobalSearch, GlobalSearchMsg, GlobalSearchOutput};
use nav::PageButtons;

pub use nav::Page;

/// The icon rail at the sidebar's start; the chat list keeps the rest of the sidebar's width.
const RAIL_WIDTH: i32 = 80;

#[derive(Debug)]
pub enum SelectDirection {
    Next,
    Previous,
}

pub struct Sidebar {
    store: SharedStore,
    chat_list: Controller<ChatList>,
    folders: Controller<Folders>,
    search: Controller<GlobalSearch>,
    contacts: Controller<Contacts>,
    rail: PageButtons,
    bottom_bar: PageButtons,
    /// The rail's own avatar, below the pages; a click opens Settings.
    own_avatar: adw::Avatar,
    own_file: Rc<Cell<i32>>,
    search_entry: gtk::SearchEntry,
    page: Page,
    is_collapsed: bool,
    query: String,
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
    FocusSearch,
    Search(String),
    OpenFound(i64),
    OpenMessage { chat_id: i64, message_id: i64 },
    Toast(String),
}

#[derive(Debug)]
pub enum SidebarOutput {
    Open(i64),
    OpenMessage {
        chat_id: i64,
        message_id: i64,
    },
    Restore(i64),
    NewGroup,
    /// The rail or bottom bar picked a page.
    Page(Page),
    Toast(String),
}

#[relm4::component(pub)]
impl SimpleComponent for Sidebar {
    type Init = SharedStore;
    type Input = SidebarMsg;
    type Output = SidebarOutput;

    view! {
        // The collapsed window's page bar floats over the list, as in the design.
        gtk::Overlay {
            #[watch]
            set_css_classes: if model.is_collapsed { &["collapsed-sidebar"] } else { &[] },

            #[wrap(Some)]
            set_child = &gtk::Box {
                set_vexpand: true,

                #[name = "rail"]
                gtk::Box {
                    set_orientation: gtk::Orientation::Vertical,
                    set_width_request: RAIL_WIDTH,
                    add_css_class: "rail",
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
                            add_css_class: "sidebar-header",
                            #[wrap(Some)]
                            set_title_widget = &adw::WindowTitle::new(&gettext("ggram"), "") {
                                #[watch]
                                set_title: &if model.is_archive_shown { gettext("Archived Chats") } else { gettext("ggram") },
                            },

                            pack_start = &gtk::MenuButton {
                                // Our own: themes like Fluent draw open-menu-symbolic as three dots.
                                set_icon_name: "ggram-menu-symbolic",
                                set_tooltip_text: Some(&gettext("Main Menu")),
                                update_property: &[gtk::accessible::Property::Label(&gettext("Main Menu"))],
                                set_primary: true,
                                set_menu_model: Some(&primary_menu()),
                            },

                            // No private-chat composer exists yet: the pencil starts a group.
                            pack_end = &gtk::Button {
                                set_icon_name: "ggram-edit-symbolic",
                                set_tooltip_text: Some(&gettext("New Group")),
                                update_property: &[gtk::accessible::Property::Label(&gettext("New Group"))],
                                add_css_class: "flat",
                                connect_clicked => SidebarMsg::NewGroup,
                            },
                        },

                        add_top_bar = &adw::Banner {
                            #[watch]
                            set_title: model.connection.as_deref().unwrap_or_default(),
                            #[watch]
                            set_revealed: model.connection.is_some(),
                            // Hidden, not just collapsed: a visible top-bar child adds 6 px of
                            // spacing between the header and the search field.
                            #[watch]
                            set_visible: model.connection.is_some(),
                        },

                        // Always visible, below the header; the entry itself is built in `init`.
                        #[name = "search_box"]
                        add_top_bar = &gtk::Box {
                            set_margin_start: 12,
                            set_margin_end: 12,
                            set_margin_bottom: 6,
                            set_spacing: 6,
                        },

                        // No transition: opacity animations on large widgets drop frames.
                        #[wrap(Some)]
                        set_content = &gtk::Stack {
                            set_hhomogeneous: false,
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

                    // Calls aren't supported (no tgcalls): the page is a placeholder.
                    add_named[Some("calls")] = &adw::ToolbarView {
                        add_top_bar = &adw::HeaderBar {
                            add_css_class: "sidebar-header",
                            #[wrap(Some)]
                            set_title_widget = &adw::WindowTitle::new(&gettext("Calls"), ""),
                        },
                        #[wrap(Some)]
                        set_content = &adw::StatusPage {
                            add_css_class: "status-icon-circle",
                            set_icon_name: Some("ggram-calls-symbolic"),
                            set_title: &gettext("No Calls"),
                            set_description: Some(&gettext("Calls aren't supported yet")),
                        },
                    },

                    #[watch]
                    set_visible_child_name: model.page.stack_name(),
                },
            },

            #[name = "bottom_bar"]
            add_overlay = &gtk::Box {
                add_css_class: "bottom-bar",
                set_valign: gtk::Align::End,
                set_margin_start: 12,
                set_margin_end: 12,
                set_margin_bottom: 12,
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
        let search = GlobalSearch::builder().launch(store.clone()).forward(
            sender.input_sender(),
            |output| match output {
                GlobalSearchOutput::Open(chat_id) => SidebarMsg::OpenFound(chat_id),
                GlobalSearchOutput::OpenMessage {
                    chat_id,
                    message_id,
                } => SidebarMsg::OpenMessage {
                    chat_id,
                    message_id,
                },
                GlobalSearchOutput::Toast(text) => SidebarMsg::Toast(text),
            },
        );

        let input = sender.input_sender().clone();
        let pick_page = move |page| input.emit(SidebarMsg::ShowPage(page));
        let rail = PageButtons::new(gtk::Orientation::Vertical, pick_page.clone());
        let bottom_bar = PageButtons::new(gtk::Orientation::Horizontal, pick_page);

        let own_avatar = adw::Avatar::builder().size(40).build();
        let own_button = gtk::Button::builder()
            .child(&own_avatar)
            .tooltip_text(gettext("Settings"))
            .css_classes(["flat", "circular", "rail-avatar"])
            .halign(gtk::Align::Center)
            .valign(gtk::Align::End)
            .vexpand(true)
            .margin_bottom(12)
            .build();
        let open_settings = sender.input_sender().clone();
        own_button
            .connect_clicked(move |_| open_settings.emit(SidebarMsg::ShowPage(Page::Settings)));

        let search_entry = gtk::SearchEntry::builder()
            .placeholder_text(gettext("Search chats"))
            .hexpand(true)
            .css_classes(["chat-search"])
            .build();
        let cancel_button = gtk::Button::builder()
            .label(gettext("Cancel"))
            .css_classes(["flat", "heading"])
            .visible(false)
            .build();
        let cleared = search_entry.clone();
        cancel_button.connect_clicked(move |_| cleared.set_text(""));
        let changes = sender.input_sender().clone();
        let cancel = cancel_button.clone();
        search_entry.connect_search_changed(move |entry| {
            cancel.set_visible(!entry.text().is_empty());
            changes.emit(SidebarMsg::Search(entry.text().into()));
        });
        let activate = search.sender().clone();
        search_entry.connect_activate(move |_| activate.emit(GlobalSearchMsg::Activate));
        let keys = gtk::EventControllerKey::new();
        let focus_first = search.sender().clone();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key != gtk::gdk::Key::Down {
                return glib::Propagation::Proceed;
            }
            focus_first.emit(GlobalSearchMsg::FocusFirst);
            glib::Propagation::Stop
        });
        search_entry.add_controller(keys);

        let model = Sidebar {
            store,
            chat_list,
            folders,
            search,
            contacts,
            rail,
            bottom_bar,
            own_avatar,
            own_file: Rc::default(),
            search_entry,
            page: Page::Chats,
            is_collapsed: false,
            query: String::new(),
            connection: None,
            is_archive_shown: false,
            list: TdChatList::Main,
        };
        let widgets = view_output!();
        widgets.rail.append(&model.rail.root);
        widgets.rail.append(&own_button);
        widgets.bottom_bar.append(&model.bottom_bar.root);
        widgets.search_box.append(&model.search_entry);
        widgets.search_box.append(&cancel_button);
        widgets.chats_page.append(model.folders.widget());
        widgets.chats_page.append(model.chat_list.widget());
        widgets.results_page.append(model.search.widget());
        model.refresh_rail();

        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: SidebarMsg, sender: ComponentSender<Self>) {
        match msg {
            SidebarMsg::Changed(chat_id) => {
                self.chat_list.emit(ChatListMsg::Changed(chat_id));
                self.refresh_rail();
            }
            SidebarMsg::FoldersChanged => {
                self.folders.emit(FoldersMsg::Refresh);
            }
            SidebarMsg::SelectList(list) => {
                if self.list != list {
                    self.list = list;
                    self.show_list();
                }
            }
            SidebarMsg::Restore(chat_id) => self.chat_list.emit(ChatListMsg::Restore(chat_id)),
            SidebarMsg::Loaded => {
                self.chat_list.emit(ChatListMsg::Loaded);
                self.refresh_rail();
            }
            SidebarMsg::Show(chat_id) => {
                self.show_page(Page::Chats, &sender);
                self.chat_list.emit(ChatListMsg::Show(chat_id));
            }
            SidebarMsg::Unselect => self.chat_list.emit(ChatListMsg::Unselect),
            SidebarMsg::Select(direction) => self.chat_list.emit(ChatListMsg::Select(direction)),
            SidebarMsg::ShowArchive(is_shown) => {
                self.is_archive_shown = is_shown;
                self.folders.emit(FoldersMsg::ArchiveShown(is_shown));
                self.show_list();
            }
            SidebarMsg::ShowPage(page) => self.show_page(page, &sender),
            SidebarMsg::Collapsed(is_collapsed) => self.is_collapsed = is_collapsed,
            SidebarMsg::NewGroup => {
                let _ = sender.output(SidebarOutput::NewGroup);
            }
            SidebarMsg::Clear => {
                self.query.clear();
                self.search_entry.set_text("");
                self.is_archive_shown = false;
                self.list = TdChatList::Main;
                self.folders.emit(FoldersMsg::ArchiveShown(false));
                self.folders.emit(FoldersMsg::Clear);
                self.chat_list.emit(ChatListMsg::Clear);
                self.search.emit(GlobalSearchMsg::Clear);
                self.search
                    .emit(GlobalSearchMsg::ShowList(TdChatList::Main));
                self.contacts.emit(ContactsMsg::Clear);
                self.show_page(Page::Chats, &sender);
            }
            SidebarMsg::Connection(text) => self.connection = text,
            SidebarMsg::FocusSearch => {
                self.search_entry.grab_focus();
            }
            SidebarMsg::Search(text) => {
                self.query = text.trim().to_owned();
                self.search.emit(GlobalSearchMsg::Query(text));
            }
            SidebarMsg::OpenFound(chat_id) => {
                self.show_page(Page::Chats, &sender);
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
    /// The rail's Chats badge and own avatar, from the store. Runs on every chat change, so
    /// the avatar follows a new photo of the user as well.
    fn refresh_rail(&self) {
        let store = self.store.borrow();
        let unread = store.unread_count(&TdChatList::Main);
        self.rail.set_unread(unread);
        self.bottom_bar.set_unread(unread);
        if let Some(me) = store.my_user() {
            let photo = me.profile_photo.as_ref().map(|photo| &photo.small);
            bind_avatar(
                &self.own_avatar,
                &self.own_file,
                &user_name(me),
                photo,
                None,
            );
        }
    }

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

    fn show_page(&mut self, page: Page, sender: &ComponentSender<Self>) {
        if self.page == page {
            return;
        }

        self.page = page;
        self.rail.show(page);
        self.bottom_bar.show(page);
        if page == Page::Contacts {
            self.contacts.emit(ContactsMsg::Load);
        }
        // A click on any row, the open one included, then opens it again.
        if matches!(page, Page::Contacts | Page::Settings) {
            self.chat_list.emit(ChatListMsg::Unselect);
        }
        let _ = sender.output(SidebarOutput::Page(page));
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
