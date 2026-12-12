{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.phenix.de.hyprland;
in
{
  config = lib.mkIf cfg.enable {
    environment.systemPackages = with pkgs; [
      brightnessctl
      hyprpolkitagent
      playerctl
      wireplumber
      xdg-terminal-exec
    ];

    security.polkit.enable = true;

    services = {
      dbus.enable = true;
      power-profiles-daemon.enable = true;
      upower.enable = true;
    };

    systemd.user.services.hyprpolkitagent = {
      enable = true;
      description = "HyprPolkitAgent Service";
      wantedBy = [ "graphical-session.target" ];
      partOf = [ "graphical-session.target" ];
      serviceConfig = {
        Type = "simple";
        ExecStart = "${pkgs.hyprpolkitagent}/libexec/hyprpolkitagent";
      };
    };
  };
}
