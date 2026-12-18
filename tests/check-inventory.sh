#!/usr/bin/env bash
# Compare the declaration with both the complete lock and actual init plan.
set -euo pipefail
root=$1
plan=$2
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
# Direct product inputs must cover the entire transitive Phenix inventory.
# Resolve aliases such as phenix-ai-nvim through their GitHub repository names.
jq -er '
  .nodes as $nodes | $nodes[.root].inputs | to_entries[]
  | select(.key | startswith("phenix-")) | $nodes[.value].locked.repo
' "$root/flake.lock" | sort -u >"$tmp/expected"
jq -er --slurpfile policy "$root/.stitch-workspace.json" '
  .nodes[].locked | select(.owner == $policy[0].owner and (.repo | startswith("phenix-")))
  | if .type == "github" and (.rev | test("^[0-9a-f]{40}$"))
    then .repo else error("unlocked provider") end
' "$root/flake.lock" | sort >"$tmp/locked"
# Preserve duplicates. Stitch itself coalesces repeated repository names.
diff -u "$tmp/expected" "$tmp/locked"
sed -n 's/: would clone into .*//p' "$plan" | sort >"$tmp/planned"
diff -u "$tmp/expected" "$tmp/planned"
