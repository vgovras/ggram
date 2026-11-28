# Design handoff (telegram-gtk-design.zip)

Source: `telegram-gtk-design.zip` in the repo root, unpacked to `/tmp/ggram-design` (`HANDOFF.md`, `design-system/`, `mockups/*.dc.html` — HTML references, not code). Unpack again with `unzip -o telegram-gtk-design.zip -d /tmp/ggram-design` if missing.

## Decisions

1. Calls, incoming call, call history, stories: skipped (no tgcalls in the TDLib build; stories are a product of their own). Stay out of scope.
2. Language: English source strings in Header Case, written so gettext can wrap them; Ukrainian translation in P15.
3. Tokens: the design through libadwaita variables (no hex in widgets); spacing on 4/8/12/16; bubble radius 15, cards 12. The fixed `#1c71d8` accent is only the default of the accent override setting (P11).
4. Extras: folder tabs yes; rail + Contacts + Settings yes; profile as a right panel yes (second `AdwOverlaySplitView`, the dialog stays for narrow windows).
5. Keep `AdwOverlaySplitView` and fixed widths: sidebar 56 px rail + 320 px list = 376 px; collapse at 680sp (376 + the chat pane's 304 px minimum). No `AdwNavigationSplitView`, no `AdwSidebar`, no `AdwActionRow:body` (libadwaita 1.11).
6. Budget: every phase holds `make bench` layout p95 ≤ 4 ms resize / ≤ 16 ms breakpoint or chat opening, or does not make them worse than before the phase. Wallpaper is one pre-rendered texture, no blur; static bubble gradient; animations only on small widgets and off when `gtk-enable-animations` is false. Product name stays ggram; no Telegram logo, no `tg-placeholder.png`.

## Phases

| # | Work | Size | Status |
|---|---|---|---|
| P1 | Tokens and strings: design look via Adwaita variables (`data/base.css`, feature CSS), outgoing bubble gradient from accent shades, "ggram" texts | S | done |
| P2 | Bubbles: edited mark, failed state + Retry (`resendMessages`), empty-chat greeting 👋 | M | done |
| P3 | Typing dots, send spring animation, skeleton rows instead of the spinner, delete with Undo toast (delayed `deleteMessages`) | M | done |
| P4 | Login polish: QR numbered steps + countdown, SMS resend timer (`resendAuthenticationCode`) | S | done |
| P5 | Reactions: strip under the bubble, reaction row in the context menu (`getMessageAvailableReactions`, `addMessageReaction`, `removeMessageReaction`, `updateMessageInteractionInfo`) — `features/reactions/` | M | done |
| P6 | Multi-select with bulk forward / copy / delete — `features/chat/selection/` | M | done |
| P7 | Attachment preview with compress toggle; media viewer "1 of N" + caption | M | done |
| P8 | Global search filter tabs (Chats / Messages / Media / Links) via `searchMessages` filters | S | done |
| P9 | Folder tabs (`updateChatFolders`, `ChatList::Folder`) — `features/sidebar/folders/`; bench folder switch | M | done |
| P10 | Rail (Chats / Contacts / Settings), Contacts screen (`getContacts`, `searchContacts`), New group dialog (`createNewBasicGroupChat`) | L | done |
| P11 | Settings: theme, accent override, notifications, privacy, sessions, folders, language — `features/settings/`, `modules/preferences.rs` | L | done |
| P12 | Wallpaper (gradient + our own pattern, pre-rendered texture) and translucent header | M | done |
| P13 | Profile right panel with Message / Mute and shared media tabs (`searchChatMessages` filters) — `features/profile/` | L | done |
| P14 | Voice recording (GStreamer → Opus, `inputMessageVoiceNote`); Dockerfile + AppImage | L | done |
| P15 | i18n: gettext, `po/uk.po` from the mockups' Ukrainian texts | M | done |

Each phase: `make check` clean, `make bench` compared with the previous phase, AGENTS.md updated (scope, layout table, rules), one commit on `main`.
