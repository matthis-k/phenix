{ inputs }:
{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.phenix.de.hyprland;
  dm = cfg.displayManager;
  sessionDir = "${config.services.displayManager.sessionData.desktops}/share/wayland-sessions";
  keyboard = config.services.xserver.xkb;
  primary = value: lib.head (lib.splitString "," value);
  greeter = inputs.self.packages.${pkgs.stdenv.hostPlatform.system}.phenix-greeter;
  session = pkgs.writeShellScript "phenix-greetd-session" ''
    exec ${lib.getExe pkgs.uwsm} start -- hyprland.desktop
  '';
in
{
  config = lib.mkIf cfg.enable {
    assertions = lib.optionals (dm.enable && dm.backend == "phenix") [
      {
        assertion = !config.services.displayManager.autoLogin.enable;
        message = "Disable displayManager.autoLogin before trying the opt-in Phenix greeter.";
      }
    ];

    systemd.services.greetd.environment = lib.mkIf (dm.enable && dm.backend == "phenix") {
      XKB_DEFAULT_LAYOUT = primary keyboard.layout;
      XKB_DEFAULT_VARIANT = primary keyboard.variant;
      XKB_DEFAULT_MODEL = keyboard.model;
      XKB_DEFAULT_OPTIONS = keyboard.options;
      PHENIX_GREETER_HIDDEN_USERS = builtins.toJSON config.services.displayManager.hiddenUsers;
      LANG = config.i18n.defaultLocale;
    };

    security.pam.services.greetd.allowNullPassword = lib.mkIf (dm.enable && dm.backend == "phenix") (
      lib.mkForce false
    );

    services = {
      accounts-daemon.enable = lib.mkIf (dm.enable && dm.backend == "phenix") true;
      xserver.enable = true;

      displayManager = lib.mkIf dm.enable {
        defaultSession = "hyprland-uwsm";
        sddm = lib.mkIf (dm.backend == "sddm") {
          enable = true;
          wayland.enable = true;
        };
      };

      greetd = lib.mkIf (dm.enable && dm.backend == "phenix") {
        enable = true;
        settings.default_session.command = "${lib.getExe pkgs.cage} -- ${lib.getExe greeter} ${session} ${sessionDir} hyprland-uwsm";
      };
    };
  };
}
