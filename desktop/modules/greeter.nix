{ inputs, ... }: {
  perSystem =
    { config, pkgs, ... }:
    let
      quickshell = config.packages.quickshell;
      python = pkgs.python3.withPackages (ps: [ ps.pygobject3 ]);
      typelibPath = "${pkgs.glib}/lib/girepository-1.0";
      accounts = pkgs.writeShellApplication {
        name = "phenix-greeter-accounts";
        runtimeEnv.GI_TYPELIB_PATH = typelibPath;
        text = ''
          exec ${python}/bin/python3 ${../configs/phenix-greeter/accounts.py}
        '';
      };
      sessions = pkgs.writeShellApplication {
        name = "phenix-greeter-sessions";
        runtimeEnv.GI_TYPELIB_PATH = typelibPath;
        text = ''
          exec ${python}/bin/python3 ${../configs/phenix-greeter/sessions.py} "$@"
        '';
      };
      fingerprint = pkgs.writeShellApplication {
        name = "phenix-greeter-fingerprint";
        runtimeEnv.GI_TYPELIB_PATH = typelibPath;
        text = ''
          exec ${python}/bin/python3 ${../configs/phenix-greeter/fingerprint.py}
        '';
      };
      styleModule = "${config.packages.phenix-qml-style}/${pkgs.kdePackages.qtbase.qtQmlPrefix}/Phenix/Style";
      sharedControls = ../configs/phenix-shell/components;
      sharedAnimations = ../configs/phenix-shell/animations;
      greeterConfig = pkgs.runCommand "phenix-greeter-config" { } ''
        mkdir -p "$out/phenix-greeter/theme" "$out/phenix-greeter/assets"
        cp ${../configs/phenix-greeter/shell.qml} "$out/phenix-greeter/shell.qml"
        cp ${../configs/phenix-shell/services/PhenixTheme.qml} "$out/phenix-greeter/theme/PhenixTheme.qml"
        cp ${sharedControls}/{SessionActionIcon,LockSessionIconButton,JoinedSurface,JoinedRow,AuthPowerRow,SessionConfirmation}.qml "$out/phenix-greeter/theme/"
        mkdir -p "$out/phenix-greeter/style/Phenix"
        ln -s "${styleModule}" "$out/phenix-greeter/style/Phenix/Style"
        cp ${../configs/phenix-greeter/fingerprint-blue.svg} "$out/phenix-greeter/assets/fingerprint-blue.svg"
        sed -e 's/width="3840" height="2160" viewBox="0 0 3840 2160"/width="1360" height="1260" viewBox="1240 450 1360 1260"/' \
          -e '/<rect width="3840" height="2160" fill="url(#background)"\/>/d' \
          ${../configs/phenix-shell/assets/frontal-phenix-wallpaper.svg} > "$out/phenix-greeter/assets/rising.svg"
      '';
      capturePython = pkgs.python3.withPackages (ps: [ ps.pillow ]);
      captureHelper = pkgs.writeShellApplication {
        name = "phenix-lock-background";
        text = ''
          exec ${capturePython}/bin/python3 ${../configs/lock/lock-background.py} ${pkgs.lib.getExe pkgs.grim} "$@"
        '';
      };
      lockConfig = pkgs.runCommand "phenix-lock-config" { } ''
        mkdir -p "$out/lock/theme" "$out/lock/assets" "$out/lock/components" "$out/lock/animations"
        cp ${../configs/lock/shell.qml} "$out/lock/shell.qml"
        cp ${../configs/phenix-shell/services/PhenixTheme.qml} "$out/lock/theme/PhenixTheme.qml"
        cp ${sharedControls}/{SessionActionIcon,LockSessionIconButton,JoinedSurface,JoinedRow,AuthPowerRow,SessionConfirmation}.qml "$out/lock/theme/"
        mkdir -p "$out/lock/style/Phenix"
        ln -s "${styleModule}" "$out/lock/style/Phenix/Style"
        cp ${../configs/phenix-shell/assets/frontal-phenix-wallpaper.svg} "$out/lock/assets/rising-phenix.svg"
        mkdir -p "$out/lock/media/icons"
        cp -r ${../configs/phenix-shell/media}/. "$out/lock/media/"
        for icon in audio-x-generic go-jump list-add list-remove media-playback-pause \
          media-playback-start media-playback-stop media-playlist-repeat-song media-playlist-repeat \
          media-playlist-shuffle media-skip-backward media-skip-forward view-more; do
          asset="$(find ${pkgs.adwaita-icon-theme}/share/icons/Adwaita/symbolic \
            -name "$icon-symbolic.svg" -print -quit)"
          test -n "$asset"
          cp -L "$asset" "$out/lock/media/icons/$icon-symbolic.svg"
        done
        cp -r ${../configs/lock/services} "$out/lock/services"
        cp ${sharedControls}/{ActionButton,DashboardIconButton,Icon,WifiSignalGlyph,StyledSlider,InteractiveButton,ActiveIndicator,JoinedSurface,JoinedRow,ControlGroup,SemanticLabel,ShellTooltip,ShellTooltipBubble,ShellTooltipLayer,MarqueeLabel}.qml "$out/lock/components/"
        cp ${sharedControls}/BuiltInGlyphs.js "$out/lock/components/"
        cp -R ${../configs/phenix-shell/assets/status} "$out/lock/assets/status"
        if [[ -f ${sharedControls}/TooltipPlacement.js ]]; then
          cp ${sharedControls}/TooltipPlacement.js "$out/lock/components/"
        fi
        cp ${sharedAnimations}/{StateColorBehavior,ColorBehavior,ScaleBehavior,NumberBehavior}.qml "$out/lock/animations/"
      '';
      greeter = pkgs.writeShellApplication {
        name = "phenix-greeter";
        text = ''
          if [[ $# -lt 1 || $# -gt 3 || "$1" != /* || ! -x "$1" ]]; then
            printf '%s\n' 'usage: phenix-greeter /absolute/default-session [/absolute/session-directory [default-session-id]]' >&2
            exit 2
          fi
          export PHENIX_GREETER_SESSION="$1"
          export PHENIX_GREETER_SESSION_DIR="''${2:-}"
          export PHENIX_GREETER_DEFAULT_ID="''${3:-}"
          export PHENIX_GREETER_FINGERPRINT_HELPER="${pkgs.lib.getExe fingerprint}"
          export PHENIX_GREETER_ACCOUNTS_HELPER="${pkgs.lib.getExe accounts}"
          export PHENIX_GREETER_SESSION_HELPER="${pkgs.lib.getExe sessions}"
          exec ${pkgs.lib.getExe quickshell} -p "${greeterConfig}/phenix-greeter"
        '';
      };
    in
    {
      packages = {
        phenix-greeter = greeter;
        phenix-greeter-config = greeterConfig;
        phenix-greeter-sessions = sessions;
        phenix-lock-config = lockConfig;
        phenix-lock-background = captureHelper;
        phenix-lock-vm = import ../configs/lock/tests/vm.nix {
          inherit
            pkgs
            quickshell
            lockConfig
            captureHelper
            ;
          lockModule = import ./nixos/phenix-lock.nix { inherit inputs; };
        };
        phenix-greeter-vm = import ../configs/phenix-greeter/tests/vm.nix {
          inherit pkgs;
          greeterModule = import ./nixos/phenix-greeter.nix { inherit inputs; };
        };
      }
      // pkgs.lib.optionalAttrs pkgs.stdenv.hostPlatform.isx86_64 (
        let
          bootVm = import ../configs/phenix-greeter/tests/boot-vm.nix {
            desktop = inputs.self;
            inherit pkgs;
          };
        in
        {
          phenix-boot-vm = bootVm;
          phenix-boot-vm-driver = bootVm.driver;
        }
      );
    };
}
