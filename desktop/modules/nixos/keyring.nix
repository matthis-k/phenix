{ inputs }:
{
  config,
  lib,
  pkgs,
  ...
}:
let
  inherit (inputs.self.packages.${pkgs.stdenv.hostPlatform.system})
    phenix-keyring-unlock
    phenix-secret-prompt
    ;
in
{
  options.programs.phenix-keyring.enable = lib.mkEnableOption ''
    a keyring for application sign-ins (the Secret Service), with a password
    dialog in the Phenix style. oo7 stores the secrets and takes over what GNOME
    Keyring stored. Logging in with a password unlocks it; after an automatic
    login it asks once, if anything is stored
  '';

  config = lib.mkIf config.programs.phenix-keyring.enable {
    services = {
      # Only one program can provide the Secret Service.
      gnome.gnome-keyring.enable = false;
      oo7.enable = true;
      dbus.packages = [ phenix-secret-prompt ];
    };
    nixpkgs.overlays = [
      (_: prev: { oo7-server = import ../lib/oo7-server.nix prev.oo7-server; })
    ];
    # The portal names GNOME as its only desktop, so select it here. This file
    # replaces the one Hyprland ships, so it repeats the default from there.
    xdg.portal.config.hyprland = {
      default = [
        "hyprland"
        "gtk"
      ];
      "org.freedesktop.impl.portal.Secret" = [ "oo7-portal" ];
    };

    systemd.user.services = {
      # oo7 offers its Qt dialog interface to KDE only, and falls back to GNOME's.
      oo7-daemon.environment.XDG_CURRENT_DESKTOP = "KDE";
      phenix-secret-prompt = {
        description = "Password dialog for the keyring";
        partOf = [ "graphical-session.target" ];
        after = [ "graphical-session.target" ];
        unitConfig.ConditionEnvironment = "WAYLAND_DISPLAY";
        serviceConfig = {
          Type = "dbus";
          BusName = "org.kde.secretprompter";
          ExecStart = "${phenix-secret-prompt}/libexec/phenix-secret-prompt";
          LimitCORE = 0;
        };
      };
      phenix-keyring-unlock = {
        description = "Ask once for the keyring password after login";
        wantedBy = [ "graphical-session.target" ];
        partOf = [ "graphical-session.target" ];
        after = [
          "graphical-session.target"
          "oo7-daemon.service"
        ];
        unitConfig.ConditionEnvironment = "WAYLAND_DISPLAY";
        serviceConfig = {
          Type = "exec";
          ExecStart = lib.getExe phenix-keyring-unlock;
        };
      };
    };
  };
}
