# Overlays let the pointer through where they draw nothing

Done: 2026-12-18

Goal: an overlay that allows hit testing ([`Config::allows_hit_testing`]) takes the pointer only where it draws (alpha above 0) and lets it through to the app below elsewhere, on every OS. An overlay is sized to the widest it draws and draws its own shadow inside, so its clear margin swallowed clicks meant for the app below on macOS and Linux (#178); a layered window on Windows already let them through.

## Decisions

- What a frame draws on is read from its pixels (`platform::drawn`, which macOS and Linux share): runs of alpha above 0 per row, read again only in the rows the frame's damage covers, rows of the same runs merged into rects, rounded out to whole points. About 27 µs for the gallery's card at 2x (744×260 pixels) read whole, 0.5 ms for 2880×1800; the OS hears of it only when it changes, not on a hover.
- macOS: leaving `ignoresMouseEvents` unset doesn't help: the window server takes the pointer over all of a layer-backed window, clear pixels too (macOS 27, an IOSurface's layer and a plain `CGImage` one alike). The event shape does: WindowServer's private `CGSSetWindowEventShape` (CoreGraphics re-exports SkyLight's) on a region of the drawn rects, in points from the window's top left, looked up with `dlsym` as `SetsCursorInBackground` is; it stays through hiding, showing and resizing, and an empty one lets everything through. Told once the view is in its window, as its first frame comes before. Toggling `ignoresMouseEvents` from global mouse moves was the other way: more code, and a click right after a move could beat it.
- Linux: the input shape of the drawn rects, in GTK's units, after each frame that changes it: X11 sets it at once, Wayland with the frame's commit. Set again at each show: GTK 3 gives a Wayland window shown again a new surface and sends no input region for it (`gdkwindow-wayland.c`, gtk-3-24), so on KDE a card hidden and shown took all its frame again, and an overlay without hit testing took clicks after its second show (as before this change too).
- Windows: no change; `UpdateLayeredWindow` with per-pixel alpha lets the pointer through pixels of alpha 0 only (as Microsoft documents a layered window's hit testing).

## Tasks

- [x] 1. `platform::drawn` and its unit tests; macOS's event shape, Linux's input shape; the docs of `Config::overlay`, `Config::allows_hit_testing` and the platform modules.
- [x] 2. In trivm VMs, the gallery's card over a typing app: a click on a clear corner or margin reaches the app below, Click still counts with its hover and the pointing hand, typed keys stay in the app.
- [x] 3. Linux: the input shape set again at each show; on KDE, a card hidden and shown again (a gallery changed for the run only), with hit testing and without.

## Result

On macOS 27 (TextEdit), Xfce on X11 (a terminal), GNOME on Wayland through XWayland (zenity) and without XWayland, and KDE with the layer shell (KWrite), a click on the card's clear margin reaches the app below (the caret moves there, or the window behind is focused) where the build before swallowed it; Click counts, hovers and shows the hand, and the keys stay in the app in front (but GNOME's toplevel, which takes the focus as before). On KDE, hidden and shown again, the card still lets clicks through its margin, and one without hit testing through all of it, where both took them before. On Windows 11 (x64 build, Notepad), unchanged, a click on the card's shadow just under it is the card's and one on its clear margin Notepad's. Not run: a Retina screen (the macOS VM is 1x, so points and pixels weren't told apart there), a hidden and shown card on GNOME without XWayland, scrolling, wlroots compositors, macOS before 27.
