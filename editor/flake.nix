{
  description = "Phenix Neovim distribution";

  inputs = {
    flake-parts = {
      url = "github:hercules-ci/flake-parts";
      inputs.nixpkgs-lib.follows = "nixpkgs";
    };
    phenix-pins = {
      url = "github:matthis-k/phenix-pins";
      inputs.phenix-flake-ci.follows = "phenix-flake-ci";
    };
    phenix-flake-ci.url = "github:matthis-k/phenix-flake-ci";
    neovim-nightly = {
      url = "github:nix-community/neovim-nightly-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    # Retain the existing runtime until FBP restores the ACP package contract.
    phenix-ai.url = "github:matthis-k/phenix-ai/ead8fb49bb58180e2c0d109d984376eaf11580c5";
    phenix-ai-nvim = {
      url = "github:matthis-k/phenix-ai.nvim/a620168056f0fe9731e990154c89747f014e87d3";
      inputs = {
        phenix-ai.follows = "phenix-ai";
        phenix-flake-ci.follows = "phenix-flake-ci";
        phenix-ai-fbp.inputs.phenix-flake-ci.follows = "phenix-flake-ci";
      };
    };
    nixpkgs.follows = "phenix-pins/nixpkgs";
    nix-wrapper-modules = {
      url = "github:BirdeeHub/nix-wrapper-modules";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    plugins-pick-resession-nvim = {
      url = "github:scottmckendry/pick-resession.nvim";
      flake = false;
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
        ./modules/outputs.nix
        ./modules/package.nix
        ./modules/development.nix
      ];
      flake.flakeModules.default = import ./modules/overlay.nix;
    };
}
