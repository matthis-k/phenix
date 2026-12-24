{ config, lib, ... }:
let
  cfg = config.phenix.de.hyprland;
  dm = cfg.displayManager;
in
{
  config = lib.mkIf cfg.enable {
    services.xserver.enable = true;
    services.displayManager = {
      defaultSession = lib.mkIf (dm.enable || config.services.displayManager.phenix.enable) (
        lib.mkDefault "hyprland-uwsm"
      );

      # The Phenix desktop preset is only a default policy, not the greeter implementation.
      phenix = {
        enable = lib.mkDefault (dm.enable && dm.backend == "phenix");
        fingerprint.enable = lib.mkDefault dm.fingerprint.enable;
      };

      sddm =
        lib.mkIf (dm.enable && dm.backend == "sddm" && !config.services.displayManager.phenix.enable)
          {
            enable = lib.mkDefault true;
            wayland.enable = lib.mkDefault true;
          };
    };
  };
}
