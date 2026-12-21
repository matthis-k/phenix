set -euo pipefail

: "${PROFILE_DIR:?}"
: "${JQ:?}"

EXTENSIONS_DIR="$PROFILE_DIR/extensions"
STATE_FILE="$PROFILE_DIR/extensions.json"
MARKER_FILE="$PROFILE_DIR/zen-extensions-nix-managed"

[ -d "$EXTENSIONS_DIR" ] || exit 0

declare -a managed_ids=()
shopt -s nullglob
for link in "$EXTENSIONS_DIR"/*.xpi; do
  [ -L "$link" ] || continue
  case "$(readlink "$link")" in
    /nix/store/*)
      managed_ids+=("$(basename "$link" .xpi)")
      ;;
  esac
done
[ "${#managed_ids[@]}" -gt 0 ] || exit 0

touch "$MARKER_FILE"
declare -a pending=()
for id in "${managed_ids[@]}"; do
  grep -Fxq -- "$id" "$MARKER_FILE" || pending+=("$id")
done
[ "${#pending[@]}" -gt 0 ] || exit 0

mark_pending() {
  {
    cat "$MARKER_FILE"
    printf '%s\n' "${pending[@]}"
  } | LC_ALL=C sort -u > "$MARKER_FILE.tmp"
  mv "$MARKER_FILE.tmp" "$MARKER_FILE"
}

if [ ! -f "$STATE_FILE" ]; then
  mark_pending
  exit 0
fi

if ! "$JQ" -e '.addons | type == "array"' "$STATE_FILE" >/dev/null 2>&1; then
  echo "zen-extensions: invalid $STATE_FILE; leaving it unchanged" >&2
  exit 1
fi

STATE_TMP="$(mktemp)"
BACKUP_FILE="$STATE_FILE.phenix-backup"
trap 'rm -f "$STATE_TMP"' EXIT

PENDING_JSON="$(printf '%s\n' "${pending[@]}" | "$JQ" -R . | "$JQ" -s -c .)"
"$JQ" --argjson ids "$PENDING_JSON" '
  .addons |= map(
    if (.id as $id | $ids | index($id) != null)
      and (.location // "") == "app-profile"
      and (.userDisabled // false) == true
      and (.appDisabled // false) == false
    then .userDisabled = false | .active = true | .softDisabled = false
    else . end
  )
' "$STATE_FILE" > "$STATE_TMP" || {
  echo "zen-extensions: failed to update $STATE_FILE" >&2
  exit 1
}

if [ ! -s "$STATE_TMP" ]; then
  echo "zen-extensions: updated $STATE_FILE is empty; leaving it unchanged" >&2
  exit 1
fi

if ! cmp -s "$STATE_FILE" "$STATE_TMP"; then
  cp "$STATE_FILE" "$BACKUP_FILE"
  if mv "$STATE_TMP" "$STATE_FILE"; then
    rm -f "$BACKUP_FILE"
  else
    mv "$BACKUP_FILE" "$STATE_FILE"
    exit 1
  fi
fi

mark_pending
