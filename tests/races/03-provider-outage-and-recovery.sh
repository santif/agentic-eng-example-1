#!/usr/bin/env bash
# @race: ADR-0007, BR-BIL-008, BIL-R003, AC-RACE-PROVIDER-OUTAGE
set -euo pipefail

OPS="http://127.0.0.1:${OPS_PORT:-8090}"
ORD="http://127.0.0.1:${ORDERING_GATEWAY_PORT:-8081}"
BIL="http://127.0.0.1:${BILLING_GATEWAY_PORT:-8082}"
SHP="http://127.0.0.1:${SHIPPING_GATEWAY_PORT:-8083}"
SIM="http://127.0.0.1:${PAYMENT_PROVIDER_SIM_PORT:-8091}"

wait_settled() {
  local query="${1:-}"
  for _ in $(seq 1 80); do
    local res
    res="$(curl -sf "$OPS/settled$query")"
    if [ "$(echo "$res" | jq -r '.settled')" = "true" ]; then
      return 0
    fi
    sleep 0.25
  done
  echo "ERROR: stack did not settle in time: $(curl -s "$OPS/settled$query")" >&2
  return 1
}

cleanup() {
  docker compose start payment-provider-sim >/dev/null 2>&1 || true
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
  -H "Authorization: Bearer $MERCH_TOK" -H "Idempotency-Key: R3-CAT" -H 'Content-Type: application/json' \
  -d '{"code":"OIL-OLIV-1L","name":"Olive oil","selling_method":"unit","price_cents":890}' >/dev/null

ORDER_NUM="$(curl -sf -X POST "$ORD/ordering/orders" \
  -H "Authorization: Bearer $CUST_TOK" -H "Idempotency-Key: R3-ORD" -H 'Content-Type: application/json' \
  -d '{"delivery_date":"2026-03-04","delivery_address":{"recipient_name":"Ada","street_and_number":"12 High St","city":"London","postcode":"SW1A 1AA"},"lines":[{"product_code":"OIL-OLIV-1L","requested_quantity":{"pieces":2}}]}' \
  | jq -r '.order_number')"

wait_settled

curl -sf -X POST "$BIL/billing/payments/$ORDER_NUM/attempts" \
  -H "Authorization: Bearer $CUST_TOK" -H "Idempotency-Key: R3-PAY" -H 'Content-Type: application/json' \
  -d '{"payment_method":"pm-ok"}' >/dev/null

wait_settled

# Advance past cut-off, then stop payment-provider-sim before picking triggers capture
curl -sf -X PUT "$OPS/clock" -H 'Content-Type: application/json' \
  -d '{"at":"2026-03-04T07:40:00Z","stopped":true}' >/dev/null

docker compose stop payment-provider-sim >/dev/null

curl -sf -X PUT "$SHP/shipping/shipments/$ORDER_NUM/picking-result" \
  -H "Authorization: Bearer $PICKER_TOK" -H "Idempotency-Key: R3-PICK" -H 'Content-Type: application/json' \
  -d '{"lines":[{"product_code":"OIL-OLIV-1L","picked_quantity":{"pieces":2}}]}' >/dev/null

# Wait for event pipeline to settle with billing_unsettled == 1 (capture persisted as capturing during outage)
wait_settled "?allow_unsettled=true"
UNSETTLED="$(curl -sf "$OPS/settled?allow_unsettled=true" | jq -r '.billing_unsettled')"
[ "$UNSETTLED" = "1" ] || { echo "expected billing_unsettled=1 during provider outage, got $UNSETTLED" >&2; exit 1; }

# Bring payment-provider-sim back online -> billing-scheduler reconciles 404 -> re-issues CAP-O-1001 -> captured!
docker compose start payment-provider-sim >/dev/null
wait_settled

VIEW="$(curl -sf "$ORD/ordering/orders/$ORDER_NUM" -H "Authorization: Bearer $CUST_TOK")"
[ "$(echo "$VIEW" | jq -r '.payment.status')" = "captured" ] || { echo "expected captured payment: $VIEW" >&2; exit 1; }
[ "$(echo "$VIEW" | jq -r '.payment.captured_cents')" = "2270" ] || { echo "expected captured_cents=2270: $VIEW" >&2; exit 1; }

CAP_ACCEPTED="$(curl -sf "$SIM/instructed" | jq "[.instructions[] | select(.identifier == \"CAP-$ORDER_NUM\" and .status == \"accepted\")] | length")"
[ "$CAP_ACCEPTED" = "1" ] || { echo "expected single CAP-$ORDER_NUM accepted in simulator" >&2; exit 1; }

echo "RACE_OK: 03-provider-outage-and-recovery"
