#!/bin/sh
# Repo checks, run by `./dev check` (and so by `./dev ci`). Plain POSIX tools and git, no containers.
#
#  1. No secrets (private keys, well-known token formats, passwords with real-looking values).
#  2. No machine-specific strings: generic patterns below (home paths, private IPv4 addresses)
#     plus your own list in the git-ignored file `.repo-check.local` (one extended regular
#     expression per line, `#` starts a comment; case-insensitive). Put real host names,
#     domains and personal names there, never in a committed file.
#  3. Workflows: actions pinned by commit SHA, top-level `permissions:`, no `pull_request_target`.
#  4. Released migrations unchanged (compared with the newest `v*` tag, if any).
#  5. Every Docker network has an explicit subnet: an automatic one can take the range of the
#     machine's own network and cut all its containers off (it happened).
#  6. Every browser test file has its place in frontend/tests/areas.txt (scripts/browser-tests.sh).
#  7. Every operation of backend/openapi.json has a name of its own (`operationId`).
#  8. No dead links in README.md and docs/wiki/ (scripts/wiki.sh check).
#  9. Versions in backend/Cargo.toml, frontend/package.json and CHANGELOG.md agree.
#
# A line that must stay despite matching a pattern can carry the marker `repo-check: allow`.
set -eu

cd "$(dirname "$0")/.."
failed=0
fail() { echo "repo-check: $*" >&2; failed=1; }

# Text files that are tracked or not ignored (so uncommitted work is checked too);
# this script holds the patterns, so it is not scanned for them.
files="$(git ls-files --cached --others --exclude-standard | grep -v -e '^scripts/repo-check\.sh$' -e '\.\(png\|jpg\|jpeg\|gif\|ico\|woff2\?\|svg\)$' || true)"

# Without those that are deleted and not committed yet.
present="$(printf '%s\n' "$files" | while IFS= read -r f; do [ ! -f "$f" ] || printf '%s\n' "$f"; done)"

# scan <label> <pattern> [<ignore-pattern>]: prints matching lines, fails if there are any.
scan() {
  label="$1"; pattern="$2"; ignore="${3:-^\$}"
  # One look over all files at once names the few that have the pattern at all; only those are looked at line by line.
  # 0: some have it, 1 (xargs: 123): none has. Anything else is no answer, and the check must not pass for that.
  status=0
  some="$(printf '%s\n' "$present" | tr '\n' '\0' | xargs -0 grep -I -l -i -E -e "$pattern" -- /dev/null)" || status=$?
  case "$status" in 0 | 1 | 123) ;; *) fail "$label: the search itself failed ($status)"; return ;; esac
  hits="$(printf '%s\n' "$some" | while IFS= read -r f; do
    [ -f "$f" ] || continue
    grep -I -n -i -E -e "$pattern" -- "$f" 2>/dev/null | grep -v -i -E -e 'repo-check: allow' | grep -v -i -E -e "$ignore" | sed "s|^|$f:|" || true
  done)"
  if [ -n "$hits" ]; then
    fail "$label:"
    printf '%s\n' "$hits" | sed 's/^/    /' >&2
  fi
}

# 1. Secrets
scan "private key" '-----BEGIN [A-Z ]*PRIVATE KEY-----'
scan "token in a well-known format" \
  '(ghp|gho|ghu|ghs|ghr)_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{20,}|AKIA[0-9A-Z]{16}|xox[abprs]-[A-Za-z0-9-]{10,}|AIza[0-9A-Za-z_-]{35}|sk-[A-Za-z0-9]{32,}'
# name = value with a long value; the documented placeholders (change-me, example, ...) and
# references (${VAR}, <name>, $VAR) are fine. So is code: an unquoted value that is an
# expression (`x.field`, `call(`) or a snake_case name (`must_change_password: other_field`).
# Quoted values and other bare values (`TOKEN=abc123...`) are always reported.
scan "password or token with a real-looking value" \
  '(password|passwd|secret|token|api[_-]?key)[A-Za-z0-9_]*["'"'"']?[[:space:]]*[=:][[:space:]]*["'"'"']?[A-Za-z0-9+/_.=-]{12,}' \
  'change-?me|example|placeholder|dummy|your-|xxx|redacted|test|\$\{|\$[A-Z_]+|<[a-z_ -]+>|secret_?(key|file)|token_?(hash|file)|[^0-9][=:][[:space:]]*&?(mut )?[a-z_][a-z0-9_]*(::[a-z_][a-z0-9_]*)*[.(]|[^0-9][=:][[:space:]]*[a-z]+(_[a-z]+)+([^A-Za-z0-9_"'"'"'.(]|$)'

# 2. Machine-specific strings
scan "home directory path" '/(Users|home)/[A-Za-z0-9._-]+/' '/home/(user|runner|node|nonroot|app)/|/Users/<'
# 192.168.1.20 (and .21, "another one") is the made-up address of the guide and the tests.
scan "private IPv4 address" '(^|[^0-9.])(10\.[0-9]{1,3}\.[0-9]{1,3}\.[0-9]{1,3}|192\.168\.[0-9]{1,3}\.[0-9]{1,3}|172\.(1[6-9]|2[0-9]|3[01])\.[0-9]{1,3}\.[0-9]{1,3})([^0-9]|$)' \
  '192\.168\.1\.2[01]([^0-9]|$)'
if [ -f .repo-check.local ]; then
  grep -v -e '^[[:space:]]*#' -e '^[[:space:]]*$' .repo-check.local | while IFS= read -r p; do
    printf '%s\n' "$p"
  done > "${TMPDIR:-/tmp}/repo-check.$$" || true
  while IFS= read -r p; do
    scan "string from .repo-check.local ($p)" "$p"
  done < "${TMPDIR:-/tmp}/repo-check.$$"
  rm -f "${TMPDIR:-/tmp}/repo-check.$$"
else
  echo "repo-check: note: no .repo-check.local (your own list of forbidden strings); see the header of this script." >&2
fi

# 3. Workflows
if [ -d .github/workflows ]; then
  for w in .github/workflows/*.yml .github/workflows/*.yaml; do
    [ -f "$w" ] || continue
    grep -q '^permissions:' "$w" || fail "$w: no top-level 'permissions:' (use 'permissions: {}' and grant per job)"
    grep -q 'pull_request_target' "$w" && fail "$w: pull_request_target is not allowed"
    grep -E '^[[:space:]]*-?[[:space:]]*uses:' "$w" | grep -v -E 'uses:[[:space:]]*(\./|docker://[^ ]*@sha256:[0-9a-f]{64})' \
      | grep -v -E 'uses:[[:space:]]*[A-Za-z0-9_.-]+/[A-Za-z0-9_./-]+@[0-9a-f]{40}([[:space:]]|$)' \
      | while IFS= read -r l; do echo "repo-check: $w: action not pinned by commit SHA: $l" >&2; done
    if grep -E '^[[:space:]]*-?[[:space:]]*uses:' "$w" | grep -v -E 'uses:[[:space:]]*(\./|docker://[^ ]*@sha256:[0-9a-f]{64})' \
      | grep -q -v -E 'uses:[[:space:]]*[A-Za-z0-9_.-]+/[A-Za-z0-9_./-]+@[0-9a-f]{40}([[:space:]]|$)'; then failed=1; fi
  done
fi

# 4. Released migrations unchanged
tag="$(git tag --list 'v*' --sort=-v:refname | head -n 1)"
if [ -n "$tag" ]; then
  changed="$(git diff --name-status "$tag" -- backend/migrations | grep -v '^A' || true)"
  if [ -n "$changed" ]; then
    fail "migrations released in $tag were changed (add a new migration instead):"
    printf '%s\n' "$changed" | sed 's/^/    /' >&2
  fi
else
  echo "repo-check: no release tag yet, migrations are not frozen." >&2
fi

# 5. Explicit subnets. An overlay (compose.e2e.yaml, compose.restore.yaml) only changes services of compose.yaml.
# The second one takes their networks away: every service in it must say so, however it is written, and nothing else may
# stand there. (What Compose makes of it, with the services it does not name, ./dev restore-check looks at.)
wrong="$(awk '
  function finish() { if (name != "" && (nets != 1 || modes != 1)) print name }
  /^[[:space:]]*(#|$)/ { next }
  { match($0, /[^ ]/); indent = RSTART - 1; end = "([[:space:]]+#.*)?[[:space:]]*$" }
  indent == 0 { if ($0 !~ "^services:" end) print "not services: " $0; next }
  indent == 2 { finish(); name = $1; nets = modes = 0; services++; next }
  indent < 4 || name == "" { print "indentation: " $0; next }
  $0 ~ "^    networks: !reset null" end { nets++ }
  $0 ~ "^    network_mode: (none|service:db)" end { modes++ }
  END { finish(); if (!services) print "no service" }
' deploy/compose.restore.yaml)"
if [ -n "$wrong" ]; then
  fail "deploy/compose.restore.yaml: only 'services:', and every service needs 'networks: !reset null' and network_mode none or service:db. Not so:"
  printf '%s\n' "$wrong" | sed 's/^/    /' >&2
fi
for f in deploy/compose*.yaml; do
  case "$f" in deploy/compose.e2e.yaml | deploy/compose.restore.yaml) continue ;; esac
  counts="$(awk '
    /^[^ #]/ { top = $1 }
    top == "networks:" && /^  [A-Za-z0-9_-]+:/ { nets++ }
    top == "networks:" && /^ +- subnet: / { subnets++ }
    END { print nets + 0, subnets + 0 }' "$f")"
  [ "${counts%% *}" -gt 0 ] || fail "$f: name the default network under networks: and give it a subnet"
  [ "${counts%% *}" = "${counts##* }" ] || fail "$f: every network needs an explicit subnet (networks, subnets: $counts)"
done
scan "docker network create without --subnet" 'docker network create' '--subnet'

# 6. No browser test file is forgotten
scripts/browser-tests.sh check || failed=1

# 7. Names of the API operations
twice="$(grep -o '"operationId": "[^"]*"' backend/openapi.json | sort | uniq -d || true)"
[ -z "$twice" ] || fail "operations with the same name (set operation_id in #[utoipa::path]): $twice"

# 8. Links of the README and the wiki pages
scripts/wiki.sh check || failed=1

# 9. Versions agree
cargo_v="$(sed -n '/^\[workspace\.package\]/,/^\[/{s/^version[[:space:]]*=[[:space:]]*"\(.*\)".*/\1/p;}' backend/Cargo.toml | head -n 1)"
npm_v="$(sed -n 's/^[[:space:]]*"version":[[:space:]]*"\(.*\)".*/\1/p' frontend/package.json | head -n 1)"
log_v="$(sed -n 's/^## \[\(.*\)\].*/\1/p' CHANGELOG.md | head -n 1)"
if [ -z "$cargo_v" ] || [ -z "$npm_v" ] || [ -z "$log_v" ]; then
  fail "could not read all versions (Cargo.toml: '$cargo_v', package.json: '$npm_v', CHANGELOG.md: '$log_v')"
elif [ "$cargo_v" != "$npm_v" ]; then
  fail "version mismatch: Cargo.toml $cargo_v, package.json $npm_v"
else
  case "$cargo_v" in
    *-dev) [ "$log_v" = "Unreleased" ] || fail "version $cargo_v is a development version: the top CHANGELOG.md section must be [Unreleased], found [$log_v]" ;;
    *)     [ "$log_v" = "$cargo_v" ] || fail "version $cargo_v: the top CHANGELOG.md section must be [$cargo_v], found [$log_v]" ;;
  esac
fi

# 10. "What's new": the server knows the releases (told after the sign-in), the web app the lists
news_v="$(grep -cE '", +// news$' backend/crates/gefuel/src/version.rs || true)"
news_l="$(sed -n '/^export const lists/,/^];/p' frontend/src/lib/news/news.ts | grep -cE '^	\[(\{.*)?$' || true)"
[ "$news_v" -gt 0 ] && [ "$news_v" = "$news_l" ] ||
  fail "what's new: $news_v releases in version.rs (NEWS), but $news_l lists in news.ts"

if [ "$failed" -ne 0 ]; then
  echo "repo-check: FAILED" >&2
  exit 1
fi
echo "repo-check: ok"
