# Source checks and fixes: `nix run .#phenix-maintenance -- check | fix | test`.
_: {
  perSystem =
    { pkgs, lib, ... }:
    let
      # The former CI library keeps its own formatting until it is removed.
      legacy = [
        "ci/lib"
        "ci/tests"
      ];
      maintenance = pkgs.writeShellApplication {
        name = "phenix-maintenance";
        runtimeInputs = [
          pkgs.actionlint
          pkgs.deadnix
          pkgs.git
          pkgs.nixfmt
          pkgs.statix
        ];
        text = ''
          cd "$(git rev-parse --show-toplevel)"
          mapfile -d "" files < <(git ls-files -z -- '*.nix' ${toString (map (dir: "':!${dir}'") legacy)})
          statix_options=(${toString (map (dir: "--ignore '${dir}/**'") legacy)})
          deadnix_options=(--no-lambda-arg --no-lambda-pattern-names)
          failed=0
          case "''${1-}" in
            check)
              nixfmt --check "''${files[@]}" || failed=1
              statix check "''${statix_options[@]}" || failed=1
              deadnix --fail "''${deadnix_options[@]}" "''${files[@]}" || failed=1
              actionlint || failed=1
              ;;
            fix)
              statix fix "''${statix_options[@]}"
              deadnix --edit "''${deadnix_options[@]}" "''${files[@]}"
              nixfmt "''${files[@]}"
              ;;
            test) nix flake check --print-build-logs ;;
            *)
              echo "usage: phenix-maintenance check | fix | test" >&2
              exit 2
              ;;
          esac
          exit "$failed"
        '';
      };
    in
    {
      packages.phenix-maintenance = maintenance;
      apps.phenix-maintenance = {
        type = "app";
        program = lib.getExe maintenance;
      };
    };
}
