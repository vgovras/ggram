# GPL-3.0-or-later licence

The user chose GPL, the same licence as Unigram. The project has no licence file yet. The email in commit authorship stays as it is.

## Decision

- **`LICENSE`** (new, repository root): the verbatim GPL-3.0 text from https://www.gnu.org/licenses/gpl-3.0.txt, 674 lines, starting with "GNU GENERAL PUBLIC LICENSE / Version 3, 29 June 2007". Download it with `curl`; don't retype it.
- **`Cargo.toml`**: `license = "GPL-3.0-or-later"` in `[package]`.
- **About dialog** (`about_dialog` in `src/app/mod.rs`):
  - `.license_type(gtk::License::Gpl30)`, which is GTK's "version 3.0 or later";
  - `.copyright("© 2026 ggram contributors")`, a proper noun, not translated.
  - No personal name: the user asked not to expose personal data.
- **README.md**:
  - a "License" section at the end: GPL-3.0-or-later, see `LICENSE`, copyright "ggram contributors";
  - one line in the AppImage note: whoever publishes the AppImage must also make its source available (GPL section 6).
- **`scripts/appimage.sh`**: copies `LICENSE` to `$APPDIR/usr/share/licenses/ggram/LICENSE` before packing, because GPL section 4 requires a copy of the licence with the program. In AGENTS.md, the `scripts/appimage.sh` row mentions it.
- **No AppStream metainfo** and no SPDX headers: the project has neither, and the licence doesn't need them.
- **Compatibility**, checked with `cargo metadata` in the security check: the crates are MIT, Apache-2.0, BSD, ISC, Zlib, Unicode-3.0, CC0, Unlicense and one MPL-2.0. All of them can be combined into a GPL-3.0 work. TDLib is BSL-1.0, and GTK, GLib and GStreamer are LGPL, which are compatible too. Nothing changes there.

## Files

```
LICENSE              new: GPL-3.0 text
Cargo.toml           license
src/app/mod.rs       About dialog: license_type, copyright
README.md            License section, AppImage source note
scripts/appimage.sh  LICENSE into the AppDir
AGENTS.md            appimage.sh row
```

## Acceptance criteria

- `LICENSE` is the unmodified GNU GPL-3.0 text (674 lines, from gnu.org).
- `Cargo.toml` has `license = "GPL-3.0-or-later"`.
- The About dialog shows the GPL 3.0 or later licence and "© 2026 ggram contributors".
- README.md has a License section and the AppImage note says the source must accompany a published AppImage.
- `make appimage` puts `usr/share/licenses/ggram/LICENSE` into the AppImage.
- AGENTS.md mentions the licence copy in the `scripts/appimage.sh` row.
- `make fmt && make fast-check` exit 0.

## Parts

- [x] [1] GPL-3.0-or-later licence
  - `LICENSE`: download the verbatim text from https://www.gnu.org/licenses/gpl-3.0.txt with `curl` (674 lines).
  - `Cargo.toml`: `license = "GPL-3.0-or-later"` in `[package]`.
  - `src/app/mod.rs` `about_dialog`: `.license_type(gtk::License::Gpl30)` and `.copyright("© 2026 ggram contributors")`.
  - `README.md`: a "License" section at the end; one line in the AppImage note about publishing the source (GPL section 6).
  - `scripts/appimage.sh`: copy `LICENSE` to `$APPDIR/usr/share/licenses/ggram/LICENSE` before packing; `AGENTS.md`: mention it in the `scripts/appimage.sh` row.
  - Done when the acceptance criteria hold and `make fmt && make fast-check` exit 0.
