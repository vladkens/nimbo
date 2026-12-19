# nimbo and other desktop toolkits

What nimbo and the Rust toolkits iced, Tauri, egui, Xilem, Slint and GPUI (with GPUI Kit) give a
desktop app, and how it stands against Qt, SwiftUI and Electron
([below](#beyond-rust-qt-swiftui-electron)), checked against each one's source, docs and releases
on 2026-12-04.

Versions: nimbo 0.1, iced 0.14, Tauri 2.13, egui 0.38 (with eframe), Xilem 0.5, Slint 1.19,
GPUI as `gpui-pre` 0.3.15 (a weekly snapshot of Zed's) with GPUI Kit 0.12.

✓ built in (for Tauri: an official plugin), partial, ✗ missing; a common third-party crate in
brackets; ? could not be confirmed. GPUI has no widgets of its own (Zed's are GPL-3.0), so in the
widget rows "Kit" is what GPUI Kit adds.

## Size and speed

The same counter (a label and two buttons) in each, default features, measured 2026-12-04.

| | Crates macOS / Windows / Linux | Build, s | Binary, MB | Stripped, MB | First frame, ms | Memory, MB |
|---|---:|---:|---:|---:|---:|---:|
| **nimbo** | **15 / 3 / 1** | **11** | **2.3** | **1.8** | **157** | **18** |
| iced | 149 / 153 / 229 | 26 | 10.8 | 8.2 | 183 | 51 |
| Tauri | 203 / 208 / 236 | 34 | 10.2 | 6.7 | 484 | 56 |
| egui | 176 / 174 / 274 | 39 | 14.4 | 11.3 | 222 | 61 |
| Xilem | 220 / 226 / 316 | 41 | 13.1 | 10.2 | 236 | 231 |
| Slint | 246 / 239 / 334 | 50 | 13.6 | 11.3 | 345 | 30 |
| GPUI | 268 / 251 / 310 | 61 | 10.1 | 7.8 | – | 61 |
| GPUI Kit | 387 / 362 / 499 | 111 | 21.1 | 16.2 | 186 | 46 |

- Crates: the packages in `cargo tree -e normal --target <triple>` besides the app, the toolkit's
  own included (nimbo alone brings 14 / 2 / 0).
- Build: a clean `cargo build --release`, one toolkit after another, on an Apple M5, rustc 1.100,
  no compiler cache.
- Binary: the counter's release binary on macOS; Tauri's draws in the system's WebView, which is
  not in it.
- First frame: from the launch until the window shows the drawn counter. Memory: phys_footprint
  of the idle window, Tauri's with its WebKit processes. Medians of 3 launches on an Apple M2,
  macOS 27. GPUI's counter drew no text there, so its first frame is not counted; one Xilem launch
  in three stayed blank.
- A nimbo frame itself, without a window, on the M2: the gallery's view, layout and paint 0.06
  ms, a full raster of its 920×640 window at 2x 0.8 ms; a window rasters only the tiles that
  changed.

## Widgets and layout

Tauri draws HTML in the system's webview, so any web library fills these rows; it is left out of
them.

| | nimbo | iced | egui | Xilem | Slint | GPUI + Kit |
|---|---|---|---|---|---|---|
| Button, check box, switch, slider, picker | ✓ | ✓ | ✓ switch only as a demo | ✓ dropdown in Masonry only | ✓ | Kit ✓ |
| Text field, multi-line, password | ✓ | ✓ | ✓ | partial: no password | ✓ | Kit ✓, also a code editor |
| Number field, stepper | ✗ | ✗ (iced_aw) | partial: `DragValue` | partial: Masonry only | ✓ `SpinBox` | Kit ✓ |
| Styled text runs / markdown | ✓ / ✗ | ✓ / ✓ | ✓ / ✗ (egui_commonmark) | ✗ / ✗ | ✓ / partial | ✓ / Kit ✓, also HTML |
| Virtual list, 100k+ rows | ✓ fixed rows; a lazy column of any heights | ✗ | partial: fixed heights | ✓ no scrollbar yet | ✓ | ✓ |
| Table with columns / tree | ✗ grid of equal columns / partial: disclosure | ✓ new in 0.14 / ✗ | ✓ egui_extras / partial | ✗ / ✗ | partial: text cells / ✗ | Kit ✓ / ✓ |
| Tabs / split panes | ✓ / ✓ | ✗ (iced_aw) / ✓ | ✗ (egui_dock) / ✓ panels | ✗ / ✓ | ✓ / ✗ | Kit ✓ / ✓, also a dock |
| Date / colour picker | ✓ / ✗ | ✗ / ✗ (iced_aw) | ✓ / ✓ | ✗ / ✗ | ✓ / ✗ | Kit ✓ / ✓ |
| Modal / popover / tooltip | ✓ / ✗ / ✓ | partial / ✗ / ✓ | ✓ / ✓ / ✓ | ✗ / partial / partial | partial: a window / ✓ / ✓ | Kit ✓ / ✓ / ✓, also sheets |
| Charts / 2D canvas | ✗ / partial: no filled paths | ✗ (plotters-iced) / ✓ | ✓ egui_plot / ✓ | ✗ / ✓ | ✗ / partial: `Path` | Kit ✓ 7 kinds / ✓ |
| Images | the OS's decoders: JPEG, PNG, GIF, HEIC and WebP where the OS has them; SVG icons | ✓ SVG | ✓ SVG, animated | partial: pixels in; SVG | ✓ SVG, animated | ✓ SVG, animated |
| Layout | rows, columns, grid of equal columns, wrap, overlays | rows, columns, grid, stack, wrap | immediate placer, grid; no flex | flex, grid | layouts, flexbox | flex and grid (Taffy) |
| Animation | partial: tweens of a value | partial: tweens | partial: tweens | partial: frame hooks | ✓ states, springs | ✓ springs |
| Follows the OS's dark mode / accent colour | ✓ / ✓ | ✓ / ✗ | ✓ / ✗ | ✗ / ✗ | ✓ / ✓ | ✓ / ✗ |
| Own look | headless behaviours with your drawing; style traits per widget | style closures, 22 themes | `Visuals` per `Ui` | properties per widget | fluent, cupertino, material, cosmic, qt styles | everything drawn; Kit JSON themes |

## Text and input

Tauri's text is its webview's: WebKit on macOS and Linux, Chromium on Windows.

| | nimbo | iced | egui | Xilem | Slint | GPUI + Kit |
|---|---|---|---|---|---|---|
| Shaping | the system's: CoreText, DirectWrite, HarfBuzz | own: cosmic-text | own: harfrust | own: parley | own: parley | CoreText, DirectWrite; cosmic-text on Linux |
| Input methods, three OSes | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| Right-to-left text / mirrored layout | partial: not on Linux / ✗ | partial / ✗ | ✗ / ✗ | partial / ✗ | partial / ✗ | partial / Kit ✓ |
| Spell checking | ✓ the OS's checker | ✗ | ✗ | ✗ | ✗ | Kit partial: a hook, no checker |
| Translations | ✓ one TOML file of every language, plural forms | ✗ | ✗ | ✗ | ✓ gettext, plural forms | Kit partial: its own strings |
| Focus, Tab order, shortcuts | ✓ | partial: Tab by hand | ✓ | partial: no shortcuts | ✓ | ✓ actions, keymaps |

## OS integration

| | nimbo | iced | Tauri | egui | Xilem | Slint | GPUI + Kit |
|---|---|---|---|---|---|---|---|
| Tray icon with a menu | ✓ | ✗ (tray-icon) | ✓ | ✗ (tray-icon) | ✗ (tray-icon) | ✓ | ✗ (tray-icon) |
| Global hotkeys | ✓ also a modifier alone (macOS, Windows), Wayland through the portal | ✗ (global-hotkey) | ✓ not on Wayland | ✗ (global-hotkey) | ✗ (global-hotkey) | ✗ (global-hotkey) | ✗ (global-hotkey) |
| Native menu bar: macOS's, a window's on Windows and Linux | ✓ | ✗ (muda) | ✓ | ✗ drawn in the window (muda) | ✗ (muda) | ✓ drawn on Linux | partial: macOS only; Kit draws one elsewhere |
| Native context menus | ✓ | ✗ (iced_aw, drawn) | ✓ | ✗ drawn | ✗ | partial: macOS; Windows ? | ✗ drawn; Kit native on macOS, Windows |
| File panels: open, save, folders, several | ✓ | ✗ (rfd) | ✓ | ✗ (rfd) | ✗ (rfd) | ✗ (rfd) | ✓ no type filters |
| System alerts | ✓ | ✗ (rfd) | ✓ | ✗ (rfd) | ✗ (rfd) | ✗ (rfd) | partial: drawn on Linux |
| Clipboard | text, HTML, image, files | text | text, image; HTML written only | text, image | text in fields | text in fields | text, image; files read only |
| Drag and drop with other apps | files in; out files, text, HTML, image | files in | files in; out ✗ (tauri-plugin-drag) | files in | ✗ | only with the Qt backend | files in; out on macOS and Wayland |
| Drag and drop inside the app | ✗ built by hand | ✗ | ✓ HTML5 | ✓ | ✗ | ✓ | ✓ |
| System notifications | ✗ | ✗ (notify-rust) | ✓ | ✗ (notify-rust) | ✗ | ✗ | ✓ |
| Launch at login | ✓ macOS 13+ | ✗ (auto-launch) | ✓ | ✗ (auto-launch) | ✗ | ✗ | ✗ |
| One instance, a second launch's message | ✓ | ✗ | ✓ | ✗ | ✗ | ✗ | ✗ |
| Keychain | ✓ | ✗ (keyring) | ✗ (keyring) | ✗ (keyring) | ✗ (keyring) | ✗ (keyring) | ✓ |
| Settings and window frames kept | ✓ | ✗ | ✓ | ✓ eframe, opt-in | ✗ | ✗ | ✗ |
| HUD: on top, never takes focus | ✓ also Wayland's layer shell | partial | partial (tauri-nspanel) | partial | partial | partial | ✓ |
| Badge on the icon / attention | ✓ / ✓ | ✗ / ✓ | ✓ / ✓ | ✗ / ✓ | ✗ / ✗ | ✗ / ✗ | ✗ / ✓ |
| Files and links the OS opens with the app | ✓ | ✗ | ✓ | ✗ | ✗ | ✗ | partial: macOS only |
| System events: sleep, lock, network, displays | ✓ also the lid, audio devices | ✗ | ✗ | ✗ | ✗ | ✗ | partial: sleep, displays |
| A paste into another app | ✓ the clipboard given back | ✗ | ✗ | ✗ | ✗ | ✗ | ✗ |
| Screen readers: macOS / Windows / Linux | ✓ / ✓ / ✗ own adapters | ✗ / ✗ / ✗ | ✓ / ✓ / ? the webview's | ✓ / ✓ / ✓ AccessKit | ✓ / ✓ / ✓ AccessKit | ✓ / ✓ / ✓ AccessKit, Qt | ✓ / ✓ / ✓ AccessKit, roles set by the app or Kit |

## Development

| | nimbo | iced | Tauri | egui | Xilem | Slint | GPUI + Kit |
|---|---|---|---|---|---|---|---|
| API model | immediate: a view over `&mut self` | Elm: messages, update, view | a web frontend, Rust commands over IPC | immediate | reactive views over a retained widget tree | `.slint` markup with bindings; Rust, C++, JS, Python | entities and views, Tailwind-like styles |
| Headless tests | ✓ clicks, keys, pixels, the screen reader's tree | ✓ `iced_test` | partial: mocks; WebDriver not on macOS | ✓ `egui_kittest` | partial: widgets only | partial: internal crate, a paid add-on | ✓ `gpui::test`; Kit's queries, no pixels |
| Docs | rustdoc, each block beside SwiftUI's with a picture, a gallery | a book, unfinished; examples | ✓ guides | a web demo, API docs | API docs, a tutorial | ✓ guides, live preview, LSP | API docs; Kit's site |
| Beyond the desktop | ✗ | web | iOS, Android | web, Android | web (a separate backend), Android | web, Android, iOS, microcontrollers | web, iOS |
| Renderer | own, on the CPU | wgpu, tiny-skia on the CPU | the system's webview | wgpu or OpenGL | Vello on wgpu | FemtoVG, Skia, own software | Metal, DirectX 11, wgpu |
| Maturity | 0.1, first release | 0.x, a release a year; COSMIC | 2.x, stable since 2024 | 0.x, a release every 2 months; Rerun | 0.x, alpha | 1.x, stable since 2023 | 0.x, weekly, breaking; Zed |
| License | MIT | MIT | MIT / Apache-2.0 | MIT / Apache-2.0 | Apache-2.0 | GPL-3.0, royalty-free or commercial | Apache-2.0 |

## Beyond Rust: Qt, SwiftUI, Electron

Qt 6.12 (Widgets and QML), SwiftUI with AppKit on the macOS 27 SDK, Electron 45.6.

| | nimbo | Qt 6 | SwiftUI + AppKit | Electron |
|---|---|---|---|---|
| Language, runtime | Rust; one binary | C++, QML with JavaScript, Python (PySide6); Qt's libraries | Swift; the frameworks in macOS | JavaScript, HTML, CSS; Chromium and Node.js in each app |
| Platforms | macOS 11+, Windows 10+, Linux (GTK 3) | macOS 14.4+, Windows 10+, Linux; also mobile, embedded, web | macOS only on the desktop; also iOS, watchOS, tvOS, visionOS | macOS 13+, Windows 10+, Linux |
| Look | own drawing after macOS System Settings | Widgets: drawn in the OS's style (macOS, Windows 11), Fusion on Linux; QML: own styles | the OS's own controls | HTML and CSS; native menus, dialogs, tray |
| Counter on disk, macOS | 1.8 MB | the app plus 23 MB of Qt's libraries | 57 KB | 257 MB of Electron before the app's code |
| Text | the OS's shaping and spell checker | HarfBuzz, the OS's fonts; no spell checker (Sonnet) | TextKit, CoreText; the OS's spell checker | Chromium's; spell checking the OS's on macOS, Hunspell elsewhere |
| Translations, mirrored layout | ✓ / ✗ | ✓ Qt Linguist / ✓ | ✓ string catalogs / ✓ | the web's |
| Widget breadth | basic controls, lists, forms ([above](#widgets-and-layout)) | ✓ tables, trees, charts, a web view, printing | ✓ tables, outlines, charts (Swift Charts) | any web library |
| Tray icon with a menu | ✓ | ✓ | ✓ `MenuBarExtra`, macOS 13+ | ✓ |
| Global hotkeys | ✓ | ✗ (QHotkey; KGlobalAccel on KDE) | ✗ in-app only (KeyboardShortcuts) | ✓ Wayland through the portal |
| Keys and a paste into other apps | ✓ the clipboard given back | ✗ | ✗ `CGEvent` by hand | ✗ (nut.js) |
| Focus of other apps | ✓ the app, window, a password field | ✗ | partial: the frontmost app; the rest through AX by hand | ✗ |
| Launch at login | ✓ macOS 13+ | ✗ | ✓ `SMAppService`, macOS 13+ | partial: macOS, Windows |
| One instance, a second launch's message | ✓ | partial: `QLockFile`, `QLocalServer` by hand | ✓ the OS's | ✓ |
| Keychain | ✓ | ✗ (QtKeychain) | ✓ Security framework | partial: `safeStorage` encrypts, the app stores |
| Permissions | ✓ Accessibility, Input Monitoring, microphone | partial: camera, microphone, location, Bluetooth, contacts, calendar | ✓ each framework's | partial: macOS Accessibility, media |
| Drag and drop with other apps | files in; out files, text, HTML, image | ✓ both ways, any type | ✓ both ways, `Transferable` | in ✓; out files only |
| Clipboard | text, HTML, image, files | ✓ any type | ✓ any type | text, HTML, RTF, image, bookmark; files ? |
| System notifications | ✗ | partial: a tray balloon (KNotifications) | ✓ UserNotifications | ✓ |
| Screen readers: macOS / Windows / Linux | ✓ / ✓ / ✗ | ✓ / ✓ / ✓ | ✓ / – / – | ✓ / ✓ / ? Chromium's |
| Tests | ✓ headless: clicks, keys, pixels, the screen reader's tree | ✓ Qt Test: clicks, keys, offscreen; Squish, paid | partial: UI tests drive the real app (ViewInspector) | partial: WebdriverIO, Playwright (experimental) drive the real app |
| Maturity | 0.1, first release | since 1995; KDE, industrial and car UIs | since 2019; Apple's own apps | since 2013; VS Code, Slack, Discord |
| License, cost | MIT | LGPL-3.0 (some modules GPL-3.0 only) or a paid commercial license | Apple's, free; a Mac to build, $99 a year to sign for outside the App Store | MIT |

- Counter on disk: nimbo's stripped binary; SwiftUI's built with `swiftc -O`, stripped; Qt's
  libraries a Widgets window loads on macOS (QtCore, QtGui, QtWidgets, QtDBus, the Cocoa and
  macOS style plugins, arm64, from Qt 6.12.1's PySide6 wheel); Electron's macOS arm64 app,
  unpacked (121 MB zipped). Memory isn't compared: none of these three was launched for this page.
- Qt is the broadest and oldest: every widget a desktop app needs, accessibility on all three
  OSes, any type through the clipboard and drag and drop, mobile and embedded too. What it leaves
  out is the OS around the window: global hotkeys, launch at login, a keychain, notifications,
  input into other apps; KDE Frameworks and third-party libraries fill some of it.
- SwiftUI is the reference nimbo's components follow, and on a Mac it is the native answer: the
  OS's own controls, tiny apps, every Apple framework at hand. It runs on Apple's systems only,
  and global hotkeys or typing into other apps go through AppKit, Carbon and Accessibility by
  hand.
- Electron brings the web's ecosystem and the OS's shell in one API (tray, global shortcuts,
  notifications, one instance), at the size of a browser in every app; it can't type or paste
  into other apps nor see their focus, and launch at login has no Linux.

## Where nimbo leads

- The OS around the window in one crate, on three systems: tray, global hotkeys, launch at login,
  one instance, keychain, alerts, file panels, native menus, a badge, files and links opened with
  the app, sleep, lock and network. Only Tauri comes close, through plugins and a webview; the
  others need a crate per item, where one exists.
- The system's text on each OS (CoreText, DirectWrite, HarfBuzz with FreeType) and its spell
  checker; translations with plural forms, which only Slint also has.
- Small and light: the fewest crates, the fastest build, the smallest binary and memory
  ([above](#size-and-speed)); no GPU or driver, and an idle window draws nothing.
- Tests drive the app headless and check the pixels the window shows and what a screen reader
  reads, in parallel.

## Where nimbo lags

- Screen readers on Linux: none yet, while egui, Xilem, Slint and GPUI reach AT-SPI through
  AccessKit.
- Maturity: a first release, one author, no community yet; Slint and Tauri are stable 1.x and 2.x
  with users behind them.
- Widget breadth: no table, tree, colour picker, number field, markdown, charts or popover; GPUI
  Kit, egui and Slint have most of them.
- No system notifications, which Tauri and GPUI have.
- The desktop only: no web or mobile target, which all the others have in some form.
- No GPU: no shaders or effects beyond rounded rects, gradients and shadows, no filled paths;
  GPU toolkits do more on screen for the same CPU.
- Right-to-left text isn't laid out on Linux and no layout mirrors; GTK 3 scales Linux windows by
  whole numbers only; animation has no springs.
