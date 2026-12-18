# A list's selection keyed by the app's type

Done: 2026-12-18

Goal: for 0.2, a list's selection holds the app's own ids, as SwiftUI's `List(selection:)` takes a `Binding<Set<ID>>` or `Binding<ID?>` of any `Hashable` id, and an app reacts to every change of it in one place, as `onChange(of: selection)`. Today `Selection` holds `u64` keys, an app hashes its ids into them and finds the selected item by `sel.cursor().filter(|k| sel.contains(*k))` and a scan; it fills a detail view on a press, which a move by the keys lacks.

## Decisions

- `Selection<K = usize>` over `K: Hash + Eq + Clone` (`'static` for a list that keeps its own); the index is the default key, so a list with no `key` is a `Selection<usize>` of its row indices. `List::key(&dyn Fn(usize) -> K)` turns a `List<usize>` into a `List<K>`, before `selection`.
- Readers by reference, as `HashSet`'s: `contains(&K)`, `keys()`, `cursor()` (the row the keys move from), and `selected()`, the one selected key while exactly one is, the single selection's value.
- `select(key)` and `toggle(key)` by key alone for the app; the row's index stays a hint the list keeps for itself.
- `changed` means the selection is not the one the list showed last: its input this pass, or the app or another list since its last build, so a selection set by the app is heard where a click's is. A revision taken from a process-wide counter at each change of the keys or the cursor tells it in O(1); equal revisions are equal selections, a clone too, so a selection swapped in is no stand-in's miss. Nothing is reported for a press that changes nothing (the selected row clicked again) nor on the first build.
- The styles stay object-safe: a `ListConfiguration` sees rows as ids and selected flags, never `K`; `Row<K>` is the app's, with its key.
- `pressed`, `activated` and `delete` stay as they are; the list's menu code untouched.

## Tasks

- [x] 1. `Selection<K>`, `List<K>`, `ListBehavior<K>`, `Row<K>`, `changed` by revision; unit and harness tests of the readers and of `changed` for each way.
- [x] 2. Every user: 7guis' CRUD, the gallery (its sidebar, the list blocks and a new List selection block), messenger, custom-look, the tests' apps.
- [x] 3. `make prepare`, `make check`, `make test`.

## Result

A list's selection holds the app's ids and reads the selected one directly; `changed` is heard the same for a click, Shift and Cmd, the keys, Cmd-A, Escape, Delete and the app's own changes, in the harness and in the gallery's new List selection block. CRUD fills its fields from `changed` alone. Not run: a real window, the screen reader with keyed rows (the adapter is untouched), `docs/api.md`'s pictures.
