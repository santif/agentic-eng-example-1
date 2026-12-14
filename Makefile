SHELL := /usr/bin/env bash
SPECCTL := cargo run --quiet --package specctl --
PNPM := pnpm
PROD_IMAGES := migrator outbox-relay ordering-gateway billing-gateway shipping-gateway \
	storefront-bff merchandising-bff picking-bff carrier-bff \
	ordering-api ordering-worker billing-api billing-worker billing-scheduler \
	shipping-api shipping-worker notifications-worker notifications-mailer

.PHONY: check build fmt lint test web-check tui-check install-tui okf-check profile-check contracts-check trace invariants extract-check up down up-keycloak down-keycloak images test-e2e test-races test-keycloak-e2e attest-rules attest-all attest-verify

check: fmt lint test web-check tui-check
	$(SPECCTL) check

build:
	cargo build --workspace

fmt:
	cargo fmt --all --check

lint:
	cargo clippy --workspace --all-targets -- -D warnings

test:
	cargo test --workspace

web-check:
	@if [ -f kit/typescript/package.json ]; then \
	  if [ -f kit/typescript/pnpm-lock.yaml ]; then $(PNPM) --dir kit/typescript install --frozen-lockfile --prefer-offline --ignore-pnpmfile; fi; \
	  $(PNPM) --dir kit/typescript run check; \
	fi
	@if [ -f web/package.json ]; then \
	  if [ -f web/pnpm-lock.yaml ]; then $(PNPM) --dir web install --frozen-lockfile --prefer-offline --ignore-pnpmfile; fi; \
	  $(PNPM) --dir web run check; \
	fi

tui-check:
	@if [ -f tui/Cargo.toml ]; then \
	  cargo fmt --manifest-path tui/Cargo.toml --all --check && \
	  cargo clippy --manifest-path tui/Cargo.toml --workspace --all-targets -- -D warnings && \
	  cargo test --manifest-path tui/Cargo.toml --workspace; \
	fi

install-tui:
	./scripts/install-tui.sh --from-source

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

up-keycloak:
	docker compose -f compose.yaml -f compose.keycloak.yaml up -d --build --wait

down-keycloak:
	docker compose -f compose.yaml -f compose.keycloak.yaml down -v

images:
	@for target in $(PROD_IMAGES); do \
	  echo "==> Building production image: the-shop/$$target:prod"; \
	  docker build --target "$$target" -t "the-shop/$$target:prod" . || exit 1; \
	done

test-e2e:
	./tests/e2e/run.sh

test-races:
	./tests/races/run.sh

test-keycloak-e2e:
	./tests/e2e/verify-keycloak.sh

attest-rules:
	$(SPECCTL) attest run --kind rule
	$(SPECCTL) attest verify --kind rule

attest-all:
	$(SPECCTL) attest run
	$(SPECCTL) attest verify --strict-commit

attest-verify:
	$(SPECCTL) attest verify
