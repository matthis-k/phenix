#!/usr/bin/env bash
set -eu
check="$PWD/tests/check-boundary.sh"
fixture=$(mktemp -d)
trap 'rm -rf "$fixture"' EXIT
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE
cd "$fixture"
git init -q
mkdir -p docs/history
echo phenix-'opencode' >docs/history/migration.md
echo clean >README.md
git add .
bash "$check"

for name in te'nd' phenix-te'nd' sti'tch' phenix-sti'tch' phenix-agent-'harness' phenix-'opencode' pi-'src' phenix-'conductor' phenix-'harness' phenix-'tools' phenix-'packages'; do
  echo "$name" >README.md
  status=0
  bash "$check" >matches || status=$?
  [[ $status == 1 ]] && grep -Fq "README.md:1:$name" matches || {
    echo "Failed to reject $name" >&2
    exit 1
  }
done

# A broken Git invocation must not look like a clean scan.
status=0
GIT_DIR="$fixture/missing" bash "$check" 2>/dev/null || status=$?
[[ $status -gt 1 ]]
