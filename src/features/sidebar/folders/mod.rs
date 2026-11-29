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
            #[watch]
            set_visible: !model.is_archive_shown && !model.tabs.is_empty(),

            #[wrap(Some)]
            #[name = "scroller"]
            set_child = &gtk::ScrolledWindow {
                set_hscrollbar_policy: gtk::PolicyType::Automatic,
                set_vscrollbar_policy: gtk::PolicyType::Never,
                set_propagate_natural_height: true,

                #[local_ref]
                tabs_box -> gtk::Box {
                    add_css_class: "folder-tabs",
                    set_margin_start: 12,
                    set_margin_end: 12,
                    set_margin_top: 4,
                    set_margin_bottom: 8,
                },
            },

            #[name = "fade_start"]
            add_overlay = &gtk::Box {
                add_css_class: "folder-fade",
                add_css_class: "start",
                set_halign: gtk::Align::Start,
                set_can_target: false,
                set_visible: false,
            },

            #[name = "fade_end"]
            add_overlay = &gtk::Box {
                add_css_class: "folder-fade",
                add_css_class: "end",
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
        let tabs_box = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        let model = Folders {
            store,
            tabs_box: tabs_box.clone(),
            tabs: Vec::new(),
            selected: TdChatList::Main,
            is_archive_shown: false,
        };
        let widgets = view_output!();
        let (fade_start, fade_end) = (widgets.fade_start.clone(), widgets.fade_end.clone());
        let show_fades = move |adjustment: &gtk::Adjustment| {
            fade_start.set_visible(adjustment.value() > 0.0);
            fade_end.set_visible(adjustment.value() + adjustment.page_size() < adjustment.upper());
        };
        let adjustment = widgets.scroller.hadjustment();
        adjustment.connect_changed(show_fades.clone());
        adjustment.connect_value_changed(show_fades);

        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: FoldersMsg, sender: ComponentSender<Self>) {
        match msg {
            FoldersMsg::Refresh => self.refresh(&sender),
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
    badge.set_visible(false);

    let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    content.append(&label);
    content.append(&badge);

    let button = gtk::ToggleButton::new();
    button.set_child(Some(&content));
    button.add_css_class("folder-tab");
    if let Some(group) = group {
        button.set_group(Some(group));
    }

    let selected_list = list.clone();
    let output = sender.output_sender().clone();
    button.connect_toggled(move |button| {
        if button.is_active() {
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

#[cfg(test)]
mod tests {
    use tdlib_rs::enums::ChatList as TdChatList;
    use tdlib_rs::types::{ChatFolderInfo, ChatFolderName, FormattedText, UpdateChatFolders};

    use super::tab_specs;
    use crate::modules::store::Store;

    fn folder(id: i32, name: &str) -> ChatFolderInfo {
        ChatFolderInfo {
            id,
            name: ChatFolderName {
                text: FormattedText {
                    text: name.into(),
                    entities: Vec::new(),
                },
                animate_custom_emoji: false,
            },
            ..Default::default()
        }
    }

    fn store_with(folders: Vec<ChatFolderInfo>, main_position: i32) -> Store {
        let mut store = Store::default();
        store.apply(tdlib_rs::enums::Update::ChatFolders(UpdateChatFolders {
            chat_folders: folders,
            main_chat_list_position: main_position,
            are_tags_enabled: false,
        }));
        store
    }

    #[test]
    fn no_folders_means_no_tabs() {
        assert!(tab_specs(&store_with(Vec::new(), 0)).is_empty());
    }

    #[test]
    fn all_chats_sits_at_the_main_position_among_the_folders() {
        let store = store_with(vec![folder(1, "Personal"), folder(2, "Work")], 1);

        let names: Vec<_> = tab_specs(&store)
            .into_iter()
            .map(|(_, name)| name)
            .collect();

        assert_eq!(names, ["Personal", "All Chats", "Work"]);
    }

    #[test]
    fn a_folder_tab_names_its_folder_list() {
        let store = store_with(vec![folder(7, "Work")], 0);

        let specs = tab_specs(&store);

        assert_eq!(specs[0].0, TdChatList::Main);
        assert!(matches!(
            &specs[1].0,
            TdChatList::Folder(list) if list.chat_folder_id == 7
        ));
    }
}
