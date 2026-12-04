# The examples' library changes in one PR

Done: 2026-11-29

[nimbo#123] holds the examples and the library changes they needed. The library changes go to
main in one PR first; then #123 is rebased on main and holds only the examples.

- [x] lib-dock, lib-lists, lib-fields merged ([nimbo#128], [nimbo#129], [nimbo#130])
- [x] The rest in one PR, [nimbo#131] (branch `lib-scroll`) on main: scroll anchor and content
      margins, the lazy column, styled runs, the emoji picker, the date picker, the controls'
      fixes, the tab view
- [x] #131: `make check`, `make test`, the pr-gate, CI; the title and description cover it all
- [x] #131 merged by the user
- [x] #123 rebased on main, only the examples; `make check`, `make test`, the pr-gate, CI
- [x] #123's description: the examples only

## Result

The library changes reached main in four PRs, #128–#131, the last holding everything after the
first three. #123 is the examples alone, on main. Splitting the rest by topic into a stack of
seven more PRs was dropped: each needed its own gate rounds, and one PR was what was asked for.

[nimbo#123]: https://github.com/vladkens/nimbo/pull/123
[nimbo#128]: https://github.com/vladkens/nimbo/pull/128
[nimbo#129]: https://github.com/vladkens/nimbo/pull/129
[nimbo#130]: https://github.com/vladkens/nimbo/pull/130
[nimbo#131]: https://github.com/vladkens/nimbo/pull/131
