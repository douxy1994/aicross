#!/usr/bin/env bash
# Checks a merged skill before it may reach main. Exit 0 only when all pass.
# Writes a summary to .skill-sync-work/check.log.
set -uo pipefail

WORK=.skill-sync-work
LOG="$WORK/check.log"
mkdir -p "$WORK"
: > "$LOG"
status=0

note() { echo "$*" | tee -a "$LOG"; }

if markers=$(git grep --untracked -nE '^(<<<<<<<|>>>>>>>)( |$)' -- skills/ai-cross skill-bundle/ai-cross); then
  note "FAIL conflict markers remain:"
  note "$markers"
  status=1
fi

bundle_hash() {
  (cd skill-bundle/ai-cross && find . -type f ! -path '*/__pycache__/*' -print0 | sort -z | xargs -0 sha256sum)
}
before=$(bundle_hash)
python3 scripts/sync-skill.py >/dev/null
after=$(bundle_hash)
if [ "$before" != "$after" ]; then
  note "FAIL skill-bundle/ai-cross did not match skills/ai-cross; scripts/sync-skill.py changed:"
  note "$(diff <(echo "$before") <(echo "$after") | grep -E '^[<>]' | awk '{print $1, $3}' | sort -u -k2)"
  status=1
else
  note "PASS skill-bundle/ai-cross matches skills/ai-cross"
fi

run_tests() { # $1 label, $2 skill dir holding tests/
  if out=$(cd "$2" && python3 -m unittest discover -s tests 2>&1); then
    note "PASS $1: $(echo "$out" | grep -E '^Ran ')"
  else
    note "FAIL $1:"
    note "$(echo "$out" | grep -E '^(FAIL|ERROR):|^Ran |^FAILED' )"
    echo "$out" > "$WORK/$(echo "$1" | tr ' ' '-').log"
    status=1
  fi
}

run_tests "merged tests" skills/ai-cross
BASELINE="${RUNNER_TEMP:-/nonexistent}/skill-baseline/ai-cross"
if [ -d "$BASELINE/tests" ]; then
  run_tests "fork baseline tests" "$BASELINE"
fi
exit $status
