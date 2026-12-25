# Input method insertion

A macOS input method (InputMethodKit) that commits dictated text into the focused field, so an app can insert text with no Accessibility permission, no admin and no clipboard. First a Swift spike to measure (removed, in this branch's history), then the nimbo feature in Rust.

Done: 2026-12-25

## Result

`nimbo::input_method` (macOS; elsewhere every call says unsupported or not installed). An app ships a hidden palette input method, the same kind as Apple's `DictationIM.app`, built from its own Rust binary: `input_method::serve()` is the IM's `main`, `info_plist()` writes its Info.plist, the bundle sits in the app's `Contents/Library/Input Methods/`. `InputMethod::bundled()` finds it; `status()` (`NotInstalled`, `Outdated`, `Disabled`, `Unselected`, `Ready`), `install()` (copies into `~/Library/Input Methods`, no admin; an update replaces the old process, starts the new one and reselects it, or apps keep dead sessions), `enable()` (quits System Settings, one consent sheet, selects once allowed), `uninstall()`; `client()` (the focused app's bundle id and whether its field is secure, for the caller's newline policy) and `insert(text)`.

`insert` confirms delivery: the IM reads the client's selection and length before and after `insertText:` for up to 250 ms. `Inserted { confirmed }`, or `NotInserted`: `NotRunning`, `Untrusted`, `NoClient` (no field, or a dead session: selection `NSNotFound` and length `i32::MAX`, refused before sending, which is what both losses below were); all of them safe to paste instead, except `NoAnswer` (the text may be in the field). A field that never moves is `confirmed: false`, not an error: Rex takes the text and tells the same selection and length as before (found on 2026-12-25), and a paste would type it twice. The app↔IM socket checks the code signature both ways (same Team ID, hardened runtime, no injection entitlements). Verified on `nimbo-mac` (macOS 27.2) in TextEdit, Notes, Safari, Chrome, Terminal and VS Code, and the gallery's "Insert into an app" block; not verified: a standard account, logout or reboot, other macOS versions, other apps (below).

## The nimbo feature

Rust, objc2, no Swift: `src/input_method.rs` (API, docs), `src/input_method/bundle.rs` (Info.plist, install copy; unit tests), `src/platform/macos/app/input_method.rs` (TIS, the socket client), `input_method/wire.rs` (the app↔IM protocol, the delivery judge, trust rules; unit tests), `input_method/trust.rs` (the peer's signature), `input_method/server.rs` (the IM process: IMK loaded at run time, `NimboInputController` via `define_class!`), `src/platform/input_method.rs` (none elsewhere), `examples/input_method.rs` (the IM binary + a CLI), `scripts/input-method.py` (builds and signs `target/release/examples/Gallery Input.app`).

- [x] API, bundle, protocol, server, example, script build
- [x] VM: install, enable (sheet, no icon key needed), select, insert in the six apps
- [x] VM: update path: old process killed, apps keep dead sessions (typing doesn't revive them) until deselect, 150 ms pause, select (0 ms pause does nothing); `install` starts the new build itself and reselects once its socket answers
- [x] VM: delivery probes per app (below); the two losses (Safari autofocus page with no click, Chrome password) both show `selectedRange` NSNotFound + `length` 2147483647 before the insert: refuse, nothing sent
- [x] Socket with signature checks both ways (review: CFMessagePort let any process type)
- [x] Review 2 fixes: socket in confstr temp dir, fail closed, hardened runtime + no injecting entitlements, trust before reading, wait for the old process
- [x] VM: dead sessions refused before sending (Safari autofocus pages ×3 → `NoClient`); one typed key revives the session, so a paste reaches the field
- [x] VM: System Settings open on another pane (Microphone): the sheet shows; open on Keyboard after a Don't Allow: no sheet. `enable` quits it first: sheet, Allow, Ready
- [x] VM: an ad hoc CLI → `Untrusted` (no team); a Developer ID CLI without the hardened runtime → `Untrusted`
- [x] Gallery block, tests, `make check`; VM: the gallery block typed into TextEdit, the final build updated the installed one in place
- [x] Remove the Swift spike; plan → result; PR

### Probes per app (Rust IM, 2026-12-25, `before → after`, sel `loc+len`, len)

| app | field | before | after | verdict |
|---|---|---|---|---|
| TextEdit | doc | 1+0 / 1 | 5+0 / 5 at 1 ms | confirmed |
| Notes | note | 0+0 / 0 | 15+0 / 15 at 20 ms | confirmed |
| Safari | input, textarea, password | 0+0 / 0 | 12+0 / 0 at 2–22 ms | confirmed (len stays 0) |
| Safari | autofocus input, page just opened, no click | – / 2147483647 | unchanged 250 ms | lost, nothing landed |
| Safari | input in 9 tabs just opened, clicked | 0+0 / 0 | 11+0 / 0 at 5–15 ms | confirmed |
| Chrome | input, textarea | 0+0 / 0 | 12+0 / 0 at 0.4–8 ms | confirmed |
| Chrome | password | – / 2147483647 | unchanged | lost, field empty |
| Terminal | prompt | 74+0 / 103 | 76+0 / 116 at 6 ms | confirmed by length (sel moves oddly) |
| VS Code | editor | 0+0 / 0 | 15+0 / 0 at 0.5 ms | confirmed |

## Leads

- Apple's own dictation is a palette input method: `/System/Library/Input Methods/DictationIM.app` has `InputMethodType = palette` and `ComponentInvisibleInSystemUI = true`; so are the Character Viewer (`CharacterPalette.app`), the Kana palette and Assistive Control. A palette is selected beside the keyboard layout, not instead of it.
- nimbo's global hotkey (`src/platform/macos/app/hotkey.rs`): an active `CGEventTap` (session tap, `Default` options) needs Accessibility; without it the Carbon `RegisterEventHotKey` fallback (`hotkey/carbon.rs`) works with no permission, chords only (press and release), no modifier-alone hotkey.

## Tasks

- [x] Spike builds (Developer ID signed)
- [x] Install and enable without admin: dialogs, logout
- [x] Switch flow: timing, flicker shots, previous layout (Russian) intact
- [x] Palette flow: insert with the layout untouched
- [x] Apps: TextEdit, Notes, Safari, Chrome, Terminal, Electron/VS Code; multi-line, Enter, ⌘Z, secure fields
- [x] Permissions: TCC asks nothing; the whole Wavo flow for a non-admin
- [x] Verdict

## Verdict

Ship the **palette** path, not the switch path. A hidden palette input method (`InputMethodType = palette`, `ComponentInvisibleInSystemUI = true`, the same keys as Apple's own `DictationIM.app`) stays selected beside the person's layout and inserts into the focused field with the layout, the menu bar and the clipboard untouched; it needs no Accessibility, no Input Monitoring, no admin and no logout. Its one visible cost is a single consent sheet in System Settings at setup. What it still needs before shipping: delivery confirmation and a fallback for the cases where IMK's session to an app is stale (see "Palette flow"), and newline handling per app (a `\n` runs the line in Terminal).

The switch path (a keyboard-type IM selected per dictation) works when IMK cooperates (9–11 ms) but often doesn't (no activation until the next key press), flickers the menu-bar indicator, turns the Input menu on for ABC-only accounts, and as an enabled ASCII-capable source can be picked by password fields instead of ABC. yappy needs focus-stealing panels to make it hold.

### Setup a person sees (palette only)

1. Wavo copies the bundle into `~/Library/Input Methods` (no admin) and calls `TISEnableInputSource`.
2. System Settings › Keyboard opens with "Allow “Wavo” to enable “…”? The developer of the input source will be able to access anything you type with this input source…" [Don't Allow] [Allow]. No password.
3. Wavo calls `TISSelectInputSource` on it once: no dialog, nothing in the menu bar (checked on an ABC-only account: no Input menu appears), not listed under Input Sources. The selection persists in `com.apple.HIToolbox` `AppleSelectedInputSources` (palette + layout), so it should survive a logout (not tested).

## Findings

### Install and enable (2026-12-25)

- Copying the bundles into `~/Library/Input Methods` is enough for TIS to list them (`TISRegisterInputSource` returns 0 too). No admin password anywhere, no logout: the IM worked right after enabling.
- `TISEnableInputSource` returns 0 at once but enables nothing yet: it opens System Settings › Keyboard with a sheet "Allow “<calling app>” to enable “<IM name>”? The developer of the input source will be able to access anything you type with this input source. This could include sensitive information such as your credit card number or home address." [Don't Allow] [Allow]. One sheet per call, the same text for keyboard and palette sources; while System Settings is already open a second call shows nothing (quit it first).
- Enabling the keyboard-type IM on an ABC-only account makes the Input menu appear in the menu bar and turns the 🌐 key into "Change Input Source"; System Settings lists "ABC and WavoIM". The hidden palette (`ComponentInvisibleInSystemUI`) is not listed there.

### Palette flow, first pass

- A palette IM (`InputMethodType = palette`) is category `PaletteInputSource`. `TISSelectInputSource` on it keeps ABC selected (`TISCopyCurrentKeyboardInputSource` unchanged); IMK starts the IM and calls `activateServer` for the focused client (TextEdit) within ~20 ms.
- `insertText:replacementRange:` from the IM over CFMessagePort put the text into TextEdit: 1.8 ms in the IM, 2.0 ms round trip from the sender. The layout stayed ABC.

### Switch flow (keyboard-type IM), Russian selected

- `TISSelectInputSource` from the IM process takes 0.6–9 ms and returns 0, but IMK's `activateServer` never arrives inside the CFMessagePort callback (a nested run loop there waits the full timeout), so the flow is asynchronous: select, insert on activation, reselect the previous source.
- When the client does activate: activation 0.5–1 ms after the select returns, insert ~1 ms, restore 1–4 ms, **total 9–11 ms**. Often it doesn't: after a quick reselect IMK keeps the old session alive and sends no activation ("warm" controller; inserting into it works: total 40–50 ms with a 30 ms wait), and after a deactivation the client stays disconnected until its next key press. In one run of 10, 5 inserted and then none; after reinstalling the IM, none until a key was typed. yappy's `Sources/Insertion.swift` has the same findings in its comments ("Selecting an input source alone may leave a cold editor disconnected until its first key") and works around them with warm-controller reuse, re-registration and a 1×1 nonactivating panel that steals focus and gives it back.
- The previous layout came back every time: Russian before and after (`TISCopyCurrentKeyboardInputSource`), typing `ghbdtn` afterwards gave `привет`.
- Flicker is visible: a burst of 90 screenshots (~13 per second) over 5 switch inserts caught the menu-bar indicator showing WavoIM's icon instead of "РУ" in 2 frames.

### Palette flow: the palette stays selected

- The hidden palette stays selected beside whatever layout the person picks: switching ABC ↔ Russian leaves it selected, the menu-bar indicator never changes ("РУ" throughout), and typing is untouched (it takes no keys: `recognizedEvents` 0, `handle` false). Typing `ghbdtn` with Russian gives `привет` while it is selected.
- IMK activates it for each app that takes focus (Preview, TextEdit, Safari, Notes, Terminal, VS Code, Chrome, `UserNotificationCenter`): `current` follows the focused app with no key press. After `pkill` IMK relaunched it by itself on the next focus change.
- Insert: 0.3–1.8 ms in the IM (Notes 30 ms), 0.4–2.3 ms round trip from another process.
- Within one app, moving focus between fields re-syncs the session: in a controlled run (Safari: input, textarea, input, password, textarea) all 5 landed in the clicked field. One insert was lost: the first one into a page just opened in a new tab, and one more right after a password field (reported sent, nothing appeared). A shipping version needs a check that the text arrived (yappy reads it back) and a fallback.

### Apps (hidden palette, Russian selected)

| app | single line | multi-line | `\n` | ⌘Z | password field |
|---|---|---|---|---|---|
| TextEdit | ✓ | ✓ | newline | ✓, coalesced with adjacent typing/inserts like typed text | – |
| Notes | ✓ | ✓ | new paragraph | ✓ whole insert | – |
| Safari | ✓ | ✓ textarea | input: becomes a space, no submit, no Enter keydown | – | ✓ inserted (7 dots) |
| Chrome | ✓ | ✓ textarea | input: space, no submit | ✓ whole insert | ✗ reported sent, field empty |
| Terminal | ✓ | – | **runs the line**: `echo wavo-ok\n` executed (unlike ⌘V, which zsh's bracketed paste guards) | – | – |
| VS Code (Electron) | ✓ inline chat and editor | ✓ | newline | ✓ per word (Monaco) | – |

- A password field forces an ASCII-capable keyboard source: Chrome switched to ABC and back to Russian after the field; Safari switched to the keyboard-type WavoIM (enabled, Latin repertoire) and stayed on it after leaving the field. So a keyboard-type IM left enabled can capture the person's layout; a palette-only install avoids that.

### Permissions

- TCC prompted nothing during install, enable, select, insert or the keyboard-type switch. `tccd`'s log shows only `kTCCServiceListenEvent` preflights (`preflight=yes`, no prompt) for the IM processes and `ctl`, the same routine checks WindowServer makes for every GUI process (sshd's own included); no Accessibility, PostEvent or Input Monitoring request. The system TCC.db gained no entry for them.
- The consent sheet is the input-method enable confirmation, not TCC; it asked an admin account for no password.
- nimbo's global hotkey (`src/platform/macos/app/hotkey.rs`): an active session `CGEventTap` (`CGEventTapOptions::Default`), which needs Accessibility, is the primary source and the only one for a modifier-alone hotkey (`right_option`, `fn`) and for swallowing Escape via the tap. Without Accessibility the Carbon `RegisterEventHotKey` fallback (`hotkey/carbon.rs`) works with no permission at all: chords with press and release (so hold-to-talk works), Escape registered while on, even under Secure Input. A listen-only tap would need Input Monitoring instead, which on standard accounts also asks for an admin (not tested here).
- So a non-admin flow: microphone (a TCC prompt any user can answer) + a chord hotkey through Carbon + the palette IM's one consent sheet. Lost for non-admins: a modifier-alone hotkey.

### Not verified

- A standard (non-admin) account: the guest user is an admin, SIP off. The enable sheet asked no password, which points to user-level consent, but a standard user and an MDM that restricts input sources were not tried.
- Logout or reboot with the palette selected; macOS other than 27.2; apps beyond the six above (Slack, Word, Java, Qt, terminal emulators other than Terminal).
- Delivery confirmation in the spike: `client.length()` is useless in Safari (it stays 0 while the text lands); the feature reads the selection too, which Safari moves (see the probes table), and polls for 250 ms.
- One unexplained Enter keydown logged by the Safari page once, during inserts that held no newline.
- Chrome password fields: the session is dead (refused, `NoClient`); whether a paste works there was not checked.

## Rerun

`SIGN="Developer ID Application: …" uv run scripts/input-method.py`, copy `target/release/examples/Gallery Input.app` and `input_method` into the guest, then there (TIS calls need the GUI session: `sudo launchctl asuser 501 sudo -u user ./input_method "Gallery Input.app" …`): `install`, `enable` (click Allow), `status`, `client`, `insert 'text'`; `NIMBO_INPUT_METHOD_TRACE=1` prints the IM's probes. `uninstall` puts the VM back to ABC + Character Viewer.
