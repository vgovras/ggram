//! The media viewer: a photo that fits the window, or a video, GIF or video note playing
//! (Unigram's `GalleryWindow`). A dialog over the main window; Escape closes it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use relm4::adw::prelude::*;
use relm4::gtk::{gdk, gio, glib};
use relm4::{adw, gtk};

use crate::media::{self, Media, MediaKind, MediaState, Watch};

/// Space left around the dialog inside the window.
const WINDOW_MARGIN: i32 = 48;
const MIN_CONTENT: i32 = 320;

/// Opens `media` full size. A file that isn't local yet downloads with the user's
/// priority while the dialog shows its progress.
pub fn present(parent: &impl IsA<gtk::Widget>, media: &Media) {
    let window = parent.root().and_downcast::<gtk::Window>();
    let (width, height) = window
        .as_ref()
        .map_or((800, 600), |w| (w.width(), w.height()));
    let content = (
        (width - WINDOW_MARGIN).max(MIN_CONTENT),
        (height - WINDOW_MARGIN).max(MIN_CONTENT),
    );

    let stack = gtk::Stack::new();
    stack.add_css_class("osd");
    let spinner_page = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .build();
    spinner_page.append(&adw::Spinner::new());
    let progress = gtk::ProgressBar::builder().width_request(200).build();
    spinner_page.append(&progress);
    stack.add_named(&spinner_page, Some("loading"));

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&adw::HeaderBar::new());
    toolbar.set_content(Some(&stack));
    let dialog = adw::Dialog::builder()
        .title(if media.title.is_empty() {
            "Media"
        } else {
            &media.title
        })
        .content_width(content.0)
        .content_height(content.1)
        .child(&toolbar)
        .build();

    let viewer = Viewer {
        stack,
        progress,
        dialog: dialog.clone(),
        window,
        content,
        media: media.clone(),
        watch: Rc::default(),
    };
    viewer.start();
    // The watch (and with it the download interest) ends with the dialog.
    let watch = viewer.watch.clone();
    dialog.connect_closed(move |_| {
        watch.take();
    });
    dialog.present(Some(parent));
}

#[derive(Clone)]
struct Viewer {
    stack: gtk::Stack,
    progress: gtk::ProgressBar,
    dialog: adw::Dialog,
    window: Option<gtk::Window>,
    content: (i32, i32),
    media: Media,
    watch: Rc<RefCell<Option<Watch>>>,
}

impl Viewer {
    fn start(&self) {
        let file = media::latest(&self.media.file);
        if media::media_state(&file) == MediaState::Open {
            self.show(&file.local.path);
            return;
        }

        self.stack.set_visible_child_name("loading");
        if media::media_state(&file) == MediaState::Download {
            media::download(&self.media.file);
        }
        let viewer = self.clone();
        let is_shown = Cell::new(false);
        let watch = media::watch(&self.media.file, move |file| {
            viewer.progress.set_fraction(media::progress(file));
            if file.local.is_downloading_completed && !is_shown.replace(true) {
                viewer.show(&file.local.path);
            }
        });
        self.watch.replace(Some(watch));
    }

    fn show(&self, path: &str) {
        match self.media.kind {
            MediaKind::Photo => self.show_photo(path),
            _ => self.show_video(path),
        }
    }

    /// The photo fits the window, decoded to that size on a worker thread. A double click
    /// switches to its real size and back.
    fn show_photo(&self, path: &str) {
        let picture = gtk::Picture::builder()
            .content_fit(gtk::ContentFit::Contain)
            .can_shrink(true)
            .build();
        let scrolled = gtk::ScrolledWindow::builder().child(&picture).build();
        self.stack.add_named(&scrolled, Some("photo"));
        self.stack.set_visible_child_name("photo");

        let (path, max) = (path.to_owned(), self.content);
        let fitted = picture.clone();
        let fit_path = path.clone();
        glib::spawn_future_local(async move {
            if let Some(texture) = media::decode_fit(fit_path, max).await {
                fitted.set_paintable(Some(&texture));
            }
        });

        let is_actual_size = Rc::new(Cell::new(false));
        let click = gtk::GestureClick::new();
        click.connect_pressed(move |gesture, presses, _, _| {
            if presses != 2 {
                return;
            }
            gesture.set_state(gtk::EventSequenceState::Claimed);

            let is_actual = !is_actual_size.get();
            is_actual_size.set(is_actual);
            picture.set_can_shrink(!is_actual);
            picture.set_content_fit(if is_actual {
                gtk::ContentFit::ScaleDown
            } else {
                gtk::ContentFit::Contain
            });
            let (picture, path) = (picture.clone(), path.clone());
            glib::spawn_future_local(async move {
                let texture = if is_actual {
                    gio::spawn_blocking(move || gdk::Texture::from_filename(path).ok())
                        .await
                        .ok()
                        .flatten()
                } else {
                    media::decode_fit(path, max).await
                };
                if let Some(texture) = texture {
                    picture.set_paintable(Some(&texture));
                }
            });
        });
        scrolled.add_controller(click);
    }

    /// Plays with GTK's media backend. When it can't (a missing codec), the file opens in
    /// the system's default application instead.
    fn show_video(&self, path: &str) {
        let stream = gtk::MediaFile::for_filename(path);
        stream.set_loop(self.media.kind == MediaKind::Animation);
        let video = gtk::Video::builder()
            .media_stream(&stream)
            .autoplay(true)
            .build();
        self.stack.add_named(&video, Some("video"));
        self.stack.set_visible_child_name("video");

        let viewer = self.clone();
        let path = path.to_owned();
        stream.connect_error_notify(move |stream| {
            if stream.error().is_none() {
                return;
            }
            viewer.dialog.close();
            open_with_default_app(viewer.window.as_ref(), &path);
        });
        self.dialog.connect_closed(move |_| {
            video.set_media_stream(None::<&gtk::MediaStream>);
        });
    }
}

/// Opens a file in the system's default application.
pub fn open_with_default_app(window: Option<&gtk::Window>, path: &str) {
    let launcher = gtk::FileLauncher::new(Some(&gio::File::for_path(path)));
    launcher.launch(window, gio::Cancellable::NONE, |_| {});
}
