{ inputs, ... }: {
  perSystem =
    { config, pkgs, ... }:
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
        timeoutMinutes = 60;
        needs = [ "source" ];
      };

      maintenance = maintenanceLib.mkMaintenance {
        name = "maintenance";
        description = "Phenix desktop environment maintenance";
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
                    -print0 |
                    xargs -0 -r nixfmt --check || {
                      find . -type f -name '*.nix' -not -path './.git/*' -print0 |
                        xargs -0 -r nixfmt
                      git diff -- '*.nix'
                      exit 1
                    }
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
            description = "Run functional desktop tests";
            order = [
              "shell-runtime"
              "hypr-keymap"
            ];
            commands = {
              shell-runtime = {
                description = "Exercise packaged shell dependencies and 1080p dashboard layout";
                ci = productCi // {
                  stepName = "Shell runtime";
                };
                runtimeInputs = pkgs: [
                  pkgs.git
                  pkgs.glib
                  pkgs.nix
                  pkgs.sway
                  pkgs.dbus
                  (pkgs.python3.withPackages (ps: [ ps.dbus-next ]))
                  pkgs.jq
                  pkgs.kdePackages.qtdeclarative
                  pkgs.grim
                  pkgs.coreutils
                ];
                exec = ''
                  ${repositoryRoot}
                  nix build --impure --no-link --file tools/test-grub-theme.nix
                  nix run .#phenix-shell -- --check-runtime
                  shell_package="$(nix build --no-link --print-out-paths .#phenix-shell)"
                  for test in test-session-options test-auth-modules test-fingerprint-options; do
                    nix eval --impure --raw --file "tools/$test.nix"
                    echo
                  done
                  bash tools/test-session-tools.sh
                  PHENIX_TEST_DESKTOP_DBUS=1 dbus-run-session --config-file=${pkgs.dbus}/share/dbus-1/session.conf -- \
                    python3 tools/test-desktop-launch.py "$shell_package/bin/phenix-desktop-launch"
                  dbus-run-session --config-file=${pkgs.dbus}/share/dbus-1/session.conf -- \
                    bash configs/phenix-shell/tests/run-headless-overview.sh "$shell_package"
                  release_config="$(nix build --no-link --print-out-paths .#phenix-shell-config)"
                  profiled_config="$(nix build --no-link --print-out-paths .#phenix-shell-config-profiled)"
                  for component in ProfilerStore ProfilerClock ProfilerStats; do
                    test ! -e "$release_config/services/$component.qml"
                    test -f "$profiled_config/services/$component.qml"
                  done
                  profiled_shell="$(nix build --no-link --print-out-paths .#phenix-shell-profiled)"
                  PHENIX_PROFILE_TEST=1 dbus-run-session --config-file=${pkgs.dbus}/share/dbus-1/session.conf -- \
                    bash configs/phenix-shell/tests/run-headless-overview.sh "$profiled_shell"
                  QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software \
                    qmltestrunner -import ${pkgs.kdePackages.qtdeclarative}/${pkgs.kdePackages.qtbase.qtQmlPrefix} \
                      -input configs/phenix-shell/components/tests/tst_StatusStrip.qml
                  QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software \
                    qmltestrunner -import ${pkgs.kdePackages.qtdeclarative}/${pkgs.kdePackages.qtbase.qtQmlPrefix} \
                      -input configs/phenix-shell/components/tests/tst_JoinedRow.qml
                  QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software \
                    qmltestrunner -import ${pkgs.kdePackages.qtdeclarative}/${pkgs.kdePackages.qtbase.qtQmlPrefix} \
                      -input configs/phenix-shell/components/tests/tst_MarqueeLabel.qml
                  QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software \
                    qmltestrunner -import ${pkgs.kdePackages.qtdeclarative}/${pkgs.kdePackages.qtbase.qtQmlPrefix} \
                      -input configs/phenix-shell/components/tests/tst_PasswordField.qml
                  QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software \
                    qmltestrunner -import ${pkgs.kdePackages.qtdeclarative}/${pkgs.kdePackages.qtbase.qtQmlPrefix} \
                      -input configs/phenix-shell/components/tests/tst_ClockFormat.qml
                  QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software \
                    qmltestrunner -import ${pkgs.kdePackages.qtdeclarative}/${pkgs.kdePackages.qtbase.qtQmlPrefix} \
                      -input configs/phenix-shell/style/tests/tst_MotionPalette.qml
                  QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software \
                    qmltestrunner -import ${pkgs.kdePackages.qtdeclarative}/${pkgs.kdePackages.qtbase.qtQmlPrefix} \
                      -input configs/phenix-shell/style/tests/tst_DisclosureClip.qml
                  QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software \
                    qmltestrunner -import ${pkgs.kdePackages.qtdeclarative}/${pkgs.kdePackages.qtbase.qtQmlPrefix} \
                      -import configs/phenix-shell/style \
                      -input configs/phenix-shell/style/tests/tst_SharedMenus.qml
                  QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software \
                    qmltestrunner -import ${pkgs.kdePackages.qtdeclarative}/${pkgs.kdePackages.qtbase.qtQmlPrefix} \
                      -import configs/phenix-shell/style \
                      -input configs/phenix-shell/style/tests/tst_ThemeBinding.qml
                  tray_preview="$(mktemp -d)"
                  trap 'rm -rf "$tray_preview"' EXIT
                  qs_package="$(nix build --no-link --print-out-paths .#quickshell)"
                  python3 configs/phenix-shell/components/tests/render-tray.py "$tray_preview" \
                    --quickshell "$qs_package/bin/quickshell"
                '';
              };

              hypr-keymap = {
                description = "Exercise Hyprland keymap behavior";
                ci = productCi // {
                  stepName = "Hyprland keymap behavior";
                };
                runtimeInputs = pkgs: [
                  pkgs.git
                  pkgs.lua
                ];
                exec = ''
                  ${repositoryRoot}
                  lua configs/hypr/keymap/tests.lua
                '';
              };
            };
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

      maintenancePackage = maintenanceLib.mkMaintenancePackage { inherit pkgs maintenance; };
    in
    {
      packages.phenix-maintenance = maintenancePackage.package;
      apps.phenix-maintenance = maintenancePackage.app;

      devShells.default = pkgs.mkShell {
        name = "phenix-de-dev";
        packages = [
          pkgs.git
          pkgs.kdePackages.qtdeclarative
          pkgs.lua
          pkgs.nix
          config.packages.quickshell
          maintenancePackage.package
        ];
        shellHook = ''
          ${maintenancePackage.shellHook}

          echo "phenix-de dev shell"
          echo "  all:    maintenance all"
          echo "  check:  maintenance check"
          echo "  test:   maintenance test"
          echo "  fixes:  maintenance fix"
        '';
      };
    };
}
