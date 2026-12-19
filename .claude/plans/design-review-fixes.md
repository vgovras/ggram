# Design review fixes

Source: `docs/design/ui-review/README.md`, which compares `build/shots` with the design renders in `docs/design/ui-review/design/`. This plan fixes the problems there that are bugs or CSS / widget deviations. Every value comes from the design tokens and the renders. No new hex in feature CSS; the colours are the `base.css` variables.

## Decisions

- **Out of this plan:** Settings and Contacts in the large right pane, and the "Оберіть контакт" empty state. In the collapsed layout one widget can't live in both the sidebar overlay and the content pane, so that is a separate plan with its own narrow-window design.
- **Already right in the code, only the bench lacks data:**
  - list previews: `MessageBody::snippet` already gives "Photo, caption";
  - the Settings name and phone: `profile.rs` fills them from the own user.
  - Only the bench data changes for them (below).
- **The voice dots** come from all-zero synthetic samples drawn as 2 px bars with 1 px gaps. The drawing gets the design's bars, and the bench gets a real waveform.
- **Bench data and shots:** the synthetic data gets captions on some photos, a voice waveform and an own user, so `make shots` shows what real data shows. Shots of the profile panel and the screens listed in README §14 stay out (tooling, not looks).
- The smoothness rules hold: no animations, no new per-row widgets except where named below, layout p95 within AGENTS.md's numbers.

## Changes

1. **Narrow window, list on blue** (`features/sidebar/sidebar.css`, `app/mod.rs` if the overlay needs a class): the collapsed sidebar overlay gets `background-color: var(--sidebar-bg)`.
2. **Narrow chat header frame** (`components/chat_header.rs` / `.css`): the avatar + title button in the header is `flat`: no frame, no background until hover.
3. **Day chip over the media and the header** (`features/chat/history/history.css`, `history/mod.rs`): the sticky day chip lives in the overlay's top inset. Without a pinned card it sits 8 px below the header, with one 72 px (as now), and never above the first row's content. Check the case where `.pinned-shown` is missing on a narrow window. The chip gets `--shadow-card`, like the design's `.tg-date`.
4. **Folder tabs cut off** (`features/sidebar/folders/mod.rs`, `folders.css`): the tabs sit in a horizontal `gtk::ScrolledWindow` (`hscrollbar-policy: external`, wheel scrolls it), with a 24 px fade on the right in `--sidebar-bg` (a CSS gradient on an overlay child, shown only while more tabs remain). The picked tab scrolls into view. Remove the grey shadow strip.
5. **Search filters cut to one letter** (`features/sidebar/global_search/mod.rs`, a new `global_search.css` joined in `main.rs`):
   - The `adw::ToggleGroup` gives way to a horizontal scrolled row of pill `gtk::ToggleButton`s grouped with `set_group`, full labels, 6 px gap.
   - The active pill uses `--accent-bg` / `--accent-on`, the others `--hover` / `--fg`, radius full, 32 px tall.
   - Above the results goes the section heading "Messages · N" / "Chats · N" (`caption-heading`, `--fg-dim`); a new gettext string, added to `po/uk.po`.
6. **Spinners on empty pages** (`features/sidebar/global_search/mod.rs`, `features/contacts/mod.rs`, `components/chat_tile.css`): the `adw::Spinner` overlay gives way to 6 static skeleton rows: a 48 px `--hover` circle and two rounded bars, 150 and 210 px wide, as in `design/StateLoading.png`. They are built once with `gtk::Box`es, CSS class `skeleton-row`, and have no animation.
7. **Contacts list** (`features/contacts/mod.rs`, `contacts.css`):
   - A "Sorted by Name" heading (`caption-heading`, dim) between the actions and the contacts.
   - The row subtitle is the user's status from `chat_header`'s status text: "online" in `--accent`, otherwise dim.
   - New strings go to `po/uk.po`.
8. **Calls placeholder** (`features/sidebar/mod.rs`, `sidebar.css`): the `StatusPage` icon is 48 px in `--accent` on a 112 px `--accent-tint` circle (CSS on `.status-icon-circle`). The description reads "Calls aren't supported yet" (translated).
9. **Voice waveform** (`components/message_bubble/bubble_media.rs`): bars are 3 px wide with a 2 px gap, rounded ends (`cr.arc` caps or `rounded_rectangle`) and a minimum of 4 px height. The duration label in an outgoing bubble uses `--accent-on` at 0.8 opacity, not `--fg-dim`. The bench's synthetic voice note (`bench/synthetic.rs` / `fixtures.rs`) gets a varied 100-sample waveform through `encode_waveform`.
10. **Reply quote** (`components/message_bubble/message_bubble.css`):
    - Incoming: `--accent-tint` background, a 3 px `--accent-bg` left border, the name in `--accent` bold.
    - Outgoing: as now (white tint), with the name bold.
    - Radius 6, padding 4/8.
    - A quote of a message without text shows "Message" instead of "…" (`components/message_bubble/mod.rs`, where the quote text is set).
11. **Photo with caption edge to edge** (`message_bubble.css`, `bubble_media.rs` if margins are set in code): in a bubble with media and a caption, the media has no side or top padding. Its top corners are 18 px, its bottom corners 0, and the caption keeps the 6/12 padding below it. Media-only bubbles keep the current rule.
12. **Avatars** (`data/base.css`): the `avatar.colorN` mapping gets a 135° gradient from the bg colour, lightened 12 % with `color-mix` toward white (toward black in `window.dark`), to the bg colour. Sender avatars in groups use the same `avatar` classes; check that they get a `colorN` class (they render without a background in `group.png`) in `components/message_bubble/mod.rs`.
13. **Group sender name** (`components/message_bubble/mod.rs`): the name shows over the first bubble of every incoming group in groups, text or media (it is cut off for text in `group.png`; check `refresh_grouping` flags against the label's visibility). The avatar-to-bubble gap is 6 px.
14. **Pinned card** (`features/chat/pinned/pinned.css`): the background is `color-mix(in srgb, var(--bubble-in) 94%, transparent)` with `--shadow-float`, so the text below no longer shows through.
15. **Jump button** (`features/chat/history/mod.rs`, `history.css`):
    - Drop `osd`; the button is a 40 px circle in `--bubble-in`, with the icon in `--fg` and `--shadow-float`.
    - The unseen badge stays `--accent-bg`.
    - Bottom margin so it never overlaps the last bubble's column: it sits in the 64 px kept free on the far side, otherwise above the composer.
16. **Line above the composer** (`features/chat/mod.rs`): the chat `adw::ToolbarView` gets `set_bottom_bar_style(adw::ToolbarStyle::Flat)` (or the composer CSS drops the separator if the line comes from there).
17. **Dark selected chat row** (`features/sidebar/chat_list/chat_list.css`): the selected row is `var(--selected)` (already in `base.css`: `#ffffff1f` dark, `#0000001a` light; no new hex), radius 6 (the design's row radius), in both themes.
18. **Hyphens in bubbles** (`components/message_bubble/mod.rs`): the message label's Pango attributes get `insert_hyphens = false` (`pango::AttrInt::new_insert_hyphens(false)`), so words break without "-".
19. **Header title cut on mid widths** (`components/chat_header.rs` / `.css`): the end buttons get 0 spacing and 34 px size, as in the design's `.ib`, so the title keeps more width.

AGENTS.md: add the skeleton rows, the pill filters, the folder tab scroller and the voice bar sizes to the layout table / smoothness notes where they describe those widgets.

## Acceptance criteria

- The collapsed sidebar overlay has an opaque `--sidebar-bg` background (CSS rule present in `sidebar.css`).
- The chat header's avatar + title button has the `flat` class and no frame.
- The sticky day chip has a top margin rule for both with and without `.pinned-shown`, and `--shadow-card`.
- Folder tabs sit in a horizontal `ScrolledWindow` with a right fade shown only when more tabs remain; the picked tab scrolls into view.
- Global search filters are pill toggle buttons in a horizontal scrolled row with full labels; no `adw::ToggleGroup` remains in `global_search/mod.rs`.
- Search results show a "Messages · N" / "Chats · N" heading; its msgids are in `po/uk.po`.
- `global_search` and `contacts` show static `skeleton-row` placeholders while loading; no `adw::Spinner` remains in either.
- Contacts show a "Sorted by Name" heading and each row's status, "online" in the accent colour.
- The Calls page shows a tinted 112 px circle with an accent icon and a translated description.
- `draw_waveform` draws 3 px rounded bars with 2 px gaps and a 4 px minimum height; the bench voice note has a non-zero waveform.
- An incoming reply quote has the `--accent-tint` background and `--accent-bg` border; a quote without text reads "Message".
- A media bubble with a caption has the media edge to edge at the top and sides, with 18 px top corners.
- `avatar.colorN` classes use a 135° gradient in `base.css`, light and dark; group sender avatars get a `colorN` class.
- The sender name shows over the first incoming bubble of each group in group chats, text bubbles included.
- The pinned card is ≥94 % opaque `--bubble-in` with `--shadow-float`.
- The jump button has no `osd` class, uses `--bubble-in` and `--shadow-float`, and does not overlap bubbles.
- The chat `ToolbarView` bottom bar is flat: no line above the composer.
- The selected chat row is visible in the dark theme (`--selected` background).
- Message labels don't insert hyphens when wrapping.
- The chat header's end buttons are 34 px with no spacing.
- The bench data has photo captions, a voice waveform and an own user.
- New strings are wrapped in `gettext` and translated in `po/uk.po`.
- `make fast-check` is clean.

## Parts

- [x] [1] Sidebar chrome: overlay background, folder tabs scroller, selected row, Calls placeholder
  - Changes 1, 4, 8, 17 of the plan.
  - Files: `features/sidebar/sidebar.css`, `app/mod.rs` (only if the overlay needs a class), `features/sidebar/folders/mod.rs` + `folders.css`, `features/sidebar/chat_list/chat_list.css`, `features/sidebar/mod.rs`.
  - The Calls description "Calls aren't supported yet" goes through `gettext`; add it to `po/uk.po` (`make pot`, `make po`).
  - Done when: the criteria for the overlay background, folder tabs, Calls page and selected row hold; `make fast-check` is clean.
- [x] [2] Search filters, skeleton rows and contacts list
  - Changes 5, 6, 7 of the plan.
  - Files: `features/sidebar/global_search/mod.rs`, new `global_search.css` joined in `main.rs` (one `include_str!` line, in cascade order; `contacts.css` is already joined), `features/contacts/mod.rs` + `contacts.css`, `components/chat_tile.css`.
  - New strings ("Messages · N", "Chats · N", "Sorted by Name") are wrapped in `gettext` and added to `po/uk.po` (`make pot`, `make po`).
  - Done when: the criteria for the pill filters, result headings, skeleton rows (no `adw::Spinner` in either module) and the contacts heading and status hold; `make fast-check` is clean.
- [x] [3] Chat header, day chip, pinned card, jump button, composer line
  - Changes 2, 3, 14, 15, 16, 19 of the plan.
  - Files: `components/chat_header.rs` + `.css`, `features/chat/history/history.css`, `features/chat/history/mod.rs`, `features/chat/pinned/pinned.css`, `features/chat/mod.rs`.
  - Done when: the criteria for the flat header button, 34 px end buttons, day chip margin and shadow, pinned card, jump button and flat bottom bar hold; `make fast-check` is clean.
- [x] [4] Message bubbles: waveform, quote, media caption, avatars, sender name, hyphens
  - Changes 9, 10, 11, 12, 13, 18 of the plan.
  - Files: `components/message_bubble/bubble_media.rs`, `mod.rs`, `message_bubble.css`, `data/base.css`, `bench/synthetic.rs` / `bench/fixtures.rs` (the varied 100-sample voice waveform through `encode_waveform`).
  - The quote placeholder "Message" goes through `gettext`; add it to `po/uk.po` (`make pot`, `make po`).
  - Done when: the criteria for the waveform, reply quote, edge-to-edge media, avatar gradient and `colorN` classes, sender name and hyphens hold; `make fast-check` is clean.
- [x] [5] Bench data and AGENTS.md
  - Files: `bench/synthetic.rs`, `bench/fixtures.rs` (captions on some photos, an own user), `AGENTS.md` (skeleton rows, pill filters, folder tab scroller, voice bar sizes in the layout table and smoothness notes).
  - Done when: the bench data has photo captions, a voice waveform and an own user; AGENTS.md describes the new widgets; `make fast-check` is clean.
