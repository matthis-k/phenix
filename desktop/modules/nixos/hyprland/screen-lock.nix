{ inputs }:
{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.phenix.de.hyprland;
  lock = cfg.screenLock;
  usePhenix = lock.backend == "phenix";
  lockerService = if usePhenix then "phenix-lock" else "phenix-hyprlock";
  inherit (inputs.self.packages.${pkgs.stdenv.hostPlatform.system})
    quickshell
    phenix-lock-config
    phenix-lock-background
    ;
  keyboard = config.services.xserver.xkb;
  phenixLocker = "${lib.getExe quickshell} -p ${phenix-lock-config}/lock";
  loginctl = "${pkgs.systemd}/bin/loginctl";
  systemctl = "${pkgs.systemd}/bin/systemctl";
  lockAction = if usePhenix then "reload-or-restart" else "start";
  setLockedHint = "${pkgs.systemd}/bin/busctl --system call org.freedesktop.login1 /org/freedesktop/login1/session/auto org.freedesktop.login1.Session SetLockedHint b";
  idleConfig = pkgs.writeText "phenix-hypridle.conf" ''
    general {
        lock_cmd = ${systemctl} --user ${lockAction} ${lockerService}.service
        on_lock_cmd = ${setLockedHint} true
        on_unlock_cmd = ${setLockedHint} false
        before_sleep_cmd = ${loginctl} lock-session auto
        inhibit_sleep = 3
    }
  '';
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
      description = "Locker implementation. The opt-in Phenix locker uses Quickshell and a dedicated PAM service.";
    };

    background = lib.mkOption {
      type = lib.types.enum [
        "blurred"
        "wallpaper"
      ];
      default = "wallpaper";
      description = "Opaque Rising wallpaper or an opt-in degraded pre-lock snapshot. Raw pixels are never stored.";
    };

    configFile = lib.mkOption {
      type = lib.types.path;
      default = ../../../configs/hypr/hyprlock.conf;
      description = "Declarative Hyprlock configuration. Only read by the Hyprlock backend.";
    };
  };

  config = lib.mkIf (cfg.enable && lock.enable) {
    # Use the NixOS locker-specific PAM service as provided; do not change
    # credentials or global PAM policy.
    programs.hyprlock.enable = lib.mkIf (!usePhenix) true;
    services.hypridle.enable = true;
    security.pam.services.phenix-lock = lib.mkIf usePhenix {
      allowNullPassword = false;
    };

    systemd.user.services = {
      hypridle.serviceConfig.ExecStart = lib.mkForce "${lib.getExe config.services.hypridle.package} --config ${idleConfig}";

      # Coalesce repeated lock requests. No unlock command is exposed here;
      # only the locker can finish authentication and unlock the compositor.
      ${lockerService} = {
        description = "Lock the Phenix Wayland session";
        partOf = [ "graphical-session.target" ];
        after = [ "graphical-session.target" ];
        unitConfig.ConditionEnvironment = "WAYLAND_DISPLAY";
        serviceConfig = {
          Type = "exec";
          ExecStart =
            if usePhenix then
              phenixLocker
            else
              "${lib.getExe config.programs.hyprlock.package} --config ${lock.configFile}";
        }
        // lib.optionalAttrs usePhenix {
          # Reload asks the existing process to lock. It does not reload QML
          # or replace a process that may still own the compositor lock.
          ExecReload = "${phenixLocker} ipc call phenixLock request";
          Environment = [
            "QT_QPA_PLATFORM=wayland"
            "QS_ICON_THEME=Adwaita"
            "XDG_DATA_DIRS=${pkgs.adwaita-icon-theme}/share:/run/current-system/sw/share"
            "PHENIX_LOCK_BACKGROUND=${lock.background}"
            "PHENIX_LOCK_CAPTURE_HELPER=${lib.getExe phenix-lock-background}"
            "PHENIX_LOCK_BLURRED_FILE=%t/phenix-lock/background.png"
            "PHENIX_LOCK_KEYBOARD=${lib.head (lib.splitString "," keyboard.layout)}"
            "PHENIX_LOCK_BUSCTL=${pkgs.systemd}/bin/busctl"
          ];
          UMask = "0077";
          LimitCORE = 0;
        };
      };
    };
  };
}
