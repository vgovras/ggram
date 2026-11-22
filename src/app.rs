//! Main window: routes TDLib updates to the pages (Unigram's `MainPage` + `ClientService.OnResult`).

use relm4::adw::prelude::*;
use relm4::gtk::{gio, glib};
use relm4::{
    Component, ComponentController, ComponentParts, ComponentSender, Controller, adw, gtk,
};
use tdlib_rs::enums::{AuthorizationState, ConnectionState, Update};
use tdlib_rs::types::Message;

use crate::auth::{AuthMsg, AuthOutput, AuthPage};
use crate::chat_list::{ChatList, ChatListMsg, ChatListOutput, SelectDirection};
use crate::chat_view::{ChatView, ChatViewMsg, ChatViewOutput};
use crate::td::{self, SharedStore};
use crate::{avatars, bench, media, state};

/// The chat list's width next to the chat; collapsed, it spans the window.
const SIDEBAR_WIDTH: f64 = 320.0;
const COLLAPSED_SIDEBAR_MAX_WIDTH: f64 = 10_000.0;
/// How long to wait for TDLib to close before quitting anyway.
const QUIT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(3);

struct WindowAction {
    name: &'static str,
    title: &'static str,
    accels: &'static [&'static str],
    msg: fn() -> AppMsg,
}

const ACTIONS: &[WindowAction] = &[
    WindowAction {
        name: "quit",
        title: "Quit",
        accels: &["<Control>q"],
        msg: || AppMsg::Quit,
    },
    WindowAction {
        name: "shortcuts",
        title: "Keyboard Shortcuts",
        accels: &["<Control>question"],
        msg: || AppMsg::ShowShortcuts,
    },
    WindowAction {
        name: "about",
        title: "About ggram",
        accels: &[],
        msg: || AppMsg::ShowAbout,
    },
    WindowAction {
        name: "log-out",
        title: "Log Out",
        accels: &[],
        msg: || AppMsg::LogOut,
    },
    WindowAction {
        name: "search",
        title: "Search Chats",
        accels: &["<Control>f"],
        msg: || AppMsg::Search,
    },
    WindowAction {
        name: "next-chat",
        title: "Next Chat",
        accels: &["<Alt>Down"],
        msg: || AppMsg::SelectChat(SelectDirection::Next),
    },
    WindowAction {
        name: "previous-chat",
        title: "Previous Chat",
        accels: &["<Alt>Up"],
        msg: || AppMsg::SelectChat(SelectDirection::Previous),
    },
    WindowAction {
        name: "close-chat",
        title: "Close Chat",
        accels: &["<Control>w"],
        msg: || AppMsg::CloseChat,
    },
];

pub struct App {
    store: SharedStore,
    auth: Controller<AuthPage>,
    chat_list: Controller<ChatList>,
    chat_view: Controller<ChatView>,
    is_ready: bool,
    /// Quit requested: the next `Closed` ends the app instead of starting a new client.
    is_quitting: bool,
    /// A chat was opened by the user: the narrow layout shows it instead of the list.
    shows_chat: bool,
}

#[derive(Debug)]
pub enum AppMsg {
    Td(Box<Update>),
    OpenChat(i64),
    /// The startup chat: opened without leaving the list on narrow windows.
    RestoreChat(i64),
    /// The first page of the main chat list has loaded.
    ChatsLoaded,
    /// A notification was clicked.
    ShowChat(i64),
    CloseChat,
    /// The window crossed the breakpoint between one and two panes.
    Collapsed(bool),
    SelectChat(SelectDirection),
    Search,
    Toast(String),
    /// The open chat's draft is stored: TDLib can close.
    DraftSaved,
    /// The "Archived Chats" menu item was toggled.
    ShowArchive(bool),
    ShowShortcuts,
    ShowAbout,
    LogOut,
    Quit,
}

#[relm4::component(pub)]
impl Component for App {
    type Init = ();
    type Input = AppMsg;
    type Output = ();
    type CommandOutput = ();

    view! {
        adw::ApplicationWindow {
            set_title: Some("ggram"),
            set_default_size: (1024, 600),
            set_width_request: 360,
            set_height_request: 294,

            #[name = "toasts"]
            adw::ToastOverlay {
                gtk::Stack {
                    set_transition_type: gtk::StackTransitionType::Crossfade,

                    add_named: (model.auth.widget(), Some("auth")),

                    // Not a NavigationSplitView: that one moves both panes into a new
                    // NavigationView on every collapse, and re-rooting a widget tree drops
                    // every label's Pango layout (`gtk_label_root`) and restyles every
                    // node. Here the panes keep their parents: collapsing only turns the
                    // sidebar into a full-width overlay that slides over the chat.
                    #[name = "split_view"]
                    add_named[Some("main")] = &adw::OverlaySplitView {
                        // Fixed width: resizing the window never re-allocates the chat rows.
                        set_min_sidebar_width: SIDEBAR_WIDTH,
                        set_max_sidebar_width: SIDEBAR_WIDTH,
                        // Swiping the list away would only reveal an empty chat pane.
                        set_enable_hide_gesture: false,
                        set_sidebar: Some(model.chat_list.widget()),
                        set_content: Some(model.chat_view.widget()),
                        // Pinned, the list stays up when the window collapses; unpinned,
                        // collapsing shows the open chat. Neither case animates.
                        #[watch]
                        set_pin_sidebar: !model.shows_chat,

                        connect_collapsed_notify[sender] => move |split| {
                            sender.input(AppMsg::Collapsed(split.is_collapsed()));
                        },
                        // Swiped back to the list.
                        connect_show_sidebar_notify[sender] => move |split| {
                            if split.is_collapsed() && split.shows_sidebar() {
                                sender.input(AppMsg::CloseChat);
                            }
                        },
                    },

                    // After the pages, so the names exist when first applied.
                    #[watch]
                    set_visible_child_name: if model.is_ready { "main" } else { "auth" },
                },
            },
        }
    }

    fn init(_: (), root: Self::Root, sender: ComponentSender<Self>) -> ComponentParts<Self> {
        let store = SharedStore::default();
        let auth = AuthPage::builder()
            .launch(())
            .forward(sender.input_sender(), |out| match out {
                AuthOutput::Error(error) => AppMsg::Toast(error),
            });
        let chat_list = ChatList::builder().launch(store.clone()).forward(
            sender.input_sender(),
            |out| match out {
                ChatListOutput::Open(chat_id) => AppMsg::OpenChat(chat_id),
                ChatListOutput::Restore(chat_id) => AppMsg::RestoreChat(chat_id),
                ChatListOutput::Toast(text) => AppMsg::Toast(text),
            },
        );
        let chat_view = ChatView::builder().launch(store.clone()).forward(
            sender.input_sender(),
            |out| match out {
                ChatViewOutput::Toast(text) => AppMsg::Toast(text),
                ChatViewOutput::Back => AppMsg::CloseChat,
                ChatViewOutput::DraftSaved => AppMsg::DraftSaved,
            },
        );

        let mut model = App {
            store,
            auth,
            chat_list,
            chat_view,
            // The benchmark has no login: its synthetic chats show at once.
            is_ready: bench::is_enabled(),
            is_quitting: false,
            shows_chat: false,
        };
        let widgets = view_output!();

        add_breakpoint(&root, &widgets.split_view);
        add_actions(&root, &sender);
        let quit_sender = sender.input_sender().clone();
        root.connect_close_request(move |_| {
            quit_sender.emit(AppMsg::Quit);
            glib::Propagation::Stop
        });
        add_notification_action(&sender);

        if bench::is_enabled() {
            model.start_bench(&root, &sender);
            return ComponentParts { model, widgets };
        }

        let input = sender.input_sender().clone();
        td::spawn_receiver(move |update| input.emit(AppMsg::Td(Box::new(update))));
        td::create_client();

        ComponentParts { model, widgets }
    }

    fn update_with_view(
        &mut self,
        widgets: &mut Self::Widgets,
        msg: AppMsg,
        sender: ComponentSender<Self>,
        root: &Self::Root,
    ) {
        match msg {
            AppMsg::Td(update) => self.route(*update, root, &sender),
            AppMsg::OpenChat(chat_id) => {
                self.open_chat(chat_id);
                self.shows_chat = true;
                if widgets.split_view.is_collapsed() {
                    widgets.split_view.set_show_sidebar(false);
                }
            }
            AppMsg::RestoreChat(chat_id) => self.open_chat(chat_id),
            AppMsg::ChatsLoaded => self.chat_list.emit(ChatListMsg::Loaded),
            AppMsg::ShowChat(chat_id) => {
                root.present();
                self.chat_list.emit(ChatListMsg::Show(chat_id));
            }
            AppMsg::CloseChat => {
                self.chat_view.emit(ChatViewMsg::Close);
                self.chat_list.emit(ChatListMsg::Unselect);
                self.shows_chat = false;
                widgets.split_view.set_show_sidebar(true);
            }
            AppMsg::Collapsed(is_collapsed) => {
                self.chat_view.emit(ChatViewMsg::SetCollapsed(is_collapsed));
            }
            AppMsg::SelectChat(direction) => self.chat_list.emit(ChatListMsg::Select(direction)),
            AppMsg::Search => self.chat_list.emit(ChatListMsg::SetSearching(true)),
            AppMsg::Toast(text) => widgets.toasts.add_toast(adw::Toast::new(&text)),
            AppMsg::DraftSaved => close_client(),
            AppMsg::ShowArchive(is_shown) => {
                self.chat_list.emit(ChatListMsg::ShowArchive(is_shown))
            }
            AppMsg::ShowShortcuts => shortcuts_dialog().present(Some(root)),
            AppMsg::ShowAbout => about_dialog().present(Some(root)),
            AppMsg::LogOut => {
                relm4::spawn(async {
                    let _ = tdlib_rs::functions::log_out(td::client_id()).await;
                });
            }
            AppMsg::Quit => self.quit(),
        }

        self.update_view(widgets, sender);
    }
}

impl App {
    /// Stores the open chat's draft, then closes the TDLib client (`DraftSaved`) and quits
    /// on its `Closed` state. Exiting while the client runs makes TDLib's teardown race the
    /// receive thread (SIGSEGV on exit). The timeout quits anyway if TDLib hangs.
    fn quit(&mut self) {
        if self.is_quitting {
            return;
        }

        self.is_quitting = true;
        self.chat_view.emit(ChatViewMsg::FlushDraft);
        glib::timeout_add_local_once(QUIT_TIMEOUT, || relm4::main_application().quit());
    }

    /// `make bench`: synthetic chats instead of a TDLib client.
    fn start_bench(&mut self, window: &adw::ApplicationWindow, sender: &ComponentSender<Self>) {
        let chat_ids = bench::fill_store(&mut self.store.borrow_mut());
        for &chat_id in &chat_ids {
            self.chat_list.emit(ChatListMsg::Changed(chat_id));
        }
        bench::start(window, sender.input_sender(), &chat_ids);
    }

    fn open_chat(&self, chat_id: i64) {
        self.chat_view.emit(ChatViewMsg::Open(chat_id));
        state::save_last_chat(chat_id);
        relm4::main_application().withdraw_notification(&chat_id.to_string());
    }

    fn route(
        &mut self,
        update: Update,
        window: &adw::ApplicationWindow,
        sender: &ComponentSender<Self>,
    ) {
        match update {
            Update::AuthorizationState(u) => {
                self.set_authorization_state(u.authorization_state, window, sender)
            }
            Update::ConnectionState(u) => self
                .chat_list
                .emit(ChatListMsg::Connection(connection_text(&u.state))),
            Update::NewMessage(ref u) => {
                if !window.is_active() {
                    self.notify(&u.message);
                }
                self.chat_view.emit(ChatViewMsg::Td(Box::new(update)));
            }
            Update::File(u) => media::file_updated(u.file),
            Update::MessageSendSucceeded(_)
            | Update::MessageIsPinned(_)
            | Update::MessageContent(_)
            | Update::MessageEdited(_)
            | Update::DeleteMessages(_) => {
                self.chat_view.emit(ChatViewMsg::Td(Box::new(update)));
            }
            _ => {
                let Some(chat_id) = self.store.borrow_mut().apply(update) else {
                    return;
                };
                self.chat_list.emit(ChatListMsg::Changed(chat_id));
                self.chat_view.emit(ChatViewMsg::ChatChanged(chat_id));
            }
        }
    }

    /// Desktop notification for an incoming message in an unmuted, unarchived chat.
    /// One per chat (the id replaces the previous one); clicking it opens the chat.
    fn notify(&self, message: &Message) {
        let store = self.store.borrow();
        let Some(chat) = store.chats.get(&message.chat_id) else {
            return;
        };
        let is_muted = td::is_muted(chat);

        if message.is_outgoing || is_muted || td::main_list_order(chat) == 0 {
            return;
        }

        let text = td::message_text(&message.content);
        let body = if td::is_group(chat) {
            format!("{}: {text}", store.sender_name(&message.sender_id))
        } else {
            text
        };
        let notification = gio::Notification::new(&store.display_title(chat));
        notification.set_body(Some(&body));
        notification
            .set_default_action_and_target_value("app.open-chat", Some(&chat.id.to_variant()));
        relm4::main_application().send_notification(Some(&chat.id.to_string()), &notification);
    }

    fn set_authorization_state(
        &mut self,
        auth_state: AuthorizationState,
        window: &adw::ApplicationWindow,
        sender: &ComponentSender<Self>,
    ) {
        match auth_state {
            AuthorizationState::Ready => {
                self.is_ready = true;
                self.chat_list
                    .emit(ChatListMsg::Restore(state::last_chat()));
                load_main_chat_list(sender);
            }
            AuthorizationState::Closed if self.is_quitting => {
                relm4::main_application().quit();
            }
            AuthorizationState::Closed => {
                self.is_ready = false;
                *self.store.borrow_mut() = td::Store::default();
                avatars::clear();
                media::clear();
                state::forget_last_chat();
                self.chat_view.emit(ChatViewMsg::Close);
                self.chat_list.emit(ChatListMsg::Clear);
                window.change_action_state("archived", &false.to_variant());
                td::create_client();
            }
            auth_state => self.auth.emit(AuthMsg::State(auth_state)),
        }
    }
}

fn close_client() {
    relm4::spawn(async {
        let _ = tdlib_rs::functions::close(td::client_id()).await;
    });
}

fn load_main_chat_list(sender: &ComponentSender<App>) {
    let sender = sender.clone();
    relm4::spawn(async move {
        let chat_list = Some(tdlib_rs::enums::ChatList::Main);
        let _ = tdlib_rs::functions::load_chats(chat_list, 100, td::client_id()).await;
        sender.input(AppMsg::ChatsLoaded);
    });
}

fn connection_text(state: &ConnectionState) -> Option<&'static str> {
    match state {
        ConnectionState::WaitingForNetwork => Some("Waiting for network…"),
        ConnectionState::ConnectingToProxy => Some("Connecting to proxy…"),
        ConnectionState::Connecting => Some("Connecting…"),
        ConnectionState::Updating => Some("Updating…"),
        ConnectionState::Ready => None,
    }
}

/// Below 600sp the sidebar becomes a full-width overlay: one pane at a time.
fn add_breakpoint(window: &adw::ApplicationWindow, split_view: &adw::OverlaySplitView) {
    let condition = adw::BreakpointCondition::parse("max-width: 600sp").expect("valid breakpoint");
    let breakpoint = adw::Breakpoint::new(condition);
    breakpoint.add_setter(split_view, "collapsed", Some(&true.to_value()));
    breakpoint.add_setter(
        split_view,
        "max-sidebar-width",
        Some(&COLLAPSED_SIDEBAR_MAX_WIDTH.to_value()),
    );
    window.add_breakpoint(breakpoint);
}

fn add_actions(window: &adw::ApplicationWindow, sender: &ComponentSender<App>) {
    let app = relm4::main_application();

    for action in ACTIONS {
        let simple = gtk::gio::SimpleAction::new(action.name, None);
        let input = sender.input_sender().clone();
        let msg = action.msg;
        simple.connect_activate(move |_, _| input.emit(msg()));
        window.add_action(&simple);
        app.set_accels_for_action(&format!("win.{}", action.name), action.accels);
    }

    // "Archived Chats" is a check item in the primary menu, so it keeps a boolean state.
    let archived = gio::SimpleAction::new_stateful("archived", None, &false.to_variant());
    let input = sender.input_sender().clone();
    archived.connect_activate(move |action, _| {
        let is_shown = !action
            .state()
            .and_then(|v| v.get::<bool>())
            .unwrap_or_default();
        action.set_state(&is_shown.to_variant());
        input.emit(AppMsg::ShowArchive(is_shown));
    });
    window.add_action(&archived);

    // Escape goes through a bubble-phase controller so focused entries and popovers handle it first.
    let escape = gtk::Shortcut::new(
        gtk::ShortcutTrigger::parse_string("Escape"),
        Some(gtk::NamedAction::new("win.close-chat")),
    );
    let controller = gtk::ShortcutController::new();
    controller.add_shortcut(escape);
    window.add_controller(controller);
}

/// `app.open-chat(chat_id)`, the default action of message notifications.
fn add_notification_action(sender: &ComponentSender<App>) {
    let action = gio::SimpleAction::new("open-chat", Some(glib::VariantTy::INT64));
    let input = sender.input_sender().clone();
    action.connect_activate(move |_, chat_id| {
        let Some(chat_id) = chat_id.and_then(|v| v.get::<i64>()) else {
            return;
        };
        input.emit(AppMsg::ShowChat(chat_id));
    });
    relm4::main_application().add_action(&action);
}

fn shortcuts_dialog() -> adw::ShortcutsDialog {
    let general = adw::ShortcutsSection::new(Some("General"));
    let chats = adw::ShortcutsSection::new(Some("Chats"));
    let composer = adw::ShortcutsSection::new(Some("Composer"));

    for action in ACTIONS.iter().filter(|a| !a.accels.is_empty()) {
        let section = if matches!(action.name, "quit" | "shortcuts") {
            &general
        } else {
            &chats
        };
        section.add(adw::ShortcutsItem::new(
            action.title,
            &action.accels.join(" "),
        ));
    }
    chats.add(adw::ShortcutsItem::new("Back", "Escape"));
    composer.add(adw::ShortcutsItem::new("Send Message", "Return"));
    composer.add(adw::ShortcutsItem::new("New Line", "<Shift>Return"));

    let dialog = adw::ShortcutsDialog::new();
    dialog.add(general);
    dialog.add(chats);
    dialog.add(composer);
    dialog
}

fn about_dialog() -> adw::AboutDialog {
    adw::AboutDialog::builder()
        .application_name("ggram")
        .application_icon("chat-message-new-symbolic")
        .version(env!("CARGO_PKG_VERSION"))
        .comments("A native GNOME Telegram client proof of concept, inspired by Unigram")
        .build()
}
