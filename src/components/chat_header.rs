use gettextrs::gettext;
use relm4::adw::prelude::*;
use relm4::gtk::{gdk, gio};
use relm4::{Component, ComponentParts, ComponentSender, adw, gtk};

use crate::components::avatar;
use crate::components::chat_tile::avatar_text;
use crate::components::widgets::{animations_enabled, drag_moves_window};
use crate::features::chat_info;
use crate::modules::store;
use crate::modules::store::SharedStore;

pub struct Header {
    store: SharedStore,
    chat_id: Option<i64>,
    title: String,
    subtitle: String,
    /// The subtitle is a typing status: it ends with the animated dots.
    is_typing: bool,
    /// Typing or online: the status is in the accent colour, as in the design.
    is_accented: bool,
    avatar: Option<gdk::Texture>,
    /// The window shows one pane at a time: the header gets a back button.
    is_collapsed: bool,
    is_searching: bool,
    /// The selection bar replaces the header.
    is_selecting: bool,
}

#[derive(Debug)]
pub enum HeaderMsg {
    Open(i64),
    Close,
    /// Title, status, typing or photo of the chat changed in the store.
    ChatChanged,
    SetCollapsed(bool),
    SetSearching(bool),
    SetSelecting(bool),
    /// Opens the chat info dialog (narrow windows).
    ShowProfile,
    Profile,
    Back,
    SearchToggled(bool),
}

#[derive(Debug)]
pub enum HeaderOutput {
    Back,
    /// The profile button: the page shows its side panel or the dialog.
    Profile,
    SearchToggled(bool),
}

#[relm4::component(pub)]
impl Component for Header {
    type Init = SharedStore;
    type Input = HeaderMsg;
    type Output = HeaderOutput;
    type CommandOutput = ();

    view! {
        // Chat identity sits at the start, left-aligned, like other messengers.
        adw::HeaderBar {
            set_show_title: false,
            #[watch]
            set_visible: !model.is_selecting,

            pack_start = &gtk::Button {
                set_icon_name: "ggram-back-symbolic",
                set_tooltip_text: Some(&gettext("Back")),
                update_property: &[gtk::accessible::Property::Label(&gettext("Back"))],
                #[watch]
                set_visible: model.is_collapsed,
                connect_clicked => HeaderMsg::Back,
            },

            #[name = "profile_button"]
            pack_start = &gtk::Button {
                add_css_class: "flat",
                add_css_class: "chat-info",
                set_tooltip_text: Some(&gettext("Chat Info")),
                update_property: &[gtk::accessible::Property::Label(&gettext("Chat Info"))],
                #[watch]
                set_visible: model.chat_id.is_some(),
                connect_clicked => HeaderMsg::Profile,

                gtk::Box {
                    set_spacing: 6,

                    adw::Avatar {
                        set_size: 34,
                        set_show_initials: true,
                        #[watch]
                        set_text: Some(&avatar_text(&model.title)),
                        #[watch]
                        set_custom_image: model.avatar.as_ref(),
                    },

                    gtk::Box {
                        set_orientation: gtk::Orientation::Vertical,
                        set_valign: gtk::Align::Center,
                        set_margin_start: 4,

                        // Header bars ignore hexpand, so the title asks for more width than there
                        // is: the button then fills the bar, and all of it opens the profile.
                        gtk::Inscription {
                            add_css_class: "heading",
                            add_css_class: "chat-title",
                            set_xalign: 0.0,
                            set_nat_chars: 1000,
                            set_text_overflow: gtk::InscriptionOverflow::EllipsizeEnd,
                            #[watch]
                            set_text: Some(&model.title),
                        },

                        gtk::Box {
                            set_spacing: 4,

                            gtk::Label {
                                #[watch]
                                set_css_classes: model.status_classes(),
                                set_xalign: 0.0,
                                set_ellipsize: gtk::pango::EllipsizeMode::End,
                                #[watch]
                                set_label: &model.subtitle,
                            },

                            gtk::Box {
                                set_spacing: 4,
                                set_valign: gtk::Align::Center,
                                #[watch]
                                set_css_classes: model.typing_dots_classes(),
                                #[watch]
                                set_visible: model.is_typing,

                                gtk::Box {
                                    add_css_class: "typing-dot",
                                },
                                gtk::Box {
                                    add_css_class: "typing-dot",
                                    add_css_class: "typing-dot-2",
                                },
                                gtk::Box {
                                    add_css_class: "typing-dot",
                                    add_css_class: "typing-dot-3",
                                },
                            },
                        },
                    },
                },
            },

            pack_end = &gtk::MenuButton {
                set_icon_name: "ggram-more-symbolic",
                set_tooltip_text: Some(&gettext("Chat Menu")),
                update_property: &[gtk::accessible::Property::Label(&gettext("Chat Menu"))],
                #[watch]
                set_visible: model.chat_id.is_some(),
                set_menu_model: Some(&chat_menu()),
            },

            pack_end = &gtk::ToggleButton {
                set_icon_name: "ggram-search-symbolic",
                set_tooltip_text: Some(&gettext("Search in Chat")),
                update_property: &[gtk::accessible::Property::Label(&gettext("Search in Chat"))],
                #[watch]
                set_visible: model.chat_id.is_some(),
                #[watch]
                set_active: model.is_searching,
                connect_toggled[sender] => move |button| {
                    sender.input(HeaderMsg::SearchToggled(button.is_active()));
                },
            },
        }
    }

    fn init(
        store: SharedStore,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let model = Header {
            store,
            chat_id: None,
            title: String::new(),
            subtitle: String::new(),
            is_typing: false,
            is_accented: false,
            avatar: None,
            is_collapsed: false,
            is_searching: false,
            is_selecting: false,
        };
        let widgets = view_output!();
        drag_moves_window(&widgets.profile_button);

        ComponentParts { model, widgets }
    }

    fn update_with_view(
        &mut self,
        widgets: &mut Self::Widgets,
        msg: HeaderMsg,
        sender: ComponentSender<Self>,
        root: &Self::Root,
    ) {
        match msg {
            HeaderMsg::Open(chat_id) => {
                self.chat_id = Some(chat_id);
                self.refresh(&sender);
            }
            HeaderMsg::Close => {
                self.chat_id = None;
                self.title.clear();
                self.subtitle.clear();
                self.is_typing = false;
                self.avatar = None;
            }
            HeaderMsg::ChatChanged => self.refresh(&sender),
            HeaderMsg::SetCollapsed(is_collapsed) => self.is_collapsed = is_collapsed,
            HeaderMsg::SetSearching(is_searching) => self.is_searching = is_searching,
            HeaderMsg::SetSelecting(is_selecting) => self.is_selecting = is_selecting,
            HeaderMsg::ShowProfile => self.show_profile(root),
            HeaderMsg::Profile => {
                let _ = sender.output(HeaderOutput::Profile);
            }
            HeaderMsg::Back => {
                let _ = sender.output(HeaderOutput::Back);
            }
            HeaderMsg::SearchToggled(is_searching) => {
                self.is_searching = is_searching;
                let _ = sender.output(HeaderOutput::SearchToggled(is_searching));
            }
        }

        self.update_view(widgets, sender);
    }
}

impl Header {
    fn refresh(&mut self, sender: &ComponentSender<Self>) {
        let store = self.store.borrow();
        let Some(chat) = self.chat_id.and_then(|id| store.chats.get(&id)) else {
            return;
        };

        self.title = store.display_title(chat);
        let activity = store.chat_activity(chat);
        self.is_typing = activity.is_some();
        self.is_accented = self.is_typing || store.is_online(chat);
        self.subtitle = activity.unwrap_or_else(|| store.chat_subtitle(chat));
        let sender = sender.clone();
        self.avatar = store::chat_photo(chat)
            .and_then(|file| avatar::get(file, move || sender.input(HeaderMsg::ChatChanged)));
    }

    fn status_classes(&self) -> &'static [&'static str] {
        if self.is_accented {
            &["chat-status", "accent"]
        } else {
            &["chat-status", "dim-label"]
        }
    }

    /// The dots pulse only while animations are on; otherwise they stay static.
    fn typing_dots_classes(&self) -> &'static [&'static str] {
        if animations_enabled() {
            &["typing-dots", "accent", "animated"]
        } else {
            &["typing-dots", "accent"]
        }
    }

    fn show_profile(&self, root: &adw::HeaderBar) {
        let store = self.store.borrow();
        let Some(chat) = self.chat_id.and_then(|id| store.chats.get(&id)) else {
            return;
        };

        chat_info::present(root, &store, chat, self.avatar.as_ref());
    }
}

fn chat_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    menu.append(Some(&gettext("Close Chat")), Some("win.close-chat"));
    menu
}
