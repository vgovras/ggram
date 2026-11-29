# ggram — agent instructions

Native GNOME Telegram client, proof of concept. Same idea as Unigram (`~/Documents/Code/Unigram`, C# + TDLib on Windows), rebuilt with Rust, GTK4 and libadwaita.
Scope: login (phone → code → 2FA, or QR code from another device, with a countdown to the next QR link and SMS resend with Change Number), live chat list with profile photos, typing (animated dots) and online status, read receipts, desktop notifications, chat history with scroll-up loading, day separators and sender grouping, formatted text with links, sending text with Markdown, reply, edit, copy and delete (with Undo for 5 s), retry of failed messages, a 👋 greeting in an empty private chat, emoji picker, chat info dialog, a profile side panel (Message, Mute, Search, info rows, shared Media, Files, Links and Voice tabs), group sender avatars and name colors, own typing status, drafts (saved and restored per chat), forwarding a message to another chat, emoji reactions (pills under a bubble, a quick row in the message menu), multi-select of messages with bulk forward, copy and delete, the pinned message bar with Pin and Unpin, and chat list actions (pin, mute, mark as read or unread, archive, an Archived Chats view), folder tabs above the chat list with unread chat counts ("All Chats" and one tab per folder). An icon rail (Chats, Contacts, Settings; a bottom bar on narrow windows), a Contacts page (sorted, searchable, a click opens or creates the private chat) and a New Group dialog (members picked from contacts with chips, a group name, `createNewBasicGroupChat`), also in the primary menu. Global message search from the sidebar, with filter tabs (Chats, Messages, Media, Links, Files, Voice) and a click that opens the chat at the message. Reopens the last chat at startup. Packaged as an AppImage. Attaching a file shows a preview first (picture or name and size, caption, Compress Image for photos). Media in bubbles: photos, videos and GIFs (preview, click opens the viewer with "N of M", previous and next, and the caption), stickers (static; animated ones show their thumbnail), documents and audio (card with download and open), voice notes (play, waveform). Voice messages: the composer's microphone button records (red dot, timer, level bar, Cancel, Send), GStreamer writes Ogg Opus. Calls, secret chats, albums, animated stickers, GIF autoplay and link previews are out of scope.

## Stack

| Part | Version | Notes |
|---|---|---|
| Rust | edition 2024, rustc 1.100 | Fedora's toolchain in the container |
| relm4 | 0.11, features `libadwaita`, `gnome_50` | Elm-style components; chosen for the least code |
| tdlib-rs | 1.4, features `download-tdlib`, `static` | TDLib 1.8.61; prebuilt archive downloaded at build time |
| GTK / libadwaita | 4.24 / 1.10 | from Fedora 45 (GNOME 50 SDK) |

Check the latest library versions in Context7 before changing dependencies.

## Commands

Everything runs in a Podman container through `make`. Don't run `cargo` on the host for building or running the app.

| Command | What it does |
|---|---|
| `make build` | Build the dev image (Fedora 45) |
| `make run` | Build and start the app; the window opens on the host Wayland session |
| `make fast-check` | rustfmt check and clippy `-D warnings`, no tests. What a working session runs |
| `make lint` | clippy `-D warnings` alone |
| `make check` | `fast-check` plus tests. Done means this is clean |
| `make fmt` | Format |
| `make cargo ARGS="add <crate>"` | Any cargo command |
| `make shell` | Shell in the container |
| `make env` | Show `.env` keys as `KEY=***` |
| `make bench` | Layout benchmark on a headless Weston: real widgets, synthetic chats, p50/p95/max layout ms per frame. `GGRAM_BENCH=cross make bench` runs matching scenarios. Builds with the `bench` cargo feature; normal builds leave the bench out |
| `make bench-profile` | The same under perf; then `make profile-report PERF_DATA=/cargo-target/perf-bench.data` |
| `make appimage` | Release build packed as `dist/ggram-x86_64.AppImage` (bakes in `API_ID`/`API_HASH`, bundles the Ukrainian catalog) |
| `make pot` | Regenerate `po/ggram.pot` from the `gettext` strings of the files in `po/POTFILES` |
| `make po` | Merge `po/uk.po` into the template and compile `build/locale`, which the dev build reads (`make run` does it first) |
| `make clean` | Remove containers and volumes (cargo cache, build output, TDLib session) |

Rules:
- Agent sessions run `make fmt` and `make lint` (or `make fast-check`). `make check`, `make test`, `make bench`, `make bench-profile` and `make profile` run only in the coordinating session, with the user's permission.
- Linking uses mold through clang (`.cargo/config.toml`, both installed in the `Dockerfile`). Dev builds keep line tables only for our crate and no debug info for dependencies (`Cargo.toml`); perf call graphs still resolve our functions.
- A missing system library goes into the `Dockerfile`, never a host install (`pacman`, AUR).
- A command you need repeatedly gets a `Makefile` target.

## Secrets

- `API_ID` and `API_HASH` (from https://my.telegram.org/apps) live in `.env`, which is git-ignored. `.env.example` lists the keys.
- They are baked in at build time with `option_env!`. When they are missing, the app still builds and TDLib shows an error toast.
- Never read `.env`. Check it with `make env` only. `.claude/settings.json` denies reads of it.

## Layout

| File | Role | Unigram counterpart |
|---|---|---|
| `src/main.rs` | `RelmApp`, global CSS, Adwaita icon fallback | `App.xaml.cs` |
| `src/app/mod.rs` | Window, `OverlaySplitView` (420 px sidebar, collapses below 724sp), window actions + accels, shortcuts and About dialogs, quitting, the Undo toast of a deletion, the New Group dialog | `MainPage` |
| `src/app/router.rs` | `App::route`: each TDLib update goes to the feature that owns it; a new feature adds one arm | `ClientService.OnResult` |
| `src/app/notifications.rs` | Desktop notification for a message in an unmuted, unarchived chat; the `app.open-chat` action | — |
| `src/app/session.rs` | `App::reset_session`: everything a log out resets | — |
| `src/libs/tdlib.rs` | Client id, receive thread, `call` / `fire`, `TdError`, TDLib constants | `Td/*` |
| `src/modules/store.rs` | `Store` cache of chats, users, groups, typing actions, chat folders and unread chat counts per list (`unread_count`); chat helpers (`list_order`, `is_muted`, `draft_text`) | `ClientService` caches |
| `src/modules/message_body.rs` | `MessageBody::of(&MessageContent)` (Text, Media with caption, Service): the one mapping of content that previews, captions, notifications and rows use; `snippet`, receipts, `sender_key` | — |
| `src/features/auth/` | `AuthPage`: login steps from `AuthorizationState`, country picker and phone formatting; the QR step's numbered steps and the 30 s link countdown, the code step's SMS countdown, Resend Code and Change Number (`log_out`); `qr.rs` renders the QR link to a `gdk::MemoryTexture`, `countries.rs` the country rows | `Views/Authorization` |
| `src/features/sidebar/mod.rs` | `Sidebar` component: an 80 px rail (or the bottom bar when collapsed) beside a page stack «chats \| contacts \| settings» (no transition); the chats page has the header, search entry, connection banner and stack «chats \| results»; launches `Folders`, `ChatList`, `GlobalSearch`, `Contacts` and `Settings`, routes `SidebarMsg` to them and their outputs to `App`; the shown list is the archive while it's open, else the main list or the picked folder | `MainPage` |
| `src/features/sidebar/nav.rs` | `Page` (Chats, Contacts, Settings) and `PageButtons`: the icon toggle buttons, one group per rail or bottom bar; `show` keeps both on the same page | — |
| `src/features/contacts/` | `Contacts` component: contacts sorted by name (`ChatTileData::from_user`), a local search, the empty `StatusPage`, New Group in the header; a row click calls `createPrivateChat` and outputs the chat id; `load.rs` `fetch` (`getContacts`, `getUser` for users the store lacks) and `cache` (pure, tested) | `ContactsViewModel` |
| `src/features/new_group/` | `NewGroup` dialog (`adw::Dialog` with an `adw::NavigationView`): step 1 picks contacts with check buttons and chips, step 2 the group name and Create (`createNewBasicGroupChat`, no auto-delete); `App` owns it and presents it for the menu and the Contacts button | `NewGroupViewModel` |
| `src/features/sidebar/chat_list/` | `ChatList`: sorted `TypedListView`, coalesced row flush, paging; `row.rs` the list row (`ChatRow`), `lists.rs` `show_list`, which switches the shown list (main, a folder or the archive) | `ChatListViewModel` |
| `src/features/sidebar/folders/` | `Folders` component (child of `Sidebar`): the tabs above the chat list, "All Chats" at TDLib's main-list position and one tab per folder with its unread chats badge; rebuilt only when the folders change (`tab_specs`, pure, tested); hidden without folders and in the archive; `folders.css` | — |
| `src/features/sidebar/row_actions/` | Chat row context menu: `fill_row_menu` (items by row state) and `row_actions` (the `chat.*` action group: pin, mute, read, archive through `modules/chats`) | — |
| `src/features/sidebar/global_search/` | `GlobalSearch` component (child of `Sidebar`): debounced query, the filter tabs (`SearchTab`, an `adw::ToggleGroup`), the Chats tab's four TDLib searches, or a `searchMessages` page per message tab (`Messages` → `Empty`, `Media` → `PhotoAndVideo`, `Links` → `Url`, `Files` → `Document`, `Voice` → `VoiceNote`) that loads the next page at the end of the list (`next_offset`); results `ListBox`; `collect.rs` picks and dedups the chat rows (pure, tested), `row.rs` builds them, and the message rows with the query in bold (`excerpt`, pure, tested). A message click outputs `OpenMessage` | —
| `src/features/chat/mod.rs` | `ChatPage` component: an `adw::OverlaySplitView` (its root) whose end-side sidebar is the profile panel and whose content is the chat pane; launches the header, the selection bar, the in-chat search, the history, the composer, the pinned bar and the profile panel, opens and closes the chat (`open` / `close`, which also close the panel), switches the empty / chat / search page and routes `HistoryOutput` (Reply, Edit → composer; Pin, Unpin, pin changes → pinned bar; Selection → selection bar); the header's profile button toggles the panel, or opens the chat info dialog when the panel is collapsed; its Escape action `selection.cancel` is enabled only while selecting |
| `src/features/chat/selection/` | Selection mode: `SelectionBar` (`N Selected`, Cancel, Forward, Copy, Delete; replaces the header while selecting), `Summary` of the picked messages, `menu_entry` (the message menu's Select item), `toggle` and `join_texts` (pure, tests); `selection.css` the ring and check of a picked bubble |
| `src/features/chat/history/mod.rs` | `MessageHistory` component: the message list with sticky day, skeleton bubbles while loading and jump button, the `msg.*` actions (media, forward, copy, delete, select); selection mode (`selection`: the picked ids, `select`, `toggle_select`, bulk forward / copy / delete, `announce_selection` tells `ChatPage` the summary); `paging.rs` opening, older / newer pages, jumps, scroll state; `live.rs` new, edited and deleted messages, delete with Undo (`hide_for_delete`, `undo_delete`, `finish_delete`), row building; `source.rs` `HistorySource` (TDLib or the bench) and `request_history` |
| `src/features/chat/wallpaper.rs` | Chat wallpaper switch: `css(enabled)` hides the image from the accent provider (`settings/appearance.rs`); the gradient and the tiled `data/pattern.svg` are CSS on the message list's overlay in `history.css` (`.chat-wallpaper`) | — |
| `src/features/chat/header.rs` | `Header` component: chat title (`display_title`), status or typing (three dots, animated only while `animations_enabled`), photo, profile button (`HeaderOutput::Profile`, handled by `ChatPage`), Back in the narrow layout, chat menu, the search toggle; refreshes itself from the store on `ChatChanged` | `ChatView` header |
| `src/features/chat/message_search/` | `ChatSearch` component: the search bar (its root), the `search_chat_messages` query and the results page, which the chat view hands over as an empty box (`ChatSearchInit::results_page`); `row.rs` is the result row. Outputs `JumpTo`, `Closed`, `HasResults` | `SearchMessagesViewModel` |
| `src/features/chat/composer/` | `Composer` component (text, reply / edit bar, send, attach, join button, emoji). `record.rs`: the voice note content (`voice_content`: base64 5-bit waveform, duration), the send button's microphone or Send mode, the timer label; the send button records while the text is empty, Cancel and Escape discard, a closed chat discards, a stop sends. Errors go to a toast. `state.rs`: `ComposerState` (Idle, Reply, Edit) and its pure transitions; `drafts.rs`: `DraftState`, `draft_change`, store and restore with the Markdown round trip; `typing.rs`: own typing status; `attach.rs`: file picker, `Attachment` and the photo or document content; `attach_preview.rs`: the "Send File" dialog shown after a pick (thumbnail decoded on a worker thread, caption, Compress Image); `join.rs`: join a channel or group | `DialogViewModel`, `ChatView` composer |
| `src/features/chat/pinned/` | `PinnedBar` component (Unigram's `ChatPinnedMessage`): `mod.rs` state, button, context menu and `menu_entry` (the message menu's Pin / Unpin item); `geometry.rs` segment line, title and index (pure, tests); `list.rs` the all-pinned popover; `requests.rs` load, pin, unpin, unpin all | `ChatPinnedMessage` |
| `src/features/chat/history/row.rs` | Message bubble row (`MessageRow`): grouping flags, forwarded-from line, media widgets, the bubble's right click and click (`msg.toggle-select`), the reaction pills under the bubble (`reactions::Pills`), the Retry button of a failed outgoing message, the send spring of a new outgoing bubble (`place_row`), the selection check and ring (`is_selected`) |
| `src/features/chat/history/menu.rs` | The message context menu as a table of `fn(&MessageRow) -> Option<MenuEntry>`, one line per item; each feature owns its entry (`reactions::menu_entry`, `forward::menu_entry`, `pinned::menu_entry`, `selection::menu_entry`) and the `msg.*` actions are `MESSAGE_ACTIONS` in the same file |
| `src/features/reactions/` | Emoji reactions: `from_info` turns `MessageInteractionInfo` into pills (emoji only; custom and paid reactions are skipped); `Pills` is the fixed set of buttons under a bubble, filled in `bind`; `open_quick_row` adds the quick row to the message menu when it opens (`getMessageAvailableReactions`, top 6 emoji); the `reaction.toggle` action and `toggle` add or remove a reaction; `reactions.css` | — |
| `src/features/forward/` | "Forward To" dialog (`present`, searchable list of the chats the user may write to), the "Forward" menu entry, `request.rs` the `forward_messages` TDLib call (one or more messages in order) | `ChooseChatsPopup` |
| `src/features/chat_info/` | Chat info dialog (avatar, status, identity mark), for narrow windows where the profile panel is collapsed; `rows.rs` builds the rows shared with the panel: `detail_row` (username, phone), `add_about` (bio or description, added when TDLib answers), and the dialog's Notifications switch | `DialogViewModel`, `ChatView` |
| `src/features/profile/mod.rs` | `Profile` component: the end-side panel of `ChatPage` (fixed 360 px; `add_breakpoint` collapses it below 1100sp): close button, a 96 px avatar, title, status, the Message (closes the panel, focuses the composer), Mute / Unmute (`modules/chats::set_muted`) and Search (the in-chat search) buttons, and the info rows of `chat_info/rows.rs`, rebuilt on open; refreshes title, status, mute and photo on `ChatChanged` | `ChatView` profile |
| `src/features/profile/shared_media.rs` | `SharedMedia` component (the panel's lower part): an `adw::ToggleGroup` of Media, Files, Links and Voice; each tab runs `search_chat_messages` with its filter (`PhotoAndVideo`, `Document`, `Url`, `VoiceNote`) from the newest message, one page of 50 per edge reached (`cursor`; `epoch` drops answers of an older chat or tab). Media is a three-column `GridView` (`MediaCell`: thumbnails through `media::texture` / `mini_texture`, a download watch while bound; a click opens the viewer). Files, Links and Voice are a `ListView` (`SharedRow`): a file row runs the media button's action (download, cancel, open, play), a link opens with `gtk::UriLauncher`. `profile.css` rounds the thumbnails | — |
| `src/bench/` | `make bench` (cargo feature `bench`): `run.rs` synthetic chats and folders, scripted resizes, chat openings and folder switches (clicks the tabs) timed on the frame clock; `synthetic.rs` history pages for `HistorySource::Synthetic`; `fixtures.rs` Chat / User / Message builders, also for tests | — |
| `src/modules/avatars.rs` | Shared photo cache: one TDLib download and one decode per file id, callbacks when ready | — |
| `src/features/media/mod.rs` | Media of a message as plain data (`Media`, sizes from TDLib), textures decoded to exactly the size a row reserves (`libs/textures`); `decode_waveform` and its inverse `encode_waveform` for voice notes (5-bit samples, round-trip tested); `sizes.rs` the pure size helpers with tests | `Controls/Messages/Content/*`, `AspectView` |
| `src/features/media/downloads.rs` | Registry of file states fed by `updateFile` (`watch`, `latest`), download and cancel | — |
| `src/features/media/player.rs`, `playback.rs` | The audio player (one track at a time); `open_stream` and `open_with_default_app` (fallback when GTK can't play a file) | — |
| `src/features/media/viewer.rs` | Dialog that shows a photo fitted to the window (double click: real size) or plays a video, GIF or video note; the gallery of the chat's photos and videos: "N of M" (`getChatMessagePosition`), previous / next and Left / Right (`searchChatMessages` with `PhotoAndVideo`, 5 items each side), the caption under the media. Only the shown item is decoded | `GalleryWindow` |
| `src/app/last_chat.rs` | Last opened chat, kept next to the TDLib database | — |
| `src/modules/preferences.rs` | Local settings in `preferences.ini` next to the TDLib database: theme, accent override, chat wallpaper, Show Notifications (`load`, `update`, `save`); `app/notifications.rs` checks the switch | — |
| `src/features/settings/` | `Settings` component (the sidebar's Settings page): a `PreferencesPage` of profile header, appearance (theme, accent and Chat Wallpaper switch through `apply`, which sets the libadwaita accent variables and the wallpaper switch from a CSS provider), notifications (scope switches and Show Notifications), privacy (`UserPrivacySetting` rules as combo rows, other rule sets shown as Custom), devices (`getActiveSessions`, terminate one or all other sessions after a confirm), language (the system's, read-only), chat folders (rename and delete from the store), language and Log Out (`win.log-out`). `RowGroup` replaces a section's rows on each load; errors go to `App` as toasts | — |
| `src/libs/paths.rs` | `data_file`: a file in ggram's data directory (`last-chat`, `preferences.ini`) | — |
| `src/modules/markup.rs` | Telegram text entities → Pango markup (UTF-16 offsets, links); `first_link` gives the first link's target (the Links tab) | — |
| `src/libs/recorder.rs` | Voice recording with GStreamer: `pulsesrc` (then `autoaudiosrc`, `pipewiresrc`) → `audioconvert` → `audioresample` → `level` → `opusenc` → `oggmux` → `filesink` in the XDG cache. The bus is watched on the main loop: `stop` sends EOS and `Event::Done` arrives with the duration and 100 waveform samples (`resample`, pure, tested); `Event::Level` feeds the composer's timer and bar; `cancel` deletes the file; `level_of` maps dB to 5 bits | — |
| `src/libs/format.rs` | Text for counts, file sizes, durations, dates and times ("1,234 members", "3.2 MB", "Yesterday") with tests; the only crate it uses is `gettextrs` | — |
| `po/` | Translations: `POTFILES` lists the sources, `ggram.pot` is the template (`make pot`), `uk.po` the Ukrainian catalog with three plural forms (merged and compiled by `make po`) | — |
| `data/base.css` + `*.css` next to each feature | Shared name colors in `base.css`; each feature's styles live in its folder (`chat_list.css`, `folders.css`, `history.css`, `composer.css`, `pinned.css`, `reactions.css`, `header.css`, `auth.css`, `modules/chat_tile.css`). `main.rs` joins them with `concat!(include_str!(..))`, one line per file, in cascade order. Not in the gresource: `build.rs` reruns on its inputs and re-downloads TDLib | — |
| `data/pattern.svg` | Wallpaper pattern: monochrome symbols on a transparent 240 px tile, in the gresource at `/dev/ggram/Ggram/wallpaper`; `history.css` tiles it | — |
| `data/dev.ggram.Ggram.{desktop,svg}` | Desktop entry and app icon, used by the AppImage | — |
| `scripts/appimage.sh` | linuxdeploy + GTK and GStreamer plugins, runs in the container | — |

## How data flows

1. `tdlib::spawn_receiver` runs `tdlib_rs::receive()` on a std thread and emits `AppMsg::Td(update)`. The same loop resolves pending `functions::*` futures, so it must always run.
2. `App::route` (`app/router.rs`) sends auth and connection updates to their components and message updates to `ChatPage` (and a notification when the window isn't focused). `ChatFolders` and `UnreadChatCount` go to `Store` and `SidebarMsg::FoldersChanged`. It applies the rest to `Store`, then emits `SidebarMsg::Changed(chat_id)` and `ChatPageMsg::ChatChanged(chat_id)`. A private chat's id equals its user's id, so user and status updates refresh that chat too.
3. Components call TDLib through `sender.oneshot_command(async { functions::x(.., td::client_id()).await })`. Errors are forwarded to `App` as a toast.
4. Photos are lazy. Rows keep the TDLib `File` and call `avatars::bind` in `bind`, so only rows that are actually shown download. `avatars::get(file, on_ready)` returns the cached texture or starts one download per file id and calls every waiting `on_ready` when it finishes. A changed photo has a new file id.
5. Startup chat: on `Ready`, `ChatList` gets `Restore(state::last_chat())`. It opens that chat as soon as its row appears, or the first chat once `load_chats` returns. `App` saves every opened chat. A restored chat doesn't leave the list on narrow windows.
   `Update::MessageInteractionInfo` is a message update: it replaces the reactions of its row (`update_row`), or of the cached row of a closed chat (`apply_to_cache`).
   Opening a chat (`ChatPage::open_history`): with unread messages (`unread_count > 0`, `last_read_inbox_message_id != 0`) it jumps to the last read message with `jump_to` (which also asks the database first, `LocalAround`, then the network, `SyncAround`; gaps inside the loaded range go in as one insert per run, `middle_runs`), the first unread scrolls into view, and the messages below count as unseen (`unseen_count`); they are marked read only when the user reaches the bottom (`mark_unread_loaded`), never by the loaded page itself. Otherwise `get_chat_history(only_local = true)` fills the list at once (repeated until `MIN_LOADED` or empty), then the same request over the network is merged by message id (`split_missing`: older rows above, newer below, one splice each, existing rows untouched). An empty database falls back to the network path. Answers carry a `generation`, so a closed or replaced history ignores them. The skeleton bubbles show only after 300 ms with no rows (`SkeletonDue`). The bench ignores `only_local`. Closing a chat whose loaded range reaches the latest message keeps its newest 100 rows in `HistoryCache` (8 chats, `history/cache.rs`); reopening it without unread messages splices them in at once and merges the network page. While closed, its cached rows still get content, edit, pin and deletion updates (`apply_to_cache`); log out clears the cache (`ChatPageMsg::Reset`).
6. Drafts: `Composer` (a child of `ChatPage`, which forwards `Open`, `Close`, `ChatChanged`, `FlushDraft` and the Reply / Edit picks of the message menu) stores its text and reply through `set_chat_draft_message` on `Close`, parsed from Markdown; Edit mode is never a draft. `Open` restores `Chat.draft_message`. `DraftState` knows whether a draft was just restored (no new date, so the chat doesn't jump up the list) or is still being converted (`Pending`, never cleared). `Store` applies `updateChatDraftMessage` only for the "Draft:" row preview, never to the open composer. On quit, `App` asks `ChatPage`, which asks the composer to flush; its `DraftSaved` output travels back up, and only then `App` closes TDLib, so the request is not lost.
7. The pinned bar (`PinnedBar`, a child of `ChatPage`, which forwards `Open`, `Close`, `ChatChanged`, `updateMessageIsPinned` and permanent deletions, and the Pin / Unpin picks of the message menu): `Open` and every pin change or deletion of a pinned message call `search_chat_messages` with the `Pinned` filter (up to 100, newest first). The bar draws a cairo segment line (redrawn only by `sync`, never by scrolling), the current message and one button: unpin (one message, after a confirmation) or a popover list (several). A click on the text sends `JumpTo` and moves to the next older message; `ChatPage` answers with `jump_to`. Right click offers Unpin / Unpin All, or Hide when the user can't pin. Pin and Unpin depend on `Store::can_pin`, which reads the user's group status from `updateSupergroup` / `updateBasicGroup`.
8. Media: `MessageRow::set_content` builds a `Media` (kind, picture size from TDLib, files). `bind` shows the picture or card at that size, asks `media::texture` for the thumbnail at exactly that size (decoded on a worker thread, minithumbnail first) and takes a `media::watch` on the file; `unbind` drops it, which cancels a download nobody asked for. `Update::File` goes to `features::media::file_updated`, not to `Store`. A click sends `msg.open-media` / `msg.media-action`; the viewer and downloads use priority 30, thumbnails 1.
9. After `AuthorizationState::Closed` (log out), `App::reset_session` (`app/session.rs`) resets the store, the avatar and media caches and the saved last chat, clears the sidebar and creates a new client.
10. Global message hit: `GlobalSearch` outputs `OpenMessage`, `Sidebar` forwards it and `App` (`show_chat`) opens the chat, sends `ChatPageMsg::JumpTo` and then `SidebarMsg::Show` to select the row. The list's `Open` that follows finds the chat open already, so `ChatPage` ignores it.
11. Settings (`features/settings`): the page loads each time the rail shows it (`SettingsMsg::Load`): the profile from the store's own user or `getMe`, the notification scopes, privacy rules and sessions from TDLib, folders from the store. Appearance and Show Notifications are local (`modules/preferences`); `App::init` applies the theme and accent at startup.
12. Profile panel (`features/profile`): `ChatPage` opens it with the chat (`ProfileMsg::Open`), refreshes it on `ChatChanged` and closes it with the chat. The shared media reloads its tab on open and on a tab change, not on new messages. The header's profile button calls `ChatPage::toggle_profile`: the panel, or `HeaderMsg::ShowProfile` (the dialog) when the split view is collapsed.
13. Contacts (`features/contacts`): the page loads `getContacts` each time the rail shows it, `getUser` only for users the store lacks. A click calls `createPrivateChat` and outputs the chat id, which goes to `Sidebar` as a found chat (`OpenFound`, the same path as a global search hit). New Group (`features/new_group`, owned by `App`): `createNewBasicGroupChat` with the picked ids, then `App::ShowChat` opens the new chat.

## Conventions

- Follow the `clean-code` skill.
- Self-documenting code; a comment is the last resort.
  - First make the code say it: a better name, an extracted function, a named constant, a type or enum (`newest_first: Vec<_>` instead of `// newest first`).
  - A comment stays only for *why* the code can't show: a non-obvious constraint, a TDLib / GTK quirk (with the source or the measured number), a performance rule, a safety invariant.
  - No comments that restate the name or the signature, narrate the steps, describe history ("now uses…"), or banner sections (`// ---- Textures ----`).
  - Doc comments (`///`) only on items used outside their module, and only when they add something the name doesn't; `//!` at most one line, when the file name doesn't say it.
  - Moving or changing code removes the comments in it that break these rules.
- Keep code minimal: no GObject subclasses, use relm4 `view!` and `TypedListView`.
- To update a list row, remove it and append it again. The sorter places it, and selection is restored by id.
- In a `gtk::Stack`, put `#[watch] set_visible_child_name` after the `add_named` children, or GTK warns that the child is not found.
- Escape uses a bubble-phase `ShortcutController`, not an app accel. App accels run in the capture phase and would steal Escape from entries and popovers.
- Smoothness rules (resize and navigation animations must not drop frames):
  - No decoding on the main thread: `avatars` decodes with `gio::spawn_blocking`.
  - History pages go in with one `splice` (`insert_messages`); grouping is computed on the `Vec` first. Never insert row by row.
  - Loading history shows static skeleton bubbles (CSS, no shimmer), not a spinner.
  - Changing a row is one `splice` (`set_row`), not remove + insert.
  - The message list sits in an `adw::ClampScrollable`; rows have no `Clamp`.
  - `ChatList` coalesces `Changed` into a dirty set flushed at idle priority, once per burst of TDLib updates.
  - No opacity animations on large widgets during navigation: they render offscreen every frame.
  - The chat wallpaper is one CSS background on the message list's overlay: a gradient plus `data/pattern.svg`, tiled by GTK. GTK loads the SVG once into a texture and tiles that cached texture, so resizes and scrolls don't re-rasterise it. No animation and no blur (GTK has no `backdrop-filter`). The list itself is transparent (`listview.messages`), so the wallpaper shows through it; the Settings switch only hides the image. The header and pinned bar stay opaque: `extend-content-to-top-edge` would put the list under them, and the top inset of the scroll under them is not handled yet.
  - Single-line labels (previews, quotes, composer bar, search hits) get `message_body::snippet`, never full message text. Pango shapes a label's whole text to measure it, and profiling showed 60% of resize time in `gtk_label_measure` → HarfBuzz.
  - Message rows are immutable except the send spring: a new outgoing bubble's row margin springs from 48 px left (`SpringAnimation`, damping 0.75, stiffness 380) on that one row widget. A spring still running survives the rebind of a sent message's id change. Typing dots and the spring run only while `animations_enabled()`.
  - Switching the shown list (folder, archive) rebuilds the rows at idle, like the archive did: one `mark_dirty` per chat, then the first page of a list other than the main one.
  - The sidebar has a fixed width (420 px: the 80 px rail and the 340 px chat list), so window resizes never change chat row widths, which would invalidate their measurements. The rail and the bottom bar only toggle visibility with the collapsed state.
  - The profile panel keeps its fixed 360 px width too. It is a sibling of the chat pane under `ChatPage`'s split view, so opening it or a breakpoint crossing never reparents the message list.
  - The sidebar's page stack has no transition, like the chat stack: the rail switches pages at once.
  - Never reparent the lists. `AdwNavigationSplitView` moves both panes into a new `NavigationView` on every collapse (`update_collapsed`); re-rooting clears every label's Pango layout (`gtk_label_root` in `gtklabel.c`) and restyles every CSS node, so each breakpoint crossing re-shaped all text twice (270–360 ms frames). `AdwOverlaySplitView` keeps the parents. `pin-sidebar = !shows_chat` picks the pane shown after a collapse, without animation.
  - `GtkListView` keeps 205 row widgets alive (`GTK_LIST_VIEW_MAX_LIST_ITEMS`) and measures all of them on every width change, visible or not. A wrapping `GtkLabel` costs one full Pango layout per new width, and a fresh one also a width-0 pass for its minimum width (`get_width_for_height`). The message label has `width-chars: 10`: GtkLabel's minimum-width pass lays the text out at `width-chars` (one word per line at the default 0); this halved chat opening and breakpoint crossings. `hscrollbar-policy: external` does not help: `GtkScrolledWindow` measures the child in `size_allocate` anyway. Still open: placeholder rows away from the viewport.
  - GTK caches a widget's height for 64 widths, until it gets `queue_resize`: revisited widths are free.
  - Reaction pills are four buttons per bubble, hidden when unused: GtkBox skips invisible children in measure, so a bubble without reactions costs no layout.
  - Measure before and after with `make bench`; the numbers to hold are layout p95 ≤ 4 ms on resize and ≤ 16 ms on a breakpoint crossing or chat opening.
  - Profile with `make profile` (window close stops it), then `make profile-report`.
- Performance:
  - The chat list pages in `CHATS_PAGE_SIZE` chats when scrolled to the end, until TDLib answers 404.
  - History pages hold 25 messages (`PAGE_SIZE`) and the first load stops at 20 rows (`MIN_LOADED`): every alive row is measured on a chat opening, so a smaller first page opens faster.
  - History prefetches a screen before the top (`on_scroll`).
  - `Scrolled` re-renders only when the jump button or unseen count changes.
  - `Store::apply` returns an id only for chats that exist, so user updates for contacts without a chat don't touch the list.
- Message rows are immutable once bound: change one with `set_row` (remove + insert). `insert_row` and removals call `refresh_grouping` on the neighbours, which owns the day separator and sender-group flags.
- Selection mode: the picked ids live in `MessageHistory::selection`; `is_selected` on a row mirrors them and changes only through `update_row` (one `splice` per picked row), so entering or leaving selection never rebuilds the list. Escape leaves it through the chat page's `selection.cancel`, which is enabled only while selecting: otherwise Escape falls through to the window's Close Chat. Bulk delete has no Undo: the rows leave at once and `delete_messages` runs after the confirm. Leaving the chat ends selection.
- Delete with Undo: the message leaves the list at once and is kept in `MessageHistory::pending_delete`. The toast (built in `App`) sends `UndoDelete` on its button and `FinishDelete` when it is dismissed without Undo, so `delete_messages` runs only then. A chat switch or close finishes the pending delete and dismisses the toast; quitting flushes it with the draft (`FlushDraft`). Undo re-inserts the row at its id position and regroups the neighbours.
- The message context menu is a `gio::Menu` refilled in `bind`, with items targeting `msg.<action>(id)`. A new `PopoverMenu` is created per right click and unparented on idle after closing, so the item's action still resolves. `add_context_menu_with` runs an `on_open` hook for each new popover: the reaction quick row adds its custom child there (the menu entry carries `custom`), so the emoji come from the TDLib answer for that opening.
- A button's action target is set before its action name; GtkActionable warns on the type mismatch otherwise.
- Shortcuts live in the `ACTIONS` table in `app.rs`. The Ctrl+? dialog is built from that table, so add new shortcuts there.
- Leaving QR login or the code step (Change Number) has no TDLib request: `log_out`, then the new client starts at the phone step (same as Unigram). Resend Code calls `resendAuthenticationCode` with `userRequest`; one glib timer per auth page ticks `seconds_left` while the QR or code step is shown.

## GNOME HIG

- Adaptive layout:
  - `OverlaySplitView` collapses below `max-width: 724sp` (420 px sidebar + the chat pane's 304 px minimum): the chat list becomes a full-width overlay that slides over the chat, and the chat header gets a Back button. The rail becomes a bottom bar of the same three pages. The breakpoint also sets the collapsed sidebar's minimum width to 0 (the overlay fills the window; a 376 px minimum would clip a 360 px window).
  - The profile panel is a second `OverlaySplitView` on the end side of the chat (360 px, min = max, hidden by default). It collapses below `max-width: 1100sp` (420 + 360 + the chat pane's ~360 px): then it overlays the chat, and the header button opens the chat info dialog instead.
  - The window works down to 360×294.
  - The message column is clamped to 800 px.
- Header bars hold few icon-only buttons. Each one has a tooltip and an accessible label (`update_property` with `Property::Label`).
- Text case:
  - Header case for titles, buttons, menu items and tooltips.
  - Sentence case for labels, descriptions and toasts.
  - Headings never end with a period.
  - English source strings are written in that case, so `gettext` can wrap them; the Ukrainian text is in `po/uk.po` (sentence case there too).
- Translations: every user-visible string goes through `gettextrs::gettext` or `ngettext` (plurals). A placeholder is `{name}` in the message, filled with `.replace`, because `format!` needs a literal. Log messages and TDLib keys stay untranslated. After changing strings, run `make pot`, add the new msgids to `po/uk.po`, then `make po`.
- Feedback:
  - toasts for one-off events; a deletion's toast has an Undo button
  - `adw::Banner` for connection state
  - `adw::StatusPage` for empty states
  - `adw::Spinner` while loading; the message history shows skeleton bubbles instead
- Design tokens (see `data/base.css` and the feature stylesheets):
  - Colors only from libadwaita variables (`--accent-bg-color`, `--view-bg-color`, palette `--green-4`, …), never hex.
  - Spacing on a 4/8/12/16 px grid. Exceptions: 2 px between bubbles of one group, the 9 px composer text margins that make it 40 px tall.
  - Type: message text 15 px, sender names 14 px bold, meta (time, status) 12 px.
  - Metrics follow Unigram (`Themes/Accent.xaml`, `Views/ChatView.xaml`):
    - bubble max ~432 px, padding 4/10/6, radius 15;
    - the composer is one 48 px bar holding 48 px buttons with 20 px icons, bottom-aligned, growing to 192 px.
  - Bubbles size to content, with 64 px kept free on the far side. Bubble text isn't selectable: copy through the context menu.
  - Within a group: name over the first bubble, avatar beside the last one, tighter corners between them.
- Dark styles use `window.dark …` selectors, never `@media (prefers-color-scheme: dark)`: the media query follows the desktop, not a theme forced in Settings. `App` keeps the `dark` class in sync with `adw::StyleManager` (`track_dark_style`). Surfaces over the wallpaper use the opaque `--bubble-bg-color`, not the translucent `--card-bg-color`.
- Use libadwaita style classes (`heading`, `dim-label`, `caption`, `numeric`, `card`, `boxed-list`, `navigation-sidebar`) before custom CSS. Custom CSS uses `var(--accent-bg-color)` and similar variables so dark mode and the accent colour keep working.

## Container gotchas

- **TDLib is linked statically.** The prebuilt TDLib needs the LLVM C++ runtime (`libcxx`, `libcxxabi`, `llvm-libunwind`, Fedora only; Arch lacks `libunwind.so.1`). Its static archives bundle OpenSSL 3, and Fedora 45 ships OpenSSL 4.
- **`glycin-loaders` is installed explicitly.** gdk-pixbuf 2.44 loads SVG icons through glycin. The `Dockerfile` uses `install_weak_deps=False`, which skips it, and every icon then renders as a broken image.
- **Host icon themes are mounted.** GTK takes the icon theme name from the host through the portal (`Fluent-dark` here). `~/.local/share/icons` is mounted read-only at `/usr/local/share/icons`; without it every icon renders as a broken image.
- **Adwaita fills icon gaps.** GTK4 falls back from the user theme only to hicolor. `main.rs` adds Adwaita's symbolic folders as search paths, so icons a third-party theme lacks (`avatar-default-symbolic` for avatars without initials) still render.
- **`userns_mode: keep-id`.** The host uid is also the container uid. D-Bus (portal settings, accessibility bus) authenticates by uid.
- **Host sockets are passed through.** The Wayland socket, the session bus and `$XDG_RUNTIME_DIR/at-spi` are mounted.
- **`network_mode: host`.** DNS on the compose network doesn't resolve on this machine.
- **Notifications use the freedesktop backend.** GNOME Shell drops GLib's default `gtk`-backend notifications from an app id without an installed `.desktop` file. `main.rs` sets `GNOTIFICATION_BACKEND=freedesktop` unless it's already set.
- **AppImage hook is patched.** `linuxdeploy-plugin-gtk` exports `GDK_BACKEND=x11` and `GTK_THEME=Adwaita`. `scripts/appimage.sh` deletes both lines between the deploy and pack passes, keeping native Wayland and libadwaita styling. The AppImage bundles Fedora 45 libraries, so it needs a host glibc at least as new.
- **GTK 4.24 links GStreamer itself.** `GtkMediaFile` and `GtkVideo` need no extra media module; they need plugins. The image installs `gstreamer1-plugins-good` (MP4 / Matroska / VP9), `gstreamer1-plugin-libav` (AAC) and `gstreamer1-plugin-openh264` (H.264, from the Fedora Cisco repo); Opus and Ogg come with `gstreamer1-plugins-base`. Sound goes to the host's PulseAudio / PipeWire socket, mounted at `/run/host-xdg/pulse/native` with `PULSE_SERVER` (the host needs `$XDG_RUNTIME_DIR/pulse/native`).
- **Voice recording.** `libs/recorder.rs` needs the `gstreamer1-devel` package (`gstreamer` crate 0.25, the system GStreamer 1.28), `gstreamer1-plugins-base` (`audioconvert`, `audioresample`, `opusenc`, `oggmux`) and `gstreamer1-plugins-good` (`pulsesrc`, `level`). `pipewire-gstreamer` provides `pipewiresrc`, the fallback when PulseAudio is missing; compose mounts the host's `$XDG_RUNTIME_DIR/pipewire-0` at `/run/host-xdg/pipewire-0` for it (`XDG_RUNTIME_DIR` points there). The host needs one of those sockets. Without a microphone, recording shows a toast.
- **AppImage and H.264.** `scripts/appimage.sh` bundles GStreamer with `linuxdeploy-plugin-gstreamer`, which points `GST_PLUGIN_SYSTEM_PATH` at the bundle, so the host's openh264 plugin is not visible there and the Cisco binary can't be redistributed. Videos and GIFs that GStreamer can't decode fall back to the system's default application (`gtk::FileLauncher`); voice notes, audio and VP9 play. This build step is untested. The same plugin copy carries `pulsesrc` and `pipewiresrc` for recording; the bundled libpulse and the host socket are untested too.
- **Locale.** `compose.yaml` passes the host's `LANG` / `LC_*` into the container, and `glibc-langpack-uk` makes `uk_UA` exist there, so `make run` shows Ukrainian under a Ukrainian host locale. `gettext-devel` provides the `libintl` that `gettext-rs` links (`gettext-system`). `scripts/appimage.sh` compiles `po/uk.po` into the AppImage's `usr/share/locale`.
- **Named volumes.** The cargo cache, the build output (`/cargo-target`) and the TDLib database (`/data`) live in named volumes. `make clean` deletes the login session too.
