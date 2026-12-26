# Start LocalSend under this machine's name on its fixed port. Its other
# settings stay as they are.
settings="${XDG_DATA_HOME:-$HOME/.local/share}/org.localsend.localsend_app/shared_preferences.json"
mkdir -p "$(dirname "$settings")"
[ -s "$settings" ] || echo '{}' > "$settings"

updated="$(jq --arg name "$(uname -n)" \
  '. + {"flutter.ls_version": 2, "flutter.ls_port": 53317, "flutter.ls_alias": $name}' "$settings")"
printf '%s\n' "$updated" > "$settings"

exec "$LOCALSEND" "$@"
