#!/usr/bin/env bash
# @race: FR-GEN-009, ADR-0007, BR-BIL-003, BR-BIL-006, BR-ORD-018, BR-ORD-019, UC-004, AC-RACE-CANCEL-VS-LAPSE
set -euo pipefail

OPS="http://127.0.0.1:${OPS_PORT:-8090}"
ORD="http://127.0.0.1:${ORDERING_GATEWAY_PORT:-8081}"
BIL="http://127.0.0.1:${BILLING_GATEWAY_PORT:-8082}"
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
  docker compose unpause billing-worker >/dev/null 2>&1 || true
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
  -H "Authorization: Bearer $MERCH_TOK" -H "Idempotency-Key: R7-CAT" -H 'Content-Type: application/json' \
  -d '{"code":"OIL-OLIV-1L","name":"Olive oil","selling_method":"unit","price_cents":890}' >/dev/null

# --- Branch A: Customer cancels at 19:59:59 while billing-worker is paused; scheduler lapses at 20:00:00 -> converges ---
ORD_A="$(curl -sf -X POST "$ORD/ordering/orders" \
  -H "Authorization: Bearer $CUST_TOK" -H "Idempotency-Key: R7-ORD-A" -H 'Content-Type: application/json' \
  -d '{"delivery_date":"2026-03-04","delivery_address":{"recipient_name":"Ada","street_and_number":"12 High St","city":"London","postcode":"SW1A 1AA"},"lines":[{"product_code":"OIL-OLIV-1L","requested_quantity":{"pieces":2}}]}' \
  | jq -r '.order_number')"
wait_settled

docker compose pause billing-worker >/dev/null

curl -sf -X PUT "$OPS/clock" -H 'Content-Type: application/json' \
  -d '{"at":"2026-03-03T19:59:59Z","stopped":true}' >/dev/null

CAN_A="$(curl -s -o /dev/null -w '%{http_code}' -X PUT "$ORD/ordering/orders/$ORD_A/cancellation" \
  -H "Authorization: Bearer $CUST_TOK" -H "Idempotency-Key: R7-CAN-A")"
[ "$CAN_A" = "200" ] || { echo "expected 200 on Branch A cancel, got $CAN_A" >&2; exit 1; }

# Cross cut-off while billing-worker has NOT seen Order Cancelled -> scheduler emits billing.payment-lapsed!
curl -sf -X PUT "$OPS/clock" -H 'Content-Type: application/json' \
  -d '{"at":"2026-03-03T20:00:00Z","stopped":true}' >/dev/null

LAPSED=0
for _ in $(seq 1 40); do
  LAPSED="$(curl -sf "$OPS/events" | jq "[.messages[] | select(.subject == \"billing.payment-lapsed\" and .payload.order_number == \"$ORD_A\")] | length")"
  if [ "$LAPSED" -ge 1 ]; then
    break
  fi
  sleep 0.2
done
[ "$LAPSED" -ge 1 ] || { echo "expected billing.payment-lapsed for $ORD_A while billing-worker paused" >&2; exit 1; }

docker compose unpause billing-worker >/dev/null
wait_settled

VIEW_A="$(curl -sf "$ORD/ordering/orders/$ORD_A" -H "Authorization: Bearer $CUST_TOK")"
[ "$(echo "$VIEW_A" | jq -r '.stage')" = "cancelled" ] || { echo "Branch A expected cancelled: $VIEW_A" >&2; exit 1; }
[ "$(echo "$VIEW_A" | jq -r '.cancellation_reason')" = "customer-request" ] || { echo "Branch A expected customer-request preserved: $VIEW_A" >&2; exit 1; }
[ "$(echo "$VIEW_A" | jq -r '.payment.status')" = "closed-at-zero" ] || { echo "Branch A expected closed-at-zero: $VIEW_A" >&2; exit 1; }

# --- Branch B: Billing lapses first -> Ordering cancels -> customer cancel returns 200 idempotently ---
curl -sf -X PUT "$OPS/clock" -H 'Content-Type: application/json' \
  -d '{"at":"2026-03-02T10:15:00Z","stopped":true}' >/dev/null

ORD_B="$(curl -sf -X POST "$ORD/ordering/orders" \
  -H "Authorization: Bearer $CUST_TOK" -H "Idempotency-Key: R7-ORD-B" -H 'Content-Type: application/json' \
  -d '{"delivery_date":"2026-03-04","delivery_address":{"recipient_name":"Ada","street_and_number":"12 High St","city":"London","postcode":"SW1A 1AA"},"lines":[{"product_code":"OIL-OLIV-1L","requested_quantity":{"pieces":2}}]}' \
  | jq -r '.order_number')"
wait_settled

curl -sf -X PUT "$OPS/clock" -H 'Content-Type: application/json' \
  -d '{"at":"2026-03-03T20:00:00Z","stopped":true}' >/dev/null
wait_settled

CAN_B="$(curl -s -o /dev/null -w '%{http_code}' -X PUT "$ORD/ordering/orders/$ORD_B/cancellation" \
  -H "Authorization: Bearer $CUST_TOK" -H "Idempotency-Key: R7-CAN-B")"
[ "$CAN_B" = "200" ] || { echo "Branch B expected 200 idempotent cancel, got $CAN_B" >&2; exit 1; }

VIEW_B="$(curl -sf "$ORD/ordering/orders/$ORD_B" -H "Authorization: Bearer $CUST_TOK")"
[ "$(echo "$VIEW_B" | jq -r '.stage')" = "cancelled" ] || { echo "Branch B expected cancelled: $VIEW_B" >&2; exit 1; }
[ "$(echo "$VIEW_B" | jq -r '.payment.status')" = "closed-at-zero" ] || { echo "Branch B expected closed-at-zero: $VIEW_B" >&2; exit 1; }

# --- Branch C: Post-cut-off authorization WITHOUT cancellation counts (UC-004 1a, ADR-0007) ---
curl -sf -X PUT "$OPS/clock" -H 'Content-Type: application/json' \
  -d '{"at":"2026-03-02T10:15:00Z","stopped":true}' >/dev/null

ORD_C="$(curl -sf -X POST "$ORD/ordering/orders" \
  -H "Authorization: Bearer $CUST_TOK" -H "Idempotency-Key: R7-ORD-C" -H 'Content-Type: application/json' \
  -d '{"delivery_date":"2026-03-04","delivery_address":{"recipient_name":"Ada","street_and_number":"12 High St","city":"London","postcode":"SW1A 1AA"},"lines":[{"product_code":"OIL-OLIV-1L","requested_quantity":{"pieces":2}}]}' \
  | jq -r '.order_number')"
wait_settled

curl -sf -X PUT "$SIM/scripts/instructions/ATT-$ORD_C-1" -H 'Content-Type: application/json' \
  -d '{"outcomes":[{"action":"pending"}]}' >/dev/null

curl -sf -X PUT "$OPS/clock" -H 'Content-Type: application/json' \
  -d '{"at":"2026-03-03T19:59:59Z","stopped":true}' >/dev/null

PAY_C="$(curl -s -o /dev/null -w '%{http_code}' -X POST "$BIL/billing/payments/$ORD_C/attempts" \
  -H "Authorization: Bearer $CUST_TOK" -H "Idempotency-Key: R7-PAY-C" -H 'Content-Type: application/json' \
  -d '{"payment_method":"pm-slow"}')"
[ "$PAY_C" = "202" ] || { echo "Branch C expected 202 pending attempt, got $PAY_C" >&2; exit 1; }

# Cross cut-off with NO cancellation -> settle Accepted -> order MUST confirm, never lapse or void!
curl -sf -X PUT "$OPS/clock" -H 'Content-Type: application/json' \
  -d '{"at":"2026-03-03T20:00:00Z","stopped":true}' >/dev/null

curl -sf -X POST "$SIM/scripts/instructions/ATT-$ORD_C-1/settle" -H 'Content-Type: application/json' \
  -d '{"status":"accepted"}' >/dev/null

wait_settled

VIEW_C="$(curl -sf "$ORD/ordering/orders/$ORD_C" -H "Authorization: Bearer $CUST_TOK")"
[ "$(echo "$VIEW_C" | jq -r '.stage')" = "confirmed" ] || { echo "Branch C expected confirmed (post-cutoff auth counts!): $VIEW_C" >&2; exit 1; }
[ "$(echo "$VIEW_C" | jq -r '.payment.status')" = "authorized" ] || { echo "Branch C expected authorized: $VIEW_C" >&2; exit 1; }

echo "RACE_OK: 07-cancel-vs-lapse-and-post-cutoff-auth"
