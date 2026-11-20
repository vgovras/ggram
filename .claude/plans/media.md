# Plan: media in messages (phase 1)

Code is not written. Sources used:
- tdlib-rs 1.4.0 `generated.rs` (volume `ggram_cargo-target`), signatures below are copied from it.
- Unigram `develop`, saved read-only in the scratchpad `unigram-media/`: `PhotoContent.xaml(.cs)`, `VideoContent.xaml(.cs)`, `StickerContent.xaml(.cs)`, `DocumentContent.xaml(.cs)`, `VoiceNoteContent.xaml`, `AspectView.cs`, `App.xaml`, `Accent.xaml`.
- ggram: `avatars.rs`, `message_row.rs`, `chat_view.rs`, `markup.rs`, `td.rs`, `bench.rs`, `Dockerfile`, `scripts/appimage.sh`.

Not verified (no container runs allowed while writing the plan): Fedora package names and the AppImage size numbers. Step 0 of the order checks them.

## Scope

Phase 1: Photo, Video, Animation (GIF, preview only), VideoNote, Sticker (static WebP; animated ones as their thumbnail), Document, Audio, VoiceNote.
Phase 2 (list only): albums (`media_album_id`), animated TGS / WebM stickers, GIF autoplay in the bubble, link previews, custom emoji, spoilers and self-destructing media, paid media, round video playback inside the bubble.

## Unigram metrics to copy

| Thing | Value | Source |
|---|---|---|
| Photo, video, animation max size | 432 × 432 | `App.xaml` `TelegramMediaMaxWidth/Height` |
| Photo, video, animation min size | 96 × 96 | `TelegramMediaMinWidth/Height` |
| Fit rule | source size; if larger than max, scale by `min(maxW/w, maxH/h)`; then raise to min | `AspectView.MeasureOverride` |
| Overlay corner radius (chips, buttons on media) | 10 | `Accent.xaml` `MessageOverlayCornerRadius` |
| Play / download button | 48 px circle, background `#54000000` (black 33%) | `VideoContent.xaml` |
| Duration / size chip | corner 10, margin 4 | `VideoContent.xaml` |
| Video note | 224 × 224 | `AspectView` (`VideoNote`) |
| Sticker | max 224 × 224 (animated emoji in text: 180 × 0.625) | `StickerContent.xaml` / `.cs` |
| Secret / location | 320 × 200 (not used) | `Constants.SecretSize` |
| Document / audio / voice | 48 px circular button, 8 px gap, title 14, subtitle caption | `DocumentContent.xaml`, `VoiceNoteContent.xaml` |
| Download priorities | thumbnails 1, user-started full file 30, cancel when the row leaves | `PhotoContent.xaml.cs` (`DownloadFile(.., 1)`, `.., 30`, `CancelDownloadFile`) |
| Placeholder | minithumbnail, blurred (radius 3) until the real image is local | `ThumbnailContent` / `UpdateThumbnail` |

ggram keeps its bubble metrics (max ~432 px, radius 15). Media width never exceeds 432.

## TDLib data per type (tdlib-rs 1.4.0)

Shared:
- `File { id: i32, size: i64, expected_size: i64, local: LocalFile, remote: RemoteFile }`.
- `LocalFile { path, can_be_downloaded, can_be_deleted, is_downloading_active, is_downloading_completed, download_offset, downloaded_prefix_size, downloaded_size }`.
- `RemoteFile { id, unique_id, is_uploading_active, is_uploading_completed, uploaded_size }`.
- `Minithumbnail { width, height, data: String }`: `data` is base64 JPEG text (JSON form of TDLib bytes); decode with `glib::base64_decode`, no new crate.
- `Thumbnail { format: ThumbnailFormat (Jpeg | Gif | Mpeg4 | Png | Tgs | Webm | Webp), width, height, file }`.
- `download_file(file_id: i32, priority: i32 (1-32), offset: i64, limit: i64, synchronous: bool, client_id) -> Result<File, Error>`; `synchronous = false` returns at once and progress comes through `Update::File(UpdateFile { file })`.
- `cancel_download_file(file_id: i32, only_if_pending: bool, client_id) -> Result<(), Error>`.
- `get_file(file_id: i32, client_id)` for a fresh `File`.

| Content | Fields used | Displayed file | Auto download (bind of a visible row) | On click |
|---|---|---|---|---|
| `MessagePhoto { photo, caption, show_caption_above_media, has_spoiler, is_secret }` | `Photo { minithumbnail, sizes: Vec<PhotoSize { type, photo: File, width, height, progressive_sizes }> }` | smallest `PhotoSize` with `width >= display width` (else the largest) | that size, priority 1 | viewer: the largest size, priority 30 |
| `MessageVideo { video, cover, caption, .. }` | `Video { duration, width, height, file_name, mime_type, supports_streaming, minithumbnail, thumbnail: Option<Thumbnail>, video: File }` | `thumbnail.file` (JPEG), else minithumbnail | thumbnail only, priority 1 | `video.video`, priority 30, then play |
| `MessageAnimation { animation, caption, .. }` | `Animation { duration, width, height, minithumbnail, thumbnail, animation: File }` (MPEG4) | thumbnail | thumbnail only | like video, no sound control |
| `MessageVideoNote { video_note, is_viewed }` | `VideoNote { duration, length (square side), waveform, minithumbnail, thumbnail, video: File }` | thumbnail, circle mask, 224 px | thumbnail | like video |
| `MessageSticker { sticker, is_premium }` | `Sticker { width, height, emoji, format: StickerFormat (Webp | Tgs | Webm), full_type, thumbnail, sticker: File }` | Webp: `sticker.sticker`; Tgs / Webm: `thumbnail.file` (Webp) | the displayed file, priority 1 | nothing in phase 1 |
| `MessageDocument { document, caption }` | `Document { file_name, mime_type, minithumbnail, thumbnail, document: File }` | card (thumbnail 48 px if present) | thumbnail only | download (priority 30), then `gtk::FileLauncher` |
| `MessageAudio { audio, caption }` | `Audio { duration, title, performer, file_name, mime_type, album_cover_thumbnail, audio: File }` | card | cover only | download, then play with `gtk::MediaFile` (or open) |
| `MessageVoiceNote { voice_note, caption, is_listened }` | `VoiceNote { duration, waveform: String (5-bit packed, base64), mime_type, voice: File }` | card with play button | `voice` when `size <= 512 KB`, priority 1 (voice notes are small), else on click | play / pause |

Captions: `caption: FormattedText` becomes the bubble text, through the existing `markup::formatted`. Today `markup::content` and `td::message_text` collapse media into "Photo, caption"; the bubble must stop using that, while previews, replies, notifications and "Copy Text" keep `td::message_text`. `show_caption_above_media` is ignored in phase 1.

Own messages: a pending message shows its local file (`is_downloading_completed`) and an upload ring from `remote.uploaded_size / size` fed by `Update::File`.

## Architecture

### New `src/media.rs` (not an extension of `avatars.rs`)

Why: `avatars.rs` is a one-shot loader (download synchronously, decode the whole file to a texture, one texture per file id). Media needs four more things: decode at the *display size* (a 1280 × 960 photo decoded whole costs 5 MB per row and a long GPU upload; display is ≤ 432 × 432), a cover crop, progress and cancel for downloads, and a viewer path that decodes at window size. Growing `avatars.rs` would mix both; its callers (`ChatList`, header, rows) stay untouched.

Contents:
- **File registry** (thread-local, main thread only): `FILES: HashMap<i32, File>` last known state, `WATCHERS: HashMap<i32, Vec<(u64, Box<dyn Fn(&File)>)>>`.
  - `media::file_updated(file: File)` is called from `App::route` for `Update::File`; it stores the state and calls the watchers of that id (a map lookup per update; an updateFile storm for files nobody watches costs one insert).
  - `media::watch(file: &File, on_change) -> Subscription`: `Subscription` is a guard; `Drop` unsubscribes (no GObject subclass). Rows keep it in their widgets struct, replaced on `bind`, dropped on `unbind`.
  - `media::latest(file: &File) -> File`: the registry state if newer than the row's snapshot (rows are immutable).
- **Texture cache**: `TEXTURES: HashMap<(i32 file_id, u16 w, u16 h), gdk::Texture>` plus `WAITERS` (same one-load-per-key pattern as `avatars`).
  - `media::picture(file, size, mode, on_ready) -> Option<gdk::Texture>`: returns the cached texture or starts the load and later calls `on_ready`.
  - Load = (download if needed) + decode on `gio::spawn_blocking`: `gdk_pixbuf::Pixbuf::from_file_at_scale` to the covering size, `new_subpixbuf` for the crop (`cover_rect`, pure), `gdk::Texture::for_pixbuf`. Pixbuf loading goes through glycin like the icons (`glycin-loaders` already installed: JPEG, PNG, WebP). `gtk::gdk_pixbuf` is re-exported by gtk4, so no new dependency.
  - Because every texture has *exactly* the target size, `gtk::Picture`'s natural width equals the planned width, and a thumbnail swapped for the real image causes no relayout.
  - Minithumbnail: `glib::base64_decode` then the same blocking decode (key `Mini(hash of data)`), shown scaled up by `gtk::Picture` (`content-fit: cover`); the bilinear upscale gives the soft look Unigram builds with a blur.
- **Download control**: `media::download(file_id, priority)` (`synchronous = false`), `media::cancel(file_id)`. A per-file counter of bound rows decides cancel: the last row that unbinds cancels a *pending* download (`only_if_pending = true`), so scrolling fast past rows does not queue photos, while an active user-started download (priority 30) is never cancelled by scrolling.
- `media::clear()` on log out (like `avatars::clear`).

### Row model (`message_row.rs`)

- `MessageRow` gets `media: Option<Media>`; `Media` is plain data, `Clone`:
  - `kind: MediaKind { Photo, Video, Animation, VideoNote, Sticker, Document, Audio, VoiceNote }`
  - `size: (i32, i32)`: the final widget size from `media_size` (pure), known before any download.
  - `file: File` (displayed or main file), `thumb: Option<File>`, `mini: Option<Vec<u8>>`, `duration: i32`, `title: String`, `subtitle: String` (size text), `waveform: Option<Vec<u8>>`, `is_circle: bool`.
- `build_row` (chat_view) builds it from `Message.content` in one `match`, next to `set_content`. `set_content` splits: text messages as today; media messages put `caption` in `markup`/`plain`/`formatted` (`formatted` stays `None`: media captions are not editable in ggram yet).
- Widgets, created once in `setup` (no structure change at bind): between `reply` and the text row, a `gtk::Overlay media` holding `gtk::Picture` (cover) and overlay children: play button (48 px circle, `osd` class), duration chip, progress ring (`gtk::Spinner` plus a `gtk::ProgressBar`-style fraction label, see below), and a `gtk::Box card` for Document / Audio / Voice (48 px circle button, title, subtitle, waveform `DrawingArea` for voice). All hidden by default; `bind` shows the ones the kind needs.
- Fixed size: `media.set_size_request(-1, h)` only; width comes from the texture's exact intrinsic width (`picture` returns exactly `w × h`) and shrinks with `can_shrink` when the column is narrower (360 px window). Height never depends on the width, so resizing the window does not re-measure media rows, and the row height is final at `bind`, before any download. A `hexpand` picture stretches to the caption if the caption is wider than the media (`cover` crops).
- Date and receipt on media (decision 3B): a chip overlaid on the media's bottom-end corner (`gtk::Label` in the media `Overlay`, `media-chip` class: black 33% background, white text, radius 10, margin 4, 12 px). When the message has a caption, the date stays in the text row as today. Stickers use the same chip.
- Stickers: no bubble background (`sticker` CSS class on the bubble: transparent, no padding); the time sits on a small chip. Video notes: circle mask (CSS `border-radius: 999px; overflow: hidden` on the picture box).
- `bind`: set size, show/hide children, call `media::picture(...)` for the planned size; thumbnails first (`mini`, then `thumb` / small `PhotoSize`), then the display file; a `Rc<Cell<i32>>` bound-id guard like `avatars::bind` drops late results for a recycled widget; `media::watch(file)` for the progress ring of any file that is downloading or uploading.
- `unbind` (`RelmListItem::unbind(&mut self, &mut Self::Widgets, &mut Self::Root)`, checked in relm4 0.11 `typed_view/list.rs`; default no-op): drop the `Subscription`, `media::release(file_id)` (cancel pending download when no other row is bound to it).
- Click: `GestureClick` on the media box emits `ChatViewMsg::OpenMedia(message_id)` through the `msg.*` action group (new action `msg.open-media`, not in the context menu). Cards: the 48 px button emits `msg.media-action(id)`: download → cancel → open (state machine in `ChatView::media_action`, pure `media_state(file) -> {Download, Downloading(f), Open}` with tests).

### Viewer (`src/media_viewer.rs`)

- `adw::Dialog` (follows window size, content width/height = window minus margins), `ESC` closes (dialog default). Dark background from libadwaita: the `osd` style class or `var(--window-fg-color)` mixed with transparency, never a hex colour.
- Photo: `gtk::Picture` (`content-fit: contain`) in a `gtk::ScrolledWindow`; zoom-to-fit by default, `GestureZoom` and Ctrl+scroll set a scale; double click toggles 100% / fit. The texture is decoded at *window* size on the blocking pool (not through the row cache); while the large size downloads (priority 30), the row's displayed texture is shown with a spinner.
- Video / animation / video note: `gtk::Video` with `gtk::MediaFile::for_filename` after the download completes (progress ring inside the dialog until then, `media::watch`), autoplay, built-in controls; closing the dialog stops the stream (`set_media_stream(None)`).
- Needs the GTK media backend (see Container).

### Audio / voice

- One player at a time: `thread_local CURRENT: RefCell<Option<(file_id, gtk::MediaFile)>>` in `media.rs`; starting another pauses the first. Position is shown by the duration label (`MediaStream::timestamp` notify, coarse: once per second so rows do not redraw per frame).
- Waveform: pure `decode_waveform(&str) -> Vec<u8>` (5-bit samples from base64) with a test; drawn by one `gtk::DrawingArea` per voice row with the pinned-line pattern (state in a `Rc<Cell>`, `queue_draw` only on change). Cheap, included; if it slips, a plain progress bar replaces it.
- Voice notes are OGG / Opus: needs the plugins listed under Container.

## Smoothness rules (AGENTS.md) applied

- No decode on the main thread: all image decode in `gio::spawn_blocking`; `MediaFile` / `Video` open only after a click.
- Sizes from TDLib: `media_size(w, h)` in `build_row`; the media widget height is set in `bind` from `Media.size`, identical before and after loading. Texture size equals the planned size.
- Downloads only for rows that are bound (visible plus GTK's recycled 205 rows: a bound row can be offscreen, so thumbnails are cheap and capped at 1 priority; cancellation on `unbind` keeps scroll bursts from queueing).
- No opacity animations; the swap minithumbnail → texture is an immediate `set_paintable` (no fade). `appear` CSS animation of new messages stays as it is (it exists today).
- History pages still go in with one `splice`; media rows are built in `build_row` like text rows (no async work there, only data).
- `Update::File` handling must not touch `Store` or the chat list: it goes only to `media::file_updated`.
- Bench: see below.

## Bench (`bench.rs`)

- Synthetic history gets about 20% media messages: photos (landscape, portrait, panorama), video with thumbnail, a sticker, a document, a voice note, a captioned photo.
- No TDLib in the bench: `bench::media_files()` writes a few PNG / JPEG files once to `$XDG_DATA_HOME/bench-media/` (a `cairo::ImageSurface` gradient with text), and the synthetic `File`s are `is_downloading_completed = true` with those paths. That exercises the real decode-at-size path.
- Scenarios stay the same; media rows appear in "Open chat and go back", "Switch chat", "Resize, collapsed, chat open". Add one scenario "Scroll media history" (fast scroll through 200 messages, frame p95).
- Thresholds: unchanged (layout p95 ≤ 4 ms resize, ≤ 16 ms breakpoint / chat opening). Baseline today already exceeds them in the headless Cairo run (see the S-features report), so the gate is "no worse than the run without media rows, with the same message count"; record both numbers in the plan when implemented.
- Risk to measure: `gtk::Overlay` + `Picture` + several hidden overlay children per row multiply the widgets GTK keeps for 205 recycled rows. Keep hidden children cheap (`set_visible(false)`; build the voice card and waveform lazily on first use, not in `setup`, if the numbers move).

## Container: Dockerfile and AppImage (to verify in step 0)

- `gtk4` loads media through a module: `GtkMediaFile` uses the GStreamer backend (`libmedia-gstreamer.so` in `/usr/lib64/gtk-4.0/4.0/media/`). Check with `dnf repoquery --whatprovides '*/libmedia-gstreamer.so'` which Fedora package owns it (`gtk4` or a split package) and whether GTK 4.24 also ships an FFmpeg backend. Without a backend `MediaFile` shows "no media backend" and nothing plays.
- Packages to try in the `dev` stage: `gstreamer1-plugins-base` (OGG, Opus, Vorbis, audioconvert, playback), `gstreamer1-plugins-good` (isomp4, matroska, VP8 / VP9 through libvpx, autodetect sinks), `gstreamer1-plugin-libav` (AAC and others from `ffmpeg-free`), and an H.264 decoder: Fedora's `ffmpeg-free` ships without H.264, so use `gstreamer1-plugin-openh264` (Cisco binary from the `fedora-cisco-openh264` repo, enabled by default on Fedora; verify it exists in the container's repo set). Telegram videos and GIFs (MPEG4) are H.264 / AAC, voice notes Opus: without openh264 only voice and audio would play.
- Audio output: `pipewire-gstreamer` or `gstreamer1-plugins-good` `pulsesink` with the host's PulseAudio / PipeWire socket mounted in `compose.yaml` (the same way the Wayland and D-Bus sockets are passed). Video needs `gstreamer1-plugins-bad-free` (`gtkglsink` is not needed: GTK's media module uses its own sink).
- WebP: `glycin-loaders` is already installed; it covers WebP stickers and JPEG / PNG photos.
- AppImage: `linuxdeploy-plugin-gtk` does not bundle GStreamer. Add `linuxdeploy-plugin-gstreamer.sh` (downloaded like the gtk plugin in the `Dockerfile`) and `--plugin gstreamer` in `scripts/appimage.sh`. It copies the GStreamer core, plugin scanner and the plugins that are installed; the GTK media module has to be added too (`libmedia-gstreamer.so`, the gtk plugin copies `gtk-4.0` modules; check it lands in the AppDir). Expected growth is tens of megabytes (estimate, not measured): GStreamer core and base / good about 15–25 MB squashfs-compressed, libav about 10–15 MB more. Redistributing Cisco's openh264 binary inside an AppImage is not allowed by its licence terms unless distributed by Cisco: leave it out of the AppImage and document that H.264 playback needs the system plugin (Open question 2).
- H.264 (decision 2A, refined): the AppImage bundles GStreamer and its hook points `GST_PLUGIN_SYSTEM_PATH` at the bundle, so the host's openh264 plugin is *not* visible there. In the AppImage, video and GIF are therefore "Open with Default App" (`gtk::FileLauncher`) unless the bundle contains a decoder; voice, audio and VP8 / VP9 / Opus keep playing. In the dev container (`make run`) openh264 is installed, so video plays there. Verify both in step 0 and 9 and write it into AGENTS.md "Container gotchas".
- Update AGENTS.md "Container gotchas" with each of the above as it is confirmed.

## Files and functions that change

- New: `src/media.rs`, `src/media_viewer.rs`.
- `src/media.rs`: the pure helpers `media_size`, `cover_rect`, `format_duration` ("1:05", "1:02:03"), `format_file_size` ("1.2 MB"), `photo_size_for`, `decode_waveform`, `media_state`, with their unit tests, live here (another session edits `td.rs` in parallel).
- `src/td.rs`: only `caption_of(&MessageContent) -> Option<&FormattedText>`; `message_text` unchanged.
- `src/message_row.rs`: `Media`, `MediaKind`, new widgets, `bind` / `unbind`, `msg.open-media` / `msg.media-action`.
- `src/chat_view.rs`: `build_row` media branch, `OpenMedia`, `media_action`, viewer calls, caption handling in `set_content`; `MESSAGE_ACTIONS` additions.
- `src/app.rs`: `route`: `Update::File(u) => media::file_updated(u.file)`; `AuthorizationState::Closed` → `media::clear()`.
- `src/markup.rs`: `content` returns the caption markup for media (a `caption_of(&MessageContent) -> Option<&FormattedText>` helper in `td.rs`).
- `src/bench.rs`, `data/style.css` (`.media-overlay`, `.sticker`, `.media-chip`, circular mask), `Dockerfile`, `compose.yaml`, `scripts/appimage.sh`, `Cargo.toml` (none expected: `gdk_pixbuf` and `glib::base64_decode` come with gtk4 / glib).
- `AGENTS.md`: Scope (media in bubbles), Layout (`media.rs`, `media_viewer.rs`), How data flows (item: `Update::File` goes to `media`, not `Store`; downloads start in `bind`, cancel in `unbind`), Container gotchas (GStreamer, codecs, audio sockets, AppImage).

## Order of implementation

0. Verify packages and the media backend in the container (no code): `dnf repoquery`, check `ls /usr/lib64/gtk-4.0/4.0/media`, pick the H.264 route; write the findings into this plan.
1. Pure helpers in `media.rs` with tests (sizes, cover rect, durations, file sizes, waveform, state machine).
2. `media.rs`: registry, texture cache, decode-at-size, download / cancel, `release`. Wire `Update::File` in `App::route`.
3. Photo: `Media` in `MessageRow`, widgets, `bind` / `unbind`, caption. Bench media files and messages; measure.
4. Viewer for photos (zoom, Escape).
5. Sticker (static, thumbnail for animated).
6. Video, animation, video note: thumbnail overlay, duration chip, click download + `gtk::Video` in the viewer (needs step 0 packages).
7. Document / audio card with progress and `FileLauncher`.
8. Voice note: player singleton, waveform.
9. Dockerfile, compose, AppImage plugin, AGENTS.md. `make check`, `make bench`, `GGRAM_BENCH=cross make bench`.

Steps 3 and 6 each get a bench run; stop and fix if layout p95 moves by more than the noise seen so far (about ±3 ms).

## Risks

- Natural width of `gtk::Picture` equals its paintable's width: guaranteed only because every texture is decoded to exactly the planned size. A texture from another path (the viewer) must never be put in a row.
- The widget count per recycled row: see Bench. Mitigation is lazy construction of cards.
- `Pixbuf::from_file_at_scale` goes through glycin (a separate loader process per file). Spike in step 3: time a 1280 × 960 JPEG decoded to 432 × 324 (ms) with (a) `Pixbuf::from_file_at_scale`, (b) `gdk::Texture::from_filename` + scale on the blocking pool, (c) the built-in GDK loaders for JPEG / PNG; keep the fastest that also works inside the AppImage on the host, and record the numbers here. Also confirm WebP with alpha and progressive JPEG decode correctly.
- GTK media backend and codecs may not exist in the Fedora container or the AppImage (Open question 2); video and GIF degrade to "open with the default app" through `FileLauncher`.
- `Update::File` volume: a big download sends many updates; the registry must only forward to bound rows (it does, by id) and the row callback must only set a fraction, never rebuild the row.
- Upload progress for own pending messages uses the same registry; the file id of a local file changes when the message is sent (`MessageSendSucceeded` swaps the row via `replace_message`, which already rebuilds the row).
- Photo `sizes` can be empty for odd messages: `media_size` falls back to a 320 × 200 placeholder and the row stays a card-less text bubble.

## Tests (pure functions, `make check`)

`media_size` (limits, min, portrait / landscape / panorama, zero size), `cover_rect`, `photo_size_for`, `format_duration`, `format_file_size`, `decode_waveform`, `media_state`, caption extraction per content type.

## Decisions (relayed by the `impla-rs-1a` session, to be confirmed by the user with this plan)

1A, 2A (refined above: no H.264 in the AppImage, installed in the dev container), 3B (chip over the media corner), 4A, 5A, 6A, 7A (dark `osd` background), 8A.

## Parallel work rules

`ggram-9c` edits `src/chat_list.rs`, `src/td.rs` and the composer zone of `src/chat_view.rs` at the same time. This work touches only `build_row`, `set_content`, new `ChatViewMsg` variants and `MESSAGE_ACTIONS` in `chat_view.rs`, uses small `Edit`s after re-reading the file, formats only its own files (`make cargo ARGS="fmt -- src/media.rs src/media_viewer.rs src/message_row.rs ..."`), and reports failures in other people's code instead of fixing them.

## Open questions (answered above)

1. Photo and video thumbnails: download automatically for every bound row? A) yes, thumbnails only, priority 1, cancel on unbind (default) · B) only after a click or hover (cheaper, but every row shows a placeholder)
2. H.264 for video and GIF in the AppImage? A) rely on the system's GStreamer H.264 plugin, show "Open with default app" when missing (default) · B) bundle `gstreamer1-plugin-openh264` (licence problem) · C) bundle the FFmpeg-based libav with H.264 (large, patent / licence review)
3. Date and receipt on media without a caption? A) below the media in the bubble's text row (default) · B) a chip overlaid on the media's corner like Telegram (needs a second overlay child and per-kind styling)
4. Voice note auto download threshold? A) at most 512 KB, on bind (default) · B) never automatic, download on first play
5. Waveform for voice notes? A) draw it, 5-bit decode plus one `DrawingArea` per row (default) · B) a plain progress bar
6. Audio files (music): play in the app? A) yes, same single player as voice notes (default) · B) only download and open with the default app
7. Viewer window: A) `adw::Dialog` over the main window (default) · B) a separate fullscreen-able window
8. Bench media files: A) generated PNG / JPEG files written at bench start (default) · B) checked-in sample files under `data/bench/`

## Implementation notes and deviations (phase 1)

- Step 0 findings (Fedora 45 container): GTK 4.24.1 links GStreamer directly (`libgtk-4.so` needs `libgstplay`; there is no `gtk-4.0/4.0/media` module directory), so no media backend package is needed. `gstreamer1`, `gstreamer1-plugins-base` (Ogg, Opus, Vorbis, playback) and the `openh264` library were already installed; `gstreamer1-plugins-good`, `gstreamer1-plugin-libav` and `gstreamer1-plugin-openh264` exist in the repos (the Cisco repo is enabled) and were added to the `Dockerfile`. The container image was not rebuilt yet, so playback is untested.
- Audio: `compose.yaml` mounts the host's `pulse/native` socket and sets `PULSE_SERVER`.
- AppImage: `linuxdeploy-plugin-gstreamer.sh` is downloaded in the `Dockerfile` and `--plugin gstreamer` was added to `scripts/appimage.sh`. Not built or tested.
- Pure helpers live in `src/media.rs` (not `td.rs`), `caption_of` in `td.rs`.
- Textures are decoded to the display size with `Pixbuf::from_file_at_scale` plus a crop, then wrapped as a `gdk::MemoryTexture` (`Texture::for_pixbuf` is deprecated in GTK 4.20). Decode spike (`make bench` prints it): see the report.
- Rounded corners use `Widget::set_overflow(Hidden)` plus a CSS `border-radius`; GTK's CSS has no `overflow` property.
- A voice card is a 96 px waveform next to the play button, no title: a 120 px waveform made the chat pane's minimum width 332 px and the two-pane layout warned (`AdwToastOverlay exceeds AdwApplicationWindow width`) during the bench resizes.
- The bench writes its pictures to the container's temp dir (not `$XDG_DATA_HOME`) and has `GGRAM_BENCH_MEDIA=0` to run the same history without media; `make bench` passes it through.
- Phase 1 leaves out: the elapsed-time label while a voice note plays (the play / pause icon changes; the duration stays), pinch zoom in the photo viewer (double click toggles the real size), upload progress for the sender's own pending media beyond the file registry's progress bar.
- Decode spike (container, `make bench` output, second decode of each, 1280 x 960 JPEG to 432 x 324, on the blocking pool): `from_file_at_scale` 29 / 49 ms, `from_file` + `scale_simple` 26 / 43 ms in two runs. The difference is within noise, so `from_file_at_scale` stays (the decoder scales, less memory). The built-in-loader and AppImage-on-host variants were not measured.
- Bench with media (25% of messages) vs the same history without (`GGRAM_BENCH_MEDIA=0`), layout p50 / p95 / max: two panes 7.0 / 14.0 / 17.9 vs 9.2 / 24.6 / 28.5; collapsed chat open 1.7 / 12.9 / 13.0 vs 2.9 / 23.0 / 23.5; cross breakpoint chat open 2.0 / 5.5 / 23.3 vs 3.4 / 7.8 / 40.1. No regression with media (the runs are noisy; the "without" run also finished fewer open / switch frames). Cross mode with media: chat open 2.8 / 16.4 / 34.0, chat list 0.8 / 4.2 / 4.6.
