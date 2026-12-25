mod attach;
mod attach_preview;
mod channel;
mod drafts;
mod join;
mod record;
mod state;
mod typing;

use gettextrs::gettext;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::future::Future;
use std::rc::Rc;
use std::time::Duration;

use relm4::adw::prelude::*;
use relm4::gtk::{gdk, glib};
use relm4::{Component, ComponentParts, ComponentSender, RelmWidgetExt, adw, gtk};
use tdlib_rs::enums::InputMessageContent;
use tdlib_rs::functions;
use tdlib_rs::types::{Chat, Error, FormattedText, InputMessageText, Message};

use crate::components::message_bubble::bubble_media::{BAR_STEP, draw_waveform};
use crate::libs::recorder::{self, Clip, Recorder};
use crate::libs::tdlib;
use crate::modules::chats;
use crate::modules::message_body;
use crate::modules::store::{self, SharedStore, Store};
use attach::Attachment;
use drafts::{DraftChange, DraftState, draft_change, markdown_source, parse_markdown, reply_to};
use record::{elapsed_label, send_icon, send_label, voice_content};
use state::{ComposeTarget, ComposerState, Event};
use typing::Typing;

const LEVEL_BARS: usize = 40;

/// The composer's text; changes made by code are not reported as typing.
struct ComposerText {
    buffer: gtk::TextBuffer,
    is_programmatic: Rc<Cell<bool>>,
}

impl ComposerText {
    fn set(&self, text: &str) {
        self.is_programmatic.set(true);
        self.buffer.set_text(text);
        self.is_programmatic.set(false);
    }

    fn get(&self) -> String {
        let (start, end) = self.buffer.bounds();
        self.buffer.text(&start, &end, false).trim().to_owned()
    }

    fn is_empty(&self) -> bool {
        self.buffer.char_count() == 0
    }
}

pub struct Composer {
    store: SharedStore,
    chat_id: Option<i64>,
    text: ComposerText,
    state: ComposerState,
    /// Mirrors `state != Idle` for the key handler, which must answer synchronously.
    is_composing: Rc<Cell<bool>>,
    draft: DraftState,
    typing: Typing,
    /// The send button is a microphone: the composer is empty and not recording.
    mic: bool,
    recorder: Option<Recorder>,
    /// Mirrors `recorder.is_some()` for the Escape handler on the composer box.
    is_recording: Rc<Cell<bool>>,
    levels: Rc<RefCell<VecDeque<u8>>>,
    elapsed: Duration,
}

#[derive(Debug)]
pub enum ComposerMsg {
    Open(i64),
    Close,
    ChatChanged,
    FlushDraft,
    Reply {
        message_id: i64,
        author: String,
        summary: String,
    },
    Edit {
        message_id: i64,
        plain: String,
        formatted: FormattedText,
    },
    TextChanged,
    Focus,
    Send,
    Cancel,
    Attach,
    SendFile(Attachment),
    /// The send button: records while the composer is empty, sends otherwise.
    SendButton,
    CancelRecording,
    ToggleMute,
    /// Opens the chat with the channel's admins.
    DirectMessages,
    Voice(recorder::Event),
    Join,
}

#[derive(Debug)]
pub enum ComposerOutput {
    Toast(String),
    OpenChat(i64),
    /// The draft is stored (or there was none): TDLib can close.
    DraftSaved,
}

#[derive(Debug)]
pub enum ComposerCmd {
    EditText {
        message_id: i64,
        text: String,
    },
    DraftText {
        chat_id: i64,
        text: String,
    },
    DraftReply {
        chat_id: i64,
        message_id: i64,
        replied: Option<Box<Message>>,
    },
    OpenChat(i64),
    Failed(String),
    Done,
    DraftSaved,
}

#[relm4::component(pub)]
impl Component for Composer {
    type Init = SharedStore;
    type Input = ComposerMsg;
    type Output = ComposerOutput;
    type CommandOutput = ComposerCmd;

    view! {
        // The composer spans the chat pane, not the 800 px message column.
        gtk::Box {
            set_orientation: gtk::Orientation::Vertical,
            #[watch]
            set_visible: model.chat_id.is_some(),

            gtk::Box {
                set_orientation: gtk::Orientation::Vertical,

                gtk::Box {
                    add_css_class: "composer-target",
                    set_spacing: 12,
                    set_margin_start: 16,
                    set_margin_end: 16,
                    set_margin_top: 8,
                    #[watch]
                    set_visible: model.state.target().is_some(),

                    gtk::Image {
                        add_css_class: "accent",
                        #[watch]
                        set_icon_name: Some(compose_icon(&model.state)),
                    },

                    gtk::Box {
                        add_css_class: "composer-target-text",
                        set_orientation: gtk::Orientation::Vertical,
                        set_hexpand: true,

                        gtk::Label {
                            add_css_class: "caption-heading",
                            add_css_class: "accent",
                            set_xalign: 0.0,
                            set_ellipsize: gtk::pango::EllipsizeMode::End,
                            #[watch]
                            set_label: model.state.target().map_or("", |t| t.title.as_str()),
                        },

                        gtk::Label {
                            add_css_class: "caption",
                            add_css_class: "dim-label",
                            set_xalign: 0.0,
                            set_ellipsize: gtk::pango::EllipsizeMode::End,
                            set_single_line_mode: true,
                            #[watch]
                            set_label: model.state.target().map_or("", |t| t.text.as_str()),
                        },
                    },

                    gtk::Button {
                        set_icon_name: "ggram-close-symbolic",
                        set_tooltip_text: Some(&gettext("Cancel")),
                        update_property: &[gtk::accessible::Property::Label(&gettext("Cancel"))],
                        set_valign: gtk::Align::Center,
                        add_css_class: "flat",
                        connect_clicked => ComposerMsg::Cancel,
                    },
                },

                gtk::Button {
                    #[watch]
                    set_label: &if model.can_join() == Some(true) { gettext("Join Channel") } else { gettext("Join Group") },
                    #[watch]
                    set_visible: model.can_join().is_some(),
                    add_css_class: "suggested-action",
                    add_css_class: "pill",
                    set_halign: gtk::Align::Center,
                    set_margin_all: 8,
                    connect_clicked => ComposerMsg::Join,
                },

                // A channel the user only reads: mute, and direct messages where it has them.
                gtk::Box {
                    add_css_class: "composer",
                    set_spacing: 8,
                    set_margin_start: 16,
                    set_margin_end: 16,
                    set_margin_top: 8,
                    set_margin_bottom: 16,
                    #[watch]
                    set_visible: model.can_join().is_none() && model.is_read_only(),

                    gtk::Button {
                        set_tooltip_text: Some(&gettext("Message Channel")),
                        update_property: &[gtk::accessible::Property::Label(&gettext("Message Channel"))],
                        add_css_class: "flat",
                        add_css_class: "composer-button",
                        #[watch]
                        set_visible: model.has_direct_messages(),
                        connect_clicked => ComposerMsg::DirectMessages,

                        gtk::Image {
                            set_icon_name: Some("ggram-chats-symbolic"),
                            set_pixel_size: 20,
                        },
                    },

                    gtk::Button {
                        add_css_class: "flat",
                        add_css_class: "channel-mute",
                        set_hexpand: true,
                        connect_clicked => ComposerMsg::ToggleMute,

                        adw::ButtonContent {
                            #[watch]
                            set_icon_name: channel::mute_icon(model.is_muted()),
                            #[watch]
                            set_label: &channel::mute_label(model.is_muted()),
                        },
                    },
                },

                // Unigram's composer: one 48 px bar with the buttons inside, bottom-aligned
                // so they stay level with the last line while the text grows.
                gtk::Box {
                    add_css_class: "composer",
                    set_spacing: 8,
                    set_margin_start: 16,
                    set_margin_end: 16,
                    set_margin_top: 8,
                    set_margin_bottom: 16,
                    #[watch]
                    set_visible: model.can_join().is_none() && !model.is_read_only(),
                    add_controller = gtk::EventControllerKey {
                        connect_key_pressed[sender, is_recording = model.is_recording.clone()] => move |_, key, _, _| {
                            if key == gdk::Key::Escape && is_recording.get() {
                                sender.input(ComposerMsg::CancelRecording);
                                return glib::Propagation::Stop;
                            }
                            glib::Propagation::Proceed
                        },
                    },

                    gtk::Button {
                        set_tooltip_text: Some(&gettext("Attach File")),
                        update_property: &[gtk::accessible::Property::Label(&gettext("Attach File"))],
                        set_valign: gtk::Align::End,
                        add_css_class: "flat",
                        add_css_class: "composer-button",
                        #[watch]
                        set_visible: model.recorder.is_none(),
                        connect_clicked => ComposerMsg::Attach,

                        gtk::Image {
                            set_icon_name: Some("ggram-attach-symbolic"),
                            set_pixel_size: 20,
                        },
                    },

                    // The pill: a Box paints its background, an Overlay or ScrolledWindow does not.
                    gtk::Box {
                        add_css_class: "composer-field",
                        set_hexpand: true,
                        #[watch]
                        set_visible: model.recorder.is_none(),

                    gtk::Overlay {
                        set_hexpand: true,

                        gtk::ScrolledWindow {
                            set_propagate_natural_height: true,
                            set_max_content_height: 192,
                            set_hscrollbar_policy: gtk::PolicyType::Never,
                            // No scrollbar minimum height: one line stays exactly 48 px.
                            set_vscrollbar_policy: gtk::PolicyType::External,

                            #[name = "composer_view"]
                            gtk::TextView {
                                set_buffer: Some(&model.text.buffer),
                                set_wrap_mode: gtk::WrapMode::WordChar,
                                set_accepts_tab: false,
                                set_top_margin: 9,
                                set_bottom_margin: 9,
                                set_left_margin: 4,
                                // Room for the emoji button inside the field.
                                set_right_margin: 36,
                                update_property: &[gtk::accessible::Property::Label(&gettext("Message"))],
                                add_controller = gtk::EventControllerKey {
                                    connect_key_pressed[sender, is_composing = model.is_composing.clone()] => move |_, key, _, state| {
                                        composer_key(&sender, &is_composing, key, state)
                                    },
                                },
                            },
                        },

                        add_overlay: emoji = &gtk::MenuButton {
                            set_tooltip_text: Some(&gettext("Insert Emoji")),
                            update_property: &[gtk::accessible::Property::Label(&gettext("Insert Emoji"))],
                            set_halign: gtk::Align::End,
                            set_valign: gtk::Align::End,
                            set_margin_bottom: 4,
                            set_margin_end: 4,
                            add_css_class: "flat",
                            add_css_class: "composer-button",
                            #[watch]
                            set_visible: model.recorder.is_none(),

                            #[wrap(Some)]
                            set_child = &gtk::Image {
                                set_icon_name: Some("ggram-emoji-symbolic"),
                                set_pixel_size: 20,
                            },

                            set_create_popup_func: create_emoji_chooser(model.text.buffer.clone()),
                        },
                        add_overlay: placeholder = &gtk::Label {
                            set_label: &gettext("Message"),
                            add_css_class: "dim-label",
                            set_halign: gtk::Align::Start,
                            set_valign: gtk::Align::Center,
                            set_margin_start: 4,
                            set_can_target: false,
                        },
                    },

                    },

                    // Shown in place of the text while recording.
                    gtk::Box {
                        add_css_class: "composer-field",
                        set_spacing: 8,
                        set_hexpand: true,
                        set_valign: gtk::Align::Center,
                        #[watch]
                        set_visible: model.recorder.is_some(),

                        gtk::Box {
                            add_css_class: "recording-dot",
                            set_valign: gtk::Align::Center,
                        },

                        gtk::Label {
                            add_css_class: "numeric",
                            add_css_class: "heading",
                            set_width_chars: 5,
                            #[watch]
                            set_label: &elapsed_label(model.elapsed),
                        },

                        #[name = "levels_area"]
                        gtk::DrawingArea {
                            add_css_class: "recording-levels",
                            set_hexpand: true,
                            set_halign: gtk::Align::Start,
                            set_content_width: LEVEL_BARS as i32 * BAR_STEP,
                            set_content_height: 24,
                        },

                        gtk::Button {
                            set_label: &gettext("Cancel"),
                            add_css_class: "flat",
                            connect_clicked => ComposerMsg::CancelRecording,
                        },
                    },


                    #[name = "send_button"]
                    gtk::Button {
                        #[watch]
                        set_tooltip_text: Some(&send_label(model.mic)),
                        set_valign: gtk::Align::End,
                        add_css_class: "flat",
                        add_css_class: "composer-button",
                        add_css_class: "send-button",
                        #[watch]
                        set_class_active: ("recording", model.recorder.is_some()),
                        connect_clicked => ComposerMsg::SendButton,

                        gtk::Image {
                            #[watch]
                            set_icon_name: Some(send_icon(model.mic)),
                            set_pixel_size: 20,
                        },
                    },
                },
            },
        }
    }

    fn init(
        store: SharedStore,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let model = Composer {
            store,
            chat_id: None,
            text: ComposerText {
                buffer: gtk::TextBuffer::new(None),
                is_programmatic: Rc::new(Cell::new(false)),
            },
            state: ComposerState::Idle,
            is_composing: Rc::new(Cell::new(false)),
            draft: DraftState::None,
            typing: Typing::default(),
            mic: true,
            recorder: None,
            is_recording: Rc::new(Cell::new(false)),
            levels: Rc::default(),
            elapsed: Duration::ZERO,
        };
        let widgets = view_output!();

        let levels = model.levels.clone();
        widgets
            .levels_area
            .set_draw_func(move |area, cr, width, height| {
                let levels: Vec<u8> = levels.borrow().iter().copied().collect();
                draw_waveform(area, cr, width, height, &levels);
            });

        let placeholder = widgets.placeholder.clone();
        let is_programmatic = model.text.is_programmatic.clone();
        let typing_sender = sender.clone();
        model.text.buffer.connect_changed(move |buffer| {
            placeholder.set_visible(buffer.char_count() == 0);
            if !is_programmatic.get() {
                typing_sender.input(ComposerMsg::TextChanged);
            }
        });

        ComponentParts { model, widgets }
    }

    fn update_with_view(
        &mut self,
        widgets: &mut Self::Widgets,
        msg: ComposerMsg,
        sender: ComponentSender<Self>,
        root: &Self::Root,
    ) {
        // Fires for every keystroke: only the switch between microphone and Send re-renders.
        if let ComposerMsg::TextChanged = msg {
            self.notify_typing();
            if self.mic == self.is_mic() {
                return;
            }
        }

        match msg {
            ComposerMsg::Open(chat_id) => {
                self.open(chat_id, &sender);
                widgets.composer_view.grab_focus();
            }
            ComposerMsg::Close => self.close(),
            ComposerMsg::ChatChanged | ComposerMsg::TextChanged => {}
            ComposerMsg::FlushDraft => self.flush_draft(&sender),
            ComposerMsg::Reply {
                message_id,
                author,
                summary,
            } => {
                self.set_state(Event::Reply(ComposeTarget {
                    message_id,
                    title: gettext("Reply to {author}").replace("{author}", &author),
                    text: message_body::snippet(&summary),
                }));
                widgets.composer_view.grab_focus();
            }
            ComposerMsg::Edit {
                message_id,
                plain,
                formatted,
            } => {
                self.start_edit(message_id, &plain, formatted, &sender);
                widgets.composer_view.grab_focus();
            }
            ComposerMsg::Focus => {
                widgets.composer_view.grab_focus();
            }
            ComposerMsg::Send => self.send(&sender),
            ComposerMsg::Cancel => self.cancel(),
            ComposerMsg::Attach => {
                let (parent, sender) = (root.clone(), sender.clone());
                attach::pick_file(root, move |path| {
                    let sender = sender.clone();
                    attach_preview::present(&parent, path, move |attachment| {
                        sender.input(ComposerMsg::SendFile(attachment));
                    });
                });
            }
            ComposerMsg::SendFile(attachment) => self.send_file(attachment, &sender),
            ComposerMsg::SendButton => {
                if self.recorder.is_some() {
                    self.stop_recording(&sender);
                } else if self.text.is_empty() {
                    self.start_recording(&sender);
                    widgets.send_button.grab_focus();
                } else {
                    self.send(&sender);
                }
            }
            ComposerMsg::CancelRecording => self.discard_recording(),
            ComposerMsg::ToggleMute => self.toggle_mute(),
            ComposerMsg::DirectMessages => self.open_direct_messages(&sender),
            ComposerMsg::Voice(event) => self.voice(event, &sender),
            ComposerMsg::Join => self.join(&sender),
        }

        self.mic = self.is_mic();
        self.is_recording.set(self.recorder.is_some());
        self.update_view(widgets, sender);
        widgets.levels_area.queue_draw();
        widgets
            .send_button
            .update_property(&[gtk::accessible::Property::Label(&send_label(self.mic))]);
    }

    fn update_cmd(&mut self, cmd: ComposerCmd, sender: ComponentSender<Self>, _root: &Self::Root) {
        match cmd {
            ComposerCmd::EditText { message_id, text } => {
                if self.state.is_editing_message(message_id) {
                    self.text.set(&text);
                }
            }
            ComposerCmd::DraftText { chat_id, text } => {
                if self.chat_id != Some(chat_id) {
                    return;
                }

                self.draft = DraftState::None;
                if self.text.is_empty() {
                    self.text.set(&text);
                    self.draft = DraftState::Restored {
                        text: text.trim().to_owned(),
                        reply_to: self.state.reply_id(),
                    };
                }
            }
            ComposerCmd::DraftReply {
                chat_id,
                message_id,
                replied,
            } => {
                if self.chat_id == Some(chat_id) {
                    self.set_draft_reply(message_id, replied.as_deref());
                }
            }
            ComposerCmd::Failed(error) => {
                let _ = sender.output(ComposerOutput::Toast(error));
            }
            ComposerCmd::OpenChat(chat_id) => {
                let _ = sender.output(ComposerOutput::OpenChat(chat_id));
            }
            ComposerCmd::DraftSaved => {
                let _ = sender.output(ComposerOutput::DraftSaved);
            }
            ComposerCmd::Done => {}
        }
    }
}

impl Composer {
    fn can_join(&self) -> Option<bool> {
        join::can_join(&self.store.borrow(), self.chat_id)
    }

    /// Reads the open chat; `false` without one.
    fn chat_is(&self, test: impl Fn(&Store, &Chat) -> bool) -> bool {
        let store = self.store.borrow();
        self.chat_id
            .and_then(|chat_id| store.chats.get(&chat_id))
            .is_some_and(|chat| test(&store, chat))
    }

    /// Admins who can edit but not post still need the composer for an edit.
    fn is_read_only(&self) -> bool {
        !self.state.is_editing() && self.chat_is(Store::is_read_only)
    }

    fn has_direct_messages(&self) -> bool {
        self.chat_is(Store::has_direct_messages)
    }

    fn is_muted(&self) -> bool {
        self.chat_is(|_, chat| store::is_muted(chat))
    }

    fn toggle_mute(&self) {
        let store = self.store.borrow();
        let Some(chat) = self.chat_id.and_then(|id| store.chats.get(&id)) else {
            return;
        };
        tdlib::fire(chats::set_muted(
            chat.id,
            chat.notification_settings.clone(),
            !store::is_muted(chat),
        ));
    }

    fn open_direct_messages(&self, sender: &ComponentSender<Self>) {
        let store = self.store.borrow();
        let Some(chat) = self.chat_id.and_then(|id| store.chats.get(&id)) else {
            return;
        };
        let channel = chat.r#type.clone();
        sender.oneshot_command(async move {
            match channel::direct_messages_chat(channel).await {
                Ok(Some(chat_id)) => ComposerCmd::OpenChat(chat_id),
                Ok(None) => ComposerCmd::Failed(gettext("This channel has no direct messages")),
                Err(error) => ComposerCmd::Failed(error.message),
            }
        });
    }

    fn set_state(&mut self, event: Event) {
        self.state = std::mem::take(&mut self.state).next(event);
        self.is_composing.set(self.state != ComposerState::Idle);
    }

    fn open(&mut self, chat_id: i64, sender: &ComponentSender<Self>) {
        self.chat_id = Some(chat_id);
        self.restore_draft(chat_id, sender);
    }

    fn close(&mut self) {
        self.discard_recording();
        let Some(chat_id) = self.chat_id.take() else {
            return;
        };

        self.typing.cancel(chat_id);
        let change = self.draft_change(chat_id);
        self.draft = DraftState::None;
        if let Some(change) = change {
            relm4::spawn(async move {
                let _ = drafts::store_draft(chat_id, change).await;
            });
        }
        self.text.set("");
        self.set_state(Event::Cancel);
    }

    fn draft_change(&self, chat_id: i64) -> Option<DraftChange> {
        let has_stored_draft = self
            .store
            .borrow()
            .chats
            .get(&chat_id)
            .is_some_and(|chat| chat.draft_message.is_some());

        draft_change(
            &self.draft,
            self.state.is_editing(),
            self.text.get(),
            self.state.reply_id(),
            has_stored_draft,
        )
    }

    /// Quit: stores the draft and reports back, so TDLib closes after the request.
    fn flush_draft(&self, sender: &ComponentSender<Self>) {
        let draft = self
            .chat_id
            .and_then(|chat_id| Some((chat_id, self.draft_change(chat_id)?)));

        sender.oneshot_command(async move {
            if let Some((chat_id, draft)) = draft {
                let _ = drafts::store_draft(chat_id, draft).await;
            }
            ComposerCmd::DraftSaved
        });
    }

    fn restore_draft(&mut self, chat_id: i64, sender: &ComponentSender<Self>) {
        let restore = self
            .store
            .borrow()
            .chats
            .get(&chat_id)
            .and_then(|chat| chat.draft_message.clone())
            .and_then(drafts::restore_of);
        let Some(drafts::Restore { text, reply_to }) = restore else {
            return;
        };

        if text.entities.is_empty() {
            self.text.set(&text.text);
            self.draft = DraftState::Restored {
                text: text.text.trim().to_owned(),
                reply_to,
            };
        } else {
            self.draft = DraftState::Pending;
            sender.oneshot_command(async move {
                match markdown_source(text).await {
                    Ok(text) => ComposerCmd::DraftText { chat_id, text },
                    Err(_) => ComposerCmd::Done,
                }
            });
        }

        if let Some(message_id) = reply_to {
            self.set_state(Event::Reply(ComposeTarget {
                message_id,
                title: gettext("Reply"),
                text: String::new(),
            }));
            sender.oneshot_command(async move {
                let replied =
                    match functions::get_message(chat_id, message_id, tdlib::client_id()).await {
                        Ok(tdlib_rs::enums::Message::Message(replied)) => Some(Box::new(replied)),
                        Err(_) => None,
                    };
                ComposerCmd::DraftReply {
                    chat_id,
                    message_id,
                    replied,
                }
            });
        }
    }

    fn set_draft_reply(&mut self, message_id: i64, replied: Option<&Message>) {
        let Some(replied) = replied else {
            self.set_state(Event::ReplyGone(message_id));
            return;
        };

        let author = self.store.borrow().message_author(replied);
        self.set_state(Event::ReplyLoaded(ComposeTarget {
            message_id,
            title: gettext("Reply to {author}").replace("{author}", &author),
            text: message_body::snippet(&message_body::message_text(&replied.content)),
        }));
    }

    fn notify_typing(&mut self) {
        let Some(chat_id) = self.chat_id else {
            return;
        };
        self.typing
            .on_text_changed(chat_id, self.text.is_empty(), self.state.is_editing());
    }

    fn start_edit(
        &mut self,
        message_id: i64,
        plain: &str,
        formatted: FormattedText,
        sender: &ComponentSender<Self>,
    ) {
        if let Some(chat_id) = self.chat_id {
            self.typing.cancel(chat_id);
        }
        self.text.set(plain);
        self.set_state(Event::Edit(ComposeTarget {
            message_id,
            title: gettext("Edit Message"),
            text: message_body::snippet(plain),
        }));

        sender.oneshot_command(async move {
            match markdown_source(formatted).await {
                Ok(text) => ComposerCmd::EditText { message_id, text },
                Err(error) => ComposerCmd::Failed(error.message),
            }
        });
    }

    fn cancel(&mut self) {
        if self.state.is_editing() {
            self.text.set("");
        }
        self.set_state(Event::Cancel);
    }

    fn send(&mut self, sender: &ComponentSender<Self>) {
        let Some(chat_id) = self.chat_id else {
            return;
        };
        let text = self.text.get();

        if text.is_empty() {
            return;
        }

        self.text.set("");
        self.typing.cancel(chat_id);
        let state = self.state.clone();
        self.set_state(Event::Sent);

        run(sender, async move {
            let id = tdlib::client_id();
            let content = text_content(parse_markdown(text, id).await);

            match state {
                ComposerState::Edit(target) => {
                    functions::edit_message_text(chat_id, target.message_id, content, id)
                        .await
                        .map(drop)
                }
                ComposerState::Reply(target) => functions::send_message(
                    chat_id,
                    None,
                    Some(reply_to(target.message_id)),
                    None,
                    content,
                    id,
                )
                .await
                .map(drop),
                ComposerState::Idle => {
                    functions::send_message(chat_id, None, None, None, content, id)
                        .await
                        .map(drop)
                }
            }
        });
    }

    fn send_file(&mut self, attachment: Attachment, sender: &ComponentSender<Self>) {
        let Some(chat_id) = self.chat_id else {
            return;
        };
        let reply = self.state.reply_id().map(reply_to);

        if reply.is_some() {
            self.set_state(Event::Sent);
        }
        run(sender, async move {
            let id = tdlib::client_id();
            let caption = if attachment.caption.is_empty() {
                None
            } else {
                Some(parse_markdown(attachment.caption, id).await)
            };
            let content = attach::file_content(&attachment.path, caption, attachment.as_photo);
            functions::send_message(chat_id, None, reply, None, content, id)
                .await
                .map(drop)
        });
    }

    fn is_mic(&self) -> bool {
        self.recorder.is_none() && self.text.is_empty()
    }

    fn start_recording(&mut self, sender: &ComponentSender<Self>) {
        let input = sender.input_sender().clone();
        match Recorder::start(move |event| input.emit(ComposerMsg::Voice(event))) {
            Ok(recorder) => {
                self.recorder = Some(recorder);
                *self.levels.borrow_mut() = VecDeque::from([0; LEVEL_BARS]);
                self.elapsed = Duration::ZERO;
            }
            Err(error) => {
                let _ = sender.output(ComposerOutput::Toast(error));
            }
        }
    }

    /// The file is finished (Done) only after the end of stream reaches the bus.
    fn stop_recording(&mut self, sender: &ComponentSender<Self>) {
        let stopped = self.recorder.as_ref().is_some_and(Recorder::stop);
        if !stopped {
            self.discard_recording();
            let _ = sender.output(ComposerOutput::Toast(gettext("Could not stop recording")));
        }
    }

    fn discard_recording(&mut self) {
        if let Some(recorder) = self.recorder.take() {
            recorder.cancel();
        }
    }

    fn voice(&mut self, event: recorder::Event, sender: &ComponentSender<Self>) {
        if self.recorder.is_none() {
            return;
        }

        match event {
            recorder::Event::Level { level, elapsed } => {
                let mut levels = self.levels.borrow_mut();
                if levels.len() == LEVEL_BARS {
                    levels.pop_front();
                }
                levels.push_back(level);
                self.elapsed = elapsed;
            }
            recorder::Event::Done(clip) => {
                self.recorder = None;
                self.send_voice(clip, sender);
            }
            recorder::Event::Failed(error) => {
                self.discard_recording();
                let _ = sender.output(ComposerOutput::Toast(error));
            }
        }
    }

    fn send_voice(&mut self, clip: Clip, sender: &ComponentSender<Self>) {
        let Some(chat_id) = self.chat_id else {
            let _ = std::fs::remove_file(&clip.path);
            return;
        };
        let reply = self.state.reply_id().map(reply_to);

        if reply.is_some() {
            self.set_state(Event::Sent);
        }
        run(sender, async move {
            functions::send_message(
                chat_id,
                None,
                reply,
                None,
                voice_content(&clip),
                tdlib::client_id(),
            )
            .await
            .map(drop)
        });
    }

    fn join(&self, sender: &ComponentSender<Self>) {
        let Some(chat_id) = self.chat_id else {
            return;
        };

        run(sender, join::join(chat_id));
    }
}

/// Enter sends, Shift+Enter is a new line, Escape cancels a reply or edit.
fn composer_key(
    sender: &ComponentSender<Composer>,
    is_composing: &Cell<bool>,
    key: gdk::Key,
    state: gdk::ModifierType,
) -> glib::Propagation {
    if key == gdk::Key::Escape && is_composing.get() {
        sender.input(ComposerMsg::Cancel);
        return glib::Propagation::Stop;
    }

    let is_enter = key == gdk::Key::Return || key == gdk::Key::KP_Enter;
    if !is_enter || state.contains(gdk::ModifierType::SHIFT_MASK) {
        return glib::Propagation::Proceed;
    }

    sender.input(ComposerMsg::Send);
    glib::Propagation::Stop
}

/// GTK fills an emoji chooser in an idle callback right after creating it, about 300 ms of
/// main-thread work, so the chooser is made when the button is first pressed, not at startup.
fn create_emoji_chooser(buffer: gtk::TextBuffer) -> impl Fn(&gtk::MenuButton) + 'static {
    move |button| {
        if button.popover().is_some() {
            return;
        }

        let chooser = gtk::EmojiChooser::new();
        let buffer = buffer.clone();
        chooser.connect_emoji_picked(move |_, emoji| buffer.insert_at_cursor(emoji));
        button.set_popover(Some(&chooser));
    }
}

fn compose_icon(state: &ComposerState) -> &'static str {
    match state {
        ComposerState::Edit(_) => "ggram-edit-symbolic",
        _ => "ggram-reply-symbolic",
    }
}

fn text_content(text: FormattedText) -> InputMessageContent {
    InputMessageContent::InputMessageText(InputMessageText {
        text,
        link_preview_options: None,
        clear_draft: true,
    })
}

/// Fires a request whose only interesting result is an error.
fn run<T: Send + 'static>(
    sender: &ComponentSender<Composer>,
    request: impl Future<Output = Result<T, Error>> + Send + 'static,
) {
    sender.oneshot_command(async move {
        match request.await {
            Ok(_) => ComposerCmd::Done,
            Err(error) => ComposerCmd::Failed(error.message),
        }
    });
}
