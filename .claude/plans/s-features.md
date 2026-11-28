# Plan: five S-features (typing, drafts, forward, pinned message, chat actions)

Code is not written yet. Signatures below were read from the generated tdlib-rs 1.4.0 (TDLib 1.8.61) `generated.rs`. Unigram sources are not on this machine (`~/Documents/Code/Unigram` is missing), so "how Unigram does it" is from memory of its UX only.

## Facts that shape the plan

- `Chat` has **no** `pinned_message_id` in 1.8.61. The pinned message comes from `get_chat_pinned_message` (404 when none) plus `updateMessageIsPinned`.
- `Chat.permissions` is the group's default permissions only. Whether *this user* may pin lives in `Supergroup.status` / `BasicGroup.status` (`ChatMemberStatus`), or in `MessageProperties.can_be_pinned` (offline request, `get_message_properties`).
- `Chat.positions` already carries `is_pinned` per list and an `order` that TDLib computes with pins and drafts included. The existing sorter on `order` is enough for both.
- `Update::ChatPosition` with `order == 0` already removes a row (`build_row` returns `None`), so Archive / Unarchive need no new removal logic.
- `Store::apply` ignores `ChatDraftMessage`, `ChatIsMarkedAsUnread`, `MessageIsPinned`, `ChatAddedToList`, `ChatRemovedFromList`. `ChatNotificationSettings` is applied but returns `None` (no row refresh).
- The chat-list row already has the grey `unread-badge.muted` style (`chat_list.rs` `is_muted`).
- The bubble never shows `forward_info`; there is no `forward` code in `src/`.
- `MessageRow` bind only reads the row; the context menu is refilled synchronously in `fill_message_menu`. Anything async (a TDLib call) cannot decide menu items at right-click time, so permission flags are computed in `build_row`.

## Cross-cutting changes

1. `td.rs` `Store`:
   - Handle in `apply`:
     - `ChatDraftMessage` → `chat.draft_message = u.draft_message; chat.positions = u.positions` → `Some(chat_id)`.
     - `ChatIsMarkedAsUnread` → `chat.is_marked_as_unread = u.is_marked_as_unread` → `Some(chat_id)`.
     - `ChatNotificationSettings` → return `Some(chat_id)` (currently `None`).
     - `ChatAddedToList` / `ChatRemovedFromList` → update `chat.chat_lists` → `Some(chat_id)`.
   - Keep `supergroup_status: HashMap<i64, ChatMemberStatus>` and `basic_group_status` from `Update::Supergroup` / `Update::BasicGroup` (today only `member_count` is kept).
   - New helpers: `is_pinned(chat)` (main-list `ChatPosition.is_pinned`), `can_pin(chat)`, `is_archived(chat)`, `draft_text(chat)`.
2. `app.rs` `route`: add the new update variants to the existing `_ =>` arm, so they reach `Store::apply` and emit `Changed` / `ChatChanged`. `MessageIsPinned` goes to `ChatView` like the other message updates (`ChatViewMsg::Td`).
3. `td::snippet` wraps every new single-line preview text (draft, pinned bar, forward-picker rows).

## 1. Own "typing" status

- TDLib: `send_chat_action(chat_id: i64, topic_id: Option<MessageTopic>, action: Option<ChatAction>, client_id) -> Result<(), Error>`. `Some(ChatAction::Typing)` starts it; `None` cancels (`ChatAction::Cancel` also works, but the doc says pass null).
- Where: `chat_view.rs`.
  - `ChatView` gets `last_typing_sent: Option<Instant>` and a `typing_cancel` flag.
  - `init`: the existing `composer.connect_changed` closure already toggles the placeholder and send button. Add a `ChatViewMsg::ComposerChanged` input emitted from it (the closure has `sender`).
  - New `fn notify_typing(&mut self)`:
    - Skip when `chat_id` is `None`, when `compose` is an Edit, or when the buffer is empty.
    - When empty and the last send was less than ~5 s ago (typing is active): send `None` (cancel) once and clear `last_typing_sent`.
    - Otherwise send `Some(Typing)` if `last_typing_sent` is `None` or older than `TYPING_REPEAT = 5 s`, and store `Instant::now()`.
  - Cancel also in `send()` (after `set_text("")`, but the empty-buffer branch above already fires from `connect_changed`), in `close()`, and in `start_edit` (Edit mode never sends).
  - `set_text("")` calls inside `send`, `cancel_compose`, `close` and `start_edit`'s `set_text(&row.plain)` all trigger `connect_changed`. That is why `notify_typing` must check `compose.kind == Edit` and `chat_id` itself. In `close()`, `chat_id` is already `take()`n before `set_text("")`: send the cancel explicitly before taking it.
- Errors ignored (`let _ =` inside `relm4::spawn`), like `mark_read`. No toast: it is background noise.
- UI text: none.
- Edge cases:
  - Programmatic `set_text` while restoring a draft (feature 2) must not send typing. `ChatView` gets `is_restoring_draft: bool`: `open()` sets it to `true` right before `composer.set_text(&text)` and back to `false` right after. `notify_typing` returns early while it is set. `connect_changed` fires synchronously inside `set_text`, but the `ComposerChanged` message is processed later, so the flag cannot be read at that time. Instead the `connect_changed` closure reads a shared `Rc<Cell<bool>>` (like `is_composing`) and emits `ComposerChanged` only when it is `false`.
  - Secret chats and channels: TDLib returns an error for channels without rights; ignored.
  - Rate: TDLib itself drops duplicates, but Telegram expects a repeat every ~5 s; this plan sends one per 5 s of typing only.

## 2. Drafts

- TDLib:
  - `set_chat_draft_message(chat_id: i64, topic_id: Option<MessageTopic>, draft_message: Option<DraftMessage>, client_id) -> Result<(), Error>`; `None` removes the draft.
  - `DraftMessage { reply_to: Option<InputMessageReplyTo>, date: i32, input_message_text: InputMessageContent, effect_id: i64, suggested_post_info: Option<InputSuggestedPostInfo> }`.
  - `Chat.draft_message: Option<DraftMessage>`; update `UpdateChatDraftMessage { chat_id, draft_message, positions }`.
  - Doc warning: *"the update may come in the currently opened chat but with old content of the draft. If the user has changed the content, this update mustn't be applied"*. So `ChatView` never reads the draft from updates for the open chat; only `Store` keeps it, for the list preview.
- Save, in `ChatView::close()` (also runs from `open()` when switching chats, so it covers leaving and switching; also logout and quit paths call `Close`):
  - Not in Edit mode (`compose.kind == Edit`): do nothing, and clear nothing (the old draft stays as TDLib has it).
  - Text = trimmed buffer text. Empty: `set_chat_draft_message(.., None)` only if the store's chat currently has a draft (avoids a request per chat switch).
  - Non-empty: `DraftMessage { reply_to: Reply.message_id → Some(reply_to(id)) else None, date: now unix secs, input_message_text: InputMessageText { text: parse_markdown(text, id).await, link_preview_options: None, clear_draft: false }, effect_id: 0, suggested_post_info: None }`.
  - Markdown round trip (decision 7B): the text goes through the existing `parse_markdown(text, client_id).await` helper before `set_chat_draft_message`, so other Telegram clients see the entities.
  - Make `close()` fire the save *before* `self.chat_id.take()`; it needs the id. Reorder: read `chat_id`, build the request, then `take`.
- Restore, in `ChatView::open()`:
  - After `refresh_header`, read `store.chats[chat_id].draft_message`. If `InputMessageContent::InputMessageText` has non-empty text: restore it (with the typing guard from feature 1), cursor at the end. If `entities` is empty: `set_text` at once. Otherwise `get_markdown_text(formatted)` in a new `ChatViewCmd::DraftText { chat_id, text }` (like `EditText`), applied with `set_text` only if that chat is still open and the composer is empty.
  - If `reply_to` is `InputMessageReplyTo::Message(m)` and the message is not loaded yet: show the reply bar with the message's id and a placeholder title ("Reply"), then fill author and text from `find_reply`-like lookup (`get_replied_message` does not apply; use `get_message(chat_id, message_id)` through a new `ChatViewCmd::DraftReply`). If the message cannot be loaded (404), drop the reply part and keep the text.
  - Grabbing focus is already done in `ChatViewMsg::Open`.
- Chat list preview (`chat_list.rs` `build_row`):
  - Priority: typing activity > draft > last message.
  - Draft shows as author label `Draft:` in the red/destructive colour Telegram uses. The row already has the `preview_author` label (accent colour, formatted `"{author}:"`): reuse it with `"Draft"` and add a CSS class `draft` (`color: var(--destructive-color)`) via `set_css_classes`. New field `ChatRow.is_draft: bool`. The date shows the draft's `date`, with no receipt.
  - Text is `td::snippet(text)`; an empty draft with only a reply is not shown.
- Updates: `Store::apply(ChatDraftMessage)` updates `draft_message` and `positions` (the order changes, so the sorter moves the row). The flush already coalesces.
- Edge cases:
  - The user sends the message: TDLib clears the draft itself (`clear_draft: true` is already set in `text_content`) and sends `updateChatDraftMessage(None)`.
  - Quit with a typed draft: `AppMsg::Quit` → `quit()` sends `functions::close` at once, and a draft saved through a plain `relm4::spawn` can start after it. Guarantee: the draft request is awaited before `close` is called.
    - `quit()` no longer calls `close` directly. It emits `ChatViewMsg::SaveDraftAndClose` and sets `is_quitting`.
    - `ChatView` runs the draft save (or nothing, when there is no draft change) as a command and, when the request finishes (success or error), emits `ChatViewOutput::DraftSaved`.
    - `App` maps that output to `AppMsg::DraftSaved`; only then does it spawn `functions::close` and start the `QUIT_TIMEOUT` fallback timer (the timer also starts at the quit request, so a hung request cannot block exit).
    - Normal chat switches keep the fire-and-forget save in `close()`: TDLib keeps the order of requests on one client, so only the quit path needs the await.
  - Logout (`AuthorizationState::Closed` → `ChatViewMsg::Close`) runs after the client closed; nothing to save, `close()` must skip the request when the client is gone (the request just errors, ignored).
  - Draft in a chat the user cannot write to: TDLib returns an error; ignored.
  - Edit mode text must never become a draft (the rule above), including when `close()` runs from `Open(other chat)`.

## 3. Forward

- TDLib: `forward_messages(chat_id: i64, topic_id: Option<MessageTopic>, from_chat_id: i64, message_ids: Vec<i64>, options: Option<MessageSendOptions>, send_copy: bool, remove_caption: bool, client_id) -> Result<Messages, Error>`. Call: `(target, None, from, vec![id], None, false, false)`. Returns `null` entries for messages that cannot be forwarded: map to an error toast.
- Bubble: `Message.forward_info: Option<MessageForwardInfo { origin: MessageOrigin, date, source: Option<ForwardSource>, public_service_announcement_type }>`. Not shown today.
  - `MessageRow` gets `forwarded_from: Option<String>`.
  - Name from `origin`: `User(u)` → `store.users[u.sender_user_id]` name; `HiddenUser(u)` → `u.sender_name`; `Chat(c)` → chat title of `c.sender_chat_id`; `Channel(c)` → chat title of `c.chat_id`. Unknown → "Unknown".
  - Row UI: one more single-line label inside the bubble above `reply`, markup `Forwarded from <b>Name</b>` (sentence case), reusing the `reply-quote` style with an extra class `forwarded` (accent colour, no left bar change). `set_visible(forwarded_from.is_some())` in `bind`. The label is created in `setup`, so no row structure changes at bind time.
  - `td::snippet` on the name (a channel title can be long).
- Menu: `fill_message_menu` gets `("Forward", "msg.forward", true)` between Reply and Copy Text. `MESSAGE_ACTIONS` gets `forward → ChatViewMsg::Forward`. `can_be_forwarded` is not checked up front (offline `get_message_properties` is async); the error toast covers protected chats. Hide it when `chat.has_protected_content` (read in `build_row`, stored as `MessageRow.can_forward`).
- Picker dialog (new file `src/forward_dialog.rs`):
  - `adw::Dialog` titled "Forward To", content: `gtk::SearchEntry` and a `gtk::ListView` of chats (`TypedListView<ForwardRow, gtk::SingleSelection>` with a text filter, like `ChatList`'s filter).
  - `ForwardRow { id, title, photo }`: avatar + title, reusing `avatars::bind`. Single-click activate, no multi-select.
  - Built once from `Store.chats` filtered by `main_list_order != 0` (archive hidden), sorted by order. A snapshot: it does not follow updates while open.
  - Public fn `present(root, store, on_pick: impl Fn(i64))`. On pick: dialog closes, `ChatViewMsg::ForwardTo { from_chat_id, message_id, to_chat_id }`, calls `forward_messages` via `run`, toast "Message forwarded" on success.
  - Saved Messages (the chat whose id equals the own user id) is a normal chat in the list; no special-casing.
- Picker filter (decision 3B): `Store::can_send(chat)` next to `can_pin`, same status maps. Private / Secret → true; group / supergroup: Creator / Administrator → true, Member → `chat.permissions.can_send_basic_messages`, Restricted → its `permissions.can_send_basic_messages`, Left / Banned → false; channel: Creator → true, Administrator → `rights.can_post_messages`, else false. Other TDLib errors → toast. Unit test on `can_send`.
- Edge cases: forwarding into the same chat is allowed.
- Escape handling: the window Escape shortcut is bubble-phase, so the dialog (which has focus) handles it first. No change.

## 4. Pinned message bar

- TDLib:
  - `get_chat_pinned_message(chat_id: i64, client_id) -> Result<Message, Error>`; 404 → no pinned message.
  - `pin_chat_message(chat_id: i64, message_id: i64, disable_notification: bool, only_for_self: bool, client_id)`, `unpin_chat_message(chat_id: i64, message_id: i64, client_id)`. Docs: allowed only if `messageProperties.can_be_pinned`.
  - Update `UpdateMessageIsPinned { chat_id, message_id, is_pinned }`.
- State: `ChatView.pinned: Option<PinnedBar { message_id: i64, text: String }>`.
  - Load in `open()` after `open_chat`: `ChatViewCmd::Pinned { chat_id, message: Option<Box<Message>> }` (404 → `None`, not a toast). Ignore the result when `self.chat_id != Some(chat_id)`.
  - Text: `td::snippet(&td::message_text(&m.content))`; title "Pinned Message".
  - `UpdateMessageIsPinned`: for the open chat, re-run `get_chat_pinned_message` (newest pinned may be another message after an unpin). One request per update; cheap and always correct. Add `Update::MessageIsPinned(_)` to the `ChatViewMsg::Td` arm in `app.rs` and to `ChatView::apply`. Also set `row.is_pinned` for the loaded row via `update_row`, so the menu flips Pin/Unpin.
- UI: a bar between the header and the message list.
  - Place it as a second `add_top_bar` under the search bar in the `ToolbarView` (`gtk::Box`: accent left border via a `pinned-bar` CSS class using `var(--accent-bg-color)`, two labels: caption-heading "Pinned Message", caption dim snippet; the whole bar is a flat `gtk::Button`).
  - `#[watch] set_visible: model.pinned.is_some() && model.page() == "chat"`. Visibility changes only at chat open and pin updates, not per scroll frame.
  - Click → `ChatViewMsg::JumpToPinned` → existing `self.jump_to(message_id, &sender)` (the same path the search result uses: `reset_history` + `request_history` around the id). It also hides the jump-to-latest state correctly because `jump_to` sets `has_newer` in `show_around`.
  - If the pinned message is already loaded, scrolling to it would be cheaper, but there is no scroll-to-row helper; `jump_to` is reused as asked.
- Menu items: `Pin` / `Unpin` in `fill_message_menu`, targets `msg.pin(id)` / `msg.unpin(id)` (new `MESSAGE_ACTIONS` entries, new `ChatViewMsg::Pin(i64)` / `Unpin(i64)`).
  - `MessageRow` gets `is_pinned: bool` (from `message.is_pinned`) and `can_pin: bool` (from `store.can_pin(chat)` in `build_row`).
  - `Store::can_pin(chat)`:
    - Private / Secret: `true` (`only_for_self` stays `false`, so it pins for both sides, like Telegram's default).
    - BasicGroup / Supergroup (not channel): `Creator` → true; `Administrator` → `rights.can_pin_messages`; `Member` → `chat.permissions.can_pin_messages`; `Restricted` → its `permissions.can_pin_messages`; otherwise false.
    - Channel: `Creator` → true; `Administrator` → `rights.can_edit_messages` (TDLib documents `can_pin_messages` as groups only); else false.
  - Pin call: `pin_chat_message(chat_id, id, false, false)`. Toast on error only; success has the bar as feedback.
- Edge cases: a message deleted while pinned arrives as `UpdateMessageIsPinned` or `DeleteMessages`; also re-fetch on `DeleteMessages` for the open chat when the deleted id equals `pinned.message_id`. Service message "pinned a message" is already a one-line text in `td::message_text`. Rows built before the group status update arrived keep a stale `can_pin` until reopened (accepted; statuses arrive before the chat in practice).

## 5. Chat actions in the list

- TDLib:
  - `toggle_chat_is_pinned(chat_list: ChatList, chat_id: i64, is_pinned: bool, client_id)`, list `ChatList::Main`. Server limit (`pinned_chat_count_max`, 5 free / more with Premium): error → toast, message from TDLib.
  - `set_chat_notification_settings(chat_id: i64, notification_settings: ChatNotificationSettings, client_id)`. Mute: copy the current settings, `use_default_mute_for = false`, `mute_for = i32::MAX` (TDLib treats more than 366 days as forever). Unmute: `use_default_mute_for = false`, `mute_for = 0` (`true` would fall back to the account default, which can itself be muted). Saved Messages cannot be changed (TDLib error → toast).
  - `toggle_chat_is_marked_as_unread(chat_id: i64, is_marked_as_unread: bool, client_id)`. "Mark as Unread" when `unread_count == 0 && !is_marked_as_unread`. "Mark as Read" when `unread_count > 0 || is_marked_as_unread`: `toggle(false)` plus `view_messages(chat_id, vec![last_message.id], None, true)` to clear real unread (as the open-chat path does with `mark_read`).
  - `add_chat_to_list(chat_id: i64, chat_list: ChatList, client_id)`: `Archive` to archive, `Main` to unarchive. TDLib removes it from the other list itself and sends `updateChatPosition` for both lists.
- Chat list row (`chat_list.rs`):
  - `ChatRow` gets `is_pinned: bool`, `is_unread_mark: bool`. `is_muted` already exists.
  - Row widgets: a small icon box next to the date/badge: `gtk::Image` `view-pin-symbolic` (pinned, only when no unread badge, like Telegram), `audio-volume-muted-symbolic` after the title (muted). Both `pixel_size 12`, `dim-label`. Created in `setup`, only `set_visible` in `bind`.
  - A manually marked-unread chat (`unread_count == 0`, `is_marked_as_unread`) shows the badge as an empty dot: set badge label to `" "`-width circle through a `dot` CSS class (min-width 10px). Muted → existing grey style.
- Context menu on rows: right click or long press on the row root, a `gio::Menu` refilled in `bind` (same pattern as `message_row.rs`: `add_context_menu`, `popup_menu`; extract them into a shared helper if reuse is cleaner than duplicating ~40 lines). Items target `chat.<action>(chat_id)`: `chat.pin`, `chat.mute`, `chat.read`, `chat.archive`. Labels: "Pin" / "Unpin", "Mute" / "Unmute", "Mark as Read" / "Mark as Unread", "Archive" / "Unarchive".
  - The `chat` action group is inserted on the `ChatList` root in `init` (`root.insert_action_group("chat", ...)`, same as `msg` in `ChatView`), mapping to new `ChatListMsg::{Pin, Mute, MarkRead, Archive}(i64)`.
  - The popover is created per right click, so the per-row menu cost is paid only on use, not at bind (bind only refills the model).
- Archive access (minimum, see Open question 1): a stateful boolean action `win.archived` (initial state `false`), added to the primary menu as `menu.append(Some("Archived Chats"), Some("win.archived"))`; GTK renders it as a check item. It is created in `add_actions` next to the table loop, not in `ACTIONS` (that table holds stateless `fn() -> AppMsg` actions and feeds the shortcuts dialog; this one has no accel). `activate` toggles the state and emits `AppMsg::SetArchive(bool)` → `ChatListMsg::SetArchive(bool)`. `ChatList` gets `showing_archive: bool`.
  - `build_row` uses `td::list_order(chat, &list)` instead of `main_list_order`; a row exists only if its order in the *shown* list is non-zero.
  - Toggling clears the list and rebuilds from `store.chats` (iterate all chats, `mark_dirty` each) and calls `load_chats(Some(Archive), CHATS_PAGE_SIZE)` for the first page; `load_more` uses the shown list; `has_all_chats` resets per list.
  - The header title follows the state: `adw::WindowTitle` gets `#[watch] set_title: if model.showing_archive { "Archived Chats" } else { "Chats" }`. The way back is unchecking the same menu item; no second item and no menu rebuild.
  - The action state is the single source of truth for the checkmark; `ChatList` keeps its own `showing_archive` copy for `build_row`. Log out (`ChatListMsg::Clear`) resets both (`set_state(false)` on the action).
  - `notify()` already skips archived chats by `main_list_order == 0`; unchanged.
- Updates: `ChatPosition` (pin / archive), `ChatNotificationSettings` (now `Some`), `ChatIsMarkedAsUnread`, `ChatAddedToList` / `ChatRemovedFromList` all mark the row dirty through the existing coalesced flush. Selection restore by id is already in `refresh_row`.
- Edge cases: archiving the open chat: the row disappears; `open_chat_id` stays, the chat pane stays open (like Telegram desktop). Pinned chats sort first through TDLib's `order`, no client-side sort change. Muted + unread: grey badge (already styled). Marking Saved Messages muted: TDLib error → toast.

## Order of implementation

1. Cross-cutting `Store` / `route` changes (small, no UI).
2. Feature 5 without the archive view (pin / mute / read / archive actions, icons), since it only touches `chat_list.rs`.
3. Feature 2 (drafts): `ChatRow` preview plus `ChatView` save and restore. Feature 1 depends on the restore guard, so do it in the same pass.
4. Feature 1 (typing).
5. Feature 3 (forward + bubble line + dialog).
6. Feature 4 (pinned bar + Pin / Unpin).
7. The Archived Chats view (last: it changes list loading and is the only part that touches `load_more`).
8. Update `CLAUDE.md` of ggram:
   - Scope: add own typing status, drafts, forward, pinned message bar, chat list actions (pin, mute, read/unread, archive).
   - Layout: add `src/forward_dialog.rs` (chat picker for forward) and mention `msg.*` / `chat.*` actions in the `message_row.rs` / `chat_list.rs` rows.
   - How data flows: drafts are saved in `ChatView::close()` (awaited before TDLib `close` on quit) and restored in `open()` from `Chat.draft_message`; `Store` keeps the draft for the list preview only; the pinned bar loads in `open()` and reloads on `updateMessageIsPinned`.

One session implements the steps sequentially in this order.

## Tests (`make check`)

- Unit tests next to the code: `can_pin` over status combinations, `td::snippet` use for the draft preview, forward-origin name resolution, typing throttle logic (extract the decision into a pure fn `should_send_typing(last: Option<Instant>, now, is_empty, is_editing)`).
- No TDLib-dependent test.

## Benchmark risks (`make bench`: resize p95 ≤ 4 ms, breakpoint and chat opening p95 ≤ 16 ms)

- Each added row widget (two icons in `ChatRow`, one label in `MessageRow`) is measured for up to 205 live rows on every width change. Keep them single-line, `set_visible(false)` when unused, no wrapping. A hidden widget costs almost nothing in measure; the forward label must stay `set_single_line_mode` + ellipsize + `td::snippet`.
- `ChatRow` sidebar is fixed 320 px, so the extra icons do not trigger re-measure on resize.
- Pinned bar: a new top bar changes the `ToolbarView` height when it shows or hides. It must not toggle on scroll or on resize, and not animate (no opacity animation on large widgets). Reveal at chat open: the bar appears with the first history page, so it can cost one relayout; check the "open chat" scenario. `bench.rs` has no pinned message, so the bench will not exercise it; add `pinned: Some(..)` to one synthetic chat only if the p95 is in doubt.
- Draft restore in `open()` runs `set_text` once: the text view re-lays out once, outside the history splice. Nothing per row.
- `ChatList` flush rate: more `Changed` sources (draft, mute, unread mark) all go through the existing idle coalescing; no new immediate row rebuilds.
- Archive view toggle rebuilds up to `n` rows by `mark_dirty` once; run it outside the bench path.
- Re-run `make bench` after steps 2, 3 and 5 (they touch row widgets) and `GGRAM_BENCH=cross make bench` once at the end.

## Open questions

Decisions relayed by the `impla-rs-1a` session, not yet confirmed by the user: 1A, 2A, 3B, 4A, 5A, 6A, 7B, 8A. Only 3B and 7B differ from the defaults and are applied above.

1. How to open the archive? A) "Archived Chats" item in the primary menu that switches the list to the archive, with a "Chats" item to switch back (default) · B) archive row at the top of the main list like Telegram (more code: a synthetic row) · C) no archive view, only the Archive action with a toast "Chat archived" and no way back
2. Draft with a reply: restore the reply bar? A) yes, load the replied message by id and show the bar (default) · B) restore text only, drop the reply
3. Forward picker: hide chats where the user cannot send? A) show all main-list chats, TDLib errors become a toast (default) · B) filter by `can_send` (needs the group status work from feature 4 plus channel rules)
4. Forward: one message at a time? A) yes, a single message from the context menu (default) · B) multi-select in the dialog's source side (no message selection UI exists yet)
5. Mute duration? A) "Mute" mutes forever, "Unmute" resets (default) · B) a submenu with 1 hour, 8 hours, 2 days, Forever
6. Pin in private chats: pin for both sides? A) both (`only_for_self = false`, default) · B) ask "Also pin for <name>" in an AlertDialog
7. Draft stored as raw text (no entities)? A) raw text, formatting source stays editable (default) · B) parse Markdown into entities before saving, so other Telegram clients see the formatting
8. "Mark as Read" for a chat with unread messages: also clear the real unread count? A) yes, `view_messages` on the last message plus `toggle(false)` (default) · B) only clear the manual unread mark

## Deviations found while implementing

- Quit: the message is `ChatViewMsg::FlushDraft` (not `SaveDraftAndClose`); `ChatView` answers with `ChatViewCmd::DraftSaved` → `ChatViewOutput::DraftSaved` → `AppMsg::DraftSaved`, which spawns the TDLib `close`. The `QUIT_TIMEOUT` timer starts at the quit request.
- The typing guard is `is_setting_text: Rc<Cell<bool>>`, set around every programmatic composer change (`set_composer_text`), not only draft restore. Otherwise the `set_text("")` of `close()` queued a `ComposerChanged` that fired after the next chat restored its draft and reported typing there. `send` and `start_edit` cancel typing explicitly.
- `ChatViewMsg::ComposerChanged` returns before `update_view` (like `Scrolled`): a keystroke changes no view state.
- A chat action failure goes through `ChatListMsg::Failed` → `ChatListOutput::Toast`; forward success uses `ChatViewCmd::Notice`.
- `add_context_menu` in `message_row.rs` is `pub` and the chat rows reuse it (no new module).
- `td::is_pinned(chat, list)` and `td::list_order(chat, list)` take the shown list, because the archive view needs them.
- An empty text draft with only a reply clears the draft (`draft_change`); Telegram keeps reply-only drafts.
- Not verified at runtime (no login in the container): every TDLib call and GTK popover; only `make check` and `make bench` ran.

## Several pinned messages

- `load_pinned` calls `search_chat_messages(chat_id, None, "", None, 0, 0, PINNED_LIMIT = 100, Some(SearchMessagesFilter::Pinned))` instead of `get_chat_pinned_message`; the result is newest first.
- `Pinned { messages: Vec<(id, snippet)>, index }`. The bar title is "Pinned Message", or "Pinned Message #N" with several, N counted from the oldest (`pinned_title`).
- A click jumps to the current message, then `index` moves to the next older one, and wraps to the newest after the oldest (`next_pinned_index`). The bar does not follow scrolling.
- `updateMessageIsPinned`, and `DeleteMessages` with a pinned id, reload the list; the index stays on the same message if it is still pinned, else goes to the newest. An empty list hides the bar.

## Pinned bar like Unigram

- Layout: 48 px bar, 12 px left padding, 1 px bottom border (`--border-color`): segment line (`gtk::DrawingArea` 3x36, cairo, accent colour from `widget.color()`, current segment full, others alpha 0.3, oldest on top), the message button, a flat circular button at the end.
- Geometry is the pure `pinned_segments(count, current)`: up to three segments fill 36 px; four or more are 12 px with 3 px gaps, scrolled so the current one is centered, clamped to the line. `sync_pinned` stores (position, count) in a shared cell and calls `queue_draw` only when it changed; it also refills the bar's context menu. Nothing calls it from scrolling.
- Title: "Pinned Message" for one message and for the newest; "Pinned Message #N" for older ones, N from the oldest (#1).
- Right button: one message → "Unpin Message" (close icon): `AlertDialog` then `unpin_chat_message`; if the user can't pin → hides the bar until the chat is opened again. Several → "Pinned Messages" (`view-list-symbolic`): a popover built on open (max 400 px, scrolls); a row jumps and sets the index to that message.
- Context menu (shared `add_context_menu`): can pin → "Unpin Message" / "Unpin All Messages" (`unpin_all_chat_messages` after a confirmation); else "Hide Pinned Message(s)".
- Deviation: the one-message button tooltip reads "Hide Pinned Message" when the user can't pin, so it doesn't promise an unpin.
