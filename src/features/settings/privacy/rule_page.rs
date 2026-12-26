//! One privacy setting's page: who it applies to, and the exceptions.

use std::cell::RefCell;
use std::rc::Rc;

use gettextrs::{gettext, ngettext};
use relm4::adw::prelude::*;
use relm4::gtk::glib;
use relm4::{adw, gtk};
use tdlib_rs::enums::{self, UserPrivacySetting};
use tdlib_rs::functions;
use tdlib_rs::types::{ReadDatePrivacySettings, UserPrivacySettingRules};

use super::rules::{Audience, Rules};
use super::{Context, get_rules, option_bool, value_row};
use crate::features::contacts::picker;
use crate::features::settings::section_page;
use crate::libs::tdlib::{self, call};

/// A setting as the main privacy page lists it.
#[derive(Clone)]
pub struct Setting {
    pub setting: UserPrivacySetting,
    pub title: String,
    pub question: String,
}

pub fn settings() -> Vec<Setting> {
    use UserPrivacySetting as S;
    [
        (
            S::ShowPhoneNumber,
            gettext("Phone Number"),
            gettext("Who can see your phone number"),
        ),
        (
            S::ShowStatus,
            gettext("Last Seen"),
            gettext("Who can see when you were last online"),
        ),
        (
            S::AllowChatInvites,
            gettext("Groups and Channels"),
            gettext("Who can add you to groups and channels"),
        ),
        (S::AllowCalls, gettext("Calls"), gettext("Who can call you")),
        (
            S::ShowProfilePhoto,
            gettext("Profile Photo"),
            gettext("Who can see your profile photo"),
        ),
        (S::ShowBio, gettext("Bio"), gettext("Who can see your bio")),
        (
            S::AutosaveGifts,
            gettext("Gifts"),
            gettext("Whose gifts appear on your profile right away"),
        ),
        (
            S::ShowBirthdate,
            gettext("Birthday"),
            gettext("Who can see your birthday"),
        ),
        (
            S::ShowProfileAudio,
            gettext("Saved Music"),
            gettext("Who can see the music on your profile"),
        ),
        (
            S::ShowLinkInForwardedMessages,
            gettext("Forwarded Messages"),
            gettext("Who can link to your account when forwarding your messages"),
        ),
        (
            S::AllowPrivateVoiceAndVideoNoteMessages,
            gettext("Voice Messages"),
            gettext("Who can send you voice and round video messages"),
        ),
    ]
    .into_iter()
    .map(|(setting, title, question)| Setting {
        setting,
        title,
        question,
    })
    .collect()
}

/// A widget and the audiences it shows for.
type Dependent = (gtk::Widget, fn(Audience) -> bool);

struct RulePage {
    context: Context,
    setting: UserPrivacySetting,
    rules: RefCell<Rules>,
    allowed_row: adw::ActionRow,
    denied_row: adw::ActionRow,
    /// Rows that only make sense for some audiences.
    dependent: RefCell<Vec<Dependent>>,
    on_change: Box<dyn Fn(&Rules)>,
}

/// Opens the page; `on_change` gets the rules after each change.
pub fn open(
    context: &Context,
    setting: &Setting,
    rules: Rules,
    on_change: impl Fn(&Rules) + 'static,
) {
    let content = adw::PreferencesPage::new();
    let page = Rc::new(RulePage {
        context: context.clone(),
        setting: setting.setting.clone(),
        allowed_row: value_row(&gettext("Always Allow")),
        denied_row: value_row(&gettext("Never Allow")),
        rules: RefCell::new(rules),
        dependent: RefCell::default(),
        on_change: Box::new(on_change),
    });

    let choices = page.audience_group(&setting.question);
    content.add(&choices);
    content.add(&page.exceptions_group());
    page.add_extras(&content);
    page.refresh();

    if setting.setting == UserPrivacySetting::AllowPrivateVoiceAndVideoNoteMessages {
        relm4::spawn_local(async move {
            if option_bool("is_premium").await != Some(true) {
                choices.set_sensitive(false);
                choices.set_description(Some(&gettext(
                    "Only Telegram Premium subscribers can change this",
                )));
            }
        });
    }
    context
        .navigation
        .push(&section_page(&setting.title, &content));
}

impl RulePage {
    fn audience_group(self: &Rc<Self>, question: &str) -> adw::PreferencesGroup {
        let group = adw::PreferencesGroup::builder().title(question).build();
        let current = self.rules.borrow().audience;
        let mut first: Option<gtk::CheckButton> = None;
        for audience in Audience::ALL {
            let check = gtk::CheckButton::builder()
                .valign(gtk::Align::Center)
                .active(audience == current)
                .build();
            match &first {
                Some(first) => check.set_group(Some(first)),
                None => first = Some(check.clone()),
            }
            let row = adw::ActionRow::builder()
                .title(audience.label())
                .activatable_widget(&check)
                .build();
            row.add_prefix(&check);
            group.add(&row);

            let page = self.clone();
            check.connect_toggled(move |check| {
                if check.is_active() && page.rules.borrow().audience != audience {
                    page.change(|rules| rules.audience = audience);
                }
            });
        }
        group
    }

    fn exceptions_group(self: &Rc<Self>) -> adw::PreferencesGroup {
        let group = adw::PreferencesGroup::builder()
            .title(gettext("Exceptions"))
            .description(gettext(
                "These people keep their setting, whatever you choose above",
            ))
            .build();
        group.add(&self.allowed_row);
        group.add(&self.denied_row);

        let page = self.clone();
        self.allowed_row.connect_activated(move |row| {
            let (picked, chosen) = (page.rules.borrow().allowed.clone(), page.clone());
            picker::pick_many(row, &page.context.store, &row.title(), picked, move |ids| {
                chosen.change(|rules| {
                    rules.denied.retain(|id| !ids.contains(id));
                    rules.allowed = ids;
                });
            });
        });
        let page = self.clone();
        self.denied_row.connect_activated(move |row| {
            let (picked, chosen) = (page.rules.borrow().denied.clone(), page.clone());
            picker::pick_many(row, &page.context.store, &row.title(), picked, move |ids| {
                chosen.change(|rules| {
                    rules.allowed.retain(|id| !ids.contains(id));
                    rules.denied = ids;
                });
            });
        });
        group
    }

    fn add_extras(self: &Rc<Self>, content: &adw::PreferencesPage) {
        match self.setting {
            UserPrivacySetting::ShowStatus => {
                let group = self.read_time_group();
                content.add(&group);
                self.depend(&group, |audience| audience != Audience::Everybody);
            }
            UserPrivacySetting::ShowPhoneNumber => {
                let group = self.find_by_number_group();
                content.add(&group);
                self.depend(&group, |audience| audience == Audience::Nobody);
            }
            UserPrivacySetting::AllowCalls => content.add(&self.peer_to_peer_group()),
            _ => {}
        }
    }

    fn depend(&self, widget: &impl IsA<gtk::Widget>, is_shown: fn(Audience) -> bool) {
        self.dependent
            .borrow_mut()
            .push((widget.clone().upcast(), is_shown));
    }

    fn read_time_group(&self) -> adw::PreferencesGroup {
        let row = adw::SwitchRow::builder()
            .title(gettext("Hide Read Time"))
            .subtitle(gettext(
                "People who can't see your last seen time won't see when you read their messages",
            ))
            .sensitive(false)
            .build();
        let group = adw::PreferencesGroup::new();
        group.add(&row);

        let context = self.context.clone();
        relm4::spawn_local(async move {
            match call(functions::get_read_date_privacy_settings(tdlib::client_id())).await {
                Ok(enums::ReadDatePrivacySettings::ReadDatePrivacySettings(settings)) => {
                    row.set_active(!settings.show_read_date);
                }
                Err(error) => return context.toast_error(&error),
            }
            row.set_sensitive(true);
            context.save_switch(&row, |is_hidden| {
                functions::set_read_date_privacy_settings(
                    ReadDatePrivacySettings {
                        show_read_date: !is_hidden,
                    },
                    tdlib::client_id(),
                )
            });
        });
        group
    }

    /// Telegram offers no "Nobody" here.
    fn find_by_number_group(&self) -> adw::PreferencesGroup {
        let row = adw::SwitchRow::builder()
            .title(gettext("Let Everybody Find Me by My Number"))
            .subtitle(gettext(
                "When off, only your contacts can find you on Telegram by your number",
            ))
            .sensitive(false)
            .build();
        let group = adw::PreferencesGroup::new();
        group.add(&row);

        let context = self.context.clone();
        relm4::spawn_local(async move {
            match get_rules(UserPrivacySetting::AllowFindingByPhoneNumber).await {
                Ok(rules) => row.set_active(rules.audience == Audience::Everybody),
                Err(error) => return context.toast_error(&error),
            }
            row.set_sensitive(true);
            context.save_switch(&row, |is_everybody| {
                let mut rules = Rules::parse(Vec::new());
                rules.audience = if is_everybody {
                    Audience::Everybody
                } else {
                    Audience::Contacts
                };
                functions::set_user_privacy_setting_rules(
                    UserPrivacySetting::AllowFindingByPhoneNumber,
                    UserPrivacySettingRules {
                        rules: rules.build(),
                    },
                    tdlib::client_id(),
                )
            });
        });
        group
    }

    fn peer_to_peer_group(&self) -> adw::PreferencesGroup {
        let setting = Setting {
            setting: UserPrivacySetting::AllowPeerToPeerCalls,
            title: gettext("Peer-to-Peer Calls"),
            question: gettext("Who can connect to you directly in calls"),
        };
        let row = self.context.rule_row(&setting);
        let group = adw::PreferencesGroup::builder()
            .description(gettext(
                "Direct calls sound better, but the other person can learn your IP address",
            ))
            .build();
        group.add(&row);
        group
    }

    fn change(self: &Rc<Self>, change: impl FnOnce(&mut Rules)) {
        change(&mut self.rules.borrow_mut());
        self.refresh();

        let page = self.clone();
        glib::spawn_future_local(async move {
            let rules = page.rules.borrow().clone();
            let saved = call(functions::set_user_privacy_setting_rules(
                page.setting.clone(),
                UserPrivacySettingRules {
                    rules: rules.build(),
                },
                tdlib::client_id(),
            ))
            .await;
            match saved {
                Ok(()) => (page.on_change)(&rules),
                Err(error) => page.context.toast_error(&error),
            }
        });
    }

    fn refresh(&self) {
        let rules = self.rules.borrow();
        self.allowed_row.set_visible(rules.audience.has_allowed());
        self.denied_row.set_visible(rules.audience.has_denied());
        self.allowed_row
            .set_subtitle(&people_count(rules.allowed.len()));
        self.denied_row
            .set_subtitle(&people_count(rules.denied.len()));
        for (widget, is_shown) in &*self.dependent.borrow() {
            widget.set_visible(is_shown(rules.audience));
        }
    }
}

fn people_count(count: usize) -> String {
    if count == 0 {
        return gettext("Add people");
    }
    ngettext("{count} person", "{count} people", count as u32)
        .replace("{count}", &count.to_string())
}
