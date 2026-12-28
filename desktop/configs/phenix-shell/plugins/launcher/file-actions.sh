#!/usr/bin/env bash
# Changes files for the launcher. It never overwrites a file, and deleting moves
# to the desktop's trash. A problem goes to stderr in words for the user.
set -euo pipefail
shopt -s nullglob dotglob

fail() {
  printf '%s\n' "$1" >&2
  exit 1
}

exists() { [[ -e $1 || -L $1 ]]; }

# Percent-decoded text of a URI, with everything else taken literally.
decode() {
  local text=${1//\\/\\\\}
  printf '%b' "${text//%/\\x}"
}

move() { mv --update=none-fail --no-target-directory -- "$1" "$2"; }

check_name() {
  [[ -n $2 && $2 != . && $2 != .. && $2 != */* ]] || fail "“$2” can't be a name"
  ! exists "$1/$2" || fail "“$2” already exists here"
}

# Print the trash's record of a file that was just moved there.
record_of() {
  local path=$1 folder top info original newest=
  local -a places=("${XDG_DATA_HOME:-$HOME/.local/share}/Trash")
  top=$path
  while [[ -n $top ]]; do
    top=${top%/*}
    places+=("$top/.Trash-$UID" "$top/.Trash/$UID")
  done
  for folder in "${places[@]}"; do
    for info in "$folder"/info/*.trashinfo; do
      [[ -z $newest || $info -nt $newest ]] || continue
      original=
      while IFS= read -r line; do
        [[ $line != Path=* ]] || original=$(decode "${line#Path=}")
      done <"$info"
      # Outside the home trash the path starts at the top of the file system.
      [[ $original == /* ]] || original=${folder%/.Trash*}/$original
      [[ $original != "$path" ]] || newest=$info
    done
  done
  printf '%s' "$newest"
}

# A name for "$2" in folder "$1" that nothing has yet.
free_name() {
  local folder=$1 name=$2 stem=$2 ending='' number=2
  if [[ ! -d $3 && $name == ?*.* ]]; then
    stem=${name%.*}
    ending=.${name##*.}
  fi
  while exists "$folder/$name"; do
    if ((number == 2)); then name="$stem (copy)$ending"; else name="$stem (copy $((number - 1)))$ending"; fi
    number=$((number + 1))
  done
  printf '%s' "$name"
}

paste_into() {
  local folder=${1%/} cut=$2 types text='' line path name moves='' last=''
  types=$'\n'$(wl-paste --list-types 2>/dev/null || true)$'\n'
  if [[ $types == *$'\nx-special/gnome-copied-files\n'* ]]; then
    text=$(wl-paste --no-newline --type x-special/gnome-copied-files)
    [[ ${text%%$'\n'*} != cut ]] || moves=1
    text=${text#*$'\n'}
  elif [[ $types == *$'\ntext/uri-list\n'* ]]; then
    text=$(wl-paste --no-newline --type text/uri-list)
    [[ $types != *$'\napplication/x-kde-cutselection\n'* ||
      $(wl-paste --no-newline --type application/x-kde-cutselection) != 1 ]] || moves=1
  fi
  text=${text//$'\r'/}
  [[ -z $cut || $text != "$cut" ]] || moves=1

  while IFS= read -r line; do
    [[ $line == file://* ]] || continue
    path=$(decode "/${line#file://*/}")
    path=${path%/}
    name=${path##*/}
    exists "$path" || fail "“$name” isn't there any more"
    if [[ -d $path && ! -L $path && $(realpath -- "$folder/")/ == "$(realpath -- "$path")"/* ]]; then
      fail "“$name” can't go into itself"
    fi
    if [[ $moves && ${path%/*} -ef ${folder:-/} ]]; then
      last=$name
      continue
    fi
    last=$(free_name "$folder" "$name" "$path")
    if [[ $moves ]]; then
      move "$path" "$folder/$last"
    else
      cp --archive --update=none-fail --no-target-directory -- "$path" "$folder/$last"
    fi
  done <<<"$text"
  [[ $last ]] || fail "No file was copied yet"
  printf '%s' "$last"
}

case $1 in
trash)
  gio trash -- "$2"
  record_of "$2"
  ;;
restore) # RECORD PATH
  exists "${3%/*}/" || fail "Its folder is gone"
  ! exists "$3" || fail "Something else has this name now"
  name=${2##*/}
  move "${2%/info/*}/files/${name%.trashinfo}" "$3"
  rm -f -- "$2"
  ;;
rename) # PATH NAME
  check_name "${2%/*}" "$3"
  move "$2" "${2%/*}/$3"
  ;;
new-folder) # FOLDER NAME
  check_name "${2%/}" "$3"
  mkdir -- "${2%/}/$3"
  ;;
paste) # FOLDER CUT-URI
  paste_into "$2" "$3"
  ;;
details)
  stat --printf '%s\t%Y\t%A\t%U' -- "$2"
  if [[ -L $2 ]]; then
    printf '\t%s' "$(readlink -- "$2")"
  elif [[ -d $2 ]]; then
    items=("$2"/*)
    printf '\t%s' "${#items[@]}"
  fi
  ;;
esac
