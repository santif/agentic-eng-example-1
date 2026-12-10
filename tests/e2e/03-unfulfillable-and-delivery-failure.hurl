# Design: UC-006, UC-007, UC-008, UC-010, BR-SHP-007, BR-ORD-019, BR-ORD-020, BR-BIL-006, BR-BIL-007, AC-SCENARIO-UNFULFILLABLE-FAILURE
# Verifies (A) all-zero picking -> unfulfillable -> automatic cancellation + payment void,
# (B) parcel-lost delivery failure -> automatic full delivery refund paid out,
# and (C) recipient-absent delivery failure -> undelivered with zero refund.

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

POST {{ops}}/tokens
Content-Type: application/json
{"sub": "C-1", "role": "carrier"}
HTTP 200
[Captures]
carrier_tok: jsonpath "$.token"

POST {{ordering}}/ordering/products
Authorization: Bearer {{merch_tok}}
Idempotency-Key: CAT-1
Content-Type: application/json
{"code": "OIL-OLIV-1L", "name": "Olive oil, 1 litre", "selling_method": "unit", "price_cents": 890}
HTTP 201

# Place & pay 3 orders before cut-off
POST {{ordering}}/ordering/orders
Authorization: Bearer {{cust_tok}}
Idempotency-Key: ORD-UNF
Content-Type: application/json
{
  "delivery_date": "2026-03-04",
  "delivery_address": {"recipient_name": "Ada", "street_and_number": "12 High St", "city": "London", "postcode": "SW1A 1AA"},
  "lines": [{"product_code": "OIL-OLIV-1L", "requested_quantity": {"pieces": 2}}]
}
HTTP 201
[Captures]
ord_unf: jsonpath "$.order_number"

POST {{ordering}}/ordering/orders
Authorization: Bearer {{cust_tok}}
Idempotency-Key: ORD-LOST
Content-Type: application/json
{
  "delivery_date": "2026-03-04",
  "delivery_address": {"recipient_name": "Ada", "street_and_number": "12 High St", "city": "London", "postcode": "SW1A 1AA"},
  "lines": [{"product_code": "OIL-OLIV-1L", "requested_quantity": {"pieces": 2}}]
}
HTTP 201
[Captures]
ord_lost: jsonpath "$.order_number"

POST {{ordering}}/ordering/orders
Authorization: Bearer {{cust_tok}}
Idempotency-Key: ORD-ABS
Content-Type: application/json
{
  "delivery_date": "2026-03-04",
  "delivery_address": {"recipient_name": "Ada", "street_and_number": "12 High St", "city": "London", "postcode": "SW1A 1AA"},
  "lines": [{"product_code": "OIL-OLIV-1L", "requested_quantity": {"pieces": 2}}]
}
HTTP 201
[Captures]
ord_abs: jsonpath "$.order_number"

GET {{ops}}/settled
[Options]
retry: 40
retry-interval: 250ms
HTTP 200
[Asserts]
jsonpath "$.settled" == true

POST {{billing}}/billing/payments/{{ord_unf}}/attempts
Authorization: Bearer {{cust_tok}}
Idempotency-Key: PAY-UNF
Content-Type: application/json
{"payment_method": "pm-ok"}
HTTP 201

POST {{billing}}/billing/payments/{{ord_lost}}/attempts
Authorization: Bearer {{cust_tok}}
Idempotency-Key: PAY-LOST
Content-Type: application/json
{"payment_method": "pm-ok"}
HTTP 201

POST {{billing}}/billing/payments/{{ord_abs}}/attempts
Authorization: Bearer {{cust_tok}}
Idempotency-Key: PAY-ABS
Content-Type: application/json
{"payment_method": "pm-ok"}
HTTP 201

GET {{ops}}/settled
[Options]
retry: 40
retry-interval: 250ms
HTTP 200
[Asserts]
jsonpath "$.settled" == true

# Advance to picking morning
PUT {{ops}}/clock
Content-Type: application/json
{"at": "2026-03-04T07:40:00Z", "stopped": true}
HTTP 200

# (A) All-zero pick -> unfulfillable -> cancelled (shipment-unfulfillable) + payment voided
PUT {{shipping}}/shipping/shipments/{{ord_unf}}/picking-result
Authorization: Bearer {{picker_tok}}
Idempotency-Key: PK-UNF
Content-Type: application/json
{"lines": [{"product_code": "OIL-OLIV-1L", "picked_quantity": {"pieces": 0}}]}
HTTP 200
[Asserts]
jsonpath "$.shipment_stage" == "unfulfillable"

# (B & C) Normal picks for lost and absent orders
PUT {{shipping}}/shipping/shipments/{{ord_lost}}/picking-result
Authorization: Bearer {{picker_tok}}
Idempotency-Key: PK-LOST
Content-Type: application/json
{"lines": [{"product_code": "OIL-OLIV-1L", "picked_quantity": {"pieces": 2}}]}
HTTP 200

PUT {{shipping}}/shipping/shipments/{{ord_abs}}/picking-result
Authorization: Bearer {{picker_tok}}
Idempotency-Key: PK-ABS
Content-Type: application/json
{"lines": [{"product_code": "OIL-OLIV-1L", "picked_quantity": {"pieces": 2}}]}
HTTP 200

GET {{ops}}/settled
[Options]
retry: 40
retry-interval: 250ms
HTTP 200
[Asserts]
jsonpath "$.settled" == true

# Dispatch B and C
PUT {{ops}}/clock
Content-Type: application/json
{"at": "2026-03-04T08:30:00Z", "stopped": true}
HTTP 200

PUT {{shipping}}/shipping/shipments/{{ord_lost}}/dispatch
Authorization: Bearer {{carrier_tok}}
Content-Type: application/json
{"tracking_number": "TRK-LOST", "handed_over_at": "2026-03-04T08:30:00Z"}
HTTP 200

PUT {{shipping}}/shipping/shipments/{{ord_abs}}/dispatch
Authorization: Bearer {{carrier_tok}}
Content-Type: application/json
{"tracking_number": "TRK-ABS", "handed_over_at": "2026-03-04T08:30:00Z"}
HTTP 200

GET {{ops}}/settled
[Options]
retry: 40
retry-interval: 250ms
HTTP 200
[Asserts]
jsonpath "$.settled" == true

# Report delivery failures
PUT {{ops}}/clock
Content-Type: application/json
{"at": "2026-03-04T11:20:00Z", "stopped": true}
HTTP 200

PUT {{shipping}}/shipping/shipments/{{ord_lost}}/delivery-outcome
Authorization: Bearer {{carrier_tok}}
Content-Type: application/json
{"outcome": "failed", "failure_reason": "parcel-lost"}
HTTP 200
[Asserts]
jsonpath "$.shipment_stage" == "delivery-failed"

PUT {{shipping}}/shipping/shipments/{{ord_abs}}/delivery-outcome
Authorization: Bearer {{carrier_tok}}
Content-Type: application/json
{"outcome": "failed", "failure_reason": "recipient-absent"}
HTTP 200
[Asserts]
jsonpath "$.shipment_stage" == "delivery-failed"

GET {{ops}}/settled
[Options]
retry: 40
retry-interval: 250ms
HTTP 200
[Asserts]
jsonpath "$.settled" == true

# Verify final tracking views for all three orders
GET {{ordering}}/ordering/orders/{{ord_unf}}
Authorization: Bearer {{cust_tok}}
HTTP 200
[Asserts]
jsonpath "$.stage" == "cancelled"
jsonpath "$.cancellation_reason" == "shipment-unfulfillable"
jsonpath "$.payment.status" == "voided"

GET {{ordering}}/ordering/orders/{{ord_lost}}
Authorization: Bearer {{cust_tok}}
HTTP 200
[Asserts]
jsonpath "$.stage" == "undelivered"
jsonpath "$.payment.captured_cents" == 2270
jsonpath "$.payment.refunded_cents" == 2270
jsonpath "$.refunds[0].cause" == "delivery-refund"
jsonpath "$.refunds[0].stage" == "paid"

GET {{ordering}}/ordering/orders/{{ord_abs}}
Authorization: Bearer {{cust_tok}}
HTTP 200
[Asserts]
jsonpath "$.stage" == "undelivered"
jsonpath "$.payment.captured_cents" == 2270
jsonpath "$.payment.refunded_cents" == 0
jsonpath "$.refunds" count == 0
