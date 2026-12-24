# A flake check calls this with `flake` and `system`. Standalone:
#   nix eval --impure --raw --expr "import ./tools/<this file> { }"
{
  flake ? builtins.getFlake (toString ../.),
  system ? builtins.currentSystem,
}:
let
  lib = flake.inputs.nixpkgs.lib;
  eval =
    enable: backend:
    (lib.nixosSystem {
      inherit system;
      modules = [
        flake.nixosModules.hyprland
        {
          phenix.de.hyprland = {
            enable = true;
            displayManager.enable = false;
            screenLock = {
              inherit enable backend;
            };
          };
          system.stateVersion = "26.05";
        }
      ];
    }).config;
  default = eval false "hyprlock";
  optedIn = eval true "hyprlock";
  phenix = eval true "phenix";
  disabledPhenix = eval false "phenix";
  phenixServices = phenix.systemd.user.services;
  services = optedIn.systemd.user.services;
  hasIdleConfig =
    unit:
    let
      command = unit.serviceConfig.ExecStart;
    in
    builtins.length command == 2
    && lib.head command == ""
    && lib.hasSuffix " --config ${unit.environment.XDG_CONFIG_DIRS}/hypr/hypridle.conf" (
      lib.last command
    );
  portals = builtins.map (pkg: pkg.pname or pkg.name) optedIn.xdg.portal.extraPortals;
in
assert !default.programs.hyprlock.enable;
assert !default.services.hypridle.enable;
assert !(default.systemd.user.services ? phenix-hyprlock);
assert !(disabledPhenix.systemd.user.services ? phenix-lock);
assert !(disabledPhenix.security.pam.services ? phenix-lock);
assert optedIn.programs.hyprlock.enable;
assert optedIn.services.hypridle.enable;
assert optedIn.programs.hyprland.withUWSM;
assert builtins.elem "graphical-session.target" services.hyprpolkitagent.after;
assert services.hyprpolkitagent.unitConfig.ConditionEnvironment == "WAYLAND_DISPLAY";
assert optedIn.xdg.portal.enable;
assert builtins.elem "xdg-desktop-portal-gtk" portals;
assert builtins.elem "xdg-desktop-portal-hyprland" portals;
assert builtins.elem "graphical-session.target" services.phenix-hyprlock.partOf;
assert hasIdleConfig services.hypridle;
assert lib.hasInfix " --config " services.phenix-hyprlock.serviceConfig.ExecStart;
assert !phenix.programs.hyprlock.enable;
assert phenix.services.hypridle.enable;
assert hasIdleConfig phenixServices.hypridle;
assert !(phenixServices ? phenix-hyprlock);
assert !phenix.security.pam.services.phenix-lock.allowNullPassword;
assert phenixServices.phenix-lock.unitConfig.ConditionEnvironment == "WAYLAND_DISPLAY";
assert builtins.elem "graphical-session.target" phenixServices.phenix-lock.partOf;
assert lib.hasPrefix "${
  lib.getExe flake.packages.${system}.quickshell
} " phenixServices.phenix-lock.serviceConfig.ExecStart;
assert lib.hasInfix " -p " phenixServices.phenix-lock.serviceConfig.ExecStart;
assert lib.hasSuffix " ipc call phenixLock request"
  phenixServices.phenix-lock.serviceConfig.ExecReload;
"Session NixOS options: locker off by default, opt-in Hyprlock and Phenix, UWSM, and both portal backends passed"
