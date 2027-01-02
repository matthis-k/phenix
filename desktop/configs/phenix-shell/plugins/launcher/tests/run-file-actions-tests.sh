#!/usr/bin/env bash
# The launcher's file operations on real files, with a played clipboard.
set -euo pipefail
actions=$(cd "$(dirname "$0")/.." && pwd)/file-actions.sh
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
export HOME=$scratch/home XDG_DATA_HOME=$scratch/home/.local/share CLIPBOARD=$scratch/clipboard
mkdir -p "$XDG_DATA_HOME" "$CLIPBOARD" "$scratch/bin" "$HOME/a" "$HOME/b"
cat >"$scratch/bin/wl-paste" <<'PASTE'
#!/usr/bin/env bash
case $1 in
--list-types) for file in "$CLIPBOARD"/*; do name=${file##*/}; echo "${name//:/\/}"; done ;;
*) cat "$CLIPBOARD/${3//\//:}" ;;
esac
PASTE
chmod +x "$scratch/bin/wl-paste"
export PATH=$scratch/bin:$PATH
cd "$HOME"

run() { bash "$actions" "$@"; }
is() { [[ $1 == "$2" ]] || { printf 'expected: %s\n     got: %s\n' "$2" "$1" >&2; exit 1; }; }
refuses() {
  local wanted=$1 said
  shift
  if said=$(run "$@" 2>&1); then printf 'did not refuse: %s\n' "$*" >&2; exit 1; fi
  is "$said" "$wanted"
}
clipboard() {
  rm -f "$CLIPBOARD"/*
  while (($#)); do printf '%b' "$2" >"$CLIPBOARD/${1//\//:}"; shift 2; done
}

# Trash and undo, also for a name with special characters, twice.
odd=$HOME/a/$'50% \\x41 – new\nline.txt'
echo first >"$odd"
one=$(run trash "$odd")
echo second >"$odd"
two=$(run trash "$odd")
[[ ! -e $odd && $one != "$two" ]]
run restore "$one" "$odd"
is "$(<"$odd")" first
refuses "Something else has this name now" restore "$two" "$odd"
rm "$odd"
run restore "$two" "$odd"
is "$(<"$odd")" second
is "$(find "$XDG_DATA_HOME/Trash" -name '*txt*')" ""
rm "$odd"

# Renaming never replaces anything and stays in the folder.
echo one >a/one.txt
echo two >a/two.txt
refuses "“two.txt” already exists here" rename "$HOME/a/one.txt" two.txt
refuses "“../b/x” can't be a name" rename "$HOME/a/one.txt" ../b/x
run rename "$HOME/a/one.txt" -n
is "$(<a/-n)" one
run rename "$HOME/a/-n" one.txt
run new-folder "$HOME/a/" "new folder"
refuses "“new folder” already exists here" new-folder "$HOME/a/" "new folder"

# Pasting keeps both. A cut moves, from here and from file managers.
uri=file://$HOME/a/one.txt
clipboard text/uri-list "$uri\r\n"
is "$(run paste "$HOME/b/" "")" one.txt
echo changed >b/one.txt
is "$(run paste "$HOME/b/" "")" "one (copy).txt"
is "$(run paste "$HOME/b/" "")" "one (copy 2).txt"
is "$(<b/one.txt)" changed
is "$(run paste "$HOME/b/" "$uri")" "one (copy 3).txt"
[[ ! -e a/one.txt ]]
refuses "“one.txt” isn't there any more" paste "$HOME/b/" "$uri"
clipboard text/uri-list "file://$HOME/a/two.txt\nfile://$HOME/a/new%20folder\n" application/x-kde-cutselection 1
is "$(run paste "$HOME/a/" "")" "new folder"
run paste "$HOME/b/" "" >/dev/null
[[ ! -e a/two.txt && -d "b/new folder" ]]
clipboard x-special/gnome-copied-files "cut\nfile://$HOME/b/two.txt"
is "$(run paste "$HOME/a/" "")" two.txt
[[ ! -e b/two.txt ]]
clipboard text/uri-list "file://$HOME/b"
refuses "“b” can't go into itself" paste "$HOME/b/new folder/" ""
is "$(run paste "$HOME/" "")" "b (copy)"
clipboard text/plain "file://$HOME/a"
refuses "No file was copied yet" paste "$HOME/b/" ""

ln -s two.txt a/link
is "$(run details "$HOME/a/link" | cut -f5)" two.txt
is "$(run details "$HOME/a/two.txt" | cut -f1,5)" 4
is "$(run details "$HOME/a" | cut -f5)" 2
echo "file actions: ok"
