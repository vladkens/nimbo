## v0.2.7 – 2026-12-28

### Features

- Added `Paste::trusted`: an app that knows it has Accessibility pastes without that check (#222)

### Fixes

- Fixed `permissions::accessibility()` bringing up macOS's own dialog before 27.3 when the app has no access, at a launch too: it is Apple's plain check again, which may not see access given to a running app until the app is started again (#222)

**Full Changelog**: https://github.com/vladkens/nimbo/compare/v0.2.6...v0.2.7

---

## v0.2.6 – 2026-12-28

### Fixes

- Fixed `permissions::accessibility()` not seeing access given or taken back until the app was restarted: always on macOS 27.3+, now and then before it (#221)

**Full Changelog**: https://github.com/vladkens/nimbo/compare/v0.2.5...v0.2.6

---

## v0.2.5 – 2026-12-28

### Fixes

- Fixed macOS saying that the input method "is not open anymore" after some updates of its app, and the input method staying off then (#220)

**Full Changelog**: https://github.com/vladkens/nimbo/compare/v0.2.4...v0.2.5

---

## v0.2.4 – 2026-12-28

### Features

- Added a mixed check box: `Ui::toggle_sources` is one toggle over many rows, on when all are, off when none and mixed (a dash) otherwise, as SwiftUI's `Toggle(sources:)` (#219)
- Added `TokenField`: the app's tokens as chips inside a text field, as Mail's To field and `NSTokenField`, made from the text typed up to a comma or a semicolon, a paste or a suggestion picked (#219)
- Added text input suggestions: `TextField::suggestions` shows a list of `Suggestion` rows under the field as the person types, picked with the arrows, Enter, Tab or a click, as SwiftUI's `.textInputSuggestions` (#219)
- Added `NotInserted::Reopen`: names the app in front that was open before it could know the input method and takes text once the user reopens it (#216)

### Fixes

- Fixed the input method on a Mac with a keyboard layout of its own in `~/Library/Keyboard Layouts`: System Settings showed no "Allow" sheet, and Safari, Notes, TextEdit and other sandboxed apps took no text (#216)
- Fixed an input method deleted by hand and installed again staying off, though macOS still allowed it (#216)

**Full Changelog**: https://github.com/vladkens/nimbo/compare/v0.2.3...v0.2.4

---

## v0.2.3 – 2026-12-25

### Breaking Changes

- `Snapshot::missing` of the system clipboard names the types it couldn't read (`Vec<String>`) instead of counting them (#211)

### Features

- Added `nimbo::input_method` on macOS: an app types text into the focused field of any app through a hidden input method of its own, with no Accessibility, no administrator and no clipboard; the user allows it once in System Settings (#212, #214)
- Added gallery blocks for permissions, a global hotkey, pasting into another app and launch at login (#210)

### Fixes

- Fixed a paste losing the clipboard's image, or leaving the pasted text on it, when the app that copied it gives its data late or another program writes the pasted text back (#211)

### Improvements

- A paste that can't give the whole clipboard back now says why on stderr (#211)

**Full Changelog**: https://github.com/vladkens/nimbo/compare/v0.2.2...v0.2.3

---

## v0.2.2 – 2026-12-23

### Features

- Added the OS's own notifications (`nimbo::notification`): a banner with a title and a body on macOS, Windows and Linux, replaced by its id (#200)
- Added charts (`ui.chart`) in SwiftUI Charts' shape: bar, line, point, rectangle and rule marks over two axes with round ticks, annotations, and the x under the pointer shared between charts (#204)
- Added a graphical date picker (`GraphicalDatePickerStyle`): a month to pick a day from, in macOS Calendar's look, with keys and a range; weeks start on the OS's first weekday (`DateFormat::first_weekday`), and `Date` gained weekday and month arithmetic (#207)
- Added `ui.group_box`, SwiftUI's `GroupBox` (#203)
- Added `ui.navigation_title` with `ui.toolbar_title_display_mode`, a view's title in the toolbar (#203)
- Added callouts at a tray icon (`Ui::callout`, `Ui::tray_icon`) (#203)
- Added `permissions::accessibility_prompts()`: whether macOS shows its dialog for Accessibility, so an app can explain the steps where it doesn't (#209)

### Fixes

- Fixed Accessibility on macOS 27.3: checking it no longer makes macOS treat the app as denied and hide its dialog, it reads true only for control of every app (not Choose Apps), and `request_accessibility()` opens System & App Protection Override, as macOS shows no dialog there (#209)
- Fixed boxes laid out between two pixels: the layout now runs on the window's pixel grid, so a switch's knob no longer sits off-centre at 1x (#202, by @zoom1fy, #205)
- Fixed a canvas drawing quads, images, lines and glyphs by kind instead of in the order of its calls (#203)
- Fixed SIGTERM killing a macOS app without running `on_quit` (#203)
- Fixed a wide window at a tray icon landing off its icon (#203)
- Fixed a row's message moving a field taller than the theme's (#205)
- Fixed short segments of a segmented picker shrinking to slivers (#203)

### Improvements

- Moved the theme's layout values onto a 4-point grid: form rows are 36 pt, menus 24 pt high, with the gaps and insets around them (#205, #206)
- The harness now panics on a duplicate element id in every build profile, not only in debug (#203)
- Gave the macOS tray menu's digits one width, so times in a column line up (#200)
- Joined the popover's arrow to its box and lightened dark menus and popovers against the window (#203)

**Full Changelog**: https://github.com/vladkens/nimbo/compare/v0.2.1...v0.2.2

---

## v0.2.1 – 2026-12-21

### Features

- Added overlays at a tray icon (`Anchor::Icon`): under the menu bar's icon or above the taskbar's, on the icon's screen (#198)

### Fixes

- Fixed a settings store opened again after its handles were dropped returning its old values instead of reading the file (#197)

**Full Changelog**: https://github.com/vladkens/nimbo/compare/v0.2.0...v0.2.1

---

## v0.2.0 – 2026-12-19

### Breaking Changes

- Translations come from one `locales.toml`, every language side by side, in place of a gettext `.po` file per language: `Config::localizations` takes its text, and `tn!` takes an integer count (#196)
- Containers return `InnerResponse { response, inner }`: the container's own response and what its closure returned, named apart; disclosure groups, tabs and menus put the content's result in `inner` (#195)
- Removed `Style::grow()`, which grew both ways: a style names its axes, `.w(grow()).h(grow())` (#195)
- Removed `Picker::width` and `Picker::max_width`: `ui.frame` and `ui.max_frame` size a picker (#195)
- A list's `Selection` holds the app's own keys (`List::key`), and `select` and `toggle` take a key (#195)
- Every menu label shows the menu indicator, as SwiftUI's `Menu`; `ui.menu_indicator(Visibility::Hidden)` hides it (#195)
- `Dialog` is no longer `Copy` or `Clone`, and `Ui::dialog_behavior` takes the dialog's text field and its disabled buttons (#175, #195)
- `Harness::new` builds the first frame (#195)
- `TrayIcon::Path` holds a list of paths, each in its own colour or the template's (#194)

### Features

- Added `check_localizations`, one test of the app that fails on a string with no translation or a broken file, and rewrites the file with `NIMBO_WRITE_LOCALES=1` (#196)
- Added plural forms for every language by CLDR's rules, and keys in any language, named by `source` in the file (#196)
- Added contexts for one text in two places: `t!(context = "short month", "May")` (#196)
- Added a navigation stack: pages pushed inside a view over a path the app keeps, a bar with a back button, a title and actions, and the pages under the top one kept as they were, with their scroll and focus (#175)
- Added popovers with an arrow at their anchor, kept in the window, with Tab and Escape inside (#194)
- Added a text field in the in-window dialog, for a name: it opens with its text selected, Return chooses the default button and Escape cancels (#175)
- Added invalid input: `ui.invalid(message)` gives a field a red frame, shows the message under a form row or a dialog's field and tells screen readers; `Dialog::disabled` disables the action button (#195)
- Added sizing a widget in SwiftUI's way: `ui.frame`, `ui.min_frame` and `ui.max_frame` (#195)
- Added links in text, opened by a click in selectable text; web and mail links open in the system's apps by default, and an app can open them its own way (#172)
- Added a selection area around selectable text, and text lines aligned in their box (#194)
- Added monospaced digits (`Font::monospaced_digit`) (#195)
- Added window levels: a window kept above the others (`WindowLevel`), except on Wayland (#195)
- Added the system's reduce motion setting, followed live: switches, chevrons and dialogs move instantly while it is on (#195)
- Added a radio group picker style (#195)
- Added menus with an icon or any content as their label (#195)
- Added `Ui::timer` for work every period (#195)
- Added a list's context menu on a clicked row outside the selection (#194)
- Added overlays that take the pointer (`Config::allows_hit_testing`): clicks, hover and the pointing hand on a card over other apps, while the app in front keeps the focus and the keys; clicks on their clear pixels go through (#178, #194)
- Added the app's credits in the About window (#194)
- Added tray icons with paths in their own colours (`TrayPath::color`) (#194)
- Added the back and forward chevron, circle, check circle, more and cloud download icons (#175, #194)
- Added Home, End, Page Up and Page Down on sliders, and Enter on a focused button on Windows and Linux (#195)

### Fixes

- Fixed selectable text taking every right-click for its own edit menu: with nothing selected, the menu of the element around it opens (#171)
- Fixed a window opening without the focus on macOS 14+ when the app was started from a background process, such as a terminal that runs its shells under one (#174)
- Fixed a duplicate element id, a panic in debug builds, for an info or warning mark on a form row's label (#176)
- Fixed a tooltip showing over the menu a quick click had opened (#195)
- Fixed a tall tooltip running out of the window (#194)

### Improvements

- A placeholder that differs between a translated text and its arguments fails the build (#196)
- Improved text wrapping: a line also breaks after a hyphen, a slash or a dash before a letter, as macOS does, so a long URL wraps instead of moving to the next line whole (#173)
- Improved the pop-up picker: bordered outside a form and borderless inside one (#195)

### Docs

- Added [a guide from `.po` files to `locales.toml`](docs/migrate-po.md) (#196)

**Full Changelog**: https://github.com/vladkens/nimbo/compare/v0.1.1...v0.2.0

---

## v0.1.1 – 2026-12-06

### Features

- Added the permission to record other apps' sound on macOS 14.4+ (System Audio Recording Only): reading it without a prompt, asking for it and opening its pane in System Settings (#169)

**Full Changelog**: https://github.com/vladkens/nimbo/compare/v0.1.0...v0.1.1

---

## v0.1.0 – 2026-12-04

### Features

- Added windows on macOS 11+, Windows 10+ and Linux (GTK 3 loaded at run time, Wayland and X11), drawn by a CPU renderer that repaints only what changed, in the system's light or dark appearance and accent (#2, #3, #9, #10, #61, #84)
- Added input: mouse, trackpad scrolling and pinch, keys, modifiers, cursors, the system's input methods, and keyboard layouts (#4, #11, #13, #74, #82)
- Added text in each system's own fonts and shaping (CoreText, DirectWrite, FreeType with HarfBuzz) with font fallback, colour emoji and the desktop's text scale on Linux (#5, #62, #81, #138)
- Added the UI core in SwiftUI's shape: a view built from the app's state each frame, stacks, grids, scroll views, focus, animations and an environment, with headless behaviours under every widget so an app can draw its own look (#6, #69, #92, #93, #94, #122)
- Added a design system in the macOS System Settings look: buttons, toggles, sliders, pickers, segmented controls, progress, links, tooltips, icons, forms with rows and footers, toolbars in the title bar, dialogs, disclosure groups and a date picker (#14, #20, #28, #57, #71, #73, #137, #150)
- Added text fields with selection, undo, an edit menu, accessories, a search field, secure fields and the system's spell checking (#13, #44, #140, #157)
- Added lazy lists of any length with sections, selection and an inset grouped style, plus menus, tabs, split views and scrolling to an item (#12, #32, #67, #68, #70, #129, #133, #134)
- Added the app's shell: an app without a window, windows opened on demand and controlled from code, a standard menu bar with the app's commands on every system, one instance, and documents and links the system opens with the app (#15, #42, #91, #128, #143, #145, #159)
- Added closing and quitting the app can confirm or cancel, Chrome's press-twice to quit, window frames kept between launches, and the list of displays (#163, #164)
- Added tray icons with menus, titles and a window at the icon, overlay windows that never take the focus, and global hotkeys (#15, #22, #47, #78, #80, #90, #152)
- Added the system around the app: launch at login, file panels, alerts with the app's buttons, the keychain, settings kept on disk, a badge on the app's icon, asking for attention, keeping the display on, hiding the pointer while typing, sleep, lock and network events, the app's light or dark on the system's parts, and the app's folders (#15, #29, #139, #141, #142, #144, #146, #147, #148, #153, #155, #156, #158)
- Added drag and drop and a typed clipboard: files dropped on a window, text, HTML, images and files dragged out of it or copied (#29, #149, #154, #161)
- Added the system's own context menus with icons, and drawn menus with a style (#56, #136, #151)
- Added helpers for apps that type for the user: posted shortcuts, a paste into the app in focus that gives the clipboard back (portals and the virtual keyboard on Wayland, Hyprland and Sway too), which app and window has the focus, and macOS permissions (#23, #24, #33, #42, #45, #126, #127)
- Added screen readers on macOS (VoiceOver) and Windows (UI Automation: Narrator, NVDA), reading and operating every widget (#41, #160, #162)
- Added translations from gettext catalogs with `t!` and `tn!`, plural forms, and the library's own strings in 12 languages (#75, #85, #86, #87)
- Added photos decoded by the system at the size they show, SVG icons and images from pixels (#21, #72)
- Added the audio input's connection and the laptop's lid, with their changes (#49, #58)
- Added a launcher entry and icon on Linux, a window icon on Windows and X11, and uninstalling the app's traces (#35, #38, #42)
- Added a headless harness: tests click, type and check pixels and what a screen reader reads, without a window, in parallel (#16, #41)

### Docs

- Added a gallery of every building block beside its SwiftUI counterpart with pictures, examples, and a comparison with other toolkits (#123, #132)

**Full Changelog**: https://github.com/vladkens/nimbo/commits/v0.1.0
