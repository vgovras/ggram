# Visual polish: what makes ggram look cheaper than Telegram's own apps

The user finds ggram less attractive than Telegram on iOS, Android, macOS and Unigram, although it matches `docs/design`. They asked for research, a comparison, a report, the fixes, and a before / after report, all done without them.

## Research (done by the coordinator)

- References are saved in `build/visual-polish/refs/`:
  - `ios-1…6`: telegram.org/tour/screenshots, CC0;
  - `android-1…8`: Google Play listing;
  - `mac-1…6`: Mac App Store listing;
  - `desktop.png`: tdesktop's README preview;
  - `unigram-light/dark`: `~/Documents/Code/Unigram/Screenshots`.
- Plain "before" shots are in `build/visual-polish/before/`.
- ggram matches the design render (`docs/design/ui-review/design/Main.png`), so the cheap look comes from design choices, not from bugs. Compared with every reference:
  1. **Avatars without photos are washed out.** Pastel fills with coloured letters, only 4 hues (`base.css` `avatar.colorN`). All Telegram apps use 7 saturated top-to-bottom gradients with white initials. Most real contacts and every bench chat show these, so it is the biggest single factor.
  2. **Grey on grey.** The rail, the chat list (`--sidebar-bg` `#ebebed`) and the selected row (`--selected`, 10 % black) are all grey, so the left half looks dull and murky. Every reference has a white list. Telegram Desktop, macOS and iPad fill the open chat with the accent and white text.
  3. **The wallpaper looks like clip-art.** Nine large (about 24 px) outline icons sit sparsely on a 240 px tile over an almost flat, pale two-tone gradient. Telegram's pattern is a dense, fine texture over a richer gradient, and white bubbles stand out against it.
  4. **Heavy type.** Names, headings, sender names, day chips and the rail caption are 700 bold. Telegram uses semibold (iOS, macOS) or medium (Android), which looks lighter and more refined.
  5. **Bench data is monotonous.** The last synthetic message of every chat is media (`id % MEDIA_EVERY == 0`, and id 200 is a multiple of 4), so every list preview reads "Photo". This affects only the screenshots and README, not the app.
- Kept as they are: bubbles (radius, gradient outgoing, card shadow), the floating glass composer and pinned card, header layout, folder tabs. These are already on par with Unigram and macOS.
  - The opaque header stays, per AGENTS.md (smoothness rules).

## Decision

1. Avatars, in `data/base.css`:
   - Replace the eight `--avatar-{blue,green,orange,purple}-{bg,fg}` tokens, light and dark, with gradient stops on `:root, window` only. Telegram uses the same gradients in dark.
     - `--avatar-red-top: #ff885e; --avatar-red-bottom: #ff516a;`
     - orange `#ffcd6a` / `#ffa85c`
     - violet `#82b1ff` / `#665fff`
     - green `#a0de7e` / `#54cb68`
     - cyan `#53edd6` / `#28c9b7`
     - blue `#72d5fd` / `#2a9ef1`
     - pink `#e0a2f3` / `#d669ed`
     - `--avatar-fg: #ffffff`
   - Replace the avatar rules, including the `--avatar-lift` ones:
     - libadwaita's `avatar.colorN` maps to the seven hues by `(N - 1) % 7`: color1 and color8 red, color2 and color9 orange, color3 and color10 violet, color4 and color11 green, color5 and color12 cyan, color6 and color13 blue, color7 and color14 pink;
     - each pair gets `background-image: linear-gradient(180deg, var(--avatar-<hue>-top), var(--avatar-<hue>-bottom))`;
     - one rule for all fourteen gets `color: var(--avatar-fg)`.
   - The comment above them says seven Telegram-like gradients with white initials.
2. Chat list:
   - `data/base.css`: light `--sidebar-bg: #ffffff`. Dark stays `#2e2e32`.
   - `src/features/sidebar/chat_list/chat_list.css`, the selected row (all three selectors that exist now): `background-color: var(--accent-bg)`.
     - Its comment says why: Telegram's desktop apps mark the open chat with the accent.
     - New `.chat-list > row:selected label, .chat-list > row:selected image { color: var(--accent-on); }`.
     - New `.chat-list > row:selected .unread-badge { background-color: var(--accent-on); color: var(--accent-bg); }`.
     - New `.chat-list > row:selected .unread-badge.muted { background-color: color-mix(in srgb, var(--accent-on) 30%, transparent); color: var(--accent-on); }`.
     - The "15 px bold names" comment says semibold.
   - `src/components/chat_tile.css`: the online dot's ring on a selected row (both selected selectors) is `var(--accent-bg)`.
   - `src/features/settings/settings.css`: `button.wallpaper-tile.none` uses `var(--chat-bg)` (the colour a chat really gets without wallpaper). Otherwise it turns white on white.
3. Wallpaper:
   - `data/pattern.svg` and `data/pattern-dark.svg`: `width="160" height="160"`, viewBox unchanged. GTK rasterises the tile at two thirds of its size, so the doodles get finer and denser and stay crisp.
   - `src/features/chat/history/history.css` `.chat-wallpaper`, light and dark (the dark rule keeps `pattern-dark.svg`), get three layers:
     - the pattern;
     - `radial-gradient(circle farthest-corner at right top, color-mix(in srgb, var(--accent-2) 20%, transparent), transparent)`;
     - `linear-gradient(160deg, color-mix(in srgb, var(--wp1), var(--accent-bg) 14%), var(--wp2))`.
   - The comment says the accent-tinted layers give the gradient depth in every accent theme.
4. Type, weight 600 instead of 700 / `bold`:
   - `data/base.css`: `.heading, headerbar .title`;
   - `history.css`: `.message-author` and `.day-separator`;
   - `message_bubble.css`: `.reply-author`;
   - `sidebar.css`: `.rail-item:checked .rail-caption`.
5. Bench, in `src/bench/run.rs`: media goes on `id % MEDIA_EVERY == 1`. The share stays 25 %, and the last message of every chat (id `MESSAGE_COUNT`) becomes text, so list previews vary.
6. `AGENTS.md`, Design system: one bullet on where ggram departs from `docs/design` on purpose, so later reviews keep it:
   - the seven avatar gradients with white initials;
   - the white light chat list with the open chat in the accent;
   - the 160 px wallpaper tile over an accent-tinted gradient;
   - semibold names and headings.
7. Report, written by the coordinator at the review:
   - `build/visual-polish/report.md` holds the references, before / after pairs (light, dark, group, narrow) and the five causes with their fixes;
   - plus one comparison sheet, `build/visual-polish/comparison.png`, with references and ggram side by side.
   - It stays in `build/` because the Google Play and App Store images are not free to publish.

## Acceptance criteria

- `base.css` has the seven `--avatar-<hue>-top/bottom` pairs and `--avatar-fg`.
  - Each `avatar.color1`…`color14` gets the gradient of hue `(N - 1) % 7` and white initials.
  - No `--avatar-lift` and no old `--avatar-*-bg/fg` token is left.
- Light `--sidebar-bg` is `#ffffff`.
- The selected chat row is filled with `--accent-bg`, with white labels and icons, an inverted unread badge, a translucent white muted badge and an accent online-dot ring.
- `.wallpaper-tile.none` uses `--chat-bg`.
- Both pattern SVGs are 160 × 160 with a 240 viewBox.
- `.chat-wallpaper` has the three layers above in light and dark.
- The listed rules use `font-weight: 600`.
- In the bench, media sits on `id % MEDIA_EVERY == 1`, and the chat list shots show varied text previews.
- `AGENTS.md` has the design-departure bullet.
- Feature CSS has no new hex values (the new hex values live only in `base.css`).
- `make fmt && make fast-check` is clean, and `make shots` succeeds.
- The coordinator delivers `build/visual-polish/report.md` and `comparison.png`, with before / after shots, and sends the key before / after screenshot.
- Nothing is committed.

## Parts

- [x] [1] Avatars and chat list colours
  - `data/base.css`: replace the eight `--avatar-*-bg/fg` tokens and the `--avatar-lift` rules with the seven `--avatar-<hue>-top/bottom` pairs, `--avatar-fg` and the fourteen `avatar.colorN` rules (Decision 1); light `--sidebar-bg: #ffffff` (Decision 2).
  - `src/features/sidebar/chat_list/chat_list.css`: selected row filled with `--accent-bg`, white labels and icons, inverted unread badge, translucent muted badge (Decision 2).
  - `src/components/chat_tile.css`: online dot ring on a selected row is `var(--accent-bg)`.
  - `src/features/settings/settings.css`: `button.wallpaper-tile.none` uses `var(--chat-bg)`.
  - Done when `make fmt && make fast-check` is clean and no `--avatar-lift` or old `--avatar-*-bg/fg` token is left.
- [x] [2] Wallpaper and semibold type
  - `data/pattern.svg`, `data/pattern-dark.svg`: `width="160" height="160"`, viewBox unchanged.
  - `src/features/chat/history/history.css`: `.chat-wallpaper` light and dark get the three layers; `.message-author` and `.day-separator` use `font-weight: 600`.
  - `data/base.css`: `.heading, headerbar .title` use 600; `src/components/message_bubble/message_bubble.css`: `.reply-author` 600; `src/features/sidebar/sidebar.css`: `.rail-item:checked .rail-caption` 600; update the "bold" comment in `chat_list.css` to semibold.
  - Done when `make fmt && make fast-check` is clean and `make shots` succeeds.
- [x] [3] Bench data and AGENTS.md
  - `src/bench/run.rs`: media goes on `id % MEDIA_EVERY == 1`, so the last message of every chat is text.
  - `AGENTS.md`, Design system: one bullet on the deliberate departures from `docs/design` (Decision 6).
  - Done when `make fmt && make fast-check` is clean and `make shots` shows varied text previews in the chat list.
