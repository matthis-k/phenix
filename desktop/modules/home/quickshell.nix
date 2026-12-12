{ inputs }:
{
  config,
  lib,
  pkgs,
  ...
}:
let
  system = pkgs.stdenv.hostPlatform.system;
  shellPackage = inputs.self.packages.${system}.phenix-shell;
  iconThemeName =
    if config.stylix.polarity == "light" then config.stylix.icons.light else config.stylix.icons.dark;
  useDevConfig = config.phenix.devMode or false;
in
{
  options.phenix.de.shell = {
    trayNativeActions = lib.mkEnableOption ''
      standard StatusNotifier click and scroll actions instead of the menu-only tray
    '';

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
    };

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
        ++ lib.optionals useDevConfig [ "PHENIX_DEV=1" ];
      };
    };
  };
}
