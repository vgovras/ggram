# Visual polish outside the bubbles

Files: `chat_list.rs`, `global_search.rs`, `forward_dialog.rs`, `chat_info.rs`, `auth.rs`, `main.rs` (icon path only), `td.rs` (new block at the end of the module), `data/style.css` (new section at the end), `data/icons/` (SVG). Not touched: `chat_view.rs`, `message_row.rs`, `avatars.rs`, `bench.rs`, `app.rs`.

## What the Unigram sources say (checked)

| Hypothesis | Source | Result |
|---|---|---|
| Saved Messages: `chat.id == MyId` → `BookmarkFilled`; Replies: `chat.id == RepliesBotChatId` → `ArrowReplyFilled` | `ProfilePicture.cs:745-753` | Confirmed. Deleted user → `GhostFilled`, `ProfilePicture.cs:691,712,771` |
| Options come as updates | TDLib `updateOption`, `getOption(name)` → `OptionValue` | `my_id` and `replies_bot_chat_id` arrive as `Update::Option` after login. `app.rs` already passes unhandled updates to `Store::apply`, so no `app.rs` change is needed. |
| Identity badge priority | `IdentityIcon.cs:191-209` | Fake > Scam > Premium > Verified. Premium is hidden for the user's own chat in the list (`!chatList \|\| user.Id != MyId`). Unigram draws all four as 16 px glyphs (`Fake16`, `Scam16`, …), not text chips. |
| Mute icon size | `ChatCell.xaml:205` | `FontSize="16"`, margin `4,0,0,0`; ours is 12 px → change to 16. |
| Pin icon size | `ChatCell.xaml:281,291-295` | 16 px, margin `4,2,0,0`; ours 12 px → 16. |
| Mentions badge | `ChatCell.xaml:289-306` | `Border` 16×16, glyph `E986`, margin `4,2,0,0`. Unigram's unread badge is a `BadgeControl`; ours is 20 px min. A 16 px circle next to a 20 px counter looks off, so the mentions and reactions badges use our badge's 20 px (deviation from the xaml, as the task says). |
| Time label | `ChatCell.xaml:211-217` | `CaptionTextBlockStyle`, margin `0,0,8,3`, tertiary colour; receipts are part of it. Ours matches (caption + `dim-label`). Not changed. |
| Title row top margin 10, preview right margin 8, avatar 48 with margin `8,8,12,0` | `ChatCell.xaml:63,160,222` | Same as ours (48 px avatar, 12 px gap). Not changed. |
| Login uses a country box + phone box | `AuthorizationPage.xaml:61,70` (`CountryBox`, `PhoneTextBox`, both bound to `SelectedCountry`) | Same idea as item 4. |

Not verified: `ProfilePage.xaml` and the `PhoneTextBox` internals (the GitHub raw fetch returned nothing useful); item 5 follows the task text.

## TDLib (tdlib-rs 1.4, from generated.rs)

- `get_countries(client_id) -> Countries { countries: Vec<CountryInfo { country_code, name, english_name, is_hidden, calling_codes: Vec<String> }> }`
- `get_phone_number_info(phone_number_prefix: String, client_id) -> PhoneNumberInfo { country: Option<CountryInfo>, country_calling_code, formatted_phone_number, is_anonymous }`
- `set_chat_notification_settings(chat_id, ChatNotificationSettings, client_id)` (same call as the list's Mute; reuse its helper in `chat_list.rs` or move it to `td.rs`).
- `Update::ChatUnreadMentionCount { chat_id, unread_mention_count }`, `Update::ChatUnreadReactionCount { chat_id, unread_reaction_count }`, `Update::MessageMentionRead { chat_id, message_id, unread_mention_count }`, `Update::Option { name, value: OptionValue }`.
- `User.verification_status: Option<VerificationStatus { is_verified, is_scam, is_fake, .. }>`, `User.is_premium`, `User.r#type` (`UserType::Deleted`); `Supergroup.verification_status`. (`is_scam` / `is_fake` live in `verification_status` in this TDLib, not on the user.)

## 1. Special chats

`td.rs` end block: `Store.my_id`, `Store.replies_chat_id` (from `Update::Option`, names `my_id`, `replies_bot_chat_id`; `OptionValue::Integer`). New helper

```rust
pub enum Special { SavedMessages, Replies, DeletedAccount }
impl Store { pub fn special(&self, chat: &Chat) -> Option<Special> }
pub fn special_name(Special) -> &'static str   // "Saved Messages" / "Replies" / "Deleted Account"
pub fn special_icon(Special) -> &'static str   // user-bookmarks-symbolic / mail-reply-sender-symbolic / avatar-default-symbolic
```

Deleted account: private chat whose user has `UserType::Deleted`. Rows with a `Special` set `adw::Avatar::set_icon_name` and skip the photo (`avatars::bind(.., None)` clears it) and use `special_name` as title. The bind happens in `ChatRow::bind`, `global_search::row`, `forward_dialog.rs`, `chat_info.rs`. Search text matching in `local_matches` keeps using `chat.title`. Follow-up (not done): the chat header in `chat_view.rs` should use the same helper once the media work is merged.
`ChatRow` gets `special: Option<Special>` (computed in `build_row`), so no store access in `bind`.

## 2. Identity badge

`td.rs`: `pub enum Identity { Fake, Scam, Premium, Verified }` and `Store::identity(&self, chat, in_list: bool) -> Option<Identity>`, priority Fake > Scam > Premium (not for `my_id` when `in_list`) > Verified; users from `Store.users`, supergroups from `Store.supergroup_identity: HashMap<i64, Identity>` filled in `Update::Supergroup`. Basic groups: none.
UI: one `gtk::Image` after the title (16 px, `identity-badge` class) for verified and premium, a `gtk::Label` chip for scam and fake (`caption`, destructive colour: `--destructive-bg-color` background, `--destructive-fg-color`, radius 4). Verified uses a new `data/icons/ggram-verified-symbolic.svg` (check-in-a-seal, 16×16). Premium uses the existing `starred-symbolic`. Search path: `main.rs` adds `<data dir>/icons` next to the Adwaita folders; the container has no install step for `data/`, so the SVG is loaded from `gtk::IconTheme::add_resource_path` / a `gio::resources` bundle instead (see Open question 3). Used in `ChatRow`, `global_search::row` and `chat_info.rs`.

## 3. Mention and reaction badges

`td.rs::apply`: add `ChatUnreadMentionCount`, `ChatUnreadReactionCount`, `MessageMentionRead` (sets `chat.unread_mention_count`), each returning the chat id. `ChatRow` gets `has_mention`, `has_reaction`. Row widgets: two small labels/images before the counter: a circle with "@" (`unread-badge` shape, 20 px) and `emote-love-symbolic` in the same circle. Mention shown even when `unread_count == 0`; the row stays one line high. Muted chats: grey like the counter.

## 4. Login: country and number

`auth.rs`: on the phone step call `get_countries` once → `adw::ComboRow` with a `gtk::StringList` of `"🇺🇦  Ukraine  +380"` (flag from `country_code` regional indicators; hidden countries skipped; one calling code per row, first code only). Selecting a country puts its code in the entry's prefix. Typing a number calls `get_phone_number_info(digits)` (debounced 300 ms, stale answers ignored) → selects the matching country row and rewrites the entry text with `formatted_phone_number` (cursor kept at the end). The number sent to `set_authentication_phone_number` is digits only. QR untouched.

## 5. Chat info dialog

Rows with icons (`phone-symbolic`, `avatar-default-symbolic` for the username, `document-edit-symbolic`/`dialog-information-symbolic` for bio), each an `adw::ActionRow` with `activatable`, click copies the value and shows a toast «Copied to clipboard»; username copies `https://t.me/<name>`. Phone: `get_phone_number_info(phone)` → `"+" + formatted_phone_number` when the call succeeds. A `adw::SwitchRow` «Notifications» (on = not muted) calling `set_chat_notification_settings` with `mute_for` 0 / 2^31−1, same as the list. Badge from item 2 next to the name; members/subscribers from `Store::chat_subtitle`. The dialog has no toast overlay today: wrap the content in `adw::ToastOverlay` inside the dialog.

## 6. List row typography

Only explicit differences from `ChatCell.xaml`: mute icon 12 → 16 px (`:205`), pin icon 12 → 16 px (`:281-295`). Everything else matches. Receipts keep the time label's colour.

## Edge cases

- `Update::Option` for `my_id` can arrive after the first rows are built: the handler returns `None`, so also mark the own chat dirty (`Store::apply` returns `my_id`).
- Special icons must not be overwritten by a late photo callback: `avatars::bind(None)` resets the bound file id first.
- The row's `PartialEq` is by id only; `set_row` rebuilds on change, so no stale badges.
- Country list is fetched once per login step; offline → the combo stays empty and the plain entry still works.
- `get_phone_number_info` is rate-free but returns an error for an empty prefix: skip it below 1 digit.

## Open questions

1. Scam/Fake: text chip as the task says (default) · B) 16 px icon like Unigram's `Scam16`/`Fake16`
2. Mention/reaction badge size: A) 20 px like our counter (default) · B) 16 px like the xaml
3. Where does the verified SVG live? A) embed with `gio::Resource` compiled from `data/` in `build.rs` (default, works in AppImage too) · B) install under `share/icons` and add the path in `main.rs`
4. Country combo: A) one row per country with the first calling code (default) · B) one row per calling code
