mod last_chat;
mod notifications;
mod router;
mod session;
mod sidebar_resize;

use gettextrs::gettext;
use relm4::adw::prelude::*;
use relm4::gtk::{gio, glib};
use relm4::{
    Component, ComponentController, ComponentParts, ComponentSender, Controller, adw, gtk,
};
use tdlib_rs::enums::{AuthorizationState, Update};

use crate::bench;
use crate::features::auth::{AuthMsg, AuthOutput, AuthPage};
use crate::features::chat::{ChatPage, ChatPageMsg, ChatPageOutput};
use crate::features::new_group::{NewGroup, NewGroupMsg, NewGroupOutput};
use crate::features::profile;
use crate::features::settings::{self, Settings, SettingsMsg, SettingsOutput};
use crate::features::sidebar::{Page, SelectDirection, Sidebar, SidebarMsg, SidebarOutput};
use crate::libs::tdlib::{fire, run};
use crate::libs::{recorder, tdlib};
use crate::modules::preferences;
use crate::modules::store::SharedStore;

const COLLAPSED_SIDEBAR_MIN_WIDTH: f64 = 0.0;
const COLLAPSED_SIDEBAR_MAX_WIDTH: f64 = 10_000.0;
const QUIT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(3);
/// How long a deleted message can be brought back with Undo.
const DELETE_UNDO_SECONDS: u32 = 5;

struct WindowAction {
    name: &'static str,
    title: fn() -> String,
    accels: &'static [&'static str],
    msg: fn() -> AppMsg,
}

const ACTIONS: &[WindowAction] = &[
    WindowAction {
        name: "quit",
        title: || gettext("Quit"),
        accels: &["<Control>q"],
        msg: || AppMsg::Quit,
    },
    WindowAction {
        name: "shortcuts",
        title: || gettext("Keyboard Shortcuts"),
        accels: &["<Control>question"],
        msg: || AppMsg::ShowShortcuts,
    },
    WindowAction {
        name: "about",
        title: || gettext("About ggram"),
        accels: &[],
        msg: || AppMsg::ShowAbout,
    },
    WindowAction {
        name: "log-out",
        title: || gettext("Log Out"),
        accels: &[],
        msg: || AppMsg::LogOut,
    },
    WindowAction {
        name: "search",
        title: || gettext("Search Chats"),
        accels: &["<Control>f"],
        msg: || AppMsg::Search,
    },
    WindowAction {
        name: "toggle-sidebar",
        title: || gettext("Toggle Chat List"),
        accels: &["F9"],
        msg: || AppMsg::ToggleSidebar,
    },
    WindowAction {
        name: "next-chat",
        title: || gettext("Next Chat"),
        accels: &["<Alt>Down"],
        msg: || AppMsg::SelectChat(SelectDirection::Next),
    },
    WindowAction {
        name: "previous-chat",
        title: || gettext("Previous Chat"),
        accels: &["<Alt>Up"],
        msg: || AppMsg::SelectChat(SelectDirection::Previous),
    },
    WindowAction {
        name: "new-group",
        title: || gettext("New Group"),
        accels: &[],
        msg: || AppMsg::NewGroup,
    },
    WindowAction {
        name: "close-chat",
        title: || gettext("Close Chat"),
        accels: &["<Control>w"],
        msg: || AppMsg::CloseChat,
    },
];

pub struct App {
    store: SharedStore,
    auth: Controller<AuthPage>,
    sidebar: Controller<Sidebar>,
    chat_page: Controller<ChatPage>,
    settings: Controller<Settings>,
    new_group: Controller<NewGroup>,
    is_ready: bool,
    /// Quit requested: the next `Closed` ends the app instead of starting a new client.
    is_quitting: bool,
    /// A chat was opened by the user: the narrow layout shows it instead of the list.
    shows_chat: bool,
    /// Settings fill the content pane; a collapsed window then hides the list.
    shows_settings: bool,
    /// The user hid the chat list in a window with room for it.
    is_sidebar_hidden: bool,
    /// The sidebar's page; the content pane shows Settings or the Contacts empty state for theirs.
    page: Page,
    /// The chat behind Settings and Contacts; picking Chats brings it back.
    open_chat: Option<i64>,
    /// The Undo toast of a deleted message, while it is shown.
    delete_toast: Option<adw::Toast>,
}

#[derive(Debug)]
pub enum AppMsg {
    Td(Box<Update>),
    OpenChat(i64),
    /// A message found by a global search: its chat opens and jumps to the message.
    OpenMessage {
        chat_id: i64,
        message_id: i64,
    },
    /// The startup chat: opened without leaving the list on narrow windows.
    RestoreChat(i64),
    ChatsLoaded,
    ShowChat(i64),
    CloseChat,
    Collapsed(bool),
    Page(Page),
    SettingsBack,
    SelectChat(SelectDirection),
    Search,
    ToggleSidebar,
    Toast(String),
    DeletePending(i64),
    /// The open chat's draft is stored: TDLib can close.
    DraftSaved,
    ShowArchive(bool),
    NewGroup,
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
                        // Swiping the list away would only reveal an empty chat pane.
                        set_enable_hide_gesture: false,
                        set_sidebar: Some(model.sidebar.widget()),
                        #[wrap(Some)]
                        #[name = "content_overlay"]
                        set_content = &gtk::Overlay {
                            #[wrap(Some)]
                            set_child = &gtk::Stack {
                            set_hhomogeneous: false,
                            set_vhomogeneous: false,
                            set_transition_type: gtk::StackTransitionType::None,

                            add_named: (model.chat_page.widget(), Some("chat")),
                            add_named: (model.settings.widget(), Some("settings")),
                            add_named[Some("contacts")] = &adw::StatusPage {
                                add_css_class: "status-icon-circle",
                                set_icon_name: Some("ggram-contacts-symbolic"),
                                set_title: &gettext("Choose a Contact"),
                                set_description: Some(&gettext("Pick a contact to start a chat")),
                            },

                            #[watch]
                            set_visible_child_name: model.content_name(),
                            },
                        },
                        // Pinned, the list stays up when the window collapses; unpinned,
                        // collapsing shows the open chat. Neither case animates.
                        #[watch]
                        set_pin_sidebar: !(model.shows_chat || model.shows_settings),

                        connect_collapsed_notify[sender] => move |split| {
                            sender.input(AppMsg::Collapsed(split.is_collapsed()));
                        },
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
        recorder::remove_stale_recordings();
        let store = SharedStore::default();
        let auth = AuthPage::builder()
            .launch(())
            .forward(sender.input_sender(), |out| match out {
                AuthOutput::Toast(error) => AppMsg::Toast(error),
            });
        let sidebar = Sidebar::builder().launch(store.clone()).forward(
            sender.input_sender(),
            |out| match out {
                SidebarOutput::Open(chat_id) => AppMsg::OpenChat(chat_id),
                SidebarOutput::OpenMessage {
                    chat_id,
                    message_id,
                } => AppMsg::OpenMessage {
                    chat_id,
                    message_id,
                },
                SidebarOutput::Restore(chat_id) => AppMsg::RestoreChat(chat_id),
                SidebarOutput::NewGroup => AppMsg::NewGroup,
                SidebarOutput::Page(page) => AppMsg::Page(page),
                SidebarOutput::Toast(text) => AppMsg::Toast(text),
            },
        );
        let new_group =
            NewGroup::builder()
                .launch(store.clone())
                .forward(sender.input_sender(), |output| match output {
                    NewGroupOutput::Created(chat_id) => AppMsg::ShowChat(chat_id),
                    NewGroupOutput::Toast(text) => AppMsg::Toast(text),
                });
        let chat_page = ChatPage::builder().launch(store.clone()).forward(
            sender.input_sender(),
            |out| match out {
                ChatPageOutput::Toast(text) => AppMsg::Toast(text),
                ChatPageOutput::DeletePending(message_id) => AppMsg::DeletePending(message_id),
                ChatPageOutput::Back => AppMsg::CloseChat,
                ChatPageOutput::DraftSaved => AppMsg::DraftSaved,
            },
        );

        let settings = Settings::builder().launch(store.clone()).forward(
            sender.input_sender(),
            |out| match out {
                SettingsOutput::Back => AppMsg::SettingsBack,
                SettingsOutput::Toast(text) => AppMsg::Toast(text),
            },
        );

        let model = App {
            store,
            auth,
            sidebar,
            chat_page,
            settings,
            new_group,
            // The benchmark has no login: its synthetic chats show at once.
            is_ready: bench::is_enabled(),
            is_quitting: false,
            shows_chat: false,
            shows_settings: false,
            is_sidebar_hidden: false,
            page: Page::Chats,
            open_chat: None,
            delete_toast: None,
        };
        let widgets = view_output!();

        settings::apply_appearance(&preferences::load());
        track_dark_style(&root);
        // The design shows a single close button: no minimize or maximize.
        if let Some(settings) = gtk::Settings::default() {
            settings.set_gtk_decoration_layout(Some(":close"));
        }
        // The last matching breakpoint wins: the narrow one goes after the profile's.
        let panel_breakpoint = profile::add_breakpoint(&root, model.chat_page.widget());
        let sidebar_breakpoint =
            add_breakpoint(&root, &widgets.split_view, model.chat_page.widget());
        sidebar_resize::install(
            &widgets.split_view,
            &widgets.content_overlay,
            sidebar_breakpoint,
            panel_breakpoint,
        );
        add_actions(&root, &sender);
        let quit_sender = sender.input_sender().clone();
        root.connect_close_request(move |_| {
            quit_sender.emit(AppMsg::Quit);
            glib::Propagation::Stop
        });
        notifications::add_notification_action(&sender);

        #[cfg(feature = "bench")]
        if bench::is_enabled() {
            model.start_bench(&root, &sender);
            return ComponentParts { model, widgets };
        }

        let input = sender.input_sender().clone();
        tdlib::spawn_receiver(move |update| input.emit(AppMsg::Td(Box::new(update))));
        tdlib::create_client();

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
            AppMsg::OpenChat(chat_id) => self.show_chat(chat_id, &widgets.split_view),
            AppMsg::OpenMessage {
                chat_id,
                message_id,
            } => {
                self.show_chat(chat_id, &widgets.split_view);
                self.chat_page.emit(ChatPageMsg::JumpTo(message_id));
            }
            AppMsg::RestoreChat(chat_id) => self.open_chat(chat_id),
            AppMsg::ChatsLoaded => self.sidebar.emit(SidebarMsg::Loaded),
            AppMsg::ShowChat(chat_id) => {
                root.present();
                self.sidebar.emit(SidebarMsg::Show(chat_id));
            }
            AppMsg::CloseChat => {
                self.dismiss_delete_toast();
                self.chat_page.emit(ChatPageMsg::Close);
                self.sidebar.emit(SidebarMsg::Unselect);
                self.shows_chat = false;
                self.open_chat = None;
                self.is_sidebar_hidden = false;
                widgets.split_view.set_show_sidebar(true);
            }
            AppMsg::Page(page) => {
                self.page = page;
                self.shows_settings = page == Page::Settings;
                match page {
                    Page::Settings => {
                        self.settings.emit(SettingsMsg::Load);
                        if widgets.split_view.is_collapsed() {
                            widgets.split_view.set_show_sidebar(false);
                        }
                    }
                    Page::Chats => {
                        if let Some(chat_id) = self.open_chat
                            && !widgets.split_view.is_collapsed()
                        {
                            self.sidebar.emit(SidebarMsg::Show(chat_id));
                        }
                    }
                    Page::Contacts | Page::Calls => {}
                }
            }
            AppMsg::SettingsBack => {
                self.shows_settings = false;
                self.is_sidebar_hidden = false;
                widgets.split_view.set_show_sidebar(true);
                self.sidebar.emit(SidebarMsg::ShowPage(Page::Chats));
            }
            AppMsg::ToggleSidebar => {
                let split_view = &widgets.split_view;
                // One pane already shows either the list or the chat; Contacts needs its list.
                if !split_view.is_collapsed() && self.page != Page::Contacts {
                    self.is_sidebar_hidden = !self.is_sidebar_hidden;
                    split_view.set_show_sidebar(!self.is_sidebar_hidden);
                }
            }
            AppMsg::Collapsed(is_collapsed) => {
                // The split view shows the list again when the window grows back.
                let shows_content = self.shows_chat || self.shows_settings;
                widgets.split_view.set_show_sidebar(if is_collapsed {
                    !shows_content
                } else {
                    !self.is_sidebar_hidden
                });
                self.chat_page.emit(ChatPageMsg::SetCollapsed(is_collapsed));
                self.settings.emit(SettingsMsg::SetCollapsed(is_collapsed));
                self.sidebar.emit(SidebarMsg::Collapsed(is_collapsed));
            }
            AppMsg::SelectChat(direction) => self.sidebar.emit(SidebarMsg::Select(direction)),
            AppMsg::Search => {
                self.reveal_sidebar(&widgets.split_view);
                self.sidebar.emit(SidebarMsg::FocusSearch);
            }
            AppMsg::Toast(text) => widgets
                .toasts
                .add_toast(adw::Toast::builder().title(&text).use_markup(false).build()),
            AppMsg::DeletePending(message_id) => {
                self.show_delete_toast(message_id, &widgets.toasts);
            }
            AppMsg::DraftSaved => close_client(),
            AppMsg::ShowArchive(is_shown) => self.sidebar.emit(SidebarMsg::ShowArchive(is_shown)),
            AppMsg::NewGroup => {
                self.new_group.emit(NewGroupMsg::Open);
                self.new_group.widget().present(Some(root));
            }
            AppMsg::ShowShortcuts => shortcuts_dialog().present(Some(root)),
            AppMsg::ShowAbout => about_dialog().present(Some(root)),
            AppMsg::LogOut => {
                fire(tdlib_rs::functions::log_out(tdlib::client_id()));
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
        self.chat_page.emit(ChatPageMsg::FlushDraft);
        glib::timeout_add_local_once(QUIT_TIMEOUT, || relm4::main_application().quit());
    }

    #[cfg(feature = "bench")]
    fn start_bench(&self, window: &adw::ApplicationWindow, sender: &ComponentSender<Self>) {
        let chat_ids = bench::fill_store(&mut self.store.borrow_mut());
        for &chat_id in &chat_ids {
            self.sidebar.emit(SidebarMsg::Changed(chat_id));
        }
        self.sidebar.emit(SidebarMsg::FoldersChanged);
        if std::env::var("GGRAM_BENCH").as_deref() == Ok("shots") {
            bench::shots::start(window, sender.input_sender(), &chat_ids);
        } else {
            bench::start(window, sender.input_sender(), &chat_ids);
        }
    }

    fn reveal_sidebar(&mut self, split_view: &adw::OverlaySplitView) {
        if self.is_sidebar_hidden && !split_view.is_collapsed() {
            self.is_sidebar_hidden = false;
            split_view.set_show_sidebar(true);
        }
    }

    /// The narrow layout shows the chat instead of the list.
    fn show_chat(&mut self, chat_id: i64, split_view: &adw::OverlaySplitView) {
        self.open_chat(chat_id);
        self.shows_chat = true;
        self.shows_settings = false;
        self.page = Page::Chats;
        self.sidebar.emit(SidebarMsg::Show(chat_id));
        if split_view.is_collapsed() {
            split_view.set_show_sidebar(false);
        }
    }

    /// A chat switch deletes a pending message (`ChatPage::close`), so its Undo toast goes too.
    fn open_chat(&mut self, chat_id: i64) {
        self.open_chat = Some(chat_id);
        self.dismiss_delete_toast();
        self.chat_page.emit(ChatPageMsg::Open(chat_id));
        last_chat::save(chat_id);
        relm4::main_application().withdraw_notification(&chat_id.to_string());
    }

    fn content_name(&self) -> &'static str {
        match self.page {
            Page::Settings => "settings",
            Page::Contacts => "contacts",
            Page::Chats | Page::Calls => "chat",
        }
    }

    fn show_delete_toast(&mut self, message_id: i64, toasts: &adw::ToastOverlay) {
        let toast = adw::Toast::builder()
            .title(gettext("Message deleted"))
            .button_label(gettext("Undo"))
            .timeout(DELETE_UNDO_SECONDS)
            .build();
        let undo_sender = self.chat_page.sender().clone();
        let finish_sender = undo_sender.clone();
        toast.connect_button_clicked(move |toast| {
            undo_sender.emit(ChatPageMsg::UndoDelete(message_id));
            toast.dismiss();
        });
        toast.connect_dismissed(move |_| {
            finish_sender.emit(ChatPageMsg::FinishDelete(message_id));
        });

        toasts.add_toast(toast.clone());
        self.delete_toast = Some(toast);
    }

    fn dismiss_delete_toast(&mut self) {
        if let Some(toast) = self.delete_toast.take() {
            toast.dismiss();
        }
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
                self.sidebar.emit(SidebarMsg::Restore(last_chat::load()));
                load_main_chat_list(sender);
            }
            AuthorizationState::Closed if self.is_quitting => {
                relm4::main_application().quit();
            }
            AuthorizationState::Closed => self.reset_session(window),
            auth_state => self.auth.emit(AuthMsg::State(auth_state)),
        }
    }
}

fn close_client() {
    fire(tdlib_rs::functions::close(tdlib::client_id()));
}

fn load_main_chat_list(sender: &ComponentSender<App>) {
    let sender = sender.clone();
    relm4::spawn(async move {
        let chat_list = Some(tdlib_rs::enums::ChatList::Main);
        run(tdlib_rs::functions::load_chats(
            chat_list,
            100,
            tdlib::client_id(),
        ))
        .await;
        sender.input(AppMsg::ChatsLoaded);
    });
}

fn add_breakpoint(
    window: &adw::ApplicationWindow,
    split_view: &adw::OverlaySplitView,
    profile_panel: &adw::OverlaySplitView,
) -> adw::Breakpoint {
    let breakpoint = adw::Breakpoint::new(sidebar_resize::collapse_condition(
        preferences::SIDEBAR_WIDTH,
    ));
    breakpoint.add_setter(split_view, "collapsed", Some(&true.to_value()));
    breakpoint.add_setter(
        split_view,
        "min-sidebar-width",
        Some(&COLLAPSED_SIDEBAR_MIN_WIDTH.to_value()),
    );
    breakpoint.add_setter(
        split_view,
        "max-sidebar-width",
        Some(&COLLAPSED_SIDEBAR_MAX_WIDTH.to_value()),
    );
    // The collapsed sidebar is an overlay as wide as the window.
    breakpoint.add_setter(
        split_view,
        "sidebar-width-fraction",
        Some(&1.0_f64.to_value()),
    );
    profile::collapse_in(&breakpoint, profile_panel);
    window.add_breakpoint(breakpoint.clone());
    breakpoint
}

/// CSS `prefers-color-scheme` follows the desktop, not a theme forced in Settings, so dark
/// styles hang off a `dark` class kept in sync with `adw::StyleManager`.
fn track_dark_style(window: &adw::ApplicationWindow) {
    let manager = adw::StyleManager::default();
    let sync = |window: &adw::ApplicationWindow, is_dark: bool| {
        if is_dark {
            window.add_css_class("dark");
        } else {
            window.remove_css_class("dark");
        }
    };
    sync(window, manager.is_dark());
    let window = window.clone();
    manager.connect_dark_notify(move |manager| sync(&window, manager.is_dark()));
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

fn shortcuts_dialog() -> adw::ShortcutsDialog {
    let general = adw::ShortcutsSection::new(Some(&gettext("General")));
    let chats = adw::ShortcutsSection::new(Some(&gettext("Chats")));
    let composer = adw::ShortcutsSection::new(Some(&gettext("Composer")));

    for action in ACTIONS.iter().filter(|a| !a.accels.is_empty()) {
        let section = if matches!(action.name, "quit" | "shortcuts") {
            &general
        } else {
            &chats
        };
        section.add(adw::ShortcutsItem::new(
            &(action.title)(),
            &action.accels.join(" "),
        ));
    }
    chats.add(adw::ShortcutsItem::new(&gettext("Back"), "Escape"));
    composer.add(adw::ShortcutsItem::new(&gettext("Send Message"), "Return"));
    composer.add(adw::ShortcutsItem::new(
        &gettext("New Line"),
        "<Shift>Return",
    ));

    let dialog = adw::ShortcutsDialog::new();
    dialog.add(general);
    dialog.add(chats);
    dialog.add(composer);
    dialog
}

fn about_dialog() -> adw::AboutDialog {
    adw::AboutDialog::builder()
        .application_name("ggram")
        .application_icon("ggram-chats-symbolic")
        .version(env!("CARGO_PKG_VERSION"))
        .comments(gettext(
            "A native GNOME Telegram client proof of concept, inspired by Unigram",
        ))
        .license_type(gtk::License::Gpl30)
        .copyright("© 2026 ggram contributors")
        .build()
}
