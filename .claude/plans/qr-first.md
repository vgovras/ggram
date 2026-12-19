# Login: the QR code first, the phone number second

Today the login page opens at the phone step, because TDLib starts every login at `AuthorizationState::WaitPhoneNumber` and `show_state` maps it to `Step::Phone`. The QR step appears only after "Log In by QR Code" (`switch_method` → `requestQrCodeAuthentication`). The user wants the QR step first.

## Decision

- **`src/features/auth/mod.rs`, new field `asks_qr: bool` in `AuthPage`** (true at launch). It means TDLib's first `WaitPhoneNumber` is answered with a QR request instead of showing the phone form.
- **`show_state`:**
  - `WaitPhoneNumber if self.asks_qr`:
    - set `asks_qr = false`;
    - call `request_qr(sender)`;
    - show `Step::Loading` until TDLib answers with `WaitOtherDeviceConfirmation`, which shows the QR step as today.
  - `WaitPhoneNumber` otherwise: `Step::Phone`, as today.
- **New `request_qr(&self, sender)`**, extracted from `switch_method`'s QR branch, which now calls it too.
  - It sends `requestQrCodeAuthentication` and returns `RequestDone` as today (the error still becomes a toast).
  - On an error it also sends `AuthMsg::State(AuthorizationState::WaitPhoneNumber)` through `sender.input_sender()`. Since `asks_qr` is false by then, the page falls back to the phone step instead of a spinner forever.
- **`switch_method` keeps its logic:**
  - Phone → QR asks for a link.
  - QR → phone and code → phone (Change Number) log out. The new client's `WaitPhoneNumber` arrives with `asks_qr` false, so it shows the phone step, like today.
  - Its doc comment stays true; adjust its wording only if it mentions the start.
- **Within one run the choice sticks.** A log out from Settings after a phone login shows the phone step. The next app start shows QR again. No reset on `Ready`, which `AuthPage` doesn't receive.
- **`src/bench/shots.rs`, `login_steps`:**
  - Start with `Step::Auth(AuthorizationState::WaitPhoneNumber)` before `Step::Auth(qr_state())`, the real TDLib order.
  - That first `WaitPhoneNumber` uses up `asks_qr`. The bench has no TDLib answer, so the request just stays pending.
  - The later `WaitPhoneNumber` steps show the phone form, so the `login-phone*` shots stay as they are.
- **`CLAUDE.md`:**
  - The scope line lists the QR code first ("login: QR code from another device …, or phone → code → 2FA").
  - The `features/auth/` row says the page answers the first `WaitPhoneNumber` with a QR request (`asks_qr`) and falls back to the phone step when it fails.
  - The "Leaving QR login or the code step" convention adds that the new client's `WaitPhoneNumber` shows the phone step because `asks_qr` is already used.

## Acceptance criteria

- `AuthPage` has `asks_qr: bool`, true at launch.
- In `show_state`, the first `WaitPhoneNumber` sets it to false, calls `request_qr` and shows `Step::Loading`. Any later `WaitPhoneNumber` shows `Step::Phone`.
- `request_qr` is the only place that calls `request_qr_code_authentication`, and `switch_method` uses it.
- On an error, `request_qr` emits `AuthMsg::State(AuthorizationState::WaitPhoneNumber)`, so the phone step shows, and the error still reaches `AuthOutput::Toast`.
- "Log In by Phone Number" on the QR step and Change Number on the code step still log out and land on the phone step. "Log In by QR Code" on the phone step still shows the QR step.
- `login_steps` in `src/bench/shots.rs` starts with `WaitPhoneNumber` before the QR state.
- `make shots` produces the same `login-qr*`, `login-phone*`, `login-code*` and `login-password*` shots as before, with no panic.
- `CLAUDE.md` scope line, `features/auth/` row and the "Leaving QR login" convention describe the QR-first start.
- `make fmt && make fast-check` is clean, and nothing is committed.

## Parts

- [x] [1] QR-first login start, bench shots and docs
  - `src/features/auth/mod.rs`: add `asks_qr: bool` (true at launch) to `AuthPage`; extract `request_qr(&self, sender)` from `switch_method`'s QR branch (error → toast and `AuthMsg::State(WaitPhoneNumber)`); `switch_method` calls it; in `show_state` the first `WaitPhoneNumber` clears `asks_qr`, calls `request_qr` and shows `Step::Loading`, later ones show `Step::Phone`.
  - `src/bench/shots.rs`: `login_steps` starts with `Step::Auth(AuthorizationState::WaitPhoneNumber)` before the QR state.
  - `CLAUDE.md` (symlink to `AGENTS.md`): update the scope line, the `features/auth/` row and the "Leaving QR login or the code step" convention as described in the Decision section.
  - Done when `make fmt && make fast-check` is clean and the acceptance criteria above hold; nothing is committed.
