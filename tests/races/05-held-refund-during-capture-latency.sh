#!/usr/bin/env bash
# @race: ADR-0007, FR-GEN-009, BR-BIL-007, BR-BIL-008, BIL-R003, BIL-R004, AC-RACE-HELD-REFUND-CAPTURE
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

curl -sf -X POST "$OPS/reset" >/dev/null
curl -sf -X PUT "$OPS/clock" -H 'Content-Type: application/json' \
  -d '{"at":"2026-03-02T10:15:00Z","stopped":true}' >/dev/null

MERCH_TOK="$(curl -sf -X POST "$OPS/tokens" -H 'Content-Type: application/json' \
  -d '{"sub":"M-1","role":"merchandiser"}' | jq -r '.token')"
CUST_TOK="$(curl -sf -X POST "$OPS/tokens" -H 'Content-Type: application/json' \
  -d '{"sub":"CUST-1","role":"customer","email":"ada@example.com"}' | jq -r '.token')"
PICKER_TOK="$(curl -sf -X POST "$OPS/tokens" -H 'Content-Type: application/json' \
  -d '{"sub":"P-1","role":"picker"}' | jq -r '.token')"
CARRIER_TOK="$(curl -sf -X POST "$OPS/tokens" -H 'Content-Type: application/json' \
  -d '{"sub":"C-1","role":"carrier"}' | jq -r '.token')"

curl -sf -X POST "$ORD/ordering/products" \
  -H "Authorization: Bearer $MERCH_TOK" -H "Idempotency-Key: R5-CAT" -H 'Content-Type: application/json' \
  -d '{"code":"OIL-OLIV-1L","name":"Olive oil","selling_method":"unit","price_cents":890}' >/dev/null

ORDER_NUM="$(curl -sf -X POST "$ORD/ordering/orders" \
  -H "Authorization: Bearer $CUST_TOK" -H "Idempotency-Key: R5-ORD" -H 'Content-Type: application/json' \
  -d '{"delivery_date":"2026-03-04","delivery_address":{"recipient_name":"Ada","street_and_number":"12 High St","city":"London","postcode":"SW1A 1AA"},"lines":[{"product_code":"OIL-OLIV-1L","requested_quantity":{"pieces":2}}]}' \
  | jq -r '.order_number')"

wait_settled

curl -sf -X POST "$BIL/billing/payments/$ORDER_NUM/attempts" \
  -H "Authorization: Bearer $CUST_TOK" -H "Idempotency-Key: R5-PAY" -H 'Content-Type: application/json' \
  -d '{"payment_method":"pm-ok"}' >/dev/null

wait_settled

# Keep CAP-O-1001 pending while parcel is picked, dispatched, and lost -> Refund Granted held during capturing!
curl -sf -X PUT "$SIM/scripts/instructions/CAP-$ORDER_NUM" -H 'Content-Type: application/json' \
  -d '{"outcomes":[{"action":"pending"}]}' >/dev/null

curl -sf -X PUT "$OPS/clock" -H 'Content-Type: application/json' \
  -d '{"at":"2026-03-04T07:40:00Z","stopped":true}' >/dev/null

curl -sf -X PUT "$SHP/shipping/shipments/$ORDER_NUM/picking-result" \
  -H "Authorization: Bearer $PICKER_TOK" -H "Idempotency-Key: R5-PICK" -H 'Content-Type: application/json' \
  -d '{"lines":[{"product_code":"OIL-OLIV-1L","picked_quantity":{"pieces":2}}]}' >/dev/null

wait_settled "?allow_unsettled=true"

curl -sf -X PUT "$OPS/clock" -H 'Content-Type: application/json' \
  -d '{"at":"2026-03-04T08:30:00Z","stopped":true}' >/dev/null

curl -sf -X PUT "$SHP/shipping/shipments/$ORDER_NUM/dispatch" \
  -H "Authorization: Bearer $CARRIER_TOK" -H 'Content-Type: application/json' \
  -d '{"tracking_number":"TRACK-R5","handed_over_at":"2026-03-04T08:30:00Z"}' >/dev/null

wait_settled "?allow_unsettled=true"

curl -sf -X PUT "$SHP/shipping/shipments/$ORDER_NUM/delivery-outcome" \
  -H "Authorization: Bearer $CARRIER_TOK" -H 'Content-Type: application/json' \
  -d '{"outcome":"failed","failure_reason":"parcel-lost"}' >/dev/null

wait_settled "?allow_unsettled=true"

# Verify Billing is still capturing with 1 held refund before CAP settles
STAGE_MID="$(docker compose exec -T postgres psql -U shop -d shop -tAc "SELECT stage FROM billing.payments WHERE order_number = '$ORDER_NUM'")"
[ "$STAGE_MID" = "capturing" ] || { echo "expected capturing stage while CAP pending, got '$STAGE_MID'" >&2; exit 1; }

HELD_CNT="$(docker compose exec -T postgres psql -U shop -d shop -tAc "SELECT COUNT(*) FROM billing.refunds WHERE order_number = '$ORDER_NUM' AND state = 'held'")"
[ "$HELD_CNT" = "1" ] || { echo "expected 1 held refund while capturing, got '$HELD_CNT'" >&2; exit 1; }

# Settle CAP-O-1001 as accepted -> billing-scheduler captures 2270 AND automatically pays out held REF-1!
curl -sf -X POST "$SIM/scripts/instructions/CAP-$ORDER_NUM/settle" -H 'Content-Type: application/json' \
  -d '{"status":"accepted"}' >/dev/null

wait_settled

VIEW="$(curl -sf "$ORD/ordering/orders/$ORDER_NUM" -H "Authorization: Bearer $CUST_TOK")"
[ "$(echo "$VIEW" | jq -r '.payment.captured_cents')" = "2270" ] || { echo "expected captured_cents=2270: $VIEW" >&2; exit 1; }
[ "$(echo "$VIEW" | jq -r '.payment.refunded_cents')" = "2270" ] || { echo "expected refunded_cents=2270: $VIEW" >&2; exit 1; }
[ "$(echo "$VIEW" | jq -r '.refunds[0].stage')" = "paid" ] || { echo "expected refund paid: $VIEW" >&2; exit 1; }

echo "RACE_OK: 05-held-refund-during-capture-latency"
