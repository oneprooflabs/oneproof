#!/bin/sh
# Check the message of every commit up to a revision.
# Usage: scripts/check-commits.sh [revision]
set -eu
cd "$(dirname "$0")/.."
failed=0

for commit in $(git rev-list --no-merges "${1:-HEAD}"); do
  git log -1 --format=%B "$commit" | .githooks/commit-msg /dev/stdin || {
    git log -1 --format='in %h %s' "$commit" >&2
    failed=1
  }
done
exit $failed
