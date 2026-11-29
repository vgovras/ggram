//! `make shots`: the bench window with synthetic chats rendered to PNGs in `build/shots`.

use std::time::Duration;

use relm4::adw::prelude::*;
use relm4::gtk::{gdk, glib, graphene};
use relm4::{adw, gtk};

use crate::app::AppMsg;
use crate::bench::NUMERIC_TITLE_INDEX;

const SETTLE: Duration = Duration::from_millis(700);
const OUT_DIR: &str = "build/shots";

enum Step {
    Size(i32, i32),
    Open(i64),
    Page(&'static str),
    Shot(&'static str),
    Click(&'static str),
    Type(&'static str),
    Search(&'static str),
    Dark,
    Icons,
    Top,
    List,
    Menu,
}

pub fn start(window: &adw::ApplicationWindow, input: &relm4::Sender<AppMsg>, chat_ids: &[i64]) {
    let _ = std::fs::create_dir_all(OUT_DIR);
    let first = chat_ids.first().copied().unwrap_or_default();
    let group = chat_ids.iter().copied().find(|id| *id < 0).unwrap_or(first);
    let numeric = chat_ids
        .get(NUMERIC_TITLE_INDEX as usize - 1)
        .copied()
        .unwrap_or(first);
    let steps = vec![
        Step::Size(1280, 736),
        Step::Open(first),
        Step::Shot("design-size"),
        Step::Size(728, 736),
        Step::Shot("just-wide"),
        Step::Size(1400, 900),
        Step::Shot("chat"),
        Step::Top,
        Step::Shot("chat-top"),
        Step::Menu,
        Step::Shot("menu"),
        Step::Open(group),
        Step::Shot("group"),
        Step::Open(numeric),
        Step::Shot("numeric"),
        Step::Click("Chat Info"),
        Step::Shot("profile"),
        Step::Click("Close Profile"),
        Step::Type("Привіт! Глянь, що вийшло з GTK 4"),
        Step::Shot("composer"),
        Step::Search("Оля"),
        Step::Shot("search"),
        Step::Search(""),
        Step::Icons,
        Step::Dark,
        Step::Shot("chat-dark"),
        Step::Page("Контакти"),
        Step::Shot("contacts"),
        Step::Page("Дзвінки"),
        Step::Shot("calls"),
        Step::Page("Налашт."),
        Step::Shot("settings"),
        Step::Page("Чати"),
        Step::Size(1000, 800),
        Step::Shot("medium"),
        Step::Size(420, 800),
        Step::Shot("narrow"),
        Step::List,
        Step::Shot("narrow-list"),
    ];
    let mut steps = steps.into_iter();
    let (window, input) = (window.clone(), input.clone());
    glib::timeout_add_local(SETTLE, move || {
        let Some(step) = steps.next() else {
            relm4::main_application().quit();
            return glib::ControlFlow::Break;
        };
        match step {
            Step::Size(width, height) => window.set_default_size(width, height),
            Step::Open(chat_id) => input.emit(AppMsg::ShowChat(chat_id)),
            Step::Page(tooltip) => click_tooltip(window.upcast_ref(), tooltip),
            Step::Shot(name) => save(&window, name),
            Step::Click(tooltip) => click_tooltip(window.upcast_ref(), tooltip),
            Step::Type(text) => {
                if let Some(view) = find_widget::<gtk::TextView>(window.upcast_ref()) {
                    view.buffer().set_text(text);
                }
            }
            Step::Search(query) => {
                if let Some(entry) = find_widget::<gtk::SearchEntry>(window.upcast_ref()) {
                    entry.set_text(query);
                }
            }
            Step::Icons => save_icon_sheet(),
            Step::Dark => {
                adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark)
            }
            Step::Top => scroll_to_top(window.upcast_ref()),
            Step::Menu => show_menu(window.upcast_ref()),
            Step::List => {
                if let Some(split) = find_widget::<adw::OverlaySplitView>(window.upcast_ref()) {
                    split.set_show_sidebar(true);
                }
            }
        }
        glib::ControlFlow::Continue
    });
}

fn scroll_to_top(window: &gtk::Widget) {
    if let Some(list) = super::run::find_message_list(window) {
        list.scroll_to(0, gtk::ListScrollFlags::NONE, None);
    }
}

/// The first mapped widget of this type, depth first.
fn find_widget<T: IsA<gtk::Widget>>(widget: &gtk::Widget) -> Option<T> {
    if let Some(found) = widget.downcast_ref::<T>()
        && found.is_mapped()
    {
        return Some(found.clone());
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        if let Some(found) = find_widget::<T>(&current) {
            return Some(found);
        }
        child = current.next_sibling();
    }
    None
}

/// Activates every visible toggle button or button with this tooltip (the rail's page buttons,
/// the header's Chat Info).
fn click_tooltip(widget: &gtk::Widget, tooltip: &str) {
    if let Some(button) = widget.downcast_ref::<gtk::ToggleButton>()
        && button.tooltip_text().as_deref() == Some(tooltip)
        && button.is_mapped()
    {
        button.set_active(true);
    }
    if let Some(button) = widget.downcast_ref::<gtk::Button>()
        && button.tooltip_text().as_deref() == Some(tooltip)
        && button.is_mapped()
    {
        button.emit_clicked();
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        click_tooltip(&current, tooltip);
        child = current.next_sibling();
    }
}

fn save(window: &adw::ApplicationWindow, name: &str) {
    let (width, height) = (window.width(), window.height());
    let paintable = gtk::WidgetPaintable::new(Some(window));
    let snapshot = gtk::Snapshot::new();
    paintable.snapshot(&snapshot, f64::from(width), f64::from(height));
    let Some(node) = snapshot.to_node() else {
        return;
    };
    let Some(renderer) = window.native().and_then(|native| native.renderer()) else {
        return;
    };
    let bounds = graphene::Rect::new(0.0, 0.0, width as f32, height as f32);
    let texture: gdk::Texture = renderer.render_texture(node, Some(&bounds));
    let _ = texture.save_to_png(format!("{OUT_DIR}/{name}.png"));
}

/// Every bundled icon at 32 px with its name, to spot glyphs GTK's SVG renderer drops.
fn save_icon_sheet() {
    let Ok(names) = gtk::gio::resources_enumerate_children(
        "/dev/ggram/Ggram/icons/scalable/actions",
        gtk::gio::ResourceLookupFlags::NONE,
    ) else {
        return;
    };
    let grid = gtk::Grid::builder()
        .row_spacing(8)
        .column_spacing(8)
        .css_classes(["background"])
        .build();
    for (index, name) in names.iter().enumerate() {
        let icon = name.trim_end_matches(".svg").to_string();
        let cell = gtk::Box::new(gtk::Orientation::Vertical, 2);
        cell.append(
            &gtk::Image::builder()
                .icon_name(&icon)
                .pixel_size(32)
                .build(),
        );
        let label = gtk::Label::new(Some(
            icon.trim_start_matches("ggram-")
                .trim_end_matches("-symbolic"),
        ));
        label.add_css_class("caption");
        cell.append(&label);
        cell.set_size_request(110, 56);
        let index = i32::try_from(index).unwrap_or_default();
        grid.attach(&cell, index % 10, index / 10, 1, 1);
    }
    let window = gtk::Window::builder()
        .child(&grid)
        .default_width(1150)
        .default_height(320)
        .build();
    window.present();
    glib::timeout_add_local_once(SETTLE, move || {
        let (width, height) = (window.width(), window.height());
        let paintable = gtk::WidgetPaintable::new(Some(&window));
        let snapshot = gtk::Snapshot::new();
        paintable.snapshot(&snapshot, f64::from(width), f64::from(height));
        if let (Some(node), Some(renderer)) = (
            snapshot.to_node(),
            window.native().and_then(|native| native.renderer()),
        ) {
            let bounds = graphene::Rect::new(0.0, 0.0, width as f32, height as f32);
            let texture: gdk::Texture = renderer.render_texture(node, Some(&bounds));
            let _ = texture.save_to_png(format!("{OUT_DIR}/icons.png"));
        }
        window.close();
    });
}

/// The message menu on the first incoming bubble, with sample reactions in its row.
fn show_menu(window: &gtk::Widget) {
    use crate::components::widgets::{MenuEntry, fill_menu, popup_menu};
    let Some(bubble) = find_mapped_class(window, "bubble") else {
        return;
    };
    let entry = |label: &str, action| MenuEntry {
        label: gettextrs::gettext(label),
        action,
        target: Some(1),
        custom: None,
    };
    let menu = gtk::gio::Menu::new();
    let mut entries = vec![MenuEntry {
        label: String::new(),
        action: "",
        target: None,
        custom: Some("reactions"),
    }];
    for (label, action) in [
        ("Reply", "msg.reply"),
        ("Copy Text", "msg.copy"),
        ("Pin", "msg.pin"),
        ("Forward", "msg.forward"),
        ("Select", "msg.select"),
        ("Delete", "msg.delete"),
    ] {
        entries.push(entry(label, action));
    }
    fill_menu(&menu, &entries);
    let popover = popup_menu(
        Some(bubble.upcast_ref()),
        &menu,
        40.0,
        20.0,
        &|_, slot: &gtk::Box| {
            for emoji in ["❤️", "👍", "🔥", "😂", "😮", "🙏"] {
                let button = gtk::Button::with_label(emoji);
                button.add_css_class("flat");
                button.add_css_class("reaction-quick");
                slot.append(&button);
            }
            let more = gtk::Button::from_icon_name("ggram-down-symbolic");
            more.add_css_class("flat");
            more.add_css_class("reaction-more");
            slot.append(&more);
            slot.set_visible(true);
        },
    );
    if let Some(popover) = popover {
        glib::timeout_add_local_once(Duration::from_millis(300), move || {
            save_widget(popover.upcast_ref(), "menu-popover");
            popover.popdown();
        });
    }
}

fn save_widget(widget: &gtk::Widget, name: &str) {
    let (width, height) = (widget.width(), widget.height());
    let paintable = gtk::WidgetPaintable::new(Some(widget));
    let snapshot = gtk::Snapshot::new();
    paintable.snapshot(&snapshot, f64::from(width), f64::from(height));
    if let (Some(node), Some(renderer)) = (
        snapshot.to_node(),
        widget.native().and_then(|native| native.renderer()),
    ) {
        let bounds = graphene::Rect::new(0.0, 0.0, width as f32, height as f32);
        let texture: gdk::Texture = renderer.render_texture(node, Some(&bounds));
        let _ = texture.save_to_png(format!("{OUT_DIR}/{name}.png"));
    }
}

fn find_mapped_class(widget: &gtk::Widget, class: &str) -> Option<gtk::Widget> {
    if widget.has_css_class(class) && widget.is_mapped() {
        return Some(widget.clone());
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        if let Some(found) = find_mapped_class(&current, class) {
            return Some(found);
        }
        child = current.next_sibling();
    }
    None
}
