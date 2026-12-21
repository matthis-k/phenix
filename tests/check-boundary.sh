#!/usr/bin/env bash
set -eu

for file in phenix-module.nix phenix-wrappers.nix phenix-helpers.nix; do
  if [[ -e "$file" ]]; then
    echo "Unexpected root implementation: $file" >&2
    exit 1
  fi
done

# git grep returns 1 for no matches. A search error must also fail the gate.
reject_matches() {
  if git grep -nI "$@" -- . ':(exclude)docs/history/**'; then
    exit 1
  else
    status=$?
    if [[ $status != 1 ]]; then
      exit "$status"
    fi
  fi
}

# Split the strings so this scanner and its fixtures can scan themselves.
reject_matches -iE '(^|[^[:alnum:]_-])(phenix-)?te''nd([^[:alnum:]_-]|$)'
reject_matches -iE '(^|[^[:alnum:]_-])stit''ch([^[:alnum:]_-]|$)'
for retired in phenix-agent-'harness' phenix-'opencode' pi-'src' phenix-'conductor' phenix-'harness' phenix-'sti''tch' phenix-'tools' phenix-'packages'; do
  reject_matches -F "$retired"
done
