{ inputs, ... }:
{
  perSystem =
    { pkgs, system, ... }:
    let
      hyprlandConfig = builtins.path {
        name = "phenix-hyprland-config";
        path = ../configs/hypr;
      };

      phenixStyle = inputs.phenix-qt-lib.packages.${system}.phenix-qml-style;
      shellPlugins = import ./shell-plugins.nix {
        inherit (pkgs) lib;
        inherit (inputs) pluginList;
      };

      # The shell without its plugins and without the list that loads them.
      mkShellSources =
        profiling:
        builtins.path {
          name = "phenix-shell-sources";
          path = ../configs/phenix-shell;
          filter =
            path: type:
            !(type == "regular" && builtins.baseNameOf path == ".qmlls.ini")
            && !(builtins.elem path [
              (toString ../configs/phenix-shell/plugins)
              (toString ../configs/phenix-shell/Plugins.qml)
            ])
            && (
              profiling
              || !(builtins.elem path (
                map (name: "${toString ../configs/phenix-shell}/services/${name}") [
                  "Profiler.qml"
                  "ProfilerClock.qml"
                  "ProfilerStats.qml"
                  "ProfilerStore.qml"
                ]
              ))
            );
        };
      mkShellConfig =
        { plugins, profiling }:
        let
          selected = shellPlugins.check plugins;
        in
        pkgs.runCommand "phenix-shell-config${if profiling then "-profiled" else ""}" { } ''
          mkdir -p "$out"
          cp -R --no-preserve=mode "${mkShellSources profiling}/." "$out/"
          cp ${pkgs.writeText "Plugins.qml" (shellPlugins.loader selected)} "$out/Plugins.qml"
          mkdir "$out/plugins"
          ${pkgs.lib.concatMapStrings (plugin: ''
            cp -R --no-preserve=mode ${
              builtins.path {
                name = "phenix-shell-plugin-${plugin.id}";
                path = plugin.parts.shell;
              }
            } "$out/plugins/${plugin.id}"
          '') selected}
          ${pkgs.lib.optionalString (!profiling) ''
            cp ${../tools/profiler-disabled.qml} "$out/services/Profiler.qml"
          ''}
        '';

      configuredHyprland = inputs.self.lib.phenixHyprlandWrapper.wrap {
        pkgs = inputs.nixpkgs.legacyPackages.${system};
        configDirectory = hyprlandConfig;
        package = inputs.hyprland.packages.${system}.hyprland;
        luaVariables.monitors = [ { output = "auto"; } ];
      };

      waylandTools = import ./lib/wayland-tools.nix { inherit pkgs; };
      theme = import ./lib/theme.nix { inherit (pkgs) lib; };
      desktopIcons = theme.desktopIcons pkgs;

      # Backport the Nixpkgs 0.3.2 update without moving the shared Qt stack.
      # Use the same derivation for the installed shell and its development environment.
      quickshell = pkgs.quickshell.overrideAttrs (
        finalAttrs: previousAttrs: {
          version = "0.3.2";
          patches = (previousAttrs.patches or [ ]) ++ [
            ./patches/quickshell-greetd-cancel.patch
            ./patches/quickshell-pam-worker.patch
            ./patches/quickshell-notification-expiry.patch
            ./patches/quickshell-notification-action-token.patch
          ];
          src = pkgs.fetchFromGitea {
            domain = "git.outfoxxed.me";
            owner = "quickshell";
            repo = "quickshell";
            tag = "v${finalAttrs.version}";
            hash = "sha256-lPbqsyAD5ZoGFMZ1eqAlTULfeP5Nwhy+XvOowF7BE+E=";
          };
        }
      );

      waylandActivation = pkgs.stdenv.mkDerivation {
        pname = "phenix-wayland-activation";
        version = "1.0";
        src = ../tools/wayland-activation;
        nativeBuildInputs = [
          pkgs.cmake
          pkgs.ninja
        ];
        buildInputs = [
          pkgs.kdePackages.qtbase
          pkgs.kdePackages.qtdeclarative
          pkgs.kdePackages.kwindowsystem
        ];
        dontWrapQtApps = true;
      };

      desktopLaunch = pkgs.stdenv.mkDerivation {
        name = "phenix-desktop-launch";
        nativeBuildInputs = [ pkgs.pkg-config ];
        buildInputs = [
          pkgs.glib
          pkgs.json-glib
        ];
        buildCommand = ''
          mkdir -p "$out/bin"
          cc -Wall -Wextra -Werror ${../tools/desktop-launch.c} -o "$out/bin/phenix-desktop-launch" $(pkg-config --cflags --libs gio-unix-2.0 json-glib-1.0)
        '';
      };

      graphicalLaunch = pkgs.writeShellApplication {
        name = "phenix-graphical-launch";
        runtimeInputs = [ pkgs.uwsm ];
        text = builtins.readFile ../tools/graphical-launch.sh;
      };

      lockSession = pkgs.writeShellApplication {
        name = "phenix-lock-session";
        runtimeInputs = [
          pkgs.coreutils
          pkgs.systemd
        ];
        text = builtins.readFile ../tools/lock-session.sh;
      };

      desktopSessionSmoke = pkgs.writeShellApplication {
        name = "phenix-desktop-session-smoke";
        runtimeInputs = [
          lockSession
          pkgs.coreutils
          pkgs.gnugrep
          pkgs.systemd
          pkgs.uwsm
        ];
        text = builtins.readFile ../tools/desktop-session-smoke.sh;
      };

      shellRuntimeInputs =
        (with pkgs; [
          bash
          brightnessctl
          coreutils
          fd
          gawk
          glib
          gnugrep
          gnused
          iproute2
          networkmanager
          systemd
          util-linux
          uwsm
          wl-clipboard
          xdg-utils
        ])
        ++ [
          quickshell
          desktopLaunch
          graphicalLaunch
          lockSession
          pkgs.xdg-terminal-exec
        ]
        ++ waylandTools.packages;

      shellRuntimeCommands = [
        "annotate"
        "awk"
        "brightnessctl"
        "busctl"
        "cat"
        "df"
        "fd"
        "gio"
        "grimblast"
        "head"
        "ip"
        "loginctl"
        "mkdir"
        "nmcli"
        "notify-send"
        "phenix-desktop-launch"
        "phenix-graphical-launch"
        "phenix-lock-session"
        "printf"
        "quickshell"
        "read-image"
        "setsid"
        "sh"
        "systemctl"
        "systemd-run"
        "tesseract"
        "uwsm"
        "wl-copy"
        "wl-paste"
        "xdg-open"
        "xdg-terminal-exec"
      ];

      mkPhenixShellRunner =
        configDir:
        pkgs.writeShellApplication {
          name = "phenix-shell";
          runtimeInputs = shellRuntimeInputs;
          text = ''
            if [ "''${1:-}" = "--check-runtime" ]; then
              missing=0
              for command in ${pkgs.lib.escapeShellArgs shellRuntimeCommands}; do
                if ! command -v "$command" >/dev/null 2>&1; then
                  printf 'missing shell runtime command: %s\n' "$command" >&2
                  missing=1
                fi
              done
              for theme in ${
                pkgs.lib.escapeShellArgs [
                  desktopIcons.dark
                  desktopIcons.light
                ]
              }; do
                if [ ! -r "${desktopIcons.package}/share/icons/$theme/index.theme" ]; then
                  printf 'missing desktop icon theme: %s\n' "$theme" >&2
                  missing=1
                fi
              done
              exit "$missing"
            fi

            config_dir=${configDir}
            quickshell_args=()

            if [ "''${PHENIX_DEV:-0}" = 1 ]; then
              config_dir="''${PHENIX_DE_ROOT:-$HOME/phenix/repos/phenix/desktop}/configs/phenix-shell"
              quickshell_args+=(--verbose)
            fi

            # Preserve the desktop's data paths and explicit theme selection.
            # The packaged shell also starts from clean systemd/Wayland environments.
            export QS_ICON_THEME="''${QS_ICON_THEME:-${desktopIcons.dark}}"
            export XDG_DATA_DIRS="''${XDG_DATA_DIRS:-/usr/local/share:/usr/share}:${desktopIcons.package}/share:${pkgs.papirus-icon-theme}/share:${pkgs.kdePackages.breeze-icons}/share:${pkgs.hicolor-icon-theme}/share"

            export PHENIX_WAYLAND_ACTIVATION=1
            export QML_IMPORT_PATH="${phenixStyle}/${pkgs.kdePackages.qtbase.qtQmlPrefix}:${waylandActivation}/share/phenix-qml''${QML_IMPORT_PATH:+:$QML_IMPORT_PATH}"
            export QT_PLUGIN_PATH="${pkgs.kdePackages.kwindowsystem}/${pkgs.kdePackages.qtbase.qtPluginPrefix}''${QT_PLUGIN_PATH:+:$QT_PLUGIN_PATH}"

            exec ${pkgs.lib.getExe quickshell} -p "$config_dir" "''${quickshell_args[@]}" "$@"
          '';
        };

      # Only the listed plugins are in the shell. An empty list is the kernel alone.
      mkPhenixShell = pkgs.lib.makeOverridable (
        {
          plugins,
          profiling ? false,
        }:
        let
          shellConfig = mkShellConfig { inherit plugins profiling; };
        in
        pkgs.symlinkJoin {
          name = if profiling then "phenix-shell-profiled" else "phenix-shell";
          paths = [
            (mkPhenixShellRunner shellConfig)
            desktopLaunch
            graphicalLaunch
            lockSession
          ];
          postBuild = ''
            mkdir -p "$out/share/applications"
            ln -s \
              ${quickshell}/share/applications/org.quickshell.desktop \
              "$out/share/applications/org.quickshell.desktop"
          '';
          passthru = {
            inherit plugins;
            config = shellConfig;
          };
          meta.mainProgram = "phenix-shell";
        }
      );

      phenixShell = mkPhenixShell { plugins = shellPlugins.all; };
      profiledShell = phenixShell.override { profiling = true; };

      kitty = inputs.nix-wrapper-modules.wrappers.kitty.wrap {
        inherit pkgs;
        font = {
          name = "Hack Nerd Font";
          size = 10;
        };
        extraConfig = ''
          include ~/.config/kitty/stylix-theme.auto.conf

          ${builtins.readFile ../configs/kitty/kitty.conf}
        '';
      };

      waylandUtils = pkgs.symlinkJoin {
        name = "phenix-wayland-utils";
        paths = [
          pkgs.grim
          pkgs.slurp
          pkgs.swappy
        ]
        ++ waylandTools.packages;
      };

      phenixControlsStyle = inputs.phenix-qt-lib.packages.${system}.phenix-qt-controls-style;
      phenixStyleTest = inputs.phenix-qt-lib.packages.${system}.phenix-qml-style-test;

      mkApp = program: description: {
        type = "app";
        inherit program;
        meta.description = description;
      };
    in
    {
      legacyPackages = {
        inherit mkPhenixShell;
        shellPlugins = pkgs.lib.listToAttrs (
          map (plugin: pkgs.lib.nameValuePair plugin.id plugin) shellPlugins.all
        );
      };

      packages = {
        phenix-hyprland = configuredHyprland;
        phenix-shell = phenixShell;
        phenix-shell-config = phenixShell.config;
        phenix-shell-profiled = profiledShell;
        phenix-shell-config-profiled = profiledShell.config;
        phenix-qml-style = phenixStyle;
        phenix-qt-controls-style = phenixControlsStyle;
        phenix-qml-style-test = phenixStyleTest;
        phenix-wayland-activation = waylandActivation;
        phenix-secret-prompt = pkgs.kdePackages.callPackage ../tools/secret-prompt/package.nix {
          phenix-qml-style = phenixStyle;
        };
        phenix-keyring-unlock = pkgs.writeShellApplication {
          name = "phenix-keyring-unlock";
          runtimeInputs = [
            pkgs.oo7
            pkgs.systemd
          ];
          text = builtins.readFile ../tools/secret-prompt/unlock-at-login.sh;
        };
        inherit kitty quickshell;
        wayland-utils = waylandUtils;
        inherit (pkgs) fish starship;
      };

      apps = {
        default = mkApp "${phenixShell}/bin/phenix-shell" "Launch the Phenix desktop shell";
        phenix-desktop-session-smoke = mkApp "${pkgs.lib.getExe desktopSessionSmoke}" "Verify a running Phenix Wayland session";
        phenix-qml-style-test = mkApp "${pkgs.lib.getExe phenixStyleTest}" "Run Phenix.Style behavioral regression tests without a compositor";
        phenix-qt-controls-preview = mkApp "${phenixControlsStyle}/bin/phenix-qt-controls-preview" "Preview Phenix on standard Qt Quick Controls";
        phenix-shell = mkApp "${phenixShell}/bin/phenix-shell" "Launch the Phenix desktop shell";
        phenix-shell-profiled = mkApp "${profiledShell}/bin/phenix-shell" "Launch the shell with opt-in performance instrumentation";
        wl-copy = mkApp "${pkgs.wl-clipboard}/bin/wl-copy" "Copy data to the Wayland clipboard";
        wl-paste = mkApp "${pkgs.wl-clipboard}/bin/wl-paste" "Read data from the Wayland clipboard";
        grim = mkApp "${pkgs.grim}/bin/grim" "Capture a Wayland screenshot";
        slurp = mkApp "${pkgs.slurp}/bin/slurp" "Select a Wayland screen region";
        swappy = mkApp "${pkgs.swappy}/bin/swappy" "Annotate and edit screenshots";
        tesseract = mkApp "${pkgs.tesseract}/bin/tesseract" "Run optical character recognition";
      };
    };
}
