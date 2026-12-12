#!/usr/bin/env bash
# Publish content/ to S3 from git history, never from a listing of the bucket.
#
#   deploy/sync-content.sh [--dry-run] <bucket> <base-commit> [head-commit]
#   deploy/sync-content.sh [--dry-run] <bucket> --full [head-commit]
#
# With a base commit, `git diff base head -- content/` decides every request:
#   added / modified / type-changed  → PUT (the file as committed in head, not the working tree)
#   deleted                          → DELETE
#   renamed                          → DELETE old key + PUT new key (diff runs with --no-renames)
# Nothing else is touched, so a deploy with one edited post costs one PUT, and S3 is never listed.
# --full uploads every file tracked under content/ in head and deletes nothing: the recovery path
# for when the deployed commit is unknown (first deploy, rewritten history).
#
# Env: CONTENT_PREFIX  optional key prefix inside the bucket (the stack's ContentPrefix), e.g. "blog/"
set -euo pipefail

dry=false
if [ "${1:-}" = --dry-run ]; then dry=true; shift; fi
bucket=${1:?usage: sync-content.sh [--dry-run] <bucket> <base-commit|--full> [head-commit]}
base=${2:?missing base commit (or --full)}
head=${3:-HEAD}
prefix=${CONTENT_PREFIX:-}

cd "$(git rev-parse --show-toplevel)"
git rev-parse --verify --quiet "$head^{commit}" >/dev/null || { echo "unknown head commit: $head" >&2; exit 1; }

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

run() { if $dry; then echo "[dry-run] $*"; else "$@"; fi; }

skip() { case "${1##*/}" in .DS_Store | .gitkeep) return 0 ;; esac; return 1; }

put() { # $1 = path in repo (content/...)
  local path=$1 key="$prefix${1#content/}"
  skip "$path" && return 0
  # Export the committed blob under its own file name so the CLI guesses the right Content-Type.
  local dir="$tmp/$RANDOM$RANDOM"
  mkdir -p "$dir"
  git cat-file blob "$head:$path" >"$dir/${path##*/}"
  echo "PUT    $key"
  run aws s3 cp "$dir/${path##*/}" "s3://$bucket/$key" --only-show-errors
  rm -rf "$dir"
  puts=$((puts + 1))
}

del() {
  local path=$1 key="$prefix${1#content/}"
  skip "$path" && return 0
  echo "DELETE $key"
  run aws s3 rm "s3://$bucket/$key" --only-show-errors
  dels=$((dels + 1))
}

puts=0 dels=0
if [ "$base" = --full ]; then
  echo "Full upload of content/ at $(git rev-parse --short "$head") (no deletes)"
  while IFS= read -r -d '' path; do put "$path"; done < <(git ls-tree -r -z --name-only "$head" -- content/)
else
  git rev-parse --verify --quiet "$base^{commit}" >/dev/null || { echo "unknown base commit: $base" >&2; exit 1; }
  echo "content/ changes $(git rev-parse --short "$base")..$(git rev-parse --short "$head")"
  # -z output: status NUL path NUL (one path per entry, as renames are split by --no-renames).
  while IFS= read -r -d '' status && IFS= read -r -d '' path; do
    case "$status" in
      A* | M* | T*) put "$path" ;;
      D*) del "$path" ;;
      *) echo "unexpected status '$status' for $path" >&2; exit 1 ;;
    esac
  done < <(git diff --name-status --no-renames -z "$base" "$head" -- content/)
fi
echo "Done: $puts upload(s), $dels delete(s)$($dry && echo ' (dry run, nothing sent)')"
