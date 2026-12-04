# nimbo and other Rust desktop toolkits

What nimbo and iced, Tauri, egui, Xilem, Slint and GPUI (with GPUI Kit) give a desktop app, checked
against each one's source, docs and releases on 2026-12-04. The size and build time of the same
counter in each are in the [readme](../readme.md).

Versions: nimbo 0.1, iced 0.14, Tauri 2.13, egui 0.38 (with eframe), Xilem 0.5, Slint 1.19,
GPUI as `gpui-pre` 0.3.15 (a weekly snapshot of Zed's) with GPUI Kit 0.12.

✓ built in (for Tauri: an official plugin), partial, ✗ missing; a common third-party crate in
brackets; ? could not be confirmed. GPUI has no widgets of its own (Zed's are GPL-3.0), so in the
widget rows "Kit" is what GPUI Kit adds.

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
| Translations | ✓ gettext `.po`, plural forms | ✗ | ✗ | ✗ | ✓ gettext, plural forms | Kit partial: its own strings |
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

## Where nimbo leads

- The OS around the window in one crate, on three systems: tray, global hotkeys, launch at login,
  one instance, keychain, alerts, file panels, native menus, a badge, files and links opened with
  the app, sleep, lock and network. Only Tauri comes close, through plugins and a webview; the
  others need a crate per item, where one exists.
- The system's text on each OS (CoreText, DirectWrite, HarfBuzz with FreeType) and its spell
  checker; translations with plural forms, which only Slint also has.
- Small and light: the fewest crates, the fastest build and the smallest binary (the
  [readme](../readme.md)); no GPU or driver, and an idle window
  draws nothing.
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
