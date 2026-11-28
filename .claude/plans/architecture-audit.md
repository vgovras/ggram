# ggram — architecture audit

State: branch `feature/media-search-visual`, commit `8dc05df`, 10 100 lines in `src/` (18 modules).
Method: module outlines, dependency graph, grep for repeated patterns, reading the hot spots. Claims below cite `file:line` at that commit.

## Final source tree

The target layout after the whole roadmap, with every decision of this audit applied: feature folders grouped under their parent component (target architecture), shared domain in `modules/`, technical code in `libs/`, provider decisions P1–P4. The current file each part comes from is in the right column.

```
ggram/
├── Cargo.toml                         feature "bench"
├── build.rs                           GResource; reruns only for the files it lists
├── data/
│   ├── ggram.gresource.xml            icons only (CSS stays out: build.rs reruns re-download TDLib)
│   ├── base.css                       app-wide tokens only                                 ← style.css (top)
│   ├── icons/ggram-verified-symbolic.svg
│   └── dev.ggram.Ggram.{desktop,svg}
└── src/
    ├── main.rs                        RelmApp, resources, CSS, icon paths
    │
    ├── app/                           shell: knows the features' public entries, no feature logic
    │   ├── mod.rs                     App: window, split view, toasts, ACTIONS table        ← app.rs
    │   ├── router.rs                  TDLib update → owning feature group, one line each    ← App::route
    │   ├── notifications.rs           desktop notifications                                 ← App::notify
    │   ├── last_chat.rs               last opened chat on disk                              ← state.rs
    │   └── session.rs                 Session::reset: store, files, textures, player (L5)
    │
    ├── features/                      a group folder = a parent component that launches its children
    │   ├── auth/
    │   │   ├── mod.rs                 Auth component: phone → code → 2FA                    ← auth.rs
    │   │   ├── qr.rs                  QR login and rendering
    │   │   ├── countries.rs           country picker
    │   │   └── auth.css
    │   │
    │   ├── sidebar/                   parent: header, search entry, stack «list | results»
    │   │   ├── mod.rs                 Sidebar component, routes Changed to its children     ← chat_list.rs
    │   │   ├── chat_list/
    │   │   │   ├── mod.rs             ChatList: sorted list, coalesced flush                ← chat_list.rs
    │   │   │   ├── row.rs             list row on top of ChatTile
    │   │   │   ├── archive.rs         Archived Chats view
    │   │   │   └── chat_list.css
    │   │   ├── row_actions/
    │   │   │   ├── mod.rs             row context menu: pin, mute, read, archive            ← chat_list.rs
    │   │   │   └── requests.rs        pin, archive, mark unread (mute / read → modules/chats)
    │   │   └── global_search/
    │   │       ├── mod.rs             GlobalSearch component, owns its state (M6)           ← chat_list.rs
    │   │       └── collect.rs         sections and dedup, pure + tests                      ← global_search.rs
    │   │
    │   ├── chat/                      parent: the chat page
    │   │   ├── mod.rs                 ChatPage: chat id, child slots, routes Td / ChatChanged ← chat_view.rs
    │   │   ├── header.rs              title, status, avatar, profile action
    │   │   ├── history/
    │   │   │   ├── mod.rs             MessageHistory component                              ← chat_view.rs
    │   │   │   ├── paging.rs          older / newer pages, jump, scroll state
    │   │   │   ├── row.rs             MessageRow widget and its model                       ← message_row.rs
    │   │   │   ├── menu.rs            message menu table, entries from features (M3)
    │   │   │   ├── source.rs          HistorySource enum: Tdlib | Synthetic (P1)            ← request_history
    │   │   │   └── history.css        bubbles, day separator
    │   │   ├── composer/
    │   │   │   ├── mod.rs             Composer component                                    ← chat_view.rs
    │   │   │   ├── state.rs           ComposerState: Idle | Reply | Edit | RestoringDraft (H1)
    │   │   │   ├── drafts.rs          save / restore, Markdown round-trip
    │   │   │   ├── typing.rs          own typing status, throttle + tests
    │   │   │   ├── attach.rs          file picker, photo vs document
    │   │   │   ├── join.rs            Join Channel / Group
    │   │   │   └── composer.css
    │   │   ├── pinned/
    │   │   │   ├── mod.rs             PinnedBar component, menu_entry()                     ← chat_view.rs
    │   │   │   ├── list.rs            all-pinned popover
    │   │   │   ├── geometry.rs        segment line, pure + tests
    │   │   │   ├── requests.rs        load, pin, unpin, unpin all
    │   │   │   └── pinned.css
    │   │   └── message_search/
    │   │       └── mod.rs             in-chat search and results                            ← chat_view.rs
    │   │
    │   ├── forward/                   top-level: the media viewer will call it too
    │   │   ├── mod.rs                 Forward To picker on top of ChatTile, menu_entry()    ← forward_dialog.rs
    │   │   └── request.rs             forward_messages
    │   ├── chat_info/                 top-level: opened from the header, later from search and the list
    │   │   ├── mod.rs                 chat info dialog                                      ← chat_info.rs
    │   │   └── rows.rs                phone, username, bio, notifications switch
    │   └── media/                     top-level: bubbles, viewer, later pinned thumbnails and shared media
    │       ├── mod.rs                 menu_entry(), open / download actions                 ← media.rs
    │       ├── content.rs             picture, card, waveform in the bubble                 ← message_row.rs
    │       ├── viewer.rs              photo / video viewer                                  ← media_viewer.rs
    │       ├── playback.rs            Playback: Inline(MediaFile) | External (P3)
    │       ├── player.rs              one voice / audio stream at a time
    │       ├── downloads.rs           file registry, Watch, cancel on unbind
    │       ├── sizes.rs               media_size, fit_box, photo_size_for, pure + tests
    │       └── media.css
    │
    ├── modules/                       domain shared by 2+ features; never imports features/ or app/
    │   ├── store.rs                   chats, users, supergroups, basic_groups, options (H4)  ← td.rs
    │   ├── permissions.rs             can_send, can_pin, can_join, pure + tests              ← td.rs
    │   ├── identity.rs                Special, Identity, display_title (M9)                 ← td.rs, badges.rs
    │   ├── message_body.rs            MessageBody: Text | Media | Service (M8)              ← td.rs, media.rs
    │   ├── markup.rs                  Telegram entities → Pango (history, message search)   ← markup.rs
    │   ├── avatars.rs                 avatar download + bind (chat_tile, header, history, chat_info) ← avatars.rs
    │   ├── chats.rs                   requests used by 2+ features: set_muted, mark_read, load_more (H2)
    │   ├── phone.rs                   phone formatting (auth, chat_info)
    │   └── chat_tile.rs               avatar + title + badge + subtitle (M2)                ← badges.rs
    │
    ├── libs/                          technical, no business rules; imports nothing from the app
    │   ├── tdlib.rs                   client id, receive loop, call / fire, TdError, constants (P2, M7) ← td.rs
    │   ├── textures.rs                TextureCache: single-flight + LRU, decode at size (M1) ← avatars.rs, media.rs
    │   ├── widgets.rs                 id_actions, fill_menu, context menu, confirm (M3)
    │   ├── format.rs                  dates, durations, sizes, counts                       ← td.rs, media.rs
    │   └── keyring.rs                 later (P4): DB key through oo7 / libsecret + fallback
    │
    └── bench/                         cargo feature "bench"; depends on the app, never the reverse
        ├── mod.rs                     scenarios, frame timing                               ← bench.rs
        ├── synthetic.rs               SyntheticHistory for HistorySource::Synthetic (P1)
        └── fixtures.rs                Chat / User / Message builders, also for tests (L4)
```

Rules the tree encodes:
- **Group or top-level** (the `backend-module-structure` "Top-level or nested?" test): a feature used by anything outside its parent stays top-level (`forward`, `chat_info`, `media`); a private part of a parent nests inside it (`history`, `composer`, `pinned`, `message_search` in `chat`; `chat_list`, `row_actions`, `global_search` in `sidebar`).
- A group folder always holds a real parent component in its `mod.rs` (`Sidebar`, `ChatPage`). No folders that only sort by theme (`messaging/`) or by kind (`dialogs/`, `widgets/`).
- Children are `pub(super)`: only their parent (and its other children) can use them, the compiler enforces the nesting. Top-level features export `pub(crate)` entries only (`forward::menu_entry`, `media::menu_entry`).
- At most three levels under `features/` (`features/chat/history/row.rs`).
- One term per concept: `global_search` and `message_search`, never two folders called `search`.
- A feature commit touches its folder plus registration lines only: `app/router.rs` (one line per group), the parent's `mod.rs` (child slots and routing), `features/chat/history/menu.rs`, the CSS list in `main.rs`.
- Code leaves a feature only when a second feature needs it: domain → `modules/`, technical → `libs/`.
- Rust module names cannot contain dots, so the `<name>.<role>` convention becomes the file name inside the folder (`pinned/requests.rs`, `composer/state.rs`).

## Verdict

The base is sound for a proof of concept: one writer for the state (`App::route` → `Store::apply`), documented smoothness rules backed by `make bench`, lazy avatar/media loading, coalesced chat-list refresh, pure helpers with tests.
It does not scale as is. Features were added by growing two components and one utility module, so the code now has a god component (`ChatView`), a grab-bag module (`td.rs`), TDLib calls scattered over the UI, and the same patterns written two or three times.

| Severity | Count | Theme |
|---|---|---|
| High | 4 | God component, scattered TDLib calls, `td.rs` grab-bag, Store data model |
| Medium | 9 | Duplicated loaders, rows, actions; wrong-direction dependencies; mixed UI paradigms; error policy; content mapping; naming |
| Low | 5 | Id arithmetic, small type smells, i18n, test gaps, global singletons |

## Target architecture (overview)

Code is grouped **by feature, not by technical layer** (the `backend-module-structure` rules, adapted to a relm4 desktop app). A feature folder owns everything only it uses: its component, state, TDLib requests, pure rules, tests and CSS. Code moves out of a feature only when a second feature needs it, and then it goes to a shared `modules/` (domain) or `libs/` (technical) module. There is no layer that only passes calls through: no global "services" or "view" layer.

| Folder | Holds | Rule |
|---|---|---|
| `app/` | shell: window, split view, update router, toasts, session reset, notifications | knows every feature's public entry, no feature logic |
| `features/<name>/` or `features/<group>/<name>/` | one user-facing capability: component(s), state, requests, pure rules + tests, `<name>.css`; a group folder (`sidebar/`, `chat/`) is a parent component that launches its children | private by default (`pub(super)`); `mod.rs` exports only the component and its registration entries; a feature used outside its parent stays top-level |
| `modules/` | domain code used by 2+ features: `store`, `permissions`, `identity`, `message_body`, `chats` (shared chat requests), `chat_tile` | never imports `features/` or `app/` |
| `libs/` | technical code without business rules: `tdlib` (client, receive loop, `fire` / `call` error policy), `textures` (single-flight + LRU, decode), `widgets` (id actions, menus, context menu, confirm), `format` | imports nothing from the app |
| `bench/` | cargo feature: synthetic history and fixtures | depends on the app, never the reverse |

### How a feature stays in one place

1. **Ownership by use count.** A TDLib request, rule or widget used by one feature is private to that feature. Pinned messages: `search_chat_messages(.., Pinned)`, `pin_chat_message`, `unpin_all_chat_messages` and the segment geometry all live in `features/chat/pinned/`. Mute is used by the chat list and the chat info dialog, so it lives in `modules/chats`.
2. **Few, explicit integration points.** A feature plugs into the rest of the app only through registration tables, one line each:
   - `app/router.rs`: which TDLib updates go to which feature group (one line per group; the group's `mod.rs` routes to its children);
   - `features/chat/history/menu.rs`: the message context menu is a list of entries contributed by features (`pinned::menu_entry`, `forward::menu_entry`, `media::menu_entry`);
   - `features/chat/mod.rs`: the child slots of the chat page (header, pinned bar, history, composer, search);
   - `main.rs`: the feature's `<name>.css` in the compile-time CSS list (`include_str!`; not the gresource, whose changes rerun build.rs and re-download TDLib); no shared `style.css` that every feature edits.
   `Store` changes only when a feature needs new cached TDLib data. Because the store keeps whole TDLib objects (H4), that is rare.
3. **Visibility enforces it.** Feature internals are `pub(super)` or private, so another feature cannot import them: `use crate::features::chat::pinned::geometry` does not compile. Features talk to each other only through relm4 messages (`Output` → parent → `Input`) or through `Store` updates.
4. **Review check.** A feature commit touches its own folder plus at most the registration lines above. `git diff --stat` shows it at a glance; more is a design smell to fix before merging.

Example: today pinned messages touch `chat_view.rs` (state, 6 Msg/Cmd variants, popover, dialogs, actions), `message_row.rs` (menu items), `td.rs` (`can_pin`), `app.rs` (routing), `style.css` and AGENTS.md. In the target: `features/chat/pinned/` plus one line in the router, one menu entry and one child slot; `can_pin` stays in `modules/permissions` because the bar and the message menu both use it.

### Modules and dependencies

```mermaid
flowchart TB
    main["main.rs"]

    subgraph APP["app/ — shell"]
        shell["App: window, split view,<br/>toasts, session reset"]
        router["router.rs<br/>update → feature table"]
        notif["notifications.rs"]
    end

    subgraph FEATURES["features/ — vertical slices, private inside"]
        direction LR
        auth["auth<br/>steps, QR, countries"]

        subgraph SIDEBAR["sidebar/ — parent: Sidebar"]
            sidebar["Sidebar<br/>header, search entry,<br/>list | results"]
            chatlist["chat_list<br/>list, archive, row"]
            gsearch["global_search"]
            rowactions["row_actions<br/>pin, mute, read, archive"]
        end

        subgraph CHAT["chat/ — parent: ChatPage"]
            chat["ChatPage<br/>slots, header"]
            history["history<br/>paging, jumps, receipts,<br/>message menu table"]
            composer["composer<br/>text, reply, edit, attach,<br/>drafts, typing, join"]
            pinned["pinned<br/>bar, list, segments,<br/>pin / unpin requests"]
            msearch["message_search"]
        end

        forward["forward<br/>picker + request"]
        info["chat_info"]
        media["media<br/>bubble content, viewer,<br/>player, downloads"]
    end

    subgraph MODULES["modules/ — domain shared by 2+ features"]
        store["store<br/>chats, users, supergroups,<br/>basic_groups, options"]
        perms["permissions<br/>can_send, can_pin, can_join"]
        ident["identity<br/>Special, Identity"]
        body["message_body<br/>Text / Media / Service"]
        chats["chats<br/>set_muted, mark_read, …"]
        tile["chat_tile<br/>avatar, title, badge"]
    end

    subgraph LIBS["libs/ — technical, no business rules"]
        tdlib["tdlib<br/>client, receive loop,<br/>fire / call"]
        textures["textures<br/>single-flight + LRU"]
        widgets["widgets<br/>actions, menus,<br/>context menu, confirm"]
        format["format<br/>dates, sizes, durations"]
    end

    bench["bench/ (cargo feature)"]
    ext[("TDLib · GTK / libadwaita · GStreamer")]

    main --> shell
    shell --> router
    router -- "updates, one line per group" --> auth & sidebar & chat
    shell -- "launches" --> auth & sidebar & chat
    sidebar --> chatlist & gsearch & rowactions
    chat --> history & composer & pinned & msearch
    history -- "menu entries from" --> pinned & forward & media
    chat --> info

    FEATURES --> MODULES
    FEATURES --> LIBS
    MODULES --> LIBS
    LIBS --> ext
    bench -. "fills store,<br/>HistorySource" .-> history
```

Arrows point one way: `app` → `features` → `modules` → `libs` → external. No feature arrow points to another feature's internals; the arrows between features are relm4 parent/child launches or registration entries.

### Data flow: a TDLib update

```mermaid
sequenceDiagram
    participant TD as TDLib
    participant LT as libs/tdlib (receive thread)
    participant RT as app/router
    participant ST as modules/store
    participant F as owning feature(s)

    TD->>LT: Update
    LT->>RT: AppMsg::Td(update)
    alt cached data (chat, user, group, option)
        RT->>ST: apply(update)
        ST-->>RT: Changed(chat_id)
        RT->>F: Changed(chat_id) → sidebar (chat_list), chat (header, composer)
    else feature data (message, pinned, file)
        RT->>F: the feature listed for this update in the router table
    end
```

### Data flow: a user action

```mermaid
sequenceDiagram
    participant U as User
    participant P as features/chat/pinned
    participant LT as libs/tdlib::call
    participant TD as TDLib
    participant RT as app/router

    U->>P: "Unpin All Messages"
    P->>LT: unpin_all_chat_messages(chat_id) (private request of the feature)
    LT->>TD: request
    alt ok
        TD-->>RT: updateMessageIsPinned … → router → pinned (normal update flow)
    else error
        LT-->>P: Err(message)
        P->>RT: Output::Toast(message)
    end
```

### Target source tree

See "Final source tree" at the top of this file.

## Strengths (keep)

- Single writer: only `App` mutates `Store` (`app.rs:303`, `:344`, `:397`); components read through `SharedStore`.
- Update routing is explicit and cheap (`app.rs` `route`); message updates bypass the store.
- Performance rules are written down (AGENTS.md) and measured (`bench.rs`, thresholds).
- Media: decode at display size off the main thread, LRU texture cache, cancel on unbind.
- Pure logic is extracted and tested (permissions, sizes, waveform, pinned index, typing throttle).

## High

### H1. `ChatView` is a god component

Evidence: `chat_view.rs` 2 842 lines; `ChatViewMsg` 38 variants, `ChatViewCmd` 14, `ChatView` 28 fields. One component owns:
header and profile, history paging and jumps, in-chat search, composer (send, reply, edit, attach), drafts, typing status, pinned bar with its popover and confirm dialogs, forward picker, media open/download, join, copy/delete.

Composer state is an implicit state machine spread over flags: `compose`, `is_composing: Rc<Cell<bool>>` (`:101`), `is_setting_text: Rc<Cell<bool>>` (`:103`), `restored_draft`, `is_draft_pending`, `last_typing`. Every new composer feature has to know all of them (the draft/typing bugs found in review came from exactly this).

Impact: every feature touches the same file (two parallel sessions collided there), review cost grows, regressions in unrelated parts.

Recommendation: split into feature folders, each a relm4 child component launched with `Controller` + `forward`, the pattern `App` already uses for `ChatList`/`ChatView` (relm4 `Component` docs):
- `features/chat/` keeps only the page container and the header (title, status, avatar, profile action),
- `features/chat/pinned/` (list, index, popover, unpin/hide, its requests),
- `features/chat/composer/` (text, compose target, drafts, typing, attach, join) with an explicit `ComposerState` enum instead of flags,
- `features/chat/history/` (list, paging, jump, scroll state, receipts, the message menu table),
- `features/chat/message_search/` (in-chat search results).
The container keeps only the chat id and routes `Td`/`ChatChanged` to the children.

### H2. TDLib calls are scattered and duplicated

Evidence: `tdlib_rs` is imported in 14 of 18 modules; components call `functions::*` directly with long positional argument lists (e.g. `search_chat_messages(chat_id, None, "", None, 0, 0, 100, Some(filter), id)` in `chat_view.rs`). The same domain operation is written twice:

| Operation | Places |
|---|---|
| Mute / unmute | `chat_list.rs:891`, `chat_info.rs:83` |
| Mark read (`view_messages`) | `chat_view.rs` `mark_read`, `chat_list.rs` `toggle_read` |
| Load chats (`load_chats`) | `app.rs` `load_main_chat_list`, `chat_list.rs` `request_chats` |
| Phone formatting (`get_phone_number_info`) | `auth.rs`, `chat_info.rs` |
| Message search (`search_chat_messages`) | in-chat search, pinned list |
| Log out | 2 call sites |

AGENTS.md maps `td.rs` to Unigram's `ClientService`, but only the cache half exists; Unigram's service also owns the calls.

Recommendation: not a global service layer (it would only pass calls through and spread each feature over one more folder). Instead, ownership by use count:
- a request used by one feature is a private, intention-named function of that feature (`features/chat/pinned/requests.rs`: `load(chat_id)`, `unpin_all(chat_id)`);
- a request used by 2+ features goes to `modules/chats` (`set_muted`, `mark_read`, `load_more`) or `modules/phone` (`format`);
- the call mechanics (client id, `fire` / `call` error policy, M7) live once in `libs/tdlib`.
TDLib argument lists then appear once per operation, next to the feature that owns them.

### H3. `td.rs` is a grab-bag

Evidence: 979 lines mixing
- client lifecycle (`CLIENT_ID`, `create_client`, `spawn_receiver`, `td.rs:19-53`),
- the `Store` cache,
- permission rules (`can_pin`, `can_send`, `can_join`, `status_can_*`),
- identity / special chats (`Special`, `Identity`),
- presentation strings (`chat_subtitle`, `user_status`, `action_verb`, `message_text` with "Joined the group", receipts as emoji, `snippet`),
- date formatting (`format_day/date/time/last_seen`).
The test module sits in the middle (`td.rs:755`) and more production code follows it (`td.rs:900-979`, `Special`, `Identity`, a second `impl Store`). Formatting is also split across modules (`media::format_duration`, `media::format_file_size` vs `td::format_*`).

Recommendation: `libs/tdlib.rs` (client, receive loop, `fire` / `call`), `modules/store.rs`, `modules/permissions.rs` (pure rules + tests), `modules/identity.rs`, `modules/message_body.rs` (message summaries, M8), `libs/format.rs` (all dates, durations, sizes, counts). Strings used by one feature (`action_verb` for typing, `user_status` for the header) move into that feature. Tests at the end of each module. The vague name `td` disappears.

### H4. Store keeps cherry-picked fields in parallel maps

Evidence (`td.rs:55-76`): `supergroup_members`, `supergroup_status`, `supergroup_usernames`, `supergroup_identity`, `basic_group_members`, `basic_group_status` — six maps keyed by group id, each added by a different feature together with its own arm in `Store::apply`. `pub chats` / `pub users` are public mutable fields read all over the UI.

Impact: shotgun surgery — the next group attribute (slow mode, boost level, topics) is another map and another arm; values can drift out of sync.

Recommendation: store the TDLib objects whole — `supergroups: HashMap<i64, Supergroup>`, `basic_groups: HashMap<i64, BasicGroup>` — and derive members/status/usernames/identity through methods. Expose read-only accessors (`chat(id)`, `user(id)`) instead of `pub` maps.

## Medium

### M1. Two texture loaders with the same algorithm

`avatars.rs` (`TEXTURES`, `WAITERS`, `wait`) and `media.rs` (`TEXTURES: Lru`, `LOADING`, `load`) both implement single-flight download → decode on `spawn_blocking` → cache → notify waiters. The avatar cache has no size limit.
→ One generic `TextureCache<K>` (single-flight + LRU) in `libs/textures.rs`; avatars (`modules/chat_tile`) and `features/media` both use it.

### M2. Three chat-row renderers

`chat_list::ChatRow` (TypedListView item), `forward_dialog::ForwardRow` (TypedListView item), `global_search::row` (hand-built `ListBoxRow`) each lay out avatar + title + identity badge + subtitle. `badges.rs` is half of a shared widget (avatar binding, identity badge) but the layout is still copied.
→ A `ChatTile` widget builder (avatar, title, badge, subtitle, optional trailing box) in `modules/chat_tile.rs` (domain-aware UI shared by three features), used by all three.

### M3. Copy-pasted action and menu boilerplate

`MessageAction` + `MESSAGE_ACTIONS` + `message_actions` (`chat_view.rs:2466-2526`) and `RowAction` + `ROW_ACTIONS` + `chat_actions` (`chat_list.rs:1178-1215`) are the same code with a different message type; `pinned_actions` (`chat_view.rs:2662`) is a third variant. Menu filling is repeated in `fill_message_menu`, `fill_chat_menu`, `sync_pinned`.
→ Generic `libs/widgets::id_actions(&[(&str, fn(i64) -> M)], sender) -> SimpleActionGroup` and `widgets::fill_menu(&Menu, &[MenuEntry])`. The message menu becomes a table in `features/chat/history/menu.rs` filled with entries that the owning features export (`pinned::menu_entry`, `forward::menu_entry`), so adding a menu item does not touch the history code.

### M4. Wrong-direction dependencies; bench inside production paths

Dependency graph: `app → bench` and `bench → app` (cycle); `chat_view → bench`: `request_history` branches on `bench::is_enabled()` and calls `std::thread::sleep(bench::HISTORY_LATENCY)` (`chat_view.rs:2322-2325`); `chat_list → message_row` only to reuse `add_context_menu`. `mod bench` is compiled into the release binary (`main.rs:5`).
→ A `HistorySource` trait with two implementations (TDLib, synthetic) — the one place where a trait is justified, because two implementations exist; bench behind a cargo feature; generic widgets (`add_context_menu`, actions, menus) in `libs/widgets`, `ChatTile` in `modules/chat_tile`.

### M5. Two UI paradigms

Components (`App`, `Auth`, `ChatList`, `ChatView`) follow the relm4 update loop; dialogs and popovers (`forward_dialog::present`, `global_search` results, `chat_info`, `media_viewer`, the pinned list popover, `AlertDialog`s) are imperative builders whose state lives in closures and `Rc<RefCell<…>>` (`global_search.rs:27` `Entries`, `media_viewer.rs:82`, `message_row.rs:203-207`). State outside the loop is invisible to `update` and to tests.
→ Pick one rule: dialogs with state are relm4 components (relm4 `transient_dialog` example); stateless confirmations may stay builders.

### M6. Global search state lives in `ChatList`

9 of `ChatList`'s 20 fields are search state (`query`, `search_id`, `pending_searches`, `found_local/server/public/contacts`, `results`, `entries`); `global_search.rs` only has helpers. The split follows files, not responsibility.
→ A `GlobalSearch` child component owning its state and requests; `ChatList` only switches the stack page.

### M7. No error policy

35 `let _ =` and 5 `Err(_)` swallow TDLib errors (typing, drafts, `close_chat`, downloads, `view_messages`, …). Two helpers do "error → toast" (`chat_view.rs:2546` `run`, `chat_list.rs` `request`). Some silence is intended (typing), most is accidental; nothing is logged.
→ Two named entry points in `libs/tdlib`: `fire(request)` (background, logs with `glib::g_warning!`) and `call(request) -> Result` (caller shows a toast). No bare `let _ =` on TDLib calls.

### M8. Message content is mapped four times

`td::message_text` (~40 arms), `td::caption_of`, `media::media_of`, `markup::content` each `match` on `MessageContent`. A new content type touches 3–4 places and can be forgotten in one.
→ One `MessageBody::from(&MessageContent)` (`Text(FormattedText)`, `Media { media, caption }`, `Service(String)`); previews, captions, notifications and rows derive from it.

### M9. One concept, two names (display title)

`Store::display_title` is used by the list, search, forward dialog and chat info, but notifications (`app.rs:372`) and the chat header (`chat_view.rs:1047`) use `chat.title`, and local search filters on `chat.title` (`global_search.rs:36`), so "Saved Messages" is shown but not found under that name.
→ `display_title` everywhere; search matches the displayed title.

## Low

- **L1. Chat id arithmetic.** `SUPERGROUP_CHAT_ID_BASE - id` (`td.rs:78`, `:163`) re-implements Telegram's dialog-id scheme ([Bot API dialog IDs](https://core.telegram.org/api/bots/ids)). It is correct today, but TDLib already gives `chat.type.supergroup_id`; keep a reverse map filled on `updateNewChat`.
- **L2. Type smells.** `ChatList.restore: Option<Option<i64>>` → an enum; `showing_archive` → `is_archive_shown`; `pending_searches: u8` counter → per-request state set.
- **L3. Hard-coded English strings** in every module, no gettext. Fine for a PoC; centralize before adding more UI.
- **L4. Test gaps.** 29 tests, all on pure helpers. `Store::apply` (the core state transitions) has none, although `Store::default()` exists (`app.rs:397`) and `bench.rs` already builds realistic `Chat`/`User`/`Message` values (`synthetic_chat`, `synthetic_user`, `synthetic_message`). Move those builders into a `fixtures` module under `cfg(any(test, feature = "bench"))` and test `Store::apply`, permissions on real chats, `global_search::collect` against a store.
- **L5. Hidden global state.** `static CLIENT_ID`, thread-local registries in `media.rs` and `avatars.rs`, the audio player singleton. Acceptable on GTK's single thread, but logout must remember to clear each one (`app.rs`). One `Session::reset()` that clears all of them.

## Provider abstractions

Where an interface over several providers (strategy / adapter) pays off, and where it does not. There are no payments, SMS, email, KYC, LLM, queues or HTTP clients in the code; the external dependencies are TDLib, GTK / GStreamer media, image decoding, GIO notifications, QR rendering and, later, a secret store.

| # | Place | Provider | Coupling | Second provider likely? | Cost now vs later | Decision |
|---|---|---|---|---|---|---|
| P1 | History source: `chat_view.rs:2315-2350` (`request_history` branches on `bench::is_enabled()`, `thread::sleep`), `bench.rs` `history_page`, `app.rs:303` | TDLib vs bench synthetic | High | Already two (bench); a third (test fixtures) is likely | Now: one enum, two branches. Later: every new history call (pinned, search, jump) copies the `if bench` | **Do now**, with `features/chat/history` (roadmap D) |
| P2 | TDLib errors and constants: `error.code == 404` as end of list (`chat_list.rs`), id scheme (`td.rs:78`, `:163`), `mute_for = i32::MAX` (`chat_list.rs:892`, `chat_info.rs:84`), download priorities 1 / 30 (`media.rs`), 35 × `let _ =` | TDLib through the `tdlib-rs` crate | High | Replacing TDLib: low. Replacing the binding: medium (one maintainer, lags TDLib releases, prebuilt archive downloaded from the maintainer's GitHub at build time) | Now: one file. Later: hunting 404 / rate limits / magic numbers through every feature | **Do now, partly**: errors and constants only, no wrapping of TDLib types (roadmap B) |
| P3 | Playback: `media.rs:739-775` (`PLAYER`, `gtk::MediaFile`), `media_viewer.rs:170-199` (`gtk::Video` + `FileLauncher` fallback) | GStreamer through `GtkMediaFile` | Medium (two places) | Medium: no H.264 in the AppImage, and GTK dropped its FFmpeg media backend in 4.13, so GStreamer is the only one; packaging (Flatpak + codecs extension) is the more likely fix | Now: one function. A libmpv / Clapper adapter later means a different widget either way | **Defer**; now only merge the two places into one entry point |
| P4 | TDLib database encryption key: `auth.rs:458-466` passes an empty `database_encryption_key` | none; candidate Secret Service (GNOME Keyring, KWallet, KeePassXC) or the Flatpak Secret portal | — | The need is high, but Secret Service already abstracts the vendors | A project trait would duplicate the standard | **No abstraction**; when encrypting, use `oo7` or libsecret plus a fallback branch |
| P5 | TDLib types in 14 of 18 modules (`tdlib_rs::types`) | Telegram through TDLib | High | Low: the app is a TDLib client by definition (Unigram is built the same way) | Wrapping ~1 000 TDLib types costs more than any realistic replacement | **Don't (YAGNI)**; localize the calls (H2) |
| P6 | Image decoding: `media.rs` `decode_file` / `decode_bytes`, `avatars.rs` decode | gdk-pixbuf + glycin | Low (2–3 functions) | Medium-low, for speed (29–49 ms per photo today) | Replacing is one function | **Don't**; keep it in `libs/textures` |
| P7 | Notifications: `app.rs:372`, `main.rs:33-38` | GIO (freedesktop / portal backends) | Low | GIO already abstracts backends | — | **Don't**; for Flatpak drop the forced `GNOTIFICATION_BACKEND=freedesktop` |
| P8 | QR: `auth.rs` `render_qr` | `qrcode` crate | Low | Low | — | **Don't** |

Security note (outside abstractions): the Telegram session is stored unencrypted in `~/.local/share/ggram`. TDLib's docs say the database key is usually kept in the OS keychain (`setDatabaseEncryptionKey`).

### P1. History source

The paging, jump and grouping logic in `features/chat/history` does not know where pages come from. The adapters are the `Tdlib` branch (`get_chat_history`) and the `Synthetic` branch; `HISTORY_LATENCY` moves into the synthetic branch and out of the component. An enum instead of a trait: the set is closed (two variants), and a `dyn` async trait would need `Box<dyn Future>`; no factory.

```rust
// features/chat/history/source.rs
pub enum HistorySource {
    Tdlib,
    #[cfg(feature = "bench")]
    Synthetic(SyntheticHistory),
}

pub struct HistoryRequest {
    pub chat_id: i64,
    pub from_message_id: i64,
    pub offset: i32,
    pub limit: i32,
}

pub enum HistoryError {
    EndOfHistory,
    Other(String),
}

impl HistorySource {
    pub async fn page(&self, request: HistoryRequest) -> Result<Vec<Message>, HistoryError>;
}
```

Error mapping: TDLib 404 or an empty page → `EndOfHistory`; anything else → `Other(message)` → toast.

### P2. TDLib errors and constants (thin layer, no type wrapping)

Features receive `TdError`, never `tdlib_rs::types::Error`; the codes 404 / 401 / 429 and the message text are read only in `From`. `Chat` and `Message` stay TDLib types on purpose.

```rust
// libs/tdlib.rs
pub enum TdError {
    NotFound,                            // 404: end of a list, no pinned message
    RateLimited { retry_after_s: u32 },  // 429
    Unauthorized,                        // 401
    Other { code: i32, message: String },
}

impl From<tdlib_rs::types::Error> for TdError { /* the only place reading code / message */ }

/// The caller needs the result and shows the error as a toast.
pub async fn call<T>(
    request: impl Future<Output = Result<T, tdlib_rs::types::Error>>,
) -> Result<T, TdError>;

/// Background work (typing, draft, cancel): the error is only logged.
pub fn fire(request: impl Future<Output = Result<(), tdlib_rs::types::Error>> + Send + 'static);

pub const MUTE_FOREVER_S: i32 = i32::MAX; // TDLib: more than 366 days means forever
pub const PRIORITY_PREFETCH: i32 = 1;
pub const PRIORITY_USER: i32 = 30;
```

If `tdlib-rs` has to be replaced by another binding or an own FFI, the change stays in `libs/tdlib.rs` and in the `functions::*` call sites, which H2 already gathers in their owning features.

### P3. Playback (defer; one entry point now)

Today the stream is created in two places, and only the viewer falls back to an external app; voice notes have no fallback.

```rust
// features/media/playback.rs
pub enum Playback {
    Inline(gtk::MediaFile),
    External, // no codec: FileLauncher
}

pub fn open(path: &Path) -> Playback;
```

Revisit when H.264 becomes required in non-Flatpak builds: a Clapper / libmpv adapter becomes another `Playback` variant and nothing else changes.

Sources: [TDLib setDatabaseEncryptionKey](https://core.telegram.org/tdlib/docs/classtd_1_1td__api_1_1set_database_encryption_key.html) · [xdg-desktop-portal Secret](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Secret.html) · [Snapcraft: Secret portal in libsecret](https://snapcraft.io/docs/how-to-guides/snap-development/use-the-secret-portal/) · [oo7](https://docs.rs/crate/oo7/0.1.2/source/src/portal/secret.rs) · [GTK MediaFile](https://docs.gtk.org/gtk4/class.MediaFile.html) · [BLFS: GTK 4.13 dropped ffmpeg](https://wiki.linuxfromscratch.org/blfs/changeset/ae957f55a46f9cb9698bbcb0f47e34ccb0271507)

## Loading and caching

Goal: a chat opens without a spinner whenever its messages are already on disk, and switching between recent chats is instant.

What exists:
- TDLib keeps chats, messages and files on disk: `use_file_database`, `use_chat_info_database`, `use_message_database` are on (`auth.rs:458-466`); downloaded files are never fetched twice.
- In memory: `Store` (chats, users), avatar textures, the media LRU (128 MB), the file registry.
- Everything is async; decode runs off the main thread; the chat list pages in; history prefetches a screen before the top (`on_scroll`); media loads only for bound rows with fixed-size minithumbnail placeholders; the last chat reopens at startup.

Where the spinner comes from:
- `close()` → `reset_history` (`chat_view.rs:1031`) drops all rows, so reopening a chat rebuilds it from nothing; the spinner shows while `is_loading && messages.is_empty()` (`chat_view.rs:468`).
- `get_chat_history` always runs with `only_local = false` (`chat_view.rs:2335`). TDLib may return fewer messages than the limit, so the `MIN_LOADED = 30` loop can chain several requests before the first rows appear.
- Nothing is prefetched before a click.

| # | Change | Effect | Cost | When |
|---|---|---|---|---|
| C1 | Two-phase open: `get_chat_history(only_local = true)` first and show it at once, then `only_local = false` for the same anchor, merged by message id | A chat already in TDLib's database opens without a spinner | S | **done** (`open_history`, `show_local_history`, `merge_history`, pure `split_missing`) |
| C2 | Spinner only after ~300 ms of loading with no rows | No flash when the database answers fast | XS | **done** (`shows_spinner`, `SpinnerDue(generation)`) |
| C3 | LRU of the 5–10 most recent chats' history (~100 messages each); reopening renders from it, then fetches newer than the newest cached id (stale-while-revalidate) | Switching between recent chats is instant | M (cached chats must be reconciled with updates that arrive while closed) | with `features/chat/history` (roadmap D) |
| C4 | Open at the last read message when the chat has unread messages (`last_read_inbox_message_id` through the existing `jump_to`), like Telegram | Fewer pages before the first frame, the right position | S | **done** (see deviations below) |
| C5 | Background warm-up: `get_chat_history` for the chat under the keyboard selection and for the top N unread chats, at idle | Data is in TDLib's database before the click | S, but it costs traffic: cap N, idle only | later |

Rules for all of them:
- Rows still go in with one `splice` per page; the network page of C1 only inserts the ids the local page lacked.
- The bench "Open chat" scenarios must not get worse (C1 adds one request; the local page must not cause a second relayout).
- Bench mode (`HistorySource::Synthetic` after P1) ignores `only_local`.

Deviations when C1, C2 and C4 were implemented:
- C4 opens with one network `jump_to` (no local-first phase for chats with unread messages), so those chats do not get the C1 fast path.
- The page loaded around the last read message is not marked read (`insert_messages(.., marks_read = false)`); `append_newer` marks only when the page reaches the newest message, and `on_scroll` marks the loaded unread ones when the user reaches the bottom. The first unread scrolls into view with `scroll_to(position + 1)`; `unseen_count` starts at the chat's `unread_count`.
- Local pages repeat (`MIN_LOADED`) before the network page; a middle gap in the database is filled one message at a time (rare path).
- Chats with unread messages now get the two-phase path too: `jump_to` asks the database for the page around the target first (`LocalAround`), then the network (`SyncAround`, merged without scrolling unless the database lacked the target; `pending_target`). Gaps inside the loaded range are inserted as one `insert_messages` per run (`middle_runs`).
- The bench does not measure the new paths: the synthetic source ignores `only_local` and every synthetic chat has `last_read_inbox_message_id = 0`. To fix with P1 (`HistorySource`), when the synthetic source gets a last-read id and local / network phases.
- Not checked at runtime: the real database behaviour (a partial local page, gaps) and the unread position on a real chat.

Sources: [TDLib getChatHistory](https://core.telegram.org/tdlib/docs/classtd_1_1td__api_1_1get_chat_history.html) ("only_local: pass true to get only messages that are available without sending network requests"; fewer messages than the limit may be returned).

## Refactoring roadmap

Ordered so each phase is mergeable on its own and behaviour stays the same; `make check` + `make bench` after each.

| Phase | Work | Findings | Parallel? |
|---|---|---|---|
| Now | C1 two-phase open, C2 delayed spinner, C4 open at the last read message — in the current `chat_view.rs`, before the refactoring | C1, C2, C4 | one session |
| A | `libs/widgets` (`id_actions`, `fill_menu`, `add_context_menu`, confirm) and `modules/chat_tile`; use in list, search, forward | M2, M3, part of M4 | one session |
| A | `libs/textures` shared by avatars and media | M1 | parallel with the above (different files) |
| A | `display_title` everywhere | M9 | tiny, either session |
| B | Split `td.rs` into `libs/tdlib`, `libs/format`, `modules/{store, permissions, identity, message_body}`; whole `Supergroup`/`BasicGroup` in Store; `fire` / `call` and `TdError` with TDLib constants | H3, H4, L1, M7, M8, P2 | one session (touches many imports) |
| C | Move each request to its owner: private to one feature, or `modules/chats` / `modules/phone` when shared | H2 | one session |
| D | Carve `features/` out of `chat_view.rs`: composer first (most state), then pinned, history (with the menu table and the `HistorySource` enum), message_search, header — all under `features/chat/`; the history LRU (C3) moves in with history; one `Playback` entry point in media | H1, M4, P1, P3, C3 | sequential, one feature per step |
| D | `features/sidebar/global_search` as its own component; `features/sidebar/row_actions` out of `chat_list` | M6 | parallel with the chat_view work (chat_list only) |
| D | Per-feature CSS files loaded with `include_str!` from `main.rs` (not the gresource); bench behind a cargo feature | M4 | with each feature move |
| E | Fixtures module, `Store::apply` tests | L4 | any time after B |

Comments: every step removes, in the code it moves or changes, the comments that break the AGENTS.md rule "Self-documenting code" (restating names, narrating steps, history, banners); the last step sweeps what is left. Today: 543 comment lines in 9 402 non-empty lines (5 %), many of them restating the name (`/// An older page, newest first.` on a variant, `/// "Pinned Message", or "Pinned Message #2" when there are several.` on `pinned_title`).

Done when: a feature commit touches its own folder plus registration lines only (router, message menu table, chat page slots, gresource), and `features/*` never imports another feature's internals.

## Progress

Uncommitted on `feature/media-search-visual`; `make check` clean, 52 tests.

| Step | Status |
|---|---|
| C1, C2, C4 (open from the local database, delayed spinner, open at the last read message) | done |
| A2 `libs/textures` (one texture cache, LRU for avatars too) | done |
| M2 `modules/chat_tile` (one chat row for list, search, forward; `badges.rs` removed) | done |
| A1 `libs/widgets` (actions, menus, context menu, confirm) + `display_title` in notifications and header | done |
| D-S1 `features/sidebar/global_search` as a component; search matches `display_title` | done |
| E1 `bench/fixtures.rs` + `Store::apply` tests | done |
| B3 `modules/permissions`, `modules/identity` | done |
| B4 Store keeps whole `Supergroup` / `BasicGroup`, no chat id arithmetic | done |
| H2-1 `modules/chats`, `modules/phone` (shared requests) | done |
| P3 one playback entry point (`media::open_stream`) | done |
| D-S2 `features/sidebar/row_actions` | done |
| D-C1 `features/chat/composer` (`ComposerState`, drafts, typing, attach, join) | done |
| B1 `libs/tdlib` (client id, receive loop), B-store `modules/store`, `modules/message_body` (`td.rs` removed) | done |
| D-C `features/chat/mod.rs` `ChatPage` (`chat_view.rs` removed); history split into `paging`, `live`, `source` (`HistorySource`, P1), `menu` (`MESSAGE_ACTIONS`) as `impl ChatPage` blocks | done |
| D-C3 `MessageHistory` component under `features/chat/history` (own state, list widget, `msg.*` actions; `HistoryOutput` to `ChatPage`); bench unchanged | done |
| `media/content.rs` (`MediaContent`) out of `history/row.rs` | done |
| Bench behind the `bench` cargo feature; `make check` lints both ways | done |
| M8 `MessageBody` (Text, Media, Service) | done |
| C3 `HistoryCache`: last 8 chats, 100 rows, updated while closed | done |
| Final comment sweep (duplicated and orphaned doc blocks from the split, name restatements, stale "chat view" references) | done |
