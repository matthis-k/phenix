let
  flake = builtins.getFlake (toString ../.);
  lib = flake.inputs.nixpkgs.lib;
  eval =
    enable:
    (lib.nixosSystem {
      system = builtins.currentSystem;
      modules = [
        flake.nixosModules.hyprland
        {
          phenix.de.hyprland = {
            enable = true;
            displayManager.enable = false;
            screenLock.enable = enable;
          };
          system.stateVersion = "26.05";
        }
      ];
    }).config;
  default = eval false;
  optedIn = eval true;
  services = optedIn.systemd.user.services;
  portals = builtins.map (pkg: pkg.pname or pkg.name) optedIn.xdg.portal.extraPortals;
in
assert !default.programs.hyprlock.enable;
assert !default.services.hypridle.enable;
assert !(default.systemd.user.services ? phenix-hyprlock);
assert optedIn.programs.hyprlock.enable;
assert optedIn.services.hypridle.enable;
assert optedIn.programs.hyprland.withUWSM;
assert optedIn.xdg.portal.enable;
assert builtins.elem "xdg-desktop-portal-gtk" portals;
assert builtins.elem "xdg-desktop-portal-hyprland" portals;
assert builtins.elem "graphical-session.target" services.phenix-hyprlock.partOf;
assert lib.hasInfix " --config " services.hypridle.serviceConfig.ExecStart;
assert lib.hasInfix " --config " services.phenix-hyprlock.serviceConfig.ExecStart;
"Session NixOS options: locker off by default, opt-in Hyprlock/Hypridle, UWSM, and both portal backends passed"
