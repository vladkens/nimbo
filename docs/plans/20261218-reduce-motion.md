# Reduce motion

Goal: the user's request for less motion, as SwiftUI's `@Environment(\.accessibilityReduceMotion)`: an app reads it, and nimbo's own widgets move nothing while it is on. Today every knob slides and every dialog rises whatever the system says.

## Decisions

- A field of `Appearance`, `reduce_motion`, beside the scheme and the accent: the platforms already send the appearance before the first frame and on each change, the runtime drops repeats and redraws, and a test sends it as it sends light or dark (`Appearance::LIGHT.with_reduce_motion(true)`, as `Appearance` is non-exhaustive).
- `ReduceMotion(bool)`, an environment value as `Enabled` is, the OS's by default, so a part can be shown still; `Ui::accessibility_reduce_motion()` reads it, as `Ui::color_scheme()` reads the scheme.
- Movement is instant while it is on, fades stay (Apple's guidance: dissolve in place of slide): the switch's knob, the disclosure chevron's turn (a disclosure group's and a form section's), a dialog's rise (it fades in where it stays). Hover, tooltip, scroll bar and dialog fades keep their time.
- macOS `NSWorkspace.accessibilityDisplayShouldReduceMotion` (10.12), changes by `NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification` on the workspace's notification centre, to the delegate's selector the accent's change takes too. Windows `SPI_GETCLIENTAREAANIMATION` off (Settings › Accessibility › Visual effects › Animation effects), re-read on `WM_SETTINGCHANGE` for `SPI_SETCLIENTAREAANIMATION`. Linux GtkSettings' `gtk-enable-animations` off (GNOME's Reduce Animation, XSETTINGS' `Gtk/EnableAnimations`), by its `notify`.

## Tasks

- [x] 1. The field, the environment value and the getter, the three platforms, the contract's docs, the motions that respect it, the gallery's Reduce motion block, the tests (a switch's knob at its end the next frame, a dialog that doesn't rise, the defaults).
- [ ] 2. In trivm VMs, the gallery's Reduce motion block and a dialog with the setting flipped while it runs: the text follows without a restart, the knob jumps and the dialog fades in place while on. macOS 27 (System Settings › Accessibility › Display › Reduce motion), Windows 11 (Animation effects), Ubuntu GNOME on Wayland and X11 (Reduce Animation), Xfce (`xfconf-query -c xsettings -p /Gtk/EnableAnimations -s false`), KDE Plasma (animation speed Instant, which kde-gtk-config should pass on to GTK).
