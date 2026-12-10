# Design: ADR-0007, BR-BIL-002, BR-BIL-008, UC-002, UC-004, AC-SCENARIO-PROVIDER-RECONCILIATION
# Scripts provider 503 unavailability on ATT-O-1001-1 (drop-put), verifies 202 processing +
# 409 earlier-attempt-awaiting-reply on concurrent attempt, and verifies billing-scheduler
# reconciles 404 -> re-issued PUT under same ATT-O-1001-1 ID to a single authorization!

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

POST {{ordering}}/ordering/products
Authorization: Bearer {{merch_tok}}
Idempotency-Key: CAT-1
Content-Type: application/json
{"code": "OIL-OLIV-1L", "name": "Olive oil", "selling_method": "unit", "price_cents": 890}
HTTP 201

POST {{ordering}}/ordering/orders
Authorization: Bearer {{cust_tok}}
Idempotency-Key: ORD-1
Content-Type: application/json
{
  "delivery_date": "2026-03-04",
  "delivery_address": {"recipient_name": "Ada", "street_and_number": "12 High St", "city": "London", "postcode": "SW1A 1AA"},
  "lines": [{"product_code": "OIL-OLIV-1L", "requested_quantity": {"pieces": 2}}]
}
HTTP 201
[Captures]
order_number: jsonpath "$.order_number"

GET {{ops}}/settled
[Options]
retry: 40
retry-interval: 250ms
HTTP 200
[Asserts]
jsonpath "$.settled" == true

# Script ATT-O-1001-1: first PUT returns 503 (drop-put -> provider never stored it);
# scheduler inquires GET -> 404 -> re-issues PUT under same ATT-O-1001-1 -> accepted!
PUT {{provider_sim}}/scripts/instructions/ATT-{{order_number}}-1
Content-Type: application/json
{"outcomes": [{"action": "drop-put", "http_status": 503}, {"action": "accepted"}]}
HTTP 200

POST {{billing}}/billing/payments/{{order_number}}/attempts
Authorization: Bearer {{cust_tok}}
Idempotency-Key: PAY-1
Content-Type: application/json
{"payment_method": "pm-1"}
HTTP 202
[Asserts]
jsonpath "$.attempt_status" == "processing"

# Wait for billing-scheduler to reconcile ATT-O-1001-1 via GET 404 -> PUT re-issue -> authorized
GET {{ops}}/settled
[Options]
retry: 40
retry-interval: 250ms
HTTP 200
[Asserts]
jsonpath "$.settled" == true

# Replaying PAY-1 now returns the settled authorized attempt (201)
POST {{billing}}/billing/payments/{{order_number}}/attempts
Authorization: Bearer {{cust_tok}}
Idempotency-Key: PAY-1
Content-Type: application/json
{"payment_method": "pm-1"}
HTTP 201
[Asserts]
jsonpath "$.attempt_status" == "authorized"
jsonpath "$.authorized_cents" == 2270

# Order is confirmed and provider recorded strictly ONE authorization instruction (ATT-O-1001-1)
GET {{ordering}}/ordering/orders/{{order_number}}
Authorization: Bearer {{cust_tok}}
HTTP 200
[Asserts]
jsonpath "$.stage" == "confirmed"
jsonpath "$.payment.status" == "authorized"

GET {{provider_sim}}/instructed
HTTP 200
[Asserts]
jsonpath "$.instructions" count == 1
jsonpath "$.instructions[0].identifier" == "ATT-O-1001-1"
jsonpath "$.instructions[0].status" == "accepted"

# Part B: Pending attempt blocks concurrent second attempt (409 earlier-attempt-awaiting-reply),
# then settles cleanly once the provider completes the instruction!
POST {{ordering}}/ordering/orders
Authorization: Bearer {{cust_tok}}
Idempotency-Key: ORD-2
Content-Type: application/json
{
  "delivery_date": "2026-03-04",
  "delivery_address": {"recipient_name": "Ada", "street_and_number": "12 High St", "city": "London", "postcode": "SW1A 1AA"},
  "lines": [{"product_code": "OIL-OLIV-1L", "requested_quantity": {"pieces": 2}}]
}
HTTP 201
[Captures]
order2: jsonpath "$.order_number"

GET {{ops}}/settled
[Options]
retry: 40
retry-interval: 250ms
HTTP 200
[Asserts]
jsonpath "$.settled" == true

PUT {{provider_sim}}/scripts/instructions/ATT-{{order2}}-1
Content-Type: application/json
{"outcomes": [{"action": "pending"}]}
HTTP 200

POST {{billing}}/billing/payments/{{order2}}/attempts
Authorization: Bearer {{cust_tok}}
Idempotency-Key: PAY-2A
Content-Type: application/json
{"payment_method": "pm-slow"}
HTTP 202
[Asserts]
jsonpath "$.attempt_status" == "processing"

# Concurrent attempt with a fresh Idempotency-Key is refused 409 earlier-attempt-awaiting-reply
POST {{billing}}/billing/payments/{{order2}}/attempts
Authorization: Bearer {{cust_tok}}
Idempotency-Key: PAY-2B
Content-Type: application/json
{"payment_method": "pm-fast"}
HTTP 409
[Asserts]
jsonpath "$.refusal" == "earlier-attempt-awaiting-reply"

# Settle ATT-O-1002-1 on simulator -> billing-scheduler completes authorization
POST {{provider_sim}}/scripts/instructions/ATT-{{order2}}-1/settle
Content-Type: application/json
{"status": "accepted"}
HTTP 200

GET {{ops}}/settled
[Options]
retry: 40
retry-interval: 250ms
HTTP 200
[Asserts]
jsonpath "$.settled" == true

GET {{ordering}}/ordering/orders/{{order2}}
Authorization: Bearer {{cust_tok}}
HTTP 200
[Asserts]
jsonpath "$.stage" == "confirmed"
jsonpath "$.payment.status" == "authorized"
