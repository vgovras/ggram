use gettextrs::gettext;
use relm4::adw::prelude::*;
use relm4::gtk::accessible::Property;
use relm4::{Sender, adw, gtk};
use tdlib_rs::enums;
use tdlib_rs::functions;
use tdlib_rs::types::{ChatFolderInfo, FormattedText};

use super::{RowGroup, SettingsMsg, toast_error};
use crate::components::widgets::confirm;
use crate::libs::tdlib::{self, TdError, call};
use crate::modules::store::SharedStore;

/// Renames and deletes the chat folders; creating one is still done in Telegram.
#[derive(Clone)]
pub struct Folders {
    rows: RowGroup,
    store: SharedStore,
    toast: Sender<SettingsMsg>,
}

impl Folders {
    pub fn new(store: SharedStore, toast: Sender<SettingsMsg>) -> Self {
        Self {
            rows: RowGroup::new(&gettext("Chat Folders")),
            store,
            toast,
        }
    }

    pub fn widget(&self) -> &adw::PreferencesGroup {
        self.rows.widget()
    }

    /// Follows the store, which TDLib updates on every folder change.
    pub fn rebuild(&self) {
        let rows = self
            .store
            .borrow()
            .chat_folders
            .iter()
            .map(|folder| self.folder_row(folder).upcast())
            .collect();
        self.rows.replace(rows);
    }

    fn folder_row(&self, folder: &ChatFolderInfo) -> adw::ActionRow {
        let row = adw::ActionRow::builder()
            .use_markup(false)
            .title(&folder.name.text.text)
            .build();

        let rename = icon_button("ggram-edit-symbolic", &gettext("Rename Folder"));
        let (this, folder_id, name) = (self.clone(), folder.id, folder.name.text.text.clone());
        rename.connect_clicked(move |button| this.ask_rename(folder_id, &name, button));

        let delete = icon_button("ggram-delete-symbolic", &gettext("Delete Folder"));
        let (this, folder_id) = (self.clone(), folder.id);
        delete.connect_clicked(move |button| {
            let remove = this.clone();
            confirm(
                button,
                &gettext("Delete Folder?"),
                &gettext("The chats in the folder stay in your chat list"),
                &gettext("_Delete"),
                move || remove.delete(folder_id),
            );
        });

        row.add_suffix(&rename);
        row.add_suffix(&delete);
        row
    }

    fn ask_rename(&self, folder_id: i32, name: &str, parent: &impl IsA<gtk::Widget>) {
        let entry = gtk::Entry::builder()
            .text(name)
            .activates_default(true)
            .build();
        let dialog = adw::AlertDialog::new(Some(&gettext("Rename Folder")), None);
        dialog.set_extra_child(Some(&entry));
        let cancel = gettext("_Cancel");
        let rename = gettext("_Rename");
        dialog.add_responses(&[("cancel", &cancel), ("rename", &rename)]);
        dialog.set_response_appearance("rename", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("rename"));
        dialog.set_close_response("cancel");

        let this = self.clone();
        dialog.connect_response(Some("rename"), move |_, _| {
            this.rename(folder_id, entry.text().into());
        });
        dialog.present(Some(parent));
    }

    fn rename(&self, folder_id: i32, name: String) {
        let this = self.clone();
        relm4::spawn_local(async move {
            if let Err(error) = edit_name(folder_id, name).await {
                toast_error(&this.toast, &error);
            }
        });
    }

    fn delete(&self, folder_id: i32) {
        let this = self.clone();
        relm4::spawn_local(async move {
            let request = functions::delete_chat_folder(folder_id, Vec::new(), tdlib::client_id());
            if let Err(error) = call(request).await {
                toast_error(&this.toast, &error);
            }
        });
    }
}

fn icon_button(icon: &str, label: &str) -> gtk::Button {
    let button = gtk::Button::from_icon_name(icon);
    button.set_tooltip_text(Some(label));
    button.update_property(&[Property::Label(label)]);
    button.add_css_class("flat");
    button.set_valign(gtk::Align::Center);
    button
}

/// The folder keeps its chats and icon; only its name changes.
async fn edit_name(folder_id: i32, name: String) -> Result<(), TdError> {
    let client_id = tdlib::client_id();
    let enums::ChatFolder::ChatFolder(mut folder) =
        call(functions::get_chat_folder(folder_id, client_id)).await?;
    folder.name.text = FormattedText {
        text: name,
        entities: Vec::new(),
    };
    call(functions::edit_chat_folder(folder_id, folder, client_id))
        .await
        .map(|_| ())
}
