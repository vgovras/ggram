mod countries;
mod qr;

use std::time::Duration;

use gettextrs::gettext;
use relm4::adw::prelude::*;
use relm4::gtk::{gdk, glib};
use relm4::{Component, ComponentParts, ComponentSender, adw, gtk};
use tdlib_rs::enums::{self, AuthenticationCodeType, AuthorizationState, ResendCodeReason};
use tdlib_rs::functions;
use tdlib_rs::types::CountryInfo;

use crate::libs::tdlib;
use crate::libs::tdlib::TdError;
use crate::modules::phone;
use countries::{country_label, digits};
use qr::render_qr;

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

pub struct AuthPage {
    step: Step,
    is_busy: bool,
    qr: Option<gdk::Texture>,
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
    Error(String),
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
                    set_icon_name: model.icon(),
                    #[watch]
                    set_title: &model.step_text().title,
                    #[watch]
                    set_description: model.step_text().description.as_deref(),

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
                                update_property: &[gtk::accessible::Property::Label(&gettext("QR code for logging in"))],
                            },

                            gtk::Box {
                                set_orientation: gtk::Orientation::Vertical,
                                set_spacing: 12,
                                #[watch]
                                set_visible: model.step == Step::Qr,

                                gtk::Box {
                                    set_spacing: 12,

                                    gtk::Label {
                                        add_css_class: "qr-step-number",
                                        set_label: "1",
                                        set_valign: gtk::Align::Start,
                                    },
                                    gtk::Label {
                                        set_label: &gettext("Open the official app on your phone"),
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
                                        set_label: &gettext("Go to Settings → Devices → Link Desktop Device"),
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

                                gtk::Label {
                                    add_css_class: "dim-label",
                                    #[watch]
                                    set_label: &gettext("Code refreshes in {seconds} s").replace("{seconds}", &model.seconds_left.to_string()),
                                },
                            },

                            gtk::ListBox {
                                #[watch]
                                set_visible: model.step != Step::Qr,
                                add_css_class: "boxed-list",
                                set_selection_mode: gtk::SelectionMode::None,

                                #[name = "country"]
                                adw::ComboRow {
                                    set_title: &gettext("Country"),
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
                                add_css_class: "pill",
                                add_css_class: "suggested-action",
                                #[watch]
                                set_sensitive: !model.is_busy,
                                #[watch]
                                set_visible: model.step != Step::Qr,
                                connect_clicked => AuthMsg::Submit,
                            },

                            gtk::Label {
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
                                #[watch]
                                set_sensitive: !model.is_busy,
                                #[watch]
                                set_visible: model.step == Step::Code && model.code_next && model.seconds_left == 0,
                                connect_clicked => AuthMsg::ResendCode,
                            },

                            gtk::Button {
                                set_halign: gtk::Align::Center,
                                add_css_class: "flat",
                                #[watch]
                                set_label: &match model.step {
                                    Step::Qr => gettext("Log In by Phone Number"),
                                    Step::Code => gettext("Change Number"),
                                    _ => gettext("Log In by QR Code"),
                                },
                                #[watch]
                                set_visible: matches!(model.step, Step::Phone | Step::Qr | Step::Code),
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
            seconds_left: 0,
            countdown: None,
            code_phone: String::new(),
            code_in_app: false,
            code_next: false,
        };
        let widgets = view_output!();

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

    fn update_cmd(&mut self, done: RequestDone, sender: ComponentSender<Self>, _root: &Self::Root) {
        self.is_busy = false;

        let RequestDone(Some(error)) = done else {
            return;
        };
        let _ = sender.output(AuthOutput::Error(error));
    }
}

impl AuthPage {
    fn icon(&self) -> Option<&'static str> {
        match self.step {
            Step::Qr => None,
            Step::Code => Some("phone-symbolic"),
            _ => Some("chat-message-new-symbolic"),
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
            Step::Qr => (gettext("Log In by QR Code"), None, String::new()),
            Step::Unsupported => (
                gettext("Can't Log In Here Yet"),
                Some(gettext(
                    "Finish signing up in the official Telegram app, then try again",
                )),
                String::new(),
            ),
            Step::Loading => (String::new(), None, String::new()),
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
            AuthorizationState::WaitPhoneNumber => Step::Phone,
            AuthorizationState::WaitCode(state) => {
                let info = state.code_info;
                self.code_phone = format!("+{}", info.phone_number.trim_start_matches('+'));
                self.code_in_app =
                    matches!(info.r#type, AuthenticationCodeType::TelegramMessage(_));
                self.code_next = info.next_type.is_some();
                self.start_countdown(u32::try_from(info.timeout).unwrap_or_default(), sender);
                Step::Code
            }
            AuthorizationState::WaitPassword(_) => Step::Password,
            AuthorizationState::WaitOtherDeviceConfirmation(state) => {
                self.qr = render_qr(&state.link);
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
            let sender = sender.clone();
            self.countdown = Some(glib::timeout_add_local(Duration::from_secs(1), move || {
                sender.input(AuthMsg::Tick);
                glib::ControlFlow::Continue
            }));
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
        let is_logout = matches!(self.step, Step::Qr | Step::Code);
        let id = tdlib::client_id();
        self.is_busy = true;

        sender.oneshot_command(async move {
            let result = if is_logout {
                functions::log_out(id).await
            } else {
                functions::request_qr_code_authentication(Vec::new(), id).await
            };
            RequestDone(result.err().map(|e| TdError::from(e).to_string()))
        });
    }
}

fn send_tdlib_parameters(sender: &ComponentSender<AuthPage>) {
    let database = gtk::glib::user_data_dir().join("ggram");
    let id = tdlib::client_id();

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
        RequestDone(result.err().map(|e| TdError::from(e).to_string()))
    });
}

#[cfg(test)]
mod tests {
    use super::format_countdown;

    #[test]
    fn countdown_shows_minutes_and_seconds() {
        assert_eq!(format_countdown(0), "0:00");
        assert_eq!(format_countdown(42), "0:42");
        assert_eq!(format_countdown(125), "2:05");
    }
}
