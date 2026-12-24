{ inputs }:
{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.programs.phenix-lock;
  inherit (inputs.self.packages.${pkgs.stdenv.hostPlatform.system})
    quickshell
    phenix-lock-config
    phenix-lock-background
    phenix-qml-style
    ;
  keyboard = config.services.xserver.xkb;
  phenixLocker = "${lib.getExe quickshell} -p ${phenix-lock-config}/lock";
  idleConfig = import ../lib/lock-idle-config.nix {
    inherit pkgs;
    lockerService = "phenix-lock";
    lockAction = "reload-or-restart";
  };
in
{
  options.programs.phenix-lock = {
    enable = lib.mkEnableOption "the Phenix Wayland session locker";
    background = lib.mkOption {
      type = lib.types.enum [
        "blurred"
        "wallpaper"
      ];
      default = "wallpaper";
      description = "Opaque Rising wallpaper or an opt-in degraded pre-lock snapshot. Raw pixels are never stored.";
    };
  };

  config = lib.mkIf cfg.enable {
    # Never change login credentials or system-wide PAM.
    security.pam.services.phenix-lock.allowNullPassword = false;
    services.hypridle.enable = lib.mkDefault true;

    systemd.user.services = {
      # Users with an existing idle policy can configure its command explicitly.
      hypridle = lib.mkIf config.services.hypridle.enable {
        environment.XDG_CONFIG_DIRS = lib.mkDefault "${idleConfig}";
        # The vendor unit already has ExecStart; clear it before replacing it.
        serviceConfig.ExecStart = lib.mkDefault [
          ""
          "${lib.getExe config.services.hypridle.package} --config ${idleConfig}/hypr/hypridle.conf"
        ];
      };

      phenix-lock = {
        description = "Lock the Phenix Wayland session";
        partOf = [ "graphical-session.target" ];
        after = [ "graphical-session.target" ];
        unitConfig.ConditionEnvironment = "WAYLAND_DISPLAY";
        serviceConfig = {
          Type = "exec";
          ExecStart = phenixLocker;
          # Ask the existing process to lock. Never replace a live lock owner.
          ExecReload = "${phenixLocker} ipc call phenixLock request";
          Environment = [
            "PHENIX_DEFAULT_TIME_LOCALE=${config.i18n.extraLocaleSettings.LC_TIME or config.i18n.defaultLocale}"
            "QML_IMPORT_PATH=${phenix-qml-style}/${pkgs.kdePackages.qtbase.qtQmlPrefix}"
            "QT_QPA_PLATFORM=wayland"
            "QS_ICON_THEME=Adwaita"
            "XDG_DATA_DIRS=${pkgs.adwaita-icon-theme}/share:/run/current-system/sw/share"
            "PHENIX_LOCK_BACKGROUND=${cfg.background}"
            "PHENIX_LOCK_CAPTURE_HELPER=${lib.getExe phenix-lock-background}"
            "PHENIX_LOCK_BLURRED_FILE=%t/phenix-lock/background.png"
            "PHENIX_LOCK_KEYBOARD=${lib.head (lib.splitString "," keyboard.layout)}"
            "XKB_DEFAULT_LAYOUT=${keyboard.layout}"
            "XKB_DEFAULT_VARIANT=${keyboard.variant}"
            "XKB_DEFAULT_MODEL=${keyboard.model}"
            "XKB_DEFAULT_OPTIONS=${keyboard.options}"
            "PHENIX_LOCK_BUSCTL=${pkgs.systemd}/bin/busctl"
          ];
          UMask = "0077";
          LimitCORE = 0;
        };
      };
    };
  };
}
