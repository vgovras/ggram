# App icon: the paper plane from `telegram-gnome(1).svg`

Replace ggram's app icon with `/home/viacheslav/Downloads/telegram-gnome(1).svg` (512×512: a rounded blue square with a gradient and a white paper plane with a soft shadow).

## Change

- Copy `/home/viacheslav/Downloads/telegram-gnome(1).svg` over `data/dev.ggram.Ggram.svg`, byte for byte.
- `data/dev.ggram.Ggram.desktop` (`Icon=dev.ggram.Ggram`) and `scripts/appimage.sh` (`--icon-file data/dev.ggram.Ggram.svg`) keep the same name, so they stay unchanged.

## Rendering

The file uses `<rect rx>`, `linearGradient` and a `feDropShadow` filter. GTK's path-only limit applies to the symbolic icons (`data/icons/ggram-*-symbolic.svg`), not to a full-colour app icon: librsvg / glycin draws that, and it supports all three. `rsvg-convert` renders the file correctly at 256 and 32 px.

## Out of scope

- The About dialog keeps `application_icon("ggram-chats-symbolic")`.
- The dev build (`make run`) still installs no app icon. Only the AppImage and the desktop entry use it.

## Acceptance criteria

- `cmp data/dev.ggram.Ggram.svg "/home/viacheslav/Downloads/telegram-gnome(1).svg"` reports no difference.
- `data/dev.ggram.Ggram.desktop` and `scripts/appimage.sh` are unchanged.
- No other file changes, and nothing is committed.

## Parts

- [x] [1] Replace the app icon
  - File: `data/dev.ggram.Ggram.svg`: overwrite it with `/home/viacheslav/Downloads/telegram-gnome(1).svg`, byte for byte.
  - Done when `cmp data/dev.ggram.Ggram.svg "/home/viacheslav/Downloads/telegram-gnome(1).svg"` reports no difference and no other file changed.
