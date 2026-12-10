#!/usr/bin/env bash
# @race: FR-GEN-008, ADR-0006, BR-NTF-001, NTF-R001, NTF-R002, AC-RACE-NOTIFICATIONS-ORDERING-DLQ
set -euo pipefail

OPS="http://127.0.0.1:${OPS_PORT:-8090}"
ORD="http://127.0.0.1:${ORDERING_GATEWAY_PORT:-8081}"
MAILPIT="http://127.0.0.1:${MAILPIT_UI_PORT:-8025}"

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

curl -sf -X POST "$OPS/reset" >/dev/null
curl -sf -X PUT "$OPS/clock" -H 'Content-Type: application/json' \
  -d '{"at":"2026-03-02T10:15:00Z","stopped":true}' >/dev/null

MERCH_TOK="$(curl -sf -X POST "$OPS/tokens" -H 'Content-Type: application/json' \
  -d '{"sub":"M-1","role":"merchandiser"}' | jq -r '.token')"
CUST_TOK="$(curl -sf -X POST "$OPS/tokens" -H 'Content-Type: application/json' \
  -d '{"sub":"CUST-1","role":"customer","email":"ada@example.com"}' | jq -r '.token')"

curl -sf -X POST "$ORD/ordering/products" \
  -H "Authorization: Bearer $MERCH_TOK" -H "Idempotency-Key: R6-CAT" -H 'Content-Type: application/json' \
  -d '{"code":"OIL-OLIV-1L","name":"Olive oil","selling_method":"unit","price_cents":890}' >/dev/null

# 1. Out-of-order: deliver billing.payment-declined for O-1001 BEFORE Order Placed exists!
curl -sf -X POST "$OPS/events" -H 'Content-Type: application/json' \
  -d '{
    "subject": "billing.payment-declined",
    "msg_id": "r6-ooo-decl-1",
    "payload": {
      "event_id": "evt-r6-decl-1",
      "event_type": "payment-declined",
      "order_number": "O-1001",
      "occurred_at": "2026-03-02T10:16:00Z",
      "data": {"decline_reason": "insufficient funds"}
    }
  }' >/dev/null

wait_settled

# Zero emails sent while recipient is Unknown (BR-NTF-001)
MAIL_COUNT="$(curl -sf "$MAILPIT/api/v1/messages" | jq -r '.total')"
[ "$MAIL_COUNT" = "0" ] || { echo "expected 0 emails while recipient Unknown, got $MAIL_COUNT" >&2; exit 1; }

# 2. Place O-1001 -> Order Placed arrives -> Notifications flushes awaiting payment + payment declined (2 emails)
ORDER_NUM="$(curl -sf -X POST "$ORD/ordering/orders" \
  -H "Authorization: Bearer $CUST_TOK" -H "Idempotency-Key: R6-ORD-1" -H 'Content-Type: application/json' \
  -d '{"delivery_date":"2026-03-04","delivery_address":{"recipient_name":"Ada","street_and_number":"12 High St","city":"London","postcode":"SW1A 1AA"},"lines":[{"product_code":"OIL-OLIV-1L","requested_quantity":{"pieces":2}}]}' \
  | jq -r '.order_number')"
[ "$ORDER_NUM" = "O-1001" ] || { echo "expected O-1001, got $ORDER_NUM" >&2; exit 1; }

wait_settled

MAIL_COUNT="$(curl -sf "$MAILPIT/api/v1/messages" | jq -r '.total')"
[ "$MAIL_COUNT" = "2" ] || { echo "expected 2 emails after out-of-order flush, got $MAIL_COUNT" >&2; exit 1; }

# 3. Duplicate delivery of evt-r6-decl-1 (fresh Nats-Msg-Id) produces ZERO duplicate emails (FR-GEN-008)
curl -sf -X POST "$OPS/events" -H 'Content-Type: application/json' \
  -d '{
    "subject": "billing.payment-declined",
    "msg_id": "r6-ooo-decl-dup",
    "payload": {
      "event_id": "evt-r6-decl-1",
      "event_type": "payment-declined",
      "order_number": "O-1001",
      "occurred_at": "2026-03-02T10:16:00Z",
      "data": {"decline_reason": "insufficient funds"}
    }
  }' >/dev/null

wait_settled

MAIL_COUNT="$(curl -sf "$MAILPIT/api/v1/messages" | jq -r '.total')"
[ "$MAIL_COUNT" = "2" ] || { echo "expected still 2 emails after duplicate delivery, got $MAIL_COUNT" >&2; exit 1; }

# 4. Malformed poison message moves cleanly to SHOP_REJECTED without blocking healthy traffic (ADR-0006)
curl -sf -X POST "$OPS/events" -H 'Content-Type: application/json' \
  -d '{
    "subject": "billing.payment-declined",
    "msg_id": "r6-poison-1",
    "raw_payload": "{not-json"
  }' >/dev/null

wait_settled

REJ_MATCHES="$(curl -sf "$OPS/events?stream=rejected" | jq '[.messages[] | select(.subject == "rejected.notifications-worker.billing.payment-declined")] | length')"
[ "$REJ_MATCHES" -ge 1 ] || { echo "expected poison message in SHOP_REJECTED stream" >&2; exit 1; }

# Confirm Notifications remains healthy after poison message by placing O-1002 -> 3rd email arrives!
curl -sf -X POST "$ORD/ordering/orders" \
  -H "Authorization: Bearer $CUST_TOK" -H "Idempotency-Key: R6-ORD-2" -H 'Content-Type: application/json' \
  -d '{"delivery_date":"2026-03-04","delivery_address":{"recipient_name":"Ada","street_and_number":"12 High St","city":"London","postcode":"SW1A 1AA"},"lines":[{"product_code":"OIL-OLIV-1L","requested_quantity":{"pieces":2}}]}' >/dev/null

wait_settled

MAIL_COUNT="$(curl -sf "$MAILPIT/api/v1/messages" | jq -r '.total')"
[ "$MAIL_COUNT" = "3" ] || { echo "expected 3 emails after healthy order post-poison, got $MAIL_COUNT" >&2; exit 1; }

echo "RACE_OK: 06-notifications-out-of-order-duplicate-and-dead-letter"
