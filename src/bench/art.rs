//! Drawn pictures for the bench and the shots, rendered by GTK's own renderer.

use relm4::gtk;
use relm4::gtk::prelude::*;
use relm4::gtk::{gdk, gdk_pixbuf, glib, graphene, gsk, pango};

#[derive(Clone, Copy)]
pub enum Scene {
    Lake,
    City,
    Beach,
    Forest,
}

pub const SCENES: [Scene; 4] = [Scene::Lake, Scene::City, Scene::Beach, Scene::Forest];

pub type Gradient = (u32, u32);

/// The design's seven avatar gradients (`--avatar-*-top` / `-bottom` in `data/base.css`).
pub const AVATAR_GRADIENTS: [Gradient; 7] = [
    (0xff885e, 0xff516a),
    (0xffcd6a, 0xffa85c),
    (0x82b1ff, 0x665fff),
    (0xa0de7e, 0x54cb68),
    (0x53edd6, 0x28c9b7),
    (0x72d5fd, 0x2a9ef1),
    (0xe0a2f3, 0xd669ed),
];

enum Shape {
    Poly(&'static [(f32, f32)]),
    Circle(f32, f32, f32),
    Tower { x: f32, w: f32, top: f32 },
}

/// A shape filled with a vertical gradient over its own height. Colours are `0xAARRGGBB`.
struct Layer {
    top: u32,
    bottom: u32,
    shape: Shape,
}

const fn flat(color: u32, shape: Shape) -> Layer {
    Layer {
        top: color,
        bottom: color,
        shape,
    }
}

const fn fade(top: u32, bottom: u32, shape: Shape) -> Layer {
    Layer { top, bottom, shape }
}

const LAKE: &[Layer] = &[
    fade(
        0xff2b3a67,
        0xffffb37a,
        Shape::Poly(&[(0.0, 0.0), (1.0, 0.0), (1.0, 0.62), (0.0, 0.62)]),
    ),
    flat(0xffffe8b0, Shape::Circle(0.62, 0.42, 0.07)),
    fade(
        0xff9a7aa0,
        0xff6b5b8f,
        Shape::Poly(&[
            (0.0, 0.62),
            (0.0, 0.52),
            (0.15, 0.38),
            (0.3, 0.5),
            (0.5, 0.3),
            (0.7, 0.48),
            (0.85, 0.36),
            (1.0, 0.5),
            (1.0, 0.62),
        ]),
    ),
    fade(
        0xff6a5a8c,
        0xff4a4a7a,
        Shape::Poly(&[
            (0.0, 0.62),
            (0.0, 0.5),
            (0.2, 0.44),
            (0.4, 0.55),
            (0.6, 0.42),
            (0.8, 0.54),
            (1.0, 0.46),
            (1.0, 0.62),
        ]),
    ),
    fade(
        0xfff3a77d,
        0xff2f3f78,
        Shape::Poly(&[(0.0, 0.62), (1.0, 0.62), (1.0, 1.0), (0.0, 1.0)]),
    ),
    flat(
        0x40ffe8b0,
        Shape::Poly(&[(0.57, 0.62), (0.67, 0.62), (0.7, 1.0), (0.54, 1.0)]),
    ),
    flat(
        0xff1d2a4d,
        Shape::Poly(&[
            (0.0, 0.78),
            (0.1, 0.66),
            (0.2, 0.78),
            (0.3, 0.9),
            (0.0, 1.0),
        ]),
    ),
    flat(
        0xff14213d,
        Shape::Poly(&[(0.04, 0.9), (0.08, 0.7), (0.12, 0.9)]),
    ),
    flat(
        0xff14213d,
        Shape::Poly(&[(0.11, 0.96), (0.16, 0.74), (0.21, 0.96)]),
    ),
    flat(
        0xff14213d,
        Shape::Poly(&[(0.88, 0.94), (0.93, 0.72), (0.98, 0.94)]),
    ),
    flat(
        0xff14213d,
        Shape::Poly(&[(0.8, 1.0), (0.85, 0.82), (0.9, 1.0)]),
    ),
];

const CITY: &[Layer] = &[
    fade(
        0xff0b1030,
        0xff2a3a7a,
        Shape::Poly(&[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]),
    ),
    flat(0xfff5f1d8, Shape::Circle(0.75, 0.15, 0.08)),
    flat(0xccffffff, Shape::Circle(0.1, 0.06, 0.004)),
    flat(0xccffffff, Shape::Circle(0.28, 0.12, 0.003)),
    flat(0xccffffff, Shape::Circle(0.42, 0.05, 0.004)),
    flat(0xccffffff, Shape::Circle(0.55, 0.2, 0.003)),
    flat(0xccffffff, Shape::Circle(0.9, 0.32, 0.004)),
    flat(0xccffffff, Shape::Circle(0.18, 0.26, 0.003)),
    flat(
        0xff1a2150,
        Shape::Tower {
            x: 0.02,
            w: 0.22,
            top: 0.5,
        },
    ),
    flat(
        0xff1a2150,
        Shape::Tower {
            x: 0.3,
            w: 0.18,
            top: 0.4,
        },
    ),
    flat(
        0xff1a2150,
        Shape::Tower {
            x: 0.58,
            w: 0.2,
            top: 0.52,
        },
    ),
    flat(
        0xff1a2150,
        Shape::Tower {
            x: 0.8,
            w: 0.18,
            top: 0.45,
        },
    ),
    flat(
        0xff10163a,
        Shape::Tower {
            x: 0.0,
            w: 0.16,
            top: 0.66,
        },
    ),
    flat(
        0xff10163a,
        Shape::Tower {
            x: 0.18,
            w: 0.24,
            top: 0.6,
        },
    ),
    flat(
        0xff10163a,
        Shape::Tower {
            x: 0.46,
            w: 0.2,
            top: 0.7,
        },
    ),
    flat(
        0xff10163a,
        Shape::Tower {
            x: 0.7,
            w: 0.3,
            top: 0.62,
        },
    ),
];

const BEACH: &[Layer] = &[
    fade(
        0xff5b2a86,
        0xffff8a5b,
        Shape::Poly(&[(0.0, 0.0), (1.0, 0.0), (1.0, 0.55), (0.0, 0.55)]),
    ),
    flat(0xffffd27a, Shape::Circle(0.5, 0.5, 0.09)),
    fade(
        0xffff9a6b,
        0xff2b3a8f,
        Shape::Poly(&[(0.0, 0.55), (1.0, 0.55), (1.0, 1.0), (0.0, 1.0)]),
    ),
    flat(
        0x40ffd27a,
        Shape::Poly(&[(0.46, 0.56), (0.54, 0.56), (0.56, 0.9), (0.44, 0.9)]),
    ),
    flat(
        0x30ffffff,
        Shape::Poly(&[
            (0.0, 0.66),
            (0.1, 0.64),
            (0.25, 0.67),
            (0.4, 0.65),
            (0.6, 0.68),
            (0.8, 0.65),
            (1.0, 0.67),
            (1.0, 0.7),
            (0.0, 0.7),
        ]),
    ),
    flat(
        0x40ffffff,
        Shape::Poly(&[
            (0.0, 0.78),
            (0.2, 0.76),
            (0.4, 0.79),
            (0.65, 0.76),
            (0.85, 0.79),
            (1.0, 0.77),
            (1.0, 0.82),
            (0.0, 0.82),
        ]),
    ),
    fade(
        0xfff2c98a,
        0xffd9a066,
        Shape::Poly(&[
            (0.0, 0.9),
            (0.25, 0.86),
            (0.5, 0.89),
            (0.75, 0.85),
            (1.0, 0.88),
            (1.0, 1.0),
            (0.0, 1.0),
        ]),
    ),
    flat(
        0xff1a1a2e,
        Shape::Poly(&[(0.8, 0.95), (0.82, 0.55), (0.84, 0.53), (0.83, 0.95)]),
    ),
    flat(
        0xff1a1a2e,
        Shape::Poly(&[(0.83, 0.53), (0.7, 0.5), (0.65, 0.58), (0.76, 0.52)]),
    ),
    flat(
        0xff1a1a2e,
        Shape::Poly(&[(0.83, 0.53), (0.96, 0.49), (1.0, 0.57), (0.9, 0.52)]),
    ),
    flat(
        0xff1a1a2e,
        Shape::Poly(&[(0.83, 0.53), (0.74, 0.42), (0.7, 0.44), (0.8, 0.52)]),
    ),
    flat(
        0xff1a1a2e,
        Shape::Poly(&[(0.83, 0.53), (0.92, 0.42), (0.96, 0.45), (0.86, 0.54)]),
    ),
];

const FOREST: &[Layer] = &[
    fade(
        0xffcfe8ff,
        0xfffff3d6,
        Shape::Poly(&[(0.0, 0.0), (1.0, 0.0), (1.0, 0.6), (0.0, 0.6)]),
    ),
    flat(0xfff7d77a, Shape::Circle(0.8, 0.2, 0.06)),
    flat(
        0xff8fcf7a,
        Shape::Poly(&[
            (0.0, 0.5),
            (0.3, 0.38),
            (0.6, 0.48),
            (1.0, 0.36),
            (1.0, 1.0),
            (0.0, 1.0),
        ]),
    ),
    flat(
        0xff5fb36a,
        Shape::Poly(&[
            (0.0, 0.62),
            (0.25, 0.5),
            (0.55, 0.6),
            (0.85, 0.48),
            (1.0, 0.55),
            (1.0, 1.0),
            (0.0, 1.0),
        ]),
    ),
    flat(
        0x80ffffff,
        Shape::Poly(&[(0.0, 0.52), (1.0, 0.5), (1.0, 0.62), (0.0, 0.64)]),
    ),
    flat(
        0xff3c8f5a,
        Shape::Poly(&[
            (0.0, 0.76),
            (0.3, 0.64),
            (0.7, 0.74),
            (1.0, 0.62),
            (1.0, 1.0),
            (0.0, 1.0),
        ]),
    ),
    flat(
        0xffe8d9a8,
        Shape::Poly(&[
            (0.42, 0.7),
            (0.5, 0.7),
            (0.58, 0.8),
            (0.46, 0.88),
            (0.66, 0.96),
            (0.7, 1.0),
            (0.3, 1.0),
            (0.34, 0.94),
            (0.5, 0.86),
            (0.4, 0.8),
        ]),
    ),
    flat(
        0xff2a6e4a,
        Shape::Poly(&[
            (0.0, 0.9),
            (0.15, 0.82),
            (0.3, 0.92),
            (0.3, 1.0),
            (0.0, 1.0),
        ]),
    ),
    flat(
        0xff2a6e4a,
        Shape::Poly(&[
            (0.7, 0.92),
            (0.85, 0.8),
            (1.0, 0.88),
            (1.0, 1.0),
            (0.7, 1.0),
        ]),
    ),
    flat(
        0xff1f5a3c,
        Shape::Poly(&[(0.04, 0.82), (0.09, 0.6), (0.14, 0.82)]),
    ),
    flat(
        0xff1f5a3c,
        Shape::Poly(&[(0.86, 0.78), (0.92, 0.52), (0.98, 0.78)]),
    ),
];

impl Scene {
    pub fn size(self) -> (i32, i32) {
        match self {
            Scene::City => (960, 1280),
            _ => (1280, 960),
        }
    }

    pub fn mini_size(self) -> (i32, i32) {
        match self {
            Scene::City => (30, 40),
            _ => (40, 30),
        }
    }

    fn layers(self) -> &'static [Layer] {
        match self {
            Scene::Lake => LAKE,
            Scene::City => CITY,
            Scene::Beach => BEACH,
            Scene::Forest => FOREST,
        }
    }
}

fn rgba(argb: u32) -> gdk::RGBA {
    let [a, r, g, b] = argb.to_be_bytes();
    gdk::RGBA::new(
        f32::from(r) / 255.0,
        f32::from(g) / 255.0,
        f32::from(b) / 255.0,
        f32::from(a) / 255.0,
    )
}

fn opaque(rgb: u32) -> u32 {
    0xff00_0000 | rgb
}

fn vertical_gradient(
    snapshot: &gtk::Snapshot,
    top: u32,
    bottom: u32,
    y0: f32,
    y1: f32,
    width: f32,
) {
    snapshot.append_linear_gradient(
        &graphene::Rect::new(0.0, y0, width, y1 - y0),
        &graphene::Point::new(0.0, y0),
        &graphene::Point::new(0.0, y1),
        &[
            gsk::ColorStop::new(0.0, rgba(top)),
            gsk::ColorStop::new(1.0, rgba(bottom)),
        ],
    );
}

fn poly_path(points: &[(f32, f32)], width: f32, height: f32) -> gsk::Path {
    let builder = gsk::PathBuilder::new();
    for (index, (x, y)) in points.iter().enumerate() {
        match index {
            0 => builder.move_to(x * width, y * height),
            _ => builder.line_to(x * width, y * height),
        }
    }
    builder.close();
    builder.to_path()
}

fn tower_polygon(x: f32, w: f32, top: f32) -> [(f32, f32); 4] {
    [(x, top), (x + w, top), (x + w, 1.0), (x, 1.0)]
}

fn paint_windows(snapshot: &gtk::Snapshot, x: f32, w: f32, top: f32, width: f32, height: f32) {
    const CELL: f32 = 34.0;
    let lit = rgba(opaque(0xffd36b));
    let columns = (w * width / CELL) as i32;
    let rows = ((1.0 - top) * height / CELL) as i32;
    for column in 1..columns {
        for row in 1..rows {
            if (column * 7 + row * 3 + (x * 100.0) as i32) % 3 != 0 {
                snapshot.append_color(
                    &lit,
                    &graphene::Rect::new(
                        x * width + column as f32 * CELL,
                        top * height + row as f32 * CELL,
                        14.0,
                        18.0,
                    ),
                );
            }
        }
    }
}

pub fn paint_scene(scene: Scene, width: i32, height: i32) -> gsk::RenderNode {
    let (w, h) = (width as f32, height as f32);
    let snapshot = gtk::Snapshot::new();
    for layer in scene.layers() {
        let (path, y0, y1) = match &layer.shape {
            Shape::Poly(points) => {
                let ys = points.iter().map(|point| point.1);
                let top = ys.clone().fold(1.0, f32::min);
                let bottom = ys.fold(0.0, f32::max);
                (poly_path(points, w, h), top * h, bottom * h)
            }
            Shape::Circle(x, y, radius) => {
                let builder = gsk::PathBuilder::new();
                builder.add_circle(&graphene::Point::new(x * w, y * h), radius * w);
                let span = radius * w;
                (builder.to_path(), y * h - span, y * h + span)
            }
            Shape::Tower { x, w: tower_w, top } => (
                poly_path(&tower_polygon(*x, *tower_w, *top), w, h),
                top * h,
                h,
            ),
        };
        snapshot.push_fill(&path, gsk::FillRule::Winding);
        vertical_gradient(&snapshot, layer.top, layer.bottom, y0, y1, w);
        snapshot.pop();
        if let Shape::Tower { x, w: tower_w, top } = layer.shape {
            paint_windows(&snapshot, x, tower_w, top, w, h);
        }
    }
    snapshot.to_node().expect("a scene always draws something")
}

fn emoji_layout(emoji: &str, pixels: f64) -> pango::Layout {
    let layout = gtk::Label::new(None).create_pango_layout(Some(emoji));
    let mut font = pango::FontDescription::from_string("Noto Color Emoji");
    font.set_absolute_size(pixels * f64::from(pango::SCALE));
    layout.set_font_description(Some(&font));
    layout
}

fn append_centered_emoji(snapshot: &gtk::Snapshot, emoji: &str, pixels: f64, size: i32) {
    let layout = emoji_layout(emoji, pixels);
    let (text_w, text_h) = layout.pixel_size();
    snapshot.save();
    snapshot.translate(&graphene::Point::new(
        (size - text_w) as f32 / 2.0,
        (size - text_h) as f32 / 2.0,
    ));
    snapshot.append_layout(&layout, &rgba(opaque(0)));
    snapshot.restore();
}

pub const AVATAR_SIZE: i32 = 160;
pub const STICKER_SIZE: i32 = 512;

pub fn avatar(emoji: &str, gradient: Gradient) -> gsk::RenderNode {
    let size = AVATAR_SIZE;
    let snapshot = gtk::Snapshot::new();
    snapshot.append_linear_gradient(
        &graphene::Rect::new(0.0, 0.0, size as f32, size as f32),
        &graphene::Point::new(0.0, 0.0),
        &graphene::Point::new(size as f32, size as f32),
        &[
            gsk::ColorStop::new(0.0, rgba(opaque(gradient.0))),
            gsk::ColorStop::new(1.0, rgba(opaque(gradient.1))),
        ],
    );
    append_centered_emoji(&snapshot, emoji, f64::from(size) * 0.5, size);
    snapshot
        .to_node()
        .expect("an avatar always draws something")
}

const OUTLINE_OFFSETS: [(f32, f32); 8] = [
    (6.0, 0.0),
    (-6.0, 0.0),
    (0.0, 6.0),
    (0.0, -6.0),
    (4.2, 4.2),
    (-4.2, 4.2),
    (4.2, -4.2),
    (-4.2, -4.2),
];

/// A die-cut sticker: the emoji with a white outline made of eight sharp shadows 6 px around the glyph.
pub fn sticker() -> gsk::RenderNode {
    let white = rgba(opaque(0xffffff));
    let snapshot = gtk::Snapshot::new();
    let outline = OUTLINE_OFFSETS.map(|(dx, dy)| gsk::Shadow::new(white, dx, dy, 0.0));
    snapshot.push_shadow(&outline);
    append_centered_emoji(&snapshot, "🥳", 380.0, STICKER_SIZE);
    snapshot.pop();
    snapshot
        .to_node()
        .expect("a sticker always draws something")
}

fn pixbuf(node: &gsk::RenderNode, width: i32, height: i32, alpha: bool) -> gdk_pixbuf::Pixbuf {
    let renderer = gsk::CairoRenderer::new();
    renderer
        .realize_for_display(&gdk::Display::default().expect("a display"))
        .expect("the cairo renderer realizes");
    let texture = renderer.render_texture(
        node,
        Some(&graphene::Rect::new(0.0, 0.0, width as f32, height as f32)),
    );
    renderer.unrealize();

    let mut downloader = gdk::TextureDownloader::new(&texture);
    downloader.set_format(if alpha {
        gdk::MemoryFormat::R8g8b8a8
    } else {
        gdk::MemoryFormat::R8g8b8
    });
    let (bytes, stride) = downloader.download_bytes();
    gdk_pixbuf::Pixbuf::from_bytes(
        &bytes,
        gdk_pixbuf::Colorspace::Rgb,
        alpha,
        8,
        width,
        height,
        stride as i32,
    )
}

pub fn write_jpeg(node: &gsk::RenderNode, width: i32, height: i32, path: &str) {
    let _ = pixbuf(node, width, height, false).savev(path, "jpeg", &[("quality", "88")]);
}

pub fn write_png(node: &gsk::RenderNode, width: i32, height: i32, path: &str) {
    let _ = pixbuf(node, width, height, true).savev(path, "png", &[]);
}

/// The scene's tiny JPEG, base64 encoded like a TDLib minithumbnail.
pub fn minithumbnail(scene: Scene) -> String {
    let (width, height) = scene.mini_size();
    let node = paint_scene(scene, width, height);
    let bytes = pixbuf(&node, width, height, false)
        .save_to_bufferv("jpeg", &[])
        .unwrap_or_default();
    glib::base64_encode(&bytes).into()
}
