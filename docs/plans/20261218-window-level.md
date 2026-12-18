# A window's level

Goal: an ordinary window an app keeps above other apps' windows, as a note or a timer does: SwiftUI's `.windowLevel(_:)` (macOS 15+) and AppKit's `NSWindow.level`. Today only overlays and tray windows sit above the others.

## Decisions

- `WindowLevel` as SwiftUI names it, with the cases every OS has: `Automatic` (the window's own, the default), `Normal`, `Floating`. SwiftUI's `.desktop` is left out: Windows keeps no window under the others.
- `Config::window_level` as it opens, `WindowControl::set_level` and `Window::set_level` as it runs; a level asked again is nothing new, as a title, so a view may ask every frame. Nothing for an overlay or a tray window, over every window already.
- macOS `NSWindow.level` (`NSFloatingWindowLevel`, in AppKit since 10.0). Windows topmost: `WS_EX_TOPMOST` as it opens, then `SetWindowPos` with `HWND_TOPMOST` or `HWND_NOTOPMOST`. Linux GTK's keep-above, `_NET_WM_STATE_ABOVE` on X11; GTK 3 sends Wayland nothing of it, so `WindowLevel::available` is `Error::Unsupported` there, as `character_palette::available` and `tray::available` say what the OS can't do.

## Tasks

- [x] 1. The enum, the config and the control, the three platforms, the contract's docs, the gallery's Window level block and the tests (a level asked again, the config's).
- [ ] 2. In trivm VMs, the gallery's Window level block under another app's window brought to the front: with the switch on the gallery stays over it, active or not, minimized and back, zoomed and in full screen; off, it goes back among the windows. macOS 27 (and 12 once there is a profile), Windows 11, Ubuntu on X11 (Xfce), GNOME and KDE Plasma on Wayland (the switch disabled, with why), an app run with `GDK_BACKEND=x11` there (kept above through XWayland).
