{ lib }:
pkgs:
{
  name,
  repository,
  run,
  sourcePath ? ".",
  runtimeInputs ? [ ],
  meta ? { },
}:
assert lib.assertMsg (name != "") "mkDevProgram: name must not be empty";
assert lib.assertMsg (
  repository != "" && builtins.match "^[^/]+$" repository != null
) "mkDevProgram: repository must be one workspace repository name";
assert lib.assertMsg (sourcePath != "") "mkDevProgram: sourcePath must not be empty";
assert lib.assertMsg (!lib.hasPrefix "/" sourcePath) "mkDevProgram: sourcePath must be relative";
assert lib.assertMsg (
  !(builtins.elem ".." (lib.splitString "/" sourcePath))
) "mkDevProgram: sourcePath must stay inside the repository";
let
  commandMeta = (builtins.removeAttrs meta [ "mainProgram" ]) // {
    mainProgram = name;
  };
in
pkgs.writeShellApplication {
  inherit name;
  runtimeInputs = [ pkgs.coreutils ] ++ runtimeInputs;
  meta = commandMeta;

  text = ''
    : "''${HOME:?HOME must be set for a Phenix development program}"

    root="''${PHENIX_ROOT:-$HOME/phenix}"
    PHENIX_ROOT="$(realpath -m "$root")"
    export PHENIX_ROOT
    export PHENIX_DEV=1
    export PHENIX_MODE=dev
    export PHENIX_REPOS_DIR="$PHENIX_ROOT/repos"

    repository=${lib.escapeShellArg repository}
    source_path=${lib.escapeShellArg sourcePath}
    export PHENIX_REPO_ROOT="$PHENIX_REPOS_DIR/$repository"

    if [[ ! -d "$PHENIX_REPOS_DIR" ]]; then
      printf 'Phenix development workspace is not initialized: %s\n' "$PHENIX_REPOS_DIR" >&2
      exit 66
    fi

    if [[ ! -d "$PHENIX_REPO_ROOT" ]]; then
      printf 'Phenix repository is missing from the workspace: %s\n' "$PHENIX_REPO_ROOT" >&2
      exit 66
    fi

    if [[ "$source_path" == "." ]]; then
      export PHENIX_SOURCE_ROOT="$PHENIX_REPO_ROOT"
    else
      export PHENIX_SOURCE_ROOT="$PHENIX_REPO_ROOT/$source_path"
    fi

    if [[ ! -e "$PHENIX_SOURCE_ROOT" ]]; then
      printf 'Phenix development source does not exist: %s\n' "$PHENIX_SOURCE_ROOT" >&2
      exit 66
    fi

    ${run}
  '';
}
