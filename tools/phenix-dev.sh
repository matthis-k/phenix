find_root() {
  local candidate
  if [[ -n "${PHENIX_ROOT:-}" ]]; then
    candidate="$(realpath -m "$PHENIX_ROOT")"
  else
    candidate="$(realpath -m "$PWD")"
  fi

  while [[ "$candidate" != "/" ]]; do
    if [[ -f "$candidate/.phenix-workspace.json" && -f "$candidate/flake.nix" ]]; then
      printf '%s\n' "$candidate"
      return 0
    fi
    candidate="$(dirname "$candidate")"
  done

  echo "cannot find a Phenix workspace root; set PHENIX_ROOT or run inside the workspace" >&2
  return 1
}

PHENIX_ROOT="$(find_root)"
export PHENIX_ROOT
export PHENIX_DEV=1

exec phenix-workspace --root "$PHENIX_ROOT" dev "$@"
