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
    add_context_menu_with(widget, menu, |_| {});
}

/// `on_open` runs at each opening, before the popover shows, to add the popover's custom
/// children that the menu names.
pub fn add_context_menu_with(
    widget: &impl IsA<gtk::Widget>,
    menu: &gio::Menu,
    on_open: impl Fn(&gtk::PopoverMenu) + Clone + 'static,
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
fn popup_menu(
    parent: Option<&gtk::Widget>,
    menu: &gio::Menu,
    x: f64,
    y: f64,
    on_open: &impl Fn(&gtk::PopoverMenu),
) {
    let Some(parent) = parent else {
        return;
    };

    let popover = gtk::PopoverMenu::from_model(Some(menu));
    popover.set_parent(parent);
    popover.set_has_arrow(false);
    popover.set_halign(gtk::Align::Start);
    popover.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
    popover.connect_closed(|popover| {
        let popover = popover.clone();
        glib::idle_add_local_once(move || popover.unparent());
    });
    on_open(&popover);
    popover.popup();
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
