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
