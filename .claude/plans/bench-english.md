# Bench screenshots in English

The shots (`make shots` → `build/shots`, and the README's `docs/screenshots/`) show Russian chat data and, by default, the Ukrainian interface. The user wants all of it in English.

Where the text comes from (checked with a Cyrillic grep over `src`, `scripts` and `data`):
- `src/bench/run.rs`: Russian names, group titles and messages (`FIRST_NAMES`, `LAST_NAMES`, `GROUP_TITLES`, `SHORT_TEXTS`, `MEDIUM_TEXTS`, `PARAGRAPHS`), the `Подробнее:` link line in `long_post`, and the group "Rust Moscow".
- `src/bench/shots.rs`:
  - the composer text `Привіт! Глянь, що вийшло з GTK 4` and the search query `Оля`;
  - the rail tooltips `Контакти`, `Дзвінки`, `Налашт.`, `Чати`. Under the English interface they match nothing, so Contacts and Settings are never shot.
- The interface language: `Preferences::default()` is Ukrainian, and the bench's fresh data dir has no `preferences.ini`.
- `src/libs/format.rs` (a doc comment) and `src/modules/preferences.rs` (the "Українська" label) are not bench data and stay. `po/uk.po` stays.

## Decision

- **`src/bench/run.rs`:**
  - Every Cyrillic string becomes English. The Latin entries (Olivia, Liam, Sophie, Schneider, O'Brien, GNOME Devs, the English messages) stay.
  - Names:
    - first names: Анна → Emma, Дмитрий → Daniel, Сергей → James, Екатерина → Charlotte, Мария → Mia, Алексей → Noah, Владимир → Lucas;
    - last names: Иванова → Johnson, Петров → Miller, Кузнецов → Walker, Смирнова → Taylor, Волков → Bennett.
  - Groups: "Dev Team 🚀", "Family", "GNOME Devs", "Hiking & Travel ⛰️", "Book Club", "Rust Meetup".
  - Messages: translated into natural English with the same meaning, the same emoji, and about the same length (±15 %), so `make bench` lays out comparable text.
    - The paragraph about Cyrillic shaping says "shaping text and colour glyphs" instead.
  - `long_post`: `Подробнее: {LINK}` → `More: {LINK}`.
- **`src/bench/shots.rs`:**
  - `Step::Type("Hey! Look what I built with GTK 4")`;
  - `Step::Search("Olivia")`;
  - `Step::Page("Contacts" | "Calls" | "Settings" | "Chats")`, the English tooltips, like the existing `Step::Click("Chat Info")`.
- **`scripts/bench.sh`:** before starting ggram, write `[appearance]` `language=en` into `$XDG_DATA_HOME/ggram/preferences.ini`. The bench's data dir is a fresh temp dir, so the user's own preferences are untouched, and the bench and shots always run in English.
- **`CLAUDE.md`:** the `make bench` / `make shots` rows say the bench runs with the English interface and English synthetic data.
- **After the review,** the coordinator runs `make shots` and checks the shots for Cyrillic and private data. It then copies the same 12 shots over `docs/screenshots/`, with the names `README.md` already uses.
  - The historical design review shots in `docs/design/` stay as they are.

## Acceptance criteria

- `grep -P '[\x{0400}-\x{04FF}]' src/bench scripts/bench.sh` finds nothing.
- The names, group titles and the `More:` line in `src/bench/run.rs` are the ones listed above. "Rust Moscow" is gone. The translated messages keep their emoji and about the same length.
- `src/bench/shots.rs` uses the English composer text, `Olivia` and the English rail tooltips. The `contacts`, `calls`, `settings` and `settings-narrow` shots show those pages.
- `scripts/bench.sh` writes `language=en` into the bench's own data dir before starting ggram. `src/modules/preferences.rs`, `src/libs/format.rs` and `po/uk.po` are unchanged.
- The `CLAUDE.md` bench/shots rows mention the English interface and data.
- `make fmt && make fast-check` is clean, and nothing is committed.
- After `make shots`, no shot shows Cyrillic text. `docs/screenshots/` holds the refreshed 12 shots, and `README.md` links resolve.

## Parts

- [x] [1] English bench data, interface and docs
  - `src/bench/run.rs`: translate every Cyrillic string (names, group titles, messages, `More: {LINK}`) as in Decision; "Rust Moscow" becomes "Rust Meetup".
  - `src/bench/shots.rs`: English composer text, search `Olivia`, rail tooltips `Contacts`, `Calls`, `Settings`, `Chats`.
  - `scripts/bench.sh`: write `[appearance]` `language=en` into `$XDG_DATA_HOME/ggram/preferences.ini` before starting ggram.
  - `CLAUDE.md`: the `make bench` / `make shots` rows mention the English interface and data.
  - Done when the Cyrillic grep over `src/bench` and `scripts/bench.sh` finds nothing and `make fmt && make fast-check` is clean.
