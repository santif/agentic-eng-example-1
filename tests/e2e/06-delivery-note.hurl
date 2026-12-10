# Design: UC-001, UC-002, UC-005, UC-010, UC-011, SHP-R001, BR-ORD-027, BR-GEN-001, AC-SCENARIO-DELIVERY-NOTE
# Verifies optional delivery_note end to end:
# - omitted vs explicit null idempotence replay (201) and conflict with non-null note (409)
# - BR-ORD-027 refusals (empty, leading/trailing U+0020, C0/DEL/C1 controls, 201 code points / 200 graphemes)
# - BR-ORD-027 accepted boundaries (normal text, leading/trailing U+00A0 NBSP without trim, 200 code points / 199 graphemes)
# - persistence across Ordering and Shipping PostgreSQL migrations & CHECK constraints
# - Order Confirmed propagation (with and without note) + Notifications backwards compatibility (0 rejected.* DLQ)
# - UC-010 order tracking and UC-005 picking list display

# 1. Clean reset and freeze clock at 2026-03-02T10:15:00Z
POST {{ops}}/reset
HTTP 200
[Asserts]
jsonpath "$.reset" == true

PUT {{ops}}/clock
Content-Type: application/json
{"at": "2026-03-02T10:15:00Z", "stopped": true}
HTTP 200

# 2. Mint actor JWT tokens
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

# 3. Seed one unit product meeting the 15.00 minimum at 2 pieces (UC-011)
POST {{ordering}}/ordering/products
Authorization: Bearer {{merch_tok}}
Idempotency-Key: CAT-DN-1
Content-Type: application/json
{"code": "OIL-OLIV-1L", "name": "Olive oil, 1 litre", "selling_method": "unit", "price_cents": 890}
HTTP 201

# 4. Order WITHOUT delivery_note (O-1001)
POST {{ordering}}/ordering/orders
Authorization: Bearer {{cust_tok}}
Idempotency-Key: REQ-DN-ABSENT
Content-Type: application/json
{
  "delivery_date": "2026-03-04",
  "delivery_address": {
    "recipient_name": "Ada Lovelace",
    "street_and_number": "12 High St",
    "city": "London",
    "postcode": "SW1A 1AA"
  },
  "lines": [
    {"product_code": "OIL-OLIV-1L", "requested_quantity": {"pieces": 2}}
  ]
}
HTTP 201
[Captures]
order_absent: jsonpath "$.order_number"
[Asserts]
jsonpath "$.order_number" == "O-1001"
jsonpath "$.delivery_note" not exists

# 5. Replay SAME Idempotency-Key with explicit `"delivery_note": null` -> 201 idempotent replay (NOT 409!)
POST {{ordering}}/ordering/orders
Authorization: Bearer {{cust_tok}}
Idempotency-Key: REQ-DN-ABSENT
Content-Type: application/json
{
  "delivery_date": "2026-03-04",
  "delivery_address": {
    "recipient_name": "Ada Lovelace",
    "street_and_number": "12 High St",
    "city": "London",
    "postcode": "SW1A 1AA"
  },
  "delivery_note": null,
  "lines": [
    {"product_code": "OIL-OLIV-1L", "requested_quantity": {"pieces": 2}}
  ]
}
HTTP 201
[Asserts]
jsonpath "$.order_number" == "{{order_absent}}"
jsonpath "$.delivery_note" not exists

# 6. Replay SAME Idempotency-Key with a non-null delivery_note -> 409 request-identifier-conflict
POST {{ordering}}/ordering/orders
Authorization: Bearer {{cust_tok}}
Idempotency-Key: REQ-DN-ABSENT
Content-Type: application/json
{
  "delivery_date": "2026-03-04",
  "delivery_address": {
    "recipient_name": "Ada Lovelace",
    "street_and_number": "12 High St",
    "city": "London",
    "postcode": "SW1A 1AA"
  },
  "delivery_note": "Leave by the back gate",
  "lines": [
    {"product_code": "OIL-OLIV-1L", "requested_quantity": {"pieces": 2}}
  ]
}
HTTP 409
[Asserts]
jsonpath "$.refusal" == "request-identifier-conflict"

# 7. BR-ORD-027 refusals -> 422 order-request-invalid with delivery-note-invalid
# 7a. Empty string (0 code points)
POST {{ordering}}/ordering/orders
Authorization: Bearer {{cust_tok}}
Idempotency-Key: REQ-DN-BAD-EMPTY
Content-Type: application/json
{
  "delivery_date": "2026-03-04",
  "delivery_address": {
    "recipient_name": "Ada Lovelace",
    "street_and_number": "12 High St",
    "city": "London",
    "postcode": "SW1A 1AA"
  },
  "delivery_note": "",
  "lines": [
    {"product_code": "OIL-OLIV-1L", "requested_quantity": {"pieces": 2}}
  ]
}
HTTP 422
[Asserts]
jsonpath "$.refusal" == "order-request-invalid"
jsonpath "$.violations[0].violation" == "delivery-note-invalid"
jsonpath "$.violations[0].field" == "delivery_note"

# 7b. Leading U+0020 space
POST {{ordering}}/ordering/orders
Authorization: Bearer {{cust_tok}}
Idempotency-Key: REQ-DN-BAD-LEAD
Content-Type: application/json
{
  "delivery_date": "2026-03-04",
  "delivery_address": {
    "recipient_name": "Ada Lovelace",
    "street_and_number": "12 High St",
    "city": "London",
    "postcode": "SW1A 1AA"
  },
  "delivery_note": " Leave by the back gate",
  "lines": [
    {"product_code": "OIL-OLIV-1L", "requested_quantity": {"pieces": 2}}
  ]
}
HTTP 422
[Asserts]
jsonpath "$.refusal" == "order-request-invalid"
jsonpath "$.violations[0].violation" == "delivery-note-invalid"
jsonpath "$.violations[0].field" == "delivery_note"

# 7c. Trailing U+0020 space
POST {{ordering}}/ordering/orders
Authorization: Bearer {{cust_tok}}
Idempotency-Key: REQ-DN-BAD-TRAIL
Content-Type: application/json
{
  "delivery_date": "2026-03-04",
  "delivery_address": {
    "recipient_name": "Ada Lovelace",
    "street_and_number": "12 High St",
    "city": "London",
    "postcode": "SW1A 1AA"
  },
  "delivery_note": "Leave by the back gate ",
  "lines": [
    {"product_code": "OIL-OLIV-1L", "requested_quantity": {"pieces": 2}}
  ]
}
HTTP 422
[Asserts]
jsonpath "$.refusal" == "order-request-invalid"
jsonpath "$.violations[0].violation" == "delivery-note-invalid"
jsonpath "$.violations[0].field" == "delivery_note"

# 7d. C0 control character (LF U+000A)
POST {{ordering}}/ordering/orders
Authorization: Bearer {{cust_tok}}
Idempotency-Key: REQ-DN-BAD-C0
Content-Type: application/json
{
  "delivery_date": "2026-03-04",
  "delivery_address": {
    "recipient_name": "Ada Lovelace",
    "street_and_number": "12 High St",
    "city": "London",
    "postcode": "SW1A 1AA"
  },
  "delivery_note": "Line 1\nLine 2",
  "lines": [
    {"product_code": "OIL-OLIV-1L", "requested_quantity": {"pieces": 2}}
  ]
}
HTTP 422
[Asserts]
jsonpath "$.refusal" == "order-request-invalid"
jsonpath "$.violations[0].violation" == "delivery-note-invalid"

# 7e. DEL control character (U+007F)
POST {{ordering}}/ordering/orders
Authorization: Bearer {{cust_tok}}
Idempotency-Key: REQ-DN-BAD-DEL
Content-Type: application/json
{
  "delivery_date": "2026-03-04",
  "delivery_address": {
    "recipient_name": "Ada Lovelace",
    "street_and_number": "12 High St",
    "city": "London",
    "postcode": "SW1A 1AA"
  },
  "delivery_note": "Ring\u007Fbell",
  "lines": [
    {"product_code": "OIL-OLIV-1L", "requested_quantity": {"pieces": 2}}
  ]
}
HTTP 422
[Asserts]
jsonpath "$.refusal" == "order-request-invalid"
jsonpath "$.violations[0].violation" == "delivery-note-invalid"

# 7f. C1 control character (NEL U+0085)
POST {{ordering}}/ordering/orders
Authorization: Bearer {{cust_tok}}
Idempotency-Key: REQ-DN-BAD-C1
Content-Type: application/json
{
  "delivery_date": "2026-03-04",
  "delivery_address": {
    "recipient_name": "Ada Lovelace",
    "street_and_number": "12 High St",
    "city": "London",
    "postcode": "SW1A 1AA"
  },
  "delivery_note": "Ring\u0085bell",
  "lines": [
    {"product_code": "OIL-OLIV-1L", "requested_quantity": {"pieces": 2}}
  ]
}
HTTP 422
[Asserts]
jsonpath "$.refusal" == "order-request-invalid"
jsonpath "$.violations[0].violation" == "delivery-note-invalid"

# 7g. 201 Unicode code points / 200 graphemes (199 'a' + 'e' + U+0301) -> refused
POST {{ordering}}/ordering/orders
Authorization: Bearer {{cust_tok}}
Idempotency-Key: REQ-DN-BAD-201
Content-Type: application/json
{
  "delivery_date": "2026-03-04",
  "delivery_address": {
    "recipient_name": "Ada Lovelace",
    "street_and_number": "12 High St",
    "city": "London",
    "postcode": "SW1A 1AA"
  },
  "delivery_note": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\u0065\u0301",
  "lines": [
    {"product_code": "OIL-OLIV-1L", "requested_quantity": {"pieces": 2}}
  ]
}
HTTP 422
[Asserts]
jsonpath "$.refusal" == "order-request-invalid"
jsonpath "$.violations[0].violation" == "delivery-note-invalid"

# 8. Order WITH normal delivery_note (O-1002)
POST {{ordering}}/ordering/orders
Authorization: Bearer {{cust_tok}}
Idempotency-Key: REQ-DN-NORMAL
Content-Type: application/json
{
  "delivery_date": "2026-03-04",
  "delivery_address": {
    "recipient_name": "Ada Lovelace",
    "street_and_number": "12 High St",
    "city": "London",
    "postcode": "SW1A 1AA"
  },
  "delivery_note": "Leave by the back gate",
  "lines": [
    {"product_code": "OIL-OLIV-1L", "requested_quantity": {"pieces": 2}}
  ]
}
HTTP 201
[Captures]
order_with_note: jsonpath "$.order_number"
[Asserts]
jsonpath "$.order_number" == "O-1002"
jsonpath "$.delivery_note" == "Leave by the back gate"

# 9. Order WITH leading and trailing U+00A0 NBSP (O-1003) -> allowed across Rust + PostgreSQL CHECK
POST {{ordering}}/ordering/orders
Authorization: Bearer {{cust_tok}}
Idempotency-Key: REQ-DN-NBSP
Content-Type: application/json
{
  "delivery_date": "2026-03-04",
  "delivery_address": {
    "recipient_name": "Ada Lovelace",
    "street_and_number": "12 High St",
    "city": "London",
    "postcode": "SW1A 1AA"
  },
  "delivery_note": "\u00A0Ring bell\u00A0",
  "lines": [
    {"product_code": "OIL-OLIV-1L", "requested_quantity": {"pieces": 2}}
  ]
}
HTTP 201
[Captures]
order_nbsp: jsonpath "$.order_number"
[Asserts]
jsonpath "$.order_number" == "O-1003"
jsonpath "$.delivery_note" == "\u{00A0}Ring bell\u{00A0}"

# 10. Order WITH exactly 200 Unicode code points / 199 graphemes (O-1004) -> allowed across Rust + PostgreSQL CHECK
POST {{ordering}}/ordering/orders
Authorization: Bearer {{cust_tok}}
Idempotency-Key: REQ-DN-200
Content-Type: application/json
{
  "delivery_date": "2026-03-04",
  "delivery_address": {
    "recipient_name": "Ada Lovelace",
    "street_and_number": "12 High St",
    "city": "London",
    "postcode": "SW1A 1AA"
  },
  "delivery_note": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\u0065\u0301",
  "lines": [
    {"product_code": "OIL-OLIV-1L", "requested_quantity": {"pieces": 2}}
  ]
}
HTTP 201
[Captures]
order_200: jsonpath "$.order_number"
[Asserts]
jsonpath "$.order_number" == "O-1004"
jsonpath "$.delivery_note" exists

# 11. UC-010 Track orders: note omitted on O-1001, present on O-1002 and O-1003
GET {{ordering}}/ordering/orders/{{order_absent}}
Authorization: Bearer {{cust_tok}}
HTTP 200
[Asserts]
jsonpath "$.delivery_note" not exists

GET {{ordering}}/ordering/orders/{{order_with_note}}
Authorization: Bearer {{cust_tok}}
HTTP 200
[Asserts]
jsonpath "$.delivery_note" == "Leave by the back gate"

GET {{ordering}}/ordering/orders/{{order_nbsp}}
Authorization: Bearer {{cust_tok}}
HTTP 200
[Asserts]
jsonpath "$.delivery_note" == "\u{00A0}Ring bell\u{00A0}"

# Wait for Order Placed propagation to Billing & Notifications
GET {{ops}}/settled
[Options]
retry: 40
retry-interval: 250ms
HTTP 200
[Asserts]
jsonpath "$.settled" == true

# 12. Pay all four orders so Order Confirmed reaches Shipping (with and without note) & Notifications
PUT {{ops}}/clock
Content-Type: application/json
{"at": "2026-03-02T10:17:00Z", "stopped": true}
HTTP 200

POST {{billing}}/billing/payments/{{order_absent}}/attempts
Authorization: Bearer {{cust_tok}}
Idempotency-Key: PAY-DN-1
Content-Type: application/json
{"payment_method": "pm-ok"}
HTTP 201
[Asserts]
jsonpath "$.attempt_status" == "authorized"

POST {{billing}}/billing/payments/{{order_with_note}}/attempts
Authorization: Bearer {{cust_tok}}
Idempotency-Key: PAY-DN-2
Content-Type: application/json
{"payment_method": "pm-ok"}
HTTP 201
[Asserts]
jsonpath "$.attempt_status" == "authorized"

POST {{billing}}/billing/payments/{{order_nbsp}}/attempts
Authorization: Bearer {{cust_tok}}
Idempotency-Key: PAY-DN-3
Content-Type: application/json
{"payment_method": "pm-ok"}
HTTP 201
[Asserts]
jsonpath "$.attempt_status" == "authorized"

POST {{billing}}/billing/payments/{{order_200}}/attempts
Authorization: Bearer {{cust_tok}}
Idempotency-Key: PAY-DN-4
Content-Type: application/json
{"payment_method": "pm-ok"}
HTTP 201
[Asserts]
jsonpath "$.attempt_status" == "authorized"

# Wait for Payment Authorized -> Order Confirmed -> SHP-R001 & NTF-R003 convergence
GET {{ops}}/settled
[Options]
retry: 40
retry-interval: 250ms
HTTP 200
[Asserts]
jsonpath "$.settled" == true

# 13. Advance clock past cut-off and inspect UC-005 picking list
PUT {{ops}}/clock
Content-Type: application/json
{"at": "2026-03-04T07:40:00Z", "stopped": true}
HTTP 200

GET {{shipping}}/shipping/picking-list
Authorization: Bearer {{picker_tok}}
HTTP 200
[Asserts]
jsonpath "$.shipments" count == 4
jsonpath "$.shipments[0].order_number" == "O-1001"
jsonpath "$.shipments[0].delivery_note" not exists
jsonpath "$.shipments[1].order_number" == "O-1002"
jsonpath "$.shipments[1].delivery_note" == "Leave by the back gate"
jsonpath "$.shipments[2].order_number" == "O-1003"
jsonpath "$.shipments[2].delivery_note" == "\u{00A0}Ring bell\u{00A0}"
jsonpath "$.shipments[3].order_number" == "O-1004"
jsonpath "$.shipments[3].delivery_note" exists

# 14. Confirm zero dead-lettered events and Notifications processed all 4 Order Confirmed events cleanly
GET {{ops}}/events?stream=rejected
HTTP 200
[Asserts]
jsonpath "$.messages" count == 0

GET {{mailpit}}/api/v1/messages
HTTP 200
[Asserts]
jsonpath "$.messages[*].Subject" contains "Order O-1001 confirmed"
jsonpath "$.messages[*].Subject" contains "Order O-1002 confirmed"
jsonpath "$.messages[*].Subject" contains "Order O-1003 confirmed"
jsonpath "$.messages[*].Subject" contains "Order O-1004 confirmed"
