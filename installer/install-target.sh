#!/usr/bin/env bash
# Called by the Calamares NixOS job via pkexec. The Nix wrapper supplies
# NIXOS_INSTALL and the signed cache options in the cache_args array.
set -euo pipefail

encrypted=false
if [[ "${1:-}" == --encrypted-root ]]; then
    encrypted=true
    shift
fi
root=
args=("$@")
for ((i=0; i<${#args[@]}; i++)); do
    if [[ "${args[i]}" == --root ]]; then
        root="${args[i+1]:-}"
        break
    fi
done
if [[ -z "$root" || "$root" == / ]] || ! mountpoint -q -- "$root"; then
    printf 'Refusing installation: target is not a mounted root filesystem.\n' >&2
    exit 1
fi

swapdir=
swapfile=
swap_active=false
cleanup() {
    if [[ "$swap_active" == true ]]; then
        if ! swapoff -- "$swapfile"; then
            printf 'Temporary installer swap is still active: %s\n' "$swapfile" >&2
            return
        fi
    fi
    if [[ -n "$swapfile" ]]; then rm -f -- "$swapfile"; fi
    if [[ -n "$swapdir" ]]; then rmdir -- "$swapdir"; fi
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
mem_kib=$(awk '/^MemTotal:/ {print $2}' /proc/meminfo)
swap_kib=$(awk '/^SwapTotal:/ {print $2}' /proc/meminfo)
cores=4
if (( mem_kib < 12 * 1024 * 1024 )); then cores=2; fi

# Never put live-session memory (potentially containing credentials) on an
# unencrypted target. Keep the temporary file outside /etc/nixos and remove
# it before Calamares unmounts the target.
if [[ "$encrypted" == true && "$(findmnt -n -o FSTYPE --mountpoint "$root")" == btrfs ]] &&
   (( mem_kib < 24 * 1024 * 1024 && swap_kib < 8 * 1024 * 1024 )); then
    free_kib=$(df -Pk -- "$root" | awk 'NR==2 {print $4}')
    if (( free_kib >= 32 * 1024 * 1024 )); then
        swapdir=$(mktemp -d -- "$root/.phenix-install-swap.XXXXXXXX")
        swapfile="$swapdir/swapfile"
        if btrfs filesystem mkswapfile --size 16G "$swapfile" && swapon -- "$swapfile"; then
            swap_active=true
            printf 'Temporary encrypted-target swap enabled (16 GiB).\n' >&2
        else
            printf 'Could not enable temporary swap; continuing with two build cores.\n' >&2
            cores=2
        fi
    else
        cores=2
    fi
fi
if (( mem_kib < 24 * 1024 * 1024 && swap_kib < 8 * 1024 * 1024 )) &&
   [[ "$swap_active" != true ]]; then
    cores=2
fi
printf 'Installing with max-jobs=1, cores=%s, signed substitutes and source fallback.\n' "$cores" >&2
"$NIXOS_INSTALL" "$@" "${cache_args[@]}" --option max-jobs 1 --option cores "$cores" --option fallback true
