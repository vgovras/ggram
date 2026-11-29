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
use relm4::{ComponentParts, ComponentSender, Sender, SimpleComponent, adw, gtk};

use crate::libs::tdlib;
use crate::modules::preferences::{self, Language};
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
        widgets.page.add(&language_group(sender.input_sender()));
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

/// The interface language. The catalog is loaded at startup, so a change takes effect on the
/// next launch.
fn language_group(toast: &Sender<SettingsMsg>) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder()
        .description(gettext("Follows the system language"))
        .build();

    let current = preferences::load().language;
    let labels = [
        gettext("System"),
        "English".to_owned(),
        "Українська".to_owned(),
    ];
    let items: Vec<&str> = labels.iter().map(String::as_str).collect();
    let row = adw::ComboRow::builder()
        .title(gettext("Language"))
        .model(&gtk::StringList::new(&items))
        .selected(
            Language::ALL
                .iter()
                .position(|l| *l == current)
                .unwrap_or_default() as u32,
        )
        .build();
    let toast = toast.clone();
    row.connect_selected_notify(move |row| {
        let Some(&language) = Language::ALL.get(row.selected() as usize) else {
            return;
        };
        preferences::update(|preferences| preferences.language = language);
        toast.emit(SettingsMsg::Toast(gettext("Restart to apply")));
    });

    group.add(&row);
    group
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
