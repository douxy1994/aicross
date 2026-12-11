#!/usr/bin/env bash
# Apply upstream changes to skill-bundle/ai-cross and skills/ai-cross since the
# recorded base commit, with a 3-way merge that keeps the fork's own edits.
# Writes outcome=none|applied|conflict (and base/upstream/short) to $GITHUB_OUTPUT.
set -euo pipefail

UPSTREAM=${UPSTREAM:-https://github.com/keros68/aicross.git}
BASE_FILE=.github/skill-sync/upstream-base
SKILL_PATHS=(skill-bundle/ai-cross skills/ai-cross)
WORK=.skill-sync-work
OUT=${GITHUB_OUTPUT:-/dev/stdout}

BASE=$(tr -d '[:space:]' < "$BASE_FILE")
git remote get-url upstream >/dev/null 2>&1 || git remote add upstream "$UPSTREAM"
git fetch --no-tags upstream main
HEAD_U=$(git rev-parse upstream/main)
echo "base=$BASE upstream=$HEAD_U"

rm -rf "$WORK"
mkdir -p "$WORK"
grep -qxF "/$WORK/" .git/info/exclude 2>/dev/null || echo "/$WORK/" >> .git/info/exclude

git diff --binary --full-index "$BASE" "$HEAD_U" -- "${SKILL_PATHS[@]}" > "$WORK/upstream.patch"
if [ ! -s "$WORK/upstream.patch" ]; then
  echo "Already up to date, nothing to sync."
  echo "outcome=none" >> "$OUT"
  exit 0
fi
git diff --stat "$BASE" "$HEAD_U" -- "${SKILL_PATHS[@]}"
git log --oneline "$BASE..$HEAD_U" -- "${SKILL_PATHS[@]}" > "$WORK/upstream-commits.txt" || true

# Keep the fork's current tests as a fixed contract: they are run again after
# the merge, so upstream cannot drop the fork's behaviour by editing tests.
# Stored outside the workspace so nothing in the merge step can edit them.
BASELINE="${RUNNER_TEMP:?}/skill-baseline/ai-cross"
rm -rf "$BASELINE"
mkdir -p "$BASELINE"
cp -R skills/ai-cross/tests "$BASELINE/tests"
for entry in skills/ai-cross/*; do
  name=$(basename "$entry")
  [ "$name" = tests ] || ln -s "$PWD/$entry" "$BASELINE/$name"
done

{
  echo "base=$BASE"
  echo "upstream=$HEAD_U"
  echo "short=$(git rev-parse --short "$HEAD_U")"
} >> "$OUT"

if git apply -3 --index "$WORK/upstream.patch" 2> "$WORK/apply.log"; then
  cat "$WORK/apply.log"
  echo "outcome=applied" >> "$OUT"
else
  cat "$WORK/apply.log"
  echo "outcome=conflict" >> "$OUT"
fi
