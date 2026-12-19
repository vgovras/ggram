use std::cell::{Cell, RefCell};
use std::rc::Rc;

use relm4::gtk;
use relm4::gtk::{gdk, prelude::*};
use tdlib_rs::types::File;

use crate::features::media;
use crate::features::media::downloads::{self, Watch};
use crate::features::media::{Media, MediaKind, MediaState};
use crate::libs::format;

/// The widgets of a message's media: a picture with overlays, or a card. Both are built
/// once in `setup` and only shown or hidden in `bind`.
#[derive(Clone)]
pub struct MediaContent {
    pub picture_box: gtk::Overlay,
    picture: gtk::Picture,
    button: gtk::Image,
    chip: gtk::Label,
    stamp: gtk::Label,
    progress: gtk::ProgressBar,
    pub card: gtk::Box,
    card_button: gtk::Button,
    card_title: gtk::Label,
    card_detail: gtk::Label,
    waveform: gtk::DrawingArea,
    waveform_data: Rc<RefCell<Vec<u8>>>,
    /// The message the recycled widgets show now; late results for other rows are dropped.
    message_id: Rc<Cell<i64>>,
    /// The row's interest in its media file; dropped when the row is unbound.
    watch: Rc<RefCell<Vec<Watch>>>,
}

impl MediaContent {
    pub fn new() -> Self {
        relm4::view! {
            #[name = "picture_box"]
            gtk::Overlay {
                add_css_class: "media",
                set_visible: false,
                // Rounds the corners: GTK clips to the border radius.
                set_overflow: gtk::Overflow::Hidden,

                #[name = "picture"]
                gtk::Picture {
                    set_can_shrink: true,
                    set_content_fit: gtk::ContentFit::Cover,
                },

                add_overlay: button = &gtk::Image {
                    add_css_class: "osd",
                    add_css_class: "media-button",
                    set_pixel_size: 24,
                    set_halign: gtk::Align::Center,
                    set_valign: gtk::Align::Center,
                    set_can_target: false,
                },

                add_overlay: chip = &gtk::Label {
                    add_css_class: "osd",
                    add_css_class: "media-chip",
                    set_halign: gtk::Align::Start,
                    set_valign: gtk::Align::Start,
                    set_can_target: false,
                },

                add_overlay: stamp = &gtk::Label {
                    add_css_class: "osd",
                    add_css_class: "media-chip",
                    add_css_class: "numeric",
                    set_halign: gtk::Align::End,
                    set_valign: gtk::Align::End,
                    set_can_target: false,
                },

                add_overlay: progress = &gtk::ProgressBar {
                    add_css_class: "osd",
                    set_valign: gtk::Align::End,
                    set_visible: false,
                    set_can_target: false,
                },
            },

            #[name = "card"]
            gtk::Box {
                set_spacing: 8,
                set_visible: false,

                #[name = "card_button"]
                gtk::Button {
                    add_css_class: "circular",
                    add_css_class: "suggested-action",
                    add_css_class: "card-button",
                    set_valign: gtk::Align::Center,
                },

                gtk::Box {
                    set_orientation: gtk::Orientation::Vertical,
                    set_valign: gtk::Align::Center,

                    #[name = "card_title"]
                    gtk::Label {
                        add_css_class: "heading",
                        set_xalign: 0.0,
                        set_ellipsize: gtk::pango::EllipsizeMode::End,
                        set_single_line_mode: true,
                        set_max_width_chars: 28,
                    },

                    #[name = "waveform"]
                    gtk::DrawingArea {
                        add_css_class: "waveform",
                        set_content_width: WAVEFORM_WIDTH,
                        set_content_height: WAVEFORM_HEIGHT,
                        set_halign: gtk::Align::Start,
                        set_visible: false,
                    },

                    #[name = "card_detail"]
                    gtk::Label {
                        add_css_class: "caption",
                        add_css_class: "card-detail",
                        add_css_class: "dim-label",
                        set_xalign: 0.0,
                        set_ellipsize: gtk::pango::EllipsizeMode::End,
                        set_single_line_mode: true,
                    },
                },
            },
        }

        let content = MediaContent {
            picture_box,
            picture,
            button,
            chip,
            stamp,
            progress,
            card,
            card_button,
            card_title,
            card_detail,
            waveform,
            waveform_data: Rc::default(),
            message_id: Rc::default(),
            watch: Rc::default(),
        };
        connect_media(&content);
        content
    }

    pub fn unbind(&self) {
        self.message_id.set(0);
        self.watch.borrow_mut().clear();
    }

    /// Shows the message's media, or hides the media widgets. Returns whether the time is on
    /// a chip over the picture instead of in the text row.
    pub fn bind(
        &self,
        message_id: i64,
        media: Option<&Media>,
        has_no_text: bool,
        date: &str,
    ) -> bool {
        self.message_id.set(message_id);
        self.watch.borrow_mut().clear();
        self.picture_box.set_visible(false);
        self.card.set_visible(false);
        let Some(media) = media else {
            return false;
        };

        let has_stamp = media.kind.is_visual() && has_no_text;
        if media.kind.is_visual() {
            self.bind_picture(message_id, media);
            self.stamp
                .set_markup(&crate::modules::message_body::receipt_markup(date));
        } else {
            self.card.set_visible(true);
            self.card_title.set_label(&media.title);
            let is_voice = media.kind == MediaKind::VoiceNote;
            self.card_title.set_visible(!is_voice);
            self.waveform.set_visible(is_voice);
            self.waveform_data.replace(media.waveform.clone());
            self.waveform.queue_draw();
        }
        self.stamp.set_visible(has_stamp);

        refresh_media(self, media, &downloads::latest(&media.file));
        let (view, shown) = (self.clone(), media.clone());
        let watch = downloads::watch(&media.file, move |file| {
            refresh_media(&view, &shown, file);
        });
        self.watch.borrow_mut().push(watch);

        let file = downloads::latest(&media.file);
        if media::auto_downloads(media) && media::media_state(&file) == MediaState::Download {
            downloads::download(&media.file);
        }
        has_stamp
    }

    /// The picture's size is final here, before any download: the placeholder paintable
    /// reports it, and textures are decoded to exactly it.
    fn bind_picture(&self, message_id: i64, media: &Media) {
        let size = media.size;
        // The shown picture is another file than the one the viewer opens: interest in it
        // too, so a row scrolled past cancels its pending download.
        if let Some(image) = &media.image {
            let watch = downloads::watch(image, |_| {});
            self.watch.borrow_mut().push(watch);
        }
        self.picture_box.set_visible(true);
        self.picture_box.set_size_request(-1, size.1);
        self.picture_box.set_css_classes(match media.kind {
            MediaKind::VideoNote => &["media", "circle"],
            MediaKind::Sticker => &["media", "sticker"],
            _ => &["media"],
        });
        self.picture.set_paintable(Some(&media::placeholder(size)));

        let has_full = Rc::new(Cell::new(false));
        let show = {
            let (picture, current, has_full) = (
                self.picture.clone(),
                self.message_id.clone(),
                has_full.clone(),
            );
            let id = message_id;
            move |texture: &gdk::Texture, is_full: bool| {
                if current.get() != id || (has_full.get() && !is_full) {
                    return;
                }
                has_full.set(has_full.get() || is_full);
                picture.set_paintable(Some(texture));
            }
        };

        if let Some(image) = media.image.clone() {
            let on_full = show.clone();
            let cached = media::texture(&image, size, {
                let image = image.clone();
                move || {
                    if let Some(texture) = media::texture(&image, size, || {}) {
                        on_full(&texture, true);
                    }
                }
            });
            if let Some(texture) = cached {
                show(&texture, true);
                return;
            }
        }
        if let Some(bytes) = &media.mini {
            let on_mini = show.clone();
            let cached = media::mini_texture(bytes, size, {
                let bytes = bytes.clone();
                move || {
                    if let Some(texture) = media::mini_texture(&bytes, size, || {}) {
                        on_mini(&texture, false);
                    }
                }
            });
            if let Some(texture) = cached {
                show(&texture, false);
            }
        }
    }
}

/// Narrow enough for a voice card to fit the chat pane at its smallest width.
const WAVEFORM_WIDTH: i32 = 96;
const WAVEFORM_HEIGHT: i32 = 24;
const BAR_WIDTH: f64 = 3.0;
pub(crate) const BAR_STEP: i32 = 5;
const MIN_BAR_HEIGHT: f64 = 4.0;

/// The button, chip, progress bar and card text for the file's state.
fn refresh_media(widgets: &MediaContent, media: &Media, file: &File) {
    let state = media::media_state(file);
    let is_active = state == MediaState::Active;
    let is_playing = media::player::is_playing(file);
    let total = format::format_file_size(file.size.max(file.expected_size));
    let done = format::format_file_size(if file.remote.is_uploading_active {
        file.remote.uploaded_size
    } else {
        file.local.downloaded_size
    });
    let transfer = format!("{done} / {total}");

    if media.kind.is_visual() {
        let icon = match (media.kind, state) {
            (MediaKind::Photo | MediaKind::Sticker, _) => None,
            (_, MediaState::Active) => Some("ggram-stop-symbolic"),
            (_, MediaState::Download) => Some("ggram-download-symbolic"),
            (_, MediaState::Open) => Some("ggram-play-symbolic"),
        };
        widgets.button.set_visible(icon.is_some());
        widgets.button.set_icon_name(icon);

        let chip = match media.kind {
            _ if is_active => transfer,
            MediaKind::Photo | MediaKind::Sticker => String::new(),
            _ => format::format_duration(media.duration),
        };
        widgets.chip.set_visible(!chip.is_empty());
        widgets.chip.set_label(&chip);
        widgets.progress.set_visible(is_active);
        widgets.progress.set_fraction(media::progress(file));
        return;
    }

    let icon = match (media.kind, state) {
        (_, MediaState::Active) => "ggram-stop-symbolic",
        (_, MediaState::Download) => "ggram-download-symbolic",
        (MediaKind::Document, MediaState::Open) => "document-open-symbolic",
        (_, MediaState::Open) if is_playing => "ggram-pause-symbolic",
        (_, MediaState::Open) => "ggram-play-symbolic",
    };
    widgets.card_button.set_icon_name(icon);
    widgets
        .card_detail
        .set_label(if is_active { &transfer } else { &media.detail });
}

/// Hooks the media widgets up: the waveform's drawing and the clicks.
fn connect_media(widgets: &MediaContent) {
    let data = widgets.waveform_data.clone();
    widgets
        .waveform
        .set_draw_func(move |area, cr, width, height| {
            draw_waveform(area, cr, width, height, &data.borrow());
        });

    // A click on the picture opens the viewer; the card's button downloads, plays or opens.
    let click = gtk::GestureClick::builder()
        .button(gdk::BUTTON_PRIMARY)
        .build();
    let id = widgets.message_id.clone();
    click.connect_released(move |gesture, _, _, _| {
        if let Some(widget) = gesture.widget() {
            let _ = widget.activate_action("msg.open-media", Some(&id.get().to_variant()));
        }
    });
    widgets.picture_box.add_controller(click);

    let id = widgets.message_id.clone();
    widgets.card_button.connect_clicked(move |button| {
        let _ = button.activate_action("msg.media-action", Some(&id.get().to_variant()));
    });
}

/// One round-capped bar per sample, 3 px wide with 2 px gaps, in the label's colour.
pub(crate) fn draw_waveform(
    area: &gtk::DrawingArea,
    cr: &relm4::gtk::cairo::Context,
    width: i32,
    height: i32,
    samples: &[u8],
) {
    if samples.is_empty() {
        return;
    }

    let color = area.color();
    cr.set_source_rgba(
        f64::from(color.red()),
        f64::from(color.green()),
        f64::from(color.blue()),
        f64::from(color.alpha()),
    );
    cr.set_line_width(BAR_WIDTH);
    cr.set_line_cap(relm4::gtk::cairo::LineCap::Round);
    let bars = usize::try_from(width / BAR_STEP).unwrap_or_default().max(1);
    for bar in 0..bars {
        let sample = samples[bar * samples.len() / bars];
        let bar_height = (f64::from(sample) / 31.0 * f64::from(height)).max(MIN_BAR_HEIGHT);
        let x = bar as f64 * f64::from(BAR_STEP) + BAR_WIDTH / 2.0;
        let top = (f64::from(height) - bar_height) / 2.0 + BAR_WIDTH / 2.0;
        cr.move_to(x, top);
        cr.line_to(x, top + bar_height - BAR_WIDTH);
    }
    let _ = cr.stroke();
}
