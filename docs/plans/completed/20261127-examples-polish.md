# The examples, polished

Done: 2026-12-04

The owner ran #123's examples in real windows on 2026-11-27 and found them broken or crude. Everything below is to be fixed and checked by the manager itself: harness tests for logic, shots at real size in light and dark looked at closely, and timings measured, not only `make check` and `make test`. The work lands in #123 (branch `examples`): library fixes as their own commits (one unit each, only `src/` plus its tests, the gallery's table and `docs/api.md`), example changes as their own.

## Library

- [x] Dock: a click on the Dock icon brings back a minimized or closed window when the app set no `on_reopen` (`applicationShouldHandleReopen` answers `false` always, `src/platform/macos/shell.rs`); counter can't be restored after minimizing
- [x] Selection: a click elsewhere in the window clears a field's or selectable text's selection; the window losing focus keeps it (seen in the gallery's code box)
- [x] Grid: one `gap(8.0)` gives ~28 px between columns and ~12 px between rows; find why; SwiftUI's `Grid(horizontalSpacing:verticalSpacing:)` takes both. Cause: the gallery's grid is 120 wide, its equal columns wider than the 28-pt swatches; the code text says `gap(8.0)`, the block uses `6.0` (fixed with the gallery's code)
- [x] The gallery's sidebar list: clicking items ("Button", "Controls") makes the selected row's fill vanish for a few frames every few seconds
- [x] Text field: pasting a huge text must not stall the app: caret stops kept across frames, 1 MB multi-line ~11 → ~1 ms a frame (release)
- [x] Text field: a 1 MB single line reshaped whole on each key (~16 ms release); a line past 8 KB is shaped, measured, stopped at and drawn in pieces cut by its content, so a key shapes one piece: ~3.4 ms, as a multi-line megabyte
- [x] Lazy column of mixed heights: opening a chat of 3,000 messages takes seconds because every row's height is measured before the first frame; estimated heights for rows not yet shown, measured as they show, so a long list opens as fast as a short one; a width change must not re-measure everything
- [x] Scrolling: the chat doesn't scroll with the mouse wheel (likely the example's hand-made stick-to-bottom; a library scroll anchor at the bottom, SwiftUI's `defaultScrollAnchor(.bottom)`, so examples need no workaround)
- [x] Styled text: runs of different colours and weights in one paragraph (SwiftUI `AttributedString` / `Text` concatenation), enough for syntax-coloured code in the gallery and a coloured diff in custom-look
- [x] Emoji: the system's emoji and symbols palette (macOS `orderFrontCharacterPalette:`, Windows Win+. panel) instead of a hand-made menu
- [x] Dates: a date input (SwiftUI `DatePicker`) so the flight booker isn't free text
- [x] pr-gate's review of the branch: a lazy column's heights after a reorder inside, the date picker's two digits and a mark after a full segment, colour runs measured as one but drawn apart (kerning), a run's edges in a ligature and right to left, spaces in a wider run's font, grounds culled by ink, a cut line's ellipsis ink, runs over a text the editor changed (a panic)
- [x] pr-gate's second pass: a run's extent walked the whole line for each run (8,000 characters in two colours ~750 → ~1.5 ms a frame); DirectWrite lists right-to-left glyphs in the text's order, so a ground there drew nothing. The tests run on a Windows 11 VM (trivm) too: the search field was 2 shorter than a text field there, its height fixed where the text field's grows with Segoe UI's line
- [ ] Styled text left for later: font runs right to left are placed in logical order (no bidi reordering, as before); a glyph over two colour runs (a ligature, Arabic lam-alef) takes its first one's colour (no clip per glyph)

- [x] Messenger runs its view 3 times every frame: nodes the view reads aren't found in the previous frame (near the toolbar). Cause: the toolbar centred its title on the width the last frame snapped to pixels; half a point off snapped it to the other width, back and forth, so its `settle` re-ran the view to the cap each frame. The title's offset is on whole points now
- [x] `lazy_col` has no spacing (SwiftUI `LazyVStack(spacing:)`); messages pad themselves: it takes a `Style`, its gap the spacing
- [x] Date picker: the separators are spaced (`2026 - 11 - 27`); AppKit's are tight, its digits tabular

- [x] Checked on a macOS 27 VM (trivm): the Dock brings back a minimized counter; the emoji picker opens at the caret and its pick lands there; a click elsewhere clears the gallery's selected code
- [x] `character_palette::available` returns `nimbo::Error` as `autostart::available` does, not a `String`

- [x] A count on the app's icon, as Telegram's unread count (macOS `NSDockTile.badgeLabel`, Windows `ITaskbarList3::SetOverlayIcon`, Linux Unity's `LauncherEntry`), missed in the first pass; for 1.0: [nimbo#139]

## Gallery

- [x] Each block's code is real, multi-line, formatted Rust that builds what the page shows, syntax-coloured, not a one-liner with `…`; `docs/api.md` follows
- [x] Stacks: HStack and VStack as two blocks, each showing its own thing
- [x] Lazy column: the picture cuts a row in half; Scroll anchor: the picture doesn't show what anchors
- [x] Spacer and Divider: show what they do (a spacer pushing items apart, dividers between items in a row and a column)
- [x] Disabled variants that don't dim: help marks, the slider's value, a section's header and footer, selectable text, the toolbar's title, the custom picker's chip (dark), tabs, split. The ⓘ now dims with its row and still shows its tip, reversing the earlier "stays as dark" choice (`tests/settings.rs`)
- [x] Small switch as large as the regular one; small badges not capsules: `Sizes::switch_small`, 30 × 13, AppKit's mini
- [x] Tabs and Split blocks look crude; the accessibility pair's slider spans the page: tabs are AppKit's tab view (segments on a box's top edge; `Sizes::tab_h` is gone), splits framed with their shares, the panes' grounds rounded with the frame
- [x] Identity, Focus and pointer, Frame request: swatches that explain nothing; Scroll indicators: the picture shows no knobs: tiles that keep their click counts through a rotation, labelled focus tiles, a wave and its time; each shot staged by input (`stage`)
- [x] Menu bar block isn't live: the gallery sets no menu bar: Track ▸ Play ⌘P and File ▸ New Track ⌘N, counted in the block; checked on the VM by menu and by key
- [x] Styled text's sample in the theme's colours, not the code boxes' palette
- [x] The blocks' whole code dwarfed SwiftUI's one line: each block shows nimbo's call beside it (written with its code's words, a test checks), the whole code a click away in place; `docs/api.md` links it on main by its lines, which the gallery's test keeps fresh
- [x] The `assets` branch serves main too: `make api-shots` deleted pictures main's `docs/api.md` still showed; it adds new ones and keeps the old now ([nimbo#132](https://github.com/vladkens/nimbo/pull/132))

## 7GUIs

- [x] Temperature: units as °C and °F, sane number formatting
- [x] Flight: a real date input; an invalid date (`11.03.12`) is rejected and shown invalid: date pickers, the return's range from the departure, the departure's from today
- [x] CRUD: the filter and the list make sense to a user (filter by name, as typed); no silent duplicates
- [x] Cells: a click selects a cell and shows it, arrows move, Return or typing edits, Escape cancels, as in a spreadsheet; double click also edits
- [x] Cells: the scrollers cover the headers (the vertical one over the `H` header, the horizontal one over row `10`'s number): insets for scroll indicators, or headers outside the scroll view: `ui.content_margins(…, ContentMarginPlacement::ScrollIndicators)`, SwiftUI's `contentMargins(_:_:for:)`
- [x] Flight: the invalid field's text sat 2 pt left of the valid one's: its frame now has the theme's padding
- [x] Flight: the two dates need labels (Departure, Return), with the date input: a form in columns, as SwiftUI's `.columns`
- [x] Timer: the slider's track ends 7 pt inside the gauge above it on each side (AppKit's track runs the control's width): the theme's slider draws it so; the task a form in columns
- [x] CRUD: the list is a square-cornered box beside a rounded search field; its selection runs into the border: a text field's box, the inset style's selection rounded and in from the sides (SwiftUI's `.inset`), the search field as high as the text fields (AppKit's are, 24 at the regular size)
- [x] One file per example: cells went into `examples/7guis/`, folded back into `7guis.rs`

## Custom look

- [x] A copy of Sublime Merge's look: a small git client (commit list, a coloured diff, a file list), dense and dark, its own palette and styles

- [x] Reviewed on shots: text on a selected row reads, a search selects its first match and gives the old one back, the graph column keeps its place
- [x] Checked on the VM: the system's title bar showed above its own tabs; the window is unified now, the tabs right of the traffic lights, the empty band moving the window (a double click zooms it)
- [x] Library gaps it worked around: `Split` and the search field have no style; a field style has no slot beside the text; nothing scrolls an item to the top (SwiftUI `scrollTo(id, anchor: .top)`); menus have no style; a custom-icon button has no accessible name; a disclosure reads as a check box: `SplitStyle` ([nimbo#133]), `scroll_to` at an anchor ([nimbo#134]), `MenuStyle` ([nimbo#136]), an icon's label and `DisclosureGroup` ([nimbo#137]), field accessories and a styled search field ([nimbo#140])

## Messenger

- [x] Opening the archive chat is instant (see the lazy column)
- [x] The chat scrolls with the mouse wheel and trackpad
- [x] The chat list looks like a modern messenger: rounded selection, sane gaps, no focus-dependent selection colour: a 44-pt avatar, the name, two lines of the last message, the time and an unread pill in 64-pt rows inset 10, the selection a rounded plate in the accent whichever control has focus (a `ListStyle` of the example's own)
- [x] The sidebar's top (traffic lights, toggle, search) sits right, and the sidebar's width can be dragged: the search inset as the rows, the sidebar dragged between 220 and 380 (`Split::max`); the traffic lights aren't drawn in the harness, so their row is left for a real window
- [x] The profile panel: proper layout, gaps and shapes: a centred avatar, name and status, then plates in System Settings' look (about, username, messages; mute; export and clear)
- [x] Bots and people: some contacts are people, some bots; at least one bot posts by itself now and then, so the app is visibly alive: two people (round avatars, online or last seen) and five bots (square avatars, a `bot` tag); Herald posts every 20 s through the proxy, on the window's clock in the harness
- [x] Emoji from the system palette, not a plain menu: no button where the OS has none

## Other

- [x] A disabled segmented picker keeps a dimmed accent while the gallery's custom chips go grey; one rule for both is open: both keep the accent, dimmed; marks lose it ([nimbo#135])
- [x] `cargo` warned that `package.homepage` is redundant: a build in `.worktrees/` read the main checkout's manifest above it; `Cargo.toml` is a workspace of its own now ([nimbo#132](https://github.com/vladkens/nimbo/pull/132))

## Result

The examples landed in [nimbo#123], the library fixes with them in #128–#131 and the gaps after in
#132–#140. Left for later: styled text's font runs right to left in logical order (no bidi
reordering) and a glyph over two colour runs taking its first run's colour.

[nimbo#123]: https://github.com/vladkens/nimbo/pull/123
[nimbo#133]: https://github.com/vladkens/nimbo/pull/133
[nimbo#134]: https://github.com/vladkens/nimbo/pull/134
[nimbo#135]: https://github.com/vladkens/nimbo/pull/135
[nimbo#136]: https://github.com/vladkens/nimbo/pull/136
[nimbo#137]: https://github.com/vladkens/nimbo/pull/137
[nimbo#139]: https://github.com/vladkens/nimbo/pull/139
[nimbo#140]: https://github.com/vladkens/nimbo/pull/140
