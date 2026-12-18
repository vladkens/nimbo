# One translations file for every language

Done: 2026-12-18

Goal: nimbo's and an app's translations in one file where each string has all its languages side by side, as GPUI-kit's rust-i18n `locales/ui.yml`, instead of a gettext `.po` file per language: a new string was 12 files to edit and a msgmerge/msgattrib toolchain to run. One format only: `.po` support goes.

## Decisions

- `locales.toml` at the root: `[plural]` first, each language's formula (gettext's `Plural-Forms` after `plural=`), its keys the file's languages in their order; then a `["…"]` table per English key (`t!`'s text, `tn!`'s singular), a string per language, or an array of the formula's forms for `tn!`. A language missing from a table is English for that string; no fuzzy state (changed English is a new key); no source locations; tables sorted (casefold, then as is), languages in `[plural]`'s order; plain TOML (Python's `tomllib` reads it).
- `[plural]` holds the bare formula, no `nplurals`: the count of forms is the formula's largest value over 0..1000, plus one.
- `Localizations` is the file's text, `&'static str`: `.localizations(include_str!("../locales.toml"))`, `""` for none. `OWN` is nimbo's own file.
- A hand-written reader of exactly what the script writes (`src/locale/catalog.rs`): comments, blank lines, `[plural]`, `["…"]`, bare language keys, basic strings with TOML's escapes, arrays over any lines with a trailing comma, CRLF; anything else is an error naming its line. Only the language in use is kept. No `toml` crate.
- A file that doesn't read is said on stderr (`nimbo: locales.toml, line 3: …`) and shows English, as nimbo reports a duplicate id; it is the app's own, built in, and its tests and `--check` catch it first.
- The catalog, `plural_form` (`plural.rs`), the lookup (tag, shorter tags, a language alone's first longer tag, English ends the search) and `pseudo` are as they were.
- `scripts/i18n.py` replaces xgettext, msgmerge and msgfmt: a Rust lexer extracts `t!` / `tn!` (comments, doc comments, `#[cfg(test)]` / `#[cfg(all(test, …))]` items skipped, as wavo-app's `i18n-sources.py` skips them; a `// Translators:` comment on the lines right before the string kept, also inside the macro's parentheses), rewrites the file canonically and checks it. `--check` also fails when the file isn't what the rewrite writes, so CI catches a forgotten `make i18n`.
- Placeholders as `msgfmt -c` checked them: each form is compared with `tn!`'s plural (or `t!`'s text); a form the formula takes for fewer than 5 counts of 0..1000 (English's one) may leave some out, any other keeps exactly the English ones; an empty string or an unbalanced `{` / `}` fails.
- nimbo's extraction is all of `src`: the locale module's own `t!` calls are all in its tests now, so the Makefile's `find` exclusion went.

## Tasks

- [x] 1. `scripts/i18n.py`: lexer, extraction, rewrite, checks, `--check`; checked against the old `nimbo.pot` (the same 84 strings, plurals and comments) and wavo-app's catalogs (the same 635).
- [x] 2. `locales.toml` converted once from the 12 `.po` files by a throwaway script; another compared them: 1008 msgid/msgstr pairs, 0 differ, the 12 formulas equal over 0..10000. `locales/` deleted.
- [x] 3. `catalog.rs` (reader + catalog), `plural.rs` (moved from `po.rs`), `mod.rs` on the file; `Cargo.toml`'s `include`.
- [x] 4. Tests: the locale tests ported; the reader's escapes, multi-line arrays, CRLF, errors by line, English for a language missing from a table, plurals; nimbo's own file has every string in every language with its formula's count of forms.
- [x] 5. Docs: the crate doc's section, `Config::localizations`, `Main::set_localizations`, `Harness::set_locale`, `Locale`, `tn!`, the readme and `docs/compare.md`; the gallery's and the messenger's Russian as TOML.
- [x] 6. `make i18n` (rewrite + check), `make check` (`--check`).

## Result

One `locales.toml` of 1196 lines holds what the 12 `.po` files and the `.pot` held in 4180, and a new string is one table in one file. `make i18n` needs only uv: no GNU gettext. An app changes `LOCALES` from 12 `include_str!` pairs to one `include_str!("../locales.toml")`, copies `scripts/i18n.py` and converts its `.po` files once.
