#!/usr/bin/env bash
# Which browser tests run in which check, from the table frontend/tests/areas.txt. Used by ./dev;
# plain bash and git, no containers. A line of output is <test file>:<size>.
#
#   check                every test file is in the table and every name in it exists; every job in
#                        the table is one of .github/workflows/checks.yml, and the other way round
#   short [<git ref>]    the short check: the core, and what the changes since the ref (default
#                        origin/main, uncommitted ones included) touch. Says why on stderr
#   changed [<git ref>]  the changed and new test files, which the short check runs in slow mode; nothing
#                        when there are many: the weekly slow run on GitHub has them all
#   full                 everything
#   job <name>           what one job of the full check on GitHub runs
#   left-out <list>      what is not in this list (the output of `short`), and where it runs
#   slow-ok <file>        notes that this test file, as it is now, has passed in slow mode
#   times <log> [files]  the five slowest tests (and the time per file) from Playwright's output
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

TABLE=frontend/tests/areas.txt
MANY=12 # so many selected files: the change is a wide one, and the short check runs the set of "else"
SLOW_MOST=2 # so many changed test files run in slow mode in the short check: it takes about twice as long
SIZES="phone-small phone-large desktop phone-landscape" # the projects of playwright.config.ts
WORKFLOW=.github/workflows/checks.yml
# Texts that have nothing to do with sign-in or access, by the first word of their names.
ELSEWHERE='^\? (board|column|cost|costs|csv|finder|fuel|gap|gaps|history|import|map|news|plan|plans|prices|report|stat|stats|stop|tile|trip)_'

die() { echo "browser-tests: $*" >&2; exit 1; }

names() { awk '$1 == "test" {print $2}' "$TABLE"; }
core() { awk '$1 == "test" {for (i = 4; i <= NF; i++) if ($i !~ /^([-*]|full$)/) print $2 ":" $i}' "$TABLE"; }
# The size on which a selected file runs: phone-small, or the one marked with a star.
at_size() { awk -v n="$1" '$1 == "test" && $2 == n {s = "phone-small"; for (i = 4; i <= NF; i++) if ($i ~ /^\*/) s = substr($i, 2); print n ":" s}' "$TABLE"; }
jobs_used() { awk '$1 == "test" {print $3}' "$TABLE" | sort -u; }
# The files that a job runs; the sizes a file has no tests for are skipped by ./dev e2e.
on_all_sizes() { local n s; while read -r n; do for s in $SIZES; do echo "$n:$s"; done; done; }

cmd_check() {
  local bad=0 files listed n pattern line
  files="$(cd frontend/tests && ls ./*.spec.ts | sed -e 's|^\./||' -e 's|\.spec\.ts$||' | sort)"
  listed="$(names | sort)"
  while read -r n; do
    [[ -z "$n" ]] || { echo "browser-tests: $n.spec.ts is not in $TABLE: give it a job, and say when the short check runs it" >&2; bad=1; }
  done <<<"$(comm -23 <(echo "$files") <(echo "$listed" | uniq))"
  while read -r n; do
    [[ -z "$n" ]] || { echo "browser-tests: $TABLE names $n, but there is no $n.spec.ts (or it is there twice)" >&2; bad=1; }
  done <<<"$(comm -13 <(echo "$files") <(echo "$listed"))"
  # Lines that nothing would read, sizes and names that do not exist.
  awk -v sizes=" $SIZES " '
    /^[[:space:]]*(#|$)/ { next }
    $1 == "test" {
      if (NF < 4) { print "a test line needs a file, a job and sizes (or -, or full): " $0; bad = 1 }
      for (i = 4; i <= NF; i++) { size = $i; sub(/^\*/, "", size); if (size != "-" && !(size == "full" && NF == 4) && !index(sizes, " " size " ")) { print "unknown size " $i ": " $0; bad = 1 } }
      known[$2] = 1; next
    }
    $1 == "when" || $1 == "sign-in" {
      if ($1 == "sign-in") signs++
      colon = 0
      for (i = 2; i <= NF; i++) if ($i == ":") colon = i
      if (colon < 3 || colon == NF) { print "a when or sign-in line needs <files> : <tests>: " $0; bad = 1; next }
      for (i = colon + 1; i <= NF; i++) if ($i != "none") used[$i] = 1
      next
    }
    $1 == "else" { others++; for (i = 2; i <= NF; i++) used[$i] = 1; next }
    { print "a line starts with test, when, sign-in, else or #: " $0; bad = 1 }
    END {
      for (n in used) if (!(n in known)) { print "a line names " n ", which is no test"; bad = 1 }
      if (others != 1) { print "there must be one line with else"; bad = 1 }
      if (signs != 1) { print "there must be one line with sign-in"; bad = 1 }
      exit bad
    }' "$TABLE" | sed 's/^/browser-tests: /' >&2 || bad=1
  # A test in the table that neither the core nor any line selects would never run before a push.
  while read -r n; do
    awk -v n="$n" '
      $1 == "test" && $2 == n && $4 !~ /^[-*]/ { ok = 1 } # in the core, or said to be for the full check only
      $1 == "when" { after = 0; for (i = 2; i <= NF; i++) { if (after && $i == n) ok = 1; if ($i == ":") after = 1 } }
      END { exit !ok }' "$TABLE" || { echo "browser-tests: no change selects $n and it is not in the core ($TABLE)" >&2; bad=1; }
  done <<<"$listed"
  # A path that is gone would let its tests go unselected without a word.
  set -f
  while read -r line; do
    for pattern in $line; do
      pattern="${pattern#!}"
      [[ -n "$(git ls-files --cached --others --exclude-standard -- "$pattern" | sed -n 1p)" ]] \
        || { echo "browser-tests: no file matches $pattern ($TABLE)" >&2; bad=1; }
    done
  done <<<"$(sed -nE 's/^(when|sign-in) (.*) : .*/\2/p' "$TABLE")"
  # What selects a test of the line "sign-in" must be in that line, or a wide change would leave the test out.
  local tests signs
  signs=" $(sed -n 's/^sign-in .* : //p' "$TABLE") "
  WHEN="$(sed -n 's/^when //p' "$TABLE")"
  while read -r line; do
    tests=""
    for n in ${line#* : }; do [[ "$signs" != *" $n "* ]] || tests+=" $n"; done
    [[ -n "$tests" ]] || continue
    for pattern in ${line%% : *}; do
      in_sign_in_line "$pattern" || { echo "browser-tests: $pattern selects$tests, but the line sign-in does not cover it ($TABLE)" >&2; bad=1; }
    done
  done <<<"$WHEN"
  for pattern in $(sed -n 's/^sign-in \(.*\) : .*/\1/p' "$TABLE"); do
    [[ "$pattern" == !* ]] || continue
    tests=" $(tests_for "${pattern#!}") "
    [[ "$tests" != " else " ]] || { echo "browser-tests: $pattern in the line sign-in has no when line of its own ($TABLE)" >&2; bad=1; }
    for n in $signs; do
      [[ "$tests" != *" $n "* ]] || { echo "browser-tests: $pattern in the line sign-in, but its when line selects $n ($TABLE)" >&2; bad=1; }
    done
  done
  set +f
  local in_workflow
  in_workflow="$(grep -oE 'browser-[0-9]+' "$WORKFLOW" | sort -u || true)"
  [[ "$in_workflow" == "$(jobs_used)" ]] || {
    echo "browser-tests: the browser jobs in $WORKFLOW ($(echo $in_workflow)) and in $TABLE ($(echo $(jobs_used))) differ" >&2
    bad=1
  }
  ((bad == 0)) || exit 1
  echo "browser-tests: ok ($(echo "$files" | grep -c .) files)"
}

# The tests that a changed file selects: names, none, or else (no line knows the file).
tests_for() { # <path>
  local line pattern
  if [[ "$1" == frontend/tests/*.spec.ts ]]; then
    line="$(basename "$1" .spec.ts)"
    if [[ -f "$1" ]]; then echo "$line"; else echo none; fi
    return
  fi
  while read -r line; do
    for pattern in ${line%% : *}; do
      # shellcheck disable=SC2254 # it is a pattern
      case "$1" in $pattern) echo "${line#* : }"; return ;; esac
    done
  done <<<"$WHEN"
  echo else
}

# Whether the line "sign-in" names the path (or covers the pattern) and no "!" in it takes it away.
in_sign_in_line() { # <path or pattern>
  local pattern found=1
  for pattern in $(sed -n 's/^sign-in \(.*\) : .*/\1/p' "$TABLE"); do
    # shellcheck disable=SC2254 # it is a pattern
    case "$1" in ${pattern#!}) [[ "$pattern" != !* ]] || return 1; found=0 ;; esac
  done
  return "$found"
}

# Whether a changed file is about sign-in or access. Nearly every release changes some files for other reasons: their
# content decides, and whatever is not clearly harmless counts.
is_sign_in() { # <path> <ref>
  local changed
  case "$1" in
    backend/migrations/*)
      [[ -f "$1" ]] || return 0
      { cat "$1"; git show "$2:$1" 2>/dev/null || true; } \
        | grep -ciE 'user|session|totp|oidc|invitation|member|login|password|token|secret|credential|recovery|first_run|instance_settings' >/dev/null ;;
    backend/crates/gefuel/src/api/mod.rs|backend/crates/gefuel/src/db/mod.rs|backend/crates/gefuel/src/lib.rs)
      changed="$(git diff --no-ext-diff --no-color -U0 "$2" -- "$1" | sed '1,/^+++ /d')"
      [[ -n "$changed" ]] || return 0
      # The routes for everybody and for admins, by the function git names after the place.
      grep -E '^@@' <<<"$changed" | grep -cE 'fn (public|admin)' >/dev/null && return 0
      changed="$(grep -E '^[+-]' <<<"$changed" || true)"
      grep -cvE '^[+-][[:space:]]*((pub(\([a-z]+\))? )?mod [a-z_]+;|\.routes\(routes!\([a-z_:, ]+\)\)|//.*)?$' <<<"$changed" >/dev/null && return 0
      grep -ciE 'access|admin|auth|client_ip|config|csrf|first_run|guard|instance|invit|login|me::|member|mod me;|oidc|password|policy|public|sealed|secret|security|session|sharing|token|totp|user' <<<"$changed" >/dev/null ;;
    *) in_sign_in_line "$1" ;;
  esac
}

# The source files that use the texts changed since <ref>; "? <text>" when that cannot be told.
text_users() { # <ref>
  local changed key users
  changed="$(git diff -U0 "$1" -- frontend/messages | grep -E '^[+-]' | grep -vE '^(\+\+\+|---) ' || true)"
  # Only lines <tab>"key": "text" can be told apart.
  if grep -qvE $'^[+-]\t"[A-Za-z0-9_]+": ".*",?$' <<<"$changed"; then echo '?'; return; fi
  while read -r key; do
    users="$(grep -rlw --include='*.svelte' --include='*.ts' --exclude='*.test.ts' --exclude-dir=paraglide -e "$key" frontend/src || true)"
    if [[ -n "$users" ]]; then echo "$users"
    # Not used by name: put together at run time, unless the text is gone from the files.
    elif grep -rq "\"$key\":" frontend/messages; then echo "? $key"; fi
  done <<<"$(sed -E 's/^.."([A-Za-z0-9_]+)".*/\1/' <<<"$changed" | sort -u)" | sort -u
}

# Every release changes Gefuel's own version in these files. Whether nothing else changed there since <ref>, not
# even the version of a dependency.
only_version() { # <path> <ref>
  local blank='/^\[workspace\.package\]/ || /name"? *[=:] *"gefuel/ {own = 1}
    own && /^[ \t]*"?version"? *[=:]/ {print "version"; own = 0; next} {print}'
  case "$1" in
    backend/Cargo.toml|backend/Cargo.lock|frontend/package.json|frontend/package-lock.json) ;;
    *) return 1 ;;
  esac
  [[ -f "$1" ]] && cmp -s <(git show "$2:$1" 2>/dev/null | awk "$blank") <(awk "$blank" "$1")
}

cmd_short() {
  local ref="${1:-origin/main}" files="" file tests n picked=" " unknown="" changed=" " dropped sign_in="" kept
  WHEN="$(sed -n 's/^when //p' "$TABLE")"
  set -f # the patterns are not for the files here
  if ! git rev-parse -q --verify "$ref^{commit}" >/dev/null; then
    unknown="there is no $ref to compare with"
  else
    # Both names of a moved file; tracked files as they are now, and new ones.
    files="$({ git diff --name-only --no-renames "$ref"; git ls-files --others --exclude-standard; } | sort -u)"
    if grep -q '^frontend/messages/' <<<"$files"; then
      files="$({ grep -v '^frontend/messages/' <<<"$files" || true; text_users "$ref"; } | sort -u)"
    fi
  fi
  while read -r file; do
    [[ -n "$file" ]] || continue
    if [[ "$file" == '?'* ]]; then
      unknown="changed texts whose use is not clear"
      # Any of them may belong to signing in, unless its name says where it belongs.
      [[ "$file" =~ $ELSEWHERE ]] || sign_in="${sign_in:-a changed text whose use is not clear${file#?}}"
      continue
    fi
    tests="$(tests_for "$file")"
    [[ "$file" != frontend/tests/*.spec.ts || "$tests" == none ]] || changed+="$tests "
    if [[ "$tests" == else ]] && only_version "$file" "$ref"; then continue; fi
    if [[ -z "$sign_in" ]] && is_sign_in "$file" "$ref"; then sign_in="$file"; fi
    case "$tests" in
      none) ;;
      else) unknown="${unknown:-$file is not in the table}" ;;
      *) for n in $tests; do
          [[ "$picked" == *" $n "* ]] || { picked+="$n "; echo "  $n: $file" >&2; }
        done ;;
    esac
  done <<<"$files"
  tests="$(sed -n 's/^else //p' "$TABLE")"
  if (($(wc -w <<<"$picked") > MANY)); then
    if [[ -n "$sign_in" ]]; then
      echo "  sign-in and access, all of it: $sign_in" >&2
    else
      kept=""
      for n in $tests; do [[ " $(sed -n 's/^sign-in .* : //p' "$TABLE") " == *" $n "* ]] || kept+="$n "; done
      tests="${kept% }"
    fi
    echo "  that is a wide change: instead only the changed test files, and $tests" >&2
    dropped=""
    for n in $picked; do [[ " $changed$tests $(core | sed 's/:.*$//' | tr '\n' ' ') " == *" $n "* ]] || dropped+="$(at_size "$n")|"; done
    # Each on its own size: one that does not exist for a file would select nothing, without a word.
    [[ -z "$dropped" ]] || echo "  touched, but only run on GitHub; before a release: E2E_ONLY='^(${dropped%|})\$' ./dev e2e" >&2
    picked="$changed$tests "
  elif [[ -n "$unknown" ]]; then
    echo "  $tests: $unknown" >&2
    picked+="$tests "
  fi
  # What changed comes first: it is the most likely to fail.
  { for n in $picked; do at_size "$n"; done; core; } | awk '!seen[$0]++'
}

# A test file that has passed in slow mode need not again until it changes: the mode finds tests that depend on the moment. (What the
# app does on a slow day is for the weekly run.) One line per file and content, kept beside the record of the short check.
slow_record() { echo "$(git rev-parse --git-common-dir)/gefuel-slow-ok"; }
slow_line() { echo "$1 $(git hash-object "frontend/tests/$1.spec.ts")"; } # <file>

not_slow_yet() { # paths on stdin
  local path name
  while IFS= read -r path; do
    [[ -n "$path" ]] || continue
    name="$(basename "$path" .spec.ts)"
    if grep -qxF "$(slow_line "$name")" "$(slow_record)" 2>/dev/null; then
      echo "  $name passed in slow mode as it is: not again" >&2
    else
      echo "$path"
    fi
  done
}

cmd_slow_ok() { # <file>
  local record line
  record="$(slow_record)" line="$(slow_line "$1")"
  { [[ ! -f "$record" ]] || { grep -vxF "$line" "$record" || true; } | tail -n 99; echo "$line"; } > "$record.$$" # two installs can be at it
  mv "$record.$$" "$record"
}

cmd_changed() {
  local ref="${1:-origin/main}" found
  git rev-parse -q --verify "$ref^{commit}" >/dev/null || return 0
  found="$({ git diff --name-only --no-renames --diff-filter=d "$ref" -- 'frontend/tests/*.spec.ts'
    git ls-files --others --exclude-standard -- 'frontend/tests/*.spec.ts'; } | sort -u)"
  found="$(not_slow_yet <<<"$found")"
  [[ -n "$found" ]] || return 0
  if (($(wc -l <<<"$found") > SLOW_MOST)); then
    echo "  many changed test files: none of them in slow mode (E2E_SLOW=<number> ./dev e2e does it)" >&2
    return 0
  fi
  sed -e 's|^frontend/tests/||' -e 's|\.spec\.ts$||' <<<"$found"
}

cmd_left_out() { # <list>
  local some sizes
  some="$(comm -23 <(names | sort) <(sed 's/:.*$//' <<<"$1" | sort -u) | tr '\n' ' ')"
  [[ -z "$some" ]] || echo "  not at all: $some"
  sizes="$(grep -v ':phone-small$' <<<"$1" | tr '\n' ' ' || true)"
  echo "  on phone-large, desktop and phone-landscape: every file${sizes:+, except $sizes}"
  echo "  They run on GitHub after the push (checks: $(echo $(jobs_used))), or here with ./dev ci --full."
}

cmd_times() { # <log> [files]
  # "  ✓  1 [phone-small] › tests/flow.spec.ts:5:1 › title (14.1s)"; the time is ms, s or m.
  sed -nE 's/^ +[^ ]+ +[0-9]+ \[([a-z-]+)\] [^ ]{1,3} (tests\/)?([a-z0-9-]+)\.spec\.ts:[0-9:]+ [^ ]{1,3} (.*) \(([0-9.]+)(ms|s|m)\)$/\5|\6|\3|\1|\4/p' "$1" \
    | awk -F'|' '{ t = $1; if ($2 == "ms") t /= 1000; if ($2 == "m") t *= 60
        printf "%.1f|%s|%s|%s\n", t, $3, $4, $5 }' | sort -t'|' -k1,1 -rn | awk -F'|' -v files="${2:-}" '
      NR == 1 { print "  slowest tests:" }
      NR <= 5 { printf "  %6.1f s  %s on %s: %s\n", $1, $2, $3, $4 }
      { sum[$2] += $1 }
      END {
        if (NR == 0 || files == "") exit
        print "  time per file, without the start of its install:"
        for (n in sum) printf "  %6.0f s  %s\n", sum[n], n | "sort -rn"
      }'
}

cmd="${1:-}"
[[ $# -eq 0 ]] || shift
case "$cmd" in
  check) cmd_check ;;
  short) cmd_short "$@" ;;
  changed) cmd_changed "$@" ;;
  slow-ok) cmd_slow_ok "$1" ;;
  full) names | on_all_sizes ;;
  job)
    [[ -n "${1:-}" ]] && grep -qx "$1" <<<"$(jobs_used)" || die "no such job: ${1:-} (known: $(echo $(jobs_used)))"
    awk -v job="$1" '$1 == "test" && $3 == job {print $2}' "$TABLE" | on_all_sizes ;;
  left-out) cmd_left_out "$1" ;;
  times) cmd_times "$@" ;;
  *) sed -n '2,/^set /{/^set /d;s/^# \{0,1\}//p;}' "${BASH_SOURCE[0]}" >&2; exit 2 ;;
esac
