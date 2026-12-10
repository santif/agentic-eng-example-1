# syntax=docker/dockerfile:1.7

ARG RUST_IMAGE=rust:1-bookworm
ARG DISTROLESS_IMAGE=gcr.io/distroless/cc-debian12:nonroot

FROM ${RUST_IMAGE} AS base-src
WORKDIR /workspace

COPY Cargo.toml Cargo.lock ./
COPY contracts/edge.yaml ./contracts/edge.yaml
COPY kit/tools ./kit/tools
COPY kit/rust ./kit/rust
COPY services ./services

# Production builder: compiles ONLY the 14 production binaries in release mode
# WITHOUT dev-clock, ops, or payment-provider-sim.
FROM base-src AS build-prod
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/workspace/target-prod \
    CARGO_TARGET_DIR=/workspace/target-prod \
    cargo build --release --locked \
      --bin migrator \
      --bin outbox-relay \
      --bin ordering-gateway \
      --bin billing-gateway \
      --bin shipping-gateway \
      --bin ordering-api \
      --bin ordering-worker \
      --bin billing-api \
      --bin billing-worker \
      --bin billing-scheduler \
      --bin shipping-api \
      --bin shipping-worker \
      --bin notifications-worker \
      --bin notifications-mailer \
    && mkdir -p /out/prod \
    && for b in migrator outbox-relay ordering-gateway billing-gateway shipping-gateway \
                ordering-api ordering-worker billing-api billing-worker billing-scheduler \
                shipping-api shipping-worker notifications-worker notifications-mailer; do \
         cp "/workspace/target-prod/release/$b" "/out/prod/$b"; \
       done

# Development/verification builder: compiles all 16 binaries (including ops and
# payment-provider-sim) with dev-clock enabled under the fast dev-image profile.
FROM base-src AS build-dev
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/workspace/target-dev \
    CARGO_TARGET_DIR=/workspace/target-dev \
    cargo build --profile dev-image --locked \
      --features shop-runtime/dev-clock,ops/dev-clock \
      --bin migrator \
      --bin outbox-relay \
      --bin ordering-gateway \
      --bin billing-gateway \
      --bin shipping-gateway \
      --bin ordering-api \
      --bin ordering-worker \
      --bin billing-api \
      --bin billing-worker \
      --bin billing-scheduler \
      --bin shipping-api \
      --bin shipping-worker \
      --bin notifications-worker \
      --bin notifications-mailer \
      --bin payment-provider-sim \
      --bin ops \
    && mkdir -p /out/dev \
    && for b in migrator outbox-relay ordering-gateway billing-gateway shipping-gateway \
                ordering-api ordering-worker billing-api billing-worker billing-scheduler \
                shipping-api shipping-worker notifications-worker notifications-mailer \
                payment-provider-sim ops; do \
         cp "/workspace/target-dev/dev-image/$b" "/out/dev/$b"; \
       done

# Parameterized dev runtime target (used by compose.yaml so all 16 containers share one build-dev pass)
FROM ${DISTROLESS_IMAGE} AS dev-service
ARG BIN
COPY --from=build-dev /out/dev/${BIN} /usr/local/bin/service
USER nonroot:nonroot
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/service"]

# --- 14 explicit distroless production image targets ---
FROM ${DISTROLESS_IMAGE} AS migrator
COPY --from=build-prod /out/prod/migrator /usr/local/bin/service
USER nonroot:nonroot
ENTRYPOINT ["/usr/local/bin/service"]

FROM ${DISTROLESS_IMAGE} AS outbox-relay
COPY --from=build-prod /out/prod/outbox-relay /usr/local/bin/service
USER nonroot:nonroot
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/service"]

FROM ${DISTROLESS_IMAGE} AS ordering-gateway
COPY --from=build-prod /out/prod/ordering-gateway /usr/local/bin/service
USER nonroot:nonroot
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/service"]

FROM ${DISTROLESS_IMAGE} AS billing-gateway
COPY --from=build-prod /out/prod/billing-gateway /usr/local/bin/service
USER nonroot:nonroot
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/service"]

FROM ${DISTROLESS_IMAGE} AS shipping-gateway
COPY --from=build-prod /out/prod/shipping-gateway /usr/local/bin/service
USER nonroot:nonroot
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/service"]

FROM ${DISTROLESS_IMAGE} AS ordering-api
COPY --from=build-prod /out/prod/ordering-api /usr/local/bin/service
USER nonroot:nonroot
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/service"]

FROM ${DISTROLESS_IMAGE} AS ordering-worker
COPY --from=build-prod /out/prod/ordering-worker /usr/local/bin/service
USER nonroot:nonroot
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/service"]

FROM ${DISTROLESS_IMAGE} AS billing-api
COPY --from=build-prod /out/prod/billing-api /usr/local/bin/service
USER nonroot:nonroot
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/service"]

FROM ${DISTROLESS_IMAGE} AS billing-worker
COPY --from=build-prod /out/prod/billing-worker /usr/local/bin/service
USER nonroot:nonroot
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/service"]

FROM ${DISTROLESS_IMAGE} AS billing-scheduler
COPY --from=build-prod /out/prod/billing-scheduler /usr/local/bin/service
USER nonroot:nonroot
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/service"]

FROM ${DISTROLESS_IMAGE} AS shipping-api
COPY --from=build-prod /out/prod/shipping-api /usr/local/bin/service
USER nonroot:nonroot
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/service"]

FROM ${DISTROLESS_IMAGE} AS shipping-worker
COPY --from=build-prod /out/prod/shipping-worker /usr/local/bin/service
USER nonroot:nonroot
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/service"]

FROM ${DISTROLESS_IMAGE} AS notifications-worker
COPY --from=build-prod /out/prod/notifications-worker /usr/local/bin/service
USER nonroot:nonroot
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/service"]

FROM ${DISTROLESS_IMAGE} AS notifications-mailer
COPY --from=build-prod /out/prod/notifications-mailer /usr/local/bin/service
USER nonroot:nonroot
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/service"]
