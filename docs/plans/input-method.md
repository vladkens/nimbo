# Input method insertion, a spike

A macOS input method (InputMethodKit) that commits dictated text into the focused field, so an app can insert text with no Accessibility permission, no admin and no clipboard. A spike to measure, not toolkit code yet.

Spike: `spikes/input-method/` (Swift; `build.sh` builds `target/`: `WavoIM.app` keyboard type, `WavoPalette.app` palette type, `WavoPaletteHidden.app` palette type with `ComponentInvisibleInSystemUI`, and `ctl`, which registers, enables, selects, lists sources and sends text over CFMessagePort `me.vladkens.wavo.<id>`). Tested on trivm `nimbo-mac` (macOS 27.2, admin user, SIP off).

## Leads

- Apple's own dictation is a palette input method: `/System/Library/Input Methods/DictationIM.app` has `InputMethodType = palette` and `ComponentInvisibleInSystemUI = true`; so are the Character Viewer (`CharacterPalette.app`), the Kana palette and Assistive Control. A palette is selected beside the keyboard layout, not instead of it.
- nimbo's global hotkey (`src/platform/macos/app/hotkey.rs`): an active `CGEventTap` (session tap, `Default` options) needs Accessibility; without it the Carbon `RegisterEventHotKey` fallback (`hotkey/carbon.rs`) works with no permission, chords only (press and release), no modifier-alone hotkey.

## Tasks

- [x] Spike builds (Developer ID signed)
- [ ] Install and enable without admin: dialogs, logout
- [ ] Switch flow: timing, flicker shots, previous layout (Russian) intact
- [ ] Palette flow: insert with the layout untouched
- [ ] Apps: TextEdit, Notes, Safari, Chrome, Terminal, Electron/VS Code; multi-line, Enter, ⌘Z, secure fields
- [ ] Permissions: TCC asks nothing; the whole Wavo flow for a non-admin
- [ ] Verdict

## Findings
