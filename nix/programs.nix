# Every program folder with its inputs. This is the whole dependency graph
# between folders: none of them names another by path.
{ inputs }:
let
  load =
    dir: extra:
    import ./load-program.nix {
      inherit dir;
      inputs = {
        inherit (inputs) nixpkgs;
      }
      // extra;
    };
  # The rules for a program's plugin list are the same everywhere.
  pluginList = import ./plugin-list.nix inputs.nixpkgs.lib;
  programs = {
    agent = load ../agent {
      inherit (inputs) nix-index-database skills-mattpocock;
      inherit pluginList;
    };

    qt = load ../qt { inherit (inputs) flake-parts; };

    plugin-lib = load ../plugin-lib { inherit (inputs) flake-parts; };

    canvas = load ../canvas {
      inherit (inputs) rust-overlay;
      inherit pluginList;
      # The APK builder enters this repository's Android development shell.
      phenix = inputs.self;
      phenix-qt-lib = programs.qt;
    };

    desktop = load ../desktop {
      inherit (inputs)
        catppuccin-breeze-cursors
        firefox-addons
        flake-parts
        home-manager
        hyprland
        nix-index-database
        nix-wrapper-modules
        stylix
        zen-flake
        ;
      inherit pluginList;
      phenix-qt-lib = programs.qt;
    };

    editor-chat = load ../editor-chat {
      phenix-ai = programs.agent;
    };

    editor = load ../editor {
      inherit (inputs)
        flake-parts
        neovim-nightly
        nix-wrapper-modules
        plugins-pick-resession-nvim
        ;
      phenix-ai = programs.agent;
      phenix-ai-nvim = programs.editor-chat;
    };
  };
in
programs
