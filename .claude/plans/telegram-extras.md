# Telegram extras: glass header, bubble tails, list thumbnails, bench overages

Round 3 after `telegram-polish.md` and `telegram-redesign.md` (both done). The user asked to do the four "Що ще можна зробити" items of `build/visual-polish/report.md` with care, and to show examples and screenshots.

## Materials

- `build/visual-polish/extras/refs/sheet.png`: references next to ggram now, one row per item. The crops are in the same folder:
  - `header-unigram.png`, `header-mac.png`, `header-ours.png`;
  - `tails-ios.png`, `tails-desktop.png`, `tails-ours.png`;
  - `thumbs-unigram.png`, `thumbs-desktop.png`, `thumbs-ours.png`.
- `build/visual-polish/extras/before/`: `make shots` of the tree before this round. The bubble layout fix in item 4 is already in this tree and draws the same as round 2.
- `build/` is git-ignored. The Google Play and App Store pictures are copyrighted, so nothing from it is committed.

## What separates ggram from the references

1. **Header.**
   - Unigram and macOS draw the chat header as a floating rounded glass card. The history scrolls under it, so the wallpaper continues to the top edge.
   - Ours is a full-width strip. Content never passes under it, so the 86 % glass reads as a flat grey bar.
2. **Bubble tails.**
   - iOS, Android, Desktop and Unigram give the last bubble of a group a curved tail on the sender's side.
   - Ours only sharpens that corner to 6 px.
3. **List previews.**
   - Telegram shows a small rounded thumbnail before the text when the last message is a photo or video.
   - Ours shows only "Photo" or the caption.
4. **Bench overages** (pre-existing, measured at HEAD as well): two-pane resize p95 ~25 ms and switch chat p95 ~33–38 ms. The limits are ≤ 4 ms on a resize and ≤ 16 ms on a chat opening.

## Decision

### 1. Floating glass header

`src/features/chat/mod.rs`, `src/components/chat_header.css`, `src/features/chat/history/history.css`, `src/features/chat/message_search/mod.rs`, `AGENTS.md`.

- **The pane.** The chat `adw::ToolbarView` gets `set_extend_content_to_top_edge: true`, so the content overlay starts at y = 0 under the top bars.
- **The top-bar container** (`toolbarview.chat-pane > .top-bar`) becomes transparent with no shadow. This replaces the current glass-strip rule and its "painted edge to edge" comment.
- **Header and selection bar.** Both are `adw::HeaderBar`, so one selector, `toolbarview.chat-pane > .top-bar headerbar`, styles them as one floating card:
  - `margin: 8px 16px 0` (16 px sides, like the pinned card and the composer);
  - `border-radius: 12px`;
  - `background-color: var(--glass-bg-color)`;
  - `box-shadow: var(--shadow-float)`;
  - the 47 px inner metrics stay as they are.
  - Window controls stay inside the card.
- **Search bar.** The `gtk::SearchBar` of `ChatSearch` becomes the same card under the header: `toolbarview.chat-pane > .top-bar searchbar > revealer > box` gets the margin, radius, glass and shadow above, `min-height: 47px`, `padding: 0 6px`, and no border or inset shadow.
  - Each card row is therefore exactly 8 + 47 = 55 px.
- **Insets come from CSS classes on the content overlay** (`content` in `chat/mod.rs`, which already gets `pinned-shown`):
  - Add `search-shown` with the same visibility-notify pattern, on `model.search.widget()`, whose visibility `ChatPage` toggles. One small helper adds or removes a class with a widget's visibility, for both classes.
  - The overlay box holding the pinned card loses `set_margin_top: 8` and gets the class `pinned-slot`.
  - With T = 63 (8 + 47 + 8) without search and T = 118 with search:

    | Rule | Value |
    |---|---|
    | `.pinned-slot` margin-top | T |
    | `listview.messages` padding-top | T, or T + 56 with `pinned-shown` (48 px card + 8) |
    | `.sticky-day` margin-top | the list's padding-top + 8 |

    That gives padding-top 63 / 119 / 118 / 174 for: none, pinned, search, both.
  - The search results list of `message_search` (its `gtk::ScrolledWindow` child) gets a class with padding-top 118.
  - The CSS comment carries the arithmetic once.
- **Jumps need no code.** GTK draws list rows inside the CSS padding box (`gtk_list_base_size_allocate_child` clips to the padding rect) and `scroll_to` aligns a target to the content box. So a jump to a pinned message, a search hit or the first unread message lands just below the cards, and rows still scroll under them. Verify it in a shot; don't add scrolling code.
- **No line at the top.** If libadwaita's undershoot draws a line or shade at the top edge of the extended content, turn it off for the chat pane only.
- **`AGENTS.md`:**
  - Replace "The header stays opaque." with the floating cards and the inset classes, including the GTK padding fact above.
  - Update the `chat_header.rs (+ .css)` row and the pinned-bar sentence that mentions `pinned-shown`.
  - Add "a floating glass chat header" to the deliberate departures.

### 2. Bubble tails

`data/icons/`, `data/ggram.gresource.xml`, `src/components/message_bubble/mod.rs`, `message_bubble.css`, `data/base.css`, `AGENTS.md`.

- **Two hand-drawn 16×16 symbolic icons**, filled `#bebebe`, only `M`, `L`, `C`, `Z` with absolute coordinates (GTK's symbolic renderer):
  - `ggram-bubble-tail-symbolic.svg` (incoming, sender on the left): `M16 0 L8 0 L8 8 C8 12.4 5.4 15 1.2 15.5 C0.4 15.6 0.5 16 1.3 16 L16 16 Z`.
    - The right half (x 8–16) is a solid block that lies over the bubble's bottom corner.
    - The left half is the curve out to the tip at the bottom.
  - `ggram-bubble-tail-out-symbolic.svg`: the mirror image, `M0 0 L8 0 L8 8 C8 12.4 10.6 15 14.8 15.5 C15.6 15.6 15.5 16 14.7 16 L0 16 Z`.
  - Register both in the gresource. They are hand-drawn like `ggram-search-symbolic`; `make icons` doesn't generate or delete them.
- **The widget.** In the row view, `bubble` becomes the main child of a new `gtk::Overlay`, which takes the bubble's place in `column`. Its one overlay child is the tail:
  - a `gtk::Image`, pixel size 16, `valign: End`, `can_target: false`, class `bubble-tail`;
  - `bind` sets its icon, `halign` (Start for incoming, End for outgoing) and the side class (`incoming` / `outgoing`).
  - It is visible only when the bubble ends its group and is neither `sticker` nor `media-only`.
  - The bubble keeps its click, menu and selection controllers.
  - The overlay takes over the bubble's `halign` and gets `valign: Start`, and sits inside the `Clamp` like the bubble did: an aligned `Fill` widget is measured width-for-height (AGENTS.md smoothness rule, item 4), and the `Clamp` stays the row's only `hexpand` child.
- **Layout.**
  - `.bubble.incoming { margin-left: 8px }` and `.bubble.outgoing { margin-right: 8px }` reserve the tail's space on every bubble, so the bubbles of a group stay aligned.
  - `BUBBLE_NEAR_MARGIN` goes 12 → 4, so the tail's tip sits where the bubble edge was.
  - The bubble's `valign: Start` and the other item 4 settings stay.
- **Colours.**
  - `.bubble-tail.incoming { color: var(--bubble-in) }`, `.bubble-tail.outgoing { color: var(--bubble-out) }`.
  - A new token `--shadow-tail` in `base.css` (light `0 1px 1px #00000014`, dark `0 1px 1px #00000040`) feeds `-gtk-icon-shadow`, so the tail continues the bubble's shadow.
- **Corner.**
  - The tail-side bottom radius of a group's last bubble becomes 0: it is hidden under the block, and 0 leaves no notch.
  - Media-only and sticker bubbles keep their own radius rules.
  - Update the `bubble_classes` doc comment about the tail corner.
- **`AGENTS.md`:** the "only the last bubble has the 6 px sharp tail corner" sentence describes the tail instead. Add "Telegram-style curved bubble tails" to the deliberate departures.

### 3. Thumbnails in chat-list previews

`src/features/media/mod.rs`, `src/features/sidebar/chat_list/{mod.rs,row.rs,chat_list.css}`, `src/bench/run.rs`, `AGENTS.md`.

- **Data.**
  - `media::preview_thumbnail(content: &MessageContent) -> Option<Vec<u8>>` returns the decoded minithumbnail of a photo, video, animation or video note: `media_of`, then a visual kind other than `Sticker`, then `mini`.
  - It is the minithumbnail only: no download for list rows.
- **Row data.** `ChatRow` gets `thumbnail: Option<Vec<u8>>`. It is set where `ChatRow` is built from the last message, and is `None` for a draft or while someone types.
- **Widget.** In `setup`, a `gtk::Picture` of 20×20:
  - `content_fit: Cover`, `can_shrink: true`, `valign: Center`, class `preview-thumbnail`;
  - `border-radius: 4px`, clipped with `overflow: hidden`;
  - added with `add_subtitle_start` *before* the author's, so the order is author, thumbnail, text.
- **Binding** follows `avatar::bind`:
  - a `Rc<Cell<u64>>` generation on the widgets, bumped in every `bind`;
  - `media::mini_texture(bytes, (40, 40), on_ready)`. 40 px is the minithumbnail's own size; it is shown at 20.
  - `on_ready` sets the paintable only if the generation is unchanged, by asking `mini_texture` again (now a cache hit).
  - Hidden, with no paintable, when the row has no thumbnail.
- **Bench data** in `run.rs`:
  - `MediaFiles` gets `mini_landscape` and `mini_portrait`: base64 JPEG bytes (`glib::base64_encode`) of 40×30 and 30×40 pictures written with `write_picture`.
  - Photos and videos in `media_content` carry `minithumbnail: Some(Minithumbnail { width, height, data })` to match their orientation. The video uses the landscape one.
  - Media rows go to `(id + chat_id.rem_euclid(MEDIA_EVERY)) % MEDIA_EVERY == 1`, so a quarter of the chats end with media.
  - `media_content` takes the kind index (0..7) instead of computing it:
    - `history` passes `(id / MEDIA_EVERY + chat_id.rem_euclid(7)) % 7`;
    - `pinned_messages` passes 2, the captioned photo, so the pinned card keeps its thumbnail.
  - Update the doc comments of `MEDIA_EVERY` and `media_content`.
- **`AGENTS.md`:** the chat_list row in the layout table mentions the preview thumbnail (minithumbnail only).

### 4. Bench overages: done by the coordinator, verify

- **Profiled** with `make bench-profile` (Switch and two-pane scenarios):
  - Half of the switch-chat layout and an eighth of the two-pane resize layout was GtkLabel's width-for-height binary search (`my_pango_layout_get_width_for_height`, ~9 Pango layouts per label).
  - Three places asked for that measure:
    - the aligned `row`, and the aligned `bubble`: a widget with `halign` Start/End and `valign: Fill` is measured width-for-height in `gtk_widget_adjust_size_allocation`;
    - `text_row`: a horizontal `GtkBox` measures a non-expanding child width-for-height when it allocates it.
- **Fixed** in `src/components/message_bubble/mod.rs`:
  - `valign: Start` on `row` and `bubble`;
  - `hexpand: true` on the bubble `adw::Clamp`, the row's only expanding child, which GtkBox allocates without measuring;
  - `text_row` is a `gtk::Grid`, which sizes columns from plain widths.
  - The rule is in `AGENTS.md`, including why the text label must not get `hexpand`: it would be measured wider than it is drawn and lose its last line.
  - Shots are unchanged apart from one word moving up a line in the long bubble. Its height is the same and nothing is clipped.
- **Measured** with `make bench`, before → after:

  | Scenario | p95 / max before (ms) | p95 / max after (ms) |
  |---|---|---|
  | Switch chat | 33.7–38.5 / 39.8 | 14.7 / 15.0 |
  | Open chat and go back, max | 35.4 | 18.1 |
  | Resize, two panes, p95 | 25.4 | 23.8 |

- **What remains** is two-pane resize (~24 ms) and collapsed resize (~20 ms). It is GTK re-wrapping the text of the ~205 alive rows at every new width: `gtk_list_view_measure` and its allocation measure every alive row, and Pango re-shapes each label per width. It shows only below ~990 px of window, where the bubble is narrower than its 520 px clamp. No app-side fix found; the report states it with the profile numbers.
- **No new code here.** The coder of items 1–3 must keep these settings (the tail overlay goes inside `column`, below the `Clamp`).

### Deliverables

- **Report.** `build/visual-polish/report.md` gets a "Раунд 3" section:
  - per item: what the references do, what changed, and before / after crops built like `sheet.png`;
  - the bench table above, plus the numbers of the final run.
- **Images.**
  - `build/visual-polish/extras/after/`: `make shots` after the round.
  - `build/visual-polish/extras/pairs/{header,header-dark,search,tails,tails-dark,thumbs,narrow}.png`: before | after side by side.
  - `build/visual-polish/extras/comparison.png`: references row, before row, after row.
- **Links** in the final reply are Markdown links relative to the project root, with `![…](…)` embeds.

## Acceptance criteria

- The chat header and the selection bar are 47 px glass cards with 8 px top and 16 px side margins, 12 px corners and `--shadow-float`, in light and dark, two-pane and narrow. The wallpaper and the history are visible above and beside them. There is no strip, line or undershoot at the top edge.
- The search bar is the same card under the header. In the shots, the first row of the history, the first search result, the pinned card and the day chip all sit fully below the cards, in all four combinations (pinned or not, search or not).
- With history scrolled up, rows pass visibly under the header card. A jump to the pinned message, read from the shots or checked by running the jump, lands below the cards.
- The last bubble of every incoming and outgoing group has a curved tail in the bubble's own colour, in light and dark and in every accent. Followed bubbles, stickers and media-only bubbles have none. Bubbles of a group stay aligned, and there is no seam or notch where the tail meets the bubble.
- Chat rows whose last message is a photo or video show a 20 px rounded thumbnail between the author and the text, from the minithumbnail, with no download. Drafts and typing rows have none. The bench shots show some.
- The item 4 settings are intact. `make bench`: switch chat p95 ≤ 16 ms, crossings and chat opening p95 ≤ 16 ms, "Resize, collapsed, chat list" p95 ≤ 4 ms. Two-pane and collapsed chat resize are no worse than 24.5 and 21 ms.
- `AGENTS.md` describes the floating header and inset classes, the tails and the list thumbnail. It has no stale "header stays opaque" or "6 px sharp tail corner" text, and the departures list names the new items.
- `make fmt && make fast-check` exit 0. `make shots` exits 0 with no new GTK or CSS warnings. The "Trying to measure … for width of 27" lines and the D-Bus and seat lines are pre-existing.
- The report, pairs, comparison and after shots exist in `build/visual-polish/` as listed in Deliverables. Nothing is committed.

## Parts

- [x] [1] Floating glass header (item 1)
  - Files: `src/features/chat/mod.rs`, `src/components/chat_header.css`, `src/features/chat/history/history.css`, `src/features/chat/message_search/mod.rs`, `AGENTS.md`.
  - Change: extend the chat `ToolbarView` content to the top edge, style header, selection bar and search bar as floating glass cards, add the `search-shown` / `pinned-slot` classes and the padding rules from "Decision 1", update `AGENTS.md` as listed there.
  - Done when: `make fmt && make fast-check` exit 0 and `make shots` show the cards and the insets in all four pinned / search combinations, light and dark, two-pane and narrow.
- [x] [2] Curved bubble tails (item 2)
  - Files: `data/icons/ggram-bubble-tail-symbolic.svg`, `data/icons/ggram-bubble-tail-out-symbolic.svg`, `data/ggram.gresource.xml`, `src/components/message_bubble/mod.rs`, `message_bubble.css`, `data/base.css`, `AGENTS.md`.
  - Change: add the two icons, the tail overlay inside the `Clamp` (keeping the item 4 settings), margins, `BUBBLE_NEAR_MARGIN` 4, colours, `--shadow-tail`, zero tail-side corner radius, update the doc comment and `AGENTS.md`.
  - Done when: `make fmt && make fast-check` exit 0 and shots show tails on the last bubble of groups only, with no seam, in light and dark.
- [x] [3] Thumbnails in chat-list previews (item 3)
  - Files: `src/features/media/mod.rs`, `src/features/sidebar/chat_list/{mod.rs,row.rs,chat_list.css}`, `src/bench/run.rs`, `AGENTS.md`.
  - Change: `media::preview_thumbnail`, `ChatRow.thumbnail`, the 20×20 `gtk::Picture` bound with a generation counter and `mini_texture`, bench minithumbnails and `media_content` kind index, update `AGENTS.md`.
  - Done when: `make fmt && make fast-check` exit 0 and bench shots show rounded thumbnails between author and text, none on drafts or typing rows.
- [x] [4] Verify and report (item 4 and deliverables)
  - Files: none in `src/`; `build/visual-polish/report.md` and `build/visual-polish/extras/*`.
  - Change: run `make fmt && make fast-check`, `make shots`, build the pairs, comparison and the "Раунд 3" report section; the coordinator runs `make bench` with the user's permission and records the numbers.
  - Done when: all Acceptance criteria hold and the deliverables exist; nothing is committed.
- [x] [5] Caption text lost its padding
  - File: `src/components/message_bubble/message_bubble.css`.
  - The text row is now a `gtk::Grid` (item 4), so `.bubble.captioned > box { padding: 0 12px 6px; }` no longer matches it. In `extras/after/search.png`, `chat.png`, `chat-dark.png` and `narrow.png` the caption of a photo starts at the bubble's edge, and the tail's block hides its first letter ("aking a look now").
  - Change the selector to `.bubble.captioned > box, .bubble.captioned > grid`.
  - Check in the new shots: the caption sits 12 px from the bubble edge, and the time 12 px from the right edge.
- [x] [6] The list thumbnail is drawn at 30 px, not 20
  - File: `src/features/sidebar/chat_list/row.rs`.
  - A `gtk::Picture`'s natural size is its texture's size. The 40 px texture makes the subtitle row give the picture up to 40 px: it measures 30×30 in `extras/after/chat.png`.
  - Decode at exactly the reserved size, as the pinned bar does: `media::mini_texture(bytes, (THUMBNAIL_SIZE, THUMBNAIL_SIZE), …)` in both calls. Remove `MINITHUMBNAIL_SIZE` and its doc comment.
  - Check: 20×20 in the new shots.
- [x] [7] Bench histories back to the measured workload
  - File: `src/bench/run.rs`.
  - The per-chat media offset and kind changed the histories the bench times. On the same code, `make bench` with the new placement gives two-pane resize p95 29.5, collapsed chat resize 27.6 and switch chat 18.0 ms. With the old placement it gives 24.5, 20.7 and 14.8. That breaks the acceptance limits, and the app is no slower.
  - In `history`, go back to `if id % MEDIA_EVERY == 1 && has_media()` with `kind = (id / MEDIA_EVERY) % 7`.
  - Then, so that some chats still end with media: when `chat_id.rem_euclid(3) == 0` and `has_media()`, replace the content of the newest message (the last element of the collected `Vec`) with `media_content(chat_id, MESSAGE_COUNT, chat_id.rem_euclid(4), &mut dice)`: landscape photo, portrait photo, captioned photo or video, all with minithumbnails. Only that one row per chat changes.
  - The doc comment of `MEDIA_EVERY` goes back to "Every this many messages is a photo, video, sticker, document or voice note (25%)". One short comment on the newest-message rule says it gives the chat list its thumbnails.
  - Keep the `kind` parameter of `media_content` and the minithumbnails.
- [x] [8] Shots of the in-chat search bar
  - File: `src/bench/shots.rs`.
  - No shot shows the search card or the `search-shown` insets. `extras/pairs/search.png` is the header of the "2402" chat with no search bar.
  - In `click_tooltip`, a `gtk::ToggleButton` toggles (`button.set_active(!button.is_active())`) instead of only turning on.
  - Search with the pinned card: after `Step::Shot("chat".into())`, add `Step::Click("Search in Chat"), Step::Shot("chat-search".into()), Step::Click("Search in Chat")`.
  - Search without it: after `Step::Shot("group".into())`, add `Step::Click("Search in Chat"), Step::Shot("group-search".into()), Step::Click("Search in Chat")`.
  - Every other shot stays as it is.
- [x] [9] Stale `valign` on the bubble
  - Files: `src/components/message_bubble/mod.rs`, `AGENTS.md`.
  - Since item 2, `bind` aligns `bubble_overlay`, not `bubble`. The bubble fills the overlay, so its `set_valign: gtk::Align::Start` and the comment "Aligned in `bind`: see `row`." are wrong: remove both from `bubble`. Keep them on `bubble_overlay`.
  - In the `AGENTS.md` rule "No width-for-height measures in a message row", "the aligned `row` and `bubble` have `valign: Start`" becomes "the aligned `row` and `bubble_overlay` have `valign: Start`".
- [x] [10] Deliverables from the fixed tree
  - Files: `build/visual-polish/extras/after/`, `extras/pairs/`, `extras/comparison.png`, `build/visual-polish/report.md`.
  - After [5]–[9], run `make fmt && make fast-check` and `make shots`, then copy `build/shots/*.png` to `extras/after/`.
  - Rebuild the pairs:
    - `search.png`: the top 260 px of `before/chat.png` | `after/chat-search.png`, plus a second row with `after/group-search.png`, so all four pinned / search combinations are shown;
    - `tails.png` and `tails-dark.png`: crops whose after side shows the whole last bubble of an incoming and of an outgoing group with its tail. The bottom edge must not be cut;
    - `thumbs.png`: the chat list with at least two thumbnails;
    - the other pairs and `comparison.png` from the new shots.
  - In the "Раунд 3" section of `report.md`, the search link points to the new pair. The bench line says the final numbers come from the coordinator's `make bench` at review; the coordinator fills them in there.
