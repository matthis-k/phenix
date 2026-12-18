{
  description = "Phenix workspace superflake aggregating all subflakes";

  nixConfig = {
    extra-substituters = [ "https://hyprland.cachix.org" ];
    extra-trusted-public-keys = [
      "hyprland.cachix.org-1:a7pgxzMz7+chwVL3/pzj6jIBMioiJM7ypFP8PwtkuGc="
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
      inputs.flake-parts.follows = "flake-parts";
      inputs.phenix-flake-ci.follows = "phenix-flake-ci";
    };
    nixpkgs.follows = "phenix-pins/nixpkgs";

    rust-overlay.follows = "phenix-pins/rust-overlay";

    disko = {
      url = "github:nix-community/disko";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    phenix-packages = {
      url = "github:matthis-k/phenix-packages";
      inputs = {
        phenix-pins.follows = "phenix-pins";
        phenix-flake-ci.follows = "phenix-flake-ci";
        flake-parts.follows = "flake-parts";
        nixpkgs.follows = "nixpkgs";
      };
    };

    phenix-stitch = {
      url = "github:matthis-k/phenix-stitch";
      inputs = {
        phenix-pins.follows = "phenix-pins";
        phenix-flake-ci.follows = "phenix-flake-ci";
        flake-parts.follows = "flake-parts";
        nixpkgs.follows = "nixpkgs";
      };
    };

    phenix-ai = {
      url = "github:matthis-k/phenix-ai/dbfe3476f50e7e84cfc2defd1d7bfc9c16cfcfa8";
      inputs = {
        nixpkgs.follows = "nixpkgs";
        phenix-flake-ci.follows = "phenix-flake-ci";
      };
    };

    phenix-ai-nvim = {
      url = "github:matthis-k/phenix-ai.nvim";
      inputs = {
        nixpkgs.follows = "nixpkgs";
        phenix-flake-ci.follows = "phenix-flake-ci";
        phenix-ai.follows = "phenix-ai";
        phenix-ai-fbp.follows = "phenix-ai";
      };
    };

    phenix-tools = {
      url = "github:matthis-k/phenix-tools";
      inputs = {
        phenix-pins.follows = "phenix-pins";
        phenix-flake-ci.follows = "phenix-flake-ci";
        phenix-stitch.follows = "phenix-stitch";
        flake-parts.follows = "flake-parts";
        nixpkgs.follows = "nixpkgs";
      };
    };

    phenix-nvim = {
      url = "github:matthis-k/phenix-nvim";
      inputs = {
        phenix-pins.follows = "phenix-pins";
        phenix-flake-ci.follows = "phenix-flake-ci";
        flake-parts.follows = "flake-parts";
        nixpkgs.follows = "nixpkgs";
        phenix-ai.follows = "phenix-ai";
        phenix-ai-nvim.follows = "phenix-ai-nvim";
      };
    };

    phenix-de = {
      url = "github:matthis-k/phenix-de";
      inputs = {
        phenix-pins.follows = "phenix-pins";
        phenix-flake-ci.follows = "phenix-flake-ci";
        flake-parts.follows = "flake-parts";
        nixpkgs.follows = "nixpkgs";
        home-manager.follows = "phenix-pins/home-manager";
        phenix-qt-lib.follows = "phenix-qt-lib";
      };
    };

    phenix-hosts = {
      url = "github:matthis-k/phenix-hosts";
      inputs = {
        phenix-pins.follows = "phenix-pins";
        phenix-flake-ci.follows = "phenix-flake-ci";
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
        phenix-pins.follows = "phenix-pins";
        phenix-flake-ci.follows = "phenix-flake-ci";
        flake-parts.follows = "flake-parts";
        nixpkgs.follows = "nixpkgs";
      };
    };

    phenix-canvas = {
      url = "github:matthis-k/phenix-canvas";
      inputs = {
        flake-parts.follows = "flake-parts";
        phenix-pins.follows = "phenix-pins";
        phenix-flake-ci.follows = "phenix-flake-ci";
        nixpkgs.follows = "nixpkgs";
        rust-overlay.follows = "rust-overlay";
        phenix-qt-lib.follows = "phenix-qt-lib";
      };
    };

    phenix-plugins = {
      url = "github:matthis-k/phenix-plugins";
      inputs = {
        phenix-pins.follows = "phenix-pins";
        phenix-flake-ci.follows = "phenix-flake-ci";
        flake-parts.follows = "flake-parts";
        nixpkgs.follows = "nixpkgs";
      };
    };

    phenix-qt-lib = {
      url = "github:matthis-k/phenix-qt-lib";
      inputs = {
        phenix-pins.follows = "phenix-pins";
        phenix-flake-ci.follows = "phenix-flake-ci";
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
        ./workspace-apps.nix
        ./modules/development.nix
        ./checkpoint-checks.nix
      ];

      perSystem =
        { pkgs, system, ... }:
        let
          inherit (pkgs) lib;
          stitch = inputs.phenix-tools.packages.${system}.stitch;
          stitchMcp = inputs.phenix-tools.packages.${system}.stitch-mcp;
          workspace = inputs.phenix-tools.packages.${system}.phenix-workspace;
          phenixDev = inputs.phenix-tools.packages.${system}.phenix-dev;
          aiPackages = inputs.phenix-ai.packages.${system} or { };
          hasAi = aiPackages ? phenix-basic-p1-auth-acp;
          aiRuntime = aiPackages.phenix-basic-p1-auth-acp;
          aiBasic = aiPackages.phenix-basic-acp;
          aiNvim = inputs.phenix-ai-nvim.packages.${system}.default;
          nvim = inputs.phenix-nvim.packages.${system}.default;
          app = program: {
            type = "app";
            inherit program;
          };
        in
        {
          packages = {
            inherit stitch;
            phenix-dev = phenixDev;
            phenix-workspace = workspace;
            stitch-mcp = stitchMcp;
            default = stitch;
          }
          // lib.optionalAttrs hasAi {
            phenix = aiRuntime;
            phenix-ai = aiRuntime;
            phenix-ai-basic-acp = aiBasic;
            phenix-ai-nvim = aiNvim;
            phenix-nvim = nvim;
          };

          apps = {
            stitch = inputs.phenix-tools.apps.${system}.stitch;
            stitch-mcp = inputs.phenix-tools.apps.${system}.stitch-mcp;
            phenix-shell = inputs.phenix-de.apps.${system}.phenix-shell;
            phenix-canvas = app "${inputs.phenix-canvas.packages.${system}.qt}/bin/phenix-canvas";
            default = inputs.phenix-tools.apps.${system}.stitch;
          }
          // lib.optionalAttrs hasAi {
            phenix = app "${aiRuntime}/bin/phenix-basic-p1-auth-acp";
            phenix-ai = app "${aiRuntime}/bin/phenix-basic-p1-auth-acp";
            phenix-nvim = app "${nvim}/bin/nvim-nix";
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
              ]
              ++ lib.optional hasAi aiRuntime;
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
