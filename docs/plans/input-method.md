# Input method insertion, a spike

A macOS input method (InputMethodKit) that commits dictated text into the focused field, so an app can insert text with no Accessibility permission, no admin and no clipboard. A spike to measure, not toolkit code yet.

Spike: `spikes/input-method/` (Swift; `build.sh` builds `target/`: `WavoIM.app` keyboard type, `WavoPalette.app` palette type, `WavoPaletteHidden.app` palette type with `ComponentInvisibleInSystemUI`, and `ctl`, which registers, enables, selects, lists sources and sends text over CFMessagePort `me.vladkens.wavo.<id>`). Tested on trivm `nimbo-mac` (macOS 27.2, admin user, SIP off).

## Leads

- Apple's own dictation is a palette input method: `/System/Library/Input Methods/DictationIM.app` has `InputMethodType = palette` and `ComponentInvisibleInSystemUI = true`; so are the Character Viewer (`CharacterPalette.app`), the Kana palette and Assistive Control. A palette is selected beside the keyboard layout, not instead of it.
- nimbo's global hotkey (`src/platform/macos/app/hotkey.rs`): an active `CGEventTap` (session tap, `Default` options) needs Accessibility; without it the Carbon `RegisterEventHotKey` fallback (`hotkey/carbon.rs`) works with no permission, chords only (press and release), no modifier-alone hotkey.

## Tasks

- [x] Spike builds (Developer ID signed)
- [x] Install and enable without admin: dialogs, logout
- [x] Switch flow: timing, flicker shots, previous layout (Russian) intact
- [x] Palette flow: insert with the layout untouched (first pass, TextEdit)
- [ ] Apps: TextEdit, Notes, Safari, Chrome, Terminal, Electron/VS Code; multi-line, Enter, ⌘Z, secure fields
- [ ] Permissions: TCC asks nothing; the whole Wavo flow for a non-admin
- [ ] Verdict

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
