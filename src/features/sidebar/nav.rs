use gettextrs::{gettext, pgettext};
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
            Page::Settings => pgettext("Rail caption", "Settings"),
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Page::Chats => "ggram-chats-symbolic",
            Page::Contacts => "ggram-contacts-symbolic",
            Page::Settings => "ggram-settings-symbolic",
        }
    }

    fn filled_icon(self) -> &'static str {
        match self {
            Page::Chats => "ggram-chats-filled-symbolic",
            Page::Contacts => "ggram-contacts-filled-symbolic",
            Page::Settings => "ggram-settings-filled-symbolic",
        }
    }
}

/// One item per page, in a group so one is always active. The rail (a column) and the
/// bottom bar of a collapsed window (a row) are two of these, kept on the same page by `show`.
pub struct PageButtons {
    pub root: gtk::Box,
    buttons: Vec<(Page, gtk::ToggleButton)>,
    /// The rail's Chats badge: the unread total of the main list.
    unread: Option<gtk::Label>,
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

        let mut unread = None;
        let mut buttons: Vec<(Page, gtk::ToggleButton)> = Vec::with_capacity(Page::ALL.len());
        for page in Page::ALL {
            let button = if is_rail {
                let (button, badge) = rail_item(page);
                if page == Page::Chats {
                    unread = Some(badge);
                }
                button
            } else {
                icon_item(page)
            };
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

        let nav = Self {
            root,
            buttons,
            unread,
        };
        nav.show(Page::Chats);
        nav
    }

    pub fn show(&self, page: Page) {
        for (candidate, button) in &self.buttons {
            button.set_active(*candidate == page);
        }
    }

    pub fn set_unread(&self, count: i32) {
        if let Some(badge) = &self.unread {
            badge.set_label(&count.to_string());
            badge.set_visible(count > 0);
        }
    }
}

/// A rail item: an icon in a 56 × 30 pill with the caption under it. The badge sits on the pill.
fn rail_item(page: Page) -> (gtk::ToggleButton, gtk::Label) {
    let pill = gtk::Box::builder()
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .css_classes(["rail-pill"])
        .build();
    pill.set_size_request(56, 30);
    // Room in the overlay's corner for the badge to overlap the pill's corner.
    pill.set_margin_top(6);
    pill.set_margin_start(10);
    pill.set_margin_end(10);
    // The outline while the page is away, the filled glyph while it is the active one.
    let icons = gtk::Stack::builder()
        .transition_type(gtk::StackTransitionType::None)
        .hexpand(true)
        .build();
    for (name, icon) in [("outline", page.icon()), ("filled", page.filled_icon())] {
        icons.add_named(
            &gtk::Image::builder().icon_name(icon).pixel_size(22).build(),
            Some(name),
        );
    }
    pill.append(&icons);

    let badge = gtk::Label::builder()
        .css_classes(["unread-badge", "numeric", "rail-badge"])
        .halign(gtk::Align::End)
        .valign(gtk::Align::Start)
        .visible(false)
        .build();
    let pill_overlay = gtk::Overlay::builder()
        .child(&pill)
        .halign(gtk::Align::Center)
        .build();
    pill_overlay.add_overlay(&badge);

    let caption = gtk::Label::builder()
        .label(page.label())
        .css_classes(["rail-caption"])
        .halign(gtk::Align::Center)
        .build();
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(2)
        .build();
    content.append(&pill_overlay);
    content.append(&caption);

    let button = gtk::ToggleButton::builder()
        .child(&content)
        .tooltip_text(page.label())
        .css_classes(["flat", "rail-item"])
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .build();
    button.connect_toggled(move |button| {
        icons.set_visible_child_name(if button.is_active() {
            "filled"
        } else {
            "outline"
        });
    });
    (button, badge)
}

/// The icon-only item of the collapsed bottom bar.
fn icon_item(page: Page) -> gtk::ToggleButton {
    let button = gtk::ToggleButton::builder()
        .icon_name(page.icon())
        .tooltip_text(page.label())
        .css_classes(["flat"])
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .build();
    button.set_size_request(BUTTON_SIZE, BUTTON_SIZE);
    button
}
