// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The platform seam: everything that depends on the OS, one module per OS, picked by
//! `target_os` (no trait objects: one implementation per build). The rest of the crate (scene,
//! layout, widgets, the CPU renderer, the harness) is portable and reaches the OS only through
//! the items below. `macos/` is AppKit + CoreText, `windows/` Win32 + DirectWrite, `linux/`
//! GTK 3 (on Wayland or X11) + fontconfig, FreeType and HarfBuzz (all loaded at run time).
//!
//! What a platform module provides (the `use` below fails to build when one is missing):
//!
//! - `pub mod shell`, the loop and the windows ([crate::shell] over it, which keeps each window's
//!   app type and close callback, and the quit hook; ids are `u64`, all on the main thread unless
//!   noted):
//!   - `run(info: &AppInfo, start: impl FnOnce(&mut Main))`: sets the app up, runs `start`, then
//!     the loop until `quit` (not when the last window closes); `quit` in `start` skips the loop;
//!     at the end `crate::shell::finish(close)`: the quit hook, then the windows close; from
//!     `start` until the loop stops, SIGTERM quits as `quit` does, `terminating()` true (macOS,
//!     Linux), and kills again after;
//!   - `open(cfg: &Config, app: Box<dyn App>, ty: TypeId) -> u64`: a window, kept with
//!     `crate::shell::opened(id, ty)` where the platform keeps it, shown in front unless
//!     `cfg.hidden`; `front(id)`, `hide(id)` (off screen, no frames, its app kept: `front` shows it
//!     again), `close(id)` (its runtime dropped, then its close callback from
//!     `crate::shell::closed(id)`), `with_app(id, f: &mut dyn FnMut(&mut dyn App)) -> bool` (not
//!     while the window is busy up the stack; redraws), `send(id, ev: Event) -> Option<bool>` (the
//!     event to its runtime, as input is; `None` while it is busy up the stack or gone),
//!     `control(id, c: Control)` ([crate::Window::zoom] and the rest: `Runtime::control`, then done
//!     as the window's own asks are, below; busy up the stack, tried again a moment later) and
//!     `state(id) -> Option<WindowState>` (the runtime's `window_state`; `None` while busy);
//!   - an overlay (`cfg.overlay`, [crate::Config::overlay]): no frame, transparent (the renderer's
//!     `transparent`, the buffer's alpha composited), click-through unless `cfg.hit_testing`
//!     ([crate::Config::allows_hit_testing]: then click-through only where the frame shown has
//!     alpha 0 (`drawn` reads it), its input elsewhere as a window's, a click activating nothing,
//!     its cursor shown while another app is active), never key or active, above full-screen apps
//!     on every Space or workspace, not in the Dock, taskbar or window cycling; `front` places it
//!     at its [crate::Anchor] in the work area of the screen with the pointer, or at an icon of the
//!     icon's screen (where the OS lets an app place itself), and shows it without activating
//!     anything; a size the app asks for keeps it at its anchor;
//!   - a tray window (`cfg.tray`, [crate::Config::tray_window]): no frame, fixed, over other
//!     windows, not in the Dock, taskbar or window cycling; `front` places it at the icon's frame
//!     as an overlay at [crate::Anchor::Icon] (where the OS lets an app place itself) and gives it
//!     the keys; as it loses them it calls `tray::window::dismissed(id)` and closes; a size the app
//!     asks for keeps it at the icon;
//!   - `set_commands(bar: &dyn Fn(&str) -> commands::Bar)` ([crate::Commands]): the menu bar, `bar`
//!     called with the app's name, an item of the app's chosen running `crate::shell::chosen` with
//!     its action's number; Edit's items run the command their key would in the window
//!     (`Event::Command`, enabled while `Runtime::can`); the window is offered a key first, so the
//!     menu runs only what nobody used. macOS: the app's menu bar, before any, after `start`, the
//!     standard one (`Commands::new().bar(name)`). Windows and Linux: each window with a title bar
//!     has it under the title bar from then on (Win32 `SetMenu`, a `GtkMenuBar` over the area), its
//!     content keeping its size, opened by Alt or F10 and the titles' access keys ([menu_bar]); a
//!     key nobody used chooses the item it is the shortcut of ([menu_bar::chosen_by]), Close Window
//!     closes the window, Exit or Quit quits, About shows the app's name;
//!   - a close the user or the system asks for (the close button, Close Window, Alt-F4, the window
//!     manager's) closes only when `crate::shell::close_requested(id)` says so; a window's
//!     `Control::Close` closes it after the event or frame (`crate::shell::close_later(id)`); the
//!     menu bar's Quit goes to `crate::shell::quit_chosen(key_window, by_key)`, its key's
//!     autorepeats dropped; a quit the system asks for where the app may answer (macOS
//!     `terminate:`, Windows `WM_QUERYENDSESSION` with a visible window, Linux the portal's session
//!     monitor once `ask_at_session_end()` ran) asks `crate::shell::quit_requested()`, and its
//!     `Later` holds it until `quit()` goes on or `cancel_quit()` lets it go;
//!   - `request_attention(UserAttentionType) -> Option<i64>` ([crate::Main::request_attention]),
//!     `None` while the app is active (or nothing could show it), else the request's id for
//!     `cancel_attention_request(id)`: AppKit's request (macOS); where the OS keeps no request,
//!     `attention`'s, shown on the windows open as the strongest request open (Windows the taskbar
//!     buttons flashing, Linux the urgency hint or `xdg-activation` and Unity's launcher entry),
//!     all ended as the app comes to the front (`attention::activated`);
//!   - `set_badge(Option<u32>)` ([crate::Main::set_badge]), the count on the app's icon (`None` for
//!     none, never `Some(0)`; called only with a change): the Dock's badge (macOS), each window's
//!     taskbar overlay, those opened later too (Windows, drawn by `badge`), Unity's launcher entry
//!     (Linux);
//!   - `set_icon(Option<Png>, windows: &[ShownIcon])` ([crate::Main::set_icon]), the app's icon
//!     (`None` for its own; called only with a change) and what each window shows from then on,
//!     that or its own: the Dock's, the alerts' and About's (macOS), the windows' (Windows, X11); a
//!     window opened later has it in its `cfg.icon`;
//!   - `set_color_scheme(Option<ColorScheme>)` ([crate::Main::set_color_scheme]): from then on
//!     `appearance()` has that scheme in place of the OS's (`None`: the OS's again), every open
//!     window gets the new `Event::Appearance`, its title bar too, and what the OS draws for the
//!     app follows where it can (macOS `NSApp.appearance`; Windows uxtheme's app mode for menus;
//!     Linux GtkSettings' dark preference, else the portal's `color-scheme`);
//!   - `show_about()` ([crate::Main::show_about]): the About the menu bar's item shows;
//!   - `set_presence(Presence)`, `terminating() -> bool`, `quit()`; a second launch, where the OS
//!     tells (macOS), runs `crate::shell::reopened`, and the OS's own reopen goes on (a minimized
//!     window comes back when none is on screen); documents and links the OS opens the app with,
//!     where it hands them to the app that runs (macOS `application:openURLs:`), go to
//!     `crate::shell::opened_with` from the loop (elsewhere they come on the command line, read by
//!     [crate::shell]); a window shown or brought to the front comes with `crate::shell::token()`,
//!     the activation token of the command being served, where the OS takes one (Linux:
//!     `gtk_window_set_startup_id`);
//!   - `post(delay: Duration, f: Box<dyn FnOnce() + Send>)` from any thread, run by the loop also
//!     in modal loops (a menu open, a live resize); `is_main() -> bool`.
//!
//!   A window's app that quits ([crate::Cx::quit]) quits the app. Each window owns a
//!   `Runtime` made with
//!   `Runtime::new(app, cfg.size, scale, Clock::real(), Box::new(<its clipboard>))`, and:
//!   - window: `cfg.title`, `cfg.size` in points (content area), `cfg.resizable`, the least content
//!     size `cfg.min()` (macOS: `contentMinSize`, Windows: `WM_GETMINMAXINFO`, Linux: the drawing
//!     area's size request);
//!   - level: a window opens at `cfg.level` ([crate::Config::window_level]) and takes each
//!     `Control::Level` ([crate::WindowControl::set_level]) as it comes, below; an overlay and a
//!     tray window keep their own. [crate::WindowLevel::Floating] above every app's normal windows
//!     (macOS `NSFloatingWindowLevel`; Windows topmost: `WS_EX_TOPMOST`, then `SetWindowPos` with
//!     `HWND_TOPMOST` or `HWND_NOTOPMOST`; GTK `gtk_window_set_keep_above`), the others normal;
//!     `shell::floating() -> Result<(), String>` ([crate::WindowLevel::available]) is `Err` with
//!     why where none floats (Linux on Wayland: GTK 3 sends the compositor nothing of it);
//!   - title bar: where `cfg.unified` and the OS draws the content under it (macOS: a full-size
//!     content view under a transparent title bar, its title hidden), `Runtime::set_titlebar`
//!     before each frame with a [crate::TitleBar] as the OS lays it out then: its height,
//!     `cfg.title` and the window's buttons over the content (macOS: `standardWindowButton`'s
//!     frames, none in full screen); while `Runtime::toolbar` after a frame, the bar takes a
//!     toolbar's height (macOS: an empty unified `NSToolbar`, hidden in full screen); a left press
//!     where `Runtime::drags_window` moves the window (macOS: `performWindowDragWithEvent:`, a
//!     double-click as `AppleActionOnDoubleClick` says) and never reaches the app;
//!   - window size from the app: after each event and frame, `Runtime::take_resize` is a content
//!     size the app asked for ([crate::Ui::set_window_size]); resize the window to it, resizable or
//!     not, lowering the least size and raising the largest with it (macOS: `setFrame:display:`
//!     keeping the top edge; Windows: `SetWindowPos` keeping the top-left corner; Linux:
//!     `gtk_window_resize`, a fixed window's area's size request); the largest content size
//!     `cfg.max()` (macOS `contentMaxSize`, Windows `WM_GETMINMAXINFO`'s track and maximized sizes,
//!     Linux GDK's geometry hints);
//!   - window control from the app ([crate::WindowControl]): after each event and frame, outside
//!     the runtime's borrow, `Runtime::take_controls` in order: the title (a unified window's
//!     [crate::TitleBar] reads it back), centring and moving the frame's top-left in points from
//!     the main screen's (not while minimized, zoomed or in full screen, nor on Wayland),
//!     minimizing, zooming (maximizing) and full screen toggled (neither for a fixed window); an
//!     overlay takes the title only (macOS `NSWindow`'s `center`, `setFrameTopLeftPoint:`,
//!     `miniaturize:`, `zoom:`, `toggleFullScreen:`; Windows `SetWindowPos`, `ShowWindow` and a
//!     borderless window over the monitor; GTK's `gtk_window_*`); the window's state as
//!     `Event::Window` once as it opens and on each move, resize, minimize, zoom or full screen
//!     (macOS the window delegate's `windowDidMove:` and the rest; Windows `WM_MOVE`, `WM_SIZE`;
//!     GTK `configure-event`, `window-state-event`), the runtime dropping repeats;
//!   - input: OS events to [crate::Event] in points, y down from the view's top left: mouse (moves,
//!     buttons with click counts, exit), scroll (`precise` and phases for trackpads, wheel lines ×
//!     [crate::WHEEL_LINE]), pinch, modifiers (none once the focus goes: their changes then go to
//!     another window), focus (key window); keys as [crate::KeyEvent] whose `code` is the key's
//!     place, a W3C [crate::Code] from the OS's own code (macOS `kVK_*`, Windows' virtual keys and
//!     scan codes, evdev; set 1 `scan_code` is shared), so [crate::Key::named] and bindings work
//!     unchanged; `mods` the modifier keys as named on the keyboard (Ctrl is `Modifiers::CONTROL`
//!     everywhere, [crate::CMD] the command key); `key` from the layout (with Cmd/Ctrl, a non-Latin
//!     layout's character is the ASCII-capable layout's, so shortcuts work: macOS `keyboard.rs`),
//!     `text` the printable character it types; a modifier key going down or up also sends
//!     [crate::Event::Modifier] (macOS: `flagsChanged:`, the side from the device-dependent flags);
//!   - text input: a key nobody used (`Runtime::event` returns false) goes to the OS's text input
//!     and comes back as [crate::Event::Text] (typed) or [crate::Event::Command] (editing keys:
//!     macOS's from AppKit, Windows' and Linux's from [crate::keys::Os::command]);
//!   - cursors: show `Runtime::cursor` (a [crate::Cursor]) while the pointer is in the view, none
//!     for [crate::Cursor::Hidden] (macOS: a blank `NSCursor`, Windows: `SetCursor(NULL)`, GTK: the
//!     `none` cursor), also while the pointer is hidden until the mouse moves; after an event or a
//!     frame, `Runtime::take_pointer_hidden` hides it until the mouse moves over every window where
//!     the OS can (macOS: `NSCursor.setHiddenUntilMouseMoves`). Before a key, the OS's setting for
//!     hiding it while typing goes to `Runtime::set_hide_pointer_while_typing` (Windows:
//!     `SPI_GETMOUSEVANISH`; macOS and GTK hide it always, as their fields do);
//!   - clipboard: an [crate::Clipboard] of plain text, HTML and an image as [crate::clipboard]'s
//!     docs list the types, a write's types in one write; a reader of ours never blocks the loop;
//!   - frames: draw only while `Runtime::needs_frame`, paced by the display (≤ 120 Hz); idle, sleep
//!     until the next timer (`Runtime::due_in`) or a wake: set `rt.waker().set_notify(f)`, `f`
//!     called from any thread to wake the loop; no frames while the window is hidden (minimized,
//!     covered), one when it shows again;
//!   - scale: the backing scale factor, given to `Runtime::resize` with the size before each frame
//!     (a change refills the glyph atlas);
//!   - present: `Runtime::frame`, then `cpu::Renderer::sync(&mut rt.text, &mut rt.images)` and the
//!     CPU frame into the window: `prepare(scene, size, scale)`, `damage(&shown_tiles)`,
//!     `draw(scene, px, stride, &rects)` into a buffer the OS shows, keeping `tiles()` with each
//!     buffer (macOS: IOSurfaces as the layer's contents, `surface.rs`; Windows: a DIB section and
//!     BitBlt; Linux: a cairo image surface GTK paints). Draw synchronously during a live resize so
//!     the content never stretches.
//!   - appearance: send `Event::Appearance(appearance())` ([crate::Event::Appearance]) to the
//!     runtime right after making it, before the first frame, and again whenever the OS's light or
//!     dark setting, accent colour or reduce motion changes (macOS:
//!     `viewDidChangeEffectiveAppearance`, `NSSystemColorsDidChangeNotification`,
//!     `NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification`); the runtime drops repeats.
//!     The theme follows it unless the app set one.
//!   - context menus: `Runtime::set_native_menus(true)` when the window opens; after an event or a
//!     frame, outside the window's borrow, `Runtime::take_context_menu()` gives `(on, at, Menu)` to
//!     show as the OS's menu at `at` (macOS `popUpContextMenu` with the press kept, Windows
//!     `TrackPopupMenuEx` on the release, Linux a `GtkMenu` from the press's `GdkEvent`); its
//!     answer, an item's id or none, goes back as `Event::Menu { on, item }`.
//!   - alerts: after an event or a frame, outside the window's borrow, `Runtime::take_alerts()`
//!     gives each `(on, Alert<usize>)` to show over the window, its button labels and roles in the
//!     OS's order (the model's `default_button`, `cancel_button`, `primary`), Return on the default
//!     and Escape on the Cancel one, and the check box (`suppression`) under the message (macOS an
//!     `NSAlert` sheet, AppKit queuing a second; Windows a task dialog owned by the window, one at
//!     a time; Linux a modal `GtkMessageDialog` transient for it); its answer goes back as
//!     `Event::Alert { on, button, suppressed }`, kept while the window is busy, never dropped.
//! - `pub mod tray` ([crate::tray]): `Tray: Clone` with `new(icon, tooltip)`, `detached(icon,
//!   tooltip)` (nothing on screen, for tests), `set_icon`, `set_tooltip`, `set_menu(&Menu)` (held
//!   while the menu is open, the last one set when it closes, or the open one changed in place with
//!   the same items where the OS can: `tray::State::set_menu` says which), `state() -> &State` (the
//!   app's callbacks too), `clicks()` (a left click goes to `State::clicked` with `frame()` from
//!   now on, a right one still opening the menu), `frame() -> Option<Rect>` (the icon's, in screen
//!   points, y down from the main screen's top-left corner), and for tests `describe() ->
//!   Vec<String>`, `opening()`, `closing()`, `choose(path: &[usize])`; `available() -> Result<(),
//!   String>`.
//! - `pub mod hotkey` ([crate::hotkey]): `Hotkeys` with `new(on: OnEdge)` (`on` runs on a thread of
//!   its own), `set(&mut self, which: usize, Option<Hotkey>) -> Result<(), String>` (place `which`
//!   < `MAX` from now on, its edges saying `which`; `None`: none there; `Err` when the OS can't
//!   take it; the other places untouched), `start(&mut self) -> Result<(), String>` (the listener),
//!   `escape(&mut self, on: bool)` (Escape taken from every app as `Edge::Escape`), and
//!   `status(&self, &mut Status)` filling the listener, each slot's fallback, secure input, counts
//!   and, while Escape is on, why it is not taken (`escape_error`). Besides, `modifier_alone() ->
//!   bool` (a modifier key alone can be the hotkey) and `start_asks() -> bool` (`start` shows the
//!   desktop's dialog).
//! - `pub mod autostart` ([crate::autostart]): `available()`, `state(&AppInfo)`, `set(&AppInfo,
//!   on)`, `open_settings()`.
//! - `pub mod desktop` ([crate::desktop]): `install(&AppInfo, &Launcher) -> Result<bool, String>`
//!   and `uninstall(&AppInfo) -> Result<(), String>`: the launcher entry on Linux, what the app
//!   opens on Windows and Linux; nothing on macOS.
//!
//!   The tray, hotkeys and autostart live in `app/` on each OS (on Windows and Linux with the
//!   shell), sized apart from the window layer (`make size`).
//! - `pub mod open` ([crate::open]): `url(&str)`, `path(&Path)` and `reveal(&Path)` (an absolute
//!   path), each `-> Result<(), String>` without waiting for the app it starts; `file_manager() ->
//!   &'static str`. Portable, in this file: `file_uri(&Path) -> String` and `file_path(&str) ->
//!   Option<PathBuf>`, a path as a `file://` URI and back, by the OS's paths.
//! - `pub(crate) mod instance` ([crate::instance]), one file for every Unix
//!   (`linux/app/instance.rs`) and Windows' (`windows/app/instance.rs`): `lock_file(&Path) ->
//!   io::Result<File>`, `Server` with `bind(dir, lock)` and `serve(on: impl Fn(&str) + Send)`, a
//!   thread that calls `on` with each line, both let go on drop, and `send(dir, line, deadline:
//!   Instant)`, `NotFound` or `ConnectionRefused` when nothing listens.
//! - `pub mod uninstall` ([crate::uninstall]): `steps(&AppInfo) -> Vec<Step>`, what the OS keeps
//!   for the app besides launch at login, undone (macOS its permissions and defaults, Linux the
//!   launcher entry and the portal's token), and `busy(&io::Error) -> bool`, an error a removal may
//!   pass when tried again.
//! - `pub mod activity` ([crate::activity]), from any thread: `Token: Send`,
//!   `begin(ActivityOptions, &str) -> Token`, `end(Token)`; the screen kept on keeps the system
//!   awake too, as on macOS.
//! - `pub mod post` ([crate::keys::post]): `post(Shortcut) -> Result<(), String>`, the shortcut as
//!   key events to the app in focus, its character (lowercase) found on the layout in use.
//! - `pub fn clipboard() -> Option<impl Clipboard>`: the system clipboard outside a window
//!   ([crate::SystemClipboard]), `None` while the platform can't reach it (no app running).
//! - `pub mod paste` ([crate::clipboard], called on the main thread, which a read may leave for a
//!   while: macOS): `change_count() -> Option<u64>`, `readable() -> bool`, `offer_only() -> bool`
//!   (an app in the background reaches the clipboard only through an offer: Wayland),
//!   `snapshot(Duration) -> Result<Snapshot, String>` (read within the wait where the OS lets it
//!   wait; why none), `restore(Snapshot) -> Result<Vec<String>, String>` (the types the OS refused;
//!   why it took none), `offer(&str, Option<Box<dyn FnMut()>>) -> Option<u64>` (the text marked for
//!   clipboard managers to skip, handed out at a read that runs the callback when there is one) and
//!   `holds(u64) -> bool` (nothing was written since that offer).
//! - `pub mod focus` ([crate::focus]): `current() -> Option<Focused>`, `hidden() -> bool` (the OS
//!   hides the focus: `current` is always `None`) and `Window: Clone + Debug + PartialEq + Send +
//!   Sync`, another app's window by identity.
//! - `shell::alert(alert: Alert<usize>, done: OnAlert)` ([crate::Main::alert]): the alert with no
//!   window, in front of every app, run from the loop's own work (`crate::shell` posts it), which
//!   it may block in a modal loop until it closes (macOS `runModal`, Windows `TaskDialogIndirect`)
//!   or not (GTK); `done` gets the number of the button chosen (its action), `None` when it closed
//!   with none, and the check box; answered `None` at once where none shows.
//! - Windows only, `known_folder(paths::Folder) -> Option<PathBuf>` (the user's Documents,
//!   Downloads and the others by their Known Folder ids, [crate::paths::documents]) and
//!   `attach_console()` ([crate::attach_console]), in `app/`.
//! - Linux only, `startup_complete(token: &str)`: the launcher's busy cursor stops for a launch
//!   whose command ([crate::Main::serve]) brought no window forward.
//! - `pub mod permissions` ([crate::permissions]), macOS's own, Windows and Linux sharing
//!   `permissions.rs`, where nothing asks: `accessibility(prompt: bool) -> bool`,
//!   `accessibility_prompts() -> bool` (whether `prompt` shows a dialog), `secure_input() -> bool`,
//!   `microphone() -> Access`, `request_microphone(Box<dyn FnOnce(bool) + Send>)`, `system_audio()
//!   -> Access`, `request_system_audio(Box<dyn FnOnce(bool) + Send>)`.
//! - `pub mod keychain` ([crate::keychain]), from any thread, each call waiting for the OS and the
//!   prompt it shows, never a loop of the app's: `set(service, account, secret: &[u8]) ->
//!   Result<(), Error>`, `get(service, account) -> Result<Option<Vec<u8>>, Error>` and
//!   `delete(service, account) -> Result<bool, Error>` (whether there was one), a generic password
//!   by service and account (macOS `SecItem*`, Windows Credential Manager's generic credentials,
//!   Linux the Secret Service on the session bus; [crate::Error::Unsupported] where it has none).
//! - `pub mod notification` ([crate::notification]): `available() -> Result<(), String>`, and once
//!   it is `Ok`, on the main thread: `post(title: &str, body: &str, id: Option<&str>) -> Result<(),
//!   String>` (shown now, in place of the one with that id where the OS replaces; an answer the OS
//!   gives later is written to stderr), `access() -> Access` (asks nothing) and
//!   `request_access(Box<dyn FnOnce(bool) + Send>)` (`done` on the main thread; at once where
//!   nothing asks).
//! - `pub mod input_source` ([crate::input_source]), on the main thread: `available() -> bool`,
//!   `current() -> Option<InputSource>`, `enabled() -> Vec<InputSource>`, and `watch() ->
//!   Result<(), String>` / `unwatch()` for `hardware`'s [crate::system::Change::InputSource].
//! - `pub mod spell` ([crate::Ui::spell_checking]): `checker() -> Option<Arc<dyn Checker>>` on the
//!   main thread, handed to each window's `Runtime::set_spell_checker` and made at the first field
//!   that checks: the user's languages' checker ([crate::spell::Checker]), which answers a check
//!   from any thread and the rest on the main thread (macOS `NSSpellChecker`'s
//!   `requestCheckingOfString:`; Windows `ISpellChecker` and Linux enchant 2 on a thread of their
//!   own, [dictionaries]); one without a dictionary finds nothing misspelled.
//!
//! - `pub mod hardware` ([crate::hardware]), from any thread: `transport(id: &str) -> Transport`,
//!   an audio device's by the id cpal gives (macOS the CoreAudio UID, its transport type to
//!   `hardware::core_audio`; Windows the IMMDevice endpoint id, its PnP enumerator to
//!   `hardware::pnp`; Linux `Unknown`), `lid_closed() -> Option<bool>` (macOS IOPMrootDomain's
//!   `AppleClamshellState`; Windows the last `GUID_LIDSWITCH_STATE_CHANGE` while the lid is
//!   watched; Linux UPower's `LidIsPresent` and `LidIsClosed`; `None` without a lid),
//!   `screen_locked() -> bool` and `online() -> bool` ([crate::system::screen_locked],
//!   [crate::system::online]). On the main thread, `watch(kind: system::Change) -> Result<(),
//!   String>` starts telling the kind's changes, each to `crate::system::notice(kind)` from any
//!   thread, which must never block (macOS CoreAudio's listeners on the system object and
//!   IOPMrootDomain's clamshell message; Windows an `IMMNotificationClient` and the power setting
//!   to the shell's window; Linux PulseAudio's subscription and UPower's `PropertiesChanged`), or a
//!   state's new value to `crate::system::told(state, on)`, which notices only a flip (sleep, the
//!   lock, the network: `app/session.rs` and `app/network.rs` on each OS), and `unwatch()` stops
//!   them all. Either sleep kind watches both, as a sleep is over once its wake came.
//!
//!   `activity`, `hardware`, `keychain`, `notification`, `open`, `post`, `paste`, `focus`,
//!   `permissions` and `uninstall` live in `app/` on each OS too.
//! - `pub mod image` ([crate::Bitmap]), from any thread: `decode(file: &[u8], side: u32) ->
//!   Result<(u32, u32, Vec<u8>), String>`, the first image in `file` turned upright by its EXIF
//!   orientation, its longer side shrunk to at most `side` as it is decoded (never grown): its size
//!   and premultiplied RGBA pixels, rows top-down (macOS ImageIO's thumbnail, Windows WIC, Linux
//!   gdk-pixbuf's loader); an error over `crate::bitmap::size`'s limits, checked on the size its
//!   header declares before decoding, and from `crate::bitmap::zeroed`, which allocates the pixels.
//! - `pub fn appearance() -> Appearance` ([crate::Appearance]): `dark`, and `accent` in sRGB or
//!   `None` when the OS has none or the user left it to apps (macOS: `effectiveAppearance` matched
//!   against Aqua / DarkAqua, `controlAccentColor` unless Multicolor; on the main thread only,
//!   [crate::Appearance::LIGHT] elsewhere). Windows: `AppsUseLightTheme` (HKCU
//!   `Software\Microsoft\Windows\CurrentVersion\Themes\Personalize`), re-read on `WM_SETTINGCHANGE`
//!   with "ImmersiveColorSet", the accent from `AccentColorMenu`, and the title bar dark with
//!   `DWMWA_USE_IMMERSIVE_DARK_MODE`. Linux: the XDG portal's `org.freedesktop.appearance`
//!   `color-scheme` and `accent-color`, changes by its `SettingChanged` signal; else GtkSettings'
//!   dark preference or theme name. Once the app chose its scheme (`shell::set_color_scheme`), that
//!   one in place of the OS's (macOS: `NSApp.appearance`, which `effectiveAppearance` follows).
//!   `reduce_motion`: macOS `NSWorkspace.accessibilityDisplayShouldReduceMotion`; Windows
//!   `SPI_GETCLIENTAREAANIMATION` off, re-read on `WM_SETTINGCHANGE` for
//!   `SPI_SETCLIENTAREAANIMATION`; Linux GtkSettings' `gtk-enable-animations` off, by its `notify`.
//! - `pub fn languages() -> Vec<String>` ([crate::Locale::System]), from any thread: the user's
//!   preferred languages, the most preferred first, as BCP 47 tags (`ru-RU`; macOS
//!   `NSLocale.preferredLanguages`, with the app's own language first; Windows
//!   `GetUserPreferredUILanguages`; Linux gettext's `LANGUAGE`, `LC_ALL`, `LC_MESSAGES`, `LANG`).
//! - `pub fn date_pattern() -> Option<String>` ([crate::DateFormat::system]): the user's short date
//!   as a pattern, read for its order of day, month and year and the separator between them (macOS
//!   `dateFormatFromTemplate:` of `yMd`, `d.M.y`; Windows `LOCALE_SSHORTDATE`, `dd.MM.yyyy`; Linux
//!   `nl_langinfo(D_FMT)`, `%d.%m.%Y`); `None` where it has none.
//! - `pub fn first_weekday() -> Option<usize>` ([crate::DateFormat::system]): the first day of the
//!   user's week, 0 for Sunday (macOS `NSCalendar.currentCalendar.firstWeekday`; Windows
//!   `LOCALE_IFIRSTDAYOFWEEK`; Linux `LC_TIME`'s `_NL_TIME_FIRST_WEEKDAY` from its
//!   `_NL_TIME_WEEK_1STDAY`); `None` where it has none.
//! - `pub fn clock() -> Option<OsClock>` ([crate::DateFormat::system], [OsClock]): the user's time
//!   of day as patterns of Unicode's date symbols (or Windows' `tt`) without and with the seconds,
//!   in the user's 12- or 24-hour choice, the names of AM and PM, and what goes between a date and
//!   its time (macOS `dateFormatFromTemplate:` of `jmm`, `jmmss` and `yMdjmm`; Windows
//!   `LOCALE_SSHORTTIME`, `LOCALE_STIMEFORMAT`; Linux `nl_langinfo(T_FMT)` and GNOME's
//!   `clock-format`); `None` where it has none.
//! - `pub fn utc_offset(secs: i64) -> i32` ([crate::DateTime]): the seconds east of UTC of the
//!   user's time zone at a moment, `secs` after 1970 UTC, from any thread (macOS and Linux
//!   `localtime_r`; Windows `SystemTimeToTzSpecificLocalTimeEx`).
//! - `pub fn character_palette() -> Result<(), String>` ([crate::character_palette]): whether the
//!   OS has an emoji picker for a field of ours, `Err` with why not (Linux: GTK 3 keeps its own
//!   private; Windows: below 10 1709). A window shows it after an event or a frame, outside the
//!   window's borrow, when `Runtime::take_character_palette()` says the app asked with a field
//!   focused, for the view's text input (macOS `orderFrontCharacterPalette:`, anchored at
//!   `firstRectForCharacterRange:` of the selection; Windows Win+. through `SendInput` while the
//!   window is in front, the IME's windows at the caret first); the pick comes as typed text.
//! - `pub fn os_version() -> OsVersion` ([crate::os]), from any thread: the OS's name, its version
//!   where it has one and the two as the user reads them (macOS `NSProcessInfo` and
//!   `kern.osversion`, Windows `RtlGetVersion` and the registry, Linux `os-release`).
//! - `pub fn perf_cores() -> Option<usize>`: the performance cores, to size the CPU renderer's
//!   threads (`cpu::pool`); `None` falls back to `available_parallelism` capped at 4.
//! - `pub mod text`, the text backend under [crate::text] (its atlas and line cache are portable):
//!   - `pub struct Face: Clone + PartialEq`: a font at a point size; equal faces are one.
//!   - `pub fn face(font: Font) -> Face`: the system UI font or its monospaced one, at the size and
//!     weight, its italic face for an italic font (upright where it has none).
//!   - `pub fn metrics(face: &Face) -> Metrics`: ascent, descent, leading in points.
//!   - `pub fn is_color(face: &Face) -> bool`: colour glyphs (emoji), drawn as RGBA.
//!   - `pub fn color_glyph(face: &Face, id: u16) -> Option<bool>`: how a colour face's glyph draws:
//!     `None` as coverage (a monochrome glyph, tinted like text), `Some(true)` as colour with
//!     layers in the text's colour (`raster.text`, so a bitmap per colour), `Some(false)` as colour
//!     alone.
//!   - `pub fn shape(face: &Face, s: &str, index: impl FnMut(Face) -> u16) -> Line`: shapes one
//!     line with kerning, ligatures and font fallback; each run's face (after fallback) is given to
//!     `index` for its number; glyph ids, pen x and the offset up from the baseline in points, and
//!     per glyph the byte offset in `s` where its cluster starts; `width` the advance.
//!   - `pub fn glyph_box(face: &Face, id: u16, scale: f32, subpixel: u8) -> Option<GlyphBox>`: the
//!     pixel box of a glyph at `scale`, drawn `subpixel` quarters of a pixel right of the pen,
//!     padded one pixel each side; `None` for no ink.
//!   - `pub fn rasterize(face: &Face, id: u16, subpixel: u8, b: &GlyphBox, raster: Raster, color:
//!     bool) -> Option<Vec<u8>>`: the glyph's pixels in that box, rows top-down: coverage (1 byte,
//!     with `raster.smooth` / `raster.dark` where the OS smooths) or premultiplied sRGB RGBA for a
//!     colour glyph.
//!
//!   Process-wide state (a DirectWrite factory, a FreeType library) lives in the backend:
//!   [crate::text::TextSystem] is made often and must stay cheap.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as imp;

#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
use windows as imp;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as imp;

/// One instance ([crate::instance]): Linux's Unix socket on macOS too, a named pipe on Windows.
#[cfg_attr(unix, path = "linux/app/instance.rs")]
#[cfg_attr(windows, path = "windows/app/instance.rs")]
pub(crate) mod instance;

/// The attention requests open where the OS keeps none (Windows, Linux): on every OS for its tests.
#[cfg(any(test, target_os = "windows", target_os = "linux"))]
pub(crate) mod attention;

/// The count on the app's icon as a picture: Windows' taskbar takes one, on every OS for its tests.
#[cfg(any(test, target_os = "windows"))]
pub(crate) mod badge;

/// Linux's, for its files in the user's folders: on every Unix for [crate::desktop]'s tests.
#[cfg(any(all(test, unix), target_os = "linux"))]
#[path = "linux/app/write.rs"]
pub(crate) mod write;

/// What an overlay's frame draws on, the part that takes the pointer on macOS and Linux (a layered
/// window on Windows lets it through its clear pixels itself): on every OS for its tests.
#[cfg(any(test, target_os = "macos", target_os = "linux"))]
pub(crate) mod drawn;

/// The spell checking of Windows and Linux, whose dictionaries answer at once on a thread.
#[cfg(any(test, target_os = "windows", target_os = "linux"))]
pub(crate) mod dictionaries;

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
compile_error!("nimbo runs on macOS, Windows and Linux");

#[cfg(unix)]
use std::ffi::OsString;
use std::fmt::Write;
#[cfg(unix)]
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
#[cfg(any(test, target_os = "windows", target_os = "linux"))]
use std::time::Duration;
#[cfg(any(test, target_os = "windows"))]
use std::time::Instant;

#[cfg(target_os = "macos")]
pub(crate) use imp::{input_method, permissions};
/// Windows and Linux have no input method of the app's ([crate::input_method]).
#[cfg(not(target_os = "macos"))]
pub(crate) mod input_method;
/// Windows and Linux ask nothing ([crate::permissions]).
#[cfg(not(target_os = "macos"))]
pub(crate) mod permissions;
#[cfg(target_os = "linux")]
pub(crate) use imp::startup_complete;
pub(crate) use imp::{
  activity, autostart, character_palette, clipboard, clock, date_pattern, desktop, first_weekday,
  focus, hardware, hotkey, image, input_source, keychain, languages, notification, open,
  os_version, paste, perf_cores, post, shell, text, tray, uninstall, utc_offset,
};
#[cfg(target_os = "windows")]
pub(crate) use imp::{attach_console, known_folder};

/// The menu bar Windows and Linux show in each window.
#[cfg(any(test, target_os = "windows", target_os = "linux"))]
pub(crate) mod menu_bar;

#[cfg(any(test, target_os = "windows", target_os = "linux"))]
use crate::cpu::Renderer;
#[cfg(any(test, target_os = "windows", target_os = "linux"))]
use crate::scene::{Frame, Images, Rect, Scene, Size};
#[cfg(any(test, target_os = "windows", target_os = "linux"))]
use crate::text::TextSystem;
#[cfg(any(test, target_os = "windows", target_os = "linux"))]
use crate::{Code, Icon};

/// The OS as it names itself ([crate::os]), which each platform's `os_version` reads.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct OsVersion {
  /// `macOS`, `Windows`, the distribution's.
  pub name: String,
  /// As the OS writes it; none on a rolling distribution.
  pub version: Option<String>,
  /// Both as the user reads them, with the build where the OS shows one.
  pub pretty: String,
}

/// What the OS says of the user's clock ([clock]): its patterns (Unicode's, Windows' with `tt`,
/// or `strftime`'s), the short one `None` where the OS has none (Linux); whether the user chose
/// a 12-hour clock apart from the pattern (GNOME's setting); AM and PM, empty where the region
/// has none; and the text between a date and its time.
pub(crate) struct OsClock {
  pub short: Option<String>,
  pub standard: String,
  pub twelve_hour: Option<bool>,
  pub am: String,
  pub pm: String,
  pub between: String,
}
#[cfg(any(test, target_os = "macos", target_os = "windows"))]
use crate::{
  scene::Point,
  ui::TextLayout,
  ui::a11y::{A11yTree, FieldText, State, Value},
};

/// The points of `px` pixels at `scale`: the least that the renderer's pixels (`points × scale`,
/// cut down: [crate::cpu::Renderer::pixel_size]) give back whole at a fractional scale, where
/// `px / scale` alone can lose the last row (454 px at 1.75).
#[cfg(any(test, target_os = "windows", target_os = "linux"))]
pub(crate) fn points(px: u32, scale: f32) -> f32 {
  let mut p = px as f32 / scale;
  while ((p * scale) as u32) < px {
    p = p.next_up();
  }

  p
}

/// The stroke of a menu item's icon ([crate::Item::icon]) with no width given, in view box
/// units: a button's.
pub(crate) const MENU_STROKE: f32 = 1.6;

/// `icon`'s coverage for a native menu's item ([crate::Item::icon]), drawn as nimbo draws it
/// ([Icon::draw]) `side` points square at `scale` pixels a point, stroked [MENU_STROKE] wide unless
/// the app gave a width: its side in pixels, and a byte a pixel, rows top-down.
#[cfg(any(test, target_os = "windows", target_os = "linux"))]
pub(crate) fn icon_alpha(icon: Icon, side: f32, scale: f32) -> (usize, Vec<u8>) {
  let (mut scene, mut text, mut images) =
    (Scene::default(), TextSystem::new(scale), Images::default());
  let size = Size::new(side, side);
  let mut f = Frame {
    size,
    scale,
    mouse: None,
    now: Duration::ZERO,
    scene: &mut scene,
    text: &mut text,
    images: &mut images,
    animate: false,
  };
  let r = Rect::new(0.0, 0.0, side, side);
  icon.default_stroke(MENU_STROKE).draw(&mut f, r, [1.0; 4]);
  // White over the renderer's opaque black: any channel is the coverage.
  let px = Renderer::new().snapshot(&scene, size, scale);
  (px.w, px.data.as_chunks::<4>().0.iter().map(|p| p[1]).collect())
}

/// The key at a PC keyboard's scan code `scan` (set 1, as Windows reports it without the extended
/// bit); evdev codes (<linux/input-event-codes.h>) are the same up to F12's 88.
#[cfg(any(test, target_os = "windows", target_os = "linux"))]
pub(crate) fn scan_code(scan: u16) -> Code {
  use Code::*;
  #[rustfmt::skip]
  const SET1: [Code; 89] = [
    Unidentified, Escape, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, // 0x00
    Digit7, Digit8, Digit9, Digit0, Minus, Equal, Backspace, Tab,
    KeyQ, KeyW, KeyE, KeyR, KeyT, KeyY, KeyU, KeyI, // 0x10
    KeyO, KeyP, BracketLeft, BracketRight, Enter, ControlLeft, KeyA, KeyS,
    KeyD, KeyF, KeyG, KeyH, KeyJ, KeyK, KeyL, Semicolon, // 0x20
    Quote, Backquote, ShiftLeft, Backslash, KeyZ, KeyX, KeyC, KeyV,
    KeyB, KeyN, KeyM, Comma, Period, Slash, ShiftRight, NumpadMultiply, // 0x30
    AltLeft, Space, CapsLock, F1, F2, F3, F4, F5,
    F6, F7, F8, F9, F10, NumLock, ScrollLock, Numpad7, // 0x40
    Numpad8, Numpad9, NumpadSubtract, Numpad4, Numpad5, Numpad6, NumpadAdd, Numpad1,
    Numpad2, Numpad3, Numpad0, NumpadDecimal, // 0x50
    Unidentified, Unidentified, IntlBackslash, F11, F12,
  ];
  SET1.get(scan as usize).copied().unwrap_or(Unidentified)
}

/// Windows' name for the keychain's credential of `service` and `account` ([crate::keychain]):
/// `<service>:<account>`, a `\` or `:` in the service after a `\`, so two pairs never share one.
#[cfg(any(test, target_os = "windows"))]
pub(crate) fn credential_target(service: &str, account: &str) -> String {
  let service = service.replace('\\', r"\\").replace(':', r"\:");
  format!("{service}:{account}")
}

/// [crate::text::edit::from_utf16] for a shaper's many lookups (CoreText's and DirectWrite's string
/// indices): a table of the byte offsets by UTF-16 offset, none for ASCII, where the two are the
/// same.
#[cfg(any(test, target_os = "macos", target_os = "windows"))]
pub(crate) struct Utf16Bytes<'a> {
  s: &'a str,
  bytes: Vec<u32>,
}

#[cfg(any(test, target_os = "macos", target_os = "windows"))]
impl<'a> Utf16Bytes<'a> {
  pub fn new(s: &'a str) -> Self {
    let bytes = match s.is_ascii() {
      true => Vec::new(),
      false => s
        .char_indices()
        .flat_map(|(i, c)| std::iter::repeat_n(i as u32, c.len_utf16()))
        .chain([s.len() as u32])
        .collect(),
    };

    Self { s, bytes }
  }

  /// The byte offset of UTF-16 offset `u`, as `from_utf16` gives it.
  pub fn at(&self, u: usize) -> u32 {
    match self.bytes.is_empty() {
      true => u.min(self.s.len()) as u32,
      false => self.bytes.get(u).copied().unwrap_or(self.s.len() as u32),
    }
  }
}

/// `path`, absolute, as a `file://` URI, each byte outside the unreserved ones and `/` escaped (RFC
/// 3986; on Windows `:` too): what the file managers' D-Bus interface takes, and how a launch
/// hands the instance its files ([crate::instance]). On Windows `C:\a b` is `file:///C:/a%20b`,
/// `\\host\share` is `file://host/share`.
pub(crate) fn file_uri(path: &Path) -> String {
  #[cfg(unix)]
  let (path, root) = (path.as_os_str().as_bytes(), "file://");
  #[cfg(windows)]
  let wide = path.to_string_lossy().replace('\\', "/");
  #[cfg(windows)]
  let (path, root) = match wide.strip_prefix("//") {
    Some(unc) => (unc.as_bytes(), "file://"),
    None => (wide.as_bytes(), "file:///"),
  };

  let mut out = String::from(root);
  for &b in path {
    match b {
      b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
        out.push(b as char)
      }
      b':' if cfg!(windows) => out.push(':'),
      _ => _ = write!(out, "%{b:02X}"),
    }
  }

  out
}

/// The path of a `file://` URI, percent-decoded: local (no host, or `localhost`) on Unix, also a
/// share's (`\\host\share`) on Windows; `None` for another scheme, or a host on Unix, where a file
/// on another machine is not the local one at its path.
pub(crate) fn file_path(uri: &str) -> Option<PathBuf> {
  let scheme = uri.get(..7).filter(|s| s.eq_ignore_ascii_case("file://"))?;
  let rest = &uri[scheme.len()..];
  let rest = rest.strip_prefix("localhost").filter(|r| r.starts_with('/')).unwrap_or(rest);
  let b = rest.as_bytes();
  let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
  while let Some(&c) = b.get(i) {
    let hex = |j: usize| b.get(i + j).and_then(|&h| (h as char).to_digit(16));
    let (byte, n) = match (c, hex(1), hex(2)) {
      (b'%', Some(h), Some(l)) => ((h * 16 + l) as u8, 3),
      _ => (c, 1),
    };

    out.push(byte);
    i += n;
  }

  #[cfg(unix)]
  return out.starts_with(b"/").then(|| OsString::from_vec(out).into());
  #[cfg(windows)]
  {
    let s = String::from_utf8(out).ok()?.replace('/', "\\");
    // `\C:\a` is the drive's; with a host first, `host\share\a` is a share's.
    let drive = |s: &str| s.as_bytes().get(2) == Some(&b':');
    match s.strip_prefix('\\') {
      Some(local) if drive(&s) => Some(local.into()),
      Some(_) => None,
      None => Some(format!("\\\\{s}").into()),
    }
  }
}

/// The walk, the focus and the hit test macOS's and Windows' adapters answer screen readers from
/// ([crate::ui::a11y]'s tests have them).
#[cfg(any(test, target_os = "macos", target_os = "windows"))]
impl A11yTree {
  /// The nodes right inside `i`, or the top-level ones.
  pub fn children(&self, i: Option<u32>) -> Vec<u32> {
    let all = self.nodes.len() as u32;
    let (mut k, end) = i.map_or((0, all), |i| (i + 1, self.nodes[i as usize].end));
    let mut out = Vec::new();
    while k < end {
      out.push(k);
      k = self.nodes[k as usize].end;
    }

    out
  }

  /// The focused node, or the descendant it has the cursor on (a list's row).
  pub fn focused(&self) -> Option<u32> {
    let f = self.nodes.iter().position(|n| n.props.has(State::Focused))?;
    let active = self.nodes[f].props.active;
    let at = active.and_then(|a| self.nodes.iter().position(|n| n.id == a));
    Some(at.unwrap_or(f) as u32)
  }

  /// The node at `p` in window points, as a click finds it: the deepest in the topmost overlay
  /// there (an open menu's item, not the row under it), never one scrolled out of view.
  pub fn hit(&self, p: Point) -> Option<u32> {
    let on = self.nodes.iter().zip(0..).filter(|(n, _)| !n.offscreen && n.rect.contains(p));
    on.max_by_key(|&(n, i)| (n.layer, i)).map(|(_, i)| i)
  }

  /// A field's text as laid out, over its value (empty for a placeholder).
  pub fn layout(&self, f: &FieldText) -> TextLayout<'_> {
    let text = match self.nodes[f.node as usize].props.value {
      Value::Text(s) if !f.placeholder => self.str(s.0),
      _ => "",
    };

    let lines = &self.lines[f.lines.0 as usize..f.lines.1 as usize];
    let (rect, line_h, base, stop_end, placeholder) =
      (f.rect, f.line_h, f.base, f.stop_end, f.placeholder);
    let stops = &self.stops;
    TextLayout { text, rect, line_h, page: 0, lines, stops, base, stop_end, placeholder }
  }
}

/// Frames an interval apart from the start of each, so the time spent drawing one doesn't add to
/// the gap: 8 ms frames at 60 Hz still come every 16.7 ms, not every 25 (40 fps). For Windows'
/// loop, paced by a timer; macOS has its display link, Linux GDK's frame clock.
#[cfg(any(test, target_os = "windows"))]
pub(crate) struct Pace {
  pub interval: Duration,
  /// When the last frame started.
  last: Option<Instant>,
}

#[cfg(any(test, target_os = "windows"))]
impl Pace {
  pub fn new(interval: Duration) -> Self {
    Self { interval, last: None }
  }

  /// A frame starts at `now`: call before building it.
  pub fn start(&mut self, now: Instant) {
    self.last = Some(now);
  }

  /// The time from `now` until the next frame is due: zero when it is (or none was drawn yet).
  pub fn left(&self, now: Instant) -> Duration {
    let next = self.last.map(|t| t + self.interval);
    next.map_or(Duration::ZERO, |t| t.saturating_duration_since(now))
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::keys::us_char;
  use crate::text::edit::from_utf16;

  /// Windows' credential names: two pairs never share one, however a `:` falls in them.
  #[test]
  fn credential_targets_tell_every_pair_apart() {
    let t = credential_target;
    assert_eq!(t("com.example.app", "ann@example.com"), "com.example.app:ann@example.com");
    assert_eq!(t("https://api.example.com", "ann"), r"https\://api.example.com:ann");
    assert_ne!(t("a:b", "c"), t("a", "b:c"));
    assert_ne!(t(r"a\", ":b"), t("a", r"\:b"));
  }

  /// An icon's coverage for a native menu: its side at the scale, inked where it is drawn and
  /// clear elsewhere; stroked a button's width unless given one.
  #[test]
  fn an_icons_coverage_is_drawn_at_the_scale() {
    let (side, a) = icon_alpha(Icon::filled("M6 6H18V18H6Z"), 16.0, 2.0);
    assert_eq!((side, a.len()), (32, 32 * 32));
    let at = |x: usize, y: usize| a[y * 32 + x];
    assert_eq!((at(16, 16), at(2, 2), at(30, 16)), (255, 0, 0));
    let ink = |icon: Icon| icon_alpha(icon, 16.0, 2.0).1.iter().map(|&v| v as u32).sum::<u32>();
    let x = ink(Icon::X);
    assert!(x > 0 && x < ink(Icon::X.stroke(3.2)), "thinner than 3.2");
    assert_eq!(x, ink(Icon::X.stroke(MENU_STROKE)));
    assert_eq!(icon_alpha(Icon::X, 16.0, 1.5).0, 24);
  }

  /// The table gives the byte offsets `from_utf16` does, ASCII or not.
  #[test]
  fn utf16_bytes_are_from_utf16s() {
    let s = "aé👍🏽\n";
    let table = Utf16Bytes::new(s);
    for u in 0..9 {
      assert_eq!(table.at(u), from_utf16(s, u) as u32, "{u}");
    }

    let ascii = Utf16Bytes::new("ab");
    assert_eq!((ascii.at(1), ascii.at(2), ascii.at(99), Utf16Bytes::new("").at(1)), (1, 2, 2, 0));
  }

  /// 8 ms frames at 60 Hz: the next is due 8.7 ms after one ends, and a second holds 60 of them.
  #[test]
  fn pace_counts_from_the_frame_start() {
    let (draw, interval) = (Duration::from_millis(8), Duration::from_micros(16_667));
    let t0 = Instant::now();
    let mut pace = Pace::new(interval);
    assert_eq!(pace.left(t0), Duration::ZERO);

    pace.start(t0);
    assert_eq!(pace.left(t0 + draw), interval - draw);
    assert_eq!(pace.left(t0 + interval), Duration::ZERO);

    let (mut now, mut frames) = (t0, 0);
    pace = Pace::new(interval);
    while now < t0 + Duration::from_secs(1) {
      let left = pace.left(now);
      if left.is_zero() {
        pace.start(now);
        now += draw;
        frames += 1;
      } else {
        now += left;
      }
    }

    assert_eq!(frames, 60);
  }

  /// Set 1 as Windows and evdev number it: xev's keycodes on a US layout less 8.
  #[test]
  fn scan_codes() {
    let scans = [0x01, 0x02, 0x10, 0x1E, 0x2C, 0x39, 0x47, 0x53, 0x56, 0x57, 0x58, 0x59];
    let want = [
      Code::Escape,
      Code::Digit1,
      Code::KeyQ,
      Code::KeyA,
      Code::KeyZ,
      Code::Space,
      Code::Numpad7,
      Code::NumpadDecimal,
      Code::IntlBackslash,
      Code::F11,
      Code::F12,
      Code::Unidentified,
    ];
    assert_eq!(scans.map(scan_code), want);
    let typing = (0..89).filter(|&s| us_char(scan_code(s), false).is_some()).count();
    assert_eq!(typing, 48);
  }

  /// What a URI can't hold is escaped and comes back; another scheme or machine is no path.
  #[test]
  fn file_uris_and_paths_round_trip() {
    let path = std::env::temp_dir().join("My Files/100% тест#1\tx.txt");
    let uri = file_uri(&path);
    assert!(uri.starts_with("file:///") && !uri.contains([' ', '#', '\t', '\\']), "{uri}");
    assert_eq!(file_path(&uri), Some(path));
    assert_eq!(file_path("https://example.com/a"), None);

    #[cfg(unix)]
    {
      let p = |s: &str| Some(PathBuf::from(s));
      let uri = file_uri(Path::new("/home/me/My Files/100% тест#1"));
      assert_eq!(uri, "file:///home/me/My%20Files/100%25%20%D1%82%D0%B5%D1%81%D1%82%231");
      assert_eq!(file_path("file:///home/me/My%20Notes.txt"), p("/home/me/My Notes.txt"));
      assert_eq!(file_path("FILE://localhost/tmp/%D1%84%25x%2"), p("/tmp/ф%x%2"));
      assert_eq!(file_path("file://host"), None);
      assert_eq!(file_path("file://other/home/me/a.txt"), None);
    }

    #[cfg(windows)]
    {
      let p = |s: &str| Some(PathBuf::from(s));
      assert_eq!(file_uri(Path::new(r"C:\My Files\a.txt")), "file:///C:/My%20Files/a.txt");
      assert_eq!(file_uri(Path::new(r"\\host\share\a b")), "file://host/share/a%20b");
      assert_eq!(file_path("file:///C:/My%20Files/a.txt"), p(r"C:\My Files\a.txt"));
      assert_eq!(file_path("file://localhost/C:/a"), p(r"C:\a"));
      assert_eq!(file_path("file://host/share/a%20b"), p(r"\\host\share\a b"));
    }
  }

  #[test]
  fn points_give_their_pixels_back() {
    for scale in [1.0, 1.25, 1.5, 1.75, 2.0, 2.25, 2.5, 3.0] {
      for px in 1..4000 {
        let p = points(px, scale);
        assert_eq!(Renderer::pixel_size(Size::new(p, p), scale).0, px as usize);
      }
    }
  }
}
