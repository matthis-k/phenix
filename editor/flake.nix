{
  description = "Phenix Neovim distribution";

  inputs = {
    flake-parts.follows = "phenix-pins/flake-parts";
    phenix-pins = {
      url = "github:matthis-k/phenix-pins";
      inputs.phenix-flake-ci.follows = "phenix-flake-ci";
    };
    phenix-flake-ci.url = "github:matthis-k/phenix-flake-ci";
    neovim-nightly = {
      url = "github:nix-community/neovim-nightly-overlay";
      inputs = {
        nixpkgs.follows = "nixpkgs";
        flake-parts.follows = "flake-parts";
      };
    };
    # Retain the existing runtime until FBP restores the ACP package contract.
    phenix-ai.url = "github:matthis-k/phenix-ai/ead8fb49bb58180e2c0d109d984376eaf11580c5";
    phenix-ai-nvim = {
      url = "github:matthis-k/phenix-ai.nvim/4da1bbaec2f886782bc38bf29aa7f1cf5f5db10d";
      inputs = {
        phenix-ai.follows = "phenix-ai";
        phenix-flake-ci.follows = "phenix-flake-ci";
        phenix-ai-fbp.inputs.phenix-flake-ci.follows = "phenix-flake-ci";
      };
    };
    nixpkgs.follows = "phenix-pins/nixpkgs";
    nix-wrapper-modules.follows = "phenix-pins/nix-wrapper-modules";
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
        ./modules/checks.nix
      ];
      flake.flakeModules.default = import ./modules/overlay.nix;
    };
}
