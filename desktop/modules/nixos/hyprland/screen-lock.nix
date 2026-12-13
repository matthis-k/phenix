{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.phenix.de.hyprland;
  lock = cfg.screenLock;
  defaultHyprlock = lock.enable && lock.backend == "hyprlock" && !config.programs.phenix-lock.enable;
  idleConfig = import ../../lib/lock-idle-config.nix {
    inherit pkgs;
    lockerService = "phenix-hyprlock";
    lockAction = "start";
  };
in
{
  options.phenix.de.hyprland.screenLock = {
    enable = lib.mkEnableOption ''
      the Wayland screen locker and logind bridge (requires a tested unlock method)
    '';

    backend = lib.mkOption {
      type = lib.types.enum [
        "hyprlock"
        "phenix"
      ];
      default = "hyprlock";
      description = "Default locker for the Phenix Hyprland preset. Phenix can also be enabled directly via programs.phenix-lock.";
    };

    background = lib.mkOption {
      type = lib.types.enum [
        "blurred"
        "wallpaper"
      ];
      default = "wallpaper";
      description = "Default background setting for programs.phenix-lock in the Phenix Hyprland preset.";
    };

    configFile = lib.mkOption {
      type = lib.types.path;
      default = ../../../configs/hypr/hyprlock.conf;
      description = "Declarative Hyprlock configuration. Only read by the Hyprlock backend.";
    };
  };

  config = lib.mkIf cfg.enable {
    programs.phenix-lock = {
      enable = lib.mkDefault (lock.enable && lock.backend == "phenix");
      background = lib.mkDefault lock.background;
    };

    programs.hyprlock.enable = lib.mkIf defaultHyprlock true;

    systemd.user.services = lib.mkIf defaultHyprlock {
      hypridle = {
        environment.XDG_CONFIG_DIRS = lib.mkDefault "${idleConfig}";
        serviceConfig.ExecStart = lib.mkForce [
          ""
          "${lib.getExe config.services.hypridle.package} --config ${idleConfig}/hypr/hypridle.conf"
        ];
      };

      phenix-hyprlock = {
        description = "Lock the Phenix Wayland session";
        partOf = [ "graphical-session.target" ];
        after = [ "graphical-session.target" ];
        unitConfig.ConditionEnvironment = "WAYLAND_DISPLAY";
        serviceConfig = {
          Type = "exec";
          ExecStart = "${lib.getExe config.programs.hyprlock.package} --config ${lock.configFile}";
        };
      };
    };
  };
}
