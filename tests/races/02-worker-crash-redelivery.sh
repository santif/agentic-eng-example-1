#!/usr/bin/env bash
# @race: FR-GEN-008, FR-GEN-009, ADR-0006, SHP-R001, AC-RACE-WORKER-CRASH-REDELIVERY
set -euo pipefail

OPS="http://127.0.0.1:${OPS_PORT:-8090}"
ORD="http://127.0.0.1:${ORDERING_GATEWAY_PORT:-8081}"
BIL="http://127.0.0.1:${BILLING_GATEWAY_PORT:-8082}"
SHP="http://127.0.0.1:${SHIPPING_GATEWAY_PORT:-8083}"

wait_settled() {
  for _ in $(seq 1 120); do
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
  docker compose unpause postgres shipping-worker >/dev/null 2>&1 || true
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

BEFORE_DELIVERED="$(curl -sf "$OPS/consumers/shipping-worker" | jq -r '.delivered_consumer_seq')"

# 1. Pause shipping-worker so ordering.order-confirmed queues on JetStream first
docker compose pause shipping-worker >/dev/null

curl -sf -X POST "$BIL/billing/payments/$ORDER_NUM/attempts" \
  -H "Authorization: Bearer $CUST_TOK" -H "Idempotency-Key: R2-PAY" -H 'Content-Type: application/json' \
  -d '{"payment_method":"pm-ok"}' >/dev/null

# Wait for ordering.order-confirmed to reach shipping-worker (either already delivered unacked on open pull, or queued pending)
ACK_PEND=0
PEND=0
for _ in $(seq 1 60); do
  CONS="$(curl -sf "$OPS/consumers/shipping-worker")"
  ACK_PEND="$(echo "$CONS" | jq -r '.num_ack_pending')"
  PEND="$(echo "$CONS" | jq -r '.num_pending')"
  if [ "$ACK_PEND" = "1" ] || [ "$PEND" -ge 1 ]; then
    break
  fi
  sleep 0.2
done

# If the pull request wasn't open yet (message is pending rather than delivered unacked),
# pause Postgres and unpause shipping-worker so it pulls the message and blocks UNACKED.
PAUSED_PG=0
if [ "$ACK_PEND" != "1" ]; then
  [ "$PEND" -ge 1 ] || { echo "expected message delivered or pending for shipping-worker, got: $(curl -s "$OPS/consumers/shipping-worker")" >&2; exit 1; }
  docker compose pause postgres >/dev/null
  PAUSED_PG=1
  docker compose unpause shipping-worker >/dev/null
  for _ in $(seq 1 60); do
    ACK_PEND="$(curl -sf "$OPS/consumers/shipping-worker" | jq -r '.num_ack_pending')"
    if [ "$ACK_PEND" = "1" ]; then
      break
    fi
    sleep 0.15
  done
fi
[ "$ACK_PEND" = "1" ] || { echo "expected message delivered and unacked (num_ack_pending=1), got: $(curl -s "$OPS/consumers/shipping-worker")" >&2; exit 1; }

# 3. SIGKILL shipping-worker while it holds the delivered, unacked message in flight!
docker compose kill shipping-worker >/dev/null

POST_KILL_ACK_PEND="$(curl -sf "$OPS/consumers/shipping-worker" | jq -r '.num_ack_pending')"
[ "$POST_KILL_ACK_PEND" = "1" ] || { echo "expected num_ack_pending=1 immediately after kill, got $POST_KILL_ACK_PEND" >&2; exit 1; }

# 4. Unpause Postgres (if paused) and restart shipping-worker -> JetStream redelivers after ack_wait!
if [ "$PAUSED_PG" = "1" ]; then
  docker compose unpause postgres >/dev/null
fi
docker compose start shipping-worker >/dev/null
wait_settled

AFTER_DELIVERED="$(curl -sf "$OPS/consumers/shipping-worker" | jq -r '.delivered_consumer_seq')"
DELIVERIES=$((AFTER_DELIVERED - BEFORE_DELIVERED))
[ "$DELIVERIES" -ge 2 ] || { echo "expected >= 2 deliveries (initial unacked + redelivery), got $DELIVERIES (before=$BEFORE_DELIVERED after=$AFTER_DELIVERED)" >&2; exit 1; }

# 5. Also redeliver a duplicate copy of the exact ordering.order-confirmed event (same event_id, fresh Nats-Msg-Id)
CONFIRMED_PAYLOAD="$(curl -sf "$OPS/events" | jq -c '[.messages[] | select(.subject == "ordering.order-confirmed")][0].payload')"
curl -sf -X POST "$OPS/events" -H 'Content-Type: application/json' \
  -d "{\"subject\":\"ordering.order-confirmed\",\"msg_id\":\"dup-confirmed-1\",\"payload\":$CONFIRMED_PAYLOAD}" >/dev/null
wait_settled

# 6. Verify strictly ONE shipment exists in both Postgres and picking list (zero duplicates!)
DB_SHIPMENTS="$(docker compose exec -T postgres psql -U shop -d shop -tAc "SELECT COUNT(*) FROM shipping.shipments WHERE order_number = '$ORDER_NUM'")"
[ "$DB_SHIPMENTS" = "1" ] || { echo "expected 1 row in shipping.shipments, got $DB_SHIPMENTS" >&2; exit 1; }

curl -sf -X PUT "$OPS/clock" -H 'Content-Type: application/json' \
  -d '{"at":"2026-03-04T07:40:00Z","stopped":true}' >/dev/null

PLIST="$(curl -sf "$SHP/shipping/picking-list" -H "Authorization: Bearer $PICKER_TOK")"
MATCHES="$(echo "$PLIST" | jq "[.shipments[] | select(.order_number == \"$ORDER_NUM\")] | length")"
[ "$MATCHES" = "1" ] || { echo "expected 1 shipment for $ORDER_NUM after unacked kill + redelivery, got: $PLIST" >&2; exit 1; }

echo "RACE_OK: 02-worker-crash-redelivery"
