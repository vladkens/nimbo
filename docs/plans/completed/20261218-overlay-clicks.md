# Overlays that take the pointer

Done: 2026-12-18

Goal: an overlay ([`Config::overlay`]) an app can click, as a notification's card over every app with buttons, that still never activates the app or takes the keys from the app the person types in. Today an overlay lets the mouse through on every OS.

## Decisions

- `Config::allows_hit_testing(bool)`, SwiftUI's `.allowsHitTesting` and the name `Ui::allows_hit_testing` already has; off by default, nothing for a window or a tray window.
- macOS: the panel stops ignoring the mouse; borderless, it never becomes key, and the view takes the first mouse already. An inactive app can't set the cursor, so the first such overlay sets the WindowServer connection's private `SetsCursorInBackground` (looked up with `dlsym`); the app's other windows keep showing no cursor of theirs while it is inactive (a key tray window still shows its own), and an overlay's is set again at each event, as the active app may set its own.
- Windows: no `WS_EX_TRANSPARENT`, `WM_MOUSEACTIVATE` answered `MA_NOACTIVATE`. A layered window lets the pointer through its clear pixels; macOS and Linux take it over the whole frame.
- Linux: the input shape left whole. The popup on X11 and XWayland and the layer surface (no keyboard) get the pointer with no focus; GNOME's toplevel with no XWayland takes the focus, as `Main::overlay_takes_focus` says.

## Tasks

- [x] 1. The option, the three platforms, the docs, the gallery's Overlay card block and its harness test (click, hover, the hand, Close).
- [x] 2. In trivm VMs, the gallery's card over a text editor the person types in: a click on Click counts, its hover and the hand show, the typing goes on in the editor. macOS 27 (TextEdit; the cursor read with `NSCursor.currentSystem`), Windows 11 ARM (Notepad, x64 build), Ubuntu 24.04 Xfce on X11 (a terminal; the cursor by XFixes), Ubuntu 26.04 GNOME on Wayland through XWayland (zenity; XFixes), Ubuntu 26.04 KDE Plasma 6.6 on Wayland with the layer shell (KWrite; the cursor shape from `WAYLAND_DEBUG`).

## Result

Overlays that allow hit testing take clicks, hover and the hand on all five desktops without the focus, but GNOME with no XWayland, where the overlay is a toplevel that takes it. Not run: scrolling in an overlay, a full-screen app under it, wlroots compositors, macOS before 27.
