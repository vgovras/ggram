use gettextrs::gettext;
use relm4::adw::prelude::*;
use relm4::{Sender, adw, gtk};
use tdlib_rs::enums;
use tdlib_rs::functions;
use tdlib_rs::types::Session;

use super::{RowGroup, SettingsMsg, toast_error};
use crate::components::widgets::confirm;
use crate::libs::format::format_last_seen;
use crate::libs::tdlib::{self, call};

#[derive(Clone)]
pub struct Devices {
    rows: RowGroup,
    toast: Sender<SettingsMsg>,
}

impl Devices {
    pub fn new(toast: Sender<SettingsMsg>) -> Self {
        Self {
            rows: RowGroup::new(&gettext("Devices")),
            toast,
        }
    }

    pub fn widget(&self) -> &adw::PreferencesGroup {
        self.rows.widget()
    }

    pub fn load(&self) {
        let this = self.clone();
        relm4::spawn_local(async move {
            match call(functions::get_active_sessions(tdlib::client_id())).await {
                Ok(enums::Sessions::Sessions(sessions)) => this.show(&sessions.sessions),
                Err(error) => toast_error(&this.toast, &error),
            }
        });
    }

    fn show(&self, sessions: &[Session]) {
        let mut rows: Vec<gtk::Widget> = sessions
            .iter()
            .map(|session| self.session_row(session).upcast())
            .collect();
        if sessions.iter().any(|session| !session.is_current) {
            rows.push(self.terminate_all_row().upcast());
        }
        self.rows.replace(rows);
    }

    fn session_row(&self, session: &Session) -> adw::ActionRow {
        let row = adw::ActionRow::builder()
            .use_markup(false)
            .title(&session.device_model)
            .subtitle(
                gettext("{application} {version} · {location} · Active {time}")
                    .replace("{application}", &session.application_name)
                    .replace("{version}", &session.application_version)
                    .replace("{location}", &session.location)
                    .replace("{time}", &format_last_seen(session.last_active_date)),
            )
            .build();

        if session.is_current {
            row.add_suffix(
                &gtk::Label::builder()
                    .label(gettext("This Device"))
                    .css_classes(["dim-label"])
                    .build(),
            );
        } else {
            let button = gtk::Button::with_label(&gettext("Terminate"));
            button.set_valign(gtk::Align::Center);
            button.add_css_class("destructive-action");
            let (this, session_id) = (self.clone(), session.id);
            button.connect_clicked(move |button| {
                let terminate = this.clone();
                confirm(
                    button,
                    &gettext("Terminate Session?"),
                    &gettext("The device will be signed out of this account"),
                    &gettext("_Terminate"),
                    move || terminate.terminate(session_id),
                );
            });
            row.add_suffix(&button);
        }
        row
    }

    fn terminate_all_row(&self) -> adw::ActionRow {
        let row = adw::ActionRow::builder()
            .title(gettext("Terminate All Other Sessions"))
            .activatable(true)
            .build();
        row.add_css_class("error");
        let this = self.clone();
        row.connect_activated(move |row| {
            let terminate_all = this.clone();
            confirm(
                row,
                &gettext("Terminate All Other Sessions?"),
                &gettext("All other devices will be signed out of this account"),
                &gettext("_Terminate"),
                move || terminate_all.terminate_all(),
            );
        });
        row
    }

    fn terminate(&self, session_id: i64) {
        let this = self.clone();
        relm4::spawn_local(async move {
            match call(functions::terminate_session(session_id, tdlib::client_id())).await {
                Ok(()) => this.load(),
                Err(error) => toast_error(&this.toast, &error),
            }
        });
    }

    fn terminate_all(&self) {
        let this = self.clone();
        relm4::spawn_local(async move {
            match call(functions::terminate_all_other_sessions(tdlib::client_id())).await {
                Ok(()) => this.load(),
                Err(error) => toast_error(&this.toast, &error),
            }
        });
    }
}
