# What reviews missed

Bugs that agents' reviews and nimbo's tests missed, each a pattern with the case that showed it. Read it before reviewing or changing an API or a platform's input code; add a pattern when a bug of a new kind turns up.

## One of a thing an app wants several of

An API that holds one of a thing an app could want several of becomes a rewrite later. `Hotkeys::set(&str)` held one hotkey per app, and every backend hard-coded that: macOS one chord and Carbon's id 1, Windows one `RegisterHotKey` and one watched key, X11 one grab, the portal one shortcut id. Its edges did not say which hotkey either. wavo-app's shortcut per language needed all four backends rewritten to places (#90).

Ask of every new API: can an app want two of these at once (hotkeys, tray items, windows, timers, portal sessions)? Then it takes a list or is made per instance, and each callback says which.

## Every press gets its release

An app that starts something on a press (a held recording) stops it on the release: a release lost leaves it running. Check every path that drops, replaces or redirects where releases come from while a key is down.

- X11: the keyboard grab ends when the key whose press began it is released, and the keys held with it send their releases to the focused window. F5 down, F6 down, F5 up: F6's release never came and F6 stayed held (#90).
- Wayland's portal binds every shortcut in one session. Any change closes it and binds in a new one, and the old session's `Deactivated` was dropped as not ours: a held place lost its release when another place changed (#90).
- A held key whose binding changes meanwhile (paused while a recorder records) still ends with its release on the place its press had.

## A setting that replaces the defaults

A system call that takes a list of settings may take it as the whole list, not as changes to its defaults. DirectWrite's `SetTypography` with `tnum` alone, for monospaced digits, replaced the default features of the text it covered: kerning went with them, and `Wave` measured 0.5 pt wider in a font with monospaced digits than without (caught only when the unit test ran on Windows 11). Find out whether a setting adds to the system's defaults or replaces them, and test what the defaults did (kerning, ligatures) with the setting on.

## A guess that compiles into something else

An API where a plausible guess compiles and draws or does something else is a bug no compiler or test asking the right thing catches; only a picture or a user does.

- `Style::new().grow()` grew both ways where `.w(grow())` was meant: the column filled the row's height and pinned a progress bar to its top, away from its label (7GUIs). 0.2 removed it: an axis is named.
- `if ui.form_row(.., |ui| ui.toggle(..)).changed` read the row's own response, never changed, so "Open at login" flipped its state and never set autostart, for three weeks (messenger, #123). 0.2's `InnerResponse` names `.response` and `.inner` apart, with no `Deref`.
- `List::style(Style::new().pad_xy(0.0, 8.0))` replaces the list's whole box, so the list no longer grows (said at the method now); and `ui.max_frame(f32::INFINITY, None)`, SwiftUI's `maxWidth: .infinity`, only lifts a limit and stretches nothing (`ui.frame(grow(), None)` does).

Ask of every new API: what would an author who knows SwiftUI or CSS write here, and does that compile into something else? Name the axis, say where a setter replaces a default rather than adds to it, and keep a word's meaning the same in every container.

## Changes applied one by one

Applying a list of changes in order can collide with itself (all #90):

- A swap `[a, b]` → `[b, a]` registered place 0's new hotkey while place 1 still held it. Carbon refused the duplicate, `set` returned `Ok`, and one hotkey was gone. Let every old binding go first, then take the new ones.
- A shorter list: the diff walked the old length, and an index into the new list panicked.
- A place left as it was but refused now, because an earlier place took its hotkey: a diff by "changed or not" alone skipped it.
- A date typed a segment at a time was held to its range after each one: `01` of November under a 28 November minimum became the 28th before `12` made it December, and the day was lost (#123). Hold what is typed as typed, and the range on what the app sees.

## Work deferred to later

Work deferred to the main loop's idle (the portal's rebind) runs after the events already queued. Until it runs, the old state still answers: a press of a shortcut just removed or paused went to the app. And it may run after what it was for is gone: XWayland's grab, started meanwhile as the fallback, was reset to off by the rebind (#90). Check what answers in between, and that the deferred work still applies when it runs.

## Tested on the platform

A unit test of a state machine proves the machine, not the OS. None of the cases above showed in nimbo's tests until a test was written for it, and a grab's, a tap's or a portal's timing shows only on the real system. A change to a platform's input runs on that platform (a trivm VM) before it is called done, and the PR says what was not run.

## A cache checked by a stand-in

A cache kept while a cheap stand-in for its input is unchanged goes stale when the input changes behind it (#123):

- The lazy column kept its heights by index while the first and last item ids and the count held: two rows swapped inside left each measured height on the other's place, and the content height and scroll positions were off.
- Selectable text kept its runs while they were equal to the app's, but the editor had turned the app's `\r\n` into `\n`: the runs' offsets fell inside a character and the layout panicked.

Check what the cache's key leaves out, and that the cache is dropped when the value it was built from is not the one shown.

## Measured one way, drawn another

Two paths that should agree, the layout's measure and the paint, drifted apart: styled text measured runs of one font as one shaped string but drew each colour run shaped alone, losing the kerning across their edges, so `AVAV` in alternating colours drew 10% wider than its box (#123). Measure and draw from one result (one shaping, positions from its glyphs), and test the drawn ink against the measured box.

## Each part scans the whole

A loop over the parts of a thing that scans the whole thing for each is quadratic, and a test's few parts don't show it (#123): styled text found each run's extent by walking every glyph of its line, so a line of 8,000 characters in alternating colours took 750 ms a frame against 1 ms in one colour. Find all the parts' answers in one pass over the whole, and time it at a size a real app reaches (a minified file, a long log line).

## The window's own menu takes its focus

A grab the toolkit takes for a window's own menu can read as the window losing the keys. GTK's context menu grabs the seat: X11's FocusOut of the grab and Wayland's keyboard leave for the popup turned the window's `is-active` off, so a tray window closed under the menu it had just opened, and every window's app got `Focus(false)` for its own menu, which AppKit and Win32 never send (the final review before 0.1.0). Check what a window's own menus, popups and panels do to its focus on each platform, and that a window that really lost it while one was up still hears it.

## An id taken for an element built later

`Ui::take_id` hands a widget the id of the next element's place but doesn't take the place. A widget that builds another element first, a box around its root, gives that box the same place and so the root's id. The ⓘ and the warning mark on a form row's label sat in a box that sets them on the capitals' middle: the box and the mark had one id, a panic in a debug build and a "duplicate element id" line in a release one, on every settings page of wavo-app with an ⓘ (#176). nimbo's tests named every mark (`with_id`), which leaves the place free, so none saw it.

After a `take_id` by place, build the root first, or key what comes before it off the id (`ui.with_id(id.key("box")).allows_hit_testing(false)`), or, in the crate's behaviours, build around the root in `Ui::control_body`. Test a widget unnamed, as apps write it, and that every element of the frame has an id of its own.

## One rule, OS by OS

What an API promises can come free from one OS and need work on the others. An overlay that allows hit testing let the pointer through its clear pixels on Windows, as a layered window does, and took it over all its frame on macOS and Linux, its shadow's clear margin swallowing clicks meant for the app below; its docs said so (#178, fixed in #193). And what an OS is said to do needs a run: macOS is said to let clicks through a window's clear pixels while `ignoresMouseEvents` was never set, yet a layer-backed window took them over all its frame (macOS 27).

State the rule once for every OS and make each backend keep it; a per-OS exception in a doc is a bug to fix unless the OS can't.

## A press between two frames

A view reads the input at its passes, so a quick click's press and release can both come between two frames: the pass that delivers the click sees no press. A tooltip hid while `press()` was set, and so a click never hid it, its release started the rest again, and the tip showed after 200 ms over the menu the click had opened (0.2). Where a press is checked, check the click too (`Ui::click`), and that what a press stops stays stopped after its release when it should (AppKit's tooltip waits for the pointer to leave).

## A check that depends on the build

A check that runs in one build profile and not the other passes where the user doesn't run it. nimbo panicked on a duplicate element id only in a debug build; apps' tests ran in release, so wavo-app shipped duplicates that only printed a line. A version test was lenient on a PR's merge commit and strict on `main`'s release commit, which failed after the merge (wavo-app#113). Tests check the same thing in every profile: the harness panics on a duplicate id whatever the build, and an app logs it once.

## Drawn by where it is

At 1x, as Windows and Linux at 100% run, a half point is half a pixel. The plates' 36.5-point rows set each section's rows half a point off the last, and edges snapped to the window's pixels one by one rounded a switch's 1.5-point knob inset up in one row and down in the next: knobs at different heights on one page (#202). On a Mac at 2x nothing showed. The layout now puts every size, padding, gap and offset on the window's pixel grid itself, so a box draws the same wherever it is, whatever values it is given; and the theme's and forms' layout values lie on a 4-point grid (`the_plates_lie_on_the_four_point_grid`), as does every number written into a layout call in the library (lint's `off-grid`: a multiple of 4, or 0, 1 or 2; a number kept off it on purpose says why in `// off-grid: <why>`). What sizes itself by text while building uses `Ui::measure`, which rounds as the layout does, never a raw width times a count. Check a look at 1x and 1.5x and with Windows' sizes (Segoe UI's field is 26 high, not 24), not only on a Mac at 2x.

## A check the OS counts as an ask

What reads as a question can be an answer to the OS. On macOS 27.3 every `AXIsProcessTrusted` call of an app without Accessibility, with or without its prompt option, reaches `universalAccessAuthWarn`, which notes the app as recently denied and so shows no dialog for it later; horolog polled `accessibility()` every tick and never got a dialog. And the same release made `AXIsProcessTrusted` true when the user allowed the app only some apps (Choose Apps), where an event tap and posted keys still fail. `accessibility()` now asks TCC's preflight there, which notes nothing and is true only for control of every app. A permission check polled or run at launch must be one the OS doesn't take for a request: check what the OS logs for it (`log show --predicate 'process == "universalAccessAuthWarn"'`) on the newest macOS, from an app never granted, not from a terminal that already is.

## A list each app keeps for itself

What the OS tells this process may not be what it tells the next one. Once an input method was registered, macOS listed it at once for the app that registered it, while every sandboxed app, System Settings' Keyboard pane included, went on reading its own older list on disk: no consent sheet, and no text into Safari, Notes or TextEdit, though `status()` said ready. The VMs never showed it: macOS 27.3 renewed the lists there, and leaves them old only where `~/Library/Keyboard Layouts` exists, as on a Mac with a layout of its own. After registering something with the OS, check that another process sees it, a sandboxed one too, and test on a system that was used before the install, its apps opened first.

## An answer kept for the process

A permission check may answer from memory: AX's, asked just as access was given, and CoreGraphics' kept the "no" from before it, so a running app sees it only once started again, on 27.3 always and before it now and then. An event tap tried instead tells the truth, but refused it brings up the system's dialog before 27.3: 0.2.6 asked for access at every launch. `accessibility()` is Apple's own check, and an app that knows better says so with `Paste::trusted`. Test a permission by granting it to the app while it runs, and by starting the app without it and touching nothing, on 27.3 and on an older macOS.
