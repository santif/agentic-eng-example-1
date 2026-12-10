#!/usr/bin/env bash
# @race: ADR-0007, BR-BIL-002, BR-BIL-008, BIL-R003, BIL-R004, UC-010, AC-RACE-PROVIDER-EXPIRY-CONFLICT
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
  docker compose unpause billing-scheduler >/dev/null 2>&1 || true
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
CARRIER_TOK="$(curl -sf -X POST "$OPS/tokens" -H 'Content-Type: application/json' \
  -d '{"sub":"C-1","role":"carrier"}' | jq -r '.token')"

curl -sf -X POST "$ORD/ordering/products" \
  -H "Authorization: Bearer $MERCH_TOK" -H "Idempotency-Key: R4-CAT" -H 'Content-Type: application/json' \
  -d '{"code":"OIL-OLIV-1L","name":"Olive oil","selling_method":"unit","price_cents":890}' >/dev/null

# --- Part A: ADR-0007 404 after valid_until + clock_skew closes attempt immediately without waiting for cut-off ---
ORD_A="$(curl -sf -X POST "$ORD/ordering/orders" \
  -H "Authorization: Bearer $CUST_TOK" -H "Idempotency-Key: R4-ORD-A" -H 'Content-Type: application/json' \
  -d '{"delivery_date":"2026-03-04","delivery_address":{"recipient_name":"Ada","street_and_number":"12 High St","city":"London","postcode":"SW1A 1AA"},"lines":[{"product_code":"OIL-OLIV-1L","requested_quantity":{"pieces":2}}]}' \
  | jq -r '.order_number')"

wait_settled

# Pause scheduler briefly so it evaluates 404 after valid_until(60s) + clock_skew(10s) = +70s
docker compose pause billing-scheduler >/dev/null

curl -sf -X PUT "$SIM/scripts/instructions/ATT-$ORD_A-1" -H 'Content-Type: application/json' \
  -d '{"outcomes":[{"action":"drop-put","http_status":503}]}' >/dev/null

PAY_A1="$(curl -s -o /tmp/r4_p1.json -w '%{http_code}' -X POST "$BIL/billing/payments/$ORD_A/attempts" \
  -H "Authorization: Bearer $CUST_TOK" -H "Idempotency-Key: R4-PAY-A1" -H 'Content-Type: application/json' \
  -d '{"payment_method":"pm-flaky"}')"
[ "$PAY_A1" = "202" ] || { echo "expected 202 on drop-put, got $PAY_A1: $(cat /tmp/r4_p1.json)" >&2; exit 1; }

# Advance +70s (still >33h before cut-off 2026-03-03T20:00:00Z), unpause scheduler -> 404 closes attempt!
curl -sf -X PUT "$OPS/clock" -H 'Content-Type: application/json' \
  -d '{"at":"2026-03-02T10:16:10Z","stopped":true}' >/dev/null
docker compose unpause billing-scheduler >/dev/null

wait_settled

# Customer retries immediately with a fresh key and succeeds (201 authorized)!
PAY_A2="$(curl -s -o /tmp/r4_p2.json -w '%{http_code}' -X POST "$BIL/billing/payments/$ORD_A/attempts" \
  -H "Authorization: Bearer $CUST_TOK" -H "Idempotency-Key: R4-PAY-A2" -H 'Content-Type: application/json' \
  -d '{"payment_method":"pm-ok"}')"
[ "$PAY_A2" = "201" ] || { echo "expected 201 on immediate retry after 404 expiry, got $PAY_A2: $(cat /tmp/r4_p2.json)" >&2; exit 1; }
[ "$(jq -r '.attempt_status' /tmp/r4_p2.json)" = "authorized" ] || { echo "expected authorized: $(cat /tmp/r4_p2.json)" >&2; exit 1; }

wait_settled

# --- Part B: ADR-0007 409 conflict reconciles via GET; permanent capture decline -> capture-failed + RefundOnUncapturedPayment ---
ORD_B="$(curl -sf -X POST "$ORD/ordering/orders" \
  -H "Authorization: Bearer $CUST_TOK" -H "Idempotency-Key: R4-ORD-B" -H 'Content-Type: application/json' \
  -d '{"delivery_date":"2026-03-04","delivery_address":{"recipient_name":"Ada","street_and_number":"12 High St","city":"London","postcode":"SW1A 1AA"},"lines":[{"product_code":"OIL-OLIV-1L","requested_quantity":{"pieces":2}}]}' \
  | jq -r '.order_number')"

wait_settled

curl -sf -X PUT "$SIM/scripts/instructions/ATT-$ORD_B-1" -H 'Content-Type: application/json' \
  -d '{"outcomes":[{"action":"conflict","error":"parameter mismatch","existing_status":"accepted"}]}' >/dev/null

PAY_B="$(curl -s -o /tmp/r4_pb.json -w '%{http_code}' -X POST "$BIL/billing/payments/$ORD_B/attempts" \
  -H "Authorization: Bearer $CUST_TOK" -H "Idempotency-Key: R4-PAY-B1" -H 'Content-Type: application/json' \
  -d '{"payment_method":"pm-conflict"}')"
[ "$PAY_B" = "201" ] || { echo "expected 201 after 409->GET accepted reconciliation, got $PAY_B: $(cat /tmp/r4_pb.json)" >&2; exit 1; }
[ "$(jq -r '.attempt_status' /tmp/r4_pb.json)" = "authorized" ] || { echo "expected authorized on B: $(cat /tmp/r4_pb.json)" >&2; exit 1; }

wait_settled

# Script CAP-O-1002 to decline permanently -> capture-failed (unsettled=false), UC-010 stays authorized
curl -sf -X PUT "$SIM/scripts/instructions/CAP-$ORD_B" -H 'Content-Type: application/json' \
  -d '{"outcomes":[{"action":"declined","decline_reason":"expired auth"}]}' >/dev/null

curl -sf -X PUT "$OPS/clock" -H 'Content-Type: application/json' \
  -d '{"at":"2026-03-04T07:40:00Z","stopped":true}' >/dev/null

curl -sf -X PUT "$SHP/shipping/shipments/$ORD_B/picking-result" \
  -H "Authorization: Bearer $PICKER_TOK" -H "Idempotency-Key: R4-PICK-B" -H 'Content-Type: application/json' \
  -d '{"lines":[{"product_code":"OIL-OLIV-1L","picked_quantity":{"pieces":2}}]}' >/dev/null

wait_settled

STAGE_B="$(docker compose exec -T postgres psql -U shop -d shop -tAc "SELECT stage FROM billing.payments WHERE order_number = '$ORD_B'")"
[ "$STAGE_B" = "capture-failed" ] || { echo "expected billing stage capture-failed, got '$STAGE_B'" >&2; exit 1; }

UNSETTLED_B="$(docker compose exec -T postgres psql -U shop -d shop -tAc "SELECT unsettled FROM billing.payments WHERE order_number = '$ORD_B'")"
[ "$UNSETTLED_B" = "f" ] || { echo "expected unsettled=false for capture-failed, got '$UNSETTLED_B'" >&2; exit 1; }

VIEW_B="$(curl -sf "$ORD/ordering/orders/$ORD_B" -H "Authorization: Bearer $CUST_TOK")"
[ "$(echo "$VIEW_B" | jq -r '.payment.status')" = "authorized" ] || { echo "expected UC-010 payment.status=authorized on capture-failed: $VIEW_B" >&2; exit 1; }

# Dispatch & report parcel-lost -> RefundGranted arrives in capture-failed -> RefundOnUncapturedPayment escalation!
curl -sf -X PUT "$OPS/clock" -H 'Content-Type: application/json' \
  -d '{"at":"2026-03-04T08:30:00Z","stopped":true}' >/dev/null

curl -sf -X PUT "$SHP/shipping/shipments/$ORD_B/dispatch" \
  -H "Authorization: Bearer $CARRIER_TOK" -H 'Content-Type: application/json' \
  -d '{"tracking_number":"TRACK-R4","handed_over_at":"2026-03-04T08:30:00Z"}' >/dev/null

wait_settled

curl -sf -X PUT "$SHP/shipping/shipments/$ORD_B/delivery-outcome" \
  -H "Authorization: Bearer $CARRIER_TOK" -H 'Content-Type: application/json' \
  -d '{"outcome":"failed","failure_reason":"parcel-lost"}' >/dev/null

wait_settled

ESCS="$(docker compose exec -T postgres psql -U shop -d shop -tAc "SELECT kind FROM billing.escalations WHERE order_number = '$ORD_B' ORDER BY id")"
echo "$ESCS" | grep -qx "provider-instruction-conflict" || { echo "missing provider-instruction-conflict escalation: $ESCS" >&2; exit 1; }
echo "$ESCS" | grep -qx "provider-instruction-failed" || { echo "missing provider-instruction-failed escalation: $ESCS" >&2; exit 1; }
echo "$ESCS" | grep -qx "refund-on-uncaptured-payment" || { echo "missing refund-on-uncaptured-payment escalation: $ESCS" >&2; exit 1; }

echo "RACE_OK: 04-adr0007-404-expiry-and-conflict-capture-failed"
