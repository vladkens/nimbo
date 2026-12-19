# One translations file for every language

Done: 2026-12-18

Goal: nimbo's and an app's translations in one file where each string has all its languages side by side, as GPUI-kit's rust-i18n `locales/ui.yml`, instead of a gettext `.po` file per language: a new string was 12 files to edit and a msgmerge/msgattrib toolchain to run. One format only: `.po` support goes.

## Decisions

- `locales.toml` at the root: `source = "en"`, the keys' language, first; then a `["…"]` table per key (`t!`'s text, `tn!`'s first form), a string per language, or an array of the language's plural forms for `tn!`. The file's languages are its tables' keys, sorted. A language missing from a table shows the key; no fuzzy state (a changed key is a new string); no source locations; tables sorted (casefold, then as is); plain TOML (Python's `tomllib` reads it).
- Plural rules are the language's, not the file's: CLDR's (49) for whole counts, generated into `src/locale/plural.rs` and `scripts/i18n.py`'s `FORMS` by `scripts/plurals.py` (`make plurals`), no crate. A language's forms are the categories counts under 1000 take, in CLDR's order, positional in the arrays (the rewrite lists them in a comment under `source`); a category only millions take (French's, Spanish's, Italian's, Portuguese's, Catalan's, Breton's `many`) shows `other`, as gettext's formulas had it, so the 12 languages' arrays stayed as converted. Checked against `icu_plurals` on the 160 languages it has, 0..20000 and millions: equal.
- `source` makes the keys another language than English: `tn!` takes that language's forms (`tn!("{n} файл", "{n} файла", "{n} файлов", n)`, one for Chinese), so with no catalog the app still shows the right form; the lookup ends at it, with nimbo's own strings in it.
- `Localizations` is the file's text, `&'static str`: `.localizations(include_str!("../locales.toml"))`, `""` for none. `OWN` is nimbo's own file.
- A hand-written reader of exactly what the script writes (`src/locale/catalog.rs`): comments, blank lines, `source`, `["…"]`, bare language keys, basic strings with TOML's escapes, arrays over any lines with a trailing comma, CRLF; anything else is an error naming its line. Only the language in use is kept. No `toml` crate.
- A file that doesn't read is said on stderr (`nimbo: locales.toml, line 3: …`) and shows the keys, as nimbo reports a duplicate id; it is the app's own, built in, and its tests and `--check` catch it first. No recovery per table: strict reading. An empty translation is none, as `po.rs` had it.
- The catalog, the lookup (tag, shorter tags, a language alone's first longer tag, the keys' language ends the search) and `pseudo` are as they were.
- `scripts/i18n.py` replaces xgettext, msgmerge and msgfmt: a Rust lexer extracts `t!` / `tn!` (comments, doc comments, `#[cfg(test)]` / `#[cfg(all(test, …))]` items skipped, as wavo-app's `i18n-sources.py` skips them; a `// Translators:` comment on the lines right before the string kept, also inside the macro's parentheses), rewrites the file canonically and checks it. `--check` also fails when the file isn't what the rewrite writes, so CI catches a forgotten `make i18n`.
- Placeholders as `msgfmt -c` checked them: each form is compared with all of `tn!`'s forms (or `t!`'s text); a form fewer than 5 counts of 0..1000 take (English's one) may leave some out, any other keeps exactly the source's; an empty string or an unbalanced `{` / `}` fails. A `tn!` with another count of forms than the source language's fails too.
- nimbo's extraction is all of `src`: the locale module's own `t!` calls are all in its tests now, so the Makefile's `find` exclusion went.

## Tasks

- [x] 1. `scripts/i18n.py`: lexer, extraction, rewrite, checks, `--check`; checked against the old `nimbo.pot` (the same 84 strings, plurals and comments) and wavo-app's catalogs (the same 635).
- [x] 2. `locales.toml` converted once from the 12 `.po` files by a throwaway script; another compared them: 1008 msgid/msgstr pairs, 0 differ, the 12 formulas equal over 0..10000. `locales/` deleted.
- [x] 3. `catalog.rs` (reader + catalog), `plural.rs` (moved from `po.rs`), `mod.rs` on the file; `Cargo.toml`'s `include`.
- [x] 4. Tests: the locale tests ported; the reader's escapes, multi-line arrays, CRLF, errors by line, English for a language missing from a table, plurals; nimbo's own file has every string in every language with its formula's count of forms.
- [x] 5. Docs: the crate doc's section, `Config::localizations`, `Main::set_localizations`, `Harness::set_locale`, `Locale`, `tn!`, the readme and `docs/compare.md`; the gallery's and the messenger's Russian as TOML.
- [x] 6. `make i18n` (rewrite + check), `make check` (`--check`).
- [x] 7. CLDR's plural rules instead of `[plural]`'s formulas, and `source`: `scripts/plurals.py`, `tn!` variadic, the reader, the lookup, the script's checks; the 12 languages' forms equal the old formulas' over 0..100000 and millions, in nimbo's file and wavo-app's.

## Result

One `locales.toml` of 1196 lines holds what the 12 `.po` files and the `.pot` held in 4180, and a new string is one table in one file. `make i18n` needs only uv: no GNU gettext. An app changes `LOCALES` from 12 `include_str!` pairs to one `include_str!("../locales.toml")`, copies `scripts/i18n.py` and converts its `.po` files once.
