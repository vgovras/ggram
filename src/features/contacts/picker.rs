//! A dialog to pick people from the contact list.

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use gettextrs::gettext;
use relm4::adw::prelude::*;
use relm4::{adw, gtk};
use tdlib_rs::enums;
use tdlib_rs::functions;
use tdlib_rs::types::User;

use super::load;
use crate::components::chat_tile::{ChatTile, ChatTileData, TileLayout};
use crate::libs::tdlib::{self, TdError, call};
use crate::modules::store::{SharedStore, user_name};

const DIALOG_WIDTH: i32 = 360;
const DIALOG_HEIGHT: i32 = 480;
const TILE: TileLayout = TileLayout {
    avatar_size: 40,
    row_spacing: 4,
    has_subtitle: true,
    is_heading: true,
    has_online_dot: true,
};

/// Picks one contact: a click on a row closes the dialog.
pub fn pick_one(
    parent: &impl IsA<gtk::Widget>,
    store: &SharedStore,
    title: &str,
    on_pick: impl Fn(i64) + 'static,
) {
    let dialog = PickerDialog::new(title);
    let closing = dialog.dialog.clone();
    dialog.list.connect_row_activated(move |_, row| {
        if let Ok(user_id) = row.widget_name().parse() {
            closing.close();
            on_pick(user_id);
        }
    });
    dialog.fill(store, Vec::new(), |tile, _| tile.upcast());
    dialog.dialog.present(Some(parent));
}

/// Picks any number of people. The already picked ones are listed even if they aren't contacts.
pub fn pick_many(
    parent: &impl IsA<gtk::Widget>,
    store: &SharedStore,
    title: &str,
    picked: Vec<i64>,
    on_done: impl Fn(Vec<i64>) + 'static,
) {
    let dialog = PickerDialog::new(title);
    let done = gtk::Button::builder()
        .label(gettext("Done"))
        .css_classes(["suggested-action"])
        .build();
    dialog.header.pack_end(&done);

    let picks = Rc::new(RefCell::new(picked.clone()));
    let (closing, chosen) = (dialog.dialog.clone(), picks.clone());
    done.connect_clicked(move |_| {
        closing.close();
        on_done(chosen.borrow().clone());
    });

    dialog.fill(store, picked, move |tile, user_id| {
        let check = gtk::CheckButton::builder()
            .child(&tile)
            .active(picks.borrow().contains(&user_id))
            .build();
        let picks = picks.clone();
        check.connect_toggled(move |check| {
            let mut picks = picks.borrow_mut();
            picks.retain(|id| *id != user_id);
            if check.is_active() {
                picks.push(user_id);
            }
        });
        check.upcast()
    });
    dialog.dialog.present(Some(parent));
}

struct PickerDialog {
    dialog: adw::Dialog,
    header: adw::HeaderBar,
    list: gtk::ListBox,
    stack: gtk::Stack,
}

impl PickerDialog {
    fn new(title: &str) -> Self {
        let search = gtk::SearchEntry::builder()
            .placeholder_text(gettext("Search contacts"))
            .margin_start(12)
            .margin_end(12)
            .margin_bottom(8)
            .build();
        let list = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["boxed-list"])
            .valign(gtk::Align::Start)
            .margin_start(12)
            .margin_end(12)
            .margin_bottom(12)
            .build();
        list.set_filter_func({
            let search = search.clone();
            move |row| {
                let query = search.text().trim().to_lowercase();
                row.tooltip_text()
                    .is_none_or(|name| name.to_lowercase().contains(&query))
            }
        });
        let filtered = list.clone();
        search.connect_search_changed(move |_| filtered.invalidate_filter());

        let stack = gtk::Stack::new();
        stack.add_named(&adw::Spinner::new(), Some("loading"));
        stack.add_named(
            &adw::StatusPage::builder()
                .title(gettext("No Contacts"))
                .css_classes(["compact"])
                .build(),
            Some("empty"),
        );
        stack.add_named(
            &gtk::ScrolledWindow::builder()
                .hscrollbar_policy(gtk::PolicyType::Never)
                .child(&list)
                .build(),
            Some("list"),
        );

        let header = adw::HeaderBar::new();
        let view = adw::ToolbarView::new();
        view.add_top_bar(&header);
        view.add_top_bar(&search);
        view.set_content(Some(&stack));
        let dialog = adw::Dialog::builder()
            .title(title)
            .content_width(DIALOG_WIDTH)
            .content_height(DIALOG_HEIGHT)
            .child(&view)
            .build();
        search.set_key_capture_widget(Some(&view));

        Self {
            dialog,
            header,
            list,
            stack,
        }
    }

    fn fill(
        &self,
        store: &SharedStore,
        extra: Vec<i64>,
        content: impl Fn(gtk::Box, i64) -> gtk::Widget + 'static,
    ) {
        let (list, stack, store) = (self.list.clone(), self.stack.clone(), store.clone());
        relm4::spawn_local(async move {
            let users = load_users(&store, extra).await.unwrap_or_default();
            for user in &users {
                let tile = ChatTile::new(TILE);
                tile.bind(&ChatTileData::from_user(user));
                tile.root.set_margin_start(8);
                tile.root.set_margin_end(8);
                // The name is the filter's key, the tooltip shows names that don't fit.
                let row = gtk::ListBoxRow::builder()
                    .name(user.id.to_string())
                    .tooltip_text(user_name(user))
                    .child(&content(tile.root.clone(), user.id))
                    .build();
                list.append(&row);
            }
            stack.set_visible_child_name(if users.is_empty() { "empty" } else { "list" });
        });
    }
}

/// The people to list: `extra` first, then the other contacts by name.
async fn load_users(store: &SharedStore, extra: Vec<i64>) -> Result<Vec<User>, TdError> {
    ensure_users(store, &extra).await;
    let known: HashSet<i64> = store.borrow().users.keys().copied().collect();
    let contacts = load::cache(store, load::fetch(known).await?);

    let store = store.borrow();
    Ok(extra
        .iter()
        .chain(contacts.iter().filter(|id| !extra.contains(id)))
        .filter_map(|id| store.users.get(id).cloned())
        .collect())
}

/// Loads the users that the store doesn't know yet.
pub async fn ensure_users(store: &SharedStore, user_ids: &[i64]) {
    for &user_id in user_ids {
        if store.borrow().users.contains_key(&user_id) {
            continue;
        }
        if let Ok(enums::User::User(user)) =
            call(functions::get_user(user_id, tdlib::client_id())).await
        {
            store.borrow_mut().users.insert(user_id, user);
        }
    }
}
