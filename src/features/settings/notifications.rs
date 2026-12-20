use gettextrs::gettext;
use relm4::adw::prelude::*;
use relm4::{Sender, adw};
use tdlib_rs::enums::{self, NotificationSettingsScope};
use tdlib_rs::functions;
use tdlib_rs::types::ScopeNotificationSettings;

use super::{RowGroup, SettingsMsg, toast_error};
use crate::libs::tdlib::{self, MUTE_FOREVER_S, TdError, call};
use crate::modules::preferences;

fn scopes() -> [(NotificationSettingsScope, String); 3] {
    [
        (
            NotificationSettingsScope::PrivateChats,
            gettext("Private Chats"),
        ),
        (NotificationSettingsScope::GroupChats, gettext("Groups")),
        (NotificationSettingsScope::ChannelChats, gettext("Channels")),
    ]
}

#[derive(Clone)]
pub struct Notifications {
    rows: RowGroup,
    toast: Sender<SettingsMsg>,
}

impl Notifications {
    pub fn new(toast: Sender<SettingsMsg>) -> Self {
        let rows = RowGroup::new(&gettext("Notifications and Sounds"));
        let show = adw::SwitchRow::builder()
            .title(gettext("Show Notifications"))
            .active(preferences::load().show_notifications)
            .build();
        show.connect_active_notify(|row| {
            let is_shown = row.is_active();
            preferences::update(|preferences| preferences.show_notifications = is_shown);
        });
        rows.widget().add(&show);

        let preview = adw::SwitchRow::builder()
            .title(gettext("Message Preview"))
            .subtitle(gettext("Show message text in notifications"))
            .active(preferences::load().show_preview)
            .build();
        preview.connect_active_notify(|row| {
            let is_shown = row.is_active();
            preferences::update(|preferences| preferences.show_preview = is_shown);
        });
        rows.widget().add(&preview);

        Self { rows, toast }
    }

    pub fn widget(&self) -> &adw::PreferencesGroup {
        self.rows.widget()
    }

    pub fn load(&self) {
        let this = self.clone();
        relm4::spawn_local(async move {
            let mut rows = Vec::new();
            for (scope, title) in scopes() {
                match call(functions::get_scope_notification_settings(
                    scope.clone(),
                    tdlib::client_id(),
                ))
                .await
                {
                    Ok(enums::ScopeNotificationSettings::ScopeNotificationSettings(settings)) => {
                        rows.push(this.scope_row(scope, &title, &settings).upcast())
                    }
                    Err(error) => return toast_error(&this.toast, &error),
                }
            }
            this.rows.replace(rows);
        });
    }

    /// A switch is on while the scope isn't muted; each toggle goes to TDLib at once.
    fn scope_row(
        &self,
        scope: NotificationSettingsScope,
        title: &str,
        settings: &ScopeNotificationSettings,
    ) -> adw::SwitchRow {
        let row = adw::SwitchRow::builder()
            .title(title)
            .active(settings.mute_for == 0)
            .build();
        let toast = self.toast.clone();
        row.connect_active_notify(move |row| {
            let (scope, is_muted, toast) = (scope.clone(), !row.is_active(), toast.clone());
            relm4::spawn_local(async move {
                if let Err(error) = set_muted(scope, is_muted).await {
                    toast_error(&toast, &error);
                }
            });
        });
        row
    }
}

async fn set_muted(scope: NotificationSettingsScope, is_muted: bool) -> Result<(), TdError> {
    let enums::ScopeNotificationSettings::ScopeNotificationSettings(mut settings) = call(
        functions::get_scope_notification_settings(scope.clone(), tdlib::client_id()),
    )
    .await?;
    settings.mute_for = if is_muted { MUTE_FOREVER_S } else { 0 };
    call(functions::set_scope_notification_settings(
        scope,
        settings,
        tdlib::client_id(),
    ))
    .await
}
