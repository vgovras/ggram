<p align="center">
  <img src="data/dev.ggram.Ggram.svg" width="128" height="128" alt="ggram icon">
</p>

<h1 align="center">ggram</h1>

<p align="center">
  <b>A native Telegram client for GNOME</b><br>
  Rust · GTK 4 · libadwaita · TDLib
</p>

<p align="center">
  <img alt="Rust 2024" src="https://img.shields.io/badge/Rust-2024-dea584?logo=rust&logoColor=white">
  <img alt="GTK 4.24" src="https://img.shields.io/badge/GTK-4.24-4a86cf?logo=gtk&logoColor=white">
  <img alt="libadwaita 1.10" src="https://img.shields.io/badge/libadwaita-1.10-3584e4?logo=gnome&logoColor=white">
  <img alt="TDLib 1.8.61" src="https://img.shields.io/badge/TDLib-1.8.61-26a5e4?logo=telegram&logoColor=white">
  <img alt="Status: proof of concept" src="https://img.shields.io/badge/status-proof%20of%20concept-orange">
</p>

<p align="center">
  <img src="docs/screenshots/chat-light.png" alt="The main window: chat list with folder tabs, an open chat with a pinned message, reactions and a photo">
</p>

ggram is a proof of concept of a Telegram desktop app that feels at home on GNOME. It
follows the idea of [Unigram](https://github.com/UnigramDev/Unigram) (C# and TDLib on
Windows) and rebuilds it with Rust, GTK 4 and libadwaita: Elm-style components with
[relm4](https://relm4.org), the official TDLib underneath, and a custom design system
on top of libadwaita.

> [!NOTE]
> ggram is not an official Telegram app. Every screenshot here shows synthetic data from
> the built-in benchmark (`make shots`), not a real account.

## Features

**Log in**
- QR code from another device, with a countdown to the next link
- Phone number → code → two-step password, SMS resend and Change Number
- Interface language switch right on the login page

**Chats**
- Live chat list with profile photos, typing dots, online status and read receipts
- Folder tabs with unread counts, an Archived Chats view
- Pin, mute, mark as read or unread, archive
- Global search with filter tabs: Chats, Messages, Media, Links, Files, Voice
- Contacts page and a New Group dialog
- Reopens the last chat at startup
- Floating glass chat header, Telegram-style bubble tails, photo thumbnails in the chat list

**Messages**
- History with scroll-up loading, day separators and sender grouping
- Formatted text with links; sending with Markdown
- Reply, edit, copy, forward, delete with a 5 s Undo, retry of failed messages
- Emoji reactions, multi-select with bulk actions, the pinned message bar
- Drafts saved and restored per chat, an emoji picker

**Media**
- Photos, videos and GIFs with a gallery viewer ("N of M", previous and next)
- Stickers, documents and audio cards, voice notes with a waveform
- Recording voice messages (GStreamer, Ogg Opus)
- Attachment preview with a caption and Compress Image

**Desktop**
- Profile side panel with shared Media, Files, Links and Voice
- Desktop notifications
- Adaptive layout down to 360 × 294: a floating tab bar
- Light and dark themes, five accent colours, chat wallpaper
- English and Ukrainian
- Packaged as an AppImage

Calls, secret chats, albums, animated stickers, GIF autoplay and link previews are out of
scope.

## Screenshots

<table>
  <tr>
    <td width="50%"><img src="docs/screenshots/chat-dark.png" alt="Dark theme: the hike conversation with a photo, reactions, a voice note and a sticker"></td>
    <td width="50%"><img src="docs/screenshots/group.png" alt="A group chat with sender names, photo avatars and a photo"></td>
  </tr>
  <tr>
    <td align="center">Dark theme</td>
    <td align="center">Group chat</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/screenshots/settings.png" alt="Settings: theme, accent colour and chat wallpaper"></td>
    <td width="50%" align="center"><img src="docs/screenshots/message-menu.png" width="284" alt="Message menu with a quick reaction row"></td>
  </tr>
  <tr>
    <td align="center">Settings</td>
    <td align="center">Message menu with quick reactions</td>
  </tr>
</table>

### Log in

<table>
  <tr>
    <td width="33%"><img src="docs/screenshots/login-qr.png" alt="Log in by QR code"></td>
    <td width="33%"><img src="docs/screenshots/login-phone-dark.png" alt="Log in by phone number, dark theme"></td>
    <td width="33%"><img src="docs/screenshots/login-code.png" alt="Entering the login code"></td>
  </tr>
  <tr>
    <td align="center">QR code</td>
    <td align="center">Phone number</td>
    <td align="center">Code</td>
  </tr>
</table>

### Narrow windows

<table>
  <tr>
    <td width="25%"><img src="docs/screenshots/mobile-login.png" alt="Login page in a narrow window"></td>
    <td width="25%"><img src="docs/screenshots/mobile-chats.png" alt="Chat list with the bottom bar"></td>
    <td width="25%"><img src="docs/screenshots/mobile-chat.png" alt="An open chat in a narrow window"></td>
    <td width="25%"><img src="docs/screenshots/mobile-settings.png" alt="Settings in a narrow window"></td>
  </tr>
</table>

## Build and run

Everything builds and runs inside a Podman container (Fedora 45, the GNOME 50 stack), so
the host needs only:

- Podman with `podman compose`
- `make`
- a Wayland session (the window opens on the host)

The app needs your own Telegram API credentials from
[my.telegram.org/apps](https://my.telegram.org/apps); `.env.example` lists the keys. They
are baked in at build time. Without them the app still builds and shows an error at login.

```sh
make build      # build the dev image
make run        # build and start ggram
make appimage   # release build: dist/ggram-x86_64.AppImage
```

<details>
<summary>More commands</summary>

| Command | What it does |
|---|---|
| `make fast-check` | rustfmt check and clippy with `-D warnings` |
| `make fmt` | Format the code |
| `make shots` | Screenshots of the benchmark window in `build/shots` |
| `make bench` | Layout benchmark on a headless Weston: p50 / p95 / max layout time per frame |
| `make icons` | Regenerate the symbolic icons from the design |
| `make pot` / `make po` | Update the translation template / compile the catalogs |
| `make shell` | Shell in the container |
| `make clean` | Remove containers and volumes, including the login session |

</details>

### AppImage

- Check the download with `sha256sum -c ggram-x86_64.AppImage.sha256`.
- Update with [Gear Lever](https://github.com/mijorus/gearlever) or [AppImageUpdate](https://github.com/AppImageCommunity/AppImageUpdate): they download only the changed parts of the latest release. ggram does not update itself.
- The bundled libraries (GTK, GStreamer, OpenSSL, FFmpeg) get security fixes only when the AppImage is rebuilt.
- The AppImage bundles GPL-3.0 code, so whoever publishes it must also offer the matching source (GPL section 6).
- The bundled Cisco OpenH264 is covered by Cisco's patent licence only when downloaded from Cisco. Publishing the AppImage widely needs an AVC licence or a build without it.

## Stack

| Part | Version |
|---|---|
| Rust | edition 2024 |
| [relm4](https://relm4.org) | 0.11 (`libadwaita`, `gnome_50`) |
| [tdlib-rs](https://github.com/FedericoBruzzone/tdlib-rs) | 1.4, TDLib 1.8.61 linked statically |
| GTK / libadwaita | 4.24 / 1.10 |
| GStreamer | 1.28, for voice notes and video |

## How it works

```mermaid
flowchart LR
    TD["TDLib"] -->|updates| RX["receive thread"]
    RX --> Router["App::route"]
    Router --> Store[("Store")]
    Router --> Sidebar["Sidebar: chat list"]
    Router --> Chat["ChatPage: history, composer"]
    Router --> Auth["AuthPage"]
    Sidebar & Chat & Auth -->|"requests"| TD
```

- One thread reads TDLib updates; `App::route` hands each one to the feature that owns it.
- `Store` caches chats, users, folders and typing actions; features read from it.
- Photos and thumbnails download lazily, only for rows on screen, and decode off the main
  thread.
- Smoothness is measured: `make bench` resizes the window, opens chats and switches
  folders on real widgets, and the layout has to stay within 4 ms per frame on resize.

The code lives in `src/app` (window and routing), `src/features` (one folder per
feature), `src/components` (shared widgets), `src/modules` (domain logic) and `src/libs`
(TDLib, recorder, formatting). The design system, mockups and review renders are in
[`docs/design`](docs/design).

## Translations

The interface is in English and Ukrainian (`po/uk.po`). Every user-visible string goes
through gettext; `make pot` updates the template and `make po` compiles the catalogs.

## License

ggram is free software under the [GNU GPL v3 or later](LICENSE).
