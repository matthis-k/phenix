# Runs a command for an agent: in the project's development shell, with missing
# commands fetched by Nix. Usage: agent-shell -c COMMAND
# AGENT_SHELL_NIXPKGS, AGENT_SHELL_PICK and AGENT_SHELL_LOCATE come from the package.

[ "${1-}" = -c ] && [ $# = 2 ] || { echo "usage: agent-shell -c COMMAND" >&2; exit 2; }
agent_shell_script=$2
agent_shell_state=${PHENIX_SHELL_STATE:-${XDG_CACHE_HOME:-$HOME/.cache}/phenix/agent-shell}
mkdir -p "$agent_shell_state/bin" 2>/dev/null || true
if [ ! -w "$agent_shell_state/bin" ]; then
  # The user may let commands only read the home directory.
  agent_shell_state=/tmp/phenix-agent-shell-$UID
  [ -d "$agent_shell_state" ] || mkdir -m 700 "$agent_shell_state"
  [ -O "$agent_shell_state" ] || { echo "$agent_shell_state belongs to somebody else" >&2; exit 2; }
  mkdir -p "$agent_shell_state/bin"
fi
export AGENT_SHELL_BIN=$agent_shell_state/bin
export NIX_PATH=nixpkgs=$AGENT_SHELL_NIXPKGS
NIX_CONFIG=${NIX_CONFIG:+$NIX_CONFIG$'\n'}"extra-experimental-features = nix-command flakes"
export NIX_CONFIG

say() { echo "[agent-shell] $*" >&2; }

# The closest directory with a flake, inside the Git project.
flake_root() {
  local directory=$PWD
  while [ "$directory" != / ]; do
    [ ! -e "$directory/flake.nix" ] || { echo "$directory"; return; }
    [ ! -e "$directory/.git" ] || return 1
    directory=$(dirname "$directory")
  done
  return 1
}

# Nix evaluates a flake again after every edit in the project, which can take
# long. So its development shell is kept until a file changes that it is built from.
load_flake() {
  local root key kept failed names keep
  root=$(flake_root) || return 0
  key=$({
    echo "$root"
    cd "$root"
    { git ls-files -z -- '*.nix' '*.lock' 'rust-toolchain*' 2>/dev/null || true; } \
      | sort -z | xargs -0 cat -- flake.nix 2>/dev/null || true
  } | sha256sum)
  kept=$agent_shell_state/shells/${key%% *}
  # One process of Phenix tries a shell that failed only once an hour.
  failed=$agent_shell_state/failed/$PPID-${key%% *}
  mkdir -p "${kept%/*}" "${failed%/*}"
  find "${kept%/*}" -mindepth 1 -mtime +14 -delete
  find "${failed%/*}" -type f -mmin +60 -delete
  [ ! -e "$failed" ] || return 0
  if [ ! -e "$kept.sh" ] || [ ! -e "$kept" ]; then
    # The profile keeps Nix from removing what the shell needs.
    if nix print-dev-env --no-write-lock-file --profile "$kept" "$root" \
      > "$kept.$$" 2> "$failed.$$"; then
      mv "$kept.$$" "$kept.sh"
      rm "$failed.$$"
    else
      rm "$kept.$$"
      mv "$failed.$$" "$failed"
      names=$(nix eval --no-write-lock-file --raw "$root#devShells.$(uname -m)-linux" \
        --apply 'shells: toString (builtins.attrNames shells)' 2>/dev/null || true)
      case " $names " in
        "  ") ;;
        *" default "*) say "the project's development shell does not load: $(grep error: "$failed" | tail -n 1)" ;;
        *) say "the project has these development shells: $names. Use one with: nix develop $root#NAME -c COMMAND" ;;
      esac
      return 0
    fi
  fi
  touch -h "$kept" "$kept.sh"
  keep=$(declare -p TMPDIR TMP TEMP TEMPDIR 2>/dev/null || true)
  set +eu
  # shellcheck disable=SC1090
  source "$kept.sh" > /dev/null 2>&1
  set -eu
  [ -z "${NIX_BUILD_TOP-}" ] || rmdir "$NIX_BUILD_TOP" 2>/dev/null || true
  # `nix-shell` would run an inherited hook again.
  unset TMPDIR TMP TEMP TEMPDIR NIX_BUILD_TOP shellHook
  # `declare` in a function would be local.
  eval "${keep//declare -x/export}"
}

# Neovim or a terminal may run in the shell already.
if [ -z "${IN_NIX_SHELL-}" ]; then
  # direnv answers only if the user allowed the file.
  if command -v direnv > /dev/null && environment=$(direnv export bash 2>/dev/null) && [ -n "$environment" ]; then
    eval "$environment"
  else
    load_flake
  fi
fi

# Both may set variables that the caller leaves out on purpose.
while IFS='=' read -r -d '' name _; do
  case ${name^^} in
    GIT_CONFIG_KEY_*) ;;
    *KEY* | *TOKEN* | *SECRET* | *PASSWORD* | *PASSWD* | *CREDENTIAL*) unset "$name" ;;
  esac
done < <(env -0)

# Last, so that they never hide a program of the project or the user.
export PATH=$PATH:$AGENT_SHELL_BIN

command_not_found_handle() {
  local command=$1 candidates found package file
  shift
  missing() { echo "$command: command not found${1:+. $1}" >&2; return 127; }
  case $command in */* | *[!A-Za-z0-9._+-]*) missing; return ;; esac
  candidates=$("$AGENT_SHELL_LOCATE" --minimal --no-group --type x --type s --whole-name --at-root \
    "/bin/$command" 2>/dev/null | sed -n '/^(/!s/\.[^.]*$//p' | sort -u \
    | sed 's/.*/"&"/' | tr '\n' ' ')
  [ -n "$candidates" ] || { missing "nixpkgs has no package with it"; return; }
  local pick="import $AGENT_SHELL_PICK { nixpkgs = $AGENT_SHELL_NIXPKGS; command = \"$command\"; candidates = [ $candidates ]; }"
  found=$(nix eval --impure --raw --expr "with $pick; if choice == null then \"\" else choice" 2>/dev/null)
  if [ -z "$found" ]; then
    found=$(nix eval --impure --raw --expr "toString ($pick).several" 2>/dev/null)
    missing "Choose a package: nix-shell -p PACKAGE --run COMMAND. These have it: ${found:-$candidates}"
    return
  fi
  package=$(nix build --no-link --print-out-paths --impure --expr "($pick).build" 2>/dev/null | tail -n 1)
  [ -x "$package/bin/$command" ] || { missing "nixpkgs#$found could not be fetched"; return; }
  for file in "$package"/bin/*; do
    # A link whose target Nix removed is replaced.
    [ -e "$AGENT_SHELL_BIN/${file##*/}" ] || ln -sfn "$file" "$AGENT_SHELL_BIN/"
  done
  echo "[agent-shell] $command comes from nixpkgs#$found" >&2
  "$package/bin/$command" "$@"
}
export -f command_not_found_handle
export AGENT_SHELL_NIXPKGS AGENT_SHELL_PICK AGENT_SHELL_LOCATE

exec bash -c "$agent_shell_script"
