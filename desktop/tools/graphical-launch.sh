if [[ $# -eq 0 ]]; then
    printf '%s\n' 'usage: phenix-graphical-launch COMMAND [ARG...]' >&2
    exit 2
fi

if uwsm check is-active >/dev/null 2>&1; then
    exec uwsm app -- "$@"
fi

# Running the standalone shell outside a UWSM-managed compositor must not
# depend on a graphical slice that doesn't exist.
exec "$@"
