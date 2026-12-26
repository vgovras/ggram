//! The pages with blocked users and connected websites.

use gettextrs::gettext;
use relm4::adw::prelude::*;
use relm4::{adw, gtk};
use tdlib_rs::enums::{self, BlockList, MessageSender};
use tdlib_rs::functions;
use tdlib_rs::types::{ConnectedWebsite, MessageSenderUser};

use super::Context;
use crate::components::widgets::confirm;
use crate::features::contacts::picker;
use crate::features::settings::{RowGroup, section_page};
use crate::libs::format::format_last_seen;
use crate::libs::tdlib::{self, call};

const PAGE_SIZE: i32 = 100;

#[derive(Clone)]
struct Blocked {
    context: Context,
    rows: RowGroup,
}

pub fn open_blocked(context: &Context) {
    let blocked = Blocked {
        context: context.clone(),
        rows: RowGroup::new(""),
    };
    let content = adw::PreferencesPage::new();

    let add = adw::ButtonRow::builder()
        .title(gettext("Block User…"))
        .start_icon_name("list-add-symbolic")
        .build();
    let adding = blocked.clone();
    add.connect_activated(move |row| {
        let adding = adding.clone();
        picker::pick_one(
            row,
            &adding.context.store.clone(),
            &gettext("Block User"),
            move |user_id| {
                let sender = MessageSender::User(MessageSenderUser { user_id });
                adding.set_blocked(sender, true);
            },
        );
    });
    let actions = adw::PreferencesGroup::builder()
        .description(gettext(
            "Blocked people can't message you or see your photo and last seen time",
        ))
        .build();
    actions.add(&add);

    content.add(&actions);
    content.add(blocked.rows.widget());
    blocked.load();
    context
        .navigation
        .push(&section_page(&gettext("Blocked Users"), &content));
}

impl Blocked {
    fn load(&self) {
        let this = self.clone();
        relm4::spawn_local(async move {
            let mut senders = Vec::new();
            loop {
                let page = call(functions::get_blocked_message_senders(
                    BlockList::Main,
                    senders.len() as i32,
                    PAGE_SIZE,
                    tdlib::client_id(),
                ))
                .await;
                match page {
                    Ok(enums::MessageSenders::MessageSenders(page)) => {
                        let is_last = page.senders.is_empty();
                        senders.extend(page.senders);
                        if is_last || senders.len() >= page.total_count as usize {
                            break;
                        }
                    }
                    Err(error) => return this.context.toast_error(&error),
                }
            }

            let user_ids: Vec<i64> = senders
                .iter()
                .filter_map(|sender| match sender {
                    MessageSender::User(user) => Some(user.user_id),
                    MessageSender::Chat(_) => None,
                })
                .collect();
            picker::ensure_users(&this.context.store, &user_ids).await;
            let rows = senders
                .into_iter()
                .map(|sender| this.row(sender).upcast())
                .collect();
            this.rows.replace(rows);
        });
    }

    fn row(&self, sender: MessageSender) -> adw::ActionRow {
        let row = adw::ActionRow::builder()
            .use_markup(false)
            .title(self.context.store.borrow().sender_name(&sender))
            .build();
        let button = gtk::Button::builder()
            .label(gettext("Unblock"))
            .valign(gtk::Align::Center)
            .build();
        let this = self.clone();
        button.connect_clicked(move |_| this.set_blocked(sender.clone(), false));
        row.add_suffix(&button);
        row
    }

    fn set_blocked(&self, sender: MessageSender, is_blocked: bool) {
        let this = self.clone();
        relm4::spawn_local(async move {
            let list = is_blocked.then_some(BlockList::Main);
            match call(functions::set_message_sender_block_list(
                sender,
                list,
                tdlib::client_id(),
            ))
            .await
            {
                Ok(()) => this.load(),
                Err(error) => this.context.toast_error(&error),
            }
        });
    }
}

#[derive(Clone)]
struct Websites {
    context: Context,
    rows: RowGroup,
}

pub fn open_websites(context: &Context) {
    let websites = Websites {
        context: context.clone(),
        rows: RowGroup::new(""),
    };
    websites
        .rows
        .widget()
        .set_description(Some(&gettext("Websites where you signed in with Telegram")));
    let content = adw::PreferencesPage::new();
    content.add(websites.rows.widget());
    websites.load();
    context
        .navigation
        .push(&section_page(&gettext("Connected Websites"), &content));
}

impl Websites {
    fn load(&self) {
        let this = self.clone();
        relm4::spawn_local(async move {
            match call(functions::get_connected_websites(tdlib::client_id())).await {
                Ok(enums::ConnectedWebsites::ConnectedWebsites(connected)) => {
                    let mut rows: Vec<gtk::Widget> = connected
                        .websites
                        .iter()
                        .map(|website| this.row(website).upcast())
                        .collect();
                    if rows.is_empty() {
                        let row = adw::ActionRow::builder()
                            .title(gettext("No Connected Websites"))
                            .build();
                        rows.push(row.upcast());
                    }
                    this.rows.replace(rows);
                }
                Err(error) => this.context.toast_error(&error),
            }
        });
    }

    fn row(&self, website: &ConnectedWebsite) -> adw::ActionRow {
        let row = adw::ActionRow::builder()
            .use_markup(false)
            .title(&website.domain_name)
            .subtitle(format!(
                "{} · {}",
                website.location,
                format_last_seen(website.last_active_date)
            ))
            .build();
        let button = gtk::Button::builder()
            .label(gettext("Disconnect"))
            .valign(gtk::Align::Center)
            .css_classes(["destructive-action"])
            .build();
        let (this, website_id) = (self.clone(), website.id);
        button.connect_clicked(move |button| {
            let this = this.clone();
            confirm(
                button,
                &gettext("Disconnect Website?"),
                &gettext("You will be signed out of this website"),
                &gettext("_Disconnect"),
                move || this.disconnect(website_id),
            );
        });
        row.add_suffix(&button);
        row
    }

    fn disconnect(&self, website_id: i64) {
        let this = self.clone();
        relm4::spawn_local(async move {
            match call(functions::disconnect_website(
                website_id,
                tdlib::client_id(),
            ))
            .await
            {
                Ok(()) => this.load(),
                Err(error) => this.context.toast_error(&error),
            }
        });
    }
}
