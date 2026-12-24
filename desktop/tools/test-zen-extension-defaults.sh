#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
HELPER="$ROOT/configs/zen/enable-managed-extensions.sh"
JQ="${JQ:-jq}"

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

fail() {
  echo "FAIL: $*" >&2
  exit 1
}

run_helper() {
  PROFILE_DIR="$1" JQ="$JQ" bash "$HELPER"
}

# Fresh profile: record managed IDs before Firefox creates extensions.json.
fresh="$tmp/fresh"
mkdir -p "$fresh/extensions"
ln -s /nix/store/fake-bitwarden.xpi "$fresh/extensions/bitwarden@example.xpi"
ln -s /nix/store/fake-ublock.xpi "$fresh/extensions/ublock@example.xpi"
touch "$fresh/extensions/manual@example.xpi"
run_helper "$fresh"
[ ! -e "$fresh/extensions.json" ] || fail "fresh run created extensions.json"
expected="$(printf '%s\n' bitwarden@example ublock@example | LC_ALL=C sort)"
[ "$(cat "$fresh/zen-extensions-nix-managed")" = "$expected" ] ||
  fail "fresh marker missing managed IDs"

# Existing profile: enable only managed app-profile addons disabled by the user bit.
existing="$tmp/existing"
mkdir -p "$existing/extensions"
ln -s /nix/store/fake-bitwarden.xpi "$existing/extensions/bitwarden@example.xpi"
ln -s /nix/store/fake-ublock.xpi "$existing/extensions/ublock@example.xpi"
ln -s /nix/store/fake-blocked.xpi "$existing/extensions/blocked@example.xpi"
touch "$existing/extensions/manual@example.xpi"
cat > "$existing/extensions.json" <<'JSON'
{
  "schemaVersion": 37,
  "addons": [
    {"id": "bitwarden@example", "location": "app-profile", "active": false, "userDisabled": true, "appDisabled": false, "softDisabled": false},
    {"id": "ublock@example", "location": "app-profile", "active": false, "userDisabled": true, "appDisabled": false, "softDisabled": true},
    {"id": "blocked@example", "location": "app-profile", "active": false, "userDisabled": true, "appDisabled": true, "softDisabled": false},
    {"id": "manual@example", "location": "app-profile", "active": false, "userDisabled": true, "appDisabled": false, "softDisabled": false},
    {"id": "other@example", "location": "app-profile", "active": false, "userDisabled": true, "appDisabled": false, "softDisabled": false}
  ]
}
JSON
run_helper "$existing"
assert_addon() {
  local id="$1" expected="$2"
  local actual
  actual="$("$JQ" -r --arg id "$id" '.addons[] | select(.id == $id) |
    [.active, .userDisabled, .softDisabled] | @tsv' "$existing/extensions.json")"
  [ "$actual" = "$expected" ] || fail "$id expected '$expected', got '$actual'"
}
assert_addon bitwarden@example $'true\tfalse\tfalse'
assert_addon ublock@example $'true\tfalse\tfalse'
assert_addon blocked@example $'false\ttrue\tfalse'
assert_addon manual@example $'false\ttrue\tfalse'
assert_addon other@example $'false\ttrue\tfalse'
expected="$(printf '%s\n' bitwarden@example ublock@example blocked@example | LC_ALL=C sort)"
[ "$(cat "$existing/zen-extensions-nix-managed")" = "$expected" ] ||
  fail "existing marker wrong"

# A later deliberate disable must survive the next activation.
"$JQ" '(.addons[] | select(.id == "bitwarden@example")) |= (.userDisabled = true | .active = false)' \
  "$existing/extensions.json" > "$existing/extensions.tmp"
mv "$existing/extensions.tmp" "$existing/extensions.json"
run_helper "$existing"
assert_addon bitwarden@example $'false\ttrue\tfalse'

# Invalid state is left untouched and reported as a failure.
bad="$tmp/bad"
mkdir -p "$bad/extensions"
ln -s /nix/store/fake.xpi "$bad/extensions/bad@example.xpi"
printf 'not json' > "$bad/extensions.json"
if run_helper "$bad" 2>/dev/null; then
  fail "invalid extensions.json should fail"
fi
[ "$(cat "$bad/extensions.json")" = "not json" ] || fail "invalid state was modified"

echo "PASS: zen managed extension defaults"
