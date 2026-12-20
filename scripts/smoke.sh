#!/bin/sh
# Smoke test against a running Gefuel server: ./scripts/smoke.sh <base-url>
# Needs only curl and POSIX sh; ./dev e2e runs it in a curl container on the stack's network.
set -eu
base="${1:?usage: smoke.sh <base-url>}"
failed=0
pass() { echo "  ok   $*"; }
fail() { echo "  FAIL $*" >&2; failed=1; }
headers="$(mktemp)"
body="$(mktemp)"
trap 'rm -f "$headers" "$body"' EXIT

# get <path>: fetches into $headers/$body, prints the status code.
get() { curl -sS -o "$body" -D "$headers" -w '%{http_code}' "$base$1"; }
header() { grep -i "^$1:" "$headers" | head -n 1 | tr -d '\r' || true; }

[ "$(get /api/v1/health)" = 200 ] && pass "health answers 200" || fail "health"

[ "$(get /)" = 200 ] && pass "index served (200)" || fail "index status"
header content-security-policy | grep -q "default-src 'self'" && pass "index carries a CSP" || fail "CSP header missing"
header content-security-policy | grep -q "script-src 'self' 'sha256-" && pass "CSP allows only the hashed start script" || fail "CSP script-src"
header x-content-type-options | grep -qi nosniff && pass "nosniff set" || fail "nosniff missing"
header cache-control | grep -qi no-cache && pass "index is no-cache" || fail "index cache-control"

[ "$(get /api/v1/instance)" = 200 ] && pass "/api/v1/instance answers 200" || fail "instance status"
grep -q '"default_language"' "$body" && pass "/api/v1/instance returns the instance facts" || fail "instance body"

[ "$(get /api/v1/does-not-exist)" = 404 ] && pass "unknown API path is a 404" || fail "unknown API path"
grep -q '<html' "$body" && fail "unknown API path returned the page" || pass "unknown API path does not return the page"

[ "$(get /some/client/route)" = 200 ] && pass "unknown page path falls back to index.html" || fail "SPA fallback"

# A hashed asset named by the app's own index page.
get / >/dev/null
asset="$(grep -o '/_app/immutable/[A-Za-z0-9_./-]*\.js' "$body" | head -n 1 || true)"
if [ -z "$asset" ]; then
  fail "no hashed asset found in index.html"
else
  [ "$(get "$asset")" = 200 ] && pass "hashed asset served ($asset)" || fail "asset status"
  header cache-control | grep -qi immutable && pass "hashed asset is immutable" || fail "asset cache-control: $(header cache-control)"
fi

exit "$failed"
