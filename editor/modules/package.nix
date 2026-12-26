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

      editorRuntimeFiles = lib.fileset.unions [
        ../after
        ../lsp
        ../lua
        ../pack
        ../plugin
      ];
      editorConfigSource = lib.fileset.toSource {
        root = ../.;
        fileset = editorRuntimeFiles;
      };

      mkFeature =
        {
          pname,
          src,
          description,
        }:
        pkgs.vimUtils.buildVimPlugin {
          inherit pname src;
          version = "0";
          meta.description = description;
        };
      phenixBarsPlugin = mkFeature {
        pname = "phenix-bars.nvim";
        src = ../pack/phenix/opt/phenix-bars;
        description = "Composable statusline, tabline, and statuscolumn primitives";
      };
      phenixColorPreviewPlugin = mkFeature {
        pname = "phenix-color-preview.nvim";
        src = ../pack/phenix/opt/phenix-color-preview;
        description = "Configurable palette preview";
      };
      phenixFoldsPlugin = mkFeature {
        pname = "phenix-folds.nvim";
        src = ../pack/phenix/opt/phenix-folds;
        description = "Closed folds drawn as the code they hide";
      };
      phenixPickerPlugin = mkFeature {
        pname = "phenix-picker.nvim";
        src = ../pack/phenix/opt/phenix-picker;
        description = "Typed picker frontend";
      };
      phenixSessionPlugin = mkFeature {
        pname = "phenix-session.nvim";
        src = ../pack/phenix/opt/phenix-session;
        description = "Session lifecycle frontend";
      };
      phenixThemePlugin = mkFeature {
        pname = "phenix-theme.nvim";
        src = ../pack/phenix/opt/phenix-theme;
        description = "Phenix editor theme";
      };
      phenixGitPlugin = mkFeature {
        pname = "phenix-git.nvim";
        src = ../pack/phenix/opt/phenix-git;
        description = "Git editor integration";
      };
      phenixLspPlugin = mkFeature {
        pname = "phenix-lsp.nvim";
        src = ../pack/phenix/opt/phenix-lsp;
        description = "LSP editor integration";
      };
      phenixCompletionPlugin = mkFeature {
        pname = "phenix-completion.nvim";
        src = ../pack/phenix/opt/phenix-completion;
        description = "Completion integration";
      };
      phenixDashboardPlugin = mkFeature {
        pname = "phenix-dashboard.nvim";
        src = ../pack/phenix/opt/phenix-dashboard;
        description = "Dashboard frontend";
      };
      phenixExplorerPlugin = mkFeature {
        pname = "phenix-explorer.nvim";
        src = ../pack/phenix/opt/phenix-explorer;
        description = "Explorer frontend";
      };
      phenixTerminalPlugin = mkFeature {
        pname = "phenix-terminal.nvim";
        src = ../pack/phenix/opt/phenix-terminal;
        description = "Terminal frontend";
      };
      phenixNotifyPlugin = mkFeature {
        pname = "phenix-notify.nvim";
        src = ../pack/phenix/opt/phenix-notify;
        description = "Notification frontend";
      };
      phenixQueuePlugin = mkFeature {
        pname = "phenix-queue.nvim";
        src = ../pack/phenix/opt/phenix-queue;
        description = "What needs the user, most urgent first";
      };
      phenixReviewPlugin = mkFeature {
        pname = "phenix-review.nvim";
        src = ../pack/phenix/opt/phenix-review;
        description = "Explained review of an agent's change";
      };
      pickResessionPlugin = pkgs.vimUtils.buildVimPlugin {
        pname = "pick-resession.nvim";
        version = "0";
        src = inputs.plugins-pick-resession-nvim;
      };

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
        specs = with pkgs.vimPlugins; {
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
              require("phenix_nvim").setup({ auto_connect = true })
            '';
          };
        };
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
