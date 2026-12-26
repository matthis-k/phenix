{ inputs, ... }:
let
  desktopModule = import ./nixos/desktop.nix { inherit inputs; };
  hyprlandModule = import ./nixos/hyprland-base.nix { inherit inputs; };
  stylixModule = import ./nixos/stylix.nix { inherit inputs; };
  fishModule = import ./nixos/fish.nix { inherit inputs; };

  desktopHomeModule = import ./home/desktop.nix { inherit inputs; };
  hyprlandHomeModule = import ./home/hyprland.nix;
  stylixHomeModule = import ./home/stylix.nix { inherit inputs; };
  fishHomeModule = import ./home/fish.nix { inherit inputs; };
  kittyHomeModule = import ./home/kitty.nix { inherit inputs; };
  quickshellHomeModule = import ./home/quickshell.nix { inherit inputs; };
  zenBrowserHomeModule = import ./home/zen-browser.nix { inherit inputs; };
in
{
  flake = {
    nixosModules = {
      default = desktopModule;
      desktop = desktopModule;
      hyprland = hyprlandModule;
      phenixGreeter = import ./nixos/phenix-greeter.nix { inherit inputs; };
      phenixLock = import ./nixos/phenix-lock.nix { inherit inputs; };
      phenixKeyring = import ./nixos/keyring.nix { inherit inputs; };
      hyprlandCache = import ./nixos/nix-cache.nix;
      stylix = stylixModule;
      fish = fishModule;
      waylandTools = import ./nixos/wayland-tools.nix;
    };

    homeModules = {
      default = desktopHomeModule;
      desktop = desktopHomeModule;
      hyprland = hyprlandHomeModule;
      stylix = stylixHomeModule;
      fish = fishHomeModule;
      kitty = kittyHomeModule;
      quickshell = quickshellHomeModule;
      git = import ./home/git.nix;
      zenBrowser = zenBrowserHomeModule;
    };

    overlays.default = final: prev: {
      phenix = (prev.phenix or { }) // {
        inherit (inputs.self.packages.${final.system})
          fish
          git
          hyprland
          kitty
          localsend
          phenix-shell
          satty
          screenshot-tools
          starship
          zen
          ;
      };
    };
  };
}
