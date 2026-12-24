_: {
  perSystem =
    { pkgs, system, ... }:
    let
      maintenanceLib = import ../ci/lib;
      # The reusable workflows still run from this published commit, whose
      # content equals ./ci at the import.
      publishedCi = "5026793860c7403ec88e054a0886d5c7cab9b379";
      repositoryRoot = ''
        repo_root="$(git rev-parse --show-toplevel 2>/dev/null || pwd)"
        cd "$repo_root"
      '';
      sourceCi = {
        enable = true;
        stage = "source";
        name = "Source";
        timeoutMinutes = 30;
      };
      maintenance = maintenanceLib.mkMaintenance {
        name = "maintenance";
        description = "Phenix maintenance";
        ci.github = {
          enable = true;
          outputName = "phenix-maintenance";
          repository = "matthis-k/phenix";
          branches = [
            "dev"
            "main"
          ];
          libraryRef = publishedCi;
          # main only receives commits whose full run on dev passed.
          promoteMain = true;
          build = {
            config = "ci/flake-check-config.nix";
            # Several hosted runners share the checks; no builder secrets needed.
            backend = "dag";
          };
        };
        commands = {
          all = {
            description = "Run the complete validation graph";
            exec = ''
              "$0" check
              "$0" test
            '';
          };
          check = {
            description = "Run source validation";
            order = [
              "nix-format"
              "statix"
              "deadnix"
              "actionlint"
              "workflow-sync"
            ];
            commands = {
              nix-format = {
                description = "Nix formatting";
                ci = sourceCi // {
                  stepName = "Nix formatting";
                };
                runtimeInputs = pkgs: [
                  pkgs.findutils
                  pkgs.git
                  pkgs.nixfmt
                ];
                exec = ''
                  ${repositoryRoot}
                  find . -type f -name '*.nix' \
                    -not -path './.git/*' \
                    -not -path './result*/*' \
                    -not -path './ci/lib/*' \
                    -not -path './ci/tests/*' \
                    -print0 |
                    xargs -0 -r nixfmt --check
                '';
              };
              statix = {
                description = "Nix static analysis";
                ci = sourceCi // {
                  stepName = "Statix";
                };
                runtimeInputs = pkgs: [
                  pkgs.git
                  pkgs.statix
                ];
                exec = ''
                  ${repositoryRoot}
                  statix check --ignore '.git/**' --ignore 'ci/lib/**' --ignore 'ci/tests/**'
                '';
              };
              deadnix = {
                description = "Unused Nix code";
                ci = sourceCi // {
                  stepName = "Deadnix";
                };
                runtimeInputs = pkgs: [
                  pkgs.deadnix
                  pkgs.git
                ];
                exec = ''
                  ${repositoryRoot}
                  deadnix --fail --no-lambda-arg --no-lambda-pattern-names --exclude ci/lib ci/tests -- .
                '';
              };
              actionlint = {
                description = "GitHub Actions syntax";
                ci = sourceCi // {
                  stepName = "Actionlint";
                };
                runtimeInputs = pkgs: [
                  pkgs.actionlint
                  pkgs.findutils
                  pkgs.git
                ];
                exec = ''
                  ${repositoryRoot}
                  find .github/workflows -type f \
                    \( -name '*.yml' -o -name '*.yaml' \) -print0 |
                    xargs -0 -r actionlint
                '';
              };
              workflow-sync = {
                description = "Committed workflow matches the maintenance declaration";
                ci = sourceCi // {
                  stepName = "Generated workflow";
                };
                runtimeInputs = pkgs: [
                  pkgs.diffutils
                  pkgs.git
                  pkgs.nix
                ];
                exec = ''
                  ${repositoryRoot}
                  system="$(nix eval --impure --raw --expr builtins.currentSystem)"
                  generated="$(mktemp)"
                  trap 'rm -f "$generated"' EXIT
                  nix eval --raw \
                    ".#packages.$system.phenix-maintenance.phenixMaintenance.ci.github.workflow" \
                    > "$generated"
                  diff -u .github/workflows/ci.yml "$generated"
                '';
              };
            };
          };
          test = {
            description = "Build and run every flake check, as CI does";
            runtimeInputs = pkgs: [
              pkgs.git
              pkgs.nix
            ];
            exec = ''
              ${repositoryRoot}
              nix flake check --print-build-logs
            '';
          };
          fix = {
            description = "Apply deterministic Nix normalization";
            runtimeInputs = pkgs: [
              pkgs.deadnix
              pkgs.findutils
              pkgs.git
              pkgs.nixfmt
              pkgs.statix
            ];
            exec = ''
              ${repositoryRoot}
              statix fix --ignore '.git/**' --ignore 'ci/lib/**' --ignore 'ci/tests/**'
              deadnix --edit --no-lambda-arg --no-lambda-pattern-names --exclude ci/lib ci/tests -- .
              find . -type f -name '*.nix' \
                -not -path './.git/*' \
                -not -path './ci/lib/*' \
                -not -path './ci/tests/*' \
                -print0 |
                xargs -0 -r nixfmt
            '';
          };
        };
      };
      maintenanceOutputs = maintenanceLib.mkMaintenanceOutputs {
        inherit maintenance;
        systems = [ system ];
        pkgsFor = _: pkgs;
        outputName = "phenix-maintenance";
      };
    in
    {
      packages = maintenanceOutputs.packages.${system};
      apps = maintenanceOutputs.apps.${system};
    };
}
