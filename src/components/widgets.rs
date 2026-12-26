use gettextrs::gettext;
use relm4::adw::prelude::*;
use relm4::gtk::{gdk, gio, glib};
use relm4::{adw, gtk};

pub struct IdAction<M> {
    pub name: &'static str,
    pub msg: fn(i64) -> M,
}

pub struct PlainAction<M> {
    pub name: &'static str,
    pub msg: fn() -> M,
}

pub struct MenuEntry {
    pub label: String,
    pub action: &'static str,
    pub target: Option<i64>,
    /// A custom popover child with this id, shown at the item's place; see `add_context_menu_with`.
    pub custom: Option<&'static str>,
}

pub fn id_actions<M: 'static>(
    actions: &[IdAction<M>],
    emit: impl Fn(M) + Clone + 'static,
) -> gio::SimpleActionGroup {
    let group = gio::SimpleActionGroup::new();

    for &IdAction { name, msg } in actions {
        let action = gio::SimpleAction::new(name, Some(glib::VariantTy::INT64));
        let emit = emit.clone();
        action.connect_activate(move |_, id| {
            let Some(id) = id.and_then(|value| value.get::<i64>()) else {
                return;
            };
            emit(msg(id));
        });
        group.add_action(&action);
    }
    group
}

pub fn plain_actions<M: 'static>(
    actions: &[PlainAction<M>],
    emit: impl Fn(M) + Clone + 'static,
) -> gio::SimpleActionGroup {
    let group = gio::SimpleActionGroup::new();

    for &PlainAction { name, msg } in actions {
        let action = gio::SimpleAction::new(name, None);
        let emit = emit.clone();
        action.connect_activate(move |_, _| emit(msg()));
        group.add_action(&action);
    }
    group
}

pub fn fill_menu(menu: &gio::Menu, entries: &[MenuEntry]) {
    menu.remove_all();

    for entry in entries {
        let item = match entry.custom {
            Some(id) => {
                let item = gio::MenuItem::new(None, None);
                item.set_attribute_value("custom", Some(&id.to_variant()));
                item
            }
            None => {
                let item = gio::MenuItem::new(Some(&entry.label), None);
                if let Some(icon) = menu_icon(entry.action) {
                    item.set_icon(&gio::ThemedIcon::new(icon));
                }
                let target = entry.target.map(|id| id.to_variant());
                item.set_action_and_target_value(Some(entry.action), target.as_ref());
                item
            }
        };
        menu.append_item(&item);
    }
}

/// The design's icon for a menu action; actions without one show their label only.
fn menu_icon(action: &str) -> Option<&'static str> {
    Some(match action {
        "msg.reply" => "ggram-reply-symbolic",
        "msg.copy" => "ggram-copy-symbolic",
        "msg.pin" | "msg.unpin" => "ggram-pin-symbolic",
        "msg.forward" => "ggram-forward-symbolic",
        "msg.select" => "ggram-select-symbolic",
        "msg.edit" => "ggram-edit-symbolic",
        "msg.delete" => "ggram-delete-symbolic",
        _ => return None,
    })
}

/// Capture phase, so a link label doesn't take the click first.
pub fn add_context_menu(widget: &impl IsA<gtk::Widget>, menu: &gio::Menu) {
    add_context_menu_with(widget, menu, |_, _| {});
}

/// `on_open` runs at each opening, before the popover shows, with the popover and the slot
/// above the items that a menu's custom entry (the reaction row) fills.
pub fn add_context_menu_with(
    widget: &impl IsA<gtk::Widget>,
    menu: &gio::Menu,
    on_open: impl Fn(&gtk::Popover, &gtk::Box) + Clone + 'static,
) {
    let click = gtk::GestureClick::builder()
        .button(gdk::BUTTON_SECONDARY)
        .propagation_phase(gtk::PropagationPhase::Capture)
        .build();
    let click_menu = menu.clone();
    let click_open = on_open.clone();
    click.connect_pressed(move |gesture, _, x, y| {
        gesture.set_state(gtk::EventSequenceState::Claimed);
        popup_menu(gesture.widget().as_ref(), &click_menu, x, y, &click_open);
    });
    widget.add_controller(click);

    let long_press = gtk::GestureLongPress::builder().touch_only(true).build();
    let press_menu = menu.clone();
    long_press.connect_pressed(move |gesture, x, y| {
        gesture.set_state(gtk::EventSequenceState::Claimed);
        popup_menu(gesture.widget().as_ref(), &press_menu, x, y, &on_open);
    });
    widget.add_controller(long_press);
}

/// A new popover per opening, unparented after it closes. The unparent waits for idle
/// so the clicked item can still find its actions through the ancestors.
///
/// Not a `PopoverMenu`: GTK draws no icons beside regular menu items, and the design has an
/// icon column, a separated red Delete and the reaction row as its own card above the menu.
pub fn popup_menu(
    parent: Option<&gtk::Widget>,
    menu: &gio::Menu,
    x: f64,
    y: f64,
    on_open: &impl Fn(&gtk::Popover, &gtk::Box),
) -> Option<gtk::Popover> {
    let parent = parent?;

    let slot = gtk::Box::builder()
        .css_classes(["menu-card", "menu-reactions"])
        .halign(gtk::Align::Start)
        .visible(false)
        .build();
    let items = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .css_classes(["menu-card", "menu-items"])
        .build();
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .build();
    content.append(&slot);
    content.append(&items);

    let popover = gtk::Popover::builder()
        .child(&content)
        .has_arrow(false)
        .halign(gtk::Align::Start)
        .css_classes(["message-menu"])
        .build();
    popover.set_parent(parent);
    popover.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
    popover.connect_closed(|popover| {
        let popover = popover.clone();
        glib::idle_add_local_once(move || popover.unparent());
    });

    let mut has_custom = false;
    for index in 0..menu.n_items() {
        if menu.item_attribute_value(index, "custom", None).is_some() {
            has_custom = true;
            continue;
        }
        let Some(action) = menu
            .item_attribute_value(index, "action", Some(glib::VariantTy::STRING))
            .and_then(|value| value.get::<String>())
        else {
            continue;
        };
        let label = menu
            .item_attribute_value(index, "label", Some(glib::VariantTy::STRING))
            .and_then(|value| value.get::<String>())
            .unwrap_or_default();
        let target = menu.item_attribute_value(index, "target", None);
        if is_destructive(&action) && items.first_child().is_some() {
            items.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        }
        items.append(&menu_button(&popover, &label, &action, target.as_ref()));
    }
    if has_custom {
        on_open(&popover, &slot);
    }
    popover.popup();
    Some(popover)
}

fn is_destructive(action: &str) -> bool {
    action.ends_with(".delete")
}

fn menu_button(
    popover: &gtk::Popover,
    label: &str,
    action: &str,
    target: Option<&glib::Variant>,
) -> gtk::Button {
    let icon = gtk::Image::builder().pixel_size(16).build();
    if let Some(name) = menu_icon(action) {
        icon.set_icon_name(Some(name));
    }
    let content = gtk::Box::builder().spacing(12).build();
    content.append(&icon);
    content.append(&gtk::Label::builder().label(label).xalign(0.0).build());

    let button = gtk::Button::builder()
        .child(&content)
        .css_classes(["flat", "menu-item"])
        .build();
    if is_destructive(action) {
        button.add_css_class("destructive");
    }
    // The target goes first: GtkActionable warns on a type mismatch otherwise.
    button.set_action_target_value(target);
    button.set_action_name(Some(action));
    let popover = popover.downgrade();
    button.connect_clicked(move |_| {
        if let Some(popover) = popover.upgrade() {
            popover.popdown();
        }
    });
    button
}

/// Hides or shows the chat list. Copies outside the list show only while it is hidden.
pub fn sidebar_button(is_in_sidebar: bool) -> gtk::Button {
    let button = gtk::Button::builder()
        .icon_name("ggram-sidebar-symbolic")
        .tooltip_text(gettext("Toggle Chat List"))
        .action_name("win.toggle-sidebar")
        .valign(gtk::Align::Center)
        .visible(is_in_sidebar)
        .build();
    button.update_property(&[gtk::accessible::Property::Label(&gettext(
        "Toggle Chat List",
    ))]);

    // The outermost split view holds the chat list, an inner one the profile panel.
    button.connect_root_notify(move |button| {
        let mut split = None;
        let mut ancestor = button.parent();
        while let Some(widget) = ancestor {
            ancestor = widget.parent();
            split = widget.downcast::<adw::OverlaySplitView>().ok().or(split);
        }
        let Some(split) = split else {
            return;
        };
        let update = {
            let button = button.downgrade();
            move |split: &adw::OverlaySplitView| {
                if let Some(button) = button.upgrade() {
                    button.set_visible(
                        !split.is_collapsed() && split.shows_sidebar() == is_in_sidebar,
                    );
                }
            }
        };
        update(&split);
        split.connect_show_sidebar_notify(update.clone());
        split.connect_collapsed_notify(update);
    });
    button
}

pub fn confirm(
    parent: &impl IsA<gtk::Widget>,
    heading: &str,
    body: &str,
    accept_label: &str,
    on_accept: impl Fn() + 'static,
) {
    let dialog = adw::AlertDialog::new(Some(heading), Some(body));
    let cancel = gettext("_Cancel");
    dialog.add_responses(&[("cancel", &cancel), ("accept", accept_label)]);
    dialog.set_response_appearance("accept", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    dialog.connect_response(Some("accept"), move |_, _| on_accept());
    dialog.present(Some(parent));
}

/// Off when the desktop asks for reduced motion (`gtk-enable-animations`).
pub fn animations_enabled() -> bool {
    gtk::Settings::default().is_some_and(|settings| settings.is_gtk_enable_animations())
}
