.PHONY: prepare check test build update clean

LINT := uv run scripts/lint.py
# nimbo's own strings, in locales.toml.
I18N := uv run scripts/i18n.py locales.toml src

prepare:
	cargo +nightly fmt
	$(LINT) fix
	cargo clippy --all-targets --fix --allow-dirty --allow-staged

check: check-targets
	cargo +nightly fmt --check
	uv run --no-project python -m doctest scripts/pace.py scripts/macos-min.py
	$(I18N) --check
	$(LINT) size --check
	uv run scripts/macos-min.py
	cargo clippy --all-targets -- -D warnings
	$(LINT)

test:
	cargo test

build:
	cargo build --release --examples

update:
	cargo upgrade --incompatible
	cargo update

clean:
	cargo clean

.PHONY: check-targets size pace api-shots i18n plurals

# The library, its examples and tests build for these too; needs `rustup target add` of each.
TARGETS := x86_64-pc-windows-msvc x86_64-unknown-linux-gnu

check-targets: # clippy of the library, examples and tests for Windows and Linux
	@for t in $(TARGETS); do cargo clippy --all-targets --target $$t -- -D warnings || exit 1; done

pace: # frame pacing in a window of this session: fps while animating, wakeups when still
	cargo build --release --example gallery
	uv run scripts/pace.py

size: # code, docs and tests per module; ARGS="--files", "--map" (each file and what it does), "--check" (a warning past 600 lines of library code added since main), "--vs main" or "--readme" (the size into readme.md, for a release; "--readme --check" fails when it's old)
	$(LINT) size $(ARGS)

api-shots: # docs/api.md and its pictures (into the assets branch's worktree), from the gallery's table
	uv run scripts/api-shots.py

i18n: # locales.toml from the code: new strings in, gone ones out, sorted, then checked
	$(I18N)

plurals: # src/locale/plural.rs and scripts/i18n.py's FORMS from CLDR's plural rules, the version in scripts/plurals.py
	uv run scripts/plurals.py
