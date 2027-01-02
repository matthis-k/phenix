{ inputs, ... }:
{
  perSystem =
    { pkgs, system, ... }:
    let
      inherit (pkgs) lib;

      # The chat plugin starts the agent it is packaged with. Accounts are set up
      # in the editor, never by Nix.
      phenixAiNvim = inputs.phenix-ai-nvim.packages.${system}.phenix-ai-nvim;
      neovim = inputs.neovim-nightly.packages.${system}.default;

      editorConfigSource = lib.fileset.toSource {
        root = ../config;
        fileset = lib.fileset.unions [
          ../config/after
          ../config/lsp
          ../config/lua
          ../config/plugin
        ];
      };

      mkFeature =
        {
          pname,
          src,
          description,
        }:
        (pkgs.vimUtils.buildVimPlugin {
          inherit pname src;
          version = "0";
          meta.description = description;
        }).overrideAttrs
          (old: {
            # These plugins depend on the distribution's modules and other
            # plugins; editor checks exercise them in that composition.
            nativeBuildInputs = builtins.filter (p: (p.name or "") != "neovim-require-check-hook") (
              old.nativeBuildInputs or [ ]
            );
            nativeCheckInputs = builtins.filter (p: (p.name or "") != "neovim-require-check-hook") (
              old.nativeCheckInputs or [ ]
            );
          });
      phenixBarsPlugin = mkFeature {
        pname = "phenix-bars.nvim";
        src = ../plugins/phenix-bars;
        description = "Composable statusline, tabline, and statuscolumn primitives";
      };
      phenixColorPreviewPlugin = mkFeature {
        pname = "phenix-color-preview.nvim";
        src = ../plugins/phenix-color-preview;
        description = "Configurable palette preview";
      };
      phenixFoldsPlugin = mkFeature {
        pname = "phenix-folds.nvim";
        src = ../plugins/phenix-folds;
        description = "Closed folds drawn as the code they hide";
      };
      phenixPickerPlugin = mkFeature {
        pname = "phenix-picker.nvim";
        src = ../plugins/phenix-picker;
        description = "Typed picker frontend";
      };
      phenixSessionPlugin = mkFeature {
        pname = "phenix-session.nvim";
        src = ../plugins/phenix-session;
        description = "Session lifecycle frontend";
      };
      phenixThemePlugin = mkFeature {
        pname = "phenix-theme.nvim";
        src = ../plugins/phenix-theme;
        description = "Phenix editor theme";
      };
      phenixGitPlugin = mkFeature {
        pname = "phenix-git.nvim";
        src = ../plugins/phenix-git;
        description = "Git editor integration";
      };
      phenixLspPlugin = mkFeature {
        pname = "phenix-lsp.nvim";
        src = ../plugins/phenix-lsp;
        description = "LSP editor integration";
      };
      phenixCompletionPlugin = mkFeature {
        pname = "phenix-completion.nvim";
        src = ../plugins/phenix-completion;
        description = "Completion integration";
      };
      phenixDashboardPlugin = mkFeature {
        pname = "phenix-dashboard.nvim";
        src = ../plugins/phenix-dashboard;
        description = "Dashboard frontend";
      };
      phenixExplorerPlugin = mkFeature {
        pname = "phenix-explorer.nvim";
        src = ../plugins/phenix-explorer;
        description = "Explorer frontend";
      };
      phenixTerminalPlugin = mkFeature {
        pname = "phenix-terminal.nvim";
        src = ../plugins/phenix-terminal;
        description = "Terminal frontend";
      };
      phenixNotifyPlugin = mkFeature {
        pname = "phenix-notify.nvim";
        src = ../plugins/phenix-notify;
        description = "Notification frontend";
      };
      phenixQueuePlugin = mkFeature {
        pname = "phenix-queue.nvim";
        src = ../plugins/phenix-queue;
        description = "What needs the user, most urgent first";
      };
      phenixReviewPlugin = mkFeature {
        pname = "phenix-review.nvim";
        src = ../plugins/phenix-review;
        description = "Explained review of an agent's change";
      };
      pickResessionPlugin = pkgs.vimUtils.buildVimPlugin {
        pname = "pick-resession.nvim";
        version = "0";
        src = inputs.plugins-pick-resession-nvim;
      };
      inHousePlugins = {
        phenix-bars = phenixBarsPlugin;
        phenix-color-preview = phenixColorPreviewPlugin;
        phenix-folds = phenixFoldsPlugin;
        phenix-picker = phenixPickerPlugin;
        phenix-session = phenixSessionPlugin;
        phenix-theme = phenixThemePlugin;
        phenix-git = phenixGitPlugin;
        phenix-lsp = phenixLspPlugin;
        phenix-completion = phenixCompletionPlugin;
        phenix-dashboard = phenixDashboardPlugin;
        phenix-explorer = phenixExplorerPlugin;
        phenix-terminal = phenixTerminalPlugin;
        phenix-notify = phenixNotifyPlugin;
        phenix-queue = phenixQueuePlugin;
        phenix-review = phenixReviewPlugin;
      };
      # In-house plugins load through `packadd` in the distribution plugin.
      pluginSpecs = lib.mapAttrs' (
        name: data:
        lib.nameValuePair name {
          pname = name;
          lazy = true;
          inherit data;
        }
      ) inHousePlugins;

      nvim = inputs.nix-wrapper-modules.wrappers.neovim.wrap {
        inherit pkgs;
        package = neovim;
        binName = "nvim";
        env.VIMRUNTIME = "${neovim}/share/nvim/runtime";
        settings = {
          config_directory = toString editorConfigSource;
          aliases = [
            "vi"
            "vim"
          ];
          nvim_lua_env = luaPackages: [
            luaPackages.fzy
            luaPackages.magick
            luaPackages.luautf8
          ];
        };
        hosts = {
          python3.nvim-host.enable = true;
          node.nvim-host.enable = true;
          ruby.nvim-host.enable = true;
          perl.nvim-host.enable = true;
        };
        runtimePkgs = with pkgs; [
          clang-tools
          curl
          fd
          fzf
          difftastic
          gh
          git
          imagemagick
          kdePackages.qtdeclarative
          lemminx
          lsof
          lua-language-server
          luarocks
          lua5_1
          marksman
          nil
          nixfmt
          ripgrep
          rust-analyzer
          stylua
          taplo
          typescript-language-server
          vscode-langservers-extracted
          wl-clipboard
          xclip
        ];
        runtimeLibs = [ pkgs.libgit2 ];
        specs =
          (with pkgs.vimPlugins; {
            dependencies.data = [
              base16-nvim
              blink-cmp
              conform-nvim
              gitsigns-nvim
              helpview-nvim
              lazydev-nvim
              lz-n
              markview-nvim
              nui-nvim
              nvim-lspconfig
              nvim-treesitter.withAllGrammars
              nvim-web-devicons
              pickResessionPlugin
              resession-nvim
              snacks-nvim
              telescope-nvim
              which-key-nvim
            ];
            phenix-ai = {
              name = "phenix-ai.nvim";
              data = phenixAiNvim;
              config = ''
                require("phenix_nvim").setup({ auto_connect = true, select = true })
              '';
            };
          })
          // pluginSpecs;
      };
    in
    {
      apps.nvim = {
        type = "app";
        program = "${nvim}/bin/nvim";
      };
      packages = {
        inherit nvim;
        default = nvim;
        phenix-bars-plugin = phenixBarsPlugin;
        phenix-color-preview-plugin = phenixColorPreviewPlugin;
        phenix-folds-plugin = phenixFoldsPlugin;
        phenix-picker-plugin = phenixPickerPlugin;
        phenix-session-plugin = phenixSessionPlugin;
        phenix-theme-plugin = phenixThemePlugin;
        phenix-git-plugin = phenixGitPlugin;
        phenix-lsp-plugin = phenixLspPlugin;
        phenix-completion-plugin = phenixCompletionPlugin;
        phenix-dashboard-plugin = phenixDashboardPlugin;
        phenix-explorer-plugin = phenixExplorerPlugin;
        phenix-terminal-plugin = phenixTerminalPlugin;
        phenix-notify-plugin = phenixNotifyPlugin;
        phenix-queue-plugin = phenixQueuePlugin;
        phenix-review-plugin = phenixReviewPlugin;
      };
    };
}
