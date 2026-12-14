# Design: ADR-0013, UC-014, UC-015, UC-016, UC-017, BR-GEN-002, BR-GEN-003, BR-GEN-004, BR-ORD-028, BR-ORD-029, BR-ORD-030, BR-SHP-016, BR-SHP-017, AC-SCENARIO-PAGINATED-QUERIES-AND-BFFS
# End-to-end verification of:
# - Declarative Rust BFF gateways (`merchandising-bff`, `storefront-bff`, `picking-bff`, `carrier-bff`):
#   Redis session establishment (`POST /auth/session`), Login-CSRF defense (`415` media-type, `403` Sec-Fetch-Site/Origin),
#   role isolation (`403 not-authorised`), `HttpOnly; SameSite=Lax` cookie attributes, `GET /auth/session` (no raw JWT leak),
#   Synchronizer-Token `X-CSRF-Token` enforcement (`403 csrf-rejected`), multi-upstream routing (`ordering` + `billing` on `storefront-bff`),
#   Bearer token bypass for CLI/Hurl harnesses, and deterministic Redis revocation (`DELETE /auth/session` -> `204` -> `401`).
# - Paginated read queries over PostgreSQL (`COLLATE "C"` lexicographical tie-breakers and bound cursors):
#   `UC-014` (`GET /ordering/catalogue`), `UC-015` (`GET /ordering/products`),
#   `UC-016` (`GET /ordering/orders`), and `UC-017` (`GET /shipping/shipments`).

# 1. Clean reset and freeze clock at 2026-03-02T10:15:00Z
POST {{ops}}/reset
HTTP 200
[Asserts]
jsonpath "$.reset" == true

PUT {{ops}}/clock
Content-Type: application/json
{"at": "2026-03-02T10:15:00Z", "stopped": true}
HTTP 200

# 2. Mint actor JWT tokens via ops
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
{"sub": "CUST-2", "role": "customer", "email": "bob@example.com"}
HTTP 200
[Captures]
cust2_tok: jsonpath "$.token"

POST {{ops}}/tokens
Content-Type: application/json
{"sub": "P-1", "role": "picker"}
HTTP 200
[Captures]
picker_tok: jsonpath "$.token"

POST {{ops}}/tokens
Content-Type: application/json
{"sub": "CARR-1", "role": "carrier"}
HTTP 200
[Captures]
carr1_tok: jsonpath "$.token"

POST {{ops}}/tokens
Content-Type: application/json
{"sub": "CARR-2", "role": "carrier"}
HTTP 200
[Captures]
carr2_tok: jsonpath "$.token"

# =============================================================================
# 3. Merchandising BFF: Static SPA hosting, Login-CSRF guards, session cookie, CSRF, and UC-015
# =============================================================================

# 3.0. Static SPA index and client-route fallback on merchandising-bff (`STATIC_DIR`)
GET {{merchandising_bff}}/
HTTP 200
[Asserts]
header "Content-Type" contains "text/html"
header "X-Content-Type-Options" == "nosniff"
header "Cache-Control" == "no-cache"
body contains "<title>Merchandising Catalogue — The Shop</title>"
body contains "<div id=\"root\"></div>"

GET {{merchandising_bff}}/catalogue
HTTP 200
[Asserts]
header "Content-Type" contains "text/html"
header "X-Content-Type-Options" == "nosniff"
header "Cache-Control" == "no-cache"
body contains "<title>Merchandising Catalogue — The Shop</title>"
body contains "<div id=\"root\"></div>"

GET {{merchandising_bff}}/assets/missing-bundle.js
HTTP 404
[Asserts]
jsonpath "$.refusal" == "route-not-found"

# 3a. Form-encoded POST /auth/session -> 415 unsupported-media-type
POST {{merchandising_bff}}/auth/session
Content-Type: application/x-www-form-urlencoded
`token={{merch_tok}}`
HTTP 415
[Asserts]
jsonpath "$.refusal" == "unsupported-media-type"

# 3b. Cross-site Sec-Fetch-Site on POST /auth/session -> 403 csrf-rejected
POST {{merchandising_bff}}/auth/session
Content-Type: application/json
Sec-Fetch-Site: cross-site
{"token": "{{merch_tok}}"}
HTTP 403
[Asserts]
jsonpath "$.refusal" == "csrf-rejected"

# 3c. Mismatched Origin on POST /auth/session -> 403 csrf-rejected
POST {{merchandising_bff}}/auth/session
Content-Type: application/json
Origin: http://evil.example
{"token": "{{merch_tok}}"}
HTTP 403
[Asserts]
jsonpath "$.refusal" == "csrf-rejected"

# 3d. Wrong actor role JWT on merchandising-bff -> 403 not-authorised
POST {{merchandising_bff}}/auth/session
Content-Type: application/json
Sec-Fetch-Site: same-origin
{"token": "{{cust_tok}}"}
HTTP 403
[Asserts]
jsonpath "$.refusal" == "not-authorised"

# 3e. Valid sign-in establishes HttpOnly session cookie in Redis and returns csrf_token (without raw JWT)
POST {{merchandising_bff}}/auth/session
Content-Type: application/json
Sec-Fetch-Site: same-origin
{"token": "{{merch_tok}}"}
HTTP 200
[Captures]
merch_csrf: jsonpath "$.csrf_token"
merch_sid: cookie "bff_session"
[Asserts]
cookie "bff_session" isString
cookie "bff_session" != ""
header "Set-Cookie" contains "bff_session="
header "Set-Cookie" contains "HttpOnly"
header "Set-Cookie" contains "SameSite=Lax"
jsonpath "$.authenticated" == true
jsonpath "$.sub" == "M-1"
jsonpath "$.role" == "merchandiser"
jsonpath "$.token" not exists

GET {{merchandising_bff}}/auth/session
HTTP 200
[Asserts]
jsonpath "$.authenticated" == true
jsonpath "$.sub" == "M-1"
jsonpath "$.csrf_token" == "{{merch_csrf}}"

# 3f. Cookie-authenticated mutation WITHOUT X-CSRF-Token -> 403 csrf-rejected
POST {{merchandising_bff}}/api/ordering/products
Idempotency-Key: BFF-NO-CSRF
Content-Type: application/json
{"code": "PEAR-CONF", "name": "Conference pears", "selling_method": "weighed", "price_cents": 201}
HTTP 403
[Asserts]
jsonpath "$.refusal" == "csrf-rejected"

# 3g. Seed 4 products via merchandising-bff with valid X-CSRF-Token, then withdraw BERRY-RASP
POST {{merchandising_bff}}/api/ordering/products
X-CSRF-Token: {{merch_csrf}}
Idempotency-Key: BFF-CAT-1
Content-Type: application/json
{"code": "PEAR-CONF", "name": "Conference pears", "selling_method": "weighed", "price_cents": 201}
HTTP 201

POST {{merchandising_bff}}/api/ordering/products
X-CSRF-Token: {{merch_csrf}}
Idempotency-Key: BFF-CAT-2
Content-Type: application/json
{"code": "APPL-GALA", "name": "Gala apples", "selling_method": "weighed", "price_cents": 201}
HTTP 201

POST {{merchandising_bff}}/api/ordering/products
X-CSRF-Token: {{merch_csrf}}
Idempotency-Key: BFF-CAT-3
Content-Type: application/json
{"code": "OIL-OLIV-1L", "name": "Olive oil, 1 litre", "selling_method": "unit", "price_cents": 890}
HTTP 201

POST {{merchandising_bff}}/api/ordering/products
X-CSRF-Token: {{merch_csrf}}
Idempotency-Key: BFF-CAT-4
Content-Type: application/json
{"code": "BERRY-RASP", "name": "Raspberries", "selling_method": "unit", "price_cents": 450}
HTTP 201

PUT {{merchandising_bff}}/api/ordering/products/BERRY-RASP/offer-status
X-CSRF-Token: {{merch_csrf}}
Idempotency-Key: BFF-CAT-W1
Content-Type: application/json
{"offer_status": "withdrawn"}
HTTP 200

# 3h. UC-015: Full catalogue pagination, filters, search, and 422 refusals
GET {{merchandising_bff}}/api/ordering/products?limit=2&sort=name_asc
HTTP 200
[Captures]
uc015_cur: jsonpath "$.next_cursor"
[Asserts]
jsonpath "$.products" count == 2
jsonpath "$.products[0].code" == "PEAR-CONF"
jsonpath "$.products[1].code" == "APPL-GALA"
jsonpath "$.next_cursor" isString

GET {{merchandising_bff}}/api/ordering/products?limit=2&sort=name_asc&cursor={{uc015_cur}}
HTTP 200
[Asserts]
jsonpath "$.products" count == 2
jsonpath "$.products[0].code" == "OIL-OLIV-1L"
jsonpath "$.products[1].code" == "BERRY-RASP"
jsonpath "$.products[1].offer_status" == "withdrawn"
jsonpath "$.next_cursor" == null

GET {{merchandising_bff}}/api/ordering/products?offer_status=withdrawn
HTTP 200
[Asserts]
jsonpath "$.products" count == 1
jsonpath "$.products[0].code" == "BERRY-RASP"

GET {{merchandising_bff}}/api/ordering/products?limit=0
HTTP 422
[Asserts]
jsonpath "$.refusal" == "page-limit-out-of-bounds"

GET {{merchandising_bff}}/api/ordering/products?offer_status=archived
HTTP 422
[Asserts]
jsonpath "$.refusal" == "offer-status-unknown"

GET {{merchandising_bff}}/api/ordering/products?sort=newest
HTTP 422
[Asserts]
jsonpath "$.refusal" == "sort-order-unknown"

GET {{merchandising_bff}}/api/ordering/products?q=pear%00
HTTP 400
[Asserts]
jsonpath "$.refusal" == "request-unreadable"

GET {{merchandising_bff}}/api/ordering/products?cursor=YzE7MTg0NDY3NDQwNzM3MDk1NTE2MTU6Ow
HTTP 422
[Asserts]
jsonpath "$.refusal" == "cursor-invalid"

# 3i. Deterministic server-side logout revokes Redis session immediately (replaying the captured
#     `bff_session` cookie explicitly after Max-Age=0 proves Redis DEL revocation, not just cookie-jar clearing)
DELETE {{merchandising_bff}}/auth/session
X-CSRF-Token: {{merch_csrf}}
HTTP 204

GET {{merchandising_bff}}/auth/session
Cookie: bff_session={{merch_sid}}
HTTP 401
[Asserts]
jsonpath "$.refusal" == "not-authenticated"

GET {{merchandising_bff}}/api/ordering/products
Cookie: bff_session={{merch_sid}}
HTTP 401
[Asserts]
jsonpath "$.refusal" == "not-authenticated"

# =============================================================================
# 4. Storefront BFF: Static SPA hosting, cross-role isolation, UC-014, multi-upstream (Ordering + Billing), and UC-016
# =============================================================================

# 4.0. Static SPA index and client-route fallback on storefront-bff (`STATIC_DIR`)
GET {{storefront_bff}}/
HTTP 200
[Asserts]
header "Content-Type" contains "text/html"
header "X-Content-Type-Options" == "nosniff"
header "Cache-Control" == "no-cache"
body contains "<title>The Shop — Fresh Produce &amp; Pantry</title>"
body contains "<div id=\"root\"></div>"

GET {{storefront_bff}}/orders
HTTP 200
[Asserts]
header "Content-Type" contains "text/html"
header "X-Content-Type-Options" == "nosniff"
header "Cache-Control" == "no-cache"
body contains "<title>The Shop — Fresh Produce &amp; Pantry</title>"
body contains "<div id=\"root\"></div>"

GET {{storefront_bff}}/assets/missing.js
HTTP 404
[Asserts]
jsonpath "$.refusal" == "route-not-found"

# 4.1. Cross-role isolation on storefront-bff: merchandiser JWT is refused with 403 not-authorised
POST {{storefront_bff}}/auth/session
Content-Type: application/json
Sec-Fetch-Site: same-origin
{"token": "{{merch_tok}}"}
HTTP 403
[Asserts]
jsonpath "$.refusal" == "not-authorised"

GET {{storefront_bff}}/api/ordering/catalogue
Authorization: Bearer {{merch_tok}}
HTTP 403
[Asserts]
jsonpath "$.refusal" == "not-authorised"

POST {{storefront_bff}}/auth/session
Content-Type: application/json
Sec-Fetch-Site: same-origin
{"token": "{{cust_tok}}"}
HTTP 200
[Captures]
cust_csrf: jsonpath "$.csrf_token"
cust_sid: cookie "bff_session"
[Asserts]
jsonpath "$.authenticated" == true
jsonpath "$.role" == "customer"
jsonpath "$.email" == "ada@example.com"

# 4a. UC-014: Withdrawn BERRY-RASP is strictly excluded even when search matches (BR-ORD-028)
GET {{storefront_bff}}/api/ordering/catalogue?q=rasp
HTTP 200
[Asserts]
jsonpath "$.products" count == 0
jsonpath "$.next_cursor" == null

# 4b. UC-014: price_asc breaks price tie (201) by lexicographical code ASC (APPL-GALA then PEAR-CONF)
GET {{storefront_bff}}/api/ordering/catalogue?sort=price_asc&limit=2
HTTP 200
[Captures]
uc014_cur: jsonpath "$.next_cursor"
[Asserts]
jsonpath "$.products" count == 2
jsonpath "$.products[0].code" == "APPL-GALA"
jsonpath "$.products[0].offer_status" not exists
jsonpath "$.products[1].code" == "PEAR-CONF"
jsonpath "$.next_cursor" isString

# Replaying UC-014 cursor under mismatched sort -> 422 cursor-invalid (BR-GEN-004)
GET {{storefront_bff}}/api/ordering/catalogue?sort=name_asc&limit=2&cursor={{uc014_cur}}
HTTP 422
[Asserts]
jsonpath "$.refusal" == "cursor-invalid"

GET {{storefront_bff}}/api/ordering/catalogue?sort=price_asc&limit=2&cursor={{uc014_cur}}
HTTP 200
[Asserts]
jsonpath "$.products" count == 1
jsonpath "$.products[0].code" == "OIL-OLIV-1L"
jsonpath "$.next_cursor" == null

# 4c. Place O-1001 and O-1002 for CUST-1 via storefront-bff cookie session, and O-1003 for CUST-2 via Bearer bypass
POST {{storefront_bff}}/api/ordering/orders
X-CSRF-Token: {{cust_csrf}}
Idempotency-Key: BFF-ORD-1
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
[Asserts]
jsonpath "$.order_number" == "O-1001"

POST {{storefront_bff}}/api/ordering/orders
X-CSRF-Token: {{cust_csrf}}
Idempotency-Key: BFF-ORD-2
Content-Type: application/json
{
  "delivery_date": "2026-03-05",
  "delivery_address": {
    "recipient_name": "Ada Lovelace",
    "street_and_number": "5 Fleet St",
    "city": "London",
    "postcode": "EC1A 1BB"
  },
  "lines": [
    {"product_code": "OIL-OLIV-1L", "requested_quantity": {"pieces": 2}}
  ]
}
HTTP 201
[Asserts]
jsonpath "$.order_number" == "O-1002"

POST {{storefront_bff}}/api/ordering/orders
Authorization: Bearer {{cust2_tok}}
Idempotency-Key: BFF-ORD-3
Content-Type: application/json
{
  "delivery_date": "2026-03-04",
  "delivery_address": {
    "recipient_name": "Bob Martin",
    "street_and_number": "99 Baker St",
    "city": "London",
    "postcode": "NW1 6XE"
  },
  "lines": [
    {"product_code": "OIL-OLIV-1L", "requested_quantity": {"pieces": 2}}
  ]
}
HTTP 201
[Asserts]
jsonpath "$.order_number" == "O-1003"

GET {{ops}}/settled
[Options]
retry: 40
retry-interval: 250ms
HTTP 200
[Asserts]
jsonpath "$.settled" == true

# 4d. Authorize payments via storefront-bff `/api/billing/*` upstream!
POST {{storefront_bff}}/api/billing/payments/O-1001/attempts
X-CSRF-Token: {{cust_csrf}}
Idempotency-Key: BFF-PAY-1
Content-Type: application/json
{"payment_method": "pm-ok"}
HTTP 201

POST {{storefront_bff}}/api/billing/payments/O-1002/attempts
X-CSRF-Token: {{cust_csrf}}
Idempotency-Key: BFF-PAY-2
Content-Type: application/json
{"payment_method": "pm-ok"}
HTTP 201

POST {{storefront_bff}}/api/billing/payments/O-1003/attempts
Authorization: Bearer {{cust2_tok}}
Idempotency-Key: BFF-PAY-3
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

# 4e. UC-016: Customer order list enforces own-orders-only (BR-GEN-002), deterministic tie-break, and cursor continuation
GET {{storefront_bff}}/api/ordering/orders?q=o-1003
HTTP 200
[Asserts]
jsonpath "$.orders" count == 0

GET {{storefront_bff}}/api/ordering/orders?limit=1
HTTP 200
[Captures]
uc016_cur: jsonpath "$.next_cursor"
[Asserts]
jsonpath "$.orders" count == 1
jsonpath "$.orders[0].order_number" == "O-1002"
jsonpath "$.orders[0].stage" == "confirmed"
jsonpath "$.orders[0].payment_status" == "authorized"
jsonpath "$.orders[0].cancellable" == true
jsonpath "$.orders[0].final_total_cents" not exists
jsonpath "$.next_cursor" isString

GET {{storefront_bff}}/api/ordering/orders?limit=1&cursor={{uc016_cur}}
HTTP 200
[Asserts]
jsonpath "$.orders" count == 1
jsonpath "$.orders[0].order_number" == "O-1001"
jsonpath "$.next_cursor" == null

GET {{storefront_bff}}/api/ordering/orders?stage=shipped
HTTP 422
[Asserts]
jsonpath "$.refusal" == "order-stage-unknown"

DELETE {{storefront_bff}}/auth/session
X-CSRF-Token: {{cust_csrf}}
HTTP 204

GET {{storefront_bff}}/auth/session
Cookie: bff_session={{cust_sid}}
HTTP 401
[Asserts]
jsonpath "$.refusal" == "not-authenticated"

# =============================================================================
# 5. Picking BFF: Static SPA hosting and Pick O-1001 & O-1002 (leaving O-1003 awaiting-picking)
# =============================================================================

# 5.0. Static SPA index and client-route fallback on picking-bff (`STATIC_DIR`)
GET {{picking_bff}}/
HTTP 200
[Asserts]
header "Content-Type" contains "text/html"
header "X-Content-Type-Options" == "nosniff"
header "Cache-Control" == "no-cache"
body contains "<title>Warehouse Picking — The Shop</title>"
body contains "<div id=\"root\"></div>"

GET {{picking_bff}}/picking
HTTP 200
[Asserts]
header "Content-Type" contains "text/html"
header "X-Content-Type-Options" == "nosniff"
header "Cache-Control" == "no-cache"
body contains "<title>Warehouse Picking — The Shop</title>"
body contains "<div id=\"root\"></div>"

GET {{picking_bff}}/assets/missing.js
HTTP 404
[Asserts]
jsonpath "$.refusal" == "route-not-found"

# 5a. Cross-role isolation on picking-bff: carrier JWT is refused with 403 not-authorised
POST {{picking_bff}}/auth/session
Content-Type: application/json
Sec-Fetch-Site: same-origin
{"token": "{{carr1_tok}}"}
HTTP 403
[Asserts]
jsonpath "$.refusal" == "not-authorised"

GET {{picking_bff}}/api/shipping/picking-list
Authorization: Bearer {{carr1_tok}}
HTTP 403
[Asserts]
jsonpath "$.refusal" == "not-authorised"

PUT {{ops}}/clock
Content-Type: application/json
{"at": "2026-03-04T20:05:00Z", "stopped": true}
HTTP 200

POST {{picking_bff}}/auth/session
Content-Type: application/json
Sec-Fetch-Site: same-origin
{"token": "{{picker_tok}}"}
HTTP 200
[Captures]
picker_csrf: jsonpath "$.csrf_token"
picker_sid: cookie "bff_session"

GET {{picking_bff}}/api/shipping/picking-list
HTTP 200
[Asserts]
jsonpath "$.shipments" count == 3

PUT {{picking_bff}}/api/shipping/shipments/O-1001/picking-result
X-CSRF-Token: {{picker_csrf}}
Idempotency-Key: BFF-PICK-1
Content-Type: application/json
{"lines": [{"product_code": "OIL-OLIV-1L", "picked_quantity": {"pieces": 2}}]}
HTTP 200

PUT {{picking_bff}}/api/shipping/shipments/O-1002/picking-result
X-CSRF-Token: {{picker_csrf}}
Idempotency-Key: BFF-PICK-2
Content-Type: application/json
{"lines": [{"product_code": "OIL-OLIV-1L", "picked_quantity": {"pieces": 2}}]}
HTTP 200

DELETE {{picking_bff}}/auth/session
X-CSRF-Token: {{picker_csrf}}
HTTP 204

GET {{picking_bff}}/auth/session
Cookie: bff_session={{picker_sid}}
HTTP 401
[Asserts]
jsonpath "$.refusal" == "not-authenticated"

GET {{ops}}/settled
[Options]
retry: 40
retry-interval: 250ms
HTTP 200
[Asserts]
jsonpath "$.settled" == true

# =============================================================================
# 6. Carrier BFF: Static SPA hosting, UC-017 carrier visibility, filters, search, cursor, delivery
# =============================================================================

# 6.0. Static SPA index and client-route fallback on carrier-bff (`STATIC_DIR`)
GET {{carrier_bff}}/
HTTP 200
[Asserts]
header "Content-Type" contains "text/html"
header "X-Content-Type-Options" == "nosniff"
header "Cache-Control" == "no-cache"
body contains "<title>Carrier Dispatch &amp; Delivery — The Shop</title>"
body contains "<div id=\"root\"></div>"

GET {{carrier_bff}}/shipments
HTTP 200
[Asserts]
header "Content-Type" contains "text/html"
header "X-Content-Type-Options" == "nosniff"
header "Cache-Control" == "no-cache"
body contains "<title>Carrier Dispatch &amp; Delivery — The Shop</title>"
body contains "<div id=\"root\"></div>"

GET {{carrier_bff}}/assets/missing.js
HTTP 404
[Asserts]
jsonpath "$.refusal" == "route-not-found"

# 6.1. Cross-role isolation on carrier-bff: picker JWT is refused with 403 not-authorised
POST {{carrier_bff}}/auth/session
Content-Type: application/json
Sec-Fetch-Site: same-origin
{"token": "{{picker_tok}}"}
HTTP 403
[Asserts]
jsonpath "$.refusal" == "not-authorised"

GET {{carrier_bff}}/api/shipping/shipments
Authorization: Bearer {{picker_tok}}
HTTP 403
[Asserts]
jsonpath "$.refusal" == "not-authorised"

POST {{carrier_bff}}/auth/session
Content-Type: application/json
Sec-Fetch-Site: same-origin
{"token": "{{carr1_tok}}"}
HTTP 200
[Captures]
carr1_csrf: jsonpath "$.csrf_token"
carr1_sid: cookie "bff_session"

# 6a. CARR-1 sees picked O-1001 and O-1002; awaiting-picking O-1003 is excluded (BR-SHP-016)
GET {{carrier_bff}}/api/shipping/shipments?limit=1
HTTP 200
[Captures]
uc017_cur: jsonpath "$.next_cursor"
[Asserts]
jsonpath "$.shipments" count == 1
jsonpath "$.shipments[0].order_number" == "O-1001"
jsonpath "$.shipments[0].shipment_stage" == "picked"
jsonpath "$.shipments[0].delivery_note" == "Leave by the back gate"
jsonpath "$.next_cursor" isString

GET {{carrier_bff}}/api/shipping/shipments?limit=1&cursor={{uc017_cur}}
HTTP 200
[Asserts]
jsonpath "$.shipments" count == 1
jsonpath "$.shipments[0].order_number" == "O-1002"
jsonpath "$.shipments[0].shipment_stage" == "picked"
jsonpath "$.next_cursor" == null

# 6b. Dispatch O-1001 as CARR-1
PUT {{carrier_bff}}/api/shipping/shipments/O-1001/dispatch
X-CSRF-Token: {{carr1_csrf}}
Content-Type: application/json
{"tracking_number": "TRK-BFF-1001", "handed_over_at": "2026-03-04T20:05:00Z"}
HTTP 200

# 6c. CARR-2 sees ONLY picked O-1002 (O-1001 dispatched by CARR-1 is excluded per BR-SHP-016)
GET {{carrier_bff}}/api/shipping/shipments
Authorization: Bearer {{carr2_tok}}
HTTP 200
[Asserts]
jsonpath "$.shipments" count == 1
jsonpath "$.shipments[0].order_number" == "O-1002"

# 6d. CARR-1 searches by tracking_number and postcode, filters by stage & delivery_date, and checks 422 refusals
GET {{carrier_bff}}/api/shipping/shipments?q=trk-bff-1001
HTTP 200
[Asserts]
jsonpath "$.shipments" count == 1
jsonpath "$.shipments[0].order_number" == "O-1001"
jsonpath "$.shipments[0].carrier_id" == "CARR-1"

GET {{carrier_bff}}/api/shipping/shipments?q=ec1a&stage=picked&delivery_date=2026-03-05
HTTP 200
[Asserts]
jsonpath "$.shipments" count == 1
jsonpath "$.shipments[0].order_number" == "O-1002"

GET {{carrier_bff}}/api/shipping/shipments?stage=awaiting-picking
HTTP 422
[Asserts]
jsonpath "$.refusal" == "shipment-stage-unknown"

GET {{carrier_bff}}/api/shipping/shipments?delivery_date=2026-02-30
HTTP 422
[Asserts]
jsonpath "$.refusal" == "delivery-date-invalid"

GET {{carrier_bff}}/api/shipping/shipments?sort=latest
HTTP 422
[Asserts]
jsonpath "$.refusal" == "sort-order-unknown"

# 6e. Deliver O-1001 via carrier-bff and logout
PUT {{carrier_bff}}/api/shipping/shipments/O-1001/delivery-outcome
X-CSRF-Token: {{carr1_csrf}}
Content-Type: application/json
{"outcome": "delivered", "delivered_at": "2026-03-04T20:05:00Z"}
HTTP 200

DELETE {{carrier_bff}}/auth/session
X-CSRF-Token: {{carr1_csrf}}
HTTP 204

GET {{carrier_bff}}/auth/session
Cookie: bff_session={{carr1_sid}}
HTTP 401
[Asserts]
jsonpath "$.refusal" == "not-authenticated"

# 7. Verify full convergence and coexisting ordering-gateway UC-016 post-settlement summary
GET {{ops}}/settled
[Options]
retry: 40
retry-interval: 250ms
HTTP 200
[Asserts]
jsonpath "$.settled" == true

GET {{ordering}}/ordering/orders?stage=delivered
Authorization: Bearer {{cust_tok}}
HTTP 200
[Asserts]
jsonpath "$.orders" count == 1
jsonpath "$.orders[0].order_number" == "O-1001"
jsonpath "$.orders[0].stage" == "delivered"
jsonpath "$.orders[0].final_total_cents" == 2270
jsonpath "$.orders[0].payment_status" == "captured"
jsonpath "$.orders[0].cancellable" == false

GET {{ops}}/events?stream=rejected
HTTP 200
[Asserts]
jsonpath "$.messages" count == 0
