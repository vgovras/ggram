use gettextrs::gettext;
use relm4::adw::prelude::*;
use relm4::gtk;

const BUTTON_SIZE: i32 = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Chats,
    Contacts,
    Settings,
}

impl Page {
    const ALL: [Page; 3] = [Page::Chats, Page::Contacts, Page::Settings];

    pub fn stack_name(self) -> &'static str {
        match self {
            Page::Chats => "chats",
            Page::Contacts => "contacts",
            Page::Settings => "settings",
        }
    }

    fn label(self) -> String {
        match self {
            Page::Chats => gettext("Chats"),
            Page::Contacts => gettext("Contacts"),
            Page::Settings => gettext("Settings"),
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Page::Chats => "ggram-chats-symbolic",
            Page::Contacts => "system-users-symbolic",
            Page::Settings => "emblem-system-symbolic",
        }
    }
}

/// One icon button per page, in a group so one is always active. The rail (a column) and the
/// bottom bar of a collapsed window (a row) are two of these, kept on the same page by `show`.
pub struct PageButtons {
    pub root: gtk::Box,
    buttons: Vec<(Page, gtk::ToggleButton)>,
}

impl PageButtons {
    pub fn new(orientation: gtk::Orientation, on_pick: impl Fn(Page) + Clone + 'static) -> Self {
        let is_rail = orientation == gtk::Orientation::Vertical;
        let root = gtk::Box::builder()
            .orientation(orientation)
            .spacing(4)
            .homogeneous(!is_rail)
            .css_classes(["page-buttons"])
            .build();

        let mut buttons: Vec<(Page, gtk::ToggleButton)> = Vec::with_capacity(Page::ALL.len());
        for page in Page::ALL {
            let button = gtk::ToggleButton::builder()
                .icon_name(page.icon())
                .tooltip_text(page.label())
                .css_classes(["flat"])
                .halign(gtk::Align::Center)
                .valign(gtk::Align::Center)
                .build();
            button.set_size_request(BUTTON_SIZE, BUTTON_SIZE);
            // Settings sits at the bottom of the rail, as in GNOME's own sidebars.
            if is_rail && page == Page::Settings {
                button.set_vexpand(true);
                button.set_valign(gtk::Align::End);
                button.set_margin_bottom(12);
            }
            button.set_group(buttons.first().map(|(_, first)| first));
            button.update_property(&[gtk::accessible::Property::Label(&page.label())]);

            let pick = on_pick.clone();
            button.connect_toggled(move |button| {
                if button.is_active() {
                    pick(page);
                }
            });

            root.append(&button);
            buttons.push((page, button));
        }

        let nav = Self { root, buttons };
        nav.show(Page::Chats);
        nav
    }

    pub fn show(&self, page: Page) {
        for (candidate, button) in &self.buttons {
            button.set_active(*candidate == page);
        }
    }
}
