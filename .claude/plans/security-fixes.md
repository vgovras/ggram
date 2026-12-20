# Security fixes from the security check

The user asked to fix every finding of the security check, the four medium ones and all the low ones. The two items that are the user's own decision are not code: the project's licence and the email in commit authorship. They are asked about in the chat and stay out of this plan.

## Decision

### 1. Links: allowed schemes and a confirmation (medium)

New `src/components/links.rs`, a shared building block used by the message bubble and the profile panel:
- `ALLOWED_SCHEMES = ["http", "https", "tg", "mailto", "tel"]`.
- `pub fn open(parent: &impl IsA<gtk::Widget>, uri: &str)`:
  - Parse the scheme with `glib::Uri::peek_scheme`, compared case-insensitively.
  - A scheme outside the list does nothing.
  - An allowed one shows `widgets::confirm(parent, gettext("Open This Link?"), <the full real URI>, gettext("_Open"), …)`, which runs `gtk::UriLauncher::new(uri).launch(root window, …)`.

Call sites:
- **Message text label** in `src/components/message_bubble/mod.rs` (the `text` label inside `text_row`):
  - `connect_activate_link` calls `links::open(label, uri)` and returns `glib::Propagation::Stop`.
  - So GTK's default handler never launches a URI, and every link (`markup.rs` `link_target`: Url, TextUrl, email, phone, mention) goes through the dialog.
- **Links tab**: `src/features/profile/shared_media.rs:303` calls `links::open(&self.list.view, url)` instead of `UriLauncher`.

`po/POTFILES` gets `src/components/links.rs`.

### 2. Files that can run programs ask first (medium)

In `src/features/media/playback.rs`, `open_with_default_app` becomes `open_file(parent: &impl IsA<gtk::Widget>, path: &str)`.
- **Risky files** need a confirmation, `widgets::confirm(parent, gettext("Open This File?"), body, gettext("_Open"), launch)`.
  - The body is "“{name}” can run programs on this computer. Open it only if you trust the sender.", with the file's base name.
  - A file is risky when it has no extension, or when its lower-cased extension is in `RISKY_EXTENSIONS`:
    - `desktop sh bash zsh fish csh run bin appimage flatpak flatpakref flatpakrepo snap deb rpm`
    - `jar py pyc pyw pyz pyzw pl rb php js mjs vbs ps1 exe msi bat cmd com scr lnk apk html htm xhtml command`
- **Other files** launch at once with `gtk::FileLauncher`, as now.

Callers:
- `src/features/chat/history/mod.rs:601`;
- `src/features/profile/shared_media.rs:318`;
- the playback fallback `src/features/media/playback.rs:17`, item 3.

### 3. Playback failure goes through the same check (medium)

`open_stream`'s error handler calls `open_file`.
- A failed video or audio file therefore opens in the default app only when it is not risky. A risky one asks first.
- `open_stream` takes the parent widget it needs instead of `Option<gtk::Window>`.
- Update its callers, `src/features/media/viewer.rs:342` and `src/features/media/player.rs:41`, to pass that widget.

### 4. Vulnerable and yanked crates (medium)

- Run `make cargo ARGS="update -p serde_json -p serde -p pin-project-lite"`, semver-compatible:
  - `serde_json` ≥ 1.0.157 fixes RUSTSEC-2026-0649/0650/0659;
  - newer `serde`, `serde_core`, `serde_derive` and `pin-project-lite` replace the yanked versions.
- New Makefile target `audit`: `$(RUN) sh -c 'command -v cargo-audit >/dev/null || cargo install cargo-audit --locked; cargo audit'`. Add it to the Makefile's help and to the AGENTS.md command table.

### 5. Untrusted strings rendered as markup (low)

- `src/features/settings/devices.rs:54-60` (session device, app, location) and `src/features/settings/folders.rs:49` (folder name): `.use_markup(false)` on the rows that show these strings.
- `src/app/mod.rs:385`, `AppMsg::Toast`: build the toast with `use_markup(false)`, because the text can carry TDLib or GStreamer errors.

### 6. Notifications (low)

In `src/app/notifications.rs`:
- The body goes through `glib::markup_escape_text`. GNOME Shell and other daemons parse body markup. The summary is plain text by the spec and stays as it is.
- **Message Preview switch.**
  - `modules/preferences.rs` gets `show_preview: bool` (default `true`, key `preview` in the notifications group).
  - `src/features/settings/notifications.rs` gets a "Message Preview" switch row under Show Notifications.
  - When it is off, the body is "New message" and the sender name is hidden too: the title stays the chat title.
  - This keeps message text off the lock screen.

### 7. Encrypted TDLib database (low)

New `src/libs/keyring.rs` uses the `oo7` crate (0.7, default features `tokio` + `native_crypto`; relm4 commands run on tokio).
- Add it with `make cargo ARGS="add oo7"`. Check the 0.7 API on docs.rs: `Keyring::new`, `search_items`, `create_item`, `Item::secret`, `delete`.
- Functions:
  - `pub async fn database_key(database: &str) -> Result<Option<String>, oo7::Error>`;
  - `pub async fn store_database_key(database: &str, key: &str) -> Result<(), oo7::Error>`;
  - `pub async fn delete_database_key(database: &str)`.
- Attributes `application = dev.ggram.Ggram` and `database = <database directory>`. The dev container (`/data/ggram`) and the AppImage (`~/.local/share/ggram`) therefore keep separate keys.

`send_tdlib_parameters` in `src/features/auth/mod.rs`:
1. Look up the key.
   - `Ok(Some(key))`: pass it as `database_encryption_key`.
   - `Ok(None)`: no key yet, either a first start or a database from before this change. Pass an empty key, then migrate (step 2).
   - `Err(_)`: no Secret Service. Pass an empty key, log one `glib::g_warning!`, and keep today's behaviour.
2. Migration, after `setTdlibParameters` succeeds with an empty key while `Ok(None)` was found:
   1. Make a new key: 32 bytes read from `/dev/urandom`, base64 with `glib::base64_encode`. TDLib's `bytes` are base64 in JSON.
   2. Call `functions::set_database_encryption_key(key)`.
   3. On success, store the key in the keyring. If storing fails, call `set_database_encryption_key("")` again, so the database is encrypted only while the keyring holds its key.
3. Error 401 with a stored key: td_api.tl says "If the encryption key is invalid, then an error with code 401 will be returned".
   - Delete the keyring item and call `functions::destroy`.
   - `Closed` then follows the existing log-out path (`App::reset_session`, new client). The next start encrypts a fresh database and the user logs in again.

AGENTS.md: a `src/libs/keyring.rs` row, plus one data-flow line on the database key.

### 8. Voice recordings (low)

In `src/libs/recorder.rs`:
- **Folder.** Recordings go to `user_cache_dir()/ggram/voice`, created mode 0700 (`std::os::unix::fs::DirBuilderExt`). An existing folder is set to 0700.
- **Cleanup.** New `pub fn remove_stale_recordings()` deletes `voice-*.ogg` files there older than 7 days. `App::init` calls it once.
  - Recordings are not deleted right after sending: TDLib uploads from the path and keeps pending messages across restarts.
- **Leak.** `send_voice` in `src/components/composer/mod.rs:839` deletes the clip's file when no chat is open (the early return).

### 9. Extreme image proportions (low)

- **`cover_rect`** (`src/libs/textures.rs:145`): limit each side of `scaled` to `MAX_COVER_STRETCH` (20) times the matching side of `dst`.
  - A 1×100000 picture then decodes to at most 224×4480 instead of 224×22,400,000. It may look squashed, which is fine for garbage input.
- **`fit_box`** (`src/features/media/sizes.rs:28`): returns at least 1 for each side.
- **`crop_to_texture`**: never asks `new_subpixbuf` for a size or offset below 0, because the sizes are ≥ 1.

### 10. Two-step password kept as typed (low)

`src/features/auth/mod.rs:575`: no `trim` on `Step::Password`. Phone and code are still trimmed.

### 11. TDLib archive pinned by hash, no `zip` / `ureq` (low)

- **`scripts/tdlib.sh`** (new, runs in the container):
  1. Downloads `https://github.com/FedericoBruzzone/tdlib-rs/releases/download/v1.4.0/tdlib-1.8.61-linux-x86_64.zip`, the same archive `download-tdlib` fetches today, with `curl -fsSL`.
  2. Checks a pinned `sha256sum -c`. Pin the hash of today's download.
  3. Unzips into `build/tdlib`, which is git-ignored.
- **`Dockerfile`** gets `unzip`.
- **`Makefile`**:
  - a file target `build/tdlib/include: ; $(RUN) scripts/tdlib.sh` (or another marker file the archive contains);
  - `run`, `cargo`, `lint`, `test`, `fast-check`, `check`, `bench`, `shots`, `appimage`, `profile` and `bench-profile` depend on it.
- **`.cargo/config.toml`** gets `[env] LOCAL_TDLIB_PATH = { value = "build/tdlib", relative = true }`. The container and the host's rust-analyzer then both use it.
- **`Cargo.toml`**: `tdlib-rs` (dependency and build-dependency) uses `features = ["local-tdlib"]` instead of `download-tdlib`. `zip` and `ureq` leave `Cargo.lock`.
- **AGENTS.md**: Stack row, `make` table, the "TDLib is linked statically" gotcha, and the `build.rs` note that it "re-downloads TDLib".

### 12. AppImage checksum and notes (low)

- **`scripts/appimage.sh`** writes `dist/ggram-x86_64.AppImage.sha256` next to the AppImage: `sha256sum` run in `dist`, so the file lists only the base name.
- **README.md** gets a short "AppImage" note:
  - check the SHA256;
  - the bundled libraries (GTK, GStreamer, OpenSSL, FFmpeg) only get security fixes when the AppImage is rebuilt;
  - the bundled Cisco OpenH264 is covered by Cisco's patent licence only when downloaded from Cisco, so publishing the AppImage widely needs an AVC licence or a build without it.

### Strings

- New strings:
  - "Open This Link?"
  - "Open This File?"
  - "_Open"
  - the file warning body
  - "Message Preview" and its subtitle "Show message text in notifications"
  - "New message"
- Run `make pot`, add the Ukrainian strings to `po/uk.po` (sentence case), then `make po`.

## Files

```
src/components/links.rs              new: scheme check + "Open This Link?"
src/components/mod.rs                mod links
src/components/message_bubble/mod.rs activate-link on the text label
src/features/profile/shared_media.rs links::open, playback::open_file
src/features/media/playback.rs       open_file with the risky-file confirm; open_stream fallback
src/features/media/viewer.rs         open_stream parent
src/features/media/player.rs         open_stream parent
src/features/chat/history/mod.rs     playback::open_file
src/features/settings/devices.rs     use_markup(false)
src/features/settings/folders.rs     use_markup(false)
src/features/settings/notifications.rs  Message Preview switch
src/modules/preferences.rs           show_preview
src/app/mod.rs                       plain-text toast; remove_stale_recordings at init
src/app/notifications.rs             escaped body, preview off → "New message"
src/libs/keyring.rs                  new: database key in the Secret Service (oo7)
src/libs/mod.rs                      mod keyring
src/features/auth/mod.rs             database key, migration, 401 recovery; password not trimmed
src/libs/recorder.rs                 voice folder 0700, stale cleanup
src/components/composer/mod.rs       delete the clip when no chat is open
src/libs/textures.rs                 cover_rect limit, crop guards
src/features/media/sizes.rs          fit_box ≥ 1
scripts/tdlib.sh                     new: pinned TDLib download
scripts/appimage.sh                  .sha256 next to the AppImage
Dockerfile                           unzip
Makefile                             audit, build/tdlib prerequisite
.cargo/config.toml                   LOCAL_TDLIB_PATH
Cargo.toml, Cargo.lock               local-tdlib, oo7, updated serde crates
po/POTFILES, po/ggram.pot, po/uk.po  strings
README.md, AGENTS.md                 notes, commands, layout rows
```

## Acceptance criteria

- **Links.**
  - A click on any link in a message's text or in the Links tab shows "Open This Link?" with the full target URI.
  - Only `http`, `https`, `tg`, `mailto` and `tel` links can be opened.
  - No code path launches a URI without that dialog.
- **Risky files.** Opening a file with no extension or with one from `RISKY_EXTENSIONS` (from a message, the Files tab, or a failed playback) asks "Open This File?" first. Other files open as before.
- **Dependencies.** `make audit` reports no vulnerabilities and no yanked crates. `zip` and `ureq` are no longer in `Cargo.lock`.
- **Markup.** Session, folder and toast texts are shown as plain text (`use_markup(false)`).
- **Notifications.** The notification body is markup-escaped. With Message Preview off, the body is "New message".
- **Database key.**
  - With a Secret Service, a new or migrated TDLib database gets a random key that is stored in the keyring.
  - A wrong key (401) destroys the local data and returns to login.
  - Without a Secret Service the app behaves as before.
- **Voice recordings.** They live in a 0700 folder. Ones older than 7 days are deleted at start, and a clip with no open chat is deleted at once.
- **Images.** `cover_rect` never scales a side beyond 20× the target, and `fit_box` never returns 0.
- **Password.** The two-step password is sent exactly as typed.
- **TDLib.** It comes from the hash-checked archive through `local-tdlib`, and `make run`, `make appimage` and the host's rust-analyzer still build.
- **AppImage.** `make appimage` writes `dist/ggram-x86_64.AppImage.sha256`. The README has the AppImage note.
- **Strings.** New strings go through `gettext`, `po/uk.po` has their Ukrainian text, and `make po` passes.
- **Docs.** AGENTS.md describes `links.rs`, `keyring.rs`, `make audit`, `scripts/tdlib.sh` and the new TDLib setup. Its `preferences.rs`, `recorder.rs` and Settings rows also mention Message Preview and the 0700 voice folder.
- **Checks.** `make fmt && make fast-check` exit 0.

## Parts

- [x] [1] Links ask before opening
  - Add `src/components/links.rs` (`ALLOWED_SCHEMES`, `open`), `mod links` in `src/components/mod.rs`, the file in `po/POTFILES`.
  - `src/components/message_bubble/mod.rs`: `connect_activate_link` calls `links::open`, returns `Propagation::Stop`. `src/features/profile/shared_media.rs`: the Links tab calls `links::open`.
  - Strings "Open This Link?" and "_Open": `make pot`, Ukrainian in `po/uk.po`, `make po`. AGENTS.md: a `links.rs` row.
  - Done when `make fmt && make fast-check` exit 0 and the Links acceptance criteria hold.
- [x] [2] Risky files ask before opening
  - `src/features/media/playback.rs`: `open_file(parent, path)` with `RISKY_EXTENSIONS` and the confirm; `open_stream` takes the parent widget and its error handler calls `open_file`.
  - Update callers: `src/features/chat/history/mod.rs`, `src/features/profile/shared_media.rs`, `src/features/media/viewer.rs`, `src/features/media/player.rs`.
  - Strings "Open This File?" and the file warning body: `make pot`, `po/uk.po`, `make po`.
  - Done when `make fmt && make fast-check` exit 0 and the Risky files criteria hold.
- [x] [3] Plain-text markup and notification preview
  - `use_markup(false)` in `src/features/settings/devices.rs`, `src/features/settings/folders.rs` and the `AppMsg::Toast` toast in `src/app/mod.rs`.
  - `src/app/notifications.rs`: body through `glib::markup_escape_text`; preview off gives "New message" and no sender name.
  - `src/modules/preferences.rs`: `show_preview` (default true, key `preview`); `src/features/settings/notifications.rs`: "Message Preview" switch row.
  - Strings "Message Preview", "Show message text in notifications", "New message": `make pot`, `po/uk.po`, `make po`. AGENTS.md: `preferences.rs` and Settings rows.
  - Done when `make fmt && make fast-check` exit 0 and the Markup and Notifications criteria hold.
- [x] [4] Voice folder, image proportions, password
  - `src/libs/recorder.rs`: recordings in `user_cache_dir()/ggram/voice` with mode 0700, `remove_stale_recordings()` (older than 7 days), called once from `App::init` in `src/app/mod.rs`.
  - `src/components/composer/mod.rs`: `send_voice` deletes the clip when no chat is open.
  - `src/libs/textures.rs`: `cover_rect` limited by `MAX_COVER_STRETCH`, `crop_to_texture` guards; `src/features/media/sizes.rs`: `fit_box` returns at least 1.
  - `src/features/auth/mod.rs`: no `trim` on `Step::Password`. AGENTS.md: the recorder row mentions the 0700 folder.
  - Done when `make fmt && make fast-check` exit 0 and the Voice, Images and Password criteria hold.
- [x] [5] Updated crates and `make audit`
  - `make cargo ARGS="update -p serde_json -p serde -p pin-project-lite"`.
  - `Makefile`: target `audit` (also in help); AGENTS.md: the command table row.
  - Done when `make fmt && make fast-check` exit 0 and `make audit` reports no vulnerabilities and no yanked crates.
- [x] [6] Encrypted TDLib database
  - `make cargo ARGS="add oo7"`; check the 0.7 API in docs first. Add `src/libs/keyring.rs` and `mod keyring` in `src/libs/mod.rs`.
  - `src/features/auth/mod.rs`: `send_tdlib_parameters` looks up the key, migrates with `set_database_encryption_key`, and on 401 with a stored key deletes the item and calls `destroy`.
  - AGENTS.md: a `keyring.rs` row and one data-flow line.
  - Done when `make fmt && make fast-check` exit 0 and the Database key criteria hold.
- [x] [7] TDLib archive pinned by hash
  - Add `scripts/tdlib.sh` (download, `sha256sum -c`, unzip into `build/tdlib`); `unzip` in `Dockerfile`; `Makefile` target `build/tdlib/include` as a prerequisite of the build targets; `[env] LOCAL_TDLIB_PATH` in `.cargo/config.toml`; `tdlib-rs` with `local-tdlib` in `Cargo.toml` (dependency and build-dependency); `build/tdlib` in `.gitignore`.
  - AGENTS.md: Stack row, `make` table, the static TDLib gotcha, the `build.rs` note.
  - Done when `make fmt && make fast-check` exit 0, `zip` and `ureq` are gone from `Cargo.lock`, and `make build` and `make run` still work.
- [x] [8] AppImage checksum and README note
  - `scripts/appimage.sh`: write `dist/ggram-x86_64.AppImage.sha256` with `sha256sum` run in `dist`.
  - `README.md`: the "AppImage" note (SHA256, bundled libraries, OpenH264 licence). AGENTS.md: mention the `.sha256` file.
  - Done when `make fmt && make fast-check` exit 0 and the AppImage and Docs criteria hold.
- [x] [9] Tidy: stray backup, POTFILES order, long doc comment
  - Delete `po/uk.po~`, the backup msgmerge left next to `po/uk.po`. It is untracked and must not be committed.
  - `po/POTFILES`: move `src/features/media/playback.rs` from the end of the file to its alphabetical place among the other `src/features/media/` entries (or between `src/features/` lines), as the rest of the list is sorted.
  - `src/features/media/player.rs`, doc comment of `toggle_play`: the second line is about 120 characters. Wrap it at 100 like the rest of the file, with no change to the text.
  - Done when `git status` shows no `po/uk.po~`, `make pot` leaves `po/ggram.pot` unchanged apart from reference order, and `make fmt && make fast-check` exit 0.
