mod lists;
mod rule_page;
mod rules;

use std::future::Future;

use gettextrs::{gettext, ngettext};
use relm4::adw::prelude::*;
use relm4::{Sender, adw, gtk};
use tdlib_rs::enums::{self, BlockList, OptionValue, UserPrivacySetting};
use tdlib_rs::functions;
use tdlib_rs::types::{
    AccountTtl, Error, MessageAutoDeleteTime, NewChatPrivacySettings, OptionValueBoolean,
};

use self::rule_page::Setting;
use self::rules::Rules;
use super::{RowGroup, SettingsMsg, toast_error};
use crate::components::widgets::confirm;
use crate::libs::tdlib::{self, TdError, call};
use crate::modules::store::SharedStore;

const DAY: i32 = 86_400;
const AUTO_DELETE_DAYS: [i32; 4] = [0, 1, 7, 30];
const ACCOUNT_TTL_DAYS: [(i32, u32); 6] =
    [(30, 1), (90, 3), (180, 6), (365, 12), (548, 18), (730, 24)];

/// What every privacy page needs.
#[derive(Clone)]
struct Context {
    store: SharedStore,
    navigation: adw::NavigationView,
    toast: Sender<SettingsMsg>,
}

#[derive(Clone)]
pub struct Privacy {
    context: Context,
    page: adw::PreferencesPage,
    security: RowGroup,
    privacy: RowGroup,
    account: RowGroup,
    chats: RowGroup,
}

impl Privacy {
    pub fn new(
        store: SharedStore,
        navigation: adw::NavigationView,
        toast: Sender<SettingsMsg>,
    ) -> Self {
        let this = Self {
            context: Context {
                store,
                navigation,
                toast,
            },
            page: adw::PreferencesPage::new(),
            security: RowGroup::new(&gettext("Security")),
            privacy: RowGroup::new(&gettext("Privacy")),
            account: RowGroup::new(&gettext("Delete My Account")),
            chats: RowGroup::new(&gettext("Chats")),
        };
        this.account.widget().set_description(Some(&gettext(
            "If you don't use Telegram for this long, your account and all its messages are deleted",
        )));
        for group in [&this.security, &this.privacy, &this.account, &this.chats] {
            this.page.add(group.widget());
        }
        this
    }

    pub fn page(&self) -> &adw::PreferencesPage {
        &self.page
    }

    pub fn load(&self) {
        let context = &self.context;

        let blocked = context.blocked_row();
        let websites = value_row(&gettext("Connected Websites"));
        let opener = context.clone();
        websites.connect_activated(move |_| lists::open_websites(&opener));
        self.security.replace(vec![
            blocked.upcast(),
            context.auto_delete_row().upcast(),
            websites.upcast(),
        ]);

        let mut rows: Vec<gtk::Widget> = rule_page::settings()
            .iter()
            .map(|setting| context.rule_row(setting).upcast())
            .collect();
        rows.push(context.new_chats_row().upcast());
        self.privacy.replace(rows);

        self.account
            .replace(vec![context.account_ttl_row().upcast()]);
        self.chats.replace(vec![
            context.suggestions_row().upcast(),
            context.sensitive_row().upcast(),
            context.clear_drafts_row().upcast(),
        ]);
    }
}

impl Context {
    fn toast_error(&self, error: &TdError) {
        toast_error(&self.toast, error);
    }

    /// A row with the setting's current audience that opens its page.
    fn rule_row(&self, setting: &Setting) -> adw::ActionRow {
        let row = value_row(&setting.title);
        row.set_sensitive(false);

        let (context, setting, loaded) = (self.clone(), setting.clone(), row.clone());
        relm4::spawn_local(async move {
            match get_rules(setting.setting.clone()).await {
                Ok(rules) => {
                    loaded.set_subtitle(&rules.summary());
                    loaded.set_sensitive(true);
                }
                Err(error) => return context.toast_error(&error),
            }
            loaded.connect_activated(move |row| {
                let (context, setting, row) = (context.clone(), setting.clone(), row.clone());
                // Read again: another device may have changed it.
                relm4::spawn_local(async move {
                    match get_rules(setting.setting.clone()).await {
                        Ok(rules) => rule_page::open(&context, &setting, rules, move |rules| {
                            row.set_subtitle(&rules.summary());
                        }),
                        Err(error) => context.toast_error(&error),
                    }
                });
            });
        });
        row
    }

    fn blocked_row(&self) -> adw::ActionRow {
        let row = value_row(&gettext("Blocked Users"));
        let context = self.clone();
        row.connect_activated(move |_| lists::open_blocked(&context));

        let (context, counted) = (self.clone(), row.clone());
        relm4::spawn_local(async move {
            match call(functions::get_blocked_message_senders(
                BlockList::Main,
                0,
                1,
                tdlib::client_id(),
            ))
            .await
            {
                Ok(enums::MessageSenders::MessageSenders(blocked)) if blocked.total_count > 0 => {
                    counted.set_subtitle(&blocked.total_count.to_string());
                }
                Ok(_) => {}
                Err(error) => context.toast_error(&error),
            }
        });
        row
    }

    fn auto_delete_row(&self) -> adw::ComboRow {
        let row = adw::ComboRow::builder()
            .title(gettext("Auto-Delete Messages"))
            .subtitle(gettext("For everyone, in chats you start from now on"))
            .sensitive(false)
            .build();
        let (context, loaded) = (self.clone(), row.clone());
        relm4::spawn_local(async move {
            let time = match call(functions::get_default_message_auto_delete_time(
                tdlib::client_id(),
            ))
            .await
            {
                Ok(enums::MessageAutoDeleteTime::MessageAutoDeleteTime(time)) => time.time,
                Err(error) => return context.toast_error(&error),
            };
            let choices = AUTO_DELETE_DAYS.map(|days| (days * DAY, auto_delete_label(days)));
            let current = (time, auto_delete_label(time / DAY));
            context.save_combo(&loaded, choices.to_vec(), current, |time| {
                functions::set_default_message_auto_delete_time(
                    MessageAutoDeleteTime { time },
                    tdlib::client_id(),
                )
            });
        });
        row
    }

    fn account_ttl_row(&self) -> adw::ComboRow {
        let row = adw::ComboRow::builder()
            .title(gettext("If Away For"))
            .sensitive(false)
            .build();
        let (context, loaded) = (self.clone(), row.clone());
        relm4::spawn_local(async move {
            let days = match call(functions::get_account_ttl(tdlib::client_id())).await {
                Ok(enums::AccountTtl::AccountTtl(ttl)) => ttl.days,
                Err(error) => return context.toast_error(&error),
            };
            let choices = ACCOUNT_TTL_DAYS.map(|(days, months)| (days, months_label(months)));
            context.save_combo(
                &loaded,
                choices.to_vec(),
                (days, days_label(days)),
                |days| functions::set_account_ttl(AccountTtl { days }, tdlib::client_id()),
            );
        });
        row
    }

    fn new_chats_row(&self) -> adw::SwitchRow {
        let row = adw::SwitchRow::builder()
            .title(gettext("Messages From Strangers"))
            .subtitle(gettext(
                "When off, only your contacts and Premium subscribers can write to you first",
            ))
            .sensitive(false)
            .build();
        let (context, loaded) = (self.clone(), row.clone());
        relm4::spawn_local(async move {
            let settings =
                match call(functions::get_new_chat_privacy_settings(tdlib::client_id())).await {
                    Ok(enums::NewChatPrivacySettings::NewChatPrivacySettings(settings)) => settings,
                    Err(error) => return context.toast_error(&error),
                };
            loaded.set_active(settings.allow_new_chats_from_unknown_users);
            if option_bool("can_set_new_chat_privacy_settings").await != Some(true) {
                loaded.set_subtitle(&gettext(
                    "Only Telegram Premium subscribers can change this",
                ));
                return;
            }
            // A price for messages is set in the official apps; the switch would erase it.
            if settings.incoming_paid_message_star_count > 0 {
                loaded.set_subtitle(&gettext("Strangers pay to write to you"));
                return;
            }
            loaded.set_sensitive(true);
            context.save_switch(&loaded, |is_allowed| {
                functions::set_new_chat_privacy_settings(
                    NewChatPrivacySettings {
                        allow_new_chats_from_unknown_users: is_allowed,
                        incoming_paid_message_star_count: 0,
                    },
                    tdlib::client_id(),
                )
            });
        });
        row
    }

    fn suggestions_row(&self) -> adw::SwitchRow {
        let row = adw::SwitchRow::builder()
            .title(gettext("Suggest Frequent Contacts"))
            .subtitle(gettext(
                "Turning this off deletes Telegram's data about who you message most",
            ))
            .sensitive(false)
            .build();
        let (context, loaded) = (self.clone(), row.clone());
        relm4::spawn_local(async move {
            loaded.set_active(option_bool("disable_top_chats").await != Some(true));
            loaded.set_sensitive(true);
            context.save_switch(&loaded, |is_on| set_option("disable_top_chats", !is_on));
        });
        row
    }

    /// Hidden for accounts that may not change it.
    fn sensitive_row(&self) -> adw::SwitchRow {
        let row = adw::SwitchRow::builder()
            .title(gettext("Show 18+ Content"))
            .subtitle(gettext("Shows sensitive media in public channels"))
            .visible(false)
            .build();
        let (context, loaded) = (self.clone(), row.clone());
        relm4::spawn_local(async move {
            if option_bool("can_ignore_sensitive_content_restrictions").await != Some(true) {
                return;
            }
            const OPTION: &str = "ignore_sensitive_content_restrictions";
            loaded.set_active(option_bool(OPTION).await == Some(true));
            loaded.set_visible(true);
            context.save_switch(&loaded, |is_on| set_option(OPTION, is_on));
        });
        row
    }

    fn clear_drafts_row(&self) -> adw::ActionRow {
        let row = adw::ActionRow::builder()
            .title(gettext("Delete All Drafts"))
            .activatable(true)
            .css_classes(["error"])
            .build();
        let context = self.clone();
        row.connect_activated(move |row| {
            let context = context.clone();
            confirm(
                row,
                &gettext("Delete All Drafts?"),
                &gettext("Unsent messages will be deleted on all your devices"),
                &gettext("_Delete"),
                move || {
                    let context = context.clone();
                    relm4::spawn_local(async move {
                        let cleared = call(functions::clear_all_draft_messages(
                            true,
                            tdlib::client_id(),
                        ));
                        if let Err(error) = cleared.await {
                            context.toast_error(&error);
                        }
                    });
                },
            );
        });
        row
    }

    /// Saves every change of a switch whose loaded value is already shown.
    fn save_switch<F>(&self, row: &adw::SwitchRow, save: impl Fn(bool) -> F + 'static)
    where
        F: Future<Output = Result<(), Error>> + 'static,
    {
        let toast = self.toast.clone();
        row.connect_active_notify(move |row| {
            let (saved, toast) = (call(save(row.is_active())), toast.clone());
            relm4::spawn_local(async move {
                if let Err(error) = saved.await {
                    toast_error(&toast, &error);
                }
            });
        });
    }

    /// Fills a combo row and saves its changes. A value set in another app that isn't among
    /// the choices is added to them.
    fn save_combo<F>(
        &self,
        row: &adw::ComboRow,
        mut choices: Vec<(i32, String)>,
        current: (i32, String),
        save: impl Fn(i32) -> F + 'static,
    ) where
        F: Future<Output = Result<(), Error>> + 'static,
    {
        if !choices.iter().any(|(value, _)| *value == current.0) {
            choices.push(current.clone());
            choices.sort_by_key(|(value, _)| *value);
        }
        let labels: Vec<&str> = choices.iter().map(|(_, label)| label.as_str()).collect();
        row.set_model(Some(&gtk::StringList::new(&labels)));
        let selected = choices.iter().position(|(value, _)| *value == current.0);
        row.set_selected(selected.unwrap_or_default() as u32);
        row.set_sensitive(true);

        let toast = self.toast.clone();
        row.connect_selected_notify(move |row| {
            let Some((value, _)) = choices.get(row.selected() as usize) else {
                return;
            };
            let (saved, toast) = (call(save(*value)), toast.clone());
            relm4::spawn_local(async move {
                if let Err(error) = saved.await {
                    toast_error(&toast, &error);
                }
            });
        });
    }
}

/// A row that opens a page; its subtitle is the current value.
fn value_row(title: &str) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title(title)
        .activatable(true)
        .css_classes(["property-row"])
        .build();
    row.add_suffix(&gtk::Image::from_icon_name("ggram-forward-arrow-symbolic"));
    row
}

fn auto_delete_label(days: i32) -> String {
    match days {
        0 => gettext("Off"),
        30 => months_label(1),
        _ => days_label(days),
    }
}

fn days_label(days: i32) -> String {
    ngettext("{count} day", "{count} days", days as u32).replace("{count}", &days.to_string())
}

fn months_label(months: u32) -> String {
    ngettext("{count} month", "{count} months", months).replace("{count}", &months.to_string())
}

async fn get_rules(setting: UserPrivacySetting) -> Result<Rules, TdError> {
    call(functions::get_user_privacy_setting_rules(
        setting,
        tdlib::client_id(),
    ))
    .await
    .map(|enums::UserPrivacySettingRules::UserPrivacySettingRules(rules)| Rules::parse(rules.rules))
}

async fn option_bool(name: &str) -> Option<bool> {
    match call(functions::get_option(name.to_owned(), tdlib::client_id())).await {
        Ok(OptionValue::Boolean(option)) => Some(option.value),
        _ => None,
    }
}

fn set_option(name: &'static str, value: bool) -> impl Future<Output = Result<(), Error>> {
    functions::set_option(
        name.to_owned(),
        Some(OptionValue::Boolean(OptionValueBoolean { value })),
        tdlib::client_id(),
    )
}
