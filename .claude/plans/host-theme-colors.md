# Light theme under a dark host GTK theme: libadwaita's named colours from our tokens

The user runs the AppImage with the host theme Colloid-Dark (`gsettings` `gtk-theme` is `Colloid-Dark`, `~/.themes/Colloid-Dark`, and its libadwaita stylesheet in `~/.config/gtk-4.0/gtk.css`) and the desktop in light mode. In ggram's light theme the sidebar's chat titles, the "ggram" header title and the search placeholder are white on the light background.

## Cause

- Colloid paints containers with libadwaita's old named colours, not with the CSS variables:
  - `.sidebar-pane { color: @sidebar_fg_color }`
  - `.content-pane .sidebar-pane { color: @secondary_sidebar_fg_color }`
  - `toolbarview > .top-bar.raised { color: @headerbar_fg_color }`
  - `.background { color: @window_fg_color; background-color: @window_bg_color }`
  - 45 uses in the user's `gtk.css` alone.
- Colloid-Dark defines those names as dark-theme values: `@define-color sidebar_fg_color #FFFFFF`, `window_bg_color #2C2C2C`, and so on.
- `data/base.css` maps only libadwaita's variables (`--sidebar-fg-color: var(--fg)` …) onto our tokens. It sets no `color` on `.sidebar-pane`. So a label that inherits its colour, like the chat title (`heading`), the header title or the search placeholder, gets the theme's white. Labels with their own colour (`dim-label`, times, tabs) stay correct, which is exactly the user's screenshot.

Reproduced in the container: the bench mounts `~/.themes/Colloid-Dark` and the user's `gtk.css` and runs with `GTK_THEME=Colloid-Dark`.
- In the light shots, the chat header title is white on white, the sidebar is dark, and the rail's active label is invisible.
- Two findings, checked with a temporary change to `base.css` (since reverted):
  - `@define-color headerbar_fg_color #ff0000` in our stylesheet turned the header title and buttons red. GTK resolves a named colour from the highest-priority provider that defines it, so our definitions win over the theme's.
  - `@define-color sidebar_fg_color var(--sidebar-fg-color)` is rejected ("Expected a valid color"). A named colour must be a literal (or another named colour), not a variable.
- libadwaita 1.10 itself defines its named colours as literals, with the dark ones inside `@media (prefers-color-scheme: dark) { @define-color … }`.

## Decision

- **New stylesheet `data/theme-colors.css`.** It is joined into `STYLES` in `main.rs` (one more `include_str!` line, after `base.css`).
  - It defines libadwaita's named colours with our tokens' hex values from `base.css`: light at the top level, dark inside `@media (prefers-color-scheme: dark)`.
  - Its one-line header says why it exists: host themes paint with named colours, and `@define-color` takes no `var()`.
  - Names and their tokens (light / dark values from the `:root, window` / `window.dark` blocks):

    | Named colours | Token |
    |---|---|
    | `window_bg_color`, `dialog_bg_color`, `headerbar_backdrop_color` | `--window-bg` |
    | `view_bg_color` | `--view-bg` |
    | `headerbar_bg_color` | `--headerbar-bg` |
    | `sidebar_bg_color`, `sidebar_backdrop_color` | `--sidebar-bg` |
    | `secondary_sidebar_bg_color`, `secondary_sidebar_backdrop_color` | what the profile panel shows today (check `profile.css` and plain `make shots`) |
    | `card_bg_color`, `thumbnail_bg_color` | `--card-bg` |
    | `popover_bg_color` | `--popover-bg` |
    | `window_fg_color`, `view_fg_color`, `headerbar_fg_color`, `headerbar_border_color`, `sidebar_fg_color`, `secondary_sidebar_fg_color`, `card_fg_color`, `dialog_fg_color`, `popover_fg_color`, `thumbnail_fg_color` | `--fg` |
    | `shade_color`, `headerbar_shade_color`, `headerbar_darker_shade_color`, `sidebar_shade_color`, `sidebar_border_color`, `secondary_sidebar_shade_color`, `secondary_sidebar_border_color`, `card_shade_color`, `popover_shade_color` | `--border` |
    | `destructive_bg_color`, `error_bg_color` | `--destructive-bg` |
    | `destructive_fg_color`, `error_fg_color` | `#ffffff` (as `--destructive-fg-color` in `base.css`) |
    | `destructive_color`, `error_color` | `--error` |
    | `success_color` | `--success` |

  - `warning_*`, `success_bg_color`, `success_fg_color` and `scrollbar_outline_color` have no token and stay undefined here.
- **Accent names.** `accent_bg_color`, `accent_fg_color` and `accent_color` follow the accent setting, so `features/settings/appearance.rs` writes them into `ACCENT_PROVIDER` next to the accent variables:
  - `accent_bg_color` = the accent's `a`;
  - `accent_fg_color` = `#ffffff` (`--accent-on`);
  - `accent_color` = the `light` value, and the `dark` value inside `@media (prefers-color-scheme: dark)`.
- **The media query follows the app's theme, not the desktop.** Our two providers (the `STYLES` provider of `main.rs` and `ACCENT_PROVIDER`) get `set_prefers_color_scheme(InterfaceColorScheme::Dark | Light)` (GTK 4.20, `gtk4` 0.11 `v4_20`, which relm4's `gnome_50` enables).
  - The value is set from `adw::StyleManager::is_dark()` at startup.
  - It is updated in the same `connect_dark_notify` as the `dark` class (`track_dark_style` in `app/mod.rs`), so a theme forced in Settings switches the named colours too.
  - The `STYLES` provider is kept where `track_dark_style` can reach it (a `thread_local!` like `ACCENT_PROVIDER`, or a function in `main.rs` that returns it); the coder picks the smaller change.
- **No other CSS changes.** Feature CSS keeps using the variables, and `window.dark` stays the rule for our own selectors. Named colours are the one place with a media query, because `@define-color` has no selector.
- **`make shots` with a host theme.** `HOST_THEME=<name> make shots` renders the bench under a theme from the host:
  - it mounts `~/.themes/<name>` read-only into the container's `$HOME/.themes/<name>` (`HOME` is `/tmp` in the container);
  - it mounts `~/.config/gtk-4.0` read-only into `$HOME/.config/gtk-4.0`;
  - it sets `GTK_THEME=<name>`.
  - Without `HOST_THEME` the target is unchanged. The help line of `shots` mentions the variable.
- **`CLAUDE.md` updates:**
  - Commands: `HOST_THEME=Colloid-Dark make shots`.
  - Design system bullet: libadwaita's named colours are defined in `data/theme-colors.css` from the tokens (light and `@media (prefers-color-scheme: dark)`), the accent ones in `ACCENT_PROVIDER`. Our providers' `prefers-color-scheme` follows `adw::StyleManager`, because host themes like Colloid paint containers with named colours.
  - The "Dark styles use `window.dark`" rule names this exception.
  - The `data/base.css + *.css` row lists `theme-colors.css`.

## Acceptance criteria

- `data/theme-colors.css` exists, is joined into `STYLES` right after `base.css`, and defines every name in the table above:
  - light values at the top level, dark values inside `@media (prefers-color-scheme: dark)`;
  - each value equal to its token in `base.css`.
- `ACCENT_PROVIDER` defines `accent_bg_color`, `accent_fg_color` and `accent_color` (dark `accent_color` in the media query) for the chosen accent.
- Both providers' `prefers-color-scheme` equals `adw::StyleManager::is_dark()` at startup and after every dark change. Theme System / Light / Dark in Settings switches the named colours with the rest of the window.
- `HOST_THEME=Colloid-Dark make shots` runs, and its light and dark shots look like plain `make shots` in colour. Checked on `design-size`, `chat`, `group`, `profile`, `menu-popover`, `settings`, `narrow-list` and the `login-*` shots:
  - chat titles, header titles, search placeholder and icon, rail labels, buttons and the sidebar background in the design's colours;
  - no white-on-light or dark-on-dark text.
- Plain `make shots` output is unchanged against the shots before the change.
- The shots log has no `Theme parser error`.
- `CLAUDE.md` has the updates listed in the Decision section.
- `make fmt && make fast-check` is clean, and nothing is committed.
- After the review, the coordinator rebuilds the AppImage (`make appimage`) for the user to check under the real Colloid-Dark host.
