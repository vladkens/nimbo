# Token field and text input suggestions

Done: 2026-12-28

Two controls an app's address fields need: a token field, recipients drawn as chips inside a text field as NSTokenField and Mail's To field show them, and a list of suggestions under a text field as the person types, as SwiftUI's `.textInputSuggestions` (macOS 15) and NSTokenField's completions.

## Shape

- `Suggestion::new(completion, title).subtitle(..)`: a row, as `Tag::new(value, label)` is a picker's option; SwiftUI's `Text(title).textInputCompletion(completion)`.
- `TextField::new(&mut text, prompt).suggestions(&rows)`: picking replaces the text (SwiftUI: the completion string replaces it).
- `TokenField::new(&mut tokens, &mut text, prompt, token)` with `.tokenize(..)` and `.suggestions(..)`: SwiftUI's `.searchable(text:tokens:token:)`, AppKit's `displayStringForRepresentedObject` and `representedObjectForEditingString`; picking pushes the row's token (SwiftUI's `.searchCompletion(token)`).
- Headless: `Ui::suggestions_behavior` (keys and pointer, before the field's behaviour) and `Ui::suggestion_list` (the list in the environment's `MenuStyle`, after it); `Ui::token_field_behavior` (chips' selection and keys, commits) over `Ui::text_field_behavior`. The look: `TokenField` in the styled layer, from the theme.

## Steps

- [x] Core: a key a control takes for good reaches no later reader (`Ui::swallow`, crate-private)
- [x] Suggestions behaviour: open on an edit, ↑/↓, Enter/Tab pick, Esc closes, click picks, the field keeps focus
- [x] Menu items with a second line (`MenuItemConfiguration::subtitle`), drawn by both menu styles
- [x] `TextField::suggestions`
- [x] Token field behaviour: commit on `,` `;` Enter, paste of several, blur; Backspace selects then deletes; ←/→; Delete
- [x] `TokenField` look: chips wrap, field grows, hover and hand, accessibility names
- [x] Tests: behaviour, pixels, accessibility
- [x] Gallery rows and staged shots; shots read in light and dark
- [x] `make check`, `make test`, commits
- [x] `make api-shots` for the two new rows
- [x] The app that asked switches its address fields to `TokenField` (under `PlainTextFieldStyle`: no box)

## Result

`TokenField` with `.tokenize` and `.suggestions`, `TextField::suggestions` and `Suggestion` shipped in #219 with their gallery rows; under `PlainTextFieldStyle` the token field draws no box. A typed separator commits the text before it, a paste with one all of it, Enter or a blur the rest; deletions, cuts and undo commit nothing.
