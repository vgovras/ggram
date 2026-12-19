# Telegram redesign, round 2: structure, not just colours

Round 1 (`telegram-polish.md`, done) changed colours, weights and the wallpaper tile. The user says the difference is too small and asks for a real rework towards Telegram's own apps (references in `build/visual-polish/refs/`). The design in `docs/design` no longer binds where it conflicts; `AGENTS.md` records each departure.

## What still separates ggram from the references

1. **The 80 px icon rail.** No Telegram app has it.
   - macOS puts Chats, Contacts, Calls and Settings in a floating tab bar at the foot of the chat list. That is our collapsed `bottom-bar`.
   - iOS and Android use a bottom bar or a menu.
   - The rail makes the left side look like a GNOME utility, not a messenger, and takes 80 px from the chat.
2. **Outgoing bubbles.** Ours are a saturated blue-to-violet gradient with white text, which turns into heavy walls on long messages. Telegram Desktop, Android, macOS and Unigram all use a light tinted outgoing bubble with dark text, accent ticks and an accent waveform; in dark, a muted accent bubble with white text.
3. **Service chips.** Our day chip is a white card with grey text. Telegram's date and service chips are translucent dark pills with white text that sit in the wallpaper.
4. **Chat rows.** 48 px avatars in 60 px rows read as a desktop list. Telegram's mobile and macOS lists use 54 px or larger avatars in roomier rows. The list header says "ggram", where Telegram says "Chats".
5. **Wallpaper repetition.** Nine glyphs repeat on a 160 px grid, and the grid is visible. Telegram's tile is large and irregular.

## Decision

1. Rail → a floating tab bar in every width (`src/features/sidebar/mod.rs`, `nav.rs`, `sidebar.css`, `src/app/mod.rs`):
   - Remove the rail box, `RAIL_WIDTH`, the own-avatar button (`own_avatar`, `own_button`) and everything that only feeds them.
   - `bottom_bar` is always visible. `PageButtons::new` loses its orientation parameter and builds only the horizontal bar. Comments that talk about a rail or about keeping two groups in sync change to match.
   - Rename the classes `rail-item`, `rail-pill`, `rail-caption` and `rail-badge` to `page-tab`, `page-tab-pill`, `page-tab-caption` and `page-tab-badge` (no Colloid rule matches `page-tab`). Rename `rail_item` to `page_tab`. The `pgettext("Rail caption", …)` context becomes "Tab caption" in `nav.rs`, `po/ggram.pot` and `po/uk.po` (`make pot`, `make po`). Check `src/bench/run.rs` and `shots.rs` for other sizes tied to 420 / 724 / 1100 and adjust them.
   - `sidebar.css`:
     - remove `box.rail` and `button.rail-avatar`;
     - merge `button.rail-item` with `box.bottom-bar button.rail-item` into one `button.page-tab` rule with the bar's values (`min-width: 0`, `border-radius: 999px`, `min-height: 62px`, `padding: 0`, no background or shadow);
     - the 84 px list padding (`.collapsed-sidebar listview`) applies in every width. The sidebar root gets a permanent class `chat-sidebar`, and the rule becomes `.chat-sidebar listview`;
     - `collapsed-sidebar` stays only for the opaque background.
   - `src/app/mod.rs`:
     - `SIDEBAR_WIDTH` becomes 340;
     - the breakpoint becomes `max-width: 644sp` (340 + the chat pane's 304);
     - the comments with 420 and 724 change to match.
   - `src/features/profile/mod.rs`: `COLLAPSE_CONDITION` becomes `max-width: 1060sp` (340 + 360 + 360).
   - `src/bench/shots.rs`: the just-above-the-breakpoint shot `Step::Size(728, 736)` becomes `Step::Size(648, 736)`.
2. Light outgoing bubbles (`data/base.css`, `message_bubble.css`, `bubble_media.rs`):
   - New tokens:
     - on `:root, window`: `--bubble-out: color-mix(in srgb, var(--accent-bg) 14%, #ffffff)`, `--bubble-out-fg: var(--fg)`, `--bubble-out-meta: var(--accent)`;
     - on `window.dark`: `--bubble-out: color-mix(in srgb, var(--accent-bg) 42%, var(--bubble-in))`, `--bubble-out-fg: #ffffff`, `--bubble-out-meta: #ffffffb3`.
     - They follow the accent themes, because the accent provider sets `--accent-bg` on `window`.
   - `.bubble.outgoing`: `background-color: var(--bubble-out); color: var(--bubble-out-fg); box-shadow: var(--shadow-card);`. No gradient.
     - Its comment says Telegram's light tinted outgoing bubble.
   - `.bubble.outgoing .message-meta`: `color: var(--bubble-out-meta)`.
   - Links: `.bubble.outgoing link` uses `var(--accent)` without underline. `window.dark .bubble.outgoing link` uses `var(--bubble-out-fg)` with an underline.
   - `.reply-author` gets `color: var(--accent)` for both directions, replacing the `.bubble.incoming .reply-author` rule.
   - Remove `.bubble.outgoing .reply-quote` and `.bubble.outgoing .card-detail`: the default quote and `dim-label` now read well on the light bubble.
   - The voice note's `gtk::DrawingArea` in `bubble_media.rs` gets `add_css_class: "waveform"`.
     - `.waveform { color: var(--accent); }`;
     - `window.dark .bubble.outgoing .waveform { color: var(--bubble-out-fg); }`.
3. Service chips (`data/base.css`, `history.css`):
   - Tokens: `--service-bg: #0000004d` light, `#00000066` dark, and `--service-fg: #ffffff`.
   - `.day-separator`: `background-color: var(--service-bg); color: var(--service-fg);`.
   - `.sticky-day` drops its own background and shadow and keeps its `margin-top`, so the sticky chip looks like the inline one.
4. Chat rows:
   - `src/features/sidebar/chat_list/row.rs`: `avatar_size: 54`.
   - `chat_list.css`: row padding `9px 12px 9px 6px` (72 px rows). The size comment changes to match.
   - Sidebar header title (`sidebar/mod.rs`, both places that use `gettext("ggram")`): `gettext("Chats")`. The archive title stays.
5. Wallpaper tile: `data/pattern.svg` and `data/pattern-dark.svg` are rebuilt as one irregular 336 px tile.
   - Root: `width="336" height="336" viewBox="0 0 336 336"`, with the same stroke attributes and colours as now.
   - `<defs>` holds the nine glyphs of the current file as `<g id="g0">`…`<g id="g8">`, in file order, with their own `translate` and `rotate` removed. The five loose dots go.
   - 36 `<use>` elements, one per cell of a 6 × 6 grid (row r, column c, 0–5):
     - `href="#g{(r*4 + c) % 9}"`;
     - `transform="translate({x} {y}) rotate({a}) scale(0.75) translate(-12 -12)"`;
     - `x = 28 + 56c + (((r*7 + c*3) % 5) - 2) * 4`;
     - `y = 28 + 56r + (((r*3 + c*5) % 5) - 2) * 4`;
     - `a = (((r*5 + c*7) % 7) - 3) * 10`.
   - CSS URLs are loaded through librsvg, which draws `<use>`, `<circle>` and `<rect>`. Only symbolic icons go through GTK's path-only renderer.
6. `AGENTS.md`: update every mention of the rail and of the old numbers.
   - Places to change:
     - the scope line;
     - the Layout rows for `app/mod.rs`, `sidebar/mod.rs`, `nav.rs`, `profile/mod.rs` and `data/pattern.svg`;
     - the smoothness rules (fixed sidebar width, the rail toggling with the collapsed state, the rail switching pages);
     - GNOME HIG › Adaptive layout (724sp = 420 + 304, the rail becoming a bottom bar, 1100sp).
   - Extend the design-departure bullet with:
     - the floating tab bar instead of the rail;
     - light tinted outgoing bubbles;
     - translucent service chips;
     - 54 px avatars in 72 px chat rows;
     - "Chats" as the list title;
     - the irregular 336 px wallpaper tile.
7. Strings: if a `gettext` string appears or disappears, run `make pot`, update `po/uk.po`, then `make po`. "Chats" already has a translation.
8. Report, by the coordinator at the review:
   - `build/visual-polish/after/` is moved to `round1/`;
   - new after shots go to `after/`;
   - `comparison.png` and `pairs/*.png` are rebuilt (references, original before, round 2 after);
   - `report.md` gets a round 2 section.
   - The coordinator also runs `make bench`, because the breakpoint and the sidebar width change. Layout p95 must stay ≤ 4 ms on resize and ≤ 16 ms on breakpoint crossings and chat openings.

## Acceptance criteria

- No rail, `RAIL_WIDTH`, own-avatar button or `rail-*` class is left in `src/`. The tab bar shows in wide and narrow windows with Chats, Contacts, Calls and Settings, and `PageButtons::new` takes no orientation.
- `SIDEBAR_WIDTH` is 340, the main breakpoint is `max-width: 644sp`, the profile panel collapses at `max-width: 1060sp`, and the bench's just-wide shot is 648 px.
- The list's 84 px bottom padding applies in every width through `.chat-sidebar`.
- Outgoing bubbles use `--bubble-out`, `--bubble-out-fg` and `--bubble-out-meta` (light and dark values as above), with no gradient. The waveform has the `waveform` class and the accent colour. `.reply-author` is accent in both directions.
- `.day-separator` and `.sticky-day` use `--service-bg` / `--service-fg`.
- Chat list rows have 54 px avatars and 9 px vertical padding, and the list header reads "Chats".
- Both pattern SVGs are a 336 px tile of 36 `<use>` elements built by the formula, with nine `<defs>` glyphs and no loose dots.
- `AGENTS.md` has no stale mention of the rail, 420 px, 724sp, 1100sp or the 240 px tile, and the departure bullet lists the round 2 changes.
- New colours are tokens in `base.css`; feature CSS has no new hex.
- `make fmt && make fast-check` is clean and `make shots` succeeds.
- The coordinator's `make bench` keeps the layout thresholds above.
- The coordinator delivers the updated `report.md`, `comparison.png` and `pairs/` in `build/visual-polish/`, and shows them as Markdown links.
- Nothing is committed.

## Parts

- [x] [1] Floating tab bar replaces the rail
  - Files: `src/features/sidebar/mod.rs`, `src/features/sidebar/nav.rs`, `src/features/sidebar/sidebar.css`, `src/app/mod.rs`, `src/features/profile/mod.rs`, `src/bench/shots.rs`, `src/bench/run.rs`, `po/ggram.pot`, `po/uk.po`.
  - Do Decision item 1 in full: remove the rail, `RAIL_WIDTH` and the own-avatar button; `PageButtons::new` without orientation; rename `rail-*` classes and `rail_item`; merge the CSS rules; `chat-sidebar` class; `SIDEBAR_WIDTH` 340, breakpoint `max-width: 644sp`, profile `max-width: 1060sp`, shot `Step::Size(648, 736)`; the "Tab caption" context in nav.rs and both po files (`make pot`, `make po`).
  - Do item 4's header title ("ggram" → "Chats" in both places of `sidebar/mod.rs`).
  - Done when: no `rail`, `RAIL_WIDTH` or `rail-*` is left in `src/`, and `make fmt && make fast-check` is clean.
- [x] [2] Light outgoing bubbles and translucent service chips
  - Files: `data/base.css`, `src/components/message_bubble/message_bubble.css`, `src/components/message_bubble/bubble_media.rs`, `src/features/chat/history/history.css`.
  - Do Decision items 2 and 3: the `--bubble-out*` and `--service-*` tokens, the `.bubble.outgoing` rules without gradient, links, `.reply-author`, the removed quote and card-detail rules, the `waveform` class, `.day-separator` and `.sticky-day`.
  - Done when: feature CSS has no new hex and `make fmt && make fast-check` is clean.
- [x] [3] Roomier chat rows and the irregular wallpaper tile
  - Files: `src/features/sidebar/chat_list/row.rs`, `src/features/sidebar/chat_list/chat_list.css`, `data/pattern.svg`, `data/pattern-dark.svg`.
  - Do Decision items 4 (54 px avatars, row padding `9px 12px 9px 6px`, comment) and 5 (336 px tile of 36 `<use>` by the formula, nine `<defs>` glyphs, no loose dots).
  - Done when: both SVGs hold 36 `<use>` elements and `make fmt && make fast-check` is clean.
- [x] [4] AGENTS.md update
  - Files: `AGENTS.md`.
  - Do Decision item 6: no stale mention of the rail, 420 px, 724sp, 1100sp or the 240 px tile; extend the departure bullet with the round 2 changes.
  - Done when: a search for those terms in `AGENTS.md` finds nothing stale.
- [x] [5] Translucent wallpaper pattern
  - Files: `data/pattern.svg`, `data/pattern-dark.svg`, `src/features/chat/history/history.css`.
  - The 36-glyph tile is far too loud: opaque near-white strokes over the richer gradient. A host probe with GTK 4.24 showed that CSS SVG backgrounds honour `stroke-opacity`, so the pattern can be a translucent overlay that suits every accent's gradient.
  - `data/pattern.svg` root: replace `stroke="#eaeff8"` with `stroke="#000000" stroke-opacity="0.08"`.
  - `data/pattern-dark.svg` root: replace its `stroke="#25262c"` with `stroke="#ffffff" stroke-opacity="0.05"`.
  - Both roots: drop the unused `xmlns:xlink` attribute (the `<use>` elements use plain `href`).
  - `history.css`, the comment above `.chat-wallpaper`: replace the sentence "The pattern is pre-blended, since GTK ignores opacity in SVGs." with "The pattern's strokes are translucent, so one tile suits every accent's gradient."
  - Done when both roots carry the new stroke and opacity, no `xmlns:xlink` is left, and `make fmt && make fast-check` is clean.
- [x] [6] Leftovers
  - Files: `po/uk.po~`, `AGENTS.md`.
  - Delete the stray backup `po/uk.po~` (left by msgmerge).
  - `AGENTS.md`, GNOME HIG › Adaptive layout, the 644sp bullet: replace "(the overlay fills the window; a 376 px minimum would clip a 360 px window)" with "(the overlay fills the window)". With a 340 px sidebar, the 376 px reason no longer holds.
  - Done when `po/uk.po~` is gone and `AGENTS.md` has no "376".
