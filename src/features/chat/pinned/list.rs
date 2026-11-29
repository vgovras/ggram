use relm4::gtk::{self, glib, prelude::*};
use tdlib_rs::types::File;

const LIST_HEIGHT: i32 = 400;

/// A popover with every pinned message, newest first, built when it opens. Picking a row
/// closes it and calls `on_pick` with the row's index.
pub fn show(
    button: &gtk::Button,
    messages: &[(i64, String, Option<File>)],
    on_pick: impl Fn(usize) + 'static,
) {
    let count = messages.len();
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["navigation-sidebar"])
        .build();
    for (index, (_, text, _)) in messages.iter().enumerate() {
        let number = gtk::Label::builder()
            .label(format!("#{}", count - index))
            .css_classes(["accent", "numeric"])
            .build();
        let text = gtk::Label::builder()
            .label(text)
            .xalign(0.0)
            .hexpand(true)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .single_line_mode(true)
            .max_width_chars(36)
            .build();
        let row = gtk::Box::builder().spacing(12).build();
        row.append(&number);
        row.append(&text);
        list.append(&row);
    }

    let popover = gtk::Popover::new();
    let scrolled = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .max_content_height(LIST_HEIGHT)
        .child(&list)
        .build();
    popover.set_child(Some(&scrolled));
    popover.set_parent(button);

    let weak_popover = popover.downgrade();
    list.connect_row_activated(move |_, row| {
        on_pick(usize::try_from(row.index()).unwrap_or_default());
        if let Some(popover) = weak_popover.upgrade() {
            popover.popdown();
        }
    });
    popover.connect_closed(|popover| {
        let popover = popover.clone();
        glib::idle_add_local_once(move || popover.unparent());
    });
    popover.popup();
}
