#!/bin/sh
# The API side of `./dev upgrade-check`, run in a curl container next to the app:
#   upgrade-api.sh setup <base-url> <state-dir>    fills an empty instance with made-up data
#   upgrade-api.sh verify <base-url> <state-dir>   checks that data, the sessions and new sign-ins
# `setup` talks to the previous release, `verify` to the previous and to the new one, so
# only use routes both have. The state directory (in the container's memory) holds the
# generated passwords, the invitation tokens and the session cookies between the calls.
# INITIAL_ADMIN_PASSWORD: the admin's first password (setup only).
set -eu
mode="${1:?usage: upgrade-api.sh setup|verify <base-url> <state-dir>}"
base="${2:?base-url missing}"
state="${3:?state-dir missing}"
failed=0
pass() { echo "  ok   $*"; }
fail() { echo "  FAIL $*" >&2; failed=1; }

# call <cookie jar> <method> <path> [json]: status code on stdout, answer in $state/body.
call() {
  jar="$state/$1.cookies"; method="$2"; path="$3"; data="${4:-}"
  touch "$jar"
  : > "$state/body"
  set -- -sS --max-time 30 -o "$state/body" -w '%{http_code}' -X "$method" -b "$jar" -c "$jar" -H "Origin: $base"
  [ -z "$data" ] || set -- "$@" -H 'Content-Type: application/json' --data "$data"
  curl "$@" "$base/api/v1$path" || true
}
# expect <label> <status> <call arguments...>
expect() {
  label="$1"; want="$2"; shift 2
  got="$(call "$@")"
  if [ "$got" = "$want" ]; then pass "$label"; else fail "$label: expected $want, got $got"; return 1; fi
}
# has <label> <text>: the last answer contains the text.
has() { if grep -qF -- "$2" "$state/body"; then pass "$1"; else fail "$1"; fi; }
random() { head -c 48 /dev/urandom | base64 | tr -dc 'A-Za-z0-9' | cut -c 1-24; }
get() { cat "$state/$1"; }
login() { printf '{"username":"%s","password":"%s"}' "$1" "$2"; }

# invite <file> <note>: creates an invitation as the admin and saves its token.
invite() {
  expect "invitation created ($2)" 201 admin POST /invitations "{\"note\":\"$2\"}" || return 1
  sed -n 's/.*"link":"[^"#]*#\([^"]*\)".*/\1/p' "$state/body" > "$state/$1"
  [ -s "$state/$1" ] || { fail "no token in the invitation link"; return 1; }
}

case "$mode" in
  setup)
    random > "$state/admin.pw"
    random > "$state/user.pw"
    expect "admin signs in with the first password" 200 admin POST /auth/login "$(login admin "$INITIAL_ADMIN_PASSWORD")" || exit 1
    expect "admin sets a new password" 204 admin POST /me/password \
      "{\"current_password\":\"$INITIAL_ADMIN_PASSWORD\",\"new_password\":\"$(get admin.pw)\"}" || exit 1
    expect "instance settings saved" 200 admin PUT /admin/instance \
      '{"instance_name":"Upgrade check","default_language":"de","default_currency":"CHF"}' || exit 1
    expect "setup completed" 200 admin POST /admin/setup/complete || exit 1
    invite used.token "used invitation" || exit 1
    expect "second user accepts the invitation" 200 user POST /invitations/accept \
      "{\"token\":\"$(get used.token)\",\"username\":\"upgrade-user\",\"display_name\":\"Upgrade User\",\"password\":\"$(get user.pw)\"}" || exit 1
    invite open.token "open invitation" || exit 1
    ;;
  verify)
    expect "health answers" 200 none GET /health || true
    for who in admin user; do
      name="admin"; [ "$who" = admin ] || name=upgrade-user
      if expect "$name: the session from before is still valid" 200 "$who" GET /me; then
        has "$name: is the same user" "\"username\":\"$name\""
      fi
      : > "$state/$who-new.cookies"
      expect "$name: signs in with the password" 200 "$who-new" POST /auth/login "$(login "$name" "$(get "$who.pw")")" || true
    done
    if expect "admin reads the instance settings" 200 admin-new GET /admin/instance; then
      has "instance name kept" '"instance_name":"Upgrade check"'
      has "currency kept" '"default_currency":"CHF"'
    fi
    if expect "admin lists the users" 200 admin-new GET /admin/users; then
      has "second user kept" '"display_name":"Upgrade User"'
    fi
    if expect "admin lists the open invitations" 200 admin-new GET /invitations; then
      has "open invitation kept" '"note":"open invitation"'
      if grep -qF '"note":"used invitation"' "$state/body"; then fail "the used invitation is open again"; else pass "used invitation is not open"; fi
    fi
    expect "open invitation still works" 200 none POST /invitations/check "{\"token\":\"$(get open.token)\"}" || true
    expect "used invitation is refused" 404 none POST /invitations/check "{\"token\":\"$(get used.token)\"}" || true
    ;;
  *) echo "unknown mode: $mode" >&2; exit 2 ;;
esac
exit "$failed"
