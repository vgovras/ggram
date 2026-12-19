# Narrow light window under Colloid: our `floating-bar` class collides with the theme

In a narrow window (collapsed sidebar, bottom bar) with the light theme, the AppImage under the user's Colloid `~/.config/gtk-4.0/gtk.css` shows white chat titles, header title, icons and search placeholder. The sidebar also gets a 6 px inset, rounded corners and a shadow.

## Cause

- `Sidebar` (`src/features/sidebar/mod.rs:106`) sets the style class `floating-bar` on its root `gtk::Overlay` while collapsed.
- `floating-bar` is Nautilus's status bar class, and Colloid styles it:
  - `.floating-bar { margin: 6px; border-radius: 6px; background-color: @accent_bg_color; color: @accent_fg_color; box-shadow: … }`;
  - `.floating-bar button { min-height: 24px; min-width: 24px; padding: 0; border-radius: 9999px }`.
- Our `sidebar.css` overrides only the background. So the whole collapsed sidebar inherits `@accent_fg_color` (white). The dim, accent and badge labels keep their own colours. In the dark theme white text is expected, so the bug only shows in light.
- Checked in the container with the user's `gtk.css` mounted and a temporary light 420 px shot:
  - the wide window is correct;
  - the narrow one reproduces the user's screenshot;
  - overriding `@accent_fg_color` turns exactly those labels red, and none of the other named colours does;
  - without the user's `gtk.css` the narrow light shot is correct.
- The earlier plan `host-theme-colors.md` covers a different case: a theme loaded through `GTK_THEME`. The AppImage on the host only gets the user's `gtk.css`, and wide windows are fine there. That plan is not needed for this bug.

## Decision

- Rename our class to one no theme styles: `floating-bar` → `collapsed-sidebar`. Change these three places, nothing else:
  - `src/features/sidebar/mod.rs:106` (`set_css_classes`);
  - `src/features/sidebar/sidebar.css`: `.floating-bar listview` → `.collapsed-sidebar listview`;
  - `src/features/sidebar/sidebar.css`: `.floating-bar` → `.collapsed-sidebar`.
- Keep the rule comments: they describe the floating bottom bar, not the class name.
- **`CLAUDE.md`, the design system bullets:** our own style classes get names no host theme styles, after checking a theme's `gtk.css` (Colloid paints Nautilus's `.floating-bar` with the accent and inset margins).

## Acceptance criteria

- `grep -rn "floating-bar" src data` finds nothing. `collapsed-sidebar` is set on the `Sidebar` overlay while collapsed and is used by the two `sidebar.css` rules.
- Plain `make shots` output is unchanged (`narrow`, `narrow-list`, `settings-narrow`, `medium` are pixel-identical to before).
- With the user's `~/.config/gtk-4.0/gtk.css` mounted into the container, a light shot of the 420 px chat list matches the light shot without it. The coordinator checks this with a temporary shot step, as in the diagnosis:
  - dark chat titles, header title, icons and placeholder;
  - no inset, rounding or shadow on the sidebar.
- `CLAUDE.md` has the style class naming rule, and no `floating-bar` mention is left in it.
- At the review, the coordinator sends the user that light 420 px shot under Colloid as proof that the fix works.
- `make fmt && make fast-check` is clean, and nothing is committed.

## Parts

- [x] [1] Rename the `floating-bar` class to `collapsed-sidebar` and add the naming rule
  - `src/features/sidebar/mod.rs:106`: `set_css_classes` uses `&["collapsed-sidebar"]`.
  - `src/features/sidebar/sidebar.css`: `.floating-bar listview` → `.collapsed-sidebar listview`, `.floating-bar` → `.collapsed-sidebar`.
  - `CLAUDE.md` (symlink to `AGENTS.md`), design system bullets: add the rule that our own style classes get names no host theme styles, after checking a theme's `gtk.css` (Colloid paints Nautilus's `.floating-bar` with the accent and inset margins).
  - Done when `grep -rn "floating-bar" src data CLAUDE.md` finds nothing and `make fmt && make fast-check` is clean.
