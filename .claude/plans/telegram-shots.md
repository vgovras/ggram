# Screenshots as polished as official Telegram's

The user wants three things:
- refreshed screenshots;
- an updated README;
- everything committed and pushed.

The shots should look like official Telegram's promo pictures: real-looking pictures, photo avatars, stickers.

Today `make shots` (`build/shots/chat.png`) looks synthetic:
- **Pictures.** Photos, the video thumbnail, the pinned thumbnail and the list thumbnails are noisy rainbow gradients (`write_picture` in `src/bench/run.rs`).
- **Avatars.** Every avatar is initials (`profile_photo: None`, `photo: None`).
- **Titles.** Group titles carry the chat index: "Family 3", "Hiking & Travel ⛰️ 81", "GNOME Devs 96".
- **Times.** Every chat shows the same time ("22:23"). `history` clamps every chat's newest message to `now`.
- **Unread badges** read 84, 168, 288 (`index * 3`).
- **Hero conversation.** The visible end of the first chat is a long post that repeats a paragraph (`long_post` picks with repetition), a short "I'm already here" and a reply.
- **Sticker.** It is a gradient square.

Everything stays synthetic. No real photos, logos or account data, and no new dependencies.

## Decision

### 1. Drawn pictures: `src/bench/art.rs` (new, bench feature only)

GTK's own renderer draws the art. Rendering runs on the main thread: `fill_store` → `history` → `media_content` → `media_files()`, and `history_page` is also called on the main thread (`source.rs`).

**Drawing**
- Build a `gtk::Snapshot` from:
  - `append_linear_gradient` for skies and water;
  - `gsk::PathBuilder` + `append_fill` for mountains, hills, buildings, trees and waves;
  - `push_rounded_clip` where a shape needs it;
  - `append_layout` for emoji.
- Turn it into a node with `to_node`.
- Render it with `gsk::CairoRenderer`: `realize_for_display(&gdk::Display::default())`, then `render_texture(node, Some(&viewport))`, then `unrealize`.

**Saving**
- Download the texture with `gdk::TextureDownloader` in `MemoryFormat::R8g8b8a8`.
- Wrap the bytes with `gdk_pixbuf::Pixbuf::from_bytes`.
- Save with `savev`:
  - JPEG for photos, thumbnails and avatars, so a decode costs what a photo's does, as now;
  - PNG for the sticker, which keeps its alpha.

**Emoji**
- Build a `pango::Layout` from any widget's `create_pango_layout`.
- Use the font description `"Noto Color Emoji"` with an absolute size. The container has `Noto-COLRv1.ttf`, and the cairo renderer already draws colour emoji in the shots.

**Scenes.** Four flat illustrations in the style of a modern wallpaper: layered silhouettes, soft gradients, no outlines.

| Scene | Size | Content |
|---|---|---|
| `lake` | 1280×960 | Sunrise over a mountain lake: warm sky, sun disc, three mountain layers, mirrored water, pine trees |
| `city` | 960×1280 (portrait) | Night skyline: dark-blue sky, moon, stars, buildings with lit windows |
| `beach` | 1280×960 | Sunset sea: horizon, sun, waves, sand, a palm silhouette |
| `forest` | 1280×960 | Green hills with a winding path, morning mist |

- Each scene also gets its minithumbnail: the same node rendered at 40×30 (30×40 for `city`), JPEG, base64. This replaces `mini_landscape` and `mini_portrait`.
- The video thumbnail (320×180) is `beach`.

**Avatars.** 160×160 JPEG: a diagonal gradient from the design's avatar gradient pairs (`data/base.css`) with one emoji centred at about 60 % of the size.
- Groups: ⛰️ hike, 🚀 dev team, 🏡 family, 🦀 Rust meetup, 📚 book club, 🎸 band, 📷 photo walks, ☕ coffee.
- People: animals and objects people use as avatars (🦊 🐼 🐨 🦁 🐙 🌻 🎧 🌊 …).
- No logos: no GNOME foot, no Telegram plane.

**Sticker.** 512×512 PNG with transparency: one large emoji (🥳) with a white outline. The outline is a white `push_shadow` of a few px at zero offset, like Telegram's die-cut stickers.

**Code shape**
- `art.rs` exposes `paint_scene(Scene, width, height) -> gsk::RenderNode`, `write_jpeg`, `write_png` and an `avatar(emoji, gradient)` helper. Everything is `#[cfg(feature = "bench")]` through `mod art` in `bench/mod.rs`; relm4's re-exported `gtk` / `gdk_pixbuf` are used, no new crates.
- The scene shapes are data: tables of points and colours per layer, not one long function.
- `write_picture` and its noise go away. `time_decode` keeps timing the `lake` photo.

### 2. Bench data: `src/bench/run.rs`, `src/bench/fixtures.rs`

**`MediaFiles`**
- Holds the scene paths with their minithumbnails (`scenes: Vec<SceneFile { path, width, height, mini }>`), the video thumbnail, the sticker and the avatar files.
- `media_content` picks the scene by message id (`id % scenes.len()`), so shared media and the gallery show varied pictures. The portrait kind stays `city`.

**Avatars**
- `Chat.photo` (`ChatPhotoInfo` with `small` and `big` as `local_file`) for:
  - every group;
  - about half of the private chats, every second index, so initials still show the design's gradient avatars.
- The private chat's `User.profile_photo` (`ProfilePhoto`) points to the same file id, so the header, profile panel and contacts show the same picture.
- Group members `201..207` get photos except one.
- The own user gets a photo too.
- Avatar file ids sit in their own range, clear of `chat_id.abs() * 1000 + id`, e.g. `900_000_000 + id` (fits `i32`).

**Titles**
- Groups get a longer `GROUP_TITLES` table (at least 8, each with its emoji avatar above) and no index suffix.
- Chat index 3, the first group and the `group` shot, is "Weekend Hike ⛰️".
- `NUMERIC_TITLE_INDEX` stays "2402"; the bench tests it.

**Own user.** It becomes a plausible name instead of "Viktor Bench", e.g. "Alex Carter". The phone stays the fake `380501234567`.

**Times**
- `history(chat_id)` ends each chat at `now - age(index)`. `age` grows with the index:

  | Indexes | Age |
  |---|---|
  | First | minutes |
  | Next | hours |
  | From about index 10 | yesterday |
  | Then | weekdays |
  | Tail | older dates |

- The list order stays by index, pinned first. Messages still spread back three days from that end.

**Unread counts.** Small values from a table (1, 2, 3, 5, 12, …) on the same `index % 4 == 0` chats, so the unread jump scenarios stay.

**`long_post`.** Picks its paragraphs without repetition.

**Showcase conversations.** These are the newest messages of two chats, a `const` script of (sender, content, text) rows. Older history stays generated, so the bench load above the viewport is unchanged.
- **Chat 1** (private, pinned, the hero and `chat` shot), oldest to newest:
  1. in: "Morning! Back from the Carpathians 🏔️"
  2. in: `lake` photo with the caption "Sunrise at the lake, 5 am. Worth every step 😍", reactions 😍 4 (chosen) and 🔥 2
  3. out: "Wow, this looks unreal 😮 Which trail did you take?"
  4. in: "From Zaroslyak up to Hoverla, about four hours"
  5. in: voice note 0:12
  6. out: a reply to 2, "Saving this for our next trip! Send me the route 🗺️", read
  7. in: the 🥳 sticker
- **Group, index 3** ("Weekend Hike ⛰️", the `group` shot). Members from `GROUP_MEMBER_IDS`, at least three different senders with photo avatars:
  1. "Who's in for Saturday? Forecast says sunny ☀️"
  2. "Me! 🙋 Taking the new tent"
  3. `forest` photo with the caption "The view from the ridge last time", reaction ❤️ 5
  4. out: "Count me in, I'll bring coffee for everyone ☕"
  5. a document card "hoverla-route.gpx"
  6. a reply to 4: "You're the best 🙌", reactions 🔥 3 and 👍 2
- The chat list previews of both chats come from their last showcase message.
- The pinned message of chat 1 (`pinned_messages`) stays a captioned photo with a short caption: "Saturday: meet at 7:00 at the station 🚉".

**Fixtures.** `fixtures.rs` stays as it is unless a builder needs a photo argument.

### 3. Shots script: `src/bench/shots.rs`

- No new steps.
- Check that `chat`, `group`, `chat-dark-incoming`, `narrow`, `narrow-list`, `settings` and `contacts` show the showcase and the avatars.

### 4. README.md and AGENTS.md

**README**
- Fix the stale line "Adaptive layout down to 360 × 294: the icon rail turns into a bottom bar". The rail is gone. New text: "Adaptive layout down to 360 × 294 with a floating tab bar".
- Add to Features: "Floating glass chat header, Telegram-style bubble tails, photo thumbnails in the chat list".
- Update the alt texts to the new content: the hike conversation with a photo, a voice note and a sticker; the group with photo avatars.
- Keep the note that every screenshot is synthetic data from `make shots`.

**AGENTS.md**
- In the `src/bench/` row, add `art.rs` (drawn scenes, emoji avatars, the sticker).
- Change the convention line "the bench's voice note carries a varied 100-sample waveform, photos with captions and an own user…" to mention the drawn pictures, photo avatars and the two showcase conversations.

### 5. Coordinator after the review

1. Run `make shots` and look at every copied shot: no Cyrillic, no real data, pictures and avatars drawn.
2. Copy over `docs/screenshots/` with the names `README.md` uses:

   | docs/screenshots | build/shots |
   |---|---|
   | chat-light.png | chat.png |
   | chat-dark.png | chat-dark-incoming.png |
   | group.png | group.png |
   | settings.png | settings.png |
   | message-menu.png | menu-popover.png |
   | login-qr.png | login-qr.png |
   | login-phone-dark.png | login-phone-dark.png |
   | login-code.png | login-code.png |
   | mobile-login.png | login-qr-narrow.png |
   | mobile-chats.png | narrow-list.png |
   | mobile-chat.png | narrow.png |
   | mobile-settings.png | settings-narrow.png |

3. Commit everything pending: rounds 2 and 3 of the redesign, the tail icons, `.claude/plans/*.md`, this work and the screenshots.
   - Never commit `build/`, `.claude/worktrees/`, `.env` or other secrets.
   - The message ends with the Co-Authored-By line.
4. Then `git push`.

## Files

```
src/bench/
├── art.rs        new: scenes, avatars, sticker drawn with GSK, saved as JPEG / PNG
├── mod.rs        mod art
├── run.rs        MediaFiles from art, avatars on chats and users, titles, times, unread counts,
│                 showcase conversations, long_post without repeats
└── fixtures.rs   only if a builder needs a photo
README.md          features, stale rail line, alt texts
AGENTS.md          bench row and the bench data convention
docs/screenshots/  the 12 refreshed shots (coordinator)
```

## Acceptance criteria

- **Checks.** `make fmt && make fast-check` exit 0.
- **Bench** (run by the coordinating session only, per AGENTS.md). `make bench` stays within noise of the round 3 table in `build/visual-polish/report.md`. No scenario's p95 grows by more than 15 % or 2 ms, whichever is larger. The data change keeps the history's media share and the generated history above the showcase.
- **Pictures in the shots.** `chat.png`, `group.png`, `chat-dark-incoming.png`, `narrow.png` and `narrow-list.png` show:
  - drawn scenes in the photos, the pinned thumbnail and the list thumbnails, with no rainbow noise anywhere;
  - photo avatars on groups, on about half of the people and on group senders, with initials on the rest;
  - the 🥳 sticker with a white outline on a transparent background.
- **Content in the shots.**
  - Chat titles have no index suffix except "2402".
  - The visible chat rows show different times: minutes, hours, "Yesterday", weekdays.
  - Unread badges are small numbers.
  - The `chat` shot ends with the hike conversation (photo with reactions, voice note, reply, sticker).
  - The `group` shot shows the "Weekend Hike ⛰️" conversation with three senders, their avatars, the forest photo and the document card.
- **No sensitive content.** No Cyrillic, no real names or numbers from the user's account, no logos or copyrighted pictures.
- **README.** The stale "icon rail" text is gone, the new features are listed, the 12 `docs/screenshots/*.png` are refreshed and every README image link resolves.
- **AGENTS.md** describes `art.rs` and the new bench data.
- **Git.** Everything is committed except `build/`, `.claude/worktrees/` and secrets, and pushed to `origin/main`.

## Parts

- [x] [1] Drawn art module
  - Files: `src/bench/art.rs` (new), `src/bench/mod.rs` (`mod art`).
  - Implement the scenes (`lake`, `city`, `beach`, `forest` as data tables), `paint_scene`, minithumbnails, emoji avatars, the sticker, `write_jpeg`, `write_png`, as in section 1 of the plan.
  - Done when `make fmt && make fast-check` exit 0 and the module compiles with the `bench` feature.
- [x] [2] Bench data from the art
  - Files: `src/bench/run.rs`, `src/bench/fixtures.rs` (only if a builder needs a photo argument).
  - `MediaFiles` from `art` (remove `write_picture`, noise, `mini_landscape`, `mini_portrait`), photo avatars on chats and users, titles without index suffix, own user name, times by `age(index)`, small unread counts, `long_post` without repeats, the two showcase conversations and the pinned caption, as in section 2.
  - Done when `make fmt && make fast-check` exit 0 and the bench tests still compile.
- [x] [3] README and AGENTS.md
  - Files: `README.md`, `AGENTS.md`.
  - Fix the stale icon-rail line, add the new features, update alt texts, add `art.rs` to the `src/bench/` row and update the bench data convention line, as in section 4. Check `src/bench/shots.rs` needs no new steps (section 3).
  - Done when no "icon rail" text remains and `make fmt && make fast-check` exit 0.
- [x] [4] Sticker without the bubble's shadow
  - File: `src/components/message_bubble/message_bubble.css`.
  - Add `box-shadow: none;` to the "Stickers have no bubble." rule (`.bubble.sticker`, `.bubble.incoming.sticker`, `.bubble.outgoing.sticker`, `.bubble.sticker:hover`), as `.bubble.media-only` already has.
  - Why: the `--shadow-card` ring of `.bubble.incoming` still draws a rounded frame around the now transparent sticker (`build/shots/chat.png`, `chat-dark-incoming.png`, `narrow.png`).
  - Done when no frame shows around the 🥳 sticker in those shots.
- [x] [5] Crisp white outline on the sticker
  - File: `src/bench/art.rs`, `sticker()`.
  - Replace the four stacked blurred shadows (`[gsk::Shadow::new(white, 0.0, 0.0, 5.0); 4]`) with eight zero-blur shadows 6 px around the glyph: (6, 0), (-6, 0), (0, 6), (0, -6), (4.2, 4.2), (-4.2, 4.2), (4.2, -4.2), (-4.2, -4.2).
  - Fix the doc comment to match.
  - Why: the blurred glow is barely visible; the plan asks for a die-cut white outline.
- [x] [6] No blanket dead-code allow
  - File: `src/bench/art.rs`.
  - Delete `#![allow(dead_code)]`. If clippy (`--features bench`) then reports an unused item, delete that item.
- [x] [7] Bench data: named hike chat, distinct avatars, list times
  - File: `src/bench/run.rs`.
  - Replace the `-3` literal in `showcase` with a constant `HIKE_CHAT_ID: i64 = -3`, declared next to `PINNED_CHAT_ID`.
  - Distinct avatars: `person_avatar` gives group members their own slots, so one shot never shows the same emoji twice.
    - Today member 201 and chat 1 both get 🐼 (`group.png` shows both).
    - Members (`GROUP_MEMBER_IDS`) use the even slots: `(id - GROUP_MEMBER_IDS.start) * 2 % PERSON_AVATARS.len()`.
    - Private chats keep `id % PERSON_AVATARS.len()`. Only odd ids have photos, so they land on odd slots.
  - Newest message date: in `history`, a chat without a showcase gets its newest generated message dated exactly `end`.
    - Today the random walk stops anywhere up to `end - SHOWCASE_SPAN`. For example, Emma Miller (index 2) shows 40 min ago instead of 14.
  - `age_seconds`: the nine rows of a 900 px shot (indexes 1–9) must include yesterday and a weekday.

    | Indexes | Age |
    |---|---|
    | `..=3` | `index * 7 * MINUTE` |
    | `4..=6` | `(index - 2) * HOUR` |
    | `7..=8` | `DAY + (index - 7) * HOUR` |
    | `9..` | `(index - 7) * DAY` |

  - Done when `build/shots/chat.png` shows minute, hour, "Yesterday" and weekday times in the list, and no avatar emoji repeats in `group.png`.
- [x] [8] `long_post` keeps the bench's random stream
  - File: `src/bench/run.rs`, `long_post`.
  - Each of the `count` paragraphs still calls `dice.pick(&PARAGRAPHS)` once, exactly as before this plan. When the picked paragraph is already in `paragraphs`, take the next unused one cyclically (`count` ≤ 6 = `PARAGRAPHS.len()`, so one always exists).
  - Why, measured in this review:
    - The current version rolls the dice fewer times, so every later message in every chat changes, and the bench numbers moved: "Resize, collapsed, chat open" p95 20.5 → 24.9 ms and "Switch chat" 14.4 → 17.9 ms, the same in two runs.
    - With the old `long_post` the same tree measures 21.0 and 15.2 ms, the round 3 numbers. The art, avatars and showcase cost nothing measurable.
  - The coordinator reruns `make bench`. If the numbers are not back within the acceptance criterion, revert `long_post` to the original `dice.pick` per paragraph.
