//! Inertia for a list that grows while it moves. GTK's own glides to fixed positions, so once
//! older messages load above the view it jumps back over all of them.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use relm4::gtk;
use relm4::gtk::prelude::*;
use relm4::gtk::{gdk, glib};

/// The next three match GtkScrolledWindow.
const FRICTION: f64 = 4.0;
const TOUCHPAD_FACTOR: f64 = 2.5;
const WHEEL_EXPONENT: f64 = 2.0 / 3.0;
/// Pixels per second.
const MIN_VELOCITY: f64 = 1.0;

#[derive(Clone)]
pub struct Glide {
    scroller: gtk::ScrolledWindow,
    tick: Rc<RefCell<Option<gtk::TickCallbackId>>>,
}

struct Motion {
    velocity: Cell<f64>,
    /// The exact position, and the value it was set to: the list may round that or move it.
    position: Cell<f64>,
    shown: Cell<f64>,
    time: Cell<Option<i64>>,
}

impl Glide {
    pub fn install(scroller: &gtk::ScrolledWindow) -> Self {
        let glide = Self {
            scroller: scroller.clone(),
            tick: Rc::default(),
        };
        let controller = gtk::EventControllerScroll::new(
            gtk::EventControllerScrollFlags::VERTICAL | gtk::EventControllerScrollFlags::KINETIC,
        );
        // Before GTK's own controller, which still does everything but the inertia.
        controller.set_propagation_phase(gtk::PropagationPhase::Capture);
        let tick = glide.tick.clone();
        controller.connect_scroll_begin(move |_| stop(&tick));
        let tick = glide.tick.clone();
        controller.connect_scroll(move |_, _, _| {
            stop(&tick);
            glib::Propagation::Proceed
        });
        let (weak, tick) = (scroller.downgrade(), glide.tick.clone());
        controller.connect_decelerate(move |controller, _, velocity| {
            if let Some(scroller) = weak.upgrade() {
                start(&scroller, &tick, velocity, controller.unit());
            }
        });
        scroller.add_controller(controller);

        let press = gtk::GestureClick::builder()
            .button(0)
            .propagation_phase(gtk::PropagationPhase::Capture)
            .build();
        let tick = glide.tick.clone();
        press.connect_pressed(move |_, _, _, _| stop(&tick));
        scroller.add_controller(press);
        glide
    }

    pub fn stop(&self) {
        stop(&self.tick);
    }

    /// Call before rows are added above: GTK may be bouncing off the edge they move away.
    pub fn leave_top(&self) {
        let adjustment = self.scroller.vadjustment();
        if adjustment.value() <= adjustment.lower() {
            cancel_gtk_inertia(&self.scroller);
        }
    }
}

fn stop(tick: &RefCell<Option<gtk::TickCallbackId>>) {
    if let Some(tick) = tick.take() {
        tick.remove();
    }
}

/// Turning kinetic scrolling off is the only way to stop a running one.
fn cancel_gtk_inertia(scroller: &gtk::ScrolledWindow) {
    scroller.set_kinetic_scrolling(false);
    scroller.set_kinetic_scrolling(true);
}

fn start(
    scroller: &gtk::ScrolledWindow,
    tick: &Rc<RefCell<Option<gtk::TickCallbackId>>>,
    velocity: f64,
    unit: gdk::ScrollUnit,
) {
    stop(tick);
    let adjustment = scroller.vadjustment();
    let value = adjustment.value();
    let is_at_edge = if velocity < 0.0 {
        value <= adjustment.lower()
    } else {
        value >= adjustment.upper() - adjustment.page_size()
    };
    // GTK draws the bounce.
    if is_at_edge {
        return;
    }

    let factor = match unit {
        gdk::ScrollUnit::Wheel => adjustment.page_size().powf(WHEEL_EXPONENT),
        _ => TOUCHPAD_FACTOR,
    };
    let motion = Motion {
        velocity: Cell::new(velocity * factor),
        position: Cell::new(value),
        shown: Cell::new(value),
        time: Cell::new(None),
    };
    let running = tick.clone();
    let id = scroller.add_tick_callback(move |scroller, clock| {
        let now = clock.frame_time();
        match motion.time.replace(Some(now)) {
            None => cancel_gtk_inertia(scroller),
            Some(before) => motion.advance(&scroller.vadjustment(), (now - before) as f64 / 1e6),
        }
        if motion.velocity.get().abs() > MIN_VELOCITY {
            return glib::ControlFlow::Continue;
        }
        running.take();
        glib::ControlFlow::Break
    });
    tick.replace(Some(id));
}

impl Motion {
    fn advance(&self, adjustment: &gtk::Adjustment, seconds: f64) {
        let moved = adjustment.value() - self.shown.get();
        if moved.abs() >= 1.0 {
            self.position.set(self.position.get() + moved);
        }

        let velocity = self.velocity.get();
        let slowed = velocity * (-FRICTION * seconds).exp();
        let bottom = (adjustment.upper() - adjustment.page_size()).max(adjustment.lower());
        // At an edge the glide waits for more messages until it runs out.
        let position = (self.position.get() + (velocity - slowed) / FRICTION)
            .clamp(adjustment.lower(), bottom);
        self.velocity.set(slowed);
        self.position.set(position);
        adjustment.set_value(position);
        self.shown.set(adjustment.value());
    }
}
