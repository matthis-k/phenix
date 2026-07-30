{ lib }:
pkgs:
{
  name,
  store,
  dev,
  meta ? { },
}:
assert lib.assertMsg (name != "") "mkDevWrapper: name must not be empty";
let
  commandMeta = (builtins.removeAttrs meta [ "mainProgram" ]) // {
    mainProgram = name;
  };
  storeExecutable = lib.getExe store;
  devExecutable = lib.getExe dev;
in
pkgs.writeShellApplication {
  inherit name;
  meta = commandMeta;

  text = ''
    phenix_dev="''${PHENIX_DEV:-0}"

    case "$phenix_dev" in
      ""|0|false|FALSE|no|NO|off|OFF)
        exec ${lib.escapeShellArg storeExecutable} "$@"
        ;;

      1|true|TRUE|yes|YES|on|ON)
        exec ${lib.escapeShellArg devExecutable} "$@"
        ;;

      *)
        printf 'Invalid PHENIX_DEV value: %s (expected 0/1, false/true, no/yes, or off/on)\n' "$phenix_dev" >&2
        exit 64
        ;;
    esac
  '';
}
