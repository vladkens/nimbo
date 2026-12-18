# Invalid input

Done: 2026-12-18

Goal: an app marks a text field or a form row invalid with a message, in the theme's look, read by screen readers; a dialog keeps its confirming button disabled while its input is invalid.

## Decisions

- SwiftUI has no invalid state of its own; System Settings shows a message under the row and the warning mark, an alert's button takes `.disabled(name.isEmpty)`. nimbo's form: `ui.invalid(message)`, an environment value like `ui.disabled(yes)`, for the next control or every control in the next container; `None` puts nothing.
- A field reads it (`TextFieldConfiguration::is_invalid`) and draws the theme's frame in its `FieldStyle::invalid` colour; it never draws the message. A form row shows the message under its controls, a dialog under its field; anywhere else only the look and the screen reader carry it, so list rows keep one height.
- `FieldStyle` gets getters, as `TextStyle::get_color`, so a custom style restates nothing of the theme's frame.
- a11y: `State::Invalid` and an error text, a labeled pair's third part (`LabeledPairRole::Error`). macOS: `AXInvalid` and the error in `AXHelp`; Windows: `IsDataValidForForm` and `HelpText`.
- `Dialog::disabled(yes)` disables the confirming button; the dialog's behaviour skips a disabled button (Tab, Return, Space), Cancel and Escape still answer.

## Tasks

- [x] 1. The environment value, the field's look and getters, the a11y model and both adapters, the form row's and the dialog's message, 7GUIs off its own style, gallery blocks, tests.
- [x] 2. `Dialog::disabled`, the behaviour skipping disabled buttons, the gallery's dialog block, tests.
- [x] 3. Shots light and dark against `docs/settings.png`.

## Result

`ui.invalid(message)` marks a field or a form row: the theme's field takes a red edge on a tinted ground (light and dark), a form row and a dialog show the message under the control after a warning mark in the caption's size, the control and the label staying where they were; VoiceOver reads `AXInvalid` and the error in the help, Narrator `IsDataValidForForm` and `HelpText`. `Dialog::disabled` keeps the action off while the input is invalid. Not run: VoiceOver and Narrator themselves (no VM here), the Windows tests (clippy only).
