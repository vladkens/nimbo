# Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo
# /// script
# requires-python = ">=3.11"
# ///
"""plurals: each language's plural rules from CLDR (https://cldr.unicode.org), into
src/locale/plural.rs and the FORMS of scripts/i18n.py; `make plurals` runs it.

A count is a whole number: of a rule's operands, n and i are the count, v, w, f, t, c and e are 0
(https://unicode.org/reports/tr35/tr35-numbers.html#Operands), so the relations on those are
decided here and the rest is Rust on `n`. A language's forms are the categories counts under 1000
take, in CLDR's order: a category only larger counts take (French's `many`, for millions) shows
its `other`, as gettext's formulas had it.
"""

import json
import re
import subprocess
import urllib.request
from collections import Counter
from pathlib import Path

VERSION = "49.0.0"
URL = "https://raw.githubusercontent.com/unicode-org/cldr-json/{}/cldr-json/cldr-core/supplemental/plurals.json"
ROOT = Path(__file__).parent.parent
ORDER = ["zero", "one", "two", "few", "many", "other"]
RELATION = re.compile(r"([niwvftce])\s*(?:%\s*(\d+))?\s*(!?=)\s*([\d.,\s]+)")
# A form fewer counts under 1000 take may leave out placeholders: English's one, "One file".
OFTEN = 5

HEAD = f"""\
// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo
// Made by scripts/plurals.py from CLDR {VERSION.split(".")[0]}'s plural rules, Unicode License v3:
// https://www.unicode.org/license.txt

//! Each language's plural rules, by CLDR's for whole numbers: which of a string's forms a count
//! takes.

/// A CLDR plural category.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Category {{
  Zero,
  One,
  Two,
  Few,
  Many,
  Other,
}}

/// A language's plural rules: the categories of its forms in their order, those counts under 1000
/// take, and the category of a count.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Rules {{
  pub forms: &'static [Category],
  pub category: fn(u64) -> Category,
}}

impl Rules {{
  /// `lang`'s (`ru`, `pt-PT`, `zh-Hans`), by its tag as CLDR writes it or a shorter one; one form
  /// in a language CLDR has no rules for.
  pub fn of(lang: &str) -> Self {{
    let mut tag = lang;
    loop {{
      if let Some(r) = rules(tag) {{
        return r;
      }}

      let Some((shorter, _)) = tag.rsplit_once('-') else {{ break }};
      tag = shorter;
    }}

    Self {{ forms: &[Category::Other], category: |_| Category::Other }}
  }}

  /// The form `n` takes: its category's, else `Other`'s (French's `many`, for millions).
  pub fn form(self, n: u64) -> usize {{
    let at = |c| self.forms.iter().position(|&f| f == c);
    at((self.category)(n)).or_else(|| at(Category::Other)).unwrap_or(0)
  }}
}}

fn rules(tag: &str) -> Option<Rules> {{
  use Category::*;
  let (forms, category): (&[Category], fn(u64) -> Category) = match tag {{
"""

TAIL = """\
    _ => return None,
  };

  Some(Rules { forms, category })
}
"""


def parse(rule: str) -> list[list[tuple]]:
    """A rule as its `or` of `and`s of relations: (operand, modulo, equal, [(low, high)])."""
    out = []
    for part in rule.split(" or ") if rule else []:
        ands = []
        for text in part.split(" and "):
            m = RELATION.fullmatch(text.strip())
            if not m:
                raise ValueError(f"can't read {text!r}")

            op, mod, eq, ranges = m.groups()
            ranges = [tuple(map(int, (r.strip().split("..") * 2)[:2])) for r in ranges.split(",")]
            ands.append((op, int(mod) if mod else None, eq == "=", ranges))

        out.append(ands)

    return out


def holds(rel: tuple, n: int) -> bool:
    op, mod, eq, ranges = rel
    x = n if op in "ni" else 0
    x = x % mod if mod else x
    return any(a <= x <= b for a, b in ranges) == eq


def rust(rule: list[list[tuple]]) -> str | bool:
    """A rule as Rust on `n`, or its value when that is the same for every count."""
    ors = []
    for ands in rule:
        consts = [holds(r, 0) for r in ands if r[0] not in "ni"]
        if not all(consts):
            continue

        code = []
        for _, mod, eq, ranges in (r for r in ands if r[0] in "ni"):
            x = f"n % {mod}" if mod else "n"
            if len(ranges) == 1 and ranges[0][0] == ranges[0][1]:
                code.append(f"{x} {'==' if eq else '!='} {ranges[0][0]}")
                continue

            joined = []
            for a, b in sorted(ranges):
                if joined and a <= joined[-1][1] + 1:
                    joined[-1] = (joined[-1][0], max(b, joined[-1][1]))
                else:
                    joined.append((a, b))

            pats = " | ".join(str(a) if a == b else f"{a}..={b}" for a, b in joined)
            code.append(f"{'' if eq else '!'}matches!({x}, {pats})")

        if not code:
            return True

        ors.append(" && ".join(code))

    return " || ".join(ors) if ors else False


def category(rules: dict[str, list], n: int) -> str:
    hit = lambda c: any(all(holds(r, n) for r in ands) for ands in rules[c])
    return next((c for c in ORDER[:-1] if hit(c)), "other")


def arm(rules: dict[str, list], forms: list[str]) -> str:
    """A language's match arm: its forms, then its categories tried in CLDR's order."""
    ifs = []
    for cat in ORDER[:-1]:
        cond = rust(rules[cat])
        if cond is True:
            ifs.append(f"{{ {cat.title()} }}")
            break

        if cond:
            ifs.append(f"if {cond} {{ {cat.title()} }}")
    else:
        ifs.append("{ Other }")

    code = " else ".join(ifs) if len(ifs) > 1 else ifs[0].strip("{ }")
    return f"(&[{', '.join(f.title() for f in forms)}], |{'n' if ifs[1:] else '_'}| {code})"


def main():
    with urllib.request.urlopen(URL.format(VERSION)) as rep:
        data = json.load(rep)["supplemental"]["plurals-type-cardinal"]

    arms, forms = {}, {}
    for loc, rs in data.items():
        rs = {k.split("-")[-1]: v.split("@")[0].strip() for k, v in rs.items()}
        rules = {c: parse(rs.get(c, "")) for c in ORDER[:-1]}
        counts = Counter(category(rules, n) for n in range(1000))
        langs = [c for c in ORDER if c in counts]
        tag = loc.replace("_", "-")
        arms.setdefault(arm(rules, langs), []).append(tag)
        forms.setdefault(" ".join(c + "?" * (counts[c] < OFTEN) for c in langs), []).append(tag)

    out = []
    for code, tags in sorted(arms.items(), key=lambda x: x[1][0]):
        out.append(f"    {' | '.join(map(json.dumps, tags))} => {code},\n")

    rs = ROOT / "src/locale/plural.rs"
    rs.write_text(HEAD + "\n".join(out) + "\n" + TAIL)
    subprocess.run(["rustfmt", "+nightly", "--edition", "2024", str(rs)], check=True)

    py = ROOT / "scripts/i18n.py"
    text = py.read_text()
    start = text.index("FORMS = {\n") + len("FORMS = {\n")
    end = text.index("\n}\n", start - 1)
    lines = []
    for key, tags in sorted(forms.items(), key=lambda x: x[1][0]):
        line = f'    "{key}": "'
        for tag in tags:
            if len(line) + len(tag) + 3 > 100:
                lines.append(line.rstrip() + ' "')
                line = '    "'

            line += tag + " "

        lines.append(line.rstrip() + '",')

    py.write_text(text[:start] + "\n".join(lines) + text[end:])
    print(f"{len(data)} languages: {len(arms)} rules, {len(forms)} sets of forms, CLDR {VERSION}")


if __name__ == "__main__":
    main()
