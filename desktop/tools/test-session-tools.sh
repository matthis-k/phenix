#!/usr/bin/env bash
# Test the entry scripts with deterministic logind/UWSM responses.
set -euo pipefail

tools="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
export PATH="$tmp:$PATH" PHENIX_FIXTURE="$tmp"
unset XDG_SESSION_ID

cat > "$tmp/loginctl" <<'STUB'
#!/usr/bin/env bash
case "$*" in
    "show-session auto --property=Id --value") echo 42 ;;
    "lock-session 42") touch "$PHENIX_FIXTURE/requested" ;;
    "show-session 42 --property=LockedHint --value")
        test -f "$PHENIX_FIXTURE/requested" || exit 4
        echo "${PHENIX_LOCK_HINT:-no}"
        ;;
    *) exit 4 ;;
esac
STUB
cat > "$tmp/uwsm" <<'STUB'
#!/usr/bin/env bash
if [[ "$*" == "check is-active" ]]; then
    [[ "${PHENIX_UWSM_ACTIVE:-0}" == 1 ]]
elif [[ "$1 $2" == "app --" ]]; then
    shift 2
    printf '%s\n' wrapped
    exec "$@"
else
    exit 4
fi
STUB
cat > "$tmp/sleep" <<'STUB'
#!/usr/bin/env bash
exit 0
STUB
chmod +x "$tmp/"{loginctl,uwsm,sleep}

PHENIX_LOCK_HINT=yes bash "$tools/lock-session.sh"
if PHENIX_LOCK_HINT=no bash "$tools/lock-session.sh" 2>"$tmp/error"; then
    echo "Missing locker must not report success" >&2
    exit 1
fi
grep -q 'did not confirm locking' "$tmp/error"
[[ "$(bash "$tools/graphical-launch.sh" printf '%s' 'two words')" == 'two words' ]]
[[ "$(PHENIX_UWSM_ACTIVE=1 bash "$tools/graphical-launch.sh" printf '%s' 'two words')" == $'wrapped\ntwo words' ]]
echo "Session tools: logind confirmation, missing locker, and UWSM/standalone argv passed"
