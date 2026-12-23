{
  description = "Phenix desktop environment";

  nixConfig = {
    extra-substituters = [ "https://hyprland.cachix.org" ];
    extra-trusted-public-keys = [
      "hyprland.cachix.org-1:a7pgxzMz7+chwVL3/pzj6jIBMioiJM7ypFP8PwtkuGc="
    ];
  };

  inputs = {
    flake-parts.follows = "phenix-pins/flake-parts";
    phenix-pins = {
      url = "github:matthis-k/phenix-pins";
      inputs.phenix-flake-ci.follows = "phenix-flake-ci";
    };
    phenix-flake-ci.url = "github:matthis-k/phenix-flake-ci";
    nixpkgs.follows = "phenix-pins/nixpkgs";
    home-manager.follows = "phenix-pins/home-manager";

    phenix-qt-lib = {
      url = "github:matthis-k/phenix-qt-lib/30d80e637fa3a2861224b81edfca045e7ce3be25";
      inputs = {
        flake-parts.follows = "flake-parts";
        nixpkgs.follows = "nixpkgs";
        phenix-flake-ci.follows = "phenix-flake-ci";
        phenix-pins.follows = "phenix-pins";
      };
    };

    # Keeps its own nixpkgs (phenix-pins lib.independentNixpkgs).
    hyprland.follows = "phenix-pins/hyprland";

    nix-wrapper-modules.follows = "phenix-pins/nix-wrapper-modules";

    nix-index-database = {
      url = "github:nix-community/nix-index-database";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    stylix = {
      url = "github:nix-community/stylix";
      inputs = {
        nixpkgs.follows = "nixpkgs";
        flake-parts.follows = "flake-parts";
      };
    };

    catppuccin-breeze-cursors = {
      url = "github:matthis-k/breeze-catppuccin";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    zen-flake = {
      url = "github:0xc000022070/zen-browser-flake";
      inputs.nixpkgs.follows = "nixpkgs";
      inputs.home-manager.follows = "home-manager";
    };

    firefox-addons = {
      url = "gitlab:rycee/nur-expressions?dir=pkgs/firefox-addons";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    inputs@{ flake-parts, ... }:
    flake-parts.lib.mkFlake { inherit inputs; } {
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      imports = [
        ./modules/wrappers/hyprland.nix
        ./modules/outputs.nix
        ./modules/package.nix
        ./modules/greeter.nix
        ./modules/development.nix
        ./modules/checks.nix
      ];
      flake.flakeModules.default = import ./modules/overlay.nix;
    };
}
