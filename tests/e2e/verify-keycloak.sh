#!/usr/bin/env bash
# End-to-end verification of the Keycloak OIDC overlay and multi-role edge authorization (ADR-0015).
# Requires the stack to be running via `make up-keycloak`.
set -euo pipefail

KEYCLOAK_URL="${KEYCLOAK_URL:-http://127.0.0.1:${KEYCLOAK_PORT:-8085}}"
REALM_URL="${KEYCLOAK_URL}/realms/the-shop"
ORDERING_GW="${ORDERING_GW:-http://127.0.0.1:${ORDERING_GATEWAY_PORT:-8081}}"
BILLING_GW="${BILLING_GW:-http://127.0.0.1:${BILLING_GATEWAY_PORT:-8082}}"
SHIPPING_GW="${SHIPPING_GW:-http://127.0.0.1:${SHIPPING_GATEWAY_PORT:-8083}}"
OPS_URL="${OPS_URL:-http://127.0.0.1:${OPS_PORT:-8090}}"

require_cmd() {
  command -v "$1" >/dev/null 2>&1 || {
    echo "missing required command: $1" >&2
    exit 1
  }
}

require_cmd curl
require_cmd python3

http_status_and_body() {
  local tmp
  tmp="$(mktemp)"
  local code
  code="$(curl -sS -o "$tmp" -w '%{http_code}' "$@")"
  local body
  body="$(cat "$tmp")"
  rm -f "$tmp"
  printf '%s\n%s' "$code" "$body"
}

assert_status() {
  local label="$1"
  local expected="$2"
  local actual="$3"
  local body="$4"
  if [[ "$actual" != "$expected" ]]; then
    echo "[FAIL] ${label}: expected HTTP ${expected}, got ${actual}: ${body}" >&2
    exit 1
  fi
  echo "[OK] ${label} (HTTP ${actual})"
}

keycloak_token() {
  local username="$1"
  local password="$2"
  curl -fsS -X POST "${REALM_URL}/protocol/openid-connect/token" \
    -H 'Content-Type: application/x-www-form-urlencoded' \
    -d "client_id=shop-cli" \
    -d "grant_type=password" \
    -d "scope=openid profile email" \
    -d "username=${username}" \
    -d "password=${password}" | python3 -c 'import json, sys; print(json.load(sys.stdin)["access_token"])'
}

echo "==> 1. Verifying OIDC discovery metadata (PKCE S256 + Device Flow)"
discovery="$(curl -fsS "${REALM_URL}/.well-known/openid-configuration")"
python3 - "$discovery" "$REALM_URL" <<'PY'
import json, sys
doc = json.loads(sys.argv[1])
expected_issuer = sys.argv[2]
assert doc["issuer"] == expected_issuer, f"unexpected issuer: {doc['issuer']} != {expected_issuer}"
assert "S256" in doc.get("code_challenge_methods_supported", []), "PKCE S256 not advertised"
assert doc.get("device_authorization_endpoint"), "device_authorization_endpoint missing"
assert doc.get("jwks_uri"), "jwks_uri missing"
PY
echo "[OK] OIDC discovery verified (${REALM_URL})"

echo "==> 2. Verifying RFC 8628 Device Authorization Grant (with PKCE S256) for public client shop-cli"
device_resp="$(curl -fsS -X POST "${REALM_URL}/protocol/openid-connect/auth/device" \
  -H 'Content-Type: application/x-www-form-urlencoded' \
  -d 'client_id=shop-cli' \
  -d 'scope=openid profile email' \
  -d 'code_challenge=E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM' \
  -d 'code_challenge_method=S256')"
python3 - "$device_resp" <<'PY'
import json, sys
doc = json.loads(sys.argv[1])
for k in ("device_code", "user_code", "verification_uri"):
    assert doc.get(k), f"missing {k} in device authorization response"
PY
echo "[OK] Device Authorization Grant active for shop-cli"

echo "==> 3. Resetting stack state and freezing dev clock via ops"
curl -fsS -X POST "${OPS_URL}/reset" >/dev/null
curl -fsS -X PUT "${OPS_URL}/clock" \
  -H 'Content-Type: application/json' \
  -d '{"at":"2026-06-09T10:00:00Z","stopped":true}' >/dev/null
echo "[OK] Stack reset and clock frozen at 2026-06-09T10:00:00Z"

echo "==> 4. Acquiring RS256 tokens from Keycloak (marta, alice, multi)"
MARTA_TOKEN="$(keycloak_token marta marta-dev)"
ALICE_TOKEN="$(keycloak_token alice alice-dev)"
MULTI_TOKEN="$(keycloak_token multi multi-dev)"

echo "==> 5. Verifying unauthenticated & HS256 ops tokens are rejected in RS256 mode"
out="$(http_status_and_body -X GET "${SHIPPING_GW}/shipping/picking-list")"
assert_status "Unauthenticated request rejected" "401" "${out%%$'\n'*}" "${out#*$'\n'}"

HS256_TOKEN="$(curl -fsS -X POST "${OPS_URL}/tokens" \
  -H 'Content-Type: application/json' \
  -d '{"sub":"ops-picker","role":"picker"}' | python3 -c 'import json, sys; print(json.load(sys.stdin)["token"])')"
out="$(http_status_and_body -X GET "${SHIPPING_GW}/shipping/picking-list" -H "Authorization: Bearer ${HS256_TOKEN}")"
assert_status "HS256 token rejected when gateway enforces RS256" "401" "${out%%$'\n'*}" "${out#*$'\n'}"

echo "==> 6. Verifying single-role Keycloak tokens (merchandiser marta & customer alice)"
out="$(http_status_and_body -X POST "${ORDERING_GW}/ordering/products" \
  -H "Authorization: Bearer ${MARTA_TOKEN}" \
  -H 'Content-Type: application/json' \
  -H 'Idempotency-Key: kc-add-pear-1' \
  -d '{"code":"PEAR-KC","name":"Keycloak Pear","selling_method":"weighed","price_cents":450}')"
assert_status "Merchandiser adds product via RS256 Keycloak token" "201" "${out%%$'\n'*}" "${out#*$'\n'}"

out="$(http_status_and_body -X GET "${SHIPPING_GW}/shipping/picking-list" \
  -H "Authorization: Bearer ${MARTA_TOKEN}")"
assert_status "Merchandiser forbidden on picker route" "403" "${out%%$'\n'*}" "${out#*$'\n'}"

out="$(http_status_and_body -X POST "${ORDERING_GW}/ordering/products" \
  -H "Authorization: Bearer ${ALICE_TOKEN}" \
  -H 'Content-Type: application/json' \
  -H 'Idempotency-Key: kc-alice-denied' \
  -d '{"code":"NOPE-1","name":"Denied","selling_method":"unit","price_cents":100}')"
assert_status "Customer forbidden on merchandiser route" "403" "${out%%$'\n'*}" "${out#*$'\n'}"

out="$(http_status_and_body -X POST "${ORDERING_GW}/ordering/orders" \
  -H "Authorization: Bearer ${ALICE_TOKEN}" \
  -H 'Content-Type: application/json' \
  -H 'Idempotency-Key: kc-order-alice-1' \
  -d '{"delivery_date":"2026-06-11","delivery_address":{"recipient_name":"Alice Customer","street_and_number":"10 Market St","city":"London","postcode":"E1 6AN"},"lines":[{"product_code":"PEAR-KC","requested_quantity":{"grams":4000}}]}')"
code="${out%%$'\n'*}"
body="${out#*$'\n'}"
assert_status "Customer places order via RS256 Keycloak token" "201" "$code" "$body"
ORDER_NUMBER="$(python3 -c 'import json, sys; print(json.loads(sys.argv[1])["order_number"])' "$body")"

# Wait for Billing to open the payment from Ordering's OrderPlaced event
curl -fsS "${OPS_URL}/settled" >/dev/null || true
for _ in $(seq 1 20); do
  out="$(http_status_and_body -X POST "${BILLING_GW}/billing/payments/${ORDER_NUMBER}/attempts" \
    -H "Authorization: Bearer ${ALICE_TOKEN}" \
    -H 'Content-Type: application/json' \
    -H 'Idempotency-Key: kc-pay-alice-1' \
    -d '{"payment_method":"card-kc-001"}')"
  code="${out%%$'\n'*}"
  body="${out#*$'\n'}"
  if [[ "$code" != "404" ]]; then
    break
  fi
  sleep 0.25
done
assert_status "Customer pays order via Billing gateway with RS256 Keycloak token" "201" "$code" "$body"

echo "==> 7. Verifying multi-role Keycloak token (multi) across Ordering & Shipping roles"
out="$(http_status_and_body -X POST "${ORDERING_GW}/ordering/products" \
  -H "Authorization: Bearer ${MULTI_TOKEN}" \
  -H 'Content-Type: application/json' \
  -H 'Idempotency-Key: kc-multi-add-oil' \
  -d '{"code":"OIL-KC","name":"Keycloak Olive Oil","selling_method":"unit","price_cents":1200}')"
assert_status "Multi-role user executes merchandiser route" "201" "${out%%$'\n'*}" "${out#*$'\n'}"

out="$(http_status_and_body -X POST "${ORDERING_GW}/ordering/orders" \
  -H "Authorization: Bearer ${MULTI_TOKEN}" \
  -H 'Content-Type: application/json' \
  -H 'Idempotency-Key: kc-multi-order-1' \
  -d '{"delivery_date":"2026-06-11","delivery_address":{"recipient_name":"Morgan Multi","street_and_number":"20 High St","city":"London","postcode":"E1 7AA"},"lines":[{"product_code":"OIL-KC","requested_quantity":{"pieces":2}}]}')"
assert_status "Multi-role user executes customer route with same token" "201" "${out%%$'\n'*}" "${out#*$'\n'}"

out="$(http_status_and_body -X GET "${SHIPPING_GW}/shipping/picking-list" \
  -H "Authorization: Bearer ${MULTI_TOKEN}")"
assert_status "Multi-role user executes picker route with same token" "200" "${out%%$'\n'*}" "${out#*$'\n'}"

echo "[PASS] All Keycloak OIDC + multi-role edge gateway checks passed."
