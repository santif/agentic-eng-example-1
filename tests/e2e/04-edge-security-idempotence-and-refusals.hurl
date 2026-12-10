# Design: ADR-0003, ADR-0005, BR-GEN-001, BR-GEN-002, UC-001, UC-002, UC-010, UC-012, UC-013, AC-SCENARIO-EDGE-IDEMPOTENCE
# Verifies gateway auth/role/404/405, header spoofing stripping, own-orders-only (404),
# Idempotency-Key replay vs 409 conflict, 400 request-unreadable, 415 unsupported-media-type,
# and catalogue price/offer-status updates (UC-012, UC-013).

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
cust1_tok: jsonpath "$.token"

POST {{ops}}/tokens
Content-Type: application/json
{"sub": "CUST-2", "role": "customer", "email": "grace@example.com"}
HTTP 200
[Captures]
cust2_tok: jsonpath "$.token"

# 1. Edge gateway 404, 405+Allow, 401+WWW-Authenticate, 403 wrong role
GET {{ordering}}/ordering/nonexistent
HTTP 404
[Asserts]
jsonpath "$.refusal" == "route-not-found"

DELETE {{ordering}}/ordering/orders
HTTP 405
[Asserts]
header "Allow" contains "POST"
jsonpath "$.refusal" == "method-not-allowed"

POST {{ordering}}/ordering/orders
Content-Type: application/json
{}
HTTP 401
[Asserts]
header "WWW-Authenticate" == "Bearer"
jsonpath "$.refusal" == "not-authenticated"

POST {{ordering}}/ordering/products
Authorization: Bearer {{cust1_tok}}
Idempotency-Key: FORB-1
Content-Type: application/json
{"code": "X", "name": "X", "selling_method": "unit", "price_cents": 100}
HTTP 403
[Asserts]
jsonpath "$.refusal" == "not-authorised"

# 2. Malformed JSON -> 400 request-unreadable; non-JSON -> 415 unsupported-media-type
POST {{ordering}}/ordering/products
Authorization: Bearer {{merch_tok}}
Idempotency-Key: BAD-CT
Content-Type: text/plain
```
hello
```
HTTP 415
[Asserts]
jsonpath "$.refusal" == "unsupported-media-type"

POST {{ordering}}/ordering/products
Authorization: Bearer {{merch_tok}}
Idempotency-Key: BAD-JSON
Content-Type: application/json
```
{not valid json
```
HTTP 400
[Asserts]
jsonpath "$.refusal" == "request-unreadable"

# 3. Catalogue add (UC-011), set price (UC-012), withdraw & re-offer (UC-013)
POST {{ordering}}/ordering/products
Authorization: Bearer {{merch_tok}}
Idempotency-Key: CAT-1
Content-Type: application/json
{"code": "OIL-OLIV-1L", "name": "Olive oil", "selling_method": "unit", "price_cents": 800}
HTTP 201

PUT {{ordering}}/ordering/products/OIL-OLIV-1L/price
Authorization: Bearer {{merch_tok}}
Idempotency-Key: PRC-1
Content-Type: application/json
{"price_cents": 890}
HTTP 200

PUT {{ordering}}/ordering/products/OIL-OLIV-1L/offer-status
Authorization: Bearer {{merch_tok}}
Idempotency-Key: OFF-1
Content-Type: application/json
{"offer_status": "withdrawn"}
HTTP 200

# Withdrawn product cannot be ordered
POST {{ordering}}/ordering/orders
Authorization: Bearer {{cust1_tok}}
Idempotency-Key: ORD-WDR
Content-Type: application/json
{
  "delivery_date": "2026-03-04",
  "delivery_address": {"recipient_name": "Ada", "street_and_number": "12 High St", "city": "London", "postcode": "SW1A 1AA"},
  "lines": [{"product_code": "OIL-OLIV-1L", "requested_quantity": {"pieces": 2}}]
}
HTTP 422
[Asserts]
jsonpath "$.refusal" == "order-request-invalid"
jsonpath "$.violations[0].violation" == "product-not-on-offer"

PUT {{ordering}}/ordering/products/OIL-OLIV-1L/offer-status
Authorization: Bearer {{merch_tok}}
Idempotency-Key: OFF-2
Content-Type: application/json
{"offer_status": "on-offer"}
HTTP 200

# 4. Header spoofing stripped: CUST-1 sends spoofed x-customer-id: CUST-2, order still belongs to CUST-1!
POST {{ordering}}/ordering/orders
Authorization: Bearer {{cust1_tok}}
x-customer-id: CUST-2
Idempotency-Key: IDEM-1
Content-Type: application/json
{
  "delivery_date": "2026-03-04",
  "delivery_address": {"recipient_name": "Ada", "street_and_number": "12 High St", "city": "London", "postcode": "SW1A 1AA"},
  "lines": [{"product_code": "OIL-OLIV-1L", "requested_quantity": {"pieces": 2}}]
}
HTTP 201
[Captures]
ord_num: jsonpath "$.order_number"

# Identical replay with same Idempotency-Key returns same order_number (BR-GEN-001)
POST {{ordering}}/ordering/orders
Authorization: Bearer {{cust1_tok}}
Idempotency-Key: IDEM-1
Content-Type: application/json
{
  "delivery_date": "2026-03-04",
  "delivery_address": {"recipient_name": "Ada", "street_and_number": "12 High St", "city": "London", "postcode": "SW1A 1AA"},
  "lines": [{"product_code": "OIL-OLIV-1L", "requested_quantity": {"pieces": 2}}]
}
HTTP 201
[Asserts]
jsonpath "$.order_number" == "{{ord_num}}"

# Different body with same Idempotency-Key -> 409 request-identifier-conflict (ADR-0003)
POST {{ordering}}/ordering/orders
Authorization: Bearer {{cust1_tok}}
Idempotency-Key: IDEM-1
Content-Type: application/json
{
  "delivery_date": "2026-03-05",
  "delivery_address": {"recipient_name": "Ada", "street_and_number": "12 High St", "city": "London", "postcode": "SW1A 1AA"},
  "lines": [{"product_code": "OIL-OLIV-1L", "requested_quantity": {"pieces": 2}}]
}
HTTP 409
[Asserts]
jsonpath "$.refusal" == "request-identifier-conflict"

# 5. Own-orders-only (BR-GEN-002): CUST-2 cannot view CUST-1's order (404), CUST-1 can (200)
GET {{ordering}}/ordering/orders/{{ord_num}}
Authorization: Bearer {{cust2_tok}}
HTTP 404
[Asserts]
jsonpath "$.refusal" == "order-not-found"

GET {{ordering}}/ordering/orders/{{ord_num}}
Authorization: Bearer {{cust1_tok}}
HTTP 200
[Asserts]
jsonpath "$.order_number" == "{{ord_num}}"
