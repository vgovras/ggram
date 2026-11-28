use gettextrs::gettext;
use relm4::adw::prelude::*;
use relm4::{Sender, adw, gtk};
use tdlib_rs::enums::{self, UserPrivacySetting, UserPrivacySettingRule};
use tdlib_rs::functions;
use tdlib_rs::types::UserPrivacySettingRules;

use super::{RowGroup, SettingsMsg, toast_error};
use crate::libs::tdlib::{self, TdError, call};

fn settings() -> [(UserPrivacySetting, String); 3] {
    [
        (UserPrivacySetting::ShowStatus, gettext("Last Seen")),
        (UserPrivacySetting::ShowPhoneNumber, gettext("Phone Number")),
        (
            UserPrivacySetting::ShowProfilePhoto,
            gettext("Profile Photo"),
        ),
    ]
}

/// The rule sets that the combo rows offer; any other set shows as "Custom".
#[derive(Clone, Copy, Debug, PartialEq)]
enum Audience {
    Everybody,
    Contacts,
    Nobody,
}

impl Audience {
    const ALL: [Audience; 3] = [Audience::Everybody, Audience::Contacts, Audience::Nobody];
    fn labels() -> [String; 4] {
        [
            gettext("Everybody"),
            gettext("My Contacts"),
            gettext("Nobody"),
            gettext("Custom"),
        ]
    }

    fn of(rules: &[UserPrivacySettingRule]) -> Option<Self> {
        match rules {
            [UserPrivacySettingRule::AllowAll] => Some(Audience::Everybody),
            [UserPrivacySettingRule::AllowContacts] => Some(Audience::Contacts),
            [UserPrivacySettingRule::RestrictAll] => Some(Audience::Nobody),
            _ => None,
        }
    }

    fn rules(self) -> Vec<UserPrivacySettingRule> {
        vec![match self {
            Audience::Everybody => UserPrivacySettingRule::AllowAll,
            Audience::Contacts => UserPrivacySettingRule::AllowContacts,
            Audience::Nobody => UserPrivacySettingRule::RestrictAll,
        }]
    }
}

#[derive(Clone)]
pub struct Privacy {
    rows: RowGroup,
    toast: Sender<SettingsMsg>,
}

impl Privacy {
    pub fn new(toast: Sender<SettingsMsg>) -> Self {
        Self {
            rows: RowGroup::new(&gettext("Privacy")),
            toast,
        }
    }

    pub fn widget(&self) -> &adw::PreferencesGroup {
        self.rows.widget()
    }

    pub fn load(&self) {
        let this = self.clone();
        relm4::spawn_local(async move {
            let mut rows = Vec::new();
            for (setting, title) in settings() {
                match get_rules(setting.clone()).await {
                    Ok(rules) => rows.push(this.audience_row(setting, &title, &rules).upcast()),
                    Err(error) => return toast_error(&this.toast, &error),
                }
            }
            this.rows.replace(rows);
        });
    }

    fn audience_row(
        &self,
        setting: UserPrivacySetting,
        title: &str,
        rules: &[UserPrivacySettingRule],
    ) -> adw::ComboRow {
        let audience = Audience::of(rules);
        let selected = audience.map_or(Audience::ALL.len(), |audience| {
            Audience::ALL
                .iter()
                .position(|a| *a == audience)
                .unwrap_or_default()
        });
        let labels = Audience::labels();
        let items: Vec<&str> = labels.iter().map(String::as_str).collect();
        let row = adw::ComboRow::builder()
            .title(title)
            .model(&gtk::StringList::new(&items))
            .selected(selected as u32)
            .sensitive(audience.is_some())
            .build();

        let toast = self.toast.clone();
        row.connect_selected_notify(move |row| {
            let Some(audience) = Audience::ALL.get(row.selected() as usize).copied() else {
                return;
            };
            let (setting, toast) = (setting.clone(), toast.clone());
            relm4::spawn_local(async move {
                if let Err(error) = set_rules(setting, audience).await {
                    toast_error(&toast, &error);
                }
            });
        });
        row
    }
}

async fn get_rules(setting: UserPrivacySetting) -> Result<Vec<UserPrivacySettingRule>, TdError> {
    call(functions::get_user_privacy_setting_rules(
        setting,
        tdlib::client_id(),
    ))
    .await
    .map(|enums::UserPrivacySettingRules::UserPrivacySettingRules(rules)| rules.rules)
}

async fn set_rules(setting: UserPrivacySetting, audience: Audience) -> Result<(), TdError> {
    call(functions::set_user_privacy_setting_rules(
        setting,
        UserPrivacySettingRules {
            rules: audience.rules(),
        },
        tdlib::client_id(),
    ))
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_three_plain_rule_sets_have_a_combo_entry() {
        assert_eq!(
            Audience::of(&[UserPrivacySettingRule::AllowAll]),
            Some(Audience::Everybody)
        );
        assert_eq!(
            Audience::of(&[UserPrivacySettingRule::RestrictAll]),
            Some(Audience::Nobody)
        );
        assert_eq!(
            Audience::of(&[
                UserPrivacySettingRule::AllowContacts,
                UserPrivacySettingRule::RestrictAll
            ]),
            None
        );
        assert_eq!(Audience::of(&[]), None);
    }

    #[test]
    fn each_audience_round_trips_through_its_rules() {
        for audience in Audience::ALL {
            assert_eq!(Audience::of(&audience.rules()), Some(audience));
        }
    }
}
