# nimbo

A small custom-drawn desktop UI toolkit in Rust: its own CPU renderer draws every widget over a thin native layer for the window, input and text. The crate's design is in the rustdoc of `src/lib.rs`, the platform contract in the docs of `src/platform/mod.rs`, what each file does in its `//!` doc (`make size ARGS=--map` lists them), the commands in the `Makefile` and each script's docstring, the plans in `docs/plans/`.

## Boundaries

- nimbo serves any app, not one: it takes a control or pattern SwiftUI or AppKit has, in macOS's look; an app's screens, its own design and its subject (meetings, speakers) stay in the app, and nimbo's code, docs, tests and gallery never name them.
- macOS (Apple Silicon) comes first, then Windows and Linux. macOS 11 is the minimum, rustc's default deployment target, so an app sets none: an API newer than 11 runs behind `objc2::available!` or `respondsToSelector:` with a fallback (or its feature reports itself unavailable), and no C symbol newer than 11 is linked. The CPU renderer draws everywhere.
- No private API, on any system: only what the vendor's public headers or docs declare. No private framework, no undocumented function, selector or key, not through `dlsym` or by name either. Where there is no public way, the feature reports itself unavailable, or the owner decides.
- Every crate needs a reason: the `objc2` family on macOS, `windows-sys` on Windows, none on Linux (GTK 3 and the system libraries load at run time), plus a handful of small crates. Change dependencies only with `cargo add` / `cargo remove` / `cargo upgrade`, never by hand. When the crate count changes, update every crate count in the readme (macOS / Windows / Linux, nimbo excluded), counted per target with `cargo tree -e normal --target <triple> --prefix none --no-dedupe | sort -u | grep -v '^nimbo ' | wc -l` for `aarch64-apple-darwin`, `x86_64-pc-windows-msvc` and `x86_64-unknown-linux-gnu`. Frameworks with hundreds of crates (GPUI, egui, iced) are references to read, not to build on.
- A PR is one whole, focused piece of work: everything one goal needs (a feature with its fixes, a batch of changes an app needs from the toolkit), never split into a PR per commit or per fix, since each merge then conflicts with the rest. Its author rebases it on `main` and fixes the conflicts before asking for the merge. `make size ARGS=--check` warns past ~600 lines of library code: a reason to check the design, never to split the PR.
- Keep third-party checkouts in `3rd/` (gitignored), never modify them, and name the source file in a comment when porting from one, keeping its license.
- Open real windows on the developer's machine only with their permission: one example, 1–3 launches, never in a loop.
- Judge changes on feel, measured where possible: input-to-photon latency, frame time while scrolling and resizing, cold start, memory, text quality (shaping, subpixel positioning, IME), build time.

## Code

- OS-dependent code lives only in `src/platform/<os>/`.
- The crate is layers, bottom to top: the base vocabulary (geometry, events, keys, menus), text, render, OS services, the ui core, headless behaviour, the styled design system, the shell, the harness. A file never uses an item of a higher layer: move the item down or hand it in from above (a hook, a parameter). The styled layer builds on the public ui only, so a design system outside the crate could do the same. A new file gets its layer in `PLACES` of `scripts/lint.py`, which `make check` runs; `scripts/lint-baseline.txt` lists what breaks the rules today and only shrinks: fix a finding, delete or lower its line.
- Widgets and containers are add-ons over the `src/ui/` core: they keep their build-time state in `Ui::slot` and content built in part in `Tree::partial`, never in fields the core adds for them.
- Every styled widget is a headless behaviour (hover, press, click, focus, keys, the value it edits) plus drawing from the theme, so an app can draw its own look over the same behaviour.
- Reach a window's state only through `try_borrow*` or the platform's helper over it (macOS `View`, Windows `with_window`, Linux `with`), never `borrow_mut` in a callback: the system calls back in from nested run loops (panels, permission prompts, Finder). When it is busy, defer the work, never drop it.
- Start every `.rs` file with `// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo`, then a `//!` doc whose first sentence says what the file does; a PR's description carries the `make size ARGS=--map` lines of the files it adds or changes.
- Code names another module's item through a `use` (`Shortcut::char('a')`, not `crate::keys::Shortcut::char('a')`); clippy's `absolute_paths` misses generic types (`Tag`, `Frame<'_>`).
- Keep a file within ~800 lines of code (not counting tests, docs, comments and blanks; `make size ARGS=--files` counts them) by splitting it into submodules.
- Helper scripts go in `scripts/`: Python run with `uv run`, kebab-case names.

## UI

- The look follows macOS System Settings, measured from screenshots, and must also look right on Windows and Linux.
- Components and their behaviour take SwiftUI as the reference (AppKit where SwiftUI has no answer): a component aims at its SwiftUI counterpart's behaviour and API shape without copying it 1:1.
- A control's width never changes for the text beside it; notes and descriptions wrap onto their own lines and the row grows.
- Rows in a list keep one height in every state (idle, in progress, failed, selected).
- Every clickable element shows the pointing hand and a hover (the toolbar's tabs only the hand, as in System Settings); transitions are animated, 120–170 ms.
- A mark or icon is optically centred like its neighbours; check its alignment against them, not alone.

## API shape

- Find SwiftUI's form of a piece first (developer.apple.com) and take it: a view built from ordinary children plus general modifiers (`ui.help`, `ui.disabled`, `ui.control_size`); no modes, `_with` or `_sized` variants, or tuple lists for one caller.
- One name per concept: a text or a closure goes through one method (`impl Into<Content>`), not a pair. No second way to say what a call or a chain already says (`Style::size(w, h)` beside `.w(w).h(h)` was one) unless SwiftUI has that very shortcut; existing shortcuts stay.
- A plausible guess never compiles into something else (`docs/review.md`): a size names its axis (`.w(grow())`, never one word for both), a setter that replaces a default rather than adding to it says so, a positional array's order is written at its method. Where this and SwiftUI's form disagree, SwiftUI's form wins.
- Behaviour goes on the element as it is built (`ui.help(tip).icon_button(..)`), never attached later by index or a derived id.
- A choice of more than two states, or two exclusive flags, is an enum named as SwiftUI names it; no sentinel values (0 for the default) and no stringly-typed choices (a menu's actions are the app's own type).
- A PR that adds an API answers in its body, before the owner asks: what SwiftUI (or AppKit, or Apple's framework) calls it and where ours differs in shape or names, and why; what theirs has that ours lacks, whether Windows and Linux could do it too, and whether an app needs it now or it waits; and where it breaks nimbo's own forms above (one name per concept, `impl Into<Content>` for a text or a view, enums as SwiftUI names them, its gallery row).
- Every new API goes into the gallery's table (`examples/gallery.rs`); `make api-shots` writes `docs/api.md` from it, and its pictures, made only that way, into the `assets` branch (its worktree at `.worktrees/assets`), which a person pushes after looking at them; it compresses them with `pngquant` and `oxipng` (`brew install pngquant oxipng`).
- Bad: `FormRow::new("parakeet").caption_parts(&[("WER 4.7%", Some(TIP)), (" · 740 MB", None)])`. Good: `FormRow::new("parakeet").caption(|ui: &mut Ui, s: TextStyle| { ui.help(TIP).text("WER 4.7%", s.underline(LinePattern::Dot)); ui.text(" · 740 MB", s); })`.

## Tests

- Tests are ordinary `#[test]` functions; `Cargo.toml` has no `[[test]]` sections. An example's tests are in `tests/<example>.rs`, one per thing they check: each includes the example with `#[path]`, drives it through the harness and asserts app state and pixels (helpers in `tests/common/`); what no example shows gets a small app inside its test file (`mod app`); pure logic gets inline unit tests. They run in parallel on libtest's threads, so the harness and what it reaches stay thread-safe. They never show a window or a status item, nor start an event tap.
- Verify every visual change by looking at its harness shot yourself (`cargo run --example <name> -- --shot <file.png>`, `--appearance light|dark`): open the image, cropped for text detail, and compare it with the macOS references (`docs/settings.png`) at the same scale when the look is meant to match.
- A PR that touches the macOS accessibility adapter runs `scripts/ax-check.py`; harness tests assert the model with `Harness::a11y()`.
- A PR that touches a platform's event loop or present path runs `make pace` on each backend it touches: GTK on Wayland and X11 (`GDK_BACKEND=wayland|x11`), Windows; CI runs it on X11 under Xvfb.
- Once `~/Code/vm` has a macOS 12 profile, a change to a fallback for an older macOS gets a smoke run there (12 is the oldest Apple Silicon can run): a couple of examples start, come to the front, animate and quit; nothing heavier.

## Workflow

- Before reviewing or changing an API or a platform's input code, read `docs/review.md`: the bugs reviews missed here, as patterns with their cases. Add a pattern when a bug of a new kind turns up.
- For multi-step work keep a checklist in `docs/plans/yyyymmdd-<name>.md` and tick it during the work; when done add `Done: yyyy-mm-dd` and a short `## Result`, and move it to `docs/plans/completed/`.
- A release PR (`release: v…`) writes the code's size into the readme with `make size ARGS=--readme`; its CI fails while the readme shows an old one.
- `make check` (it needs nightly rustfmt, `rustup target add x86_64-pc-windows-msvc x86_64-unknown-linux-gnu` and, on a Mac, Xcode's clang for `scripts/macos-min.py`) and `make test` pass before a commit; `make prepare` formats the code, adds the blank lines `make check` asks for and applies clippy's fixes.
- A commit is one short lowercase line, `<area>: <what changed>`, with no body; docs go in the same commit.
