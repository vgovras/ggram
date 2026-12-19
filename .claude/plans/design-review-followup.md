# Design review follow-up: Settings in the main pane, and the leftovers

`design-review-fixes.md` is done (`make fast-check` clean). Two things remain:

- Settings still live in the 340 px sidebar, while in the design (`docs/design/ui-review/design/ScreenSettings.png`) they fill the main pane and the sidebar keeps the chat list. That plan left this out on purpose.
- A fresh `make shots` (2026-12-19) shows the six leftovers below.

## Decisions

- **The content pane becomes a `gtk::Stack`** (no transition, not homogeneous) of `chat` (the `ChatPage` widget, added once and never reparented), `settings` (the `Settings` widget) and `contacts` (an empty state).
  - `App` owns `Settings`; it leaves `Sidebar`.
  - The sidebar's page stack keeps `chats | contacts | calls`. `Page::Settings` shows the `chats` page, as in the design, where the list stays beside Settings.
- **`Sidebar` outputs `SidebarOutput::Page(Page)` on every page change** (`nav::Page` becomes `pub` through `sidebar`). `App` maps it to the content page:
  - Settings → `settings` (and `SettingsMsg::Load`);
  - Contacts → `contacts`;
  - Chats and Calls → `chat`.
  - Calls keeps the chat: there is no calls list to pair an empty state with.
- **The open chat stays open behind Settings or Contacts.**
  - On entering them, the sidebar unselects the row (`ChatListMsg::Unselect`), so a click on any row, the open one included, opens it: `ChatPage` ignores `Open` for the chat it already shows, and the content goes back to `chat`.
  - Picking Chats in the rail re-selects the open chat (`SidebarMsg::Show(id)`; `App` keeps `open_chat: Option<i64>`, set in `open_chat` and cleared on `CloseChat`).
  - Deviation: the design keeps the row highlighted behind Settings. Ours unselects it, because the list opens chats on selection change.
- **Collapsed window:**
  - Settings in the bottom bar hides the sidebar overlay (like `show_chat`), and the content shows Settings with a Back button. Back shows the list again on the Chats page.
  - `pin_sidebar` becomes `!(shows_chat || shows_settings)`, so collapsing while Settings shows keeps Settings.
  - Contacts stay a sidebar page there; the content's empty state just isn't visible.
- **The Settings header is the design's:** the centred title "Settings", the window's close button (libadwaita shows it in the content pane) and the Back button while collapsed. The "Edit Profile" button goes: the design has none, and it only showed "Not implemented yet".
- **The Settings layout needs no change.** The theme cards and wallpaper tiles are already homogeneous rows, so they widen with the pane. `adw::PreferencesPage` clamps the column like the design's ~560 px cards.
- **No change for these** (seen in the shots, not problems):
  - The sticky day chip floating over a bubble while scrolling is how Telegram behaves.
  - So does the floating jump button over a bubble on mid widths (`medium.png`).
  - "В-третьих" contains a real hyphen.
  - The group sender avatars and the narrow header are fine.

## Changes

### Settings and Contacts in the main pane

1. `app/mod.rs`:
   - The split view's content is the stack above.
   - `App` gets `settings: Controller<Settings>` (Toast → `AppMsg::Toast`, Back → `AppMsg::SettingsBack`), plus the fields `open_chat` and `shows_settings`.
   - New message `AppMsg::Page(Page)`, handled as in Decisions.
   - `show_chat` sets the content to `chat`.
   - `Collapsed` also sends `SettingsMsg::SetCollapsed`.
   - `SettingsBack` shows the sidebar and sends `SidebarMsg::ShowPage(Page::Chats)`.
   - The `contacts` empty state is an `adw::StatusPage` with the `status-icon-circle` class (from the Calls page), `ggram-contacts-symbolic`, title "Choose a Contact" and description "Pick a contact to start a chat".
2. `app/router.rs`: `ChatFolders` also sends `SettingsMsg::FoldersChanged`.
3. `features/sidebar/mod.rs`:
   - `settings` leaves the struct, `init` and the page stack.
   - `show_page` sends `SidebarOutput::Page(page)` and unselects the row for Settings and Contacts.
   - It no longer loads Settings.
   - `FoldersChanged` no longer forwards to Settings.
   - `pub use nav::Page`.
4. `features/sidebar/nav.rs`: `Page::Settings.stack_name()` is `"chats"`.
5. `features/settings/mod.rs`:
   - New input `SetCollapsed(bool)` and output `SettingsOutput::Back`.
   - The header gets `pack_start` Back (`ggram-back-symbolic`, tooltip and accessible label "Back", visible while collapsed) and loses the edit button.
6. `features/settings/profile.rs`: the phone label shows `+{number}` at once, then the `phone::format` result. Without it the line stays empty until TDLib answers, and forever in the bench.
7. `po/uk.po`: "Choose a Contact" → «Оберіть контакт», "Pick a contact to start a chat" → «Виберіть контакт, щоб почати розмову»; then `make pot`, `make po`.
8. `AGENTS.md`:
   - the `app/mod.rs`, `features/sidebar/mod.rs` and `features/settings/` rows;
   - data flow 11;
   - the smoothness note on the sidebar page stack (Settings now in the content stack, which also has no transition).

### Leftovers from the shots

9. **Contacts skeleton covers the action rows** (`features/contacts/mod.rs`): `skeleton_rows()` is an overlay over the whole page. Move it into the scrolled `gtk::Box` after the "Sorted by Name" label: visible while `!model.is_loaded`, with the `ListView` visible while loaded. Drop the `gtk::Overlay` if nothing else uses it.
10. **Search filter pills unstyled** (`features/sidebar/global_search/global_search.css`): a `GtkToggleButton`'s CSS node is `button.toggle`, not `togglebutton`. The selectors become `.search-filters > button.toggle` and `.search-filters > button.toggle:checked`.
11. **Folder tabs fade is a dark strip** (`features/sidebar/folders/mod.rs`, `folders.css`): the translucent grey track scrolls inside the `ScrolledWindow`, while the fade over it ends in `--sidebar-bg`. The track's background (solid `--track-color`) and its 10 px radius move to the overlay holding the scroller and the fade, with `overflow: hidden`. The fade becomes `linear-gradient(to left, var(--track-color), transparent)`.
12. **Hairline above the composer** (`features/chat/history/mod.rs`, `history.css`): libadwaita draws `scrolledwindow > undershoot.bottom` as a 1 px inset shadow while messages continue below (the chat `ToolbarView` is already `Flat`). The history's `ScrolledWindow` gets the class `history-scroller`, and its `undershoot.top` / `undershoot.bottom` get `box-shadow: none`.
13. **The pinned card still shows the text below** (`features/chat/pinned/pinned.css`): the background becomes opaque `var(--bubble-in)`.

### The rest of the review (`docs/design/ui-review/README.md` §5, §7)

14. **Search field as in `design/ScreenSearch.png`** (`features/sidebar/mod.rs`, `components/search_entry.css`):
    - A flat "Cancel" `gtk::Button` (`heading`) to the right of the search entry, visible while the query isn't empty. It clears the entry, which ends the search.
    - The focused entry gets a 2 px `--accent-bg` ring (`box-shadow`, so its size doesn't change).
    - "Cancel" already exists as a msgid; the button gets a tooltip-free text label, so no new string.
15. **Reply / edit bar as a card** (`components/composer/mod.rs`, `composer.css`, `design/StateComposer.png`):
    - The target box gets the class `composer-target`: background `--bubble-in`, radius 12, `--shadow-float`, 16 px side margins and 6/12 padding.
    - Its text column gets a 3 px `--accent-bg` left border with 8 px padding.
16. **Recording as in `design/StateComposer.png`** (`components/composer/mod.rs`, `composer.css`, `components/message_bubble/bubble_media.rs`):
    - An 8 px red dot (`--destructive-bg-color`, a CSS circle) replaces the red mic icon, and the timer is bold.
    - The `gtk::LevelBar` gives way to a `gtk::DrawingArea` that draws the last 40 levels as bars with `draw_waveform`. Make that `pub(crate)` and take the colour from `--accent-bg` through the area's CSS colour. The composer keeps them in a `VecDeque<u8>`: pushed on `Event::Level`, cleared when recording starts.
    - While recording, the send button gets the class `recording`, a 6 px `--accent-tint` halo (`box-shadow`).
    - The design's "swipe to cancel" hint stays out: the desktop has the Cancel button.
17. **Shots to check this plan** (`bench/shots.rs`): add `settings-narrow` (the narrow window with Settings open).

## Acceptance criteria

- The split view's content is a `gtk::Stack` with `chat`, `settings` and `contacts` children, no transition, and the `ChatPage` widget added once.
- `App` owns the `Settings` controller; `Sidebar` has no `settings` field and its page stack has no `settings` child.
- Picking Settings (rail, bottom bar or the rail avatar) shows Settings in the content pane, while the sidebar shows the chat list with the Settings rail item active.
- Picking Contacts shows the contacts list in the sidebar and the "Choose a Contact" empty state in the content pane (wide layout).
- While Settings or Contacts show, clicking any chat row, including the previously open one, shows that chat in the content pane and switches the rail to Chats.
- Picking Chats in the rail brings back the chat that was open, with its row selected.
- On a collapsed window, Settings covers the window with a Back button; Back returns to the chat list on the Chats page.
- Collapsing the window while Settings show keeps Settings visible (`pin_sidebar` accounts for it).
- The Settings header has the centred "Settings" title and no Edit Profile button.
- Folder changes still reach Settings (`SettingsMsg::FoldersChanged` from the router).
- The Settings phone label shows `+{number}` before `phone::format` returns.
- The contacts skeleton rows sit below the "Sorted by Name" heading inside the scrolled box; no overlay covers the action rows.
- `global_search.css` styles `.search-filters > button.toggle`, and the checked pill uses `--accent-bg` / `--accent-on`.
- The folder tabs' track background and radius are on the container outside the scroller; the fade ends in the same solid `--track-color`.
- The history's `ScrolledWindow` has the `history-scroller` class, and its undershoots have no box-shadow.
- `pinned.css` gives the card an opaque `var(--bubble-in)` background.
- The search box shows a "Cancel" button while the query isn't empty; clicking it clears the search. The focused entry has an accent ring.
- The composer's reply / edit bar is a `composer-target` card with an accent left border on its text.
- While recording, the composer shows a red dot, a bold timer and live level bars (no `gtk::LevelBar`), and the send button has the `recording` halo.
- `make shots` writes `settings-narrow.png`.
- New strings are wrapped in `gettext` and translated in `po/uk.po`.
- AGENTS.md describes Settings in the content stack.
- `make fast-check` is clean.

## Parts

- [x] [1] Settings and Contacts in the content pane
  - Files: `app/mod.rs`, `app/router.rs`, `features/sidebar/mod.rs`, `features/sidebar/nav.rs`, `features/settings/mod.rs`, `features/settings/profile.rs`, `po/uk.po`, `po/ggram.pot`, `AGENTS.md`.
  - Do changes 1 to 8 of "Settings and Contacts in the main pane": the content stack, `SidebarOutput::Page`, `AppMsg::Page`, Settings owned by `App`, the collapsed Back button, the phone label, the two new strings with `make pot` and `make po`, the AGENTS.md rows.
  - Done when the acceptance criteria about the content stack, Settings, Contacts, Back, `pin_sidebar`, folders, the phone label, strings and AGENTS.md hold and `make fast-check` is clean.
- [x] [2] Leftovers from the shots
  - Files: `features/contacts/mod.rs`, `features/sidebar/global_search/global_search.css`, `features/sidebar/folders/mod.rs`, `features/sidebar/folders/folders.css`, `features/chat/history/mod.rs`, `features/chat/history/history.css`, `features/chat/pinned/pinned.css`.
  - Do changes 9 to 13: skeleton rows inside the scrolled box, `button.toggle` selectors, the folder track on the outer overlay, `history-scroller` undershoots, the opaque pinned card.
  - Done when the matching acceptance criteria hold and `make fast-check` is clean.
- [x] [3] Search Cancel, reply bar card and recording
  - Runs after part [1]: both edit `features/sidebar/mod.rs`, so they are not parallel.
  - Files: `features/sidebar/mod.rs`, `components/search_entry.css`, `components/composer/mod.rs`, `components/composer/composer.css`, `components/message_bubble/bubble_media.rs`.
  - Do changes 14 to 16: the Cancel button and focus ring, the `composer-target` card, the red dot, bold timer, level bars drawn by `draw_waveform` and the `recording` halo.
  - Done when the matching acceptance criteria hold and `make fast-check` is clean.
- [x] [4] Shot for the narrow Settings
  - Files: `bench/shots.rs`.
  - Do change 17: add `settings-narrow`.
  - Done when `make shots` writes `settings-narrow.png` and `make fast-check` is clean.
- [x] [5] Hairline above the composer: drop the undershoot gradient too
  - Files: `features/chat/history/history.css`.
  - libadwaita's `toolbarview.undershoot-bottom scrolledwindow > undershoot.bottom` draws both an inset `box-shadow` and `background: linear-gradient(to top, shade 75%, transparent 4px)`. The 4 px gradient is the line that `make shots` still shows above the composer.
  - In the `.history-scroller > undershoot.top, .history-scroller > undershoot.bottom` rule, add `background: none;` next to `box-shadow: none;`.
  - Done when the rule sets both `box-shadow: none` and `background: none`, and `make fast-check` is clean.
- [x] [6] Folder tabs fade: no dark band
  - Files: `features/sidebar/folders/folders.css`.
  - GTK blends `transparent` as transparent black, so `linear-gradient(to left, var(--track-color), transparent)` turns grey in its middle. Measured in `chat.png`: the track is 223 and the fade's middle 167.
  - Make the fade `linear-gradient(to left, var(--track-color), alpha(var(--track-color), 0))`.
  - Done when the `.folder-fade` gradient has no `transparent` and `make fast-check` is clean.
- [x] [7] Recording level bars: one bar per level, scrolling in from the right
  - Files: `components/composer/mod.rs`, `components/message_bubble/bubble_media.rs`.
  - Now `draw_waveform` stretches the few levels of the first seconds across the whole area, so it shows a few wide blocks.
  - In `bubble_media.rs`, make `BAR_STEP` `pub(crate)`.
  - In the composer:
    - On recording start, fill `levels` with `LEVEL_BARS` zeros instead of clearing it. They draw as the 4 px minimum bars, and new levels push them out from the right.
    - Give the `levels_area` `set_content_width(LEVEL_BARS as i32 * BAR_STEP)` and `set_halign(gtk::Align::Start)`, keeping `set_hexpand: true` so Cancel stays at the end. Then `draw_waveform` draws exactly one bar per level.
  - Done when `levels` always holds `LEVEL_BARS` samples while recording, the area is `LEVEL_BARS × BAR_STEP` wide, and `make fast-check` is clean.
- [x] [8] App: no duplicate row selection, and Chats on a narrow window doesn't open the restored chat
  - Files: `app/mod.rs`.
  - `AppMsg::OpenMessage`: delete the `self.sidebar.emit(SidebarMsg::Show(chat_id))` line and its comment, since `show_chat` now sends it.
  - `AppMsg::Page(Page::Chats)`: re-select `open_chat` only when `!widgets.split_view.is_collapsed()`.
    - On a narrow window the startup chat is open behind the list (`RestoreChat`).
    - Contacts → Chats in the bottom bar then sent `Show`, the list answered `Open`, and `show_chat` hid the list behind that chat.
  - Done when `OpenMessage` emits no `SidebarMsg::Show` of its own, `Page(Chats)` checks the collapsed state before `SidebarMsg::Show`, and `make fast-check` is clean.
