# Design: UC-003, UC-004, UC-010, BR-ORD-018, BR-ORD-019, BR-BIL-003, BR-BIL-006, BR-SHP-012, BR-NTF-002, AC-SCENARIO-CANCELLATION-LAPSE
# Verifies (A) customer cancellation of a confirmed order voids payment & cancels shipment,
# and (B) unpaid order crossing order cut-off lapses automatically via billing-scheduler.

POST {{ops}}/reset
HTTP 200

PUT {{ops}}/clock
Content-Type: application/json
{"at": "2026-03-02T10:15:00Z", "stopped": true}
HTTP 200

POST {{ops}}/tokens
Content-Type: application/json
{"sub": "M-1", "role": "merchandiser"}
HTTP 200
[Captures]
merch_tok: jsonpath "$.token"

POST {{ops}}/tokens
Content-Type: application/json
{"sub": "CUST-1", "role": "customer", "email": "ada@example.com"}
HTTP 200
[Captures]
cust_tok: jsonpath "$.token"

POST {{ops}}/tokens
Content-Type: application/json
{"sub": "P-1", "role": "picker"}
HTTP 200
[Captures]
picker_tok: jsonpath "$.token"

POST {{ordering}}/ordering/products
Authorization: Bearer {{merch_tok}}
Idempotency-Key: CAT-1
Content-Type: application/json
{"code": "OIL-OLIV-1L", "name": "Olive oil, 1 litre", "selling_method": "unit", "price_cents": 890}
HTTP 201

# --- Part A: Confirmed order cancelled before cut-off -> payment voided, shipment cancelled ---
POST {{ordering}}/ordering/orders
Authorization: Bearer {{cust_tok}}
Idempotency-Key: ORD-A
Content-Type: application/json
{
  "delivery_date": "2026-03-04",
  "delivery_address": {
    "recipient_name": "Ada Lovelace",
    "street_and_number": "12 High St",
    "city": "London",
    "postcode": "SW1A 1AA"
  },
  "lines": [{"product_code": "OIL-OLIV-1L", "requested_quantity": {"pieces": 2}}]
}
HTTP 201
[Captures]
order_a: jsonpath "$.order_number"

GET {{ops}}/settled
[Options]
retry: 40
retry-interval: 250ms
HTTP 200
[Asserts]
jsonpath "$.settled" == true

POST {{billing}}/billing/payments/{{order_a}}/attempts
Authorization: Bearer {{cust_tok}}
Idempotency-Key: PAY-A
Content-Type: application/json
{"payment_method": "pm-ok"}
HTTP 201
[Asserts]
jsonpath "$.attempt_status" == "authorized"

GET {{ops}}/settled
[Options]
retry: 40
retry-interval: 250ms
HTTP 200
[Asserts]
jsonpath "$.settled" == true

# Cancel at 19:59:00Z (1 minute before cut-off)
PUT {{ops}}/clock
Content-Type: application/json
{"at": "2026-03-03T19:59:00Z", "stopped": true}
HTTP 200

PUT {{ordering}}/ordering/orders/{{order_a}}/cancellation
Authorization: Bearer {{cust_tok}}
Idempotency-Key: CAN-A
HTTP 200
[Asserts]
jsonpath "$.order_number" == "{{order_a}}"
jsonpath "$.cancellation_reason" == "customer-request"

GET {{ops}}/settled
[Options]
retry: 40
retry-interval: 250ms
HTTP 200
[Asserts]
jsonpath "$.settled" == true

GET {{ordering}}/ordering/orders/{{order_a}}
Authorization: Bearer {{cust_tok}}
HTTP 200
[Asserts]
jsonpath "$.stage" == "cancelled"
jsonpath "$.cancellation_reason" == "customer-request"
jsonpath "$.payment.status" == "voided"
jsonpath "$.payment.released_cents" == 2270

# --- Part B: Unpaid order lapses automatically at cut-off (UC-004) ---
POST {{ordering}}/ordering/orders
Authorization: Bearer {{cust_tok}}
Idempotency-Key: ORD-B
Content-Type: application/json
{
  "delivery_date": "2026-03-04",
  "delivery_address": {
    "recipient_name": "Ada Lovelace",
    "street_and_number": "12 High St",
    "city": "London",
    "postcode": "SW1A 1AA"
  },
  "lines": [{"product_code": "OIL-OLIV-1L", "requested_quantity": {"pieces": 2}}]
}
HTTP 201
[Captures]
order_b: jsonpath "$.order_number"

GET {{ops}}/settled
[Options]
retry: 40
retry-interval: 250ms
HTTP 200
[Asserts]
jsonpath "$.settled" == true

# Advance clock to exact cut-off 2026-03-03T20:00:00Z -> billing-scheduler lapses Order B
PUT {{ops}}/clock
Content-Type: application/json
{"at": "2026-03-03T20:00:00Z", "stopped": true}
HTTP 200

GET {{ops}}/settled
[Options]
retry: 40
retry-interval: 250ms
HTTP 200
[Asserts]
jsonpath "$.settled" == true

GET {{ordering}}/ordering/orders/{{order_b}}
Authorization: Bearer {{cust_tok}}
HTTP 200
[Asserts]
jsonpath "$.stage" == "cancelled"
jsonpath "$.cancellation_reason" == "payment-lapsed"
jsonpath "$.payment.status" == "closed-at-zero"

# Neither cancelled order appears in the picking list past cut-off
GET {{shipping}}/shipping/picking-list
Authorization: Bearer {{picker_tok}}
HTTP 200
[Asserts]
jsonpath "$.shipments" count == 0

# --- Part C: BR-NTF-002 Cancelled order notice suppression verified in Mailpit ---
# Before late events: Order A got 3 letters (awaiting, confirmed, cancelled) and Order B got 2 (awaiting, cancelled) = 5 total.
GET {{mailpit}}/api/v1/messages
HTTP 200
[Asserts]
jsonpath "$.total" == 5

# Deliver late Payment Declined, Shipment Dispatched, and Shipment Delivered for cancelled Order A
POST {{ops}}/events
Content-Type: application/json
{
  "subject": "billing.payment-declined",
  "msg_id": "sup-decl-1",
  "payload": {
    "event_id": "evt-sup-decl-1",
    "event_type": "payment-declined",
    "order_number": "{{order_a}}",
    "occurred_at": "2026-03-03T19:59:30Z",
    "data": {"decline_reason": "late processor decline"}
  }
}
HTTP 202

POST {{ops}}/events
Content-Type: application/json
{
  "subject": "shipping.shipment-dispatched",
  "msg_id": "sup-disp-1",
  "payload": {
    "event_id": "evt-sup-disp-1",
    "event_type": "shipment-dispatched",
    "order_number": "{{order_a}}",
    "occurred_at": "2026-03-04T08:30:00Z",
    "data": {"carrier_id": "C-1", "tracking_number": "TRACK-SUP-1", "handed_over_at": "2026-03-04T08:30:00Z"}
  }
}
HTTP 202

POST {{ops}}/events
Content-Type: application/json
{
  "subject": "shipping.shipment-delivered",
  "msg_id": "sup-del-1",
  "payload": {
    "event_id": "evt-sup-del-1",
    "event_type": "shipment-delivered",
    "order_number": "{{order_a}}",
    "occurred_at": "2026-03-04T11:20:00Z",
    "data": {"delivered_at": "2026-03-04T11:20:00Z"}
  }
}
HTTP 202

GET {{ops}}/settled
[Options]
retry: 40
retry-interval: 250ms
HTTP 200
[Asserts]
jsonpath "$.settled" == true

# Zero rejected messages proves Notifications decoded all three events cleanly (not malformed)
GET {{ops}}/events?stream=rejected
HTTP 200
[Asserts]
jsonpath "$.messages" count == 0

# Mailpit still holds strictly the original 5 notices — all 3 suppressed notices never arrived!
GET {{mailpit}}/api/v1/messages
HTTP 200
[Asserts]
jsonpath "$.total" == 5
jsonpath "$.messages[*].Subject" not contains "Order O-1001 payment declined"
jsonpath "$.messages[*].Subject" not contains "Order O-1001 dispatched"
jsonpath "$.messages[*].Subject" not contains "Order O-1001 delivered"
