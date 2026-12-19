use qrcode::{Color, EcLevel, QrCode};
use relm4::gtk::{self, cairo, prelude::*};
use std::f64::consts::{FRAC_PI_2, PI};

const FINDER_MODULES: usize = 7;

pub(super) fn show(area: &gtk::DrawingArea, link: &str) {
    let Ok(code) = QrCode::with_error_correction_level(link, EcLevel::H) else {
        return;
    };
    let modules = code.width();
    let colors = code.to_colors();
    area.set_draw_func(move |area, cr, width, height| {
        let ink = area.color();
        cr.set_source_rgba(
            f64::from(ink.red()),
            f64::from(ink.green()),
            f64::from(ink.blue()),
            f64::from(ink.alpha()),
        );
        let cell = f64::from(width.min(height)) / modules as f64;
        for (index, color) in colors.iter().enumerate() {
            let (x, y) = (index % modules, index / modules);
            if *color == Color::Dark && !in_finder(x, y, modules) {
                cr.rectangle(
                    (x as f64 + 0.08) * cell,
                    (y as f64 + 0.08) * cell,
                    0.84 * cell,
                    0.84 * cell,
                );
            }
        }
        let far = (modules - FINDER_MODULES) as f64 * cell;
        for (x, y) in [(0.0, 0.0), (far, 0.0), (0.0, far)] {
            finder(cr, x, y, cell);
        }
        let _ = cr.fill();
    });
    area.queue_draw();
}

fn in_finder(x: usize, y: usize, modules: usize) -> bool {
    let near = |v: usize| v < FINDER_MODULES;
    let far = |v: usize| v >= modules - FINDER_MODULES;
    (near(x) && near(y)) || (far(x) && near(y)) || (near(x) && far(y))
}

fn finder(cr: &cairo::Context, x: f64, y: f64, cell: f64) {
    rounded_rect(cr, x, y, 7.0 * cell, 2.0 * cell);
    rounded_rect(cr, x + cell, y + cell, 5.0 * cell, 1.2 * cell);
    rounded_rect(cr, x + 2.0 * cell, y + 2.0 * cell, 3.0 * cell, 0.8 * cell);
    cr.set_fill_rule(cairo::FillRule::EvenOdd);
}

fn rounded_rect(cr: &cairo::Context, x: f64, y: f64, side: f64, radius: f64) {
    cr.new_sub_path();
    cr.arc(x + side - radius, y + radius, radius, -FRAC_PI_2, 0.0);
    cr.arc(x + side - radius, y + side - radius, radius, 0.0, FRAC_PI_2);
    cr.arc(x + radius, y + side - radius, radius, FRAC_PI_2, PI);
    cr.arc(x + radius, y + radius, radius, PI, 3.0 * FRAC_PI_2);
    cr.close_path();
}
