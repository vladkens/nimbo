# From .po files to locales.toml

nimbo 0.2 reads your app's translations from one `locales.toml`, with every language side by side, instead of a `.po` file per language. GNU gettext is gone: one test of your app checks the file and writes its updates. Your `t!` and `tn!` calls in English stay as they are.

## Move a 0.1 app

1. Convert your `.po` files with the script below, which needs [uv](https://docs.astral.sh/uv/):

   ```sh
   uv run po2toml.py locales > locales.toml
   ```

2. Load the file instead of the pairs:

   ```rust
   // 0.1
   const LOCALES: Localizations = &[("de", include_str!("../locales/de.po")), /* … */];
   // 0.2
   const LOCALES: Localizations = include_str!("../locales.toml");
   ```

3. Add the test:

   ```rust
   #[test]
   fn localizations() {
     nimbo::check_localizations("locales.toml", "src");
   }
   ```

4. Run `NIMBO_WRITE_LOCALES=1 cargo test localizations`. It sorts the file, adds your `// Translators:` comments and English's plural forms, then lists what's left to translate.

5. Delete `locales/` and the gettext steps from your Makefile and CI. From now on, `cargo test` checks the file.

`make i18n` in an app is then one line: `NIMBO_WRITE_LOCALES=1 cargo test localizations`. The file's format, contexts and plural forms are in [the crate's docs](https://docs.rs/nimbo/latest/nimbo/#strings-in-the-users-language).

## The converter

It names each plural form by its [CLDR](https://cldr.unicode.org/index/cldr-spec/plural-rules) category, taken from Babel. Fuzzy and empty entries stay out, so the test lists them as missing. On nimbo's own files and wavo-app's, it gave back all 8,628 translations.

```python
# /// script
# dependencies = ["babel", "polib"]
# ///
# nimbo 0.1's locales/*.po into 0.2's locales.toml: uv run po2toml.py locales > locales.toml
import json
import sys
from pathlib import Path

import polib
from babel import Locale

ORDER = ["zero", "one", "two", "few", "many", "other"]
quote = lambda s: json.dumps(s, ensure_ascii=False)  # a TOML basic string

tables = {}
for path in sorted(Path(sys.argv[1]).glob("*.po")):
    lang = path.stem
    rule = Locale.parse(lang, sep="-").plural_form
    cats = sorted({rule(n) for n in range(1000)}, key=ORDER.index)  # CLDR's, for counts
    for e in polib.pofile(str(path)).translated_entries():
        key = quote(e.msgid) + (f".{quote(e.msgctxt)}" if e.msgctxt else "")
        forms = [e.msgstr_plural[i] for i in sorted(e.msgstr_plural)] or [e.msgstr]
        if e.msgid_plural and len(forms) != len(cats):
            print(f"{lang}: {e.msgid!r} has {len(forms)} forms, CLDR {cats}", file=sys.stderr)
            continue

        if e.msgid_plural and len(cats) > 1:
            value = "{ " + ", ".join(f"{c} = {quote(f)}" for c, f in zip(cats, forms)) + " }"
        else:
            value = quote(forms[0])

        tables.setdefault(key, []).append(f"{lang} = {value}")

print('source = "en"')
for key, rows in tables.items():
    print(f"\n[{key}]", *rows, sep="\n")
```
