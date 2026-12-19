# Login page as in the design

The login page (`src/features/auth/`) is a stock `adw::StatusPage`: a grey 128 px symbolic icon, one centred column for every step, a plain pill button and plain flat buttons. The design (`telegram-gtk-design.zip`: `mockups/LoginDesktop.dc.html` modes qr / phone / code, `mockups/MobileLogin.dc.html`; renders in `docs/ui-review/design/LoginDesktop*.png`) draws each step differently. This plan rebuilds the page after the mockups. The TDLib logic (`submit`, `switch_method`, `resend_code`, countdowns, phone lookup) stays.

## Design, by step (values from the mockup source)

- **Window**: no title, the header has the window's background (`flat` header bar). At its end, before the close button: a globe button (Language). The content is centred, with a 47 px bottom margin (the header's height) as in the mockup.
- **Phone**: one 360 px column, items 18 px apart, centred text.
  - The app logo at 112 px (96 px on narrow windows).
  - Title `title-1` with a dim description 6 px below.
  - The boxed list: the country row shows "Country" small and dim above the picked country, then the phone number row.
  - **Next**: 48 px high, at least 220 px wide, 0 32 px padding, radius 24. The background is a 135° gradient `--accent-bg` → `--accent-2`, white bold text, `--shadow-popover`.
  - The link "Log In by QR Code": 44 px high, radius 22, 0 18 px padding, transparent, `--accent` text, weight 700.
- **Code**: the same column.
  - A 96 px circle in `--accent-tint` with a 44 px phone glyph in `--accent`.
  - The title is the formatted number ("+380 67 123 45 67"), the description dim.
  - One cell per digit: 48×58, radius 12, `--card-bg`, `--shadow-card`, 26 px bold digits, 10 px apart. The next empty cell has a 2 px `--accent-bg` ring.
  - "Send SMS in 0:42" at 14 px, dim. The link "Change Number".
  - No Next button: the code is sent once the last digit is in.
- **Password** (2FA, no mockup): the phone layout. The circle carries a lock glyph, then the password row and Next.
- **QR**: a row, 56 px between the card and the text.
  - The card: 240×240, 16 px padding, radius 20, always white with dark modules (scanners need dark on light), `--shadow-popover`.
  - The QR inside is 208 px: square modules with small gaps and the three finder patterns as rounded squares. A 56 px white plate with radius 14 sits in the centre, holding the 48 px app logo.
  - A 340 px text column, 18 px gaps:
    - title `title-1`, left aligned;
    - three steps 14 px apart, each a 26 px accent circle with its number (`qr-step-number`, as now) and the text; step 2 has the menu path in bold;
    - a small accent spinner with "Code refreshes in 24 s" at 13 px, dim;
    - the link "Log In by Phone Number", flush left (no side padding).
  - On narrow windows the row stacks vertically.

## Decisions

- **Structure.** The page root becomes an `adw::BreakpointBin`: width request 360 and height request 294, the window minimum (BreakpointBin requires a size request). Its child is the `adw::ToolbarView`. The content stack gets three pages: `loading` (the spinner, as now), `qr` and `form`.
  - Each of `qr` and `form` sits in a `gtk::ScrolledWindow` with no horizontal scrolling, so short windows scroll as the status page did.
  - One breakpoint, `max-width: 680sp`: 240 + 56 + 340 = 636 px of QR row plus margins. It sets the QR row's `orientation` to vertical (spacing 24) and the logo's `pixel-size` to 96.
  - `form` is an `adw::Clamp` (maximum 360, 20 px side margins) around a vertical box with spacing 18.
- **Logo.** `data/dev.ggram.Ggram.svg` (the new app icon) is added to the gresource at `/dev/ggram/Ggram/icons/scalable/apps/dev.ggram.Ggram.svg`. `main.rs` already adds `/dev/ggram/Ggram/icons` to the icon theme, so `gtk::Image` with `icon_name "dev.ggram.Ggram"` draws it in colour. `build.rs` reruns on that file, like `pattern.svg`. The Unsupported step shows the logo too.
- **Phone glyph.** The design draws the code step's icon inline: rect 4,2 8×12 rx 1.5 plus `M7 11.5h2`, stroke 1.2. `ggram-device` is a monitor, so add a `phone` icon:
  - `scripts/icons/design-icons.sh` gets `w phone 16 '<path d="M5.5 2h5A1.5 1.5 0 0 1 12 3.5v9a1.5 1.5 0 0 1-1.5 1.5h-5A1.5 1.5 0 0 1 4 12.5v-9A1.5 1.5 0 0 1 5.5 2zM7 11.5h2"/>' 1.2`.
  - `make icons` writes `data/icons/ggram-phone-symbolic.svg`, which is registered in `data/ggram.gresource.xml`.
  - The password step uses the existing `ggram-lock-symbolic`.
- **Circle badge.** A `gtk::Image` with the class `auth-badge`: `-gtk-icon-size: 44px; padding: 26px; border-radius: 999px; background-color: var(--accent-tint); color: var(--accent)`. The same look as `status-icon-circle` at the design's 96 px.
- **Country row.** The `adw::ComboRow` gets `use_subtitle: true` and the `property` style class: the title is small and dim, the picked country is the subtitle. The number keeps its `+380` inside the entry text, because the formatting and the country lookup work on the whole number.
- **Code cells.** `code_length` comes from `code_info.r#type`: the `length` of TelegramMessage, Sms, Call, MissedCall, Fragment, FirebaseAndroid and FirebaseIos, and 0 for FlashCall, SmsWord and SmsPhrase. The mapping is a pure `fn code_length(&AuthenticationCodeType) -> usize`.
  - With a length, the cells box is the main child of a `gtk::Overlay`. Its overlay is a `gtk::Text`:
    - opacity 0, `width_chars` 1, so its minimum width stays below the cells;
    - `max_length` = the code length, input purpose digits;
    - accessible label "Code".
  - The cells are rebuilt (cleared, then N labels appended) on each `AuthMsg::State` that enters the code step. Entering it focuses the text.
  - `AuthMsg::CodeChanged`: non-digits are stripped, the labels are refilled, and `active` moves to the cell at the text length. A full code sends `Submit`.
  - `Submit` on the code step reads that text.
  - A rejected code clears it. Override `update_cmd_with_view`, which has the widgets.
  - The Next button is hidden on the code step while the cells show.
  - With length 0 the step keeps today's "Code" entry row and the Next button.
- **Formatted number.** On `WaitCode`, `code_phone` is set to `+{digits}` as now. Then `phone::format` runs on `relm4::spawn` and sends `AuthMsg::CodePhone(String)`, like the Settings profile.
- **QR drawing.** `qr.rs` stops making a `gdk::MemoryTexture`.
  - `pub(super) fn show(area: &gtk::DrawingArea, link: &str)` builds `QrCode::with_error_correction_level(link, EcLevel::H)`. Level H keeps the code readable under the logo plate.
  - It sets a draw func that fills each dark module outside the three 7×7 finders as a 0.84-module square (0.08 inset), in `area.color()`.
  - It draws each finder as a rounded outline: offset 0.5, size 6, radius 1.8, line width 1 module. Inside goes a filled rounded square: offset 2, size 3, radius 0.9. These are the mockup's values in module units.
  - `AuthPage` drops its `qr: Option<gdk::Texture>` field. The `State` arm calls `qr::show` with the link of `WaitOtherDeviceConfirmation`.
  - The card is a `gtk::Overlay`: a 208×208 `DrawingArea` plus a centred `qr-logo` box (56×56, radius 14) holding the 48 px logo.
  - `data/base.css` gets `--qr-bg: #ffffff` and `--qr-fg: #1f1f21` in the light block only, so dark mode keeps them. `.qr-card` uses `background-color: var(--qr-bg); color: var(--qr-fg)`.
- **Step 2 in bold.** The msgid becomes `Go to <b>Settings → Devices → Link Desktop Device</b>` on a label with `use_markup`. The Ukrainian translation is `Перейдіть до <b>Налаштування → Пристрої → Підключити пристрій</b>`.
- **Countdown spinner.** An `adw::Spinner` (its natural 16 px) with the class `qr-spinner` (`color: var(--accent)`) before the countdown label (class `qr-countdown`, 13 px, `dim-label`).
- **Language button.** A `gtk::MenuButton` with the icon `ggram-globe-symbolic`, the tooltip and accessible label "Language", and a menu of the three languages.
  - The menu items are radio items of a stateful string action `auth.language`, in an action group inserted on the root. The state is the current `Language` key.
  - Activating an item saves `preferences.language` and outputs a toast "Restart to apply" (the same strings as Settings).
  - `language_label` moves from `features/settings/mod.rs` to `Language::label()` in `modules/preferences.rs`, so both pages use it. `key` / `from_key` become `pub(crate)`.
  - `AuthOutput::Error` is renamed `AuthOutput::Toast`, since it now carries a non-error too. `app/mod.rs` maps it to `AppMsg::Toast`.
- **CSS** (`auth.css`, variables only). The classes are:
  - `auth-next` (the button above);
  - `auth-link` (the link buttons, which keep `flat`), plus `.qr-column .auth-link { padding-left: 0; padding-right: 0; }`;
  - `auth-badge`, `code-cell` / `code-cell.active`, `auth-hint` (14 px for the SMS countdown);
  - `qr-card`, `qr-logo`, `qr-spinner`, `qr-countdown`;
  - `qr-step-number`, as now.

  The `.qr-code` rule goes.
- **Screenshots.** `make shots` (`src/bench/shots.rs`) gets the login page, so every step can be compared with the mockups. The bench has no login page on screen: it is ready at once.
  - `Step::LoginWindow` opens an `adw::Window` holding its own `AuthPage` controller. The window has the `dark` class when `adw::StyleManager` is dark. While it is open, `Size` and `Shot` act on it.
  - `Step::MainWindow` closes it.
  - `Step::Auth(AuthorizationState)` emits `AuthMsg::State`. For the phone step it also emits `AuthMsg::Countries` (Ukraine) and `AuthMsg::PhoneInfo { seq: 0, country_code: "UA", formatted: "380 67 123 45 67" }`.
  - `Step::Code("427")` types into the code cells' text.
  - The states come from small builders:
    - QR: link `tg://login?token=…`;
    - code: TelegramMessage, length 5, next type Sms, timeout 42, number 380671234567;
    - password;
    - phone.
  - The shots, light at the start and dark after the existing `Dark` step:
    - `login-qr`, `login-phone`, `login-code`, `login-password` at 1000×680;
    - `login-phone-narrow`, `login-code-narrow`, `login-qr-narrow` at 390×844;
    - the same names with `-dark`.

## Result file (coordinator, after review)

The coordinator writes `docs/login-design-result.md` after the review passes. It puts each step's design render next to the app's shot: QR, phone, code and password; light and dark; wide and narrow. The desktop and mobile design renders, including the dark ones, are rendered from the zip's mockups. Before handing the file over, the coordinator checks every pair, sends any mismatch back as a fix part and re-shoots. Coders don't write this file.

## Deliberate deviations

- No "Stay logged in on this device" check box: TDLib always keeps the session, so the box would do nothing.
- `+380` stays part of the number's text (normal colour), not a separate dim prefix. See the country row decision.
- The country row keeps `adw::ComboRow`'s drop-down arrow instead of the mockup's chevron, because it opens a list in place, not a page.
- The narrow layout has no header Back button on the code step: "Change Number" does the same. The phone step's link keeps "Log In by QR Code", not the mobile mockup's "Log in via another device".

## Files

- `src/features/auth/mod.rs`, `src/features/auth/qr.rs`, `src/features/auth/auth.css`
- `data/base.css`
- `data/ggram.gresource.xml`, `build.rs`, `scripts/icons/design-icons.sh`, `data/icons/ggram-phone-symbolic.svg` (generated)
- `src/modules/preferences.rs`, `src/features/settings/mod.rs`, `src/app/mod.rs`
- `src/bench/shots.rs`
- `po/ggram.pot`, `po/uk.po` (`make pot`, `make po`)
- `AGENTS.md`: the auth row of the layout table. `qr.rs` draws the code instead of making a texture, plus the code cells, the language button and the breakpoint.

## Acceptance criteria

- `src/features/auth/mod.rs` has no `adw::StatusPage`. The root is an `adw::BreakpointBin` (360×294 size request) with one `max-width: 680sp` breakpoint, which sets the QR row vertical and the logo's pixel size to 96.
- The header bar is `flat` and holds a `gtk::MenuButton` with `ggram-globe-symbolic`, the tooltip and accessible label "Language", and the three languages as radio items of `auth.language`. Picking one saves `preferences.language` and outputs `AuthOutput::Toast("Restart to apply")`.
- `language_label` lives as `Language::label()` in `modules/preferences.rs` and Settings uses it. `AuthOutput::Error` no longer exists.
- The phone step shows the `dev.ggram.Ggram` icon at 112 px, a `title-1` title and a dim description. The ComboRow has `use_subtitle` and the `property` class. The Next button has `auth-next` and the method button `auth-link`.
- `data/dev.ggram.Ggram.svg` is in the gresource at `/dev/ggram/Ggram/icons/scalable/apps/`, and `build.rs` reruns on it.
- The code step shows an `auth-badge` with `ggram-phone-symbolic` and the number formatted through `phone::format`.
- The code step shows `code_length` cells (`code-cell`, `active` on the next empty one) over a hidden `gtk::Text` limited to that length. A full code submits, a rejected code clears, and Next is hidden while the cells show. A length of 0 falls back to the "Code" entry row with Next.
- `code_length` maps every `AuthenticationCodeType` variant: the `length` field, or 0 for FlashCall, SmsWord and SmsPhrase.
- The password step shows an `auth-badge` with `ggram-lock-symbolic`, the password row and Next.
- The QR step is a horizontal row (56 px spacing) of a `qr-card` and a 340 px `qr-column`. The column has a left-aligned `title-1` title, the three numbered steps (step 2 with `<b>` markup through `use_markup`), an `adw::Spinner` with the class `qr-spinner` and a `qr-countdown` label, and the link button.
- `qr.rs` draws on a `gtk::DrawingArea` from `QrCode::with_error_correction_level(.., EcLevel::H)`, with rounded finder patterns, in `area.color()`. A `qr-logo` plate with the 48 px app logo sits on top. `AuthPage` has no texture field.
- `ggram-phone-symbolic.svg` comes from a `w phone` line in `scripts/icons/design-icons.sh` through `make icons` and is listed in `data/ggram.gresource.xml`.
- `auth.css` and the new rules use only CSS variables. `--qr-bg` and `--qr-fg` are defined once, in `data/base.css`'s light block.
- Every new user-visible string goes through `gettext`. `po/ggram.pot` is regenerated, and `po/uk.po` translates the new step-2 msgid with the `<b>` markup.
- `make shots` writes `login-qr`, `login-phone`, `login-code`, `login-password`, `login-phone-narrow`, `login-code-narrow` and `login-qr-narrow`, each in light and `-dark`, to `build/shots`.
- AGENTS.md's auth row describes the new layout (drawn QR, code cells, language button, breakpoint).
- `make fmt && make fast-check` is clean, and nothing is committed.

## Parts

- [x] [1] Shared assets and language label
  - `data/ggram.gresource.xml`, `build.rs`: add `data/dev.ggram.Ggram.svg` at `/dev/ggram/Ggram/icons/scalable/apps/dev.ggram.Ggram.svg`; `build.rs` reruns on it.
  - `scripts/icons/design-icons.sh`: the `w phone` line; run `make icons`; register `data/icons/ggram-phone-symbolic.svg` in the gresource.
  - `data/base.css`: `--qr-bg` and `--qr-fg` in the light block only.
  - `src/modules/preferences.rs`: `Language::label()` (moved from `features/settings/mod.rs`, which now uses it); `key` / `from_key` become `pub(crate)`.
  - `src/features/auth/mod.rs`, `src/app/mod.rs`: rename `AuthOutput::Error` to `AuthOutput::Toast`, mapped to `AppMsg::Toast`.
  - Done when `make fmt && make fast-check` is clean and the app behaves as before.
- [x] [2] Page structure, header, phone and password steps
  - `src/features/auth/mod.rs`, `src/features/auth/auth.css`: no `adw::StatusPage`; root `adw::BreakpointBin` (360×294) with the `max-width: 680sp` breakpoint (QR row vertical, logo 96); flat header with the Language `MenuButton` and the `auth.language` action group (saves `preferences.language`, outputs `AuthOutput::Toast("Restart to apply")`); content stack `loading` / `qr` / `form`, each of `qr` and `form` in a `ScrolledWindow`; `form` is an `adw::Clamp` (360, 20 px margins) with a box of spacing 18.
  - Phone step: logo 112, `title-1` title, dim description, ComboRow with `use_subtitle` and `property`, `auth-next`, `auth-link`. Password step: `auth-badge` with `ggram-lock-symbolic`. Unsupported step shows the logo. The code step keeps its current entry row for now, with the `auth-badge` and `ggram-phone-symbolic`.
  - QR step: the row, the left-aligned title, numbered steps (step 2 with `<b>` markup), `adw::Spinner` with `qr-spinner`, `qr-countdown`, `auth-link`; the QR image keeps the current texture until part 4.
  - CSS classes of the plan listed for these steps; the `.qr-code` rule stays until part 4.
  - Strings: new step-2 msgid; run `make pot`, add the Ukrainian translation to `po/uk.po`, `make po`.
  - Done when `make fmt && make fast-check` is clean and the acceptance criteria for the header, phone, password and structure hold.
- [x] [3] Code step cells and formatted number
  - `src/features/auth/mod.rs`, `auth.css`: pure `code_length(&AuthenticationCodeType) -> usize`; cells box over a hidden `gtk::Text` in a `gtk::Overlay`; `AuthMsg::CodeChanged`, `AuthMsg::CodePhone` (`phone::format` on `relm4::spawn`); `update_cmd_with_view` clears the text on a rejected code; Next hidden while cells show; length 0 keeps the entry row and Next; `code-cell` / `active`, `auth-hint`.
  - Any new string goes through gettext; `make pot`, `po/uk.po`, `make po`.
  - Done when `make fmt && make fast-check` is clean.
- [x] [4] Drawn QR code
  - `src/features/auth/qr.rs`: `pub(super) fn show(area: &gtk::DrawingArea, link: &str)` with `EcLevel::H`, square modules, rounded finders, drawn in `area.color()`.
  - `src/features/auth/mod.rs`, `auth.css`: the card is a `gtk::Overlay` of a 208×208 `DrawingArea` and the centred `qr-logo` plate (56×56, 48 px logo); drop the `qr: Option<gdk::Texture>` field and the `.qr-code` rule; add `qr-card` using `--qr-bg` / `--qr-fg`.
  - Done when `make fmt && make fast-check` is clean and no texture remains in `AuthPage`.
- [x] [5] Login screenshots in the bench
  - `src/bench/shots.rs` (and `src/bench/run.rs` if needed): `Step::LoginWindow`, `Step::MainWindow`, `Step::Auth(AuthorizationState)`, `Step::Code`, the state builders and the shots `login-qr`, `login-phone`, `login-code`, `login-password` (1000×680) and `login-phone-narrow`, `login-code-narrow`, `login-qr-narrow` (390×844), light and `-dark`.
  - Done when `make fmt && make fast-check` is clean (the bench feature compiles; `make shots` is run by the coordinator).
- [x] [6] Docs
  - `AGENTS.md`: the auth row of the layout table describes the drawn QR, the code cells, the language button and the breakpoint.
  - Done when the row matches the code and `make fmt && make fast-check` is clean.
- [x] [7] The countdown must not panic after the page is dropped
  - `src/features/auth/mod.rs`, `start_countdown`: the timer sends with `sender.input_sender().send(AuthMsg::Tick)` and returns `glib::ControlFlow::Break` when that fails, instead of `sender.input`, which panics once the component is gone. `make shots` aborted on this: closing the login window dropped the controller and the next tick panicked ("The runtime of the component was shutdown … Tick").
  - Done when `make fmt && make fast-check` is clean.
- [x] [8] QR card as in the mockup
  - `src/features/auth/auth.css`, `.qr-card`: `border-radius: 20px` (not 12) and `box-shadow: var(--shadow-popover)`. `.qr-logo`: `border-radius: 14px`.
  - `data/base.css`: `--qr-fg: #1f1f21` (the mockup's module colour), not `#000000`.
  - `src/features/auth/qr.rs`: each dark module is a 0.84-module square inset by 0.08, `cr.rectangle(x * cell + 0.08 * cell, y * cell + 0.08 * cell, 0.84 * cell, 0.84 * cell)`, so the modules show the mockup's small gaps. The finders stay as they are.
  - `src/features/auth/mod.rs`: the `qr-card` overlay gets `set_halign: gtk::Align::Center`. In the stacked narrow layout it now stretches to the full width, with the QR at its left.
  - Done when `make fmt && make fast-check` is clean.
- [x] [9] Field and button details
  - `src/features/auth/auth.css`, `.auth-next`: `color: var(--accent-on)` instead of `#ffffff`, because feature CSS uses variables only.
  - Hide `adw::EntryRow`'s pencil, which the mockup doesn't have:
    - `src/features/auth/mod.rs`: the fields `gtk::ListBox` gets the class `auth-fields`.
    - `auth.css`: `.auth-fields row.entry > box.header > .editable-area > .edit-icon { opacity: 0; }`. The node path is from libadwaita 1.10's stylesheet. The password row's eye button stays.
  - `po/ggram.pot`: run `make pot` again so its references match the moved lines, then `make po`.
  - Done when `make fmt && make fast-check` is clean.
- [x] [10] Login shots with real-looking data
  - `src/bench/shots.rs`, the phone step: drop the `AuthMsg::PhoneInfo { seq: 0, .. }` emit. It only works while `phone_seq` is 0, so the narrow shot showed just "+380". Add `Step::Phone(&'static str)`, which sets the text of the login window's `adw::EntryRow` (`find_widget`). In `login_steps`, put `Step::Phone("+380 67 123 45 67")` after each `Step::Auth(AuthorizationState::WaitPhoneNumber)`. `show_auth` keeps emitting `AuthMsg::Countries(vec![ukraine()])`.
  - The code step: the `Step::Code` handler also emits `AuthMsg::CodePhone("+380 67 123 45 67".into())`. The bench has no TDLib to format the number, so the title showed "+380671234567".
  - Done when `make fmt && make fast-check` is clean.
- [x] [11] Folder track: GTK has no CSS `overflow`
  - `src/features/sidebar/folders/folders.css`: remove `overflow: hidden;` from `overlay.folder-track`. GTK logs "Theme parser error: No property named "overflow"" and ignores it.
  - `src/features/sidebar/folders/mod.rs`: the `folder-track` `gtk::Overlay` gets `set_overflow: gtk::Overflow::Hidden`, so the rounded track still clips the tabs.
  - Done when `make fmt && make fast-check` is clean and `make shots` logs no theme parser error.
- [x] [12] Narrow layout starts at the top, as in the mobile mockup
  - `src/features/auth/mod.rs`: name the `form` page's `adw::Clamp` (`#[name = "form"]`). The `max-width: 680sp` breakpoint in `init` gets setters for that clamp and for `qr_row`: `valign` → `gtk::Align::Start` and `margin-top` → 24. `MobileLogin.dc.html` has `padding: 24px 20px 0` and no vertical centring; today the narrow shots centre the column, with about 200 px of empty space above the logo. Wide windows stay centred.
  - Done when `make fmt && make fast-check` is clean.
- [x] [13] QR step texts as in the mockup
  - `src/features/auth/mod.rs`: step 1's msgid becomes `Open Telegram on your phone`, replacing `Open the official app on your phone`.
  - `po/uk.po`: its translation is `Відкрийте Telegram на телефоні`. Step 2's msgstr becomes `Перейдіть у <b>Налаштування → Пристрої → Підключити пристрій</b>`, with «у», not «до», as in `LoginDesktop.dc.html`.
  - Run `make pot` and `make po`. Remove the old msgid from `po/uk.po` if the merge keeps it as obsolete (`#~`).
  - Done when `make fmt && make fast-check` is clean and `msgfmt --statistics po/uk.po` shows no untranslated or fuzzy message.
