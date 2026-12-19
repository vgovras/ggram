//! `make shots`: the bench window with synthetic chats rendered to PNGs in `build/shots`.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use relm4::adw::prelude::*;
use relm4::gtk::{gdk, glib, graphene};
use relm4::{Component, ComponentController, Controller, adw, gtk};
use tdlib_rs::enums::{AuthenticationCodeType, AuthorizationState};
use tdlib_rs::types::{
    AuthenticationCodeInfo, AuthenticationCodeTypeSms, AuthenticationCodeTypeTelegramMessage,
    AuthorizationStateWaitCode, AuthorizationStateWaitOtherDeviceConfirmation, CountryInfo,
};

use crate::app::AppMsg;
use crate::bench::NUMERIC_TITLE_INDEX;
use crate::features::auth::{AuthMsg, AuthPage};

const SETTLE: Duration = Duration::from_millis(700);
const OUT_DIR: &str = "build/shots";

enum Step {
    Size(i32, i32),
    Open(i64),
    Page(&'static str),
    Shot(String),
    Click(&'static str),
    Type(&'static str),
    Search(&'static str),
    Dark,
    Icons,
    Top,
    List,
    Menu,
    LoginWindow,
    MainWindow,
    Auth(AuthorizationState),
    Code(&'static str),
    Phone(&'static str),
}

const PHONE: &str = "+380 67 123 45 67";
const WIDE: (i32, i32) = (1000, 680);
const NARROW: (i32, i32) = (390, 844);

/// The login page in its own window; its steps act on it while it is open.
struct Login {
    window: adw::Window,
    page: Controller<AuthPage>,
}

fn login_steps(suffix: &'static str) -> Vec<Step> {
    let shot = |name: &str| Step::Shot(format!("{name}{suffix}"));
    let size = |(width, height)| Step::Size(width, height);
    vec![
        Step::LoginWindow,
        size(WIDE),
        Step::Auth(AuthorizationState::WaitPhoneNumber),
        Step::Auth(qr_state()),
        shot("login-qr"),
        Step::Auth(AuthorizationState::WaitPhoneNumber),
        Step::Phone(PHONE),
        shot("login-phone"),
        Step::Auth(code_state()),
        Step::Code("427"),
        shot("login-code"),
        Step::Auth(AuthorizationState::WaitPassword(Default::default())),
        shot("login-password"),
        size(NARROW),
        Step::Auth(AuthorizationState::WaitPhoneNumber),
        Step::Phone(PHONE),
        shot("login-phone-narrow"),
        Step::Auth(code_state()),
        Step::Code("427"),
        shot("login-code-narrow"),
        Step::Auth(qr_state()),
        shot("login-qr-narrow"),
        Step::MainWindow,
    ]
}

fn qr_state() -> AuthorizationState {
    AuthorizationState::WaitOtherDeviceConfirmation(AuthorizationStateWaitOtherDeviceConfirmation {
        link: "tg://login?token=AbCdEf0123456789GgramBenchToken".into(),
    })
}

fn code_state() -> AuthorizationState {
    AuthorizationState::WaitCode(AuthorizationStateWaitCode {
        code_info: AuthenticationCodeInfo {
            phone_number: "380671234567".into(),
            r#type: AuthenticationCodeType::TelegramMessage(
                AuthenticationCodeTypeTelegramMessage { length: 5 },
            ),
            next_type: Some(AuthenticationCodeType::Sms(AuthenticationCodeTypeSms {
                length: 5,
            })),
            timeout: 42,
        },
    })
}

fn ukraine() -> CountryInfo {
    CountryInfo {
        country_code: "UA".into(),
        name: "Ukraine".into(),
        english_name: "Ukraine".into(),
        is_hidden: false,
        calling_codes: vec!["380".into()],
    }
}

pub fn start(window: &adw::ApplicationWindow, input: &relm4::Sender<AppMsg>, chat_ids: &[i64]) {
    let _ = std::fs::create_dir_all(OUT_DIR);
    let first = chat_ids.first().copied().unwrap_or_default();
    let group = chat_ids.iter().copied().find(|id| *id < 0).unwrap_or(first);
    let numeric = chat_ids
        .get(NUMERIC_TITLE_INDEX as usize - 1)
        .copied()
        .unwrap_or(first);
    let mut steps = vec![
        Step::Size(1280, 736),
        Step::Open(first),
        Step::Shot("design-size".into()),
        Step::Size(648, 736),
        Step::Shot("just-wide".into()),
        Step::Size(1400, 900),
        Step::Shot("chat".into()),
        Step::Click("Search in Chat"),
        Step::Shot("chat-search".into()),
        Step::Click("Search in Chat"),
        Step::Top,
        Step::Shot("chat-top".into()),
        Step::Menu,
        Step::Shot("menu".into()),
        Step::Open(group),
        Step::Shot("group".into()),
        Step::Click("Search in Chat"),
        Step::Shot("group-search".into()),
        Step::Click("Search in Chat"),
        Step::Open(numeric),
        Step::Shot("numeric".into()),
        Step::Click("Chat Info"),
        Step::Shot("profile".into()),
        Step::Click("Close Profile"),
        Step::Type("Hey! Look what I built with GTK 4"),
        Step::Shot("composer".into()),
        Step::Search("Olivia"),
        Step::Shot("search".into()),
        Step::Search(""),
        Step::Icons,
    ];
    steps.extend(login_steps(""));
    steps.extend([
        Step::Dark,
        Step::Shot("chat-dark".into()),
        Step::Open(first),
        Step::Shot("chat-dark-incoming".into()),
    ]);
    steps.extend(login_steps("-dark"));
    steps.extend([
        Step::Page("Contacts"),
        Step::Shot("contacts".into()),
        Step::Page("Calls"),
        Step::Shot("calls".into()),
        Step::Page("Settings"),
        Step::Shot("settings".into()),
        Step::Page("Chats"),
        Step::Size(1000, 800),
        Step::Shot("medium".into()),
        Step::Size(420, 800),
        Step::Shot("narrow".into()),
        Step::List,
        Step::Shot("narrow-list".into()),
        Step::Page("Settings"),
        Step::Shot("settings-narrow".into()),
    ]);
    let mut steps = steps.into_iter();
    let (window, input) = (window.clone(), input.clone());
    let login: Rc<RefCell<Option<Login>>> = Rc::default();
    glib::timeout_add_local(SETTLE, move || {
        let Some(step) = steps.next() else {
            relm4::main_application().quit();
            return glib::ControlFlow::Break;
        };
        match step {
            Step::Size(width, height) => match login.borrow().as_ref() {
                Some(login) => login.window.set_default_size(width, height),
                None => window.set_default_size(width, height),
            },
            Step::Open(chat_id) => input.emit(AppMsg::ShowChat(chat_id)),
            Step::Page(tooltip) => click_tooltip(window.upcast_ref(), tooltip),
            Step::Shot(name) => match login.borrow().as_ref() {
                Some(login) => save(login.window.upcast_ref(), &name),
                None => save(window.upcast_ref(), &name),
            },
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
            Step::LoginWindow => *login.borrow_mut() = Some(open_login(&window)),
            Step::MainWindow => {
                if let Some(login) = login.borrow_mut().take() {
                    login.window.close();
                }
            }
            Step::Auth(state) => {
                if let Some(login) = login.borrow().as_ref() {
                    show_auth(&login.page, state);
                }
            }
            Step::Phone(number) => {
                if let Some(login) = login.borrow().as_ref()
                    && let Some(row) = find_widget::<adw::EntryRow>(login.window.upcast_ref())
                {
                    row.set_text(number);
                }
            }
            Step::Code(digits) => {
                if let Some(login) = login.borrow().as_ref()
                    && let Some(text) = find_widget::<gtk::Text>(login.window.upcast_ref())
                {
                    login.page.emit(AuthMsg::CodePhone(PHONE.into()));
                    text.set_text(digits);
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

fn open_login(main: &adw::ApplicationWindow) -> Login {
    let page = AuthPage::builder().launch(()).detach();
    let window = adw::Window::builder()
        .transient_for(main)
        .content(page.widget())
        .build();
    if adw::StyleManager::default().is_dark() {
        window.add_css_class("dark");
    }
    window.present();
    Login { window, page }
}

fn show_auth(page: &Controller<AuthPage>, state: AuthorizationState) {
    let is_phone = matches!(state, AuthorizationState::WaitPhoneNumber);
    page.emit(AuthMsg::State(state));
    if is_phone {
        page.emit(AuthMsg::Countries(vec![ukraine()]));
    }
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

/// Activates every visible toggle button or button with this tooltip (the page buttons,
/// the header's Chat Info).
fn click_tooltip(widget: &gtk::Widget, tooltip: &str) {
    if let Some(button) = widget.downcast_ref::<gtk::ToggleButton>()
        && button.tooltip_text().as_deref() == Some(tooltip)
        && button.is_mapped()
    {
        button.set_active(!button.is_active());
    } else if let Some(button) = widget.downcast_ref::<gtk::Button>()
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

fn save(window: &gtk::Window, name: &str) {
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
