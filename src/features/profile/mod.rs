mod shared_media;

use gettextrs::gettext;
use relm4::adw::prelude::*;
use relm4::gtk::gdk;
use relm4::{
    Component, ComponentController, ComponentParts, ComponentSender, Controller, RelmWidgetExt,
    adw, gtk,
};

use crate::components::avatar;
use crate::components::chat_tile::avatar_text;
use crate::features::chat_info::rows;
use crate::libs::tdlib::fire;
use crate::modules::chats;
use crate::modules::preferences;
use crate::modules::store::{self, SharedStore};
use shared_media::{SharedMedia, SharedMediaMsg, SharedMediaOutput};

/// The side panel's width; fixed, so the chat pane's width only changes with the window.
pub const PANEL_WIDTH: f64 = 360.0;

/// With less room than this beside the chat list, the panel overlays the chat, and the header button opens the
/// chat info dialog instead: the chat pane would be narrower than its minimum otherwise.
const COLLAPSE_CONTENT_WIDTH: i32 = 720;

pub struct Profile {
    store: SharedStore,
    chat_id: Option<i64>,
    title: String,
    subtitle: String,
    avatar: Option<gdk::Texture>,
    is_muted: bool,
    shared: Controller<SharedMedia>,
}

#[derive(Debug)]
pub enum ProfileMsg {
    Open(i64),
    Close,
    /// Title, status, mute or photo of the chat changed in the store.
    ChatChanged,
    ToggleMute,
    Message,
    Search,
    Hide,
    Toast(String),
}

#[derive(Debug)]
pub enum ProfileOutput {
    Message,
    Search,
    Hide,
    Toast(String),
}

#[relm4::component(pub)]
impl Component for Profile {
    type Init = SharedStore;
    type Input = ProfileMsg;
    type Output = ProfileOutput;
    type CommandOutput = ();

    view! {
        adw::ToolbarView {
            add_top_bar = &adw::HeaderBar {
                pack_start = &gtk::Button {
                    set_icon_name: "ggram-close-symbolic",
                    set_tooltip_text: Some(&gettext("Close Profile")),
                    update_property: &[gtk::accessible::Property::Label(&gettext("Close Profile"))],
                    connect_clicked => ProfileMsg::Hide,
                },

                #[wrap(Some)]
                set_title_widget = &gtk::Label {
                    add_css_class: "heading",
                    set_label: &gettext("Profile"),
                },
            },

            #[wrap(Some)]
            #[name = "toasts"]
            set_content = &adw::ToastOverlay {
                #[wrap(Some)]
                set_child = &gtk::Box {
                    set_orientation: gtk::Orientation::Vertical,

                    gtk::ScrolledWindow {
                        set_hscrollbar_policy: gtk::PolicyType::Never,
                        set_propagate_natural_height: true,
                        set_max_content_height: 360,

                        #[wrap(Some)]
                        set_child = &gtk::Box {
                            set_orientation: gtk::Orientation::Vertical,
                            set_spacing: 12,
                            set_margin_all: 16,

                            adw::Avatar {
                                set_size: 96,
                                set_show_initials: true,
                                set_halign: gtk::Align::Center,
                                #[watch]
                                set_text: Some(&avatar_text(&model.title)),
                                #[watch]
                                set_custom_image: model.avatar.as_ref(),
                            },

                            gtk::Label {
                                add_css_class: "title-2",
                                set_wrap: true,
                                set_justify: gtk::Justification::Center,
                                #[watch]
                                set_label: &model.title,
                            },

                            gtk::Label {
                                add_css_class: "dim-label",
                                #[watch]
                                set_label: &model.subtitle,
                            },

                            gtk::Box {
                                set_spacing: 8,
                                set_homogeneous: true,
                                set_margin_top: 4,

                                gtk::Button {
                                    connect_clicked => ProfileMsg::Message,

                                    #[wrap(Some)]
                                    set_child = &adw::ButtonContent {
                                        // Long translations ellipsize instead of widening the fixed panel.
                                        set_can_shrink: true,
                                        set_icon_name: "ggram-compose-symbolic",
                                        set_label: &gettext("Message"),
                                    },
                                },

                                gtk::Button {
                                    connect_clicked => ProfileMsg::ToggleMute,

                                    #[wrap(Some)]
                                    set_child = &adw::ButtonContent {
                                        set_can_shrink: true,
                                        #[watch]
                                        set_icon_name: model.mute_icon(),
                                        #[watch]
                                        set_label: &model.mute_label(),
                                    },
                                },

                                gtk::Button {
                                    connect_clicked => ProfileMsg::Search,

                                    #[wrap(Some)]
                                    set_child = &adw::ButtonContent {
                                        set_can_shrink: true,
                                        set_icon_name: "ggram-search-symbolic",
                                        set_label: &gettext("Search"),
                                    },
                                },
                            },

                            #[local_ref]
                            info -> gtk::Box {
                                set_orientation: gtk::Orientation::Vertical,
                                set_spacing: 12,
                            },
                        },
                    },

                    append: model.shared.widget(),
                },
            },
        }
    }

    fn init(
        store: SharedStore,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let shared = SharedMedia::builder()
            .launch(())
            .forward(sender.input_sender(), |output| match output {
                SharedMediaOutput::Toast(text) => ProfileMsg::Toast(text),
            });
        let info = gtk::Box::new(gtk::Orientation::Vertical, 12);

        let model = Profile {
            store,
            chat_id: None,
            title: String::new(),
            subtitle: String::new(),
            avatar: None,
            is_muted: false,
            shared,
        };
        let widgets = view_output!();

        ComponentParts { model, widgets }
    }

    fn update_with_view(
        &mut self,
        widgets: &mut Self::Widgets,
        msg: ProfileMsg,
        sender: ComponentSender<Self>,
        _root: &Self::Root,
    ) {
        match msg {
            ProfileMsg::Open(chat_id) => {
                self.chat_id = Some(chat_id);
                self.refresh(&sender);
                self.show_details(&widgets.info, &widgets.toasts);
                self.shared.emit(SharedMediaMsg::Open(chat_id));
            }
            ProfileMsg::Close => {
                self.chat_id = None;
                self.title.clear();
                self.subtitle.clear();
                self.avatar = None;
                self.shared.emit(SharedMediaMsg::Close);
                clear_box(&widgets.info);
            }
            ProfileMsg::ChatChanged => self.refresh(&sender),
            ProfileMsg::ToggleMute => self.toggle_mute(),
            ProfileMsg::Message => {
                let _ = sender.output(ProfileOutput::Message);
            }
            ProfileMsg::Search => {
                let _ = sender.output(ProfileOutput::Search);
            }
            ProfileMsg::Hide => {
                let _ = sender.output(ProfileOutput::Hide);
            }
            ProfileMsg::Toast(text) => {
                let _ = sender.output(ProfileOutput::Toast(text));
            }
        }

        self.update_view(widgets, sender);
    }
}

impl Profile {
    fn refresh(&mut self, sender: &ComponentSender<Self>) {
        let store = self.store.borrow();
        let Some(chat) = self.chat_id.and_then(|id| store.chats.get(&id)) else {
            return;
        };

        self.title = store.display_title(chat);
        self.subtitle = store.chat_subtitle(chat);
        self.is_muted = store::is_muted(chat);
        let sender = sender.clone();
        self.avatar = store::chat_photo(chat)
            .and_then(|file| avatar::get(file, move || sender.input(ProfileMsg::ChatChanged)));
    }

    /// The username and phone of a private chat, then the bio or description; rebuilt on open.
    fn show_details(&self, info: &gtk::Box, toasts: &adw::ToastOverlay) {
        clear_box(info);
        let store = self.store.borrow();
        let Some(chat) = self.chat_id.and_then(|id| store.chats.get(&id)) else {
            return;
        };

        let group = adw::PreferencesGroup::new();
        for (label, value) in store.profile_details(chat) {
            group.add(&rows::detail_row(label, &value, toasts));
        }
        rows::add_about(&group, chat, toasts);
        info.append(&group);
    }

    fn toggle_mute(&self) {
        let store = self.store.borrow();
        let Some(chat) = self.chat_id.and_then(|id| store.chats.get(&id)) else {
            return;
        };

        fire(chats::set_muted(
            chat.id,
            chat.notification_settings.clone(),
            !store::is_muted(chat),
        ));
    }

    fn mute_label(&self) -> String {
        if self.is_muted {
            gettext("Unmute")
        } else {
            gettext("Mute")
        }
    }

    fn mute_icon(&self) -> &'static str {
        if self.is_muted {
            "audio-volume-high-symbolic"
        } else {
            "ggram-muted-symbolic"
        }
    }
}

fn clear_box(container: &gtk::Box) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }
}

/// Adds the panel's breakpoint: below it the panel is collapsed and the dialog takes over.
pub fn add_breakpoint(
    window: &adw::ApplicationWindow,
    panel: &adw::OverlaySplitView,
) -> adw::Breakpoint {
    let breakpoint = adw::Breakpoint::new(collapse_condition(preferences::SIDEBAR_WIDTH));
    collapse_in(&breakpoint, panel);
    window.add_breakpoint(breakpoint.clone());
    breakpoint
}

/// The panel needs the same room beside a chat list of any width.
pub fn collapse_condition(sidebar_width: i32) -> adw::BreakpointCondition {
    adw::BreakpointCondition::new_length(
        adw::BreakpointConditionLengthType::MaxWidth,
        f64::from(sidebar_width + COLLAPSE_CONTENT_WIDTH),
        adw::LengthUnit::Sp,
    )
}

/// Only one breakpoint applies at a time: every narrower window breakpoint must collapse
/// the panel too, or its hidden 360 px adds to the window's minimum width. A collapsed
/// split view still holds its content to the sidebar's minimum width, so that drops to 0.
pub fn collapse_in(breakpoint: &adw::Breakpoint, panel: &adw::OverlaySplitView) {
    breakpoint.add_setter(panel, "collapsed", Some(&true.to_value()));
    breakpoint.add_setter(panel, "min-sidebar-width", Some(&0.0_f64.to_value()));
}
