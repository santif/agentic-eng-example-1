#!/usr/bin/env bash
# @race: FR-GEN-008, FR-GEN-009, ADR-0006, SHP-R001, AC-RACE-WORKER-CRASH-REDELIVERY
set -euo pipefail

OPS="http://127.0.0.1:${OPS_PORT:-8090}"
ORD="http://127.0.0.1:${ORDERING_GATEWAY_PORT:-8081}"
BIL="http://127.0.0.1:${BILLING_GATEWAY_PORT:-8082}"
SHP="http://127.0.0.1:${SHIPPING_GATEWAY_PORT:-8083}"

wait_settled() {
  for _ in $(seq 1 80); do
    local res
    res="$(curl -sf "$OPS/settled")"
    if [ "$(echo "$res" | jq -r '.settled')" = "true" ]; then
      return 0
    fi
    sleep 0.25
  done
  echo "ERROR: stack did not settle in time: $(curl -s "$OPS/settled")" >&2
  return 1
}

cleanup() {
  docker compose start shipping-worker >/dev/null 2>&1 || true
}
trap cleanup EXIT

curl -sf -X POST "$OPS/reset" >/dev/null
curl -sf -X PUT "$OPS/clock" -H 'Content-Type: application/json' \
  -d '{"at":"2026-03-02T10:15:00Z","stopped":true}' >/dev/null

MERCH_TOK="$(curl -sf -X POST "$OPS/tokens" -H 'Content-Type: application/json' \
  -d '{"sub":"M-1","role":"merchandiser"}' | jq -r '.token')"
CUST_TOK="$(curl -sf -X POST "$OPS/tokens" -H 'Content-Type: application/json' \
  -d '{"sub":"CUST-1","role":"customer","email":"ada@example.com"}' | jq -r '.token')"
PICKER_TOK="$(curl -sf -X POST "$OPS/tokens" -H 'Content-Type: application/json' \
  -d '{"sub":"P-1","role":"picker"}' | jq -r '.token')"

curl -sf -X POST "$ORD/ordering/products" \
  -H "Authorization: Bearer $MERCH_TOK" -H "Idempotency-Key: R2-CAT" -H 'Content-Type: application/json' \
  -d '{"code":"OIL-OLIV-1L","name":"Olive oil","selling_method":"unit","price_cents":890}' >/dev/null

ORDER_NUM="$(curl -sf -X POST "$ORD/ordering/orders" \
  -H "Authorization: Bearer $CUST_TOK" -H "Idempotency-Key: R2-ORD" -H 'Content-Type: application/json' \
  -d '{"delivery_date":"2026-03-04","delivery_address":{"recipient_name":"Ada","street_and_number":"12 High St","city":"London","postcode":"SW1A 1AA"},"lines":[{"product_code":"OIL-OLIV-1L","requested_quantity":{"pieces":2}}]}' \
  | jq -r '.order_number')"

wait_settled

# Kill shipping-worker hard BEFORE Order Confirmed is published
docker compose kill shipping-worker >/dev/null

# Pay order -> Billing authorizes -> Ordering emits ordering.order-confirmed while shipping-worker is dead
curl -sf -X POST "$BIL/billing/payments/$ORDER_NUM/attempts" \
  -H "Authorization: Bearer $CUST_TOK" -H "Idempotency-Key: R2-PAY" -H 'Content-Type: application/json' \
  -d '{"payment_method":"pm-ok"}' >/dev/null

# Wait briefly for ordering.order-confirmed to reach JetStream
for _ in $(seq 1 40); do
  COUNT="$(curl -sf "$OPS/events" | jq '[.messages[] | select(.subject == "ordering.order-confirmed")] | length')"
  if [ "$COUNT" -ge 1 ]; then
    break
  fi
  sleep 0.2
done

# Restart shipping-worker -> JetStream delivers durable message -> shipment created cleanly
docker compose start shipping-worker >/dev/null
wait_settled

# Advance past cut-off and verify shipment exists exactly once in picking list
curl -sf -X PUT "$OPS/clock" -H 'Content-Type: application/json' \
  -d '{"at":"2026-03-04T07:40:00Z","stopped":true}' >/dev/null

PLIST="$(curl -sf "$SHP/shipping/picking-list" -H "Authorization: Bearer $PICKER_TOK")"
MATCHES="$(echo "$PLIST" | jq "[.shipments[] | select(.order_number == \"$ORDER_NUM\")] | length")"
[ "$MATCHES" = "1" ] || { echo "expected 1 shipment for $ORDER_NUM after worker restart, got: $PLIST" >&2; exit 1; }

echo "RACE_OK: 02-worker-crash-redelivery"
