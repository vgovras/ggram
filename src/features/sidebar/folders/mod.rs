use gettextrs::gettext;
use relm4::adw::prelude::*;
use relm4::{ComponentParts, ComponentSender, SimpleComponent, gtk};
use tdlib_rs::enums::ChatList as TdChatList;
use tdlib_rs::types::ChatListFolder;

use crate::modules::store::{SharedStore, Store};

fn all_chats() -> String {
    gettext("All Chats")
}

/// The folder tabs above the chat list: "All Chats" where TDLib puts the main list, then one
/// tab per folder, each with its unread chats. Hidden without folders and in the archive.
pub struct Folders {
    store: SharedStore,
    tabs_box: gtk::Box,
    tabs: Vec<Tab>,
    selected: TdChatList,
    is_archive_shown: bool,
}

struct Tab {
    list: TdChatList,
    name: String,
    button: gtk::ToggleButton,
    badge: gtk::Label,
}

#[derive(Debug)]
pub enum FoldersMsg {
    Refresh,
    /// Counts the tabs from 0; the tabs are hidden in the archive, so nothing happens there.
    Select(i32),
    ArchiveShown(bool),
    Clear,
}

#[derive(Debug)]
pub enum FoldersOutput {
    Select(TdChatList),
}

#[relm4::component(pub)]
impl SimpleComponent for Folders {
    type Init = SharedStore;
    type Input = FoldersMsg;
    type Output = FoldersOutput;

    view! {
        gtk::Overlay {
            add_css_class: "folder-track",
            set_overflow: gtk::Overflow::Hidden,
            set_margin_start: 12,
            set_margin_end: 12,
            set_margin_bottom: 6,
            #[watch]
            set_visible: !model.is_archive_shown && !model.tabs.is_empty(),

            #[wrap(Some)]
            #[name = "scroller"]
            set_child = &gtk::ScrolledWindow {
                set_hscrollbar_policy: gtk::PolicyType::External,
                set_vscrollbar_policy: gtk::PolicyType::Never,
                set_propagate_natural_height: true,

                #[local_ref]
                tabs_box -> gtk::Box {
                    add_css_class: "folder-tabs",
                },
            },

            #[name = "fade_end"]
            add_overlay = &gtk::Box {
                add_css_class: "folder-fade",
                set_halign: gtk::Align::End,
                set_can_target: false,
                set_visible: false,
            },
        }
    }

    fn init(
        store: SharedStore,
        root: Self::Root,
        _sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let tabs_box = gtk::Box::new(gtk::Orientation::Horizontal, 3);
        let model = Folders {
            store,
            tabs_box: tabs_box.clone(),
            tabs: Vec::new(),
            selected: TdChatList::Main,
            is_archive_shown: false,
        };
        let widgets = view_output!();
        let fade_end = widgets.fade_end.clone();
        let show_fade = move |adjustment: &gtk::Adjustment| {
            fade_end.set_visible(adjustment.value() + adjustment.page_size() < adjustment.upper());
        };
        let adjustment = widgets.scroller.hadjustment();
        adjustment.connect_changed(show_fade.clone());
        adjustment.connect_value_changed(show_fade);

        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: FoldersMsg, sender: ComponentSender<Self>) {
        match msg {
            FoldersMsg::Refresh => self.refresh(&sender),
            FoldersMsg::Select(position) if !self.is_archive_shown => {
                let tab = usize::try_from(position)
                    .ok()
                    .and_then(|i| self.tabs.get(i));
                if let Some(tab) = tab {
                    // The button's toggled signal sends `Select`.
                    tab.button.set_active(true);
                }
            }
            FoldersMsg::Select(_) => {}
            FoldersMsg::ArchiveShown(is_shown) => self.is_archive_shown = is_shown,
            FoldersMsg::Clear => {
                self.selected = TdChatList::Main;
                self.refresh(&sender);
            }
        }
    }
}

impl Folders {
    /// Rebuilds the tabs only when the folders change; unread counts just update the badges.
    fn refresh(&mut self, sender: &ComponentSender<Self>) {
        let specs = tab_specs(&self.store.borrow());
        let is_same = specs.len() == self.tabs.len()
            && specs
                .iter()
                .zip(&self.tabs)
                .all(|((list, name), tab)| *list == tab.list && *name == tab.name);
        if !is_same {
            self.rebuild(specs, sender);
        }
        self.update_badges();
    }

    fn rebuild(&mut self, specs: Vec<(TdChatList, String)>, sender: &ComponentSender<Self>) {
        while let Some(child) = self.tabs_box.first_child() {
            self.tabs_box.remove(&child);
        }
        self.tabs.clear();

        let is_kept = specs.iter().any(|(list, _)| *list == self.selected);
        if !is_kept {
            self.selected = TdChatList::Main;
        }
        for (list, name) in specs {
            let group = self.tabs.first().map(|tab| tab.button.clone());
            let tab = new_tab(list, name, group.as_ref(), sender);
            self.tabs_box.append(&tab.button);
            self.tabs.push(tab);
        }

        match self.tabs.iter().find(|tab| tab.list == self.selected) {
            // The button's toggled signal sends `Select`.
            Some(tab) => tab.button.set_active(true),
            None => {
                let _ = sender.output(FoldersOutput::Select(TdChatList::Main));
            }
        }
    }

    fn update_badges(&self) {
        let store = self.store.borrow();
        for tab in &self.tabs {
            let count = store.unread_count(&tab.list);
            let text = count.to_string();
            if tab.badge.label().as_str() != text {
                tab.badge.set_label(&text);
            }
            tab.badge.set_visible(count > 0);
        }
    }
}

/// A toggle in the group of the first tab; its toggled signal sends `Select`.
fn new_tab(
    list: TdChatList,
    name: String,
    group: Option<&gtk::ToggleButton>,
    sender: &ComponentSender<Folders>,
) -> Tab {
    let label = gtk::Label::new(Some(&name));
    let badge = gtk::Label::new(None);
    badge.add_css_class("unread-badge");
    badge.set_valign(gtk::Align::Center);
    badge.set_visible(false);

    let content = gtk::Box::new(gtk::Orientation::Horizontal, 5);
    content.append(&label);
    content.append(&badge);

    let button = gtk::ToggleButton::new();
    button.set_child(Some(&content));
    button.set_hexpand(true);
    button.add_css_class("folder-tab");
    if let Some(group) = group {
        button.set_group(Some(group));
    }

    let selected_list = list.clone();
    let output = sender.output_sender().clone();
    button.connect_toggled(move |button| {
        if button.is_active() {
            scroll_into_view(button);
            output.emit(FoldersOutput::Select(selected_list.clone()));
        }
    });

    Tab {
        list,
        name,
        button,
        badge,
    }
}

fn scroll_into_view(button: &gtk::ToggleButton) {
    let button = button.clone();
    // The tabs are allocated after the toggle that builds them.
    gtk::glib::idle_add_local_once(move || {
        let Some(scroller) = button.ancestor(gtk::ScrolledWindow::static_type()) else {
            return;
        };
        let Some(strip) = button.parent() else { return };
        let Some(bounds) = button.compute_bounds(&strip) else {
            return;
        };
        let scroller = scroller.downcast::<gtk::ScrolledWindow>().unwrap();
        let (start, end) = (
            f64::from(bounds.x()),
            f64::from(bounds.x() + bounds.width()),
        );
        scroller.hadjustment().clamp_page(start, end);
    });
}

/// The tabs in order: "All Chats" at TDLib's main-list position, then the folders. Empty
/// without folders.
fn tab_specs(store: &Store) -> Vec<(TdChatList, String)> {
    if store.chat_folders.is_empty() {
        return Vec::new();
    }

    let mut specs: Vec<(TdChatList, String)> = store
        .chat_folders
        .iter()
        .map(|folder| {
            let list = TdChatList::Folder(ChatListFolder {
                chat_folder_id: folder.id,
            });
            (list, folder.name.text.text.clone())
        })
        .collect();
    let position = usize::try_from(store.main_chat_list_position)
        .unwrap_or_default()
        .min(specs.len());
    specs.insert(position, (TdChatList::Main, all_chats()));
    specs
}
