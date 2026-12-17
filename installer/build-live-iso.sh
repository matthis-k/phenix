#!/usr/bin/env bash
# Executed by the flake app with pinned runtime dependencies.
set -euo pipefail
umask 077

mode=keyless
key_file=/var/lib/sops-nix/key.txt
output=
while (( $# )); do
    case "$1" in
        --keyed) mode=keyed; shift ;;
        --keyless) mode=keyless; shift ;;
        --key-file) key_file="$2"; shift 2 ;;
        --output) output="$2"; shift 2 ;;
        *) printf 'Usage: build-live-iso [--keyed|--keyless] [--key-file FILE] [--output ISO]\n' >&2; exit 2 ;;
    esac
done
if [[ -z "$output" ]]; then
    output="phenix-live-x86_64-$mode.iso"
fi
output=$(realpath -m -- "$output")
if [[ -e "$output" || -L "$output" ]]; then
    printf 'Refusing to overwrite %s\n' "$output" >&2
    exit 1
fi

# Build the public, keyless image first. Never pass an identity to Nix.
base=$(nix build --accept-flake-config --no-update-lock-file --no-write-lock-file --no-link --print-out-paths \
    "path:$PHENIX_ISO_FLAKE#live-iso")
iso="$base/iso/phenix-live-x86_64.iso"
test -f "$iso"
work=$(mktemp -d -- "$(dirname "$output")/.phenix-iso.XXXXXXXX")
cleanup() {
    if [[ -d "$work/gnupg" ]]; then
        gpgconf --homedir "$work/gnupg" --kill gpg-agent >/dev/null 2>&1 || true
    fi
    rm -rf -- "$work"
}
trap cleanup EXIT
if [[ "$mode" == keyless ]]; then
    cp --reflink=auto -- "$iso" "$work/image.iso"
else
    # This password protects the portable copy, not the installed root.
    if [[ ! -r "$key_file" ]]; then
        sudo -v
        sudo test -s "$key_file"
    else
        test -s "$key_file"
    fi
    read -r -s -p 'New ISO transport passphrase (at least 16 characters): ' pass </dev/tty
    printf '\n' >&2
    read -r -s -p 'Repeat ISO transport passphrase: ' confirm </dev/tty
    printf '\n' >&2
    if [[ "$pass" != "$confirm" || ${#pass} -lt 16 ]]; then
        printf 'Passphrases must match and be at least 16 characters.\n' >&2
        exit 1
    fi
    mkdir -m 700 "$work/gnupg"
    read_identity() {
        if [[ -r "$key_file" ]]; then
            cat -- "$key_file"
        else
            sudo -n cat -- "$key_file"
        fi
    }
    # The plaintext identity is only streamed through a pipe. It is not a
    # flake input, build argument, environment variable or temporary file.
    read_identity | gpg --no-options --homedir "$work/gnupg" \
        --batch --pinentry-mode loopback --no-symkey-cache \
        --passphrase-fd 3 --symmetric --cipher-algo AES256 \
        --s2k-mode 3 --s2k-digest-algo SHA256 \
        --output "$work/identity.gpg" 3<<<"$pass"
    unset pass confirm
    test -s "$work/identity.gpg"
    # Preserve the source ISO's boot equipment. The overlay contains only
    # ciphertext and is assembled outside the Nix store.
    xorriso -abort_on FAILURE -indev "$iso" -outdev "$work/image.iso" \
        -map "$work/identity.gpg" /phenix/identity.gpg \
        -boot_image any replay -commit -end
fi
# Verify the final image, including the keyed xorriso rewrite, before
# publishing it. Pseudo-file output decompresses all file data without
# storing a second, expanded copy of the Nix store.
printf 'Verifying embedded SquashFS data...\n' >&2
xorriso -abort_on FAILURE -osirrox on -indev "$work/image.iso" \
    -extract /nix-store.squashfs "$work/nix-store.squashfs" -end
unsquashfs -strict-errors -no-progress -processors 4 -pf - \
    "$work/nix-store.squashfs" >/dev/null
rm -- "$work/nix-store.squashfs"
chmod 600 "$work/image.iso"
# Same filesystem; hard-link publication refuses an existing destination.
ln -- "$work/image.iso" "$output"
printf '%s\n' "$output"
