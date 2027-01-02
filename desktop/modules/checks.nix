# Every build and test is a flake check: `nix flake check` runs what CI runs,
# and CI builds them with the backend chosen in development.nix.
{ inputs, ... }:
{
  perSystem =
    {
      config,
      lib,
      pkgs,
      system,
      ...
    }:
    let
      inherit (config) packages;
      qtQml = "${pkgs.kdePackages.qtdeclarative}/${pkgs.kdePackages.qtbase.qtQmlPrefix}";
      styleQml = "${packages.phenix-qml-style}/${pkgs.kdePackages.qtbase.qtQmlPrefix}";
      src = lib.cleanSource ../.;
      dbusSession = "dbus-run-session --config-file=${pkgs.dbus}/share/dbus-1/session.conf --";

      # Run a test script from a writable copy of the repository, with the
      # per-user directories a desktop session expects.
      test =
        name: runtimeInputs: script:
        pkgs.runCommand "phenix-de-test-${name}"
          {
            nativeBuildInputs = [ pkgs.coreutils ] ++ runtimeInputs;
            QML_IMPORT_PATH = styleQml;
            QT_QPA_PLATFORM = "offscreen";
            QT_QUICK_BACKEND = "software";
            # Qt warns on stderr under the C locale, which tests that parse output reject.
            LANG = "C.UTF-8";
            LC_ALL = "C.UTF-8";
            FONTCONFIG_FILE = pkgs.makeFontsConf { fontDirectories = [ pkgs.dejavu_fonts ]; };
          }
          ''
            export HOME="$TMPDIR/home" XDG_RUNTIME_DIR="$TMPDIR/runtime"
            mkdir -p "$HOME" "$XDG_RUNTIME_DIR"
            chmod 700 "$XDG_RUNTIME_DIR"
            cp -r ${src} repo
            chmod -R u+w repo
            cd repo
            # The sandbox has no /usr/bin/env: point scripts, and the stub
            # commands the tests write, at the build's own interpreters.
            patchShebangs --build . >/dev/null
            find . -name '*.sh' -exec sed -i "s|#!/usr/bin/env bash|#!$(command -v bash)|" {} +
            ${script}
            touch "$out"
          '';

      # NixOS option tests are evaluations: evaluating them is the test.
      evaluation =
        name: file:
        pkgs.writeText "phenix-de-test-${name}" (
          import file {
            flake = inputs.self;
            inherit system;
          }
        );

      qmlUnit = file: ''
        qmltestrunner -import ${qtQml} ${file}
      '';
    in
    lib.optionalAttrs (system == "x86_64-linux") {
      checks = {
        # Packages: built once, then reused by the tests below and by consumers.
        inherit (packages)
          phenix-shell
          phenix-shell-profiled
          phenix-shell-config
          phenix-shell-config-profiled
          quickshell
          ;

        grub-theme = import ../tools/test-grub-theme.nix {
          flake = inputs.self;
          inherit system;
        };
        session-options = evaluation "session-options" ../tools/test-session-options.nix;
        auth-modules = evaluation "auth-modules" ../tools/test-auth-modules.nix;
        fingerprint-options = evaluation "fingerprint-options" ../tools/test-fingerprint-options.nix;

        shell-runtime = test "shell-runtime" [ ] ''
          ${packages.phenix-shell}/bin/phenix-shell --check-runtime
        '';

        session-tools = test "session-tools" [ pkgs.bash ] ''
          bash tools/test-session-tools.sh
        '';

        configured-programs =
          test "configured-programs"
            [ pkgs.bash pkgs.gnugrep pkgs.jq packages.fish packages.git packages.starship ]
            ''
              bash tools/test-configured-programs.sh
            '';

        zen-extension-defaults = test "zen-extension-defaults" [ pkgs.bash pkgs.jq ] ''
          bash tools/test-zen-extension-defaults.sh
        '';

        qml-services = test "qml-services" [ pkgs.bash pkgs.kdePackages.qtdeclarative ] ''
          for tests in plugins/{network,vpn}/tests plugins/power/tests/{brightness,keyboard-backlight}; do
            QMLTEST_IMPORT=${qtQml} bash configs/phenix-shell/$tests/run.sh
          done
        '';

        qml-components =
          test "qml-components"
            [
              pkgs.kdePackages.qtdeclarative
              pkgs.python3
            ]
            ''
              qmltestrunner -import ${qtQml} \
                -import configs/phenix-shell/animations/tests/imports \
                -input configs/phenix-shell/animations/tests/tst_TransitionListDelegate.qml
              ${lib.concatMapStrings
                (name: qmlUnit "-input configs/phenix-shell/components/tests/tst_${name}.qml")
                [
                  "StatusStrip"
                  "JoinedRow"
                  "MarqueeLabel"
                  "PasswordField"
                  "ClockFormat"
                  "OverflowScrollPolicy"
                ]
              }
              ${qmlUnit "-input configs/phenix-shell/plugins/bluetooth/tests/tst_bluetooth_launcher_operations.qml"}
              python3 configs/phenix-shell/components/tests/run-active-indicator.py \
                --qt-import-path ${qtQml}
            '';

        # What the launcher finds, ranks and does with fixtures for the services.
        launcher-results =
          test "launcher-results"
            [
              pkgs.bash
              pkgs.nodejs
              pkgs.kdePackages.qtdeclarative
              pkgs.python3
              pkgs.glib
            ]
            ''
              export QML_IMPORT_PATH="${qtQml}:$QML_IMPORT_PATH"
              node --test configs/phenix-shell/plugins/launcher/tests/files-web.cjs
              bash configs/phenix-shell/plugins/launcher/tests/run-file-actions-tests.sh
              bash configs/phenix-shell/plugins/launcher/tests/run-wifi-connect-tests.sh
              bash configs/phenix-shell/plugins/launcher/tests/run-intent-audit.sh
            '';

        desktop-launch =
          test "desktop-launch"
            [
              pkgs.dbus
              (pkgs.python3.withPackages (ps: [ ps.dbus-next ]))
            ]
            ''
              PHENIX_TEST_DESKTOP_DBUS=1 ${dbusSession} \
                python3 tools/test-desktop-launch.py ${packages.phenix-shell}/bin/phenix-desktop-launch
            '';

        headless-overview =
          test "headless-overview"
            [
              pkgs.bash
              pkgs.dbus
              pkgs.sway
              pkgs.grim
              pkgs.jq
              pkgs.glib
              (pkgs.python3.withPackages (ps: [ ps.dbus-next ]))
            ]
            ''
              ${dbusSession} bash configs/phenix-shell/tests/run-headless-overview.sh \
                ${packages.phenix-shell} ${packages.quickshell} ${packages.phenix-shell-config}
            '';

        headless-overview-profiled =
          test "headless-overview-profiled"
            [
              pkgs.bash
              pkgs.dbus
              pkgs.sway
              pkgs.grim
              pkgs.jq
              pkgs.glib
              (pkgs.python3.withPackages (ps: [ ps.dbus-next ]))
            ]
            ''
              for component in ProfilerStore ProfilerClock ProfilerStats; do
                test ! -e ${packages.phenix-shell-config}/services/$component.qml
                test -f ${packages.phenix-shell-config-profiled}/services/$component.qml
              done
              PHENIX_PROFILE_TEST=1 ${dbusSession} \
                bash configs/phenix-shell/tests/run-headless-overview.sh ${packages.phenix-shell-profiled}
            '';

        shell-plugins =
          let
            inherit (config.legacyPackages) mkPhenixShell shellPlugins;
            all = packages.phenix-shell.plugins;
            ids = map (plugin: plugin.id);
            # Leaves out a plugin and those that require it.
            without = id: lib.filter (plugin: plugin.id != id && !(lib.elem id (plugin.requires or [ ]))) all;
            sample = {
              id = "sample";
              parts.shell = ../configs/phenix-shell/tests/sample-plugin;
            };
            selections = [
              [ ]
              [ sample ]
            ]
            ++ map without (ids all);
            evaluates = plugins: (builtins.tryEval (mkPhenixShell { inherit plugins; }).drvPath).success;
          in
          # A missing requirement and a repeated plugin fail before anything builds.
          assert !evaluates [ shellPlugins.windowPreview ];
          assert
            !evaluates [
              shellPlugins.bar
              shellPlugins.bar
            ];
          test "shell-plugins"
            [
              pkgs.bash
              pkgs.dbus
              pkgs.sway
              pkgs.jq
              pkgs.python3
            ]
            ''
              if ! diff configs/phenix-shell/Plugins.qml ${packages.phenix-shell-config}/Plugins.qml; then
                echo "Plugins.qml differs from the plugin list. Its first lines say how to update it." >&2
                exit 1
              fi
              if grep -rnwE '${lib.concatStringsSep "|" (ids all)}' configs/phenix-shell/kernel; then
                echo "The kernel names a plugin." >&2
                exit 1
              fi
              python3 configs/phenix-shell/tests/check-domain-boundaries.py
              ${dbusSession} bash configs/phenix-shell/tests/run-plugin-selections.sh ${
                lib.escapeShellArgs (
                  lib.concatMap (plugins: [
                    (mkPhenixShell { inherit plugins; })
                    (lib.concatStringsSep "," (ids plugins))
                  ]) selections
                )
              }
            '';

        secret-prompt =
          test "secret-prompt"
            [
              pkgs.bash
              pkgs.dbus
              pkgs.grim
              pkgs.jq
              pkgs.oo7
              pkgs.sway
              pkgs.systemd
              pkgs.wtype
              packages.phenix-keyring-unlock
            ]
            ''
              export XDG_DATA_DIRS=${packages.phenix-secret-prompt}/share XDG_DATA_HOME="$TMPDIR/data"
              ${dbusSession} bash tools/secret-prompt/test.sh \
                ${import ./lib/oo7-server.nix pkgs.oo7-server}/libexec/oo7-daemon "$TMPDIR/secret-prompt"
              mkdir "$out"
              cp "$TMPDIR"/secret-prompt/*.png "$out"
            '';

        tray-render = test "tray-render" [ pkgs.python3 ] ''
          python3 configs/phenix-shell/components/tests/render-tray.py "$TMPDIR/tray" \
            --quickshell ${packages.quickshell}/bin/quickshell
        '';

        hypr-keymap = test "hypr-keymap" [ pkgs.lua ] ''
          lua configs/hypr/keymap/tests.lua
        '';
      };
    };
}
