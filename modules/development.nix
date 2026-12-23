{ inputs, ... }:
{
  perSystem =
    { pkgs, system, ... }:
    let
      maintenanceLib = inputs.phenix-flake-ci.lib;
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
        description = "Phenix root aggregation maintenance";
        ci.github = {
          enable = true;
          outputName = "phenix-maintenance";
          repository = "matthis-k/phenix";
          branches = [
            "dev"
            "main"
          ];
          libraryRef = inputs.phenix-flake-ci.rev;
          # main only receives commits whose full run on dev passed.
          promoteMain = true;
          build = {
            config = "ci/flake-check-config.nix";
            backend = "local";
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
              "pin-policy"
              "boundary"
            ];
            commands = {
              boundary = {
                description = "Reject retired runtime references";
                ci = sourceCi // {
                  stepName = "Boundary checks";
                };
                runtimeInputs = pkgs: [
                  pkgs.bash
                  pkgs.coreutils
                  pkgs.git
                ];
                exec = ''
                  ${repositoryRoot}
                  bash tests/test-boundary.sh
                  bash tests/check-boundary.sh
                '';
              };

              pin-policy = maintenanceLib.mkPinPolicyCommand {
                owner = "matthis-k";
                repoPattern = "^phenix";
                checks = [
                  "branch"
                  "shared"
                  "consistency"
                ];
                mode = "enforce";
                sharedInput = "phenix-pins";
                independentInputs = inputs.phenix-pins.lib.independentNixpkgs;
                exceptionsFile = "pin-exceptions.json";
                # CI is tooling: repositories may pin different phenix-flake-ci commits.
                toolingRepos = [ "phenix-flake-ci" ];
              };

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
                    -not -path './devenv/*' \
                    -not -path './result*/*' \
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
                  statix check --ignore '.git/**'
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
                  deadnix --fail --no-lambda-arg --no-lambda-pattern-names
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
              statix fix
              deadnix --edit --no-lambda-arg --no-lambda-pattern-names
              find . -type f -name '*.nix' \
                -not -path './.git/*' \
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
