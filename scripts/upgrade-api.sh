#!/bin/sh
# The API side of `./dev upgrade-check`, run in a curl container next to the app:
#   upgrade-api.sh setup <base-url> <state-dir>    fills an empty instance with made-up data
#   upgrade-api.sh verify <base-url> <state-dir>   checks that data, the sessions and new sign-ins
#   upgrade-api.sh again <base-url> <state-dir>    on the new release once more, after the way back: what the
#                                                  previous release does not know is still there
# `setup` talks to the previous release, `verify` to the previous and to the new one, so
# only use routes both have. The state directory (in the container's memory) holds the
# generated passwords, the invitation tokens and the session cookies between the calls.
# INITIAL_ADMIN_PASSWORD: the admin's first password (setup only).
set -eu
mode="${1:?usage: upgrade-api.sh setup|verify|again <base-url> <state-dir>}"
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

# field <name>: the first value of a text or number field in the last answer.
field() { sed -n "s/^[^{]*{[^{}]*\"$1\":\"\{0,1\}\([^\",}]*\).*/\1/p" "$state/body" | head -n 1; }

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
    # Vehicles and fuel stops exist from 0.2.0 on; its app knows vehicle_type only.
    if [ "$(call user GET /vehicles)" = 200 ]; then
      expect "vehicle created" 201 user POST /vehicles '{"name":"Upgrade Vehicle","vehicle_type":"car","fuel_type":"petrol","currency":"CHF"}' || exit 1
      sed -n 's/^{"id":"\([^"]*\)".*/\1/p' "$state/body" > "$state/vehicle.id"
      [ -s "$state/vehicle.id" ] || { fail "no ID in the new vehicle"; exit 1; }
      expect "fuel stop created" 201 user POST "/vehicles/$(get vehicle.id)/fuel-stops" \
        '{"occurred_at":"2026-03-09T08:00:00+01:00","odometer_km":"10500","volume_l":"40","price_entry":"total","pump_total":"80"}' || exit 1
    else
      echo "  note this release has no vehicles"
    fi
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
    if [ -s "$state/vehicle.id" ]; then
      if expect "the vehicle is still there" 200 user GET "/vehicles/$(get vehicle.id)"; then
        has "vehicle name kept" '"name":"Upgrade Vehicle"'
      fi
      if expect "its fuel stops are still there" 200 user GET "/vehicles/$(get vehicle.id)/fuel-stops"; then
        has "fuel stop kept" '"paid_total":"80.00"'
      fi
    fi
    # More paid than at the pump, and the trip meter (0.7.0): the new release stores such a stop, the previous one has to read
    # it, and changes it without knowing the trip meter. `./dev upgrade-check` looks for that value afterwards.
    if [ -s "$state/vehicle.id" ]; then
      above="$(get vehicle.id)/fuel-stops/0195f000-0000-7000-8000-000000000001"
      if [ -e "$state/above" ]; then
        expect "the previous release changes that stop" 200 user PUT "/vehicles/$above" \
          '{"version":1,"occurred_at":"2026-03-10T08:00:00+01:00","odometer_km":"11000","is_full":true,"missed_previous":false,"volume_l":"40","price_entry":"total","pump_total":"81.5","paid_entry":"typed","paid_total":"81.5","currency":"CHF","note":"changed"}' || true
      else
        : > "$state/above"
        expect "a stop with more paid than at the pump is stored" 201 user POST "/vehicles/$(get vehicle.id)/fuel-stops" \
          '{"id":"0195f000-0000-7000-8000-000000000001","occurred_at":"2026-03-10T08:00:00+01:00","odometer_km":"11000","trip_a_km":"1000.4","volume_l":"40","price_entry":"total","pump_total":"80","paid_entry":"typed","paid_total":"81.5"}' || true
        expect "a choice of fields is stored" 200 user PATCH /me '{"form_fields":{"fuel_stop":{"trip_a":"form"}}}' || true
        # The tiles of the overview (0.17.0): looked at again after the way back.
        expect "a choice of tiles is stored" 200 user PATCH /me/board '{"tiles":["price","cost_per_km"]}' || true
        # A list for this vehicle only (0.18.0): the same.
        expect "a choice of tiles for the vehicle is stored" 200 user PATCH "/vehicles/$(get vehicle.id)/board" '{"tiles":["stations","price"]}' || true
      fi
      if expect "that stop can be read" 200 user GET "/vehicles/$above"; then
        has "with the amount paid as typed" '"paid_total":"81.50"'
        has "and its consumption" '"l_per_100km":"8.00"'
      fi
      expect "the vehicle's numbers with it" 200 user GET "/vehicles/$(get vehicle.id)/summary?today=2026-03-10" || true
      has "count what was paid" '"paid_total":"161.50"'
    fi
    # A cost (0.10.0): the new release stores one; the previous one works on beside it. From 0.10.0 on that one knows costs, too:
    # the same request once more is a repeat and stores nothing.
    if [ -s "$state/vehicle.id" ] && [ "$(call user GET "/vehicles/$(get vehicle.id)/history")" = 200 ]; then
      stored=201
      [ ! -e "$state/cost" ] || stored=200
      : > "$state/cost"
      expect "a cost is stored once ($stored)" "$stored" user POST "/vehicles/$(get vehicle.id)/costs" \
        '{"id":"0195f000-0000-7000-8000-000000000002","occurred_at":"2026-03-10T18:00:00+01:00","category":"service","amount":"120"}' || true
      if expect "the history holds it with the fuel stops" 200 user GET "/vehicles/$(get vehicle.id)/history"; then
        has "fuel and costs add up" '"fuel_total":"161.50","other_total":"120.00","total":"281.50"'
      fi
    fi
    # A plan and an entry of the inbox (0.12.0), stored by the first release that knows them. The previous one works on beside them.
    if [ -s "$state/vehicle.id" ] && [ ! -e "$state/plan" ] && [ "$(call user GET /inbox)" = 200 ]; then
      : > "$state/plan"
      expect "a plan is stored" 201 user POST "/vehicles/$(get vehicle.id)/plans" \
        '{"id":"0195f000-0000-7000-8000-000000000003","kind":"contract","category":"insurance","title":"Upgrade Contract","due_date":"2199-01-31","repeat_months":6,"term_end":"2199-12-31","notice_months":3}' || true
      expect "sharing from the list is switched on" 200 admin-new PUT /admin/instance \
        '{"instance_name":"Upgrade check","default_language":"de","default_currency":"CHF","share_from_list":true}' || true
      expect "the admin's own account" 200 admin-new GET /me || true
      admin_id="$(sed -n 's/^{"id":"\([^"]*\)".*/\1/p' "$state/body")"
      expect "the vehicle is shared with the admin" 201 user-new POST "/vehicles/$(get vehicle.id)/members" \
        "{\"user_id\":\"$admin_id\",\"role\":\"member\"}" || true
      if expect "the admin's inbox can be read" 200 admin-new GET /inbox; then
        has "it says who shared what" '"kind":"access_granted"'
      fi
    fi
    # The new release gives the vehicle a kind the previous one does not know; then that one edits it.
    if [ -s "$state/vehicle.id" ] && expect "the vehicle is there" 200 user GET "/vehicles/$(get vehicle.id)"; then
      has "its type is one 0.2.0 knows" '"vehicle_type":"car"'
      kind='"vehicle_type":"car"'
      if grep -qF '"vehicle_kind":' "$state/body"; then kind='"vehicle_kind":"estate"'; fi
      expect "the vehicle can be edited ($kind)" 200 user PUT "/vehicles/$(get vehicle.id)" \
        "{\"version\":$(field version),\"name\":\"Upgrade Vehicle\",$kind,\"fuel_type\":\"diesel\",\"currency\":\"CHF\"}" || true
      has "the edit is saved" "$kind"
    fi
    ;;
  again)
    if expect "the history can be read again" 200 user GET "/vehicles/$(get vehicle.id)/history"; then
      has "the cost survived the way back" '"id":"0195f000-0000-7000-8000-000000000002"'
      has "with its amount" '"other_total":"120.00"'
    fi
    if expect "the plan can be read again" 200 user GET "/vehicles/$(get vehicle.id)/plans/0195f000-0000-7000-8000-000000000003"; then
      has "the plan survived the way back" '"title":"Upgrade Contract"'
      has "with its deadline" '"notice_deadline":"2199-09-30"'
    fi
    if expect "the account can be read again" 200 user GET /me; then
      has "the choice of tiles survived the way back" '"board":{"tiles":["price","cost_per_km"]}'
    fi
    if expect "the vehicle can be read again" 200 user GET "/vehicles/$(get vehicle.id)"; then
      has "its own tiles survived the way back" '"board":{"tiles":["stations","price"]}'
    fi
    if expect "the inbox can be read again" 200 admin GET /inbox; then
      has "its entry survived the way back" '"kind":"access_granted"'
    fi
    ;;
  *) echo "unknown mode: $mode" >&2; exit 2 ;;
esac
exit "$failed"
