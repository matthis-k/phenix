{ lib }:
pkgs:
{
  name,
  source,
  run,
  runtimeInputs ? [ ],
  meta ? { },
}:
assert lib.assertMsg (name != "") "mkStoreProgram: name must not be empty";
let
  commandMeta = (builtins.removeAttrs meta [ "mainProgram" ]) // {
    mainProgram = name;
  };
in
pkgs.writeShellApplication {
  inherit name runtimeInputs;
  meta = commandMeta;

  text = ''
    export PHENIX_DEV=0
    export PHENIX_MODE=store
    export PHENIX_SOURCE_ROOT=${lib.escapeShellArg (toString source)}

    ${run}
  '';
}
