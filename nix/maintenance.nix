# Source checks and fixes: `nix run .#phenix-maintenance -- check | fix | test`.
_: {
  perSystem =
    { pkgs, lib, ... }:
    let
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
          mapfile -d "" files < <(git ls-files -z -- '*.nix')
          deadnix_options=(--no-lambda-arg --no-lambda-pattern-names)
          failed=0
          case "''${1-}" in
            check)
              nixfmt --check "''${files[@]}" || failed=1
              statix check || failed=1
              deadnix --fail "''${deadnix_options[@]}" "''${files[@]}" || failed=1
              actionlint || failed=1
              ;;
            fix)
              statix fix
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
      checks.code-quality =
        pkgs.runCommand "phenix-code-quality-tests"
          {
            nativeBuildInputs = [
              pkgs.git
              (pkgs.python3.withPackages (ps: [ ps.pygments ]))
            ];
          }
          ''
            export HOME="$TMPDIR"
            python3 -B ${../ci/quality}/test_report.py
            touch "$out"
          '';
      apps.phenix-maintenance = {
        type = "app";
        program = lib.getExe maintenance;
      };
    };
}
