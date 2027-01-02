# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
# SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

.PHONY: build examples check precommit documents policy workspace portable test tooling census census-shrink clippy clippy-all wasm book-source book bench

# Extra cargo flags for the build and test recipes, such as --timings for a report.
CARGO_TIMINGS ?=

build:
	cargo build --release --locked --workspace

bench:
	@test -n "$(CRATE)" || { echo 'Set CRATE to the package to benchmark.' >&2; exit 1; }
	cargo bench --locked --package "$(CRATE)" --bench "$(CRATE)-baseline"

check: documents portable
precommit: documents policy census
portable: policy census clippy clippy-all wasm
test: tooling

documents:
	python3 -B tools/check.py --staged

tooling:
	python3 -B -m unittest discover -s tools

policy: tooling book-source workspace

workspace:
	python3 -B tools/check.py

book-source:
	python3 -B tools/book.py

book: book-source
	mdbook build

ifneq ($(wildcard crates/*/Cargo.toml),)
policy: format-and-sources

.PHONY: format-and-sources
format-and-sources: workspace
	cargo fmt --all --check
	cargo deny --locked check bans sources

census:
	python3 -B tools/census.py

.PHONY: census-tool deps-scan deps-refresh skills census-embedded
census-tool:
	python3 -B tools/census.py --version-only

deps-scan: census-tool
	cargo-raf-census deps scan $(foreach file,$(wildcard crates/*/raf.ttl),--catalog "$(abspath $(file))")

deps-refresh:
	python3 -B tools/census.py --refresh-deps

skills: census-tool
	cargo-raf-census discovery-skills --sync

census-embedded: census-tool
	@mkdir -p .stage
	cargo-raf-census embedded report --max-memory 4294967296 --max-work 16000000000 --out .stage/embedded.nt

census-shrink:
	python3 -B tools/census.py --shrink

# The library and binary targets on their own, where a helper that only a test calls is dead.
clippy:
	CARGO_ENCODED_RUSTFLAGS= cargo clippy --workspace --lib --bins --locked $(CARGO_TIMINGS) -- \
	  -D warnings -D unused -D unreachable-pub -D clippy::allow_attributes \
	  -D clippy::used_underscore_binding -D clippy::needless_pass_by_value \
	  -D clippy::trivially_copy_pass_by_ref -D clippy::redundant_clone

clippy-all:
	cargo clippy --locked --workspace --all-targets $(CARGO_TIMINGS) -- -D warnings
	cargo clippy --locked -p thin-rust-testkit --features regex --all-targets $(CARGO_TIMINGS) -- -D warnings

examples:
	RUSTFLAGS='-D warnings' python3 -B tools/compose.py

wasm: examples
	RUSTFLAGS='-D warnings' cargo check --locked --workspace --lib --release --target wasm32-unknown-unknown $(CARGO_TIMINGS)
	RUSTFLAGS='-D warnings' python3 -B tools/portable.py
	RUSTFLAGS='-D warnings' python3 -B tools/testkit.py

test:
	RUSTFLAGS='-D warnings' cargo test --locked --workspace --release $(CARGO_TIMINGS)
	RUSTFLAGS='-D warnings --cfg thin_rust_allocation_base' cargo test --locked --release -p thin-rust-allocation $(CARGO_TIMINGS)
	RUSTFLAGS='-D warnings' cargo test --locked --release -p thin-rust-testkit --features regex $(CARGO_TIMINGS)
else
census clippy clippy-all wasm test: policy
	@echo "$@ — no Rust packages declared. Repository checks only."
endif
