mod appearance;
mod devices;
mod folders;
mod notifications;
mod privacy;
mod profile;

use std::cell::RefCell;
use std::rc::Rc;

use gettextrs::gettext;
use relm4::adw::prelude::*;
use relm4::gtk::glib;
use relm4::{ComponentParts, ComponentSender, Sender, SimpleComponent, adw, gtk};

use crate::libs::tdlib;
use crate::modules::store::SharedStore;
use devices::Devices;
use folders::Folders;
use notifications::Notifications;
use privacy::Privacy;
use profile::Profile;

pub use appearance::apply as apply_appearance;

pub struct Settings {
    profile: Profile,
    notifications: Notifications,
    privacy: Privacy,
    devices: Devices,
    folders: Folders,
}

#[derive(Debug)]
pub enum SettingsMsg {
    Load,
    FoldersChanged,
    Toast(String),
}

#[derive(Debug)]
pub enum SettingsOutput {
    Toast(String),
}

#[relm4::component(pub)]
impl SimpleComponent for Settings {
    type Init = SharedStore;
    type Input = SettingsMsg;
    type Output = SettingsOutput;

    view! {
        adw::ToolbarView {
            add_top_bar = &adw::HeaderBar {
                #[wrap(Some)]
                set_title_widget = &adw::WindowTitle::new(&gettext("Settings"), "") {},
            },

            #[wrap(Some)]
            #[name = "page"]
            set_content = &adw::PreferencesPage {},
        }
    }

    fn init(
        store: SharedStore,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let toast = sender.input_sender().clone();
        let model = Settings {
            profile: Profile::new(store.clone(), toast.clone()),
            notifications: Notifications::new(toast.clone()),
            privacy: Privacy::new(toast.clone()),
            devices: Devices::new(toast.clone()),
            folders: Folders::new(store, toast),
        };
        let widgets = view_output!();

        widgets.page.add(model.profile.widget());
        widgets.page.add(&appearance::group());
        widgets.page.add(model.notifications.widget());
        widgets.page.add(model.privacy.widget());
        widgets.page.add(model.devices.widget());
        widgets.page.add(model.folders.widget());
        widgets.page.add(&language_group());
        widgets.page.add(&account_group());

        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: SettingsMsg, sender: ComponentSender<Self>) {
        match msg {
            SettingsMsg::Load => {
                self.profile.load();
                self.notifications.load();
                self.privacy.load();
                self.devices.load();
                self.folders.rebuild();
            }
            SettingsMsg::FoldersChanged => self.folders.rebuild(),
            SettingsMsg::Toast(text) => {
                let _ = sender.output(SettingsOutput::Toast(text));
            }
        }
    }
}

/// A group whose rows come from the last load: `replace` swaps them and keeps the others.
#[derive(Clone)]
struct RowGroup {
    group: adw::PreferencesGroup,
    shown: Rc<RefCell<Vec<gtk::Widget>>>,
}

impl RowGroup {
    fn new(title: &str) -> Self {
        Self {
            group: adw::PreferencesGroup::builder().title(title).build(),
            shown: Rc::default(),
        }
    }

    fn widget(&self) -> &adw::PreferencesGroup {
        &self.group
    }

    fn replace(&self, rows: Vec<gtk::Widget>) {
        let previous = std::mem::take(&mut *self.shown.borrow_mut());
        for row in &previous {
            self.group.remove(row);
        }
        for row in &rows {
            self.group.add(row);
        }
        *self.shown.borrow_mut() = rows;
    }
}

fn language_group() -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder()
        .description(gettext("Follows the system language"))
        .build();
    group.add(
        &adw::ActionRow::builder()
            .title(gettext("Language"))
            .subtitle(current_language())
            .build(),
    );
    group
}

/// The language the interface uses, named in that language. Only English and Ukrainian exist.
fn current_language() -> String {
    let code = glib::language_names()
        .first()
        .map(|name| {
            name.split(['_', '.', '@'])
                .next()
                .unwrap_or_default()
                .to_owned()
        })
        .unwrap_or_default();
    match code.as_str() {
        "uk" => "Українська".to_owned(),
        _ => "English".to_owned(),
    }
}

fn account_group() -> adw::PreferencesGroup {
    let row = adw::ActionRow::builder()
        .title(gettext("Log Out"))
        .activatable(true)
        .build();
    row.add_css_class("error");
    row.connect_activated(|row| {
        let _ = row.activate_action("win.log-out", None);
    });

    let group = adw::PreferencesGroup::new();
    group.add(&row);
    group
}

fn toast_error(toast: &Sender<SettingsMsg>, error: &tdlib::TdError) {
    toast.emit(SettingsMsg::Toast(error.to_string()));
}
