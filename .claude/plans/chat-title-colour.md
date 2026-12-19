# Chat header title dimmed under Colloid

Under the user's Colloid `~/.config/gtk-4.0/gtk.css`, the chat header's title (the chat name) is grey and hard to read in the light theme and dimmed in the dark one. It is most visible in a narrow window.

## Cause

- The title label (`chat-title`, `src/components/chat_header.rs`) sits inside the flat profile button (`button.flat.chat-info`), and it has no colour of its own.
- Colloid sets `button.flat { color: alpha(currentColor, 0.75) }` (and the same on header bar buttons). So the title inherits 75 % of the foreground.
- Measured in the container with the user's `gtk.css`, on a 420 px light shot:
  - the title's darkest pixel is grey 100 instead of about 31 (`--fg` `#1f1f21`);
  - in the dark theme, its brightest pixel is 202 instead of 255.
- The status line next to it is fine: it has `accent` or `dim-label`. The pinned bar's labels have their own colours too.

## Decision

- `src/components/chat_header.css`: the existing `.chat-title` rule gets `color: var(--fg);`.
  - A one-line comment says why: the label sits in a flat button, and host themes such as Colloid dim flat buttons' text.
- Nothing else changes. Without a host theme the title already renders in `--fg`, so plain shots stay the same.

## Acceptance criteria

- `.chat-title` in `src/components/chat_header.css` sets `color: var(--fg)`, with no hex.
- With the user's `gtk.css` mounted, a light 420 px shot of an open chat shows the header title at the `--fg` colour (darkest pixel about 31, not 100), and the dark shot shows it white. The coordinator checks this with a temporary shot step.
- At the review, the coordinator sends a before / after shot of the narrow light header as proof.
- Plain `make shots` header titles look the same as before.
- `make fmt && make fast-check` is clean, and nothing is committed.

## Parts

- [x] [1] Chat title colour in the header CSS
  - File: `src/components/chat_header.css`.
  - Add `color: var(--fg);` to the existing `.chat-title` rule, with a one-line comment: the label sits in a flat button, and host themes such as Colloid dim flat buttons' text.
  - Done when the rule has no hex and `make fmt && make fast-check` is clean.
