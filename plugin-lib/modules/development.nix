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
      productCi = {
        enable = true;
        stage = "product";
        name = "Product";
        timeoutMinutes = 45;
        needs = [ "source" ];
      };

      maintenance = maintenanceLib.mkMaintenance {
        name = "maintenance";
        description = "Phenix plugin library maintenance";
        ci.github = {
          enable = true;
          outputName = "phenix-maintenance";
        };
        gitHooks = {
          enable = true;
          preCommit = [ "fix" ];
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
            description = "Run source and compiler validation";
            order = [
              "nix-format"
              "rust-format"
              "statix"
              "deadnix"
              "actionlint"
              "clippy"
              "workflow-sync"
              "pin-policy"
            ];
            commands = {
              pin-policy = maintenanceLib.mkPinPolicyCommand {
                owner = "matthis-k";
                repoPattern = "^phenix";
                checks = [
                  "branch"
                  "shared"
                ];
                mode = "enforce";
                sharedInput = "phenix-pins";
                independentInputs = inputs.phenix-pins.lib.independentNixpkgs;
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
                    -print0 |
                    xargs -0 -r nixfmt --check
                '';
              };

              rust-format = {
                description = "Rust formatting";
                ci = sourceCi // {
                  stepName = "Rust formatting";
                };
                runtimeInputs = pkgs: [
                  pkgs.cargo
                  pkgs.git
                  pkgs.rustfmt
                ];
                exec = ''
                  ${repositoryRoot}
                  cargo fmt --all -- --check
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

              clippy = {
                description = "Rust compiler linting";
                ci = sourceCi // {
                  stepName = "Clippy";
                };
                runtimeInputs = pkgs: [
                  pkgs.cargo
                  pkgs.clippy
                  pkgs.git
                  pkgs.rustc
                  pkgs.stdenv.cc
                ];
                exec = ''
                  ${repositoryRoot}
                  cargo clippy --all-targets --locked -- -D warnings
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
            description = "Run plugin contract tests";
            order = [
              "rust"
              "docs"
            ];
            commands = {
              rust = {
                description = "Execute unit and integration tests";
                ci = productCi // {
                  stepName = "Rust tests";
                };
                runtimeInputs = pkgs: [
                  pkgs.cargo
                  pkgs.git
                  pkgs.rustc
                  pkgs.stdenv.cc
                ];
                exec = ''
                  ${repositoryRoot}
                  cargo test --locked
                '';
              };

              docs = {
                description = "Execute documentation tests";
                runtimeInputs = pkgs: [
                  pkgs.cargo
                  pkgs.git
                  pkgs.rustc
                  pkgs.stdenv.cc
                ];
                exec = ''
                  ${repositoryRoot}
                  cargo test --doc --locked
                '';
              };
            };
          };

          fix = {
            description = "Apply deterministic source normalization";
            runtimeInputs = pkgs: [
              pkgs.cargo
              pkgs.deadnix
              pkgs.findutils
              pkgs.git
              pkgs.nixfmt
              pkgs.rustfmt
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
              cargo fmt --all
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

      devShells.default = pkgs.mkShell {
        name = "phenix-plugins-dev";
        packages = [
          pkgs.cargo
          pkgs.clippy
          pkgs.git
          pkgs.rustc
          pkgs.rustfmt
          pkgs.stdenv.cc
        ];
      };
    };
}
