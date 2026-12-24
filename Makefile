# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

.PHONY: build check precommit documents policy portable test tooling census clippy wasm book-source book bench

build:
	cargo build --release --locked --workspace

bench:
	@test -n "$(CRATE)" || { echo 'Set CRATE to the package to benchmark.' >&2; exit 1; }
	cargo bench --locked --package "$(CRATE)" --bench "$(CRATE)-baseline"

check: documents portable
precommit: documents policy census
portable: policy census clippy wasm
test: tooling

documents:
	python3 -B tools/check.py --staged

tooling:
	python3 -B -m unittest discover -s tools

policy: tooling book-source
	python3 -B tools/check.py

book-source:
	python3 -B tools/book.py

book: book-source
	mdbook build

ifneq ($(wildcard crates/*/Cargo.toml),)
policy: format-and-sources

.PHONY: format-and-sources
format-and-sources:
	cargo fmt --all --check
	cargo deny --locked check bans sources

census:
	cargo raf-census self-test
	@set -eu; tmp=$$(mktemp -d); trap 'rm -rf "$$tmp"' EXIT; \
	cargo raf-census lint-capture --trust-lints --out "$$tmp/lint.ttl"; \
	cargo raf-census check --require-module-paths-in-package --lint-evidence "$$tmp/lint.ttl"

clippy:
	cargo clippy --locked --workspace --all-targets -- -D warnings

wasm:
	RUSTFLAGS='-D warnings' cargo check --locked --workspace --lib --release --target wasm32-unknown-unknown
	RUSTFLAGS='-D warnings' python3 -B tools/portable.py

test:
	RUSTFLAGS='-D warnings' cargo test --locked --workspace --release
else
census clippy wasm test: policy
	@echo "$@ — no Rust packages declared. Repository checks only."
endif
