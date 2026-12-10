# Design: UC-001, UC-002, UC-005, UC-006, UC-007, UC-008, UC-009, UC-010, UC-011, BR-ORD-012, BR-ORD-015, BR-ORD-016, BR-BIL-004, BR-BIL-007, BR-NTF-003, AC-SCENARIO-WORKED-EXAMPLE
# Full worked-example journey: catalogue -> place -> declined attempt -> authorized attempt ->
# cut-off -> picking -> capture/release -> dispatch -> delivery -> line refund -> Mailpit check.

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

POST {{ops}}/tokens
Content-Type: application/json
{"sub": "C-1", "role": "carrier"}
HTTP 200
[Captures]
carrier_tok: jsonpath "$.token"

# 3. Seed worked-example catalogue (UC-011)
POST {{ordering}}/ordering/products
Authorization: Bearer {{merch_tok}}
Idempotency-Key: CAT-1
Content-Type: application/json
{"code": "PEAR-CONF", "name": "Conference pears", "selling_method": "weighed", "price_cents": 201}
HTTP 201

POST {{ordering}}/ordering/products
Authorization: Bearer {{merch_tok}}
Idempotency-Key: CAT-2
Content-Type: application/json
{"code": "APPL-GALA", "name": "Gala apples", "selling_method": "weighed", "price_cents": 201}
HTTP 201

POST {{ordering}}/ordering/products
Authorization: Bearer {{merch_tok}}
Idempotency-Key: CAT-3
Content-Type: application/json
{"code": "OIL-OLIV-1L", "name": "Olive oil, 1 litre", "selling_method": "unit", "price_cents": 890}
HTTP 201

# 4. Place worked-example order (UC-001)
POST {{ordering}}/ordering/orders
Authorization: Bearer {{cust_tok}}
Idempotency-Key: REQ-100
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
    {"product_code": "PEAR-CONF", "requested_quantity": {"grams": 500}},
    {"product_code": "APPL-GALA", "requested_quantity": {"grams": 500}},
    {"product_code": "OIL-OLIV-1L", "requested_quantity": {"pieces": 2}}
  ]
}
HTTP 201
[Captures]
order_number: jsonpath "$.order_number"
[Asserts]
jsonpath "$.order_number" == "O-1001"
jsonpath "$.delivery_fee_cents" == 490
jsonpath "$.estimated_total_cents" == 2471
jsonpath "$.maximum_total_cents" == 2491
jsonpath "$.order_cut_off" == "2026-03-03T20:00:00Z"

# Wait for Order Placed propagation to Billing & Notifications
GET {{ops}}/settled
[Options]
retry: 40
retry-interval: 250ms
HTTP 200
[Asserts]
jsonpath "$.settled" == true

# 5. Script first payment method to decline, second to accept (UC-002)
PUT {{provider_sim}}/scripts/methods/pm-decline
Content-Type: application/json
{"outcomes": [{"action": "declined", "decline_reason": "insufficient funds"}]}
HTTP 200

PUT {{ops}}/clock
Content-Type: application/json
{"at": "2026-03-02T10:16:00Z", "stopped": true}
HTTP 200

POST {{billing}}/billing/payments/{{order_number}}/attempts
Authorization: Bearer {{cust_tok}}
Idempotency-Key: PAY-1
Content-Type: application/json
{"payment_method": "pm-decline"}
HTTP 201
[Asserts]
jsonpath "$.attempt_status" == "declined"
jsonpath "$.decline_reason" == "insufficient funds"

PUT {{ops}}/clock
Content-Type: application/json
{"at": "2026-03-02T10:17:00Z", "stopped": true}
HTTP 200

POST {{billing}}/billing/payments/{{order_number}}/attempts
Authorization: Bearer {{cust_tok}}
Idempotency-Key: PAY-2
Content-Type: application/json
{"payment_method": "pm-ok"}
HTTP 201
[Asserts]
jsonpath "$.attempt_status" == "authorized"
jsonpath "$.authorized_cents" == 2491

GET {{ops}}/settled
[Options]
retry: 40
retry-interval: 250ms
HTTP 200
[Asserts]
jsonpath "$.settled" == true

# 6. Picking list before cut-off is empty (BR-SHP-002)
GET {{shipping}}/shipping/picking-list
Authorization: Bearer {{picker_tok}}
HTTP 200
[Asserts]
jsonpath "$.shipments" count == 0

# Advance past cut-off to 2026-03-04T07:40:00Z -> picking list shows O-1001 (UC-005)
PUT {{ops}}/clock
Content-Type: application/json
{"at": "2026-03-04T07:40:00Z", "stopped": true}
HTTP 200

GET {{shipping}}/shipping/picking-list
Authorization: Bearer {{picker_tok}}
HTTP 200
[Asserts]
jsonpath "$.shipments" count == 1
jsonpath "$.shipments[0].order_number" == "O-1001"
jsonpath "$.shipments[0].lines[0].upper_weight_limit_grams" == 550

# 7. Record worked-example picking result (UC-006): 540g, 0g, 2pcs -> 23.79 captured, 1.12 released
PUT {{shipping}}/shipping/shipments/{{order_number}}/picking-result
Authorization: Bearer {{picker_tok}}
Idempotency-Key: PICK-1
Content-Type: application/json
{
  "lines": [
    {"product_code": "PEAR-CONF", "picked_quantity": {"grams": 540}},
    {"product_code": "APPL-GALA", "picked_quantity": {"grams": 0}},
    {"product_code": "OIL-OLIV-1L", "picked_quantity": {"pieces": 2}}
  ]
}
HTTP 200
[Asserts]
jsonpath "$.shipment_stage" == "picked"

GET {{ops}}/settled
[Options]
retry: 40
retry-interval: 250ms
HTTP 200
[Asserts]
jsonpath "$.settled" == true

# 8. Dispatch shipment (UC-007)
PUT {{ops}}/clock
Content-Type: application/json
{"at": "2026-03-04T08:30:00Z", "stopped": true}
HTTP 200

PUT {{shipping}}/shipping/shipments/{{order_number}}/dispatch
Authorization: Bearer {{carrier_tok}}
Content-Type: application/json
{"tracking_number": "TRACK-22", "handed_over_at": "2026-03-04T08:30:00Z"}
HTTP 200
[Asserts]
jsonpath "$.tracking_number" == "TRACK-22"

GET {{ops}}/settled
[Options]
retry: 40
retry-interval: 250ms
HTTP 200
[Asserts]
jsonpath "$.settled" == true

# 9. Report delivery (UC-008)
PUT {{ops}}/clock
Content-Type: application/json
{"at": "2026-03-04T11:20:00Z", "stopped": true}
HTTP 200

PUT {{shipping}}/shipping/shipments/{{order_number}}/delivery-outcome
Authorization: Bearer {{carrier_tok}}
Content-Type: application/json
{"outcome": "delivered", "delivered_at": "2026-03-04T11:20:00Z"}
HTTP 200
[Asserts]
jsonpath "$.shipment_stage" == "delivered"

GET {{ops}}/settled
[Options]
retry: 40
retry-interval: 250ms
HTTP 200
[Asserts]
jsonpath "$.settled" == true

# 10. Request line refund on PEAR-CONF (UC-009) -> 109 cents paid
PUT {{ops}}/clock
Content-Type: application/json
{"at": "2026-03-05T09:00:00Z", "stopped": true}
HTTP 200

POST {{ordering}}/ordering/orders/{{order_number}}/line-refunds
Authorization: Bearer {{cust_tok}}
Idempotency-Key: LREF-1
Content-Type: application/json
{"product_code": "PEAR-CONF", "reason": "poor-quality"}
HTTP 201
[Asserts]
jsonpath "$.reference" == "REF-1"
jsonpath "$.amount_cents" == 109

GET {{ops}}/settled
[Options]
retry: 40
retry-interval: 250ms
HTTP 200
[Asserts]
jsonpath "$.settled" == true

# 11. Verify consolidated tracking view (UC-010)
GET {{ordering}}/ordering/orders/{{order_number}}
Authorization: Bearer {{cust_tok}}
HTTP 200
[Asserts]
jsonpath "$.stage" == "delivered"
jsonpath "$.can_be_cancelled" == false
jsonpath "$.totals.delivery_fee_cents" == 490
jsonpath "$.totals.estimated_total_cents" == 2471
jsonpath "$.totals.maximum_total_cents" == 2491
jsonpath "$.totals.final_total_cents" == 2379
jsonpath "$.payment.status" == "captured"
jsonpath "$.payment.latest_decline_reason" == "insufficient funds"
jsonpath "$.payment.authorized_cents" == 2491
jsonpath "$.payment.captured_cents" == 2379
jsonpath "$.payment.released_cents" == 112
jsonpath "$.payment.refunded_cents" == 109
jsonpath "$.shipment.tracking_number" == "TRACK-22"
jsonpath "$.shipment.outcome" == "delivered"
jsonpath "$.refunds[0].reference" == "REF-1"
jsonpath "$.refunds[0].stage" == "paid"

# 12. Verify Mailpit received all 7 customer notifications (awaiting, declined, confirmed, finalized, dispatched, delivered, refunded)
GET {{mailpit}}/api/v1/messages
HTTP 200
[Asserts]
jsonpath "$.total" == 7
