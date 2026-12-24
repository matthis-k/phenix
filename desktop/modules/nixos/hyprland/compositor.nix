{ inputs }:
{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.phenix.de.hyprland;
  runtime = import ../../lib/hyprland-runtime.nix {
    inherit inputs pkgs cfg;
    keyboard = config.services.xserver.xkb;
  };
in
{
  config = lib.mkIf cfg.enable {
    environment.systemPackages = [
      (lib.hiPrio runtime.hyprctlFishCompletion)
      runtime.selectedPackage
    ];

    environment.sessionVariables = {
      XKB_DEFAULT_LAYOUT = config.services.xserver.xkb.layout;
      XKB_DEFAULT_VARIANT = config.services.xserver.xkb.variant;
      XKB_DEFAULT_MODEL = config.services.xserver.xkb.model;
      XKB_DEFAULT_OPTIONS = config.services.xserver.xkb.options;
      NIXOS_OZONE_WL = "1";
      QT_QPA_PLATFORM = "wayland";
      SDL_VIDEODRIVER = "wayland";
      QT_AUTO_SCREEN_SCALE_FACTOR = "1";
      QT_WAYLAND_DISABLE_WINDOWDECORATION = "1";
    };

    nix.settings = {
      extra-substituters = [ "https://hyprland.cachix.org" ];
      extra-trusted-public-keys = [
        "hyprland.cachix.org-1:a7pgxzMz7+chwVL3/pzj6jIBMioiJM7ypFP8PwtkuGc="
      ];
    };

    programs.hyprland = {
      enable = true;
      package = runtime.selectedPackage;
      portalPackage = import ./share-picker.nix {
        inherit pkgs;
        portal = cfg.portalPackage;
      };
      withUWSM = true;
      xwayland.enable = true;
    };

    fonts.packages = with pkgs; [
      nerd-fonts.hack
      noto-fonts
      noto-fonts-color-emoji
    ];
  };
}
