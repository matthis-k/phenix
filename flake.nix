{
  description = "Phenix workspace superflake aggregating all subflakes";

  nixConfig = {
    extra-substituters = [ "https://hyprland.cachix.org" ];
    extra-trusted-public-keys = [
      "hyprland.cachix.org-1:a7pgxzMz7+chwVL3/pzj6jIBMioiJM7ypFP8PwtkuGc="
    ];
  };

  inputs = {
    flake-parts.follows = "phenix-pins/flake-parts";

    phenix-flake-ci.url = "github:matthis-k/phenix-flake-ci";

    phenix-pins = {
      url = "github:matthis-k/phenix-pins";
      inputs.phenix-flake-ci.follows = "phenix-flake-ci";
    };
    nixpkgs.follows = "phenix-pins/nixpkgs";

    rust-overlay.follows = "phenix-pins/rust-overlay";

    disko.follows = "phenix-pins/disko";

    phenix-ai = {
      url = "github:matthis-k/phenix-ai/6ff7e419308160504f5f8c1563698412d1cf62a7";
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
        phenix-ai.follows = "phenix-nvim/phenix-ai";
        phenix-ai-fbp.follows = "phenix-ai";
      };
    };

    phenix-nvim = {
      url = "github:matthis-k/phenix-nvim";
      inputs = {
        phenix-pins.follows = "phenix-pins";
        phenix-flake-ci.follows = "phenix-flake-ci";
        flake-parts.follows = "flake-parts";
        nixpkgs.follows = "nixpkgs";
        # The default editor still needs the pre-FBP ACP packages. Remove this
        # pin when phenix-nvim's default moves to FBP (phenix-ai#1497).
        phenix-ai = {
          url = "github:matthis-k/phenix-ai/dbfe3476f50e7e84cfc2defd1d7bfc9c16cfcfa8";
          inputs = {
            nixpkgs.follows = "nixpkgs";
            phenix-flake-ci.follows = "phenix-flake-ci";
          };
        };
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
        {
          config,
          pkgs,
          system,
          ...
        }:
        let
          inherit (pkgs) lib;
          # Gate on the platform, never on the package: a package that
          # phenix-ai renames or removes must fail evaluation here.
          hasAi = system == "x86_64-linux";
          aiAgent =
            inputs.phenix-ai.packages.${system}.phenix-agent
              or (throw "phenix-ai ${inputs.phenix-ai.rev or "dirty"} has no package phenix-agent for ${system}");
          # The shared nixpkgs makes Rust link the system SQLite, which
          # phenix-ai does not list yet. Drop this once it does.
          aiRuntime = aiAgent.overrideAttrs (old: {
            buildInputs = old.buildInputs ++ [ pkgs.sqlite ];
          });
          aiBasic = inputs.phenix-nvim.inputs.phenix-ai.packages.${system}.phenix-basic-acp;
          aiNvim = inputs.phenix-ai-nvim.packages.${system}.default;
          nvim = inputs.phenix-nvim.packages.${system}.default;
          app = program: {
            type = "app";
            inherit program;
          };
        in
        {
          packages = lib.optionalAttrs hasAi {
            phenix = aiRuntime;
            phenix-ai = aiRuntime;
            phenix-ai-basic-acp = aiBasic;
            phenix-ai-nvim = aiNvim;
            phenix-nvim = nvim;
          };

          apps = {
            phenix-shell = inputs.phenix-de.apps.${system}.phenix-shell;
            phenix-canvas = app "${inputs.phenix-canvas.packages.${system}.qt}/bin/phenix-canvas";
          }
          // lib.optionalAttrs hasAi {
            phenix = app "${aiRuntime}/bin/phenix-agent";
            phenix-ai = app "${aiRuntime}/bin/phenix-agent";
            phenix-nvim = app "${nvim}/bin/nvim-nix";
          };

          devShells = {
            default = pkgs.mkShell {
              name = "phenix-workspace";
              packages = [
                pkgs.devenv
                pkgs.git
                pkgs.gh
                pkgs.jq
                pkgs.ripgrep
                pkgs.fd
                config.packages.phenix-dev
                config.packages.phenix-workspace
              ]
              ++ lib.optional hasAi aiRuntime;
              shellHook = ''
                echo "Phenix workspace"
                echo "  local Nix:   nix run .#nixdev -- flake check"
                echo "  init repos:  nix run .#init-workspace"
                echo "  maintenance: devenv test"
                echo "  fixes:       devenv tasks run maintenance:fix"
                echo "  workspace:   phenix-workspace --help"
              '';
            };
          };
        };
    };
}
