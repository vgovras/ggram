//! "Forward To" dialog: pick the chat a message goes to (Unigram's `ChooseChatsPopup`).

use std::cell::RefCell;
use std::cmp::Reverse;
use std::rc::Rc;

use relm4::adw::prelude::*;
use relm4::gtk::glib;
use relm4::typed_view::list::{RelmListItem, TypedListView};
use relm4::{adw, gtk};
use tdlib_rs::types::File;

use crate::badges;
use crate::td::{self, Store};

const DIALOG_WIDTH: i32 = 360;
const DIALOG_HEIGHT: i32 = 480;

struct ForwardRow {
    id: i64,
    title: String,
    photo: Option<File>,
    special: Option<td::Special>,
}

struct ForwardRowWidgets {
    avatar: adw::Avatar,
    avatar_file: Rc<std::cell::Cell<i32>>,
    title: gtk::Label,
}

impl RelmListItem for ForwardRow {
    type Root = gtk::Box;
    type Widgets = ForwardRowWidgets;

    fn setup(_item: &gtk::ListItem) -> (gtk::Box, ForwardRowWidgets) {
        relm4::view! {
            root = gtk::Box {
                set_spacing: 12,

                #[name = "avatar"]
                adw::Avatar {
                    set_size: 32,
                    set_show_initials: true,
                },

                #[name = "title"]
                gtk::Label {
                    set_xalign: 0.0,
                    set_hexpand: true,
                    set_valign: gtk::Align::Center,
                    set_ellipsize: gtk::pango::EllipsizeMode::End,
                },
            }
        }

        (
            root,
            ForwardRowWidgets {
                avatar,
                avatar_file: Rc::default(),
                title,
            },
        )
    }

    fn bind(&mut self, widgets: &mut ForwardRowWidgets, _root: &mut gtk::Box) {
        badges::bind_avatar(
            &widgets.avatar,
            &widgets.avatar_file,
            &self.title,
            self.photo.as_ref(),
            self.special,
        );
        widgets.title.set_label(&self.title);
    }
}

/// Lists the main-list chats the user may write to, newest first. Picking one closes the
/// dialog and calls `on_pick` with its id. The list is a snapshot of the store.
pub fn present(parent: &impl IsA<gtk::Widget>, store: &Store, on_pick: impl Fn(i64) + 'static) {
    let mut chats: Vec<_> = store
        .chats
        .values()
        .filter(|chat| td::main_list_order(chat) != 0 && store.can_send(chat))
        .collect();
    chats.sort_by_key(|chat| Reverse(td::main_list_order(chat)));

    let query = Rc::new(RefCell::new(String::new()));
    let filter_query = query.clone();
    let mut list = TypedListView::<ForwardRow, gtk::SingleSelection>::new();
    list.add_filter(move |row| {
        row.title
            .to_lowercase()
            .contains(filter_query.borrow().as_str())
    });
    list.extend_from_iter(chats.into_iter().map(|chat| ForwardRow {
        id: chat.id,
        title: store.display_title(chat),
        photo: td::chat_photo(chat).cloned(),
        special: store.special(chat),
    }));
    list.selection_model.set_autoselect(false);
    list.selection_model.set_can_unselect(true);
    list.selection_model
        .set_selected(gtk::INVALID_LIST_POSITION);
    let list = Rc::new(list);

    let entry = gtk::SearchEntry::builder()
        .placeholder_text("Search chats")
        .hexpand(true)
        .build();
    let filter_list = Rc::downgrade(&list);
    entry.connect_search_changed(move |entry| {
        *query.borrow_mut() = entry.text().to_lowercase();
        if let Some(list) = filter_list.upgrade() {
            list.notify_filter_changed(0);
        }
    });
    let search = gtk::Box::builder().margin_start(8).margin_end(8).build();
    search.append(&entry);

    list.view.add_css_class("navigation-sidebar");
    list.view.set_single_click_activate(true);
    let scrolled = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .child(&list.view)
        .build();

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&adw::HeaderBar::new());
    toolbar.add_top_bar(&search);
    toolbar.set_content(Some(&scrolled));

    let dialog = adw::Dialog::builder()
        .title("Forward To")
        .content_width(DIALOG_WIDTH)
        .content_height(DIALOG_HEIGHT)
        .child(&toolbar)
        .build();
    dialog.set_focus(Some(&entry));

    let pick_list = Rc::downgrade(&list);
    let pick_dialog = dialog.downgrade();
    list.view.connect_activate(move |_, position| {
        let Some(chat_id) = pick_list
            .upgrade()
            .and_then(|list| list.get_visible(position))
            .map(|item| item.borrow().id)
        else {
            return;
        };

        if let Some(dialog) = pick_dialog.upgrade() {
            dialog.close();
        }
        on_pick(chat_id);
    });
    // The list lives as long as the dialog; the handlers above hold it weakly.
    dialog.connect_closed(glib::clone!(
        #[strong]
        list,
        move |_| {
            let _ = &list;
        }
    ));
    dialog.present(Some(parent));
}
