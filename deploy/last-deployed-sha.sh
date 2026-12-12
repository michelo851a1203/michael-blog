#!/usr/bin/env bash
# Prints the commit of the newest successful GitHub "production" deployment (the CI deploy job),
# or nothing if there is none. S3 holds content/ exactly as of that commit, so it is the base
# that deploy/sync-content.sh diffs against. Needs `gh` with deployments:read on the repo.
set -euo pipefail
repo=${GITHUB_REPOSITORY:-'{owner}/{repo}'}

deployments=$(gh api "repos/$repo/deployments?environment=production&per_page=50" --jq '.[] | "\(.id) \(.sha)"')
while read -r id sha; do
  [ -n "$id" ] || continue
  # Statuses come newest first. A successful deployment turns "inactive" once a newer one succeeds.
  state=$(gh api "repos/$repo/deployments/$id/statuses?per_page=1" --jq '.[0].state // ""')
  case "$state" in
    success | inactive) echo "$sha"; exit 0 ;;
  esac
done <<<"$deployments"
