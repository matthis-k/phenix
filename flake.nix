{
  description = "Phenix workspace superflake aggregating all subflakes";

  nixConfig = {
    extra-substituters = [
      "https://hyprland.cachix.org"
      "https://nix-community.cachix.org"
      "https://cache.nixos-cuda.org"
      "https://cache.flox.dev"
    ];
    extra-trusted-public-keys = [
      "hyprland.cachix.org-1:a7pgxzMz7+chwVL3/pzj6jIBMioiJM7ypFP8PwtkuGc="
      "nix-community.cachix.org-1:mB9FSh9qf2dCimDSUo8Zy7bkq5CX+/rkCWyvRCYg3Fs="
      "cache.nixos-cuda.org:74DUi4Ye579gUqzH4ziL9IyiJBlDpMRn9MBN8oNan9M="
      "flox-cache-public-1:7F4OyH7ZCnFhcze3fJdfyXYLQw/aV7GEed86nQ7IsOs="
    ];
  };

  inputs = {
    flake-parts = {
      url = "github:hercules-ci/flake-parts";
      inputs.nixpkgs-lib.follows = "nixpkgs";
    };

    phenix-flake-ci.url = "github:matthis-k/phenix-flake-ci";

    phenix-pins = {
      url = "github:matthis-k/phenix-pins";
      inputs.phenix-flake-ci.follows = "phenix-flake-ci";
      inputs.flake-parts.follows = "flake-parts";
    };
    nixpkgs.follows = "phenix-pins/nixpkgs";

    disko = {
      url = "github:nix-community/disko";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    phenix-packages = {
      url = "github:matthis-k/phenix-packages";
      inputs = {
        phenix-flake-ci.follows = "phenix-flake-ci";
        phenix-pins.follows = "phenix-pins";
        flake-parts.follows = "flake-parts";
        nixpkgs.follows = "nixpkgs";
      };
    };

    phenix-stitch = {
      url = "github:matthis-k/phenix-stitch";
      inputs = {
        phenix-flake-ci.follows = "phenix-flake-ci";
        phenix-pins.follows = "phenix-pins";
        flake-parts.follows = "flake-parts";
        nixpkgs.follows = "nixpkgs";
      };
    };

    phenix-tools = {
      url = "github:matthis-k/phenix-tools";
      inputs = {
        phenix-flake-ci.follows = "phenix-flake-ci";
        phenix-pins.follows = "phenix-pins";
        phenix-stitch.follows = "phenix-stitch";
        flake-parts.follows = "flake-parts";
        nixpkgs.follows = "nixpkgs";
      };
    };

    phenix-nvim = {
      url = "github:matthis-k/phenix-nvim";
      inputs = {
        phenix-flake-ci.follows = "phenix-flake-ci";
        phenix-pins.follows = "phenix-pins";
        flake-parts.follows = "flake-parts";
        nixpkgs.follows = "nixpkgs";
      };
    };

    phenix-de = {
      url = "github:matthis-k/phenix-de/d263aa0eff8a723f0470d981ca2d809c56c00a5c";
      inputs = {
        phenix-flake-ci.follows = "phenix-flake-ci";
        phenix-pins.follows = "phenix-pins";
        flake-parts.follows = "flake-parts";
        nixpkgs.follows = "nixpkgs";
        home-manager.follows = "phenix-pins/home-manager";
      };
    };

    phenix-hosts = {
      url = "github:matthis-k/phenix-hosts/65d8bcb7b53efc45180a33b5378e9de76f499772";
      inputs = {
        phenix-pins.follows = "phenix-pins";
        flake-parts.follows = "flake-parts";
        nixpkgs.follows = "nixpkgs";
        home-manager.follows = "phenix-pins/home-manager";
        sops-nix.follows = "phenix-pins/sops-nix";
        disko.follows = "disko";
        phenix-de.follows = "phenix-de";
        phenix-nvim.follows = "phenix-nvim";
      };
    };

    phenix-shell = {
      url = "github:matthis-k/phenix-shell";
      inputs = {
        phenix-flake-ci.follows = "phenix-flake-ci";
        phenix-pins.follows = "phenix-pins";
        flake-parts.follows = "flake-parts";
        nixpkgs.follows = "nixpkgs";
      };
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
        ./phenix-re-exports.nix
        ./live-installer.nix
        ./workspace-apps.nix
      ];

      perSystem =
        { pkgs, system, ... }:
        let
          stitch = inputs.phenix-tools.packages.${system}.stitch;
          stitchMcp = inputs.phenix-tools.packages.${system}.stitch-mcp;
          workspace = inputs.phenix-tools.packages.${system}.phenix-workspace;
          phenixDev = inputs.phenix-tools.packages.${system}.phenix-dev;
        in
        {
          packages = {
            inherit stitch;
            nvim-nix = inputs.phenix-nvim.packages.${system}.nvim-nix;
            phenix-dev = phenixDev;
            phenix-workspace = workspace;
            stitch-mcp = stitchMcp;
            default = stitch;
          };

          apps = {
            stitch = inputs.phenix-tools.apps.${system}.stitch;
            stitch-mcp = inputs.phenix-tools.apps.${system}.stitch-mcp;
            phenix-shell = inputs.phenix-de.apps.${system}.phenix-shell;
            default = inputs.phenix-tools.apps.${system}.stitch;
          };

          devShells = {
            shared = inputs.phenix-shell.devShells.${system}.default;
            default = pkgs.mkShell {
              name = "phenix-workspace";
              packages = [
                pkgs.devenv
                pkgs.git
                pkgs.gh
                pkgs.jq
                pkgs.ripgrep
                pkgs.fd
                phenixDev
                stitch
                workspace
              ];
              shellHook = ''
                echo "Phenix workspace"
                echo "  local Nix:   nix run .#nixdev -- flake check"
                echo "  init repos:  nix run .#init-workspace"
                echo "  maintenance: devenv test"
                echo "  fixes:       devenv tasks run maintenance:fix"
                echo "  stitch:      $(stitch --version 2>/dev/null || echo '?')"
              '';
            };
          };
        };
    };
}
