#!/usr/bin/env bash
# The packaged programs bring their settings to a home directory without any.
set -euo pipefail

fail() {
  echo "FAIL: $*" >&2
  exit 1
}

fish_says() {
  TERM=xterm-256color fish --interactive -c "$1" 2>/dev/null
}

[ "$(git config init.defaultBranch)" = main ] || fail "git has none of its settings"
[[ "$(git config pager.diff)" == */delta ]] || fail "git does not page through delta"
git config --file "$HOME/.gitconfig" init.defaultBranch trunk
[ "$(git config init.defaultBranch)" = trunk ] || fail "the user's git settings do not win"

fish_says 'functions ls' | grep eza > /dev/null || fail "fish has none of its aliases"
fish_says 'command --query eza starship zoxide' || fail "fish lacks the programs it calls"
settings="$(fish_says 'echo $STARSHIP_CONFIG')"
[ -r "$settings" ] || fail "fish gives starship no settings"
[ "$(starship print-config)" != "$(starship print-config --default)" ] ||
  fail "starship has none of its settings"

settings="$HOME/.local/share/org.localsend.localsend_app/shared_preferences.json"
for _ in 1 2; do
  LOCALSEND=echo bash tools/localsend.sh hello | grep '^hello$' > /dev/null || fail "LocalSend did not start"
  jq -e --arg name "$(uname -n)" '."flutter.ls_alias" == $name and ."flutter.ls_port" == 53317' "$settings" > /dev/null ||
    fail "LocalSend has the wrong name or port"
  # The second start keeps a choice made in the program.
  jq '. + {"flutter.ls_theme": "dark"}' "$settings" > "$settings.new"
  mv "$settings.new" "$settings"
done
LOCALSEND=true bash tools/localsend.sh
jq -e '."flutter.ls_theme" == "dark"' "$settings" > /dev/null || fail "LocalSend lost a setting"
