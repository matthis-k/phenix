# Called as root by phenix-installer, before any partition changes.
set -euo pipefail
umask 077
unset PHENIX_INSTALLER_IDENTITY
payload=/iso/phenix/identity.gpg
work=$(mktemp -d /run/phenix-installer.XXXXXXXX)
cleanup() {
    if [[ -d "$work/gnupg" ]]; then
        gpgconf --homedir "$work/gnupg" --kill gpg-agent >/dev/null 2>&1 || true
    fi
    rm -rf -- "$work"
}
trap cleanup EXIT
if [[ -f "$payload" ]]; then
    mkdir -m 700 "$work/gnupg"
    gpg --no-options --homedir "$work/gnupg" \
        --batch --pinentry-mode loopback --no-symkey-cache \
        --passphrase-fd 0 --output "$work/key.txt" --decrypt "$payload"
    test -s "$work/key.txt"
    chmod 600 "$work/key.txt"
    export PHENIX_INSTALLER_IDENTITY="$work/key.txt"
fi
# The caller appends the actual Calamares invocation here.
