{
  description = "Phenix: agent, canvas, desktop and editor in one repository";

  nixConfig = {
    extra-substituters = [
      "https://hyprland.cachix.org"
    ];
    extra-trusted-public-keys = [
      "hyprland.cachix.org-1:a7pgxzMz7+chwVL3/pzj6jIBMioiJM7ypFP8PwtkuGc="
    ];
  };

  # The only upstream versions in this repository. Program folders have no
  # flake.lock; nix/programs.nix hands them these inputs.
  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    flake-parts = {
      url = "github:hercules-ci/flake-parts";
      inputs.nixpkgs-lib.follows = "nixpkgs";
    };
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    home-manager = {
      url = "github:nix-community/home-manager";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    nix-wrapper-modules = {
      url = "github:BirdeeHub/nix-wrapper-modules";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    # Keeps its own nixpkgs so that Hyprland's binary cache applies.
    hyprland.url = "github:hyprwm/Hyprland/v0.57.2";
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
      inputs = {
        nixpkgs.follows = "nixpkgs";
        home-manager.follows = "home-manager";
      };
    };
    firefox-addons = {
      # Over Git: GitLab answers shared CI machines with a rate limit on its
      # archive API, and Nix then waits an hour.
      url = "git+https://gitlab.com/rycee/nur-expressions?dir=pkgs/firefox-addons&shallow=1";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    # Built from our nixpkgs: Neovim loads plugin libraries, and one built
    # against a newer glibc than Neovim's may fail to load.
    neovim-nightly = {
      url = "github:nix-community/neovim-nightly-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
      inputs.flake-parts.follows = "flake-parts";
    };
    plugins-pick-resession-nvim = {
      url = "github:scottmckendry/pick-resession.nvim";
      flake = false;
    };

    # The default editor still runs the agent from before the graph rewrite.
    # Remove this input when the editor moves to ./agent (phenix-ai#1497).
    phenix-ai-legacy = {
      url = "github:matthis-k/phenix-ai/dbfe3476f50e7e84cfc2defd1d7bfc9c16cfcfa8";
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
        ./nix/outputs.nix
        ./nix/maintenance.nix
      ];
    };
}
