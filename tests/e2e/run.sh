#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"

LOCK_FILE="$ROOT/tests/.shop.lock"
exec 9>"$LOCK_FILE"
flock 9

OPS_URL="http://127.0.0.1:${OPS_PORT:-8090}"
ORDERING_URL="http://127.0.0.1:${ORDERING_GATEWAY_PORT:-8081}"
BILLING_URL="http://127.0.0.1:${BILLING_GATEWAY_PORT:-8082}"
SHIPPING_URL="http://127.0.0.1:${SHIPPING_GATEWAY_PORT:-8083}"
STOREFRONT_BFF_URL="http://127.0.0.1:${STOREFRONT_BFF_PORT:-8084}"
MERCHANDISING_BFF_URL="http://127.0.0.1:${MERCHANDISING_BFF_PORT:-8085}"
PICKING_BFF_URL="http://127.0.0.1:${PICKING_BFF_PORT:-8086}"
CARRIER_BFF_URL="http://127.0.0.1:${CARRIER_BFF_PORT:-8087}"
PROVIDER_SIM_URL="http://127.0.0.1:${PAYMENT_PROVIDER_SIM_PORT:-8091}"
MAILPIT_URL="http://127.0.0.1:${MAILPIT_UI_PORT:-8025}"
HURL_IMAGE="${HURL_IMAGE:-ghcr.io/orange-opensource/hurl:latest}"

run_hurl() {
  local file="$1"
  local common_args=(
    --test
    --variable "ops=$OPS_URL"
    --variable "ordering=$ORDERING_URL"
    --variable "billing=$BILLING_URL"
    --variable "shipping=$SHIPPING_URL"
    --variable "storefront_bff=$STOREFRONT_BFF_URL"
    --variable "merchandising_bff=$MERCHANDISING_BFF_URL"
    --variable "picking_bff=$PICKING_BFF_URL"
    --variable "carrier_bff=$CARRIER_BFF_URL"
    --variable "provider_sim=$PROVIDER_SIM_URL"
    --variable "mailpit=$MAILPIT_URL"
    "$file"
  )
  if command -v hurl >/dev/null 2>&1; then
    hurl "${common_args[@]}"
  else
    docker run --rm --network host -v "$ROOT:/work" -w /work "$HURL_IMAGE" "${common_args[@]}"
  fi
}

if [ "$#" -gt 0 ]; then
  FILES=("$@")
else
  mapfile -t FILES < <(find tests/e2e -maxdepth 1 -name '*.hurl' | sort)
fi

for f in "${FILES[@]}"; do
  rel="${f#"$ROOT/"}"
  run_hurl "$rel"
  echo "E2E_OK: $rel"
done
