//! The handle between the chat list and the chat. Only dragging it changes the list's width:
//! resizing the window never re-allocates the chat rows.

use std::cell::Cell;
use std::rc::Rc;

use gettextrs::gettext;
use relm4::adw::prelude::*;
use relm4::gtk::{gdk, glib};
use relm4::{adw, gtk};

use crate::features::profile;
use crate::modules::preferences::{self, SIDEBAR_WIDTH};

const MAX_WIDTH: i32 = 520;
/// The narrowest chat beside the list; with less, the window shows one pane.
const MIN_CONTENT_WIDTH: i32 = 304;
const HANDLE_WIDTH: i32 = 6;
const KEY_STEP: i32 = 10;

pub fn collapse_condition(sidebar_width: i32) -> adw::BreakpointCondition {
    adw::BreakpointCondition::new_length(
        adw::BreakpointConditionLengthType::MaxWidth,
        f64::from(sidebar_width + MIN_CONTENT_WIDTH),
        adw::LengthUnit::Sp,
    )
}

#[derive(Clone)]
struct Resizer {
    split: adw::OverlaySplitView,
    handle: gtk::Box,
    collapse: adw::Breakpoint,
    collapse_panel: adw::Breakpoint,
    width: Rc<Cell<i32>>,
}

pub fn install(
    split: &adw::OverlaySplitView,
    content: &gtk::Overlay,
    collapse: adw::Breakpoint,
    collapse_panel: adw::Breakpoint,
) {
    let handle = gtk::Box::builder()
        .css_classes(["sidebar-handle"])
        .halign(gtk::Align::Start)
        .width_request(HANDLE_WIDTH)
        .focusable(true)
        .accessible_role(gtk::AccessibleRole::Separator)
        .build();
    handle.set_cursor_from_name(Some("col-resize"));
    handle.update_property(&[gtk::accessible::Property::Label(&gettext(
        "Chat list width",
    ))]);
    content.add_overlay(&handle);
    let shown = handle.clone();
    let update = move |split: &adw::OverlaySplitView| {
        shown.set_visible(split.shows_sidebar() && !split.is_collapsed());
    };
    split.connect_show_sidebar_notify(update.clone());
    split.connect_collapsed_notify(update);

    let resizer = Resizer {
        split: split.clone(),
        handle,
        collapse,
        collapse_panel,
        width: Rc::new(Cell::new(SIDEBAR_WIDTH)),
    };
    resizer.apply(preferences::load().sidebar_width.min(MAX_WIDTH));

    // Leaving the one-pane layout restores the width from before the last drag.
    let after_collapse = resizer.clone();
    resizer.split.connect_collapsed_notify(move |split| {
        if !split.is_collapsed() {
            let resizer = after_collapse.clone();
            glib::idle_add_local_once(move || resizer.apply(resizer.width.get()));
        }
    });
    resizer.add_drag();
    resizer.add_keys();
}

impl Resizer {
    fn apply(&self, width: i32) {
        self.width.set(width);
        self.collapse
            .set_condition(Some(&collapse_condition(width)));
        self.collapse_panel
            .set_condition(Some(&profile::collapse_condition(width)));
        if self.split.is_collapsed() {
            return;
        }
        let width = f64::from(width);
        // The minimum may never pass the maximum, not even between the two calls.
        if width > self.split.max_sidebar_width() {
            self.split.set_max_sidebar_width(width);
            self.split.set_min_sidebar_width(width);
        } else {
            self.split.set_min_sidebar_width(width);
            self.split.set_max_sidebar_width(width);
        }
    }

    /// Stops short of the width at which the window would turn into one pane.
    fn resize(&self, width: i32) {
        let room = self.split.width() - MIN_CONTENT_WIDTH - 1;
        let content = self.split.sidebar().map_or(SIDEBAR_WIDTH, |sidebar| {
            sidebar.measure(gtk::Orientation::Horizontal, -1).0
        });
        let width = width.min(room).min(MAX_WIDTH).max(content);
        if width != self.width.get() {
            self.apply(width);
        }
    }

    fn save(&self) {
        let width = self.width.get();
        preferences::update(|preferences| preferences.sidebar_width = width);
    }

    /// The gesture sits on the split view, which stays put while the handle moves under it.
    fn add_drag(&self) {
        let drag = gtk::GestureDrag::builder()
            .propagation_phase(gtk::PropagationPhase::Capture)
            .build();
        let start_width = Rc::new(Cell::new(SIDEBAR_WIDTH));

        let (this, start) = (self.clone(), start_width.clone());
        drag.connect_drag_begin(move |drag, x, y| {
            let is_on_handle = this.handle.is_visible()
                && this
                    .split
                    .pick(x, y, gtk::PickFlags::DEFAULT)
                    .is_some_and(|widget| widget == this.handle);
            if !is_on_handle {
                drag.set_state(gtk::EventSequenceState::Denied);
                return;
            }
            drag.set_state(gtk::EventSequenceState::Claimed);
            this.handle.add_css_class("dragging");
            start.set(this.width.get());
        });
        let this = self.clone();
        drag.connect_drag_update(move |_, offset, _| {
            if !this.handle.has_css_class("dragging") {
                return;
            }
            let is_rtl = this.split.direction() == gtk::TextDirection::Rtl;
            let offset = if is_rtl { -offset } else { offset };
            this.resize(start_width.get() + offset.round() as i32);
        });
        let this = self.clone();
        drag.connect_drag_end(move |_, _, _| {
            if this.handle.has_css_class("dragging") {
                this.handle.remove_css_class("dragging");
                this.save();
            }
        });
        self.split.add_controller(drag);
    }

    fn add_keys(&self) {
        let keys = gtk::EventControllerKey::new();
        let this = self.clone();
        keys.connect_key_pressed(move |_, key, _, _| {
            let width = match key {
                gdk::Key::Left => this.width.get() - KEY_STEP,
                gdk::Key::Right => this.width.get() + KEY_STEP,
                gdk::Key::Home => SIDEBAR_WIDTH,
                _ => return glib::Propagation::Proceed,
            };
            this.resize(width);
            this.save();
            glib::Propagation::Stop
        });
        self.handle.add_controller(keys);
    }
}
