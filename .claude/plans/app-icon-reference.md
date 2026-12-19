# App icon: a blue circle with the reference's paper plane

The design's logo `docs/design/assets/tg-placeholder.png` is a white rounded tile with a blue gradient disc and a white paper plane. The user wants the icon as just the blue circle with the plane, without the white tile. Today `data/dev.ggram.Ggram.svg` is the user's earlier blue rounded square with a folded plane.

## Decision

- `data/dev.ggram.Ggram.svg` is replaced by the SVG below, byte for byte:
  - The disc (centre 256, 250, radius 230) fills the canvas like the old 472 px tile. The 22 px at the bottom keep room for the soft shadow under it (`feDropShadow`, as in the reference).
  - The colours are sampled from the reference: #03b5eb → #1c93d2, top to bottom.
  - The plane is the one traced from the reference PNG's white area (within 1–2 px at 256 px), scaled with the disc.
  - Checked with `rsvg-convert` at 256, 48 and 32 px next to the reference.
  - It's a full-colour icon drawn by librsvg / glycin, so `circle` and the filter are fine; GTK's path-only limit concerns the symbolic icons only.
- The name stays, so nothing else changes. `data/dev.ggram.Ggram.desktop`, `scripts/appimage.sh`, `data/ggram.gresource.xml` and `build.rs` (which already reruns on the file) are untouched.
- The login page uses this icon by name (`dev.ggram.Ggram`), so it takes the new look by itself:
  - the phone and Unsupported steps show the blue circle at 112 px (96 px narrow);
  - the QR card shows it at 48 px on its white 56 px plate, which is how the mockup's QR centre looks.
- After the review, the coordinator re-runs `make shots`, checks the login shots and refreshes `docs/design/login/app-*.png`, so `docs/design/login-design-result.md` shows the new icon.

```svg
<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512">
  <defs>
    <linearGradient id="disc" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#03b5eb"/>
      <stop offset="1" stop-color="#1c93d2"/>
    </linearGradient>
    <filter id="lift" x="-20%" y="-20%" width="140%" height="150%">
      <feDropShadow dx="0" dy="8" stdDeviation="10" flood-color="#1c93d2" flood-opacity="0.35"/>
    </filter>
  </defs>
  <circle cx="256" cy="250" r="230" fill="url(#disc)" filter="url(#lift)"/>
  <path d="M116.8 264.7Q105.6 261.1 116.5 256.4L351.4 153.9Q364.4 148.3 362.2 162.2L330.8 362.2Q329.0 373.8 319.1 367.5L224.2 306.0Q216.3 300.8 222.9 294.2L304.4 212.7Q306.8 210.1 303.3 210.1L292.7 210.1Q289.1 210.1 286.3 212.1L184.5 281.4Q178.6 285.4 171.9 283.1Z" fill="#ffffff" stroke="#ffffff" stroke-width="5" stroke-linejoin="round"/>
</svg>
```

## Note

`docs/design/HANDOFF.md` calls the reference a temporary icon, to be replaced before publishing. It is the official Telegram logo's look: fine for a local build, but a published client should have its own icon.

## Acceptance criteria

- `data/dev.ggram.Ggram.svg` is exactly the SVG in this plan. It has no rounded tile: one `circle` (256, 250, r 230) with the `#03b5eb` → `#1c93d2` gradient and the `lift` shadow, plus the white plane path.
- `rsvg-convert -w 256 data/dev.ggram.Ggram.svg` renders without errors.
- `data/dev.ggram.Ggram.desktop`, `scripts/appimage.sh`, `data/ggram.gresource.xml` and `build.rs` are unchanged.
- `make fmt && make fast-check` is clean, and nothing is committed.

## Parts

- [x] [1] Replace the app icon SVG
  - File: `data/dev.ggram.Ggram.svg`: replace the whole content with the SVG from the Decision section, byte for byte.
  - Leave `data/dev.ggram.Ggram.desktop`, `scripts/appimage.sh`, `data/ggram.gresource.xml` and `build.rs` unchanged.
  - Done when `rsvg-convert -w 256 data/dev.ggram.Ggram.svg` renders without errors and `make fmt && make fast-check` is clean.
