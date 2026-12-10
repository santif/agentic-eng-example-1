SHELL := /usr/bin/env bash
SPECCTL := cargo run --quiet --package specctl --

.PHONY: check fmt lint test okf-check profile-check contracts-check extract-check

check: fmt lint test
	$(SPECCTL) check

fmt:
	cargo fmt --all --check

lint:
	cargo clippy --workspace --all-targets -- -D warnings

test:
	cargo test --workspace

okf-check:
	$(SPECCTL) okf check

profile-check:
	$(SPECCTL) profile check

contracts-check:
	$(SPECCTL) contracts check

extract-check:
	$(SPECCTL) extract-check
