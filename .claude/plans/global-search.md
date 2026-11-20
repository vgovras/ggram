# Global search in the chat list

## TDLib calls (tdlib-rs 1.4, `functions::`, each `-> Result<_, Error>`)

| Call | Signature | Use |
|---|---|---|
| `search_chats` | `(query: String, limit: i32, client_id)` → `Chats` | Local match in already known chats (also catches chats outside the loaded page) |
| `search_chats_on_server` | `(query, limit, client_id)` → `Chats` | Own chats not yet loaded |
| `search_public_chats` | `(query, client_id)` → `Chats` | Public channels, groups, users by @username |
| `search_contacts` | `(query, limit, client_id)` → `Users` | Contacts; chat via `create_private_chat(user_id, force: false, client_id)` → `Chat` on click |
| `join_chat` | `(chat_id, client_id)` → `()` | Join button |

`Chats.chat_ids: Vec<i64>`. TDLib sends `updateNewChat` for every chat it returns, so `Store.chats` is filled before the answer arrives; the answer only carries ids. A result missing from `Store` is skipped (cannot happen unless the update loses the race: `get_chat` fallback is not needed because the receive thread resolves futures after updates are applied — verify in `td.rs`/`app.rs` while coding).

## UI decision

A virtualised `TypedListView` cannot share a container with a second list. Choice: **the content `Overlay` becomes a `gtk::Stack` with two pages**: `chats` (the existing `ScrolledWindow` + `ListView`, never reparented) and `results` (a new `ScrolledWindow` + `gtk::ListBox`, `navigation-sidebar`). Non-empty query → `results` page, empty query or Escape → `chats`. Reasons: (1) the chat list keeps its parent (smoothness rule: never reparent); (2) a `ListBox` of ≤ 100 rows needs no virtualisation and supports section headers (`set_header_func`) and keyboard navigation for free; (3) the local `TypedListView` filter stays in place but is no longer shown, so it is dropped (`add_filter` and `query: Rc<RefCell<String>>` removed; local matching moves into the results page).
The stack uses `transition_type: None` (no crossfade: opacity animations on large widgets are forbidden). `stack.visible_child_name` goes after `add_named` children (AGENTS.md rule).

Rows: `adw::Avatar` (`avatars::bind`, no change to `avatars.rs`), title, one dim subtitle line (`td::snippet`): `@username`, `1.2K subscribers` / `34 members`, or "Contact". Click (`row-activated`) → `ChatListOutput::Open(chat_id)`; for a contact without a chat → `create_private_chat` first, then Open.

## Flow

New input `ChatListMsg::Search(text)` (existing) now:
1. stores the trimmed text, bumps `search_id: u64`;
2. empty → show `chats` page, clear results, return;
3. non-empty → show `results`, fill section **Chats** instantly with local matches (title contains, case-insensitive, from `Store.chats` of the shown list; max 50), restart a 300 ms debounce (`glib::timeout_add_local_once`, previous `SourceId` removed).

Debounce fires → `ChatListMsg::RunSearch(id)` (ignored when `id != search_id`) → one `oneshot_command` running the four calls with `futures::join!` (no new crate if `futures` is already a dependency; otherwise `tokio::join!`/sequential — check Cargo.toml) → `ChatListMsg::SearchDone { id, own: Vec<i64>, public: Vec<i64>, contacts: Vec<i64> }`; stale id ignored. Errors of a single call are dropped silently (partial results beat a toast on every keystroke); all four failed → one toast.

Sections after `SearchDone`:
- **Chats** = local matches ∪ `search_chats` ∪ `search_chats_on_server` (dedup by id, local order first).
- **Global Search** = `search_public_chats` ∪ contacts, minus ids already in Chats; capped at 100 rows total.
Section headers via `ListBox::set_header_func` on a per-row `section` stored in the row (no GObject subclass: rows are `gtk::ListBoxRow` with `set_widget_name`/a `Vec<Section>` indexed by `row.index()`).
Empty result for both sections → existing `adw::StatusPage` ("No Results Found"), spinner while the request is in flight and Chats section is empty.

Subtitle data: for server results use `Store` (member counts from `supergroup_members`, `chat_subtitle` helper in `td.rs` — reuse); username: `chat.usernames` is not in `Chat`, so fetch lazily: `get_supergroup(id)`/`get_user(id)` already cached by TDLib through updates (`updateSupergroup` / `updateUser` reach `Store`). Add `Store.usernames: HashMap<i64, String>` filled from `updateUser` / `updateSupergroup` (`usernames.active_usernames[0]`) — small `td.rs` addition. Missing → subtitle falls back to member count.

## Keyboard

`gtk::ListBox` handles Up/Down and Enter (`row-activated`) when focused. Add in the `SearchEntry`: `connect_activate` → activate the first row; `connect_stop_search`/Escape keeps the existing path (closing the bar clears the query → back to chats). Down arrow in the entry (`EventControllerKey`, bubble phase) moves focus to the first row. No app accel is added.

## Join button (chat_view.rs, minimal separate block)

When the open chat is a channel/group and `Store::member_status` is `Left` (or not a member, `Banned` excluded) the composer is replaced by an `adw` flat/suggested `gtk::Button` "Join Channel" / "Join Group" (`ChatType::Supergroup(is_channel)`; basic groups cannot be joined). Click → `join_chat`; on success TDLib sends `updateSupergroup` with the new status, `ChatViewMsg::ChatChanged` re-evaluates, the composer returns. Error → toast. Implementation: one `#[watch] set_visible` on the composer box and a sibling button box in the same `gtk::Box`; one new `Store::can_join(chat) -> Option<bool /*is_channel*/>` in `td.rs` next to `can_pin`.

## Files

- `src/chat_list.rs`: `Stack`, results `ListBox`, `search_id`, debounce source, messages `RunSearch`/`SearchDone`/`SearchOpened`, remove old filter.
- `src/td.rs`: `usernames` map, `can_join`, result subtitle helper.
- `src/chat_view.rs`: join block only (coordinate with media session; separate hunk).
- `data/style.css`: nothing expected.
- `src/app.rs`: nothing (`ChatListOutput::Open` reused). Unchanged: `avatars.rs`, `message_row.rs`, `bench.rs`.

## Edge cases

- Query changes while a request is in flight → stale `SearchDone` ignored by id.
- Chat list `Clear` (logout) → clear results, `search_id += 1`.
- A found chat not in the chat list (public channel): opening it works via `ChatListOutput::Open`; `Show` already tolerates rows absent from the list. Selection in the chats page is left untouched.
- Query starting with `@` is sent as is; TDLib handles it.
- Archived view: local section searches both lists' known chats; no special handling.
- Rows hold `Option<File>` photos; `avatars::bind` is lazy so ≤ 100 rows are cheap. Result rows are rebuilt on each `SearchDone` (`remove_all` + append), not per update.
- Contact without a chat: spinner-free `create_private_chat`; error → toast.
- Bench: `make bench` must not regress (the chats page is unchanged; the `Stack` adds one parent only).

## Open questions

1. Local "Chats" matching: only title (default) · B) also username/last message
2. Max rows per section? A) 50 chats / 50 global (default) · B) 100 / 100
3. Opening a public chat found via global search: A) open as is, show Join button (default) · B) also add to the list via `add_recent_found_chat`
4. Contacts without a private chat: A) `create_private_chat` on click (default) · B) hide them
