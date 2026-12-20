mod countries;
mod qr;

use std::time::Duration;

use gettextrs::gettext;
use relm4::adw::prelude::*;
use relm4::gtk::{gio, glib};
use relm4::{Component, ComponentParts, ComponentSender, RelmWidgetExt, adw, gtk};
use tdlib_rs::enums::{self, AuthenticationCodeType, AuthorizationState, ResendCodeReason};
use tdlib_rs::functions;
use tdlib_rs::types::CountryInfo;

use crate::libs::tdlib::TdError;
use crate::libs::{keyring, tdlib};
use crate::modules::phone;
use crate::modules::preferences::{self, Language};
use countries::{country_label, digits};

/// TDLib sends a new QR link about every 30 seconds.
const QR_REFRESH_SECONDS: u32 = 30;

#[derive(Clone, Copy, PartialEq)]
enum Step {
    Loading,
    Phone,
    Code,
    Password,
    Qr,
    Unsupported,
}

struct StepText {
    title: String,
    description: Option<String>,
    field: String,
}

/// "0:42": the SMS countdown in minutes and seconds.
fn format_countdown(seconds: u32) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// Digits in the code, 0 when the code isn't digits only.
fn code_length(code_type: &AuthenticationCodeType) -> usize {
    let length = match code_type {
        AuthenticationCodeType::TelegramMessage(t) => t.length,
        AuthenticationCodeType::Sms(t) => t.length,
        AuthenticationCodeType::Call(t) => t.length,
        AuthenticationCodeType::MissedCall(t) => t.length,
        AuthenticationCodeType::Fragment(t) => t.length,
        AuthenticationCodeType::FirebaseAndroid(t) => t.length,
        AuthenticationCodeType::FirebaseIos(t) => t.length,
        AuthenticationCodeType::FlashCall(_)
        | AuthenticationCodeType::SmsWord(_)
        | AuthenticationCodeType::SmsPhrase(_) => 0,
    };
    usize::try_from(length).unwrap_or_default()
}

fn rebuild_cells(cells: &gtk::Box, length: usize) {
    while let Some(cell) = cells.first_child() {
        cells.remove(&cell);
    }
    for _ in 0..length {
        let cell = gtk::Label::new(None);
        cell.add_css_class("code-cell");
        cells.append(&cell);
    }
}

fn fill_cells(cells: &gtk::Box, code: &str) {
    let typed = code.chars().count();
    let mut cell = cells.first_child();
    let mut index = 0;
    while let Some(label) = cell.and_downcast::<gtk::Label>() {
        label.set_label(
            &code
                .chars()
                .nth(index)
                .map(String::from)
                .unwrap_or_default(),
        );
        label.set_css_classes(if index == typed {
            &["code-cell", "active"]
        } else {
            &["code-cell"]
        });
        cell = label.next_sibling();
        index += 1;
    }
}

pub struct AuthPage {
    step: Step,
    is_busy: bool,
    countries: Vec<CountryInfo>,
    /// Bumped on every edit of the number; older lookups are dropped.
    phone_seq: u64,
    /// Digits of the number last looked up: formatting spaces don't trigger another lookup.
    last_digits: String,
    /// Seconds until the QR link refreshes or the code can be resent; one step is shown at a time.
    seconds_left: u32,
    countdown: Option<glib::SourceId>,
    code_phone: String,
    code_in_app: bool,
    code_next: bool,
    code_length: usize,
    /// The first `WaitPhoneNumber` of a run is answered with a QR request instead of the phone form.
    asks_qr: bool,
}

#[derive(Debug)]
pub enum AuthMsg {
    State(AuthorizationState),
    Submit,
    SwitchMethod,
    ResendCode,
    Tick,
    Countries(Vec<CountryInfo>),
    CountryPicked(u32),
    CodeChanged,
    CodePhone(String),
    PhoneChanged,
    LookupPhone(u64),
    PhoneInfo {
        seq: u64,
        country_code: Option<String>,
        formatted: String,
    },
}

#[derive(Debug)]
pub enum AuthOutput {
    Toast(String),
}

#[derive(Debug)]
pub struct RequestDone(Option<String>);

#[relm4::component(pub)]
impl Component for AuthPage {
    type Init = ();
    type Input = AuthMsg;
    type Output = AuthOutput;
    type CommandOutput = RequestDone;

    view! {
        adw::BreakpointBin {
            set_size_request: (360, 294),

            #[wrap(Some)]
            set_child = &adw::ToolbarView {
                add_top_bar = &adw::HeaderBar {
                    add_css_class: "flat",
                    set_show_title: false,

                    pack_end = &gtk::MenuButton {
                        set_icon_name: "ggram-globe-symbolic",
                        set_tooltip_text: Some(&gettext("Language")),
                        set_menu_model: Some(&language_menu()),
                        update_property: &[gtk::accessible::Property::Label(&gettext("Language"))],
                    },
                },

                #[wrap(Some)]
                set_content = &gtk::Stack {
                    set_transition_type: gtk::StackTransitionType::Crossfade,

                    add_named[Some("loading")] = &adw::Spinner {},

                    add_named[Some("qr")] = &gtk::ScrolledWindow {
                        set_hscrollbar_policy: gtk::PolicyType::Never,

                        #[name = "qr_row"]
                        gtk::Box {
                            set_spacing: 56,
                            set_halign: gtk::Align::Center,
                            set_valign: gtk::Align::Center,
                            set_margin_all: 20,
                            set_margin_bottom: 47,

                            gtk::Overlay {
                                add_css_class: "qr-card",
                                set_halign: gtk::Align::Center,
                                set_valign: gtk::Align::Center,
                                update_property: &[gtk::accessible::Property::Label(&gettext("QR code for logging in"))],

                                #[name = "qr_area"]
                                gtk::DrawingArea {
                                    set_content_width: 208,
                                    set_content_height: 208,
                                },

                                add_overlay = &gtk::Image {
                                    add_css_class: "qr-logo",
                                    set_icon_name: Some("dev.ggram.Ggram"),
                                    set_pixel_size: 48,
                                    set_size_request: (56, 56),
                                    set_halign: gtk::Align::Center,
                                    set_valign: gtk::Align::Center,
                                },
                            },

                            adw::Clamp {
                                set_maximum_size: 340,
                                set_tightening_threshold: 340,
                                set_valign: gtk::Align::Center,

                                gtk::Box {
                                    add_css_class: "qr-column",
                                    set_orientation: gtk::Orientation::Vertical,
                                    set_spacing: 18,

                                    gtk::Label {
                                        add_css_class: "title-1",
                                        set_label: &gettext("Log In by QR Code"),
                                        set_wrap: true,
                                        set_xalign: 0.0,
                                    },

                                    gtk::Box {
                                        set_orientation: gtk::Orientation::Vertical,
                                        set_spacing: 14,

                                        gtk::Box {
                                            set_spacing: 12,

                                            gtk::Label {
                                                add_css_class: "qr-step-number",
                                                set_label: "1",
                                                set_valign: gtk::Align::Start,
                                            },
                                            gtk::Label {
                                                set_label: &gettext("Open Telegram on your phone"),
                                                set_wrap: true,
                                                set_xalign: 0.0,
                                                set_hexpand: true,
                                            },
                                        },

                                        gtk::Box {
                                            set_spacing: 12,

                                            gtk::Label {
                                                add_css_class: "qr-step-number",
                                                set_label: "2",
                                                set_valign: gtk::Align::Start,
                                            },
                                            gtk::Label {
                                                set_use_markup: true,
                                                set_label: &gettext("Go to <b>Settings → Devices → Link Desktop Device</b>"),
                                                set_wrap: true,
                                                set_xalign: 0.0,
                                                set_hexpand: true,
                                            },
                                        },

                                        gtk::Box {
                                            set_spacing: 12,

                                            gtk::Label {
                                                add_css_class: "qr-step-number",
                                                set_label: "3",
                                                set_valign: gtk::Align::Start,
                                            },
                                            gtk::Label {
                                                set_label: &gettext("Point the camera at this code"),
                                                set_wrap: true,
                                                set_xalign: 0.0,
                                                set_hexpand: true,
                                            },
                                        },
                                    },

                                    gtk::Box {
                                        set_spacing: 8,

                                        adw::Spinner {
                                            add_css_class: "qr-spinner",
                                        },
                                        gtk::Label {
                                            add_css_class: "qr-countdown",
                                            add_css_class: "dim-label",
                                            #[watch]
                                            set_label: &gettext("Code refreshes in {seconds} s").replace("{seconds}", &model.seconds_left.to_string()),
                                        },
                                    },

                                    gtk::Button {
                                        set_label: &gettext("Log In by Phone Number"),
                                        set_halign: gtk::Align::Start,
                                        add_css_class: "flat",
                                        add_css_class: "auth-link",
                                        #[watch]
                                        set_sensitive: !model.is_busy,
                                        connect_clicked => AuthMsg::SwitchMethod,
                                    },
                                },
                            },
                        },
                    },

                    add_named[Some("form")] = &gtk::ScrolledWindow {
                        set_hscrollbar_policy: gtk::PolicyType::Never,

                        #[name = "form"]
                        adw::Clamp {
                            set_maximum_size: 360,
                            set_tightening_threshold: 360,
                            set_margin_start: 20,
                            set_margin_end: 20,
                            set_margin_bottom: 47,
                            set_valign: gtk::Align::Center,

                            gtk::Box {
                                set_orientation: gtk::Orientation::Vertical,
                                set_spacing: 18,

                                #[name = "logo"]
                                gtk::Image {
                                    set_icon_name: Some("dev.ggram.Ggram"),
                                    set_pixel_size: 112,
                                    set_halign: gtk::Align::Center,
                                    #[watch]
                                    set_visible: matches!(model.step, Step::Phone | Step::Unsupported),
                                },

                                gtk::Image {
                                    add_css_class: "auth-badge",
                                    set_halign: gtk::Align::Center,
                                    #[watch]
                                    set_icon_name: Some(model.badge_icon()),
                                    #[watch]
                                    set_visible: matches!(model.step, Step::Code | Step::Password),
                                },

                                gtk::Box {
                                    set_orientation: gtk::Orientation::Vertical,
                                    set_spacing: 6,

                                    gtk::Label {
                                        add_css_class: "title-1",
                                        set_wrap: true,
                                        set_justify: gtk::Justification::Center,
                                        #[watch]
                                        set_label: &model.step_text().title,
                                    },
                                    gtk::Label {
                                        add_css_class: "dim-label",
                                        set_wrap: true,
                                        set_justify: gtk::Justification::Center,
                                        #[watch]
                                        set_label: model.step_text().description.as_deref().unwrap_or_default(),
                                    },
                                },

                                gtk::Overlay {
                                    set_halign: gtk::Align::Center,
                                    #[watch]
                                    set_visible: model.shows_cells(),

                                    #[wrap(Some)]
                                    #[name = "cells"]
                                    set_child = &gtk::Box {
                                        set_spacing: 10,
                                    },

                                    #[name = "code_text"]
                                    add_overlay = &gtk::Text {
                                        set_opacity: 0.0,
                                        set_width_chars: 1,
                                        set_input_purpose: gtk::InputPurpose::Digits,
                                        update_property: &[gtk::accessible::Property::Label(&gettext("Code"))],
                                        connect_changed => AuthMsg::CodeChanged,
                                    },
                                },

                                gtk::ListBox {
                                    #[watch]
                                    set_visible: model.step != Step::Unsupported && !model.shows_cells(),
                                    add_css_class: "boxed-list",
                                    add_css_class: "auth-fields",
                                    set_selection_mode: gtk::SelectionMode::None,

                                    #[name = "country"]
                                    adw::ComboRow {
                                        add_css_class: "property",
                                        set_title: &gettext("Country"),
                                        set_use_subtitle: true,
                                        set_model: Some(&gtk::StringList::new(&[])),
                                        #[watch]
                                        set_visible: model.step == Step::Phone && !model.countries.is_empty(),
                                        connect_selected_notify[sender] => move |row| {
                                            sender.input(AuthMsg::CountryPicked(row.selected()));
                                        },
                                    },

                                    #[name = "entry"]
                                    adw::EntryRow {
                                        connect_changed[sender] => move |_| sender.input(AuthMsg::PhoneChanged),
                                        #[watch]
                                        set_title: &model.step_text().field,
                                        #[watch]
                                        set_visible: model.step != Step::Password,
                                        connect_entry_activated => AuthMsg::Submit,
                                    },

                                    #[name = "password"]
                                    adw::PasswordEntryRow {
                                        set_title: &gettext("Password"),
                                        #[watch]
                                        set_visible: model.step == Step::Password,
                                        connect_entry_activated => AuthMsg::Submit,
                                    },
                                },

                                gtk::Button {
                                    set_label: &gettext("Next"),
                                    set_halign: gtk::Align::Center,
                                    add_css_class: "auth-next",
                                    #[watch]
                                    set_sensitive: !model.is_busy,
                                    #[watch]
                                    set_visible: model.step != Step::Unsupported && !model.shows_cells(),
                                    connect_clicked => AuthMsg::Submit,
                                },

                                gtk::Label {
                                    add_css_class: "auth-hint",
                                    add_css_class: "dim-label",
                                    #[watch]
                                    set_label: &gettext("Send SMS in {time}").replace("{time}", &format_countdown(model.seconds_left)),
                                    #[watch]
                                    set_visible: model.step == Step::Code && model.code_next && model.seconds_left > 0,
                                },

                                gtk::Button {
                                    set_label: &gettext("Resend Code"),
                                    set_halign: gtk::Align::Center,
                                    add_css_class: "flat",
                                    add_css_class: "auth-link",
                                    #[watch]
                                    set_sensitive: !model.is_busy,
                                    #[watch]
                                    set_visible: model.step == Step::Code && model.code_next && model.seconds_left == 0,
                                    connect_clicked => AuthMsg::ResendCode,
                                },

                                gtk::Button {
                                    set_halign: gtk::Align::Center,
                                    add_css_class: "flat",
                                    add_css_class: "auth-link",
                                    #[watch]
                                    set_label: &match model.step {
                                        Step::Code => gettext("Change Number"),
                                        _ => gettext("Log In by QR Code"),
                                    },
                                    #[watch]
                                    set_visible: matches!(model.step, Step::Phone | Step::Code),
                                    #[watch]
                                    set_sensitive: !model.is_busy,
                                    connect_clicked => AuthMsg::SwitchMethod,
                                },
                            },
                        },
                    },

                    // After the pages, so the names exist when first applied.
                    #[watch]
                    set_visible_child_name: match model.step {
                        Step::Loading => "loading",
                        Step::Qr => "qr",
                        _ => "form",
                    },
                },
            },
        }
    }

    fn init(_: (), root: Self::Root, sender: ComponentSender<Self>) -> ComponentParts<Self> {
        let model = AuthPage {
            step: Step::Loading,
            is_busy: false,
            countries: Vec::new(),
            phone_seq: 0,
            last_digits: String::new(),
            seconds_left: 0,
            countdown: None,
            code_phone: String::new(),
            code_in_app: false,
            code_next: false,
            code_length: 0,
            asks_qr: true,
        };
        let widgets = view_output!();

        let breakpoint = adw::Breakpoint::new(
            adw::BreakpointCondition::parse("max-width: 680sp").expect("valid breakpoint"),
        );
        breakpoint.add_setter(
            &widgets.qr_row,
            "orientation",
            Some(&gtk::Orientation::Vertical.to_value()),
        );
        breakpoint.add_setter(&widgets.qr_row, "spacing", Some(&24.to_value()));
        for narrow in [
            widgets.qr_row.upcast_ref::<gtk::Widget>(),
            widgets.form.upcast_ref(),
        ] {
            breakpoint.add_setter(narrow, "valign", Some(&gtk::Align::Start.to_value()));
            breakpoint.add_setter(narrow, "margin-top", Some(&24.to_value()));
        }
        breakpoint.add_setter(&widgets.logo, "pixel-size", Some(&96.to_value()));
        root.add_breakpoint(breakpoint);
        root.insert_action_group("auth", Some(&language_actions(&sender)));

        let countries_sender = sender.clone();
        relm4::spawn(async move {
            if let Ok(enums::Countries::Countries(list)) =
                functions::get_countries(tdlib::client_id()).await
            {
                countries_sender.input(AuthMsg::Countries(list.countries));
            }
        });

        ComponentParts { model, widgets }
    }

    fn update_with_view(
        &mut self,
        widgets: &mut Self::Widgets,
        msg: AuthMsg,
        sender: ComponentSender<Self>,
        _root: &Self::Root,
    ) {
        match msg {
            AuthMsg::State(state) => {
                if let AuthorizationState::WaitOtherDeviceConfirmation(qr_state) = &state {
                    qr::show(&widgets.qr_area, &qr_state.link);
                }
                self.show_state(state, &sender);
                widgets.entry.set_text("");
                widgets.password.set_text("");
                if self.shows_cells() {
                    rebuild_cells(&widgets.cells, self.code_length);
                    fill_cells(&widgets.cells, "");
                    widgets.code_text.set_max_length(self.code_length as i32);
                    widgets.code_text.set_text("");
                    let code_text = widgets.code_text.clone();
                    glib::idle_add_local_once(move || {
                        code_text.grab_focus();
                    });
                }
            }
            AuthMsg::CodePhone(number) => self.code_phone = number,
            AuthMsg::CodeChanged => {
                let typed = widgets.code_text.text();
                let code: String = typed.chars().filter(char::is_ascii_digit).collect();
                if code != typed {
                    widgets.code_text.set_text(&code);
                    return;
                }
                fill_cells(&widgets.cells, &code);
                if self.shows_cells() && code.len() == self.code_length {
                    sender.input(AuthMsg::Submit);
                }
            }
            AuthMsg::Submit => {
                let text = match self.step {
                    Step::Password => widgets.password.text(),
                    Step::Code if self.shows_cells() => widgets.code_text.text(),
                    _ => widgets.entry.text(),
                };
                let text = if self.step == Step::Password {
                    text.to_string()
                } else {
                    text.trim().to_owned()
                };
                // The phone field shows spaces and a plus; TDLib wants the digits.
                let text = if self.step == Step::Phone {
                    digits(&text)
                } else {
                    text
                };
                self.submit(text, &sender);
            }
            AuthMsg::SwitchMethod => self.switch_method(&sender),
            AuthMsg::ResendCode => self.resend_code(&sender),
            AuthMsg::Tick => self.seconds_left = self.seconds_left.saturating_sub(1),
            AuthMsg::Countries(list) => {
                self.countries = list
                    .into_iter()
                    .filter(|c| !c.is_hidden && !c.calling_codes.is_empty())
                    .collect();
                let rows: Vec<String> = self.countries.iter().map(country_label).collect();
                let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
                widgets
                    .country
                    .set_model(Some(&gtk::StringList::new(&rows)));
                widgets.country.set_selected(gtk::INVALID_LIST_POSITION);
            }
            AuthMsg::CountryPicked(index) => {
                let Some(country) = self.countries.get(index as usize) else {
                    return;
                };
                let code = &country.calling_codes[0];
                if digits(widgets.entry.text().as_str()).starts_with(code.as_str()) {
                    return;
                }
                widgets.entry.set_text(&format!("+{code}"));
                widgets.entry.set_position(-1);
            }
            AuthMsg::PhoneChanged => {
                let number = digits(widgets.entry.text().as_str());
                if self.step != Step::Phone || number == self.last_digits {
                    return;
                }
                self.last_digits = number;
                self.phone_seq += 1;
                let seq = self.phone_seq;
                let sender = sender.clone();
                glib::timeout_add_local_once(Duration::from_millis(300), move || {
                    sender.input(AuthMsg::LookupPhone(seq));
                });
                return;
            }
            AuthMsg::LookupPhone(seq) => {
                if seq != self.phone_seq || self.last_digits.is_empty() {
                    return;
                }
                let number = self.last_digits.clone();
                relm4::spawn(async move {
                    let Some(info) = phone::info(&number).await else {
                        return;
                    };
                    sender.input(AuthMsg::PhoneInfo {
                        seq,
                        country_code: info.country_code,
                        formatted: info.formatted,
                    });
                });
                return;
            }
            AuthMsg::PhoneInfo {
                seq,
                country_code,
                formatted,
            } => {
                if seq != self.phone_seq {
                    return;
                }
                let position = country_code
                    .and_then(|code| self.countries.iter().position(|c| c.country_code == code));
                widgets
                    .country
                    .set_selected(position.map_or(gtk::INVALID_LIST_POSITION, |i| i as u32));
                let text = format!("+{formatted}");
                if !formatted.is_empty() && widgets.entry.text() != text {
                    widgets.entry.set_text(&text);
                    widgets.entry.set_position(-1);
                }
            }
        }

        self.update_view(widgets, sender);
    }

    fn update_cmd_with_view(
        &mut self,
        widgets: &mut Self::Widgets,
        done: RequestDone,
        sender: ComponentSender<Self>,
        _root: &Self::Root,
    ) {
        self.is_busy = false;

        if let RequestDone(Some(error)) = done {
            if self.shows_cells() {
                widgets.code_text.set_text("");
            }
            let _ = sender.output(AuthOutput::Toast(error));
        }
        self.update_view(widgets, sender);
    }
}

impl AuthPage {
    fn shows_cells(&self) -> bool {
        self.step == Step::Code && self.code_length > 0
    }

    fn badge_icon(&self) -> &'static str {
        match self.step {
            Step::Password => "ggram-lock-symbolic",
            _ => "ggram-phone-symbolic",
        }
    }

    fn step_text(&self) -> StepText {
        let (title, description, field) = match self.step {
            Step::Phone => (
                gettext("Your Phone Number"),
                Some(gettext(
                    "Check the country code and enter the number your Telegram account is registered to",
                )),
                gettext("Phone number"),
            ),
            Step::Code => (
                self.code_phone.clone(),
                Some(if self.code_in_app {
                    gettext("We sent the code to the Telegram app on your other device")
                } else {
                    gettext("We sent a code to your phone")
                }),
                gettext("Code"),
            ),
            Step::Password => (
                gettext("Enter Your Password"),
                Some(gettext(
                    "Your account is protected with an additional password",
                )),
                gettext("Password"),
            ),
            Step::Unsupported => (
                gettext("Can't Log In Here Yet"),
                Some(gettext(
                    "Finish signing up in the official Telegram app, then try again",
                )),
                String::new(),
            ),
            Step::Loading | Step::Qr => (String::new(), None, String::new()),
        };
        StepText {
            title,
            description,
            field,
        }
    }

    fn show_state(&mut self, state: AuthorizationState, sender: &ComponentSender<Self>) {
        self.is_busy = false;
        self.step = match state {
            AuthorizationState::WaitTdlibParameters => {
                send_tdlib_parameters(sender);
                Step::Loading
            }
            AuthorizationState::WaitPhoneNumber if self.asks_qr => {
                self.asks_qr = false;
                request_qr(sender);
                Step::Loading
            }
            AuthorizationState::WaitPhoneNumber => Step::Phone,
            AuthorizationState::WaitCode(state) => {
                let info = state.code_info;
                self.code_phone = format!("+{}", info.phone_number.trim_start_matches('+'));
                self.code_length = code_length(&info.r#type);
                self.code_in_app =
                    matches!(info.r#type, AuthenticationCodeType::TelegramMessage(_));
                self.code_next = info.next_type.is_some();
                let number = self.code_phone.clone();
                let phone_sender = sender.clone();
                relm4::spawn(async move {
                    phone_sender.input(AuthMsg::CodePhone(phone::format(&number).await));
                });
                self.start_countdown(u32::try_from(info.timeout).unwrap_or_default(), sender);
                Step::Code
            }
            AuthorizationState::WaitPassword(_) => Step::Password,
            AuthorizationState::WaitOtherDeviceConfirmation(_) => {
                self.start_countdown(QR_REFRESH_SECONDS, sender);
                Step::Qr
            }
            AuthorizationState::WaitEmailAddress(_)
            | AuthorizationState::WaitEmailCode(_)
            | AuthorizationState::WaitRegistration(_)
            | AuthorizationState::WaitPremiumPurchase(_) => Step::Unsupported,
            _ => Step::Loading,
        };
        if !matches!(self.step, Step::Qr | Step::Code) {
            self.stop_countdown();
        }
    }

    /// Restarts the countdown from `seconds`; one timer ticks while the QR or code step is shown.
    fn start_countdown(&mut self, seconds: u32, sender: &ComponentSender<Self>) {
        self.seconds_left = seconds;
        if self.countdown.is_none() {
            let sender = sender.input_sender().clone();
            self.countdown =
                Some(glib::timeout_add_local(
                    Duration::from_secs(1),
                    move || match sender.send(AuthMsg::Tick) {
                        Ok(()) => glib::ControlFlow::Continue,
                        Err(_) => glib::ControlFlow::Break,
                    },
                ));
        }
    }

    fn stop_countdown(&mut self) {
        if let Some(source) = self.countdown.take() {
            source.remove();
        }
    }

    fn submit(&mut self, text: String, sender: &ComponentSender<Self>) {
        if text.is_empty() || self.is_busy {
            return;
        }

        let step = self.step;
        let id = tdlib::client_id();
        self.is_busy = true;

        sender.oneshot_command(async move {
            let result = match step {
                Step::Phone => functions::set_authentication_phone_number(text, None, id).await,
                Step::Code => functions::check_authentication_code(text, id).await,
                Step::Password => functions::check_authentication_password(text, id).await,
                Step::Loading | Step::Qr | Step::Unsupported => Ok(()),
            };
            RequestDone(result.err().map(|e| TdError::from(e).to_string()))
        });
    }

    fn resend_code(&mut self, sender: &ComponentSender<Self>) {
        let id = tdlib::client_id();
        self.is_busy = true;

        sender.oneshot_command(async move {
            let result =
                functions::resend_authentication_code(Some(ResendCodeReason::UserRequest), id)
                    .await;
            RequestDone(result.err().map(|e| TdError::from(e).to_string()))
        });
    }

    /// Phone → QR asks TDLib for a link. QR → phone and code → phone have no direct request:
    /// like Unigram, log out, and the new client starts at the phone step.
    fn switch_method(&mut self, sender: &ComponentSender<Self>) {
        self.is_busy = true;
        if matches!(self.step, Step::Qr | Step::Code) {
            let id = tdlib::client_id();
            sender.oneshot_command(async move {
                let result = functions::log_out(id).await;
                RequestDone(result.err().map(|e| TdError::from(e).to_string()))
            });
        } else {
            request_qr(sender);
        }
    }
}

/// On an error the page falls back to the phone step, so it never waits on a link that won't come.
fn request_qr(sender: &ComponentSender<AuthPage>) {
    let id = tdlib::client_id();
    let input = sender.input_sender().clone();
    sender.oneshot_command(async move {
        let result = functions::request_qr_code_authentication(Vec::new(), id).await;
        if result.is_err() {
            let _ = input.send(AuthMsg::State(AuthorizationState::WaitPhoneNumber));
        }
        RequestDone(result.err().map(|e| TdError::from(e).to_string()))
    });
}

fn language_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    for language in Language::ALL {
        let item = gio::MenuItem::new(Some(&language.label()), None);
        item.set_action_and_target_value(Some("auth.language"), Some(&language.key().to_variant()));
        menu.append_item(&item);
    }
    menu
}

fn language_actions(sender: &ComponentSender<AuthPage>) -> gio::SimpleActionGroup {
    let action = gio::SimpleAction::new_stateful(
        "language",
        Some(glib::VariantTy::STRING),
        &preferences::load().language.key().to_variant(),
    );
    let sender = sender.clone();
    action.connect_activate(move |action, target| {
        let Some(target) = target else { return };
        let Some(key) = target.str() else { return };
        action.set_state(target);
        preferences::update(|preferences| preferences.language = Language::from_key(key));
        let _ = sender.output(AuthOutput::Toast(gettext("Restart to apply")));
    });
    let group = gio::SimpleActionGroup::new();
    group.add_action(&action);
    group
}

const UNAUTHORIZED_CODE: i32 = 401;

fn send_tdlib_parameters(sender: &ComponentSender<AuthPage>) {
    let database = gtk::glib::user_data_dir().join("ggram");
    let id = tdlib::client_id();

    sender.oneshot_command(async move {
        let directory = database.to_string_lossy().into_owned();
        let stored_key = match keyring::database_key(&directory).await {
            Ok(key) => key,
            Err(error) => {
                gtk::glib::g_warning!("ggram", "No Secret Service, database unencrypted: {error}");
                let error = set_parameters(&directory, String::new(), id).await.err();
                return RequestDone(error.map(|e| TdError::from(e).to_string()));
            }
        };
        let result = set_parameters(&directory, stored_key.clone().unwrap_or_default(), id).await;
        let error = match (result, stored_key) {
            (Ok(()), Some(_)) => None,
            (Ok(()), None) => encrypt_database(&directory, id).await,
            (Err(error), Some(_)) if error.code == UNAUTHORIZED_CODE => {
                keyring::delete_database_key(&directory).await;
                functions::destroy(id).await.err()
            }
            (Err(error), _) => Some(error),
        };
        RequestDone(error.map(|e| TdError::from(e).to_string()))
    });
}

async fn set_parameters(
    directory: &str,
    key: String,
    id: i32,
) -> Result<(), tdlib_rs::types::Error> {
    functions::set_tdlib_parameters(
        false,
        directory.into(),
        String::new(),
        key,
        true,
        true,
        true,
        false,
        // Baked in at build time from .env; TDLib reports a missing or wrong value as an error toast.
        option_env!("API_ID")
            .and_then(|id| id.parse().ok())
            .unwrap_or_default(),
        option_env!("API_HASH").unwrap_or_default().into(),
        "en".into(),
        "Desktop".into(),
        String::new(),
        env!("CARGO_PKG_VERSION").into(),
        id,
    )
    .await
}

async fn encrypt_database(directory: &str, id: i32) -> Option<tdlib_rs::types::Error> {
    let mut bytes = [0u8; 32];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut file| std::io::Read::read_exact(&mut file, &mut bytes))
        .ok()?;
    let key = gtk::glib::base64_encode(&bytes).to_string();
    if let Err(error) = functions::set_database_encryption_key(key.clone(), id).await {
        return Some(error);
    }
    // The database stays encrypted only while the keyring holds its key.
    if keyring::store_database_key(directory, &key).await.is_err() {
        return functions::set_database_encryption_key(String::new(), id)
            .await
            .err();
    }
    None
}
