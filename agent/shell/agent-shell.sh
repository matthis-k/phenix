# Runs a command for an agent: in the project's development shell, with missing
# commands fetched by Nix.
#   -c COMMAND        run it
#   --dev-shell NAME  use this development shell of the project from now on
#   --fetch NAME...   make commands available that a program did not find
# AGENT_SHELL_NIXPKGS, AGENT_SHELL_PICK and AGENT_SHELL_LOCATE come from the package.

case ${1-}:$# in
  -c:2 | --dev-shell:2 | --fetch:[2-9]) ;;
  *) echo "usage: phenix-agent-shell -c COMMAND | --dev-shell NAME | --fetch NAME..." >&2; exit 2 ;;
esac
agent_shell_mode=$1
agent_shell_script=$2
shift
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

# Where the choice of a development shell is kept: one for all worktrees.
choice_file() {
  local common
  common=$(git -C "$1" rev-parse --path-format=absolute --git-common-dir 2>/dev/null || echo "$1")
  common=$(echo "$common" | sha256sum)
  echo "$agent_shell_state/chosen/${common%% *}"
}

# Evaluate the development shell $2 of the flake in $1, unless that is done. Nix
# evaluates a flake again after every edit in the project, which can take long. So
# the result is kept until a file changes that the shell is built from.
# Sets `kept`; the reason of a failure is in `failed`.
evaluate_shell() {
  local root=$1 name=$2 key made
  key=$({
    echo "$root#$name"
    cd "$root"
    { git ls-files -z -- '*.nix' '*.lock' 'rust-toolchain*' 2>/dev/null || true; } \
      | sort -z | xargs -0 cat -- flake.nix 2>/dev/null || true
  } | sha256sum)
  kept=$agent_shell_state/shells/${key%% *}
  # A session tries a shell that failed only once an hour.
  failed=$agent_shell_state/failed/${PHENIX_SESSION:-none}-${key%% *}
  mkdir -p "${kept%/*}" "${failed%/*}"
  find "${kept%/*}" -mindepth 1 -mtime +14 -delete
  find "${failed%/*}" -type f -mmin +60 -delete
  if [ ! -e "$kept.sh" ] || [ ! -e "$kept" ]; then
    [ ! -e "$failed" ] || return 2
    made=$(mktemp "$kept.XXXXXX")
    # The profile keeps Nix from removing what the shell needs.
    if ! nix print-dev-env --no-write-lock-file --profile "$kept" "$root${name:+#$name}" \
      > "$made" 2> "$failed"; then
      rm "$made"
      return 1
    fi
    mv "$made" "$kept.sh"
    rm "$failed"
  fi
  touch -h "$kept" "$kept.sh"
}

shell_names() {
  nix eval --no-write-lock-file --raw "$1#devShells.$(uname -m)-linux" \
    --apply 'shells: toString (builtins.attrNames shells)' 2>/dev/null || true
}

reason() { grep error: "$failed" | tail -n 1; }

load_flake() {
  local root=$1 name=$2 kept failed names keep result=0
  evaluate_shell "$root" "$name" || result=$?
  if [ "$result" = 1 ]; then
    names=$(shell_names "$root")
    case " $names " in
      "  ") ;;
      *" ${name:-default} "*) say "the development shell ${name:-default} does not load: $(reason)" ;;
      *) say "the project has these development shells: $names. Choose one for all following commands with: phenix-agent-shell --dev-shell NAME" ;;
    esac
  fi
  [ "$result" = 0 ] || return 0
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

choose_shell() {
  local root name=$1 kept failed
  root=$(flake_root) || { say "there is no flake.nix here"; return 1; }
  PHENIX_SESSION=choice-$$-$RANDOM
  evaluate_shell "$root" "$name" || {
    say "the development shell $name does not load: $(reason)"
    say "the project has: $(shell_names "$root")"
    return 1
  }
  mkdir -p "$agent_shell_state/chosen"
  echo "$name" > "$(choice_file "$root")"
  say "all following commands in this project use the development shell $name"
}

# Find a command in nixpkgs and put it on PATH. Prints the directory with it.
agent_shell_fetch() {
  local command=$1 candidates found package file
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
  echo "$package/bin"
}

case $agent_shell_mode in
  --dev-shell) choose_shell "$1"; exit ;;
  --fetch)
    status=1
    for name in "$@"; do
      if agent_shell_fetch "$name" > /dev/null; then status=0; fi
    done
    exit "$status" ;;
esac

root=$(flake_root || true)
chosen=$(cat "$(choice_file "${root:-/}")" 2>/dev/null || true)
if [ -n "$root" ] && [ -n "$chosen" ]; then
  load_flake "$root" "$chosen"
# Neovim or a terminal may run in the shell already.
elif [ -z "${IN_NIX_SHELL-}" ]; then
  # direnv answers only if the user allowed the file.
  if command -v direnv > /dev/null && environment=$(direnv export bash 2>/dev/null) && [ -n "$environment" ]; then
    eval "$environment"
  elif [ -n "$root" ]; then
    load_flake "$root" ""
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
  local command=$1 directory
  shift
  directory=$(agent_shell_fetch "$command") || return
  "$directory/$command" "$@"
}
export -f agent_shell_fetch command_not_found_handle
export AGENT_SHELL_NIXPKGS AGENT_SHELL_PICK AGENT_SHELL_LOCATE

exec bash -c "$agent_shell_script"
