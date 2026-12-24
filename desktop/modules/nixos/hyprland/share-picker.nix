# Hyprland's portal with a share dialog that also notes what was picked.
#
# The portal tells a program neither which window nor which area it got. The
# shell's MCP server needs that to keep clicks inside. The note is readable only
# by the person whose session it is, and says nothing about the content.
{
  pkgs,
  portal,
  picker ? "${portal}/bin/hyprland-share-picker",
}:
let
  noting = pkgs.writeShellScript "phenix-share-picker" ''
    picked="$(${picker} "$@")"
    status=$?
    printf '%s\n' "$picked"

    selection="''${picked##*"[SELECTION]"}"
    if [[ "$picked" == *"[SELECTION]"* && -d "''${XDG_RUNTIME_DIR:-}" ]]; then
      selection="''${selection%%$'\n'*}"
      address=
      if [[ "$selection" == */window:* ]]; then
        # Each window is ID[HC>]CLASS[HT>]TITLE[HE>]ADDRESS[HA>]. The portal keeps
        # `>]` out of classes and titles.
        entry="[HA>]''${XDPH_WINDOW_SHARING_LIST:-}"
        entry="''${entry#*"[HA>]''${selection##*/window:}[HC>]"}"
        entry="''${entry%%"[HA>]"*}"
        address="''${entry##*"[HE>]"}"
      fi
      note="$XDG_RUNTIME_DIR/phenix-share-pick"
      (umask 077 && printf '[SELECTION]%s\n%s\n' "$selection" "$address" >"$note.new") 2>/dev/null &&
        ${pkgs.coreutils}/bin/mv -f "$note.new" "$note" 2>/dev/null
    fi
    exit "$status"
  '';
in
pkgs.runCommand portal.name
  {
    inherit (portal) pname version meta;
  }
  ''
    cp -r --no-preserve=mode ${portal} "$out"
    chmod +x "$out"/bin/* "$out"/libexec/* "$out"/libexec/.[!.]*
    ln -sf ${noting} "$out/bin/hyprland-share-picker"
    # The service and the portal's own PATH name the package.
    grep -rlIF ${portal} "$out" | while read -r file; do
      substituteInPlace "$file" --replace-fail ${portal} "$out"
    done
  ''
