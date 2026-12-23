#!/usr/bin/env bash
# Run from the root of the locked flake, without local input overrides.
set -euo pipefail
case "${1:-}" in
  agent|editor|shell|canvas)
    nix build --no-link --no-write-lock-file -L ".#checkpoint-$1"
    ;;
  hosts)
    for host in matthisk-desktop-phenix matthisk-laptop-phenix; do
      path=".#nixosConfigurations.$host.config"
      test "$(nix eval --no-write-lock-file --raw "$path.networking.hostName")" = "$host"
      nix build --no-link --no-write-lock-file --dry-run "$path.system.build.toplevel"
    done
    ;;
  *) echo "usage: bash tests/checkpoint.sh {agent|editor|shell|canvas|hosts}" >&2; exit 2 ;;
esac
