#!/usr/bin/env bash
# May this commit be released? Only if the full check on GitHub (.github/workflows/checks.yml)
# was green for exactly this commit. Run by release.yml before anything is built.
#
#   scripts/release-gate.sh <full commit SHA>     (needs gh and GH_TOKEN with actions: read)
#
# - The newest run started by a push or by hand counts, with its newest attempt. The weekly run
#   does not: it tests with other settings.
# - The run as a whole must be green, and so must its last job, "full check", which is green only
#   if all the others are.
# - A tag pushed together with main comes while the checks still run: wait for them, at most
#   RELEASE_WAIT_MIN minutes. Anything else that is not green is refused at once.
# - If GitHub cannot be asked, the answer is no.
set -euo pipefail

sha="${1:?usage: scripts/release-gate.sh <full commit SHA>}"
repo="${GITHUB_REPOSITORY:?GITHUB_REPOSITORY is not set}"
last_job="full check"
wait_s=$((${RELEASE_WAIT_MIN:-90} * 60))
appear_s=$((${RELEASE_APPEAR_MIN:-10} * 60)) # a run shows up some seconds after the push
poll_s="${RELEASE_POLL_S:-30}"

refuse() { # <what> <what to do>
  echo "::error title=Not released::$1 $2"
  exit 1
}
again="Then start this release again (Re-run failed jobs)."

newest_run() {
  gh api --method GET "repos/$repo/actions/workflows/checks.yml/runs" -f "head_sha=$sha" -F per_page=100 --jq '
    [.workflow_runs[] | select(.event == "push" or .event == "workflow_dispatch")]
    | sort_by(.created_at) | last // empty | "\(.id) \(.status) \(.conclusion) \(.html_url)"'
}

last_job_result() { # <run id>
  gh api --method GET "repos/$repo/actions/runs/$1/jobs" -f filter=latest -F per_page=100 --jq "
    [.jobs[] | select(.name == \"$last_job\") | .conclusion] | first // \"missing\""
}

SECONDS=0
said=""
while true; do
  known=1
  run="$(newest_run)" || known=0
  read -r id status conclusion url <<<"$run" || true
  if ((known == 0)); then
    now="GitHub did not answer; trying again"
  elif [[ -z "$run" ]]; then
    now="no run of the checks for $sha yet"
    ((SECONDS < appear_s)) || refuse "The checks never ran for commit $sha." \
      "Only the last commit of a push is checked. Start the workflow \"checks\" by hand for this tag and wait until it is green. $again"
  elif [[ "$status" != completed ]]; then
    now="the checks are still running: $url"
  elif [[ "$conclusion" == success ]]; then
    result="$(last_job_result "$id")" || result=unknown
    if [[ "$result" == success ]]; then
      echo "The full check of $sha is green: $url"
      exit 0
    fi
    [[ "$result" == unknown ]] || refuse "The checks ran without a green job \"$last_job\" ($result): $url" \
      "The tagged commit's checks.yml must have that job."
    now="GitHub did not answer; trying again"
  else
    refuse "The full check of commit $sha is not green ($conclusion): $url" \
      "If the code is at fault: delete the tag (nothing was published), fix it on main and tag the new commit. If not (a runner or the network): re-run the failed jobs there until it is green. $again"
  fi
  ((SECONDS < wait_s)) || refuse "Gave up after $((SECONDS / 60)) minutes: $now." "Wait until the checks are green. $again"
  [[ "$now" == "$said" ]] || echo "Waiting: $now"
  said="$now"
  sleep "$poll_s"
done
