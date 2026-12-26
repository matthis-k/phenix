{ inputs }:
{
  config,
  lib,
  pkgs,
  ...
}:
let
  system = pkgs.stdenv.hostPlatform.system;
  shellPackage = config.phenix.de.shell.package;
  iconThemeName =
    if config.stylix.polarity == "light" then config.stylix.icons.light else config.stylix.icons.dark;
  useDevConfig = config.phenix.devMode or false;
  marquee = config.phenix.de.shell.marquee;
  marqueeEnvironment = lib.mapAttrs (_: toString) (
    lib.filterAttrs (_: value: value != null) {
      PHENIX_MARQUEE_START_PAUSE_MS = marquee.startPauseMs;
      PHENIX_MARQUEE_END_PAUSE_MS = marquee.endPauseMs;
      PHENIX_MARQUEE_PIXELS_PER_SECOND = marquee.pixelsPerSecond;
    }
  );
in
{
  options.phenix.de.shell = {
    package = lib.mkOption {
      type = lib.types.package;
      default = inputs.self.packages.${system}.phenix-shell;
      defaultText = lib.literalExpression "phenix-shell with every plugin";
      description = "The desktop shell. Override its `plugins` to choose what it loads.";
    };

    trayNativeActions = lib.mkEnableOption ''
      standard StatusNotifier click and scroll actions instead of the menu-only tray
    '';

    marquee = {
      startPauseMs = lib.mkOption {
        type = lib.types.nullOr lib.types.ints.unsigned;
        default = null;
        description = "Pause before long labels start scrolling in milliseconds. Null uses the theme default.";
      };
      endPauseMs = lib.mkOption {
        type = lib.types.nullOr lib.types.ints.unsigned;
        default = null;
        description = "Pause at the end of long labels in milliseconds. Null uses the theme default.";
      };
      pixelsPerSecond = lib.mkOption {
        type = lib.types.nullOr lib.types.ints.positive;
        default = null;
        description = "Long-label scroll speed in logical pixels per second. Null uses the theme default.";
      };
    };

    statusIndicatorStyle = lib.mkOption {
      type = lib.types.enum [
        "underline"
        "cell"
        "terminal"
        "auto"
      ];
      default = "underline";
      description = ''
        Status strip active indicator. Auto uses the terminal tab at 0–4 logical
        pixels of theme rounding, otherwise the underline. Density has no effect.
      '';
    };
  };

  config = {
    home.packages = [
      shellPackage
      pkgs.kdePackages.qtdeclarative
      pkgs.kdePackages.qt3d
      pkgs.kdePackages.qt6ct
      pkgs.kdePackages.qtbase
      pkgs.kdePackages.qttools
      pkgs.kdePackages.qt5compat
    ];

    home.sessionVariables = {
      QS_ICON_THEME = iconThemeName;
      PHENIX_STATUS_INDICATOR_STYLE = config.phenix.de.shell.statusIndicatorStyle;
      PHENIX_TRAY_NATIVE_ACTIONS = if config.phenix.de.shell.trayNativeActions then "1" else "0";
    }
    // marqueeEnvironment;

    systemd.user.services.phenix-shell = {
      Unit = {
        Description = "Phenix Quickshell session";
        After = [ "graphical-session.target" ];
        PartOf = [ "graphical-session.target" ];
      };

      Install.WantedBy = [ "graphical-session.target" ];

      Service = {
        ExecStart = lib.getExe shellPackage;
        Restart = "on-failure";
        RestartSec = "500ms";
        Environment = [
          "PATH=%h/.nix-profile/bin:/etc/profiles/per-user/%u/bin:/run/wrappers/bin:/run/current-system/sw/bin"
          "PHENIX_STATUS_INDICATOR_STYLE=${config.home.sessionVariables.PHENIX_STATUS_INDICATOR_STYLE}"
          "QS_ICON_THEME=${iconThemeName}"
          "PHENIX_TRAY_NATIVE_ACTIONS=${config.home.sessionVariables.PHENIX_TRAY_NATIVE_ACTIONS}"
        ]
        ++ lib.mapAttrsToList (key: value: "${key}=${value}") marqueeEnvironment
        ++ lib.optionals useDevConfig [ "PHENIX_DEV=1" ];
      };
    };
  };
}
