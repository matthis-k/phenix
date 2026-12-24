# A shell launched as a systemd user unit may not belong to a login session.
# logind's "auto" selects the caller's primary graphical session in that case.
session="$(loginctl show-session "${XDG_SESSION_ID:-auto}" --property=Id --value)"
if [[ -z "$session" ]]; then
    printf '%s\n' 'No graphical login session found.' >&2
    exit 1
fi

loginctl lock-session "$session"
for (( attempt = 0; attempt < 30; attempt++ )); do
    if [[ "$(loginctl show-session "$session" --property=LockedHint --value)" == yes ]]; then
        exit 0
    fi
    sleep 0.1
done

printf '%s\n' 'The session did not confirm locking. Check that a screen locker and an unlock method are configured.' >&2
exit 1
