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
