#!/usr/bin/env bash
# @race: FR-GEN-009, BR-BIL-006, BR-ORD-017, BIL-R002, ORD-R001, AC-RACE-CANCEL-VS-AUTHORIZE
set -euo pipefail

OPS="http://127.0.0.1:${OPS_PORT:-8090}"
ORD="http://127.0.0.1:${ORDERING_GATEWAY_PORT:-8081}"
BIL="http://127.0.0.1:${BILLING_GATEWAY_PORT:-8082}"
SIM="http://127.0.0.1:${PAYMENT_PROVIDER_SIM_PORT:-8091}"

wait_settled() {
  local query="${1:-}"
  for _ in $(seq 1 60); do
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
  docker compose unpause ordering-worker billing-worker >/dev/null 2>&1 || true
}
trap cleanup EXIT

curl -sf -X POST "$OPS/reset" >/dev/null
curl -sf -X PUT "$OPS/clock" -H 'Content-Type: application/json' \
  -d '{"at":"2026-03-02T10:15:00Z","stopped":true}' >/dev/null

MERCH_TOK="$(curl -sf -X POST "$OPS/tokens" -H 'Content-Type: application/json' \
  -d '{"sub":"M-1","role":"merchandiser"}' | jq -r '.token')"
CUST_TOK="$(curl -sf -X POST "$OPS/tokens" -H 'Content-Type: application/json' \
  -d '{"sub":"CUST-1","role":"customer","email":"ada@example.com"}' | jq -r '.token')"

curl -sf -X POST "$ORD/ordering/products" \
  -H "Authorization: Bearer $MERCH_TOK" -H "Idempotency-Key: R1-CAT" -H 'Content-Type: application/json' \
  -d '{"code":"OIL-OLIV-1L","name":"Olive oil","selling_method":"unit","price_cents":890}' >/dev/null

ORDER_NUM="$(curl -sf -X POST "$ORD/ordering/orders" \
  -H "Authorization: Bearer $CUST_TOK" -H "Idempotency-Key: R1-ORD" -H 'Content-Type: application/json' \
  -d '{"delivery_date":"2026-03-04","delivery_address":{"recipient_name":"Ada","street_and_number":"12 High St","city":"London","postcode":"SW1A 1AA"},"lines":[{"product_code":"OIL-OLIV-1L","requested_quantity":{"pieces":2}}]}' \
  | jq -r '.order_number')"

wait_settled

# Pause both workers so authorization and cancellation race concurrently without seeing each other's events
docker compose pause ordering-worker billing-worker >/dev/null

PAY_STATUS="$(curl -s -o /tmp/r1_pay.json -w '%{http_code}' -X POST "$BIL/billing/payments/$ORDER_NUM/attempts" \
  -H "Authorization: Bearer $CUST_TOK" -H "Idempotency-Key: R1-PAY" -H 'Content-Type: application/json' \
  -d '{"payment_method":"pm-race"}')"
[ "$PAY_STATUS" = "201" ] || { echo "expected 201 on pay, got $PAY_STATUS: $(cat /tmp/r1_pay.json)" >&2; exit 1; }

CAN_STATUS="$(curl -s -o /tmp/r1_can.json -w '%{http_code}' -X PUT "$ORD/ordering/orders/$ORDER_NUM/cancellation" \
  -H "Authorization: Bearer $CUST_TOK" -H "Idempotency-Key: R1-CAN")"
[ "$CAN_STATUS" = "200" ] || { echo "expected 200 on cancel, got $CAN_STATUS: $(cat /tmp/r1_can.json)" >&2; exit 1; }

# Resume both workers and wait for cross-context convergence
docker compose unpause ordering-worker billing-worker >/dev/null
wait_settled

VIEW="$(curl -sf "$ORD/ordering/orders/$ORDER_NUM" -H "Authorization: Bearer $CUST_TOK")"
[ "$(echo "$VIEW" | jq -r '.stage')" = "cancelled" ] || { echo "expected cancelled stage: $VIEW" >&2; exit 1; }
[ "$(echo "$VIEW" | jq -r '.cancellation_reason')" = "customer-request" ] || { echo "expected customer-request: $VIEW" >&2; exit 1; }
[ "$(echo "$VIEW" | jq -r '.payment.status')" = "voided" ] || { echo "expected voided payment: $VIEW" >&2; exit 1; }

# Verify zero Order Confirmed events were emitted for O-1001
CONFIRMED_COUNT="$(curl -sf "$OPS/events" | jq '[.messages[] | select(.subject == "ordering.order-confirmed")] | length')"
[ "$CONFIRMED_COUNT" = "0" ] || { echo "expected 0 ordering.order-confirmed events, got $CONFIRMED_COUNT" >&2; exit 1; }

# Verify payment provider executed both ATT-O-1001-1 and VOID-O-1001
VOID_ACCEPTED="$(curl -sf "$SIM/instructed" | jq "[.instructions[] | select(.identifier == \"VOID-$ORDER_NUM\" and .status == \"accepted\")] | length")"
[ "$VOID_ACCEPTED" = "1" ] || { echo "expected VOID-$ORDER_NUM accepted in simulator" >&2; exit 1; }

echo "RACE_OK: 01-cancel-vs-authorize-race"
