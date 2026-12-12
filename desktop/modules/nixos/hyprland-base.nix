{ inputs }:
{
  imports = [
    (import ./hyprland/options.nix { inherit inputs; })
    (import ./hyprland/compositor.nix { inherit inputs; })
    ./hyprland/session-services.nix
    (import ./hyprland/screen-lock.nix { inherit inputs; })
    (import ./hyprland/display-manager.nix { inherit inputs; })
    ./hyprland/portals.nix
    (import ./hyprland/runtime-config.nix { inherit inputs; })
  ];
}
