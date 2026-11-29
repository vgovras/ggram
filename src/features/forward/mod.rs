pub mod request;

use gettextrs::gettext;
use std::cell::RefCell;
use std::cmp::Reverse;
use std::rc::Rc;

use relm4::adw::prelude::*;
use relm4::gtk::glib;
use relm4::typed_view::list::{RelmListItem, TypedListView};
use relm4::{adw, gtk};

use crate::components::chat_tile::{ChatTile, ChatTileData, TileLayout};
use crate::components::widgets::MenuEntry;
use crate::modules::store;
use crate::modules::store::Store;

const DIALOG_WIDTH: i32 = 360;
const DIALOG_HEIGHT: i32 = 480;

struct ForwardRow {
    id: i64,
    tile: ChatTileData,
}

impl RelmListItem for ForwardRow {
    type Root = gtk::Box;
    type Widgets = ChatTile;

    fn setup(_item: &gtk::ListItem) -> (gtk::Box, ChatTile) {
        let tile = ChatTile::new(TileLayout {
            avatar_size: 32,
            row_spacing: 0,
            has_subtitle: false,
            is_heading: false,
            has_online_dot: false,
        });

        (tile.root.clone(), tile)
    }

    fn bind(&mut self, tile: &mut ChatTile, _root: &mut gtk::Box) {
        tile.bind(&self.tile);
    }
}

pub fn menu_entry(message_id: i64, can_forward: bool) -> Option<MenuEntry> {
    can_forward.then_some(MenuEntry {
        label: gettext("Forward"),
        action: "msg.forward",
        target: Some(message_id),
        custom: None,
    })
}

/// Lists the main-list chats the user may write to, newest first. Picking one closes the
/// dialog and calls `on_pick` with its id. The list is a snapshot of the store.
pub fn present(parent: &impl IsA<gtk::Widget>, store: &Store, on_pick: impl Fn(i64) + 'static) {
    let mut chats: Vec<_> = store
        .chats
        .values()
        .filter(|chat| store::main_list_order(chat) != 0 && store.can_send(chat))
        .collect();
    chats.sort_by_key(|chat| Reverse(store::main_list_order(chat)));

    let query = Rc::new(RefCell::new(String::new()));
    let filter_query = query.clone();
    let mut list = TypedListView::<ForwardRow, gtk::SingleSelection>::new();
    list.add_filter(move |row| {
        row.tile
            .title
            .to_lowercase()
            .contains(filter_query.borrow().as_str())
    });
    list.extend_from_iter(chats.into_iter().map(|chat| ForwardRow {
        id: chat.id,
        tile: ChatTileData::from_chat(store, chat, false),
    }));
    list.selection_model.set_autoselect(false);
    list.selection_model.set_can_unselect(true);
    list.selection_model
        .set_selected(gtk::INVALID_LIST_POSITION);
    let list = Rc::new(list);

    let entry = gtk::SearchEntry::builder()
        .placeholder_text(gettext("Search chats"))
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
        .title(gettext("Forward To"))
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
