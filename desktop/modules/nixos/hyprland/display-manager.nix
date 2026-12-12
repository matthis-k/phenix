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

    services = {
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
        settings.default_session.command = "${lib.getExe pkgs.cage} -- ${lib.getExe greeter} ${session}";
      };
    };
  };
}
