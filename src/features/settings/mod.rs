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
    is_collapsed: bool,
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
    SetCollapsed(bool),
    Toast(String),
}

#[derive(Debug)]
pub enum SettingsOutput {
    Back,
    Toast(String),
}

#[relm4::component(pub)]
impl SimpleComponent for Settings {
    type Init = SharedStore;
    type Input = SettingsMsg;
    type Output = SettingsOutput;

    view! {
        // The design's single page; each section below the appearance card opens as its own page.
        #[name = "navigation"]
        adw::NavigationView {
            add = &adw::NavigationPage {
                set_title: &gettext("Settings"),

                #[wrap(Some)]
                set_child = &adw::ToolbarView {
                    add_top_bar = &adw::HeaderBar {
                        pack_start = &gtk::Button {
                            set_icon_name: "ggram-back-symbolic",
                            add_css_class: "flat",
                            set_tooltip_text: Some(&gettext("Back")),
                            update_property: &[gtk::accessible::Property::Label(&gettext("Back"))],
                            #[watch]
                            set_visible: model.is_collapsed,
                            connect_clicked[sender] => move |_| {
                                let _ = sender.output(SettingsOutput::Back);
                            },
                        },
                    },

                    #[wrap(Some)]
                    #[name = "page"]
                    set_content = &adw::PreferencesPage {
                        add_css_class: "settings-page",
                    },
                },
            },
        }
    }

    fn init(
        store: SharedStore,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let toast = sender.input_sender().clone();
        let model = Settings {
            is_collapsed: false,
            profile: Profile::new(store.clone(), toast.clone()),
            notifications: Notifications::new(toast.clone()),
            privacy: Privacy::new(store.clone(), root.clone(), toast.clone()),
            devices: Devices::new(toast.clone()),
            folders: Folders::new(store, toast.clone()),
        };
        let widgets = view_output!();

        widgets.page.add(model.profile.widget());
        widgets.page.add(&appearance::group(&toast));

        let navigation = widgets.navigation.clone();
        let sections = adw::PreferencesGroup::new();
        let language_name = preferences::load().language.label();
        for (icon, title, subtitle, content) in [
            (
                "ggram-bell-symbolic",
                gettext("Notifications and Sounds"),
                None,
                section_content(model.notifications.widget()),
            ),
            (
                "ggram-lock-symbolic",
                gettext("Privacy"),
                None,
                model.privacy.page().clone(),
            ),
            (
                "ggram-device-symbolic",
                gettext("Devices"),
                None,
                section_content(model.devices.widget()),
            ),
            (
                "ggram-folder-symbolic",
                gettext("Chat Folders"),
                None,
                section_content(model.folders.widget()),
            ),
            (
                "ggram-globe-symbolic",
                gettext("Language"),
                Some(language_name),
                section_content(&language_group(&toast)),
            ),
        ] {
            let page = section_page(&title, &content);
            let row = section_row(icon, &title, subtitle.as_deref());
            let navigation = navigation.clone();
            row.connect_activated(move |_| navigation.push(&page));
            sections.add(&row);
        }
        widgets.page.add(&sections);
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
            SettingsMsg::SetCollapsed(is_collapsed) => self.is_collapsed = is_collapsed,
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

/// A section with a single group: its page shows the title.
fn section_content(group: &adw::PreferencesGroup) -> adw::PreferencesPage {
    group.set_title("");
    let content = adw::PreferencesPage::new();
    content.add(group);
    content
}

/// A section's own page: the back button returns to the main settings page.
fn section_page(title: &str, content: &adw::PreferencesPage) -> adw::NavigationPage {
    let view = adw::ToolbarView::new();
    view.add_top_bar(&adw::HeaderBar::new());
    view.set_content(Some(content));
    adw::NavigationPage::new(&view, title)
}

/// A design row of the sections card: an accent glyph in a tinted square and a chevron.
fn section_row(icon: &str, title: &str, subtitle: Option<&str>) -> adw::ActionRow {
    let glyph = gtk::Image::builder()
        .icon_name(icon)
        .pixel_size(16)
        .hexpand(true)
        .build();
    let square = gtk::Box::builder()
        .css_classes(["section-icon"])
        .valign(gtk::Align::Center)
        .hexpand(false)
        .build();
    square.set_size_request(32, 32);
    square.append(&glyph);
    let row = adw::ActionRow::builder()
        .title(title)
        .activatable(true)
        .build();
    if let Some(subtitle) = subtitle {
        row.set_subtitle(subtitle);
    }
    row.add_prefix(&square);
    row.add_suffix(&gtk::Image::from_icon_name("ggram-forward-arrow-symbolic"));
    row
}

/// The interface language. The catalog is loaded at startup, so a change takes effect on the
/// next launch.
fn language_group(toast: &Sender<SettingsMsg>) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder()
        .description(gettext("Follows the system language"))
        .build();

    let current = preferences::load().language;
    let labels = Language::ALL.map(Language::label);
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
