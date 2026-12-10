SHELL := /usr/bin/env bash
SPECCTL := cargo run --quiet --package specctl --

.PHONY: check fmt lint test gleam-check okf-check profile-check contracts-check extract-check

check: fmt lint test gleam-check
	$(SPECCTL) check

fmt:
	cargo fmt --all --check

lint:
	cargo clippy --workspace --all-targets -- -D warnings

test:
	cargo test --workspace

gleam-check:
	@for dir in kit/gleam/* design; do \
	  if [ -f "$$dir/gleam.toml" ]; then \
	    echo "==> Gleam check: $$dir"; \
	    (cd "$$dir" && gleam format --check src test $$( [ -d dev ] && echo dev ) && gleam test) || exit 1; \
	  fi; \
	done

okf-check:
	$(SPECCTL) okf check

profile-check:
	$(SPECCTL) profile check

contracts-check:
	$(SPECCTL) contracts check

extract-check:
	$(SPECCTL) extract-check
