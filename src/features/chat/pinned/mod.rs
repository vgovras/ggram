mod geometry;
mod list;
mod requests;

use gettextrs::gettext;
use std::cell::Cell;
use std::future::Future;
use std::rc::Rc;

use relm4::adw::prelude::*;
use relm4::gtk::gio;
use relm4::{Component, ComponentParts, ComponentSender, gtk};
use tdlib_rs::types::{Error, Message};

use crate::components::widgets::{
    MenuEntry, PlainAction, add_context_menu, confirm, fill_menu, plain_actions,
};
use crate::modules::message_body;
use crate::modules::store::SharedStore;
use geometry::{LINE_HEIGHT, LINE_WIDTH, draw_line, next_pinned_index, pinned_title};

pub struct PinnedBar {
    store: SharedStore,
    chat_id: Option<i64>,
    /// Message id and one-line text, newest first.
    messages: Vec<(i64, String)>,
    index: usize,
    /// "Hide" on a bar the user can't unpin: gone until the chat is opened again.
    is_hidden: bool,
    /// The segment line and what it draws: (current from the top, count).
    line: gtk::DrawingArea,
    line_state: Rc<Cell<(usize, usize)>>,
    menu: gio::Menu,
}

#[derive(Debug)]
pub enum PinnedMsg {
    Open(i64),
    Close,
    ChatChanged,
    /// A message of the open chat was pinned or unpinned.
    PinChanged,
    Deleted(Vec<i64>),
    Pin(i64),
    Unpin(i64),
    Jump,
    JumpAt(usize),
    Button,
    RequestUnpin,
    RequestUnpinAll,
    Hide,
    ConfirmUnpin(i64),
    ConfirmUnpinAll,
}

#[derive(Debug)]
pub enum PinnedOutput {
    JumpTo(i64),
    Toast(String),
}

#[derive(Debug)]
pub enum PinnedCmd {
    Loaded {
        chat_id: i64,
        messages: Vec<Message>,
    },
    Reload(i64),
    Failed(String),
    Done,
}

/// The entry of the message menu that pins or unpins; its actions live in the history.
pub fn menu_entry(message_id: i64, is_pinned: bool, can_pin: bool) -> Option<MenuEntry> {
    let (label, action) = if is_pinned {
        (gettext("Unpin"), "msg.unpin")
    } else {
        (gettext("Pin"), "msg.pin")
    };
    can_pin.then_some(MenuEntry {
        label,
        action,
        target: Some(message_id),
        custom: None,
    })
}

const BAR_ACTIONS: &[PlainAction<PinnedMsg>] = &[
    PlainAction {
        name: "unpin",
        msg: || PinnedMsg::RequestUnpin,
    },
    PlainAction {
        name: "unpin-all",
        msg: || PinnedMsg::RequestUnpinAll,
    },
    PlainAction {
        name: "hide",
        msg: || PinnedMsg::Hide,
    },
];

#[relm4::component(pub)]
impl Component for PinnedBar {
    type Init = SharedStore;
    type Input = PinnedMsg;
    type Output = PinnedOutput;
    type CommandOutput = PinnedCmd;

    view! {
        gtk::Box {
            add_css_class: "pinned-bar",
            set_spacing: 8,
            #[watch]
            set_visible: model.is_visible(),

            #[local_ref]
            line -> gtk::DrawingArea {
                add_css_class: "accent",
                set_content_width: LINE_WIDTH,
                set_content_height: LINE_HEIGHT,
                set_valign: gtk::Align::Center,
            },

            gtk::Button {
                add_css_class: "flat",
                add_css_class: "pinned-content",
                set_hexpand: true,
                connect_clicked => PinnedMsg::Jump,

                gtk::Box {
                    set_orientation: gtk::Orientation::Vertical,
                    set_valign: gtk::Align::Center,

                    gtk::Label {
                        add_css_class: "pinned-title",
                        add_css_class: "accent",
                        set_xalign: 0.0,
                        #[watch]
                        set_label: &model.title(),
                    },

                    gtk::Label {
                        add_css_class: "pinned-text",
                        set_xalign: 0.0,
                        set_ellipsize: gtk::pango::EllipsizeMode::End,
                        set_single_line_mode: true,
                        #[watch]
                        set_label: model.messages.get(model.index).map_or("", |(_, text)| text.as_str()),
                    },
                },
            },

            #[name = "button"]
            gtk::Button {
                add_css_class: "flat",
                add_css_class: "circular",
                set_valign: gtk::Align::Center,
                set_margin_end: 12,
                #[watch]
                set_icon_name: model.button_icon(),
                #[watch]
                set_tooltip_text: Some(&model.button_label()),
                #[watch]
                update_property: &[gtk::accessible::Property::Label(&model.button_label())],
                connect_clicked => PinnedMsg::Button,
            },
        }
    }

    fn init(
        store: SharedStore,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let line = gtk::DrawingArea::new();
        let line_state = Rc::new(Cell::new((0, 0)));
        let draw_state = line_state.clone();
        line.set_draw_func(move |area, cr, width, height| {
            draw_line(area, cr, width, height, draw_state.get());
        });

        let model = PinnedBar {
            store,
            chat_id: None,
            messages: Vec::new(),
            index: 0,
            is_hidden: false,
            line,
            line_state,
            menu: gio::Menu::new(),
        };
        let line = &model.line;
        let widgets = view_output!();

        let emit = {
            let sender = sender.clone();
            move |msg| sender.input(msg)
        };
        root.insert_action_group("pinbar", Some(&plain_actions(BAR_ACTIONS, emit)));
        add_context_menu(&root, &model.menu);

        ComponentParts { model, widgets }
    }

    fn update_with_view(
        &mut self,
        widgets: &mut Self::Widgets,
        msg: PinnedMsg,
        sender: ComponentSender<Self>,
        root: &Self::Root,
    ) {
        match msg {
            PinnedMsg::Open(chat_id) => {
                self.chat_id = Some(chat_id);
                self.load(&sender);
            }
            PinnedMsg::Close => {
                self.chat_id = None;
                self.messages.clear();
                self.is_hidden = false;
                self.sync();
            }
            PinnedMsg::ChatChanged => self.sync(),
            PinnedMsg::PinChanged => self.load(&sender),
            PinnedMsg::Deleted(ids) => {
                if self.messages.iter().any(|(id, _)| ids.contains(id)) {
                    self.load(&sender);
                }
            }
            PinnedMsg::Pin(message_id) => self.pin(message_id, true, &sender),
            PinnedMsg::Unpin(message_id) | PinnedMsg::ConfirmUnpin(message_id) => {
                self.pin(message_id, false, &sender);
            }
            PinnedMsg::Jump => {
                let Some(&(message_id, _)) = self.messages.get(self.index) else {
                    return;
                };
                self.index = next_pinned_index(self.index, self.messages.len());
                self.sync();
                let _ = sender.output(PinnedOutput::JumpTo(message_id));
            }
            PinnedMsg::JumpAt(index) => {
                let Some(&(message_id, _)) = self.messages.get(index) else {
                    return;
                };
                self.index = index;
                self.sync();
                let _ = sender.output(PinnedOutput::JumpTo(message_id));
            }
            PinnedMsg::Button => match self.messages.len() {
                0 => {}
                1 => self.request_unpin(root, &sender),
                _ => {
                    let sender = sender.clone();
                    list::show(&widgets.button, &self.messages, move |index| {
                        sender.input(PinnedMsg::JumpAt(index));
                    });
                }
            },
            PinnedMsg::RequestUnpin => self.request_unpin(root, &sender),
            PinnedMsg::RequestUnpinAll => {
                let sender = sender.clone();
                confirm(
                    root,
                    &gettext("Unpin All Messages?"),
                    &gettext("All pinned messages will be unpinned for everyone in this chat"),
                    &gettext("_Unpin"),
                    move || sender.input(PinnedMsg::ConfirmUnpinAll),
                );
            }
            PinnedMsg::Hide => self.is_hidden = true,
            PinnedMsg::ConfirmUnpinAll => self.unpin_all(&sender),
        }

        self.update_view(widgets, sender);
    }

    fn update_cmd(&mut self, cmd: PinnedCmd, sender: ComponentSender<Self>, _root: &Self::Root) {
        match cmd {
            PinnedCmd::Loaded { chat_id, messages } => {
                if self.chat_id == Some(chat_id) {
                    self.set_messages(&messages);
                }
            }
            PinnedCmd::Reload(chat_id) => {
                if self.chat_id == Some(chat_id) {
                    self.load(&sender);
                }
            }
            PinnedCmd::Failed(error) => {
                let _ = sender.output(PinnedOutput::Toast(error));
            }
            PinnedCmd::Done => {}
        }
    }
}

impl PinnedBar {
    fn is_visible(&self) -> bool {
        !self.messages.is_empty() && !self.is_hidden
    }

    fn title(&self) -> String {
        if self.messages.is_empty() {
            return String::new();
        }
        pinned_title(self.index, self.messages.len())
    }

    fn can_pin(&self) -> bool {
        let store = self.store.borrow();
        self.chat_id
            .and_then(|id| store.chats.get(&id))
            .is_some_and(|chat| store.can_pin(chat))
    }

    fn button_icon(&self) -> &'static str {
        if self.messages.len() > 1 {
            "ggram-pin-symbolic"
        } else {
            "ggram-close-symbolic"
        }
    }

    fn button_label(&self) -> String {
        match self.messages.len() {
            0 | 1 if self.can_pin() => gettext("Unpin Message"),
            0 | 1 => gettext("Hide Pinned Message"),
            _ => gettext("Pinned Messages"),
        }
    }

    fn load(&self, sender: &ComponentSender<Self>) {
        let Some(chat_id) = self.chat_id else {
            return;
        };

        sender.oneshot_command(async move {
            PinnedCmd::Loaded {
                chat_id,
                messages: requests::load(chat_id).await,
            }
        });
    }

    /// The bar stays on the same message if it is still pinned.
    fn set_messages(&mut self, messages: &[Message]) {
        let current_id = self.messages.get(self.index).map(|(id, _)| *id);
        self.messages = messages
            .iter()
            .map(|m| {
                (
                    m.id,
                    message_body::snippet(&message_body::message_text(&m.content)),
                )
            })
            .collect();
        self.index = current_id
            .and_then(|id| {
                self.messages
                    .iter()
                    .position(|(entry_id, _)| *entry_id == id)
            })
            .unwrap_or_default();
        self.sync();
    }

    /// Redraws the segment line and refills the context menu; nothing else calls it, so
    /// scrolling never does.
    fn sync(&self) {
        let count = self.messages.len();
        let state = if count == 0 {
            (0, 0)
        } else {
            (count - 1 - self.index, count)
        };
        if self.line_state.replace(state) != state {
            self.line.queue_draw();
        }

        if count == 0 {
            fill_menu(&self.menu, &[]);
            return;
        }
        let (label, action) = match (self.can_pin(), count == 1) {
            (true, true) => (gettext("Unpin Message"), "pinbar.unpin"),
            (true, false) => (gettext("Unpin All Messages"), "pinbar.unpin-all"),
            (false, true) => (gettext("Hide Pinned Message"), "pinbar.hide"),
            (false, false) => (gettext("Hide Pinned Messages"), "pinbar.hide"),
        };
        let entry = MenuEntry {
            label,
            action,
            target: None,
            custom: None,
        };
        fill_menu(&self.menu, &[entry]);
    }

    /// Unpins the only pinned message after a confirmation, or hides the bar when the
    /// user may not unpin.
    fn request_unpin(&mut self, root: &gtk::Box, sender: &ComponentSender<Self>) {
        let Some(&(message_id, _)) = self.messages.get(self.index) else {
            return;
        };
        if !self.can_pin() {
            self.is_hidden = true;
            return;
        }

        let sender = sender.clone();
        confirm(
            root,
            &gettext("Unpin Message?"),
            &gettext("The message will be unpinned for everyone in this chat"),
            &gettext("_Unpin"),
            move || sender.input(PinnedMsg::ConfirmUnpin(message_id)),
        );
    }

    fn pin(&self, message_id: i64, is_pinned: bool, sender: &ComponentSender<Self>) {
        let Some(chat_id) = self.chat_id else {
            return;
        };

        if is_pinned {
            run(sender, requests::pin(chat_id, message_id));
        } else {
            run(sender, requests::unpin(chat_id, message_id));
        }
    }

    fn unpin_all(&self, sender: &ComponentSender<Self>) {
        let Some(chat_id) = self.chat_id else {
            return;
        };

        sender.oneshot_command(async move {
            match requests::unpin_all(chat_id).await {
                Ok(()) => PinnedCmd::Reload(chat_id),
                Err(error) => PinnedCmd::Failed(error.message),
            }
        });
    }
}

fn run(
    sender: &ComponentSender<PinnedBar>,
    request: impl Future<Output = Result<(), Error>> + Send + 'static,
) {
    sender.oneshot_command(async move {
        match request.await {
            Ok(()) => PinnedCmd::Done,
            Err(error) => PinnedCmd::Failed(error.message),
        }
    });
}
