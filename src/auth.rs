//! Login flow: phone number → code → 2FA password, or a QR code scanned from
//! another device (Unigram's `Views/Authorization`).

use qrcode::{Color, QrCode};
use relm4::adw::prelude::*;
use relm4::gtk::{gdk, glib};
use relm4::{Component, ComponentParts, ComponentSender, adw, gtk};
use std::time::Duration;

use tdlib_rs::enums::{self, AuthorizationState};
use tdlib_rs::functions;
use tdlib_rs::types::CountryInfo;

use crate::td;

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
    title: &'static str,
    description: &'static str,
    field: &'static str,
}

fn step_text(step: Step) -> StepText {
    match step {
        Step::Phone => StepText {
            title: "Your Phone Number",
            description: "Enter your phone number with the country code",
            field: "Phone number",
        },
        Step::Code => StepText {
            title: "Enter the Code",
            description: "We sent a code to your Telegram app or by SMS",
            field: "Code",
        },
        Step::Password => StepText {
            title: "Enter Your Password",
            description: "Your account is protected with an additional password",
            field: "Password",
        },
        Step::Qr => StepText {
            title: "Log In by QR Code",
            description: "Open Telegram on your phone, go to Settings → Devices → Link Desktop Device and scan this code",
            field: "",
        },
        Step::Unsupported => StepText {
            title: "Can't Log In Here Yet",
            description: "Finish signing up in the official Telegram app, then try again",
            field: "",
        },
        Step::Loading => StepText {
            title: "",
            description: "",
            field: "",
        },
    }
}

pub struct AuthPage {
    step: Step,
    is_busy: bool,
    qr: Option<gdk::Texture>,
    /// Calling code (digits) of each row of the country list.
    countries: Vec<CountryInfo>,
    /// Bumped on every edit of the number; older lookups are dropped.
    phone_seq: u64,
    /// Digits of the number last looked up: formatting spaces don't trigger another lookup.
    last_digits: String,
}

#[derive(Debug)]
pub enum AuthMsg {
    State(AuthorizationState),
    Submit,
    SwitchMethod,
    Countries(Vec<CountryInfo>),
    CountryPicked(u32),
    PhoneChanged,
    LookupPhone(u64),
    /// TDLib's answer for the number: its country code (ISO) and formatted text.
    PhoneInfo {
        seq: u64,
        country_code: Option<String>,
        formatted: String,
    },
}

#[derive(Debug)]
pub enum AuthOutput {
    Error(String),
}

/// Error message of a finished request, if it failed.
#[derive(Debug)]
pub struct RequestDone(Option<String>);

#[relm4::component(pub)]
impl Component for AuthPage {
    type Init = ();
    type Input = AuthMsg;
    type Output = AuthOutput;
    type CommandOutput = RequestDone;

    view! {
        adw::ToolbarView {
            add_top_bar = &adw::HeaderBar {
                set_show_title: false,
            },

            #[wrap(Some)]
            set_content = &gtk::Stack {
                set_transition_type: gtk::StackTransitionType::Crossfade,

                add_named[Some("loading")] = &adw::Spinner {},

                add_named[Some("form")] = &adw::StatusPage {
                    #[watch]
                    set_icon_name: (model.step != Step::Qr).then_some("chat-message-new-symbolic"),
                    #[watch]
                    set_title: step_text(model.step).title,
                    #[watch]
                    set_description: Some(step_text(model.step).description),

                    adw::Clamp {
                        set_maximum_size: 400,

                        gtk::Box {
                            set_orientation: gtk::Orientation::Vertical,
                            set_spacing: 24,
                            #[watch]
                            set_visible: model.step != Step::Unsupported,

                            gtk::Picture {
                                add_css_class: "qr-code",
                                set_overflow: gtk::Overflow::Hidden,
                                set_halign: gtk::Align::Center,
                                set_size_request: (240, 240),
                                #[watch]
                                set_paintable: model.qr.as_ref(),
                                #[watch]
                                set_visible: model.step == Step::Qr,
                                update_property: &[gtk::accessible::Property::Label("QR code for logging in")],
                            },

                            gtk::ListBox {
                                #[watch]
                                set_visible: model.step != Step::Qr,
                                add_css_class: "boxed-list",
                                set_selection_mode: gtk::SelectionMode::None,

                                #[name = "country"]
                                adw::ComboRow {
                                    set_title: "Country",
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
                                    set_title: step_text(model.step).field,
                                    #[watch]
                                    set_visible: model.step != Step::Password,
                                    connect_entry_activated => AuthMsg::Submit,
                                },

                                #[name = "password"]
                                adw::PasswordEntryRow {
                                    set_title: "Password",
                                    #[watch]
                                    set_visible: model.step == Step::Password,
                                    connect_entry_activated => AuthMsg::Submit,
                                },
                            },

                            gtk::Button {
                                set_label: "Next",
                                set_halign: gtk::Align::Center,
                                add_css_class: "pill",
                                add_css_class: "suggested-action",
                                #[watch]
                                set_sensitive: !model.is_busy,
                                #[watch]
                                set_visible: model.step != Step::Qr,
                                connect_clicked => AuthMsg::Submit,
                            },

                            gtk::Button {
                                set_halign: gtk::Align::Center,
                                add_css_class: "flat",
                                #[watch]
                                set_label: if model.step == Step::Qr { "Log In by Phone Number" } else { "Log In by QR Code" },
                                #[watch]
                                set_visible: matches!(model.step, Step::Phone | Step::Qr),
                                #[watch]
                                set_sensitive: !model.is_busy,
                                connect_clicked => AuthMsg::SwitchMethod,
                            },
                        },
                    },
                },

                // After the pages, so the names exist when first applied.
                #[watch]
                set_visible_child_name: if model.step == Step::Loading { "loading" } else { "form" },
            },
        }
    }

    fn init(_: (), root: Self::Root, sender: ComponentSender<Self>) -> ComponentParts<Self> {
        let model = AuthPage {
            step: Step::Loading,
            is_busy: false,
            qr: None,
            countries: Vec::new(),
            phone_seq: 0,
            last_digits: String::new(),
        };
        let widgets = view_output!();

        let countries_sender = sender.clone();
        relm4::spawn(async move {
            if let Ok(enums::Countries::Countries(list)) =
                functions::get_countries(td::client_id()).await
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
                self.show_state(state, &sender);
                widgets.entry.set_text("");
                widgets.password.set_text("");
            }
            AuthMsg::Submit => {
                let text = match self.step {
                    Step::Password => widgets.password.text(),
                    _ => widgets.entry.text(),
                };
                let text = text.trim().to_owned();
                // The phone field shows spaces and a plus; TDLib wants the digits.
                let text = if self.step == Step::Phone {
                    digits(&text)
                } else {
                    text
                };
                self.submit(text, &sender);
            }
            AuthMsg::SwitchMethod => self.switch_method(&sender),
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
                    let info = functions::get_phone_number_info(number, td::client_id()).await;
                    let Ok(enums::PhoneNumberInfo::PhoneNumberInfo(info)) = info else {
                        return;
                    };
                    sender.input(AuthMsg::PhoneInfo {
                        seq,
                        country_code: info.country.map(|c| c.country_code),
                        formatted: info.formatted_phone_number,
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

    fn update_cmd(&mut self, done: RequestDone, sender: ComponentSender<Self>, _root: &Self::Root) {
        self.is_busy = false;

        let RequestDone(Some(error)) = done else {
            return;
        };
        let _ = sender.output(AuthOutput::Error(error));
    }
}

impl AuthPage {
    fn show_state(&mut self, state: AuthorizationState, sender: &ComponentSender<Self>) {
        self.is_busy = false;
        self.step = match state {
            AuthorizationState::WaitTdlibParameters => {
                send_tdlib_parameters(sender);
                Step::Loading
            }
            AuthorizationState::WaitPhoneNumber => Step::Phone,
            AuthorizationState::WaitCode(_) => Step::Code,
            AuthorizationState::WaitPassword(_) => Step::Password,
            AuthorizationState::WaitOtherDeviceConfirmation(state) => {
                self.qr = render_qr(&state.link);
                Step::Qr
            }
            AuthorizationState::WaitEmailAddress(_)
            | AuthorizationState::WaitEmailCode(_)
            | AuthorizationState::WaitRegistration(_)
            | AuthorizationState::WaitPremiumPurchase(_) => Step::Unsupported,
            _ => Step::Loading,
        };
    }

    fn submit(&mut self, text: String, sender: &ComponentSender<Self>) {
        if text.is_empty() || self.is_busy {
            return;
        }

        let step = self.step;
        let id = td::client_id();
        self.is_busy = true;

        sender.oneshot_command(async move {
            let result = match step {
                Step::Phone => functions::set_authentication_phone_number(text, None, id).await,
                Step::Code => functions::check_authentication_code(text, id).await,
                Step::Password => functions::check_authentication_password(text, id).await,
                Step::Loading | Step::Qr | Step::Unsupported => Ok(()),
            };
            RequestDone(result.err().map(|e| e.message))
        });
    }

    /// Phone → QR asks TDLib for a link. QR → phone has no direct request:
    /// like Unigram, log out, and the new client starts at the phone step.
    fn switch_method(&mut self, sender: &ComponentSender<Self>) {
        let is_qr = self.step == Step::Qr;
        let id = td::client_id();
        self.is_busy = true;

        sender.oneshot_command(async move {
            let result = if is_qr {
                functions::log_out(id).await
            } else {
                functions::request_qr_code_authentication(Vec::new(), id).await
            };
            RequestDone(result.err().map(|e| e.message))
        });
    }
}

const QR_QUIET_ZONE: usize = 4;
const QR_MODULE_PX: usize = 6;

/// Draws the login link as a black-on-white grayscale texture.
fn render_qr(link: &str) -> Option<gdk::Texture> {
    let code = QrCode::new(link).ok()?;
    let modules = code.width();
    let colors = code.to_colors();
    let size = (modules + 2 * QR_QUIET_ZONE) * QR_MODULE_PX;

    let module_at = |x: usize, y: usize| -> Option<Color> {
        let x = (x / QR_MODULE_PX).checked_sub(QR_QUIET_ZONE)?;
        let y = (y / QR_MODULE_PX).checked_sub(QR_QUIET_ZONE)?;
        (x < modules && y < modules).then(|| colors[y * modules + x])
    };
    let pixels: Vec<u8> = (0..size * size)
        .map(|i| match module_at(i % size, i / size) {
            Some(Color::Dark) => 0,
            _ => 255,
        })
        .collect();

    let side = i32::try_from(size).ok()?;
    let texture = gdk::MemoryTexture::new(
        side,
        side,
        gdk::MemoryFormat::G8,
        &glib::Bytes::from_owned(pixels),
        size,
    );
    Some(texture.upcast())
}

fn send_tdlib_parameters(sender: &ComponentSender<AuthPage>) {
    let database = gtk::glib::user_data_dir().join("ggram");
    let id = td::client_id();

    sender.oneshot_command(async move {
        let result = functions::set_tdlib_parameters(
            false,
            database.to_string_lossy().into_owned(),
            String::new(),
            String::new(),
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
        .await;
        RequestDone(result.err().map(|e| e.message))
    });
}

fn digits(text: &str) -> String {
    text.chars().filter(char::is_ascii_digit).collect()
}

/// "🇺🇦  Ukraine  +380": the flag is the two letters of the ISO code as regional indicators.
fn country_label(country: &CountryInfo) -> String {
    let flag: String = country
        .country_code
        .chars()
        .filter(char::is_ascii_alphabetic)
        .filter_map(|c| char::from_u32(0x1F1E6 + (c.to_ascii_uppercase() as u32 - 'A' as u32)))
        .collect();
    format!("{flag}  {}  +{}", country.name, country.calling_codes[0])
}
