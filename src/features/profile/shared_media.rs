use gettextrs::gettext;
use std::cell::Cell;
use std::rc::Rc;

use relm4::adw::prelude::*;
use relm4::gtk::{gdk, gio};
use relm4::typed_view::grid::{RelmGridItem, TypedGridView};
use relm4::typed_view::list::{RelmListItem, TypedListView};
use relm4::{Component, ComponentParts, ComponentSender, RelmWidgetExt, adw, gtk};
use tdlib_rs::enums::{FoundChatMessages, MessageContent, SearchMessagesFilter};
use tdlib_rs::functions;
use tdlib_rs::types::Message;

use crate::features::media::downloads::{self, Watch};
use crate::features::media::{self as media, Media, MediaKind, MediaState, viewer};
use crate::libs::format;
use crate::libs::tdlib::{self, TdError, call};
use crate::modules::markup;
use crate::modules::message_body::{self, MessageBody};

const PAGE_SIZE: i32 = 50;
const GRID_COLUMNS: u32 = 3;
const THUMB: i32 = 112;

/// The shared media of a chat, one `searchChatMessages` filter per tab, paged from the newest.
pub struct SharedMedia {
    chat_id: Option<i64>,
    tab: Tab,
    /// Bumped by every chat and tab change: answers of an older epoch are dropped.
    epoch: u64,
    /// Where the next page starts; `None` once the last page is loaded.
    cursor: Option<i64>,
    is_loading: bool,
    media: TypedGridView<MediaCell, gtk::NoSelection>,
    list: TypedListView<SharedRow, gtk::NoSelection>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Media,
    Files,
    Links,
    Voice,
}

impl Tab {
    const ALL: [Tab; 4] = [Tab::Media, Tab::Files, Tab::Links, Tab::Voice];

    fn label(self) -> String {
        match self {
            Tab::Media => gettext("Media"),
            Tab::Files => gettext("Files"),
            Tab::Links => gettext("Links"),
            Tab::Voice => gettext("Voice"),
        }
    }

    fn filter(self) -> SearchMessagesFilter {
        match self {
            Tab::Media => SearchMessagesFilter::PhotoAndVideo,
            Tab::Files => SearchMessagesFilter::Document,
            Tab::Links => SearchMessagesFilter::Url,
            Tab::Voice => SearchMessagesFilter::VoiceNote,
        }
    }
}

#[derive(Debug)]
pub enum SharedMediaMsg {
    Open(i64),
    Close,
    Show(Tab),
    LoadMore,
    Loaded {
        epoch: u64,
        messages: Vec<Message>,
        next_from_message_id: i64,
    },
    Failed {
        epoch: u64,
        error: TdError,
    },
    OpenMedia(u32),
    OpenRow(u32),
}

#[derive(Debug)]
pub enum SharedMediaOutput {
    Toast(String),
}

#[relm4::component(pub)]
impl Component for SharedMedia {
    type Init = ();
    type Input = SharedMediaMsg;
    type Output = SharedMediaOutput;
    type CommandOutput = ();

    view! {
        gtk::Box {
            set_orientation: gtk::Orientation::Vertical,
            set_vexpand: true,

            #[local_ref]
            tabs -> adw::ToggleGroup {
                set_margin_start: 12,
                set_margin_end: 12,
                set_margin_top: 4,
                set_margin_bottom: 8,
                connect_active_notify[sender] => move |group| {
                    let tab = usize::try_from(group.active())
                        .ok()
                        .and_then(|index| Tab::ALL.get(index));
                    if let Some(&tab) = tab {
                        sender.input(SharedMediaMsg::Show(tab));
                    }
                },
            },

            gtk::ScrolledWindow {
                set_vexpand: true,
                set_hscrollbar_policy: gtk::PolicyType::Never,
                #[watch]
                set_visible: model.tab == Tab::Media,
                set_child: Some(&model.media.view),
                connect_edge_reached[sender] => move |_, edge| {
                    if edge == gtk::PositionType::Bottom {
                        sender.input(SharedMediaMsg::LoadMore);
                    }
                },
            },

            gtk::ScrolledWindow {
                set_vexpand: true,
                set_hscrollbar_policy: gtk::PolicyType::Never,
                #[watch]
                set_visible: model.tab != Tab::Media,
                set_child: Some(&model.list.view),
                connect_edge_reached[sender] => move |_, edge| {
                    if edge == gtk::PositionType::Bottom {
                        sender.input(SharedMediaMsg::LoadMore);
                    }
                },
            },
        }
    }

    fn init(_: (), root: Self::Root, sender: ComponentSender<Self>) -> ComponentParts<Self> {
        let tabs = adw::ToggleGroup::new();
        for tab in Tab::ALL {
            tabs.add(adw::Toggle::builder().label(tab.label()).build());
        }

        let media = TypedGridView::<MediaCell, gtk::NoSelection>::new();
        media.view.set_min_columns(GRID_COLUMNS);
        media.view.set_max_columns(GRID_COLUMNS);
        media.view.set_single_click_activate(true);
        let input = sender.input_sender().clone();
        media
            .view
            .connect_activate(move |_, position| input.emit(SharedMediaMsg::OpenMedia(position)));

        let list = TypedListView::<SharedRow, gtk::NoSelection>::new();
        list.view.add_css_class("navigation-sidebar");
        list.view.set_single_click_activate(true);
        let input = sender.input_sender().clone();
        list.view
            .connect_activate(move |_, position| input.emit(SharedMediaMsg::OpenRow(position)));

        let model = SharedMedia {
            chat_id: None,
            tab: Tab::Media,
            epoch: 0,
            cursor: None,
            is_loading: false,
            media,
            list,
        };
        let widgets = view_output!();

        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: SharedMediaMsg, sender: ComponentSender<Self>, _root: &Self::Root) {
        match msg {
            SharedMediaMsg::Open(chat_id) => {
                self.chat_id = Some(chat_id);
                self.restart(&sender);
            }
            SharedMediaMsg::Close => {
                self.chat_id = None;
                self.restart(&sender);
            }
            SharedMediaMsg::Show(tab) if tab != self.tab => {
                self.tab = tab;
                self.restart(&sender);
            }
            SharedMediaMsg::Show(_) => {}
            SharedMediaMsg::LoadMore => self.load_more(&sender),
            SharedMediaMsg::Loaded {
                epoch,
                messages,
                next_from_message_id,
            } if epoch == self.epoch => {
                self.is_loading = false;
                self.cursor = (next_from_message_id != 0).then_some(next_from_message_id);
                self.append(messages);
            }
            SharedMediaMsg::Loaded { .. } => {}
            SharedMediaMsg::Failed { epoch, error } if epoch == self.epoch => {
                self.is_loading = false;
                self.cursor = None;
                let _ = sender.output(SharedMediaOutput::Toast(error.to_string()));
            }
            SharedMediaMsg::Failed { .. } => {}
            SharedMediaMsg::OpenMedia(position) => self.open_media(position),
            SharedMediaMsg::OpenRow(position) => self.open_row(position),
        }
    }
}

impl SharedMedia {
    /// Empties both lists and loads the first page of the shown tab, or nothing without a chat.
    fn restart(&mut self, sender: &ComponentSender<Self>) {
        self.epoch += 1;
        self.is_loading = false;
        self.cursor = self.chat_id.map(|_| 0);
        self.media.clear();
        self.list.clear();
        self.load_more(sender);
    }

    fn load_more(&mut self, sender: &ComponentSender<Self>) {
        let (Some(chat_id), Some(from_message_id), false) =
            (self.chat_id, self.cursor, self.is_loading)
        else {
            return;
        };

        self.is_loading = true;
        let (epoch, filter) = (self.epoch, self.tab.filter());
        let sender = sender.clone();
        relm4::spawn_local(async move {
            let found = call(functions::search_chat_messages(
                chat_id,
                None,
                String::new(),
                None,
                from_message_id,
                0,
                PAGE_SIZE,
                Some(filter),
                tdlib::client_id(),
            ))
            .await;
            match found {
                Ok(FoundChatMessages::FoundChatMessages(found)) => {
                    sender.input(SharedMediaMsg::Loaded {
                        epoch,
                        messages: found.messages,
                        next_from_message_id: found.next_from_message_id,
                    })
                }
                Err(error) => sender.input(SharedMediaMsg::Failed { epoch, error }),
            }
        });
    }

    fn append(&mut self, messages: Vec<Message>) {
        match self.tab {
            Tab::Media => self
                .media
                .extend_from_iter(messages.iter().filter_map(MediaCell::from_message)),
            tab => self.list.extend_from_iter(
                messages
                    .iter()
                    .filter_map(|message| SharedRow::from_message(tab, message)),
            ),
        }
    }

    fn open_media(&self, position: u32) {
        let (Some(chat_id), Some(item)) = (self.chat_id, self.media.get(position)) else {
            return;
        };
        let cell = item.borrow();
        viewer::present(
            &self.media.view,
            chat_id,
            cell.message_id,
            &cell.media,
            &cell.caption,
        );
    }

    fn open_row(&self, position: u32) {
        let Some(item) = self.list.get(position) else {
            return;
        };
        let row = item.borrow();
        if let Some(url) = &row.url {
            let window = self.list.view.root().and_downcast::<gtk::Window>();
            gtk::UriLauncher::new(url).launch(window.as_ref(), gio::Cancellable::NONE, |_| {});
        } else if let Some(media) = &row.media {
            file_action(media, &self.list.view);
        }
    }
}

/// A file's button: download, cancel, open a document, or play audio and voice notes.
fn file_action(media: &Media, parent: &impl IsA<gtk::Widget>) {
    let file = downloads::latest(&media.file);
    match media::media_state(&file) {
        MediaState::Download => downloads::download(&media.file),
        MediaState::Active => downloads::cancel(&media.file),
        MediaState::Open if media.kind == MediaKind::Document => {
            let window = parent.root().and_downcast::<gtk::Window>();
            media::playback::open_with_default_app(window.as_ref(), &file.local.path);
        }
        MediaState::Open => media::player::toggle_play(&file)
            .iter()
            .for_each(downloads::touch),
    }
}

fn caption_of(content: &MessageContent) -> String {
    MessageBody::of(content)
        .caption()
        .map(|caption| caption.text.clone())
        .unwrap_or_default()
}

/// A photo or video of the Media tab.
pub struct MediaCell {
    message_id: i64,
    media: Media,
    caption: String,
}

impl MediaCell {
    fn from_message(message: &Message) -> Option<Self> {
        Some(Self {
            message_id: message.id,
            media: media::media_of(&message.content)?,
            caption: caption_of(&message.content),
        })
    }
}

pub struct MediaCellWidgets {
    /// The message the recycled cell shows; late thumbnails for other messages are dropped.
    bound: Rc<Cell<i64>>,
    watch: Option<Watch>,
}

impl RelmGridItem for MediaCell {
    type Root = gtk::Picture;
    type Widgets = MediaCellWidgets;

    fn setup(_item: &gtk::ListItem) -> (gtk::Picture, MediaCellWidgets) {
        let picture = gtk::Picture::builder()
            .content_fit(gtk::ContentFit::Cover)
            .width_request(THUMB)
            .height_request(THUMB)
            .overflow(gtk::Overflow::Hidden)
            .build();
        picture.add_css_class("shared-thumb");
        let widgets = MediaCellWidgets {
            bound: Rc::new(Cell::new(0)),
            watch: None,
        };
        (picture, widgets)
    }

    fn bind(&mut self, widgets: &mut MediaCellWidgets, picture: &mut gtk::Picture) {
        widgets.bound.set(self.message_id);
        widgets.watch = self
            .media
            .image
            .as_ref()
            .map(|image| downloads::watch(image, |_| {}));
        show_thumbnail(picture, &widgets.bound, self.message_id, &self.media);
    }

    fn unbind(&mut self, widgets: &mut MediaCellWidgets, _picture: &mut gtk::Picture) {
        widgets.bound.set(0);
        widgets.watch = None;
    }
}

/// The picture of the file, or its minithumbnail until the picture is decoded.
fn show_thumbnail(picture: &gtk::Picture, bound: &Rc<Cell<i64>>, message_id: i64, media: &Media) {
    let size = (THUMB, THUMB);
    let show = {
        let (picture, bound) = (picture.clone(), bound.clone());
        move |texture: &gdk::Texture| {
            if bound.get() == message_id {
                picture.set_paintable(Some(texture));
            }
        }
    };

    if let Some(image) = &media.image {
        let (retry, show) = (image.clone(), show.clone());
        let cached = media::texture(image, size, move || {
            if let Some(texture) = media::texture(&retry, size, || {}) {
                show(&texture);
            }
        });
        if let Some(texture) = cached {
            picture.set_paintable(Some(&texture));
            return;
        }
    }
    let Some(bytes) = &media.mini else {
        return;
    };
    let (mini_picture, mini_bytes) = (picture.clone(), bytes.clone());
    let cached = media::mini_texture(bytes, size, move || {
        if mini_picture.paintable().is_some() {
            return;
        }
        if let Some(texture) = media::mini_texture(&mini_bytes, size, || {}) {
            mini_picture.set_paintable(Some(&texture));
        }
    });
    if let Some(texture) = cached {
        picture.set_paintable(Some(&texture));
    }
}

/// A file, voice note or link of the list tabs.
pub struct SharedRow {
    icon: &'static str,
    title: String,
    detail: String,
    media: Option<Media>,
    url: Option<String>,
}

impl SharedRow {
    fn from_message(tab: Tab, message: &Message) -> Option<Self> {
        let date = format::format_day(message.date);
        match tab {
            Tab::Media => None,
            Tab::Links => {
                let MessageBody::Text(text) = MessageBody::of(&message.content) else {
                    return None;
                };
                let url = markup::first_link(text)?;
                Some(Self {
                    icon: "insert-link-symbolic",
                    title: message_body::snippet(&url),
                    detail: date,
                    media: None,
                    url: Some(url),
                })
            }
            Tab::Files | Tab::Voice => {
                let media = media::media_of(&message.content)?;
                let (icon, title) = match tab {
                    Tab::Voice => ("audio-input-microphone-symbolic", media.title.clone()),
                    _ => ("text-x-generic-symbolic", media.title.clone()),
                };
                Some(Self {
                    icon,
                    title,
                    detail: format!("{}, {date}", media.detail),
                    media: Some(media),
                    url: None,
                })
            }
        }
    }
}

pub struct SharedRowWidgets {
    icon: gtk::Image,
    title: gtk::Label,
    detail: gtk::Label,
}

impl RelmListItem for SharedRow {
    type Root = gtk::Box;
    type Widgets = SharedRowWidgets;

    fn setup(_item: &gtk::ListItem) -> (gtk::Box, SharedRowWidgets) {
        relm4::view! {
            root = gtk::Box {
                set_spacing: 12,
                set_margin_all: 8,

                #[name = "icon"]
                gtk::Image {
                    set_pixel_size: 24,
                    set_valign: gtk::Align::Center,
                },

                gtk::Box {
                    set_orientation: gtk::Orientation::Vertical,
                    set_valign: gtk::Align::Center,
                    set_hexpand: true,

                    #[name = "title"]
                    gtk::Label {
                        set_xalign: 0.0,
                        set_ellipsize: gtk::pango::EllipsizeMode::End,
                    },

                    #[name = "detail"]
                    gtk::Label {
                        add_css_class: "caption",
                        add_css_class: "dim-label",
                        set_xalign: 0.0,
                        set_ellipsize: gtk::pango::EllipsizeMode::End,
                    },
                },
            }
        }

        (
            root,
            SharedRowWidgets {
                icon,
                title,
                detail,
            },
        )
    }

    fn bind(&mut self, widgets: &mut SharedRowWidgets, _root: &mut gtk::Box) {
        widgets.icon.set_icon_name(Some(self.icon));
        widgets.title.set_label(&self.title);
        widgets.detail.set_label(&self.detail);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_map_to_the_shared_media_filters() {
        assert_eq!(Tab::Media.filter(), SearchMessagesFilter::PhotoAndVideo);
        assert_eq!(Tab::Files.filter(), SearchMessagesFilter::Document);
        assert_eq!(Tab::Links.filter(), SearchMessagesFilter::Url);
        assert_eq!(Tab::Voice.filter(), SearchMessagesFilter::VoiceNote);
    }
}
