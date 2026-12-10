#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"

LOCK_FILE="$ROOT/tests/.shop.lock"
exec 9>"$LOCK_FILE"
flock 9

cleanup() {
  # Always guarantee no container is left paused or stopped after any race test
  docker compose unpause postgres ordering-worker billing-worker shipping-worker notifications-worker >/dev/null 2>&1 || true
  docker compose unpause >/dev/null 2>&1 || true
  docker compose start ordering-worker billing-worker shipping-worker notifications-worker payment-provider-sim >/dev/null 2>&1 || true
}
trap cleanup EXIT

if [ "$#" -gt 0 ]; then
  SCRIPTS=("$@")
else
  mapfile -t SCRIPTS < <(find tests/races -maxdepth 1 -name '*.sh' ! -name 'run.sh' | sort)
fi

for s in "${SCRIPTS[@]}"; do
  bash "$s"
done
