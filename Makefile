SHELL := /usr/bin/env bash
SPECCTL := cargo run --quiet --package specctl --
PROD_IMAGES := migrator outbox-relay ordering-gateway billing-gateway shipping-gateway \
	ordering-api ordering-worker billing-api billing-worker billing-scheduler \
	shipping-api shipping-worker notifications-worker notifications-mailer

.PHONY: check build fmt lint test gleam-check okf-check profile-check contracts-check trace invariants extract-check up down images test-e2e test-races attest-rules attest-all attest-verify

check: fmt lint test gleam-check
	$(SPECCTL) check

build:
	cargo build --workspace
	@for dir in kit/gleam/* design; do \
	  if [ -f "$$dir/gleam.toml" ]; then \
	    (cd "$$dir" && gleam build) || exit 1; \
	  fi; \
	done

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

trace:
	$(SPECCTL) trace

invariants:
	$(SPECCTL) invariants

extract-check:
	$(SPECCTL) extract-check

up:
	docker compose up -d --build --wait

down:
	docker compose down -v

images:
	@for target in $(PROD_IMAGES); do \
	  echo "==> Building production image: the-shop/$$target:prod"; \
	  docker build --target "$$target" -t "the-shop/$$target:prod" . || exit 1; \
	done

test-e2e:
	./tests/e2e/run.sh

test-races:
	./tests/races/run.sh

attest-rules:
	$(SPECCTL) attest run --kind rule
	$(SPECCTL) attest verify --kind rule

attest-all:
	$(SPECCTL) attest run
	$(SPECCTL) attest verify --strict-commit

attest-verify:
	$(SPECCTL) attest verify
