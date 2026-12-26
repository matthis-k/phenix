{ inputs, ... }:
{
  perSystem =
    { pkgs, system, ... }:
    let
      inherit (pkgs) lib;

      # The normal editor uses the complete P1 auth runtime. Credentials are
      # provisioned by :Phenix auth at runtime, never by the Nix derivation.
      # Keep the managed metadata-only and deterministic Basic variants.
      phenixAiNvim = inputs.phenix-ai-nvim.packages.${system}.phenix-ai-nvim-p1-auth;
      phenixAiNvimManaged = inputs.phenix-ai-nvim.packages.${system}.phenix-ai-nvim-managed;
      phenixAiNvimBasic = inputs.phenix-ai-nvim.packages.${system}.phenix-ai-nvim-basic;
      phenixAiNvimLive = inputs.phenix-ai-nvim.packages.${system}.phenix-ai-nvim-live;
      # Only expose this experimental authenticated preset once the exact
      # upstream pinned client/runtime pair actually supplies it.
      hasOpenAiApiClient =
        builtins.hasAttr "phenix-ai-nvim-openai-api"
          inputs.phenix-ai-nvim.packages.${system};
      phenixAiNvimOpenAiApi = inputs.phenix-ai-nvim.packages.${system}.phenix-ai-nvim-openai-api;
      hasChatGptClient =
        builtins.hasAttr "phenix-ai-nvim-chatgpt"
          inputs.phenix-ai-nvim.packages.${system};
      phenixAiNvimChatGpt = inputs.phenix-ai-nvim.packages.${system}.phenix-ai-nvim-chatgpt;
      # P1's one-product authentication editor keeps API-key direct/env and
      # ChatGPT OAuth under the same selected runtime, never two windows.
      hasP1AuthClient =
        builtins.hasAttr "phenix-ai-nvim-p1-auth"
          inputs.phenix-ai-nvim.packages.${system};
      phenixAiNvimP1Auth = inputs.phenix-ai-nvim.packages.${system}.phenix-ai-nvim-p1-auth;
      hasFbpReviewClient =
        builtins.hasAttr "phenix-ai-nvim-fbp-review"
          inputs.phenix-ai-nvim.packages.${system};
      phenixAiNvimFbpReview = inputs.phenix-ai-nvim.packages.${system}.phenix-ai-nvim-fbp-review;
      hasFbpRealClient = builtins.hasAttr "phenix-ai-nvim-fbp" inputs.phenix-ai-nvim.packages.${system};
      phenixAiNvimFbp = inputs.phenix-ai-nvim.packages.${system}.phenix-ai-nvim-fbp;
      hasFbpManagedClient =
        builtins.hasAttr "phenix-ai-nvim-fbp-managed"
          inputs.phenix-ai-nvim.packages.${system};
      phenixAiNvimFbpManaged = inputs.phenix-ai-nvim.packages.${system}.phenix-ai-nvim-fbp-managed;
      hasFbpAdvancedClient =
        builtins.hasAttr "phenix-ai-nvim-fbp-advanced"
          inputs.phenix-ai-nvim.packages.${system};
      phenixAiNvimFbpAdvanced = inputs.phenix-ai-nvim.packages.${system}.phenix-ai-nvim-fbp-advanced;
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

      # Both distributions consume the same frontend. Only the selected
      # upstream client artifact and executable name differ.
      mkNeovim =
        aiClient: binaryName:
        inputs.nix-wrapper-modules.wrappers.neovim.wrap {
          inherit pkgs;
          package = neovim;
          binName = binaryName;
          env = {
            VIMRUNTIME = "${neovim}/share/nvim/runtime";
          }
          // lib.optionalAttrs (binaryName == "nvim-nix-fbp-review") {
            NVIM_APPNAME = "phenix-nvim-fbp-review";
          }
          // lib.optionalAttrs (binaryName == "nvim-nix-fbp") {
            NVIM_APPNAME = "phenix-nvim-fbp";
          }
          // lib.optionalAttrs (binaryName == "nvim-nix-fbp-managed") {
            NVIM_APPNAME = "phenix-nvim-fbp-managed";
          }
          // lib.optionalAttrs (binaryName == "nvim-nix-fbp-advanced") {
            NVIM_APPNAME = "phenix-nvim-fbp-advanced";
          };
          settings = {
            config_directory = toString editorConfigSource;
            # The wrapper links stock Neovim's files into the package, its
            # bin/nvim included, unless that name is already taken.
            aliases = [
              "vi"
              "vim"
            ]
            ++ lib.optional (binaryName == "nvim-nix") "nvim";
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
              data = aiClient;
              config = ''
                require("phenix_nvim").setup({ auto_connect = true })
              '';
            };
          };
        };
      nvimNix = mkNeovim phenixAiNvim "nvim-nix";
      nvimNixManaged = mkNeovim phenixAiNvimManaged "nvim-nix-managed";
      nvimNixBasic = mkNeovim phenixAiNvimBasic "nvim-nix-basic";
      nvimNixLive = mkNeovim phenixAiNvimLive "nvim-nix-live";
      nvimNixOpenAiApi = mkNeovim phenixAiNvimOpenAiApi "nvim-nix-openai-api";
      nvimNixChatGpt = mkNeovim phenixAiNvimChatGpt "nvim-nix-chatgpt";
      nvimNixP1Auth = mkNeovim phenixAiNvimP1Auth "nvim-nix-p1-auth";
      nvimNixFbpReview = mkNeovim phenixAiNvimFbpReview "nvim-nix-fbp-review";
      nvimNixFbp = mkNeovim phenixAiNvimFbp "nvim-nix-fbp";
      nvimNixFbpManaged = mkNeovim phenixAiNvimFbpManaged "nvim-nix-fbp-managed";
      nvimNixFbpAdvanced = mkNeovim phenixAiNvimFbpAdvanced "nvim-nix-fbp-advanced";
      managedCheck =
        profile: editor:
        pkgs.runCommand "phenix-nvim-fbp-${profile}-frontend" { } ''
          export HOME="$TMPDIR/home"
          export XDG_STATE_HOME="$TMPDIR/state"
          export XDG_CACHE_HOME="$TMPDIR/cache"
          export XDG_CONFIG_HOME="$TMPDIR/config"
          export XDG_DATA_HOME="$TMPDIR/data"
          unset OPENROUTER_API_KEY PHENIX_FBP_PROVIDER PHENIX_FBP_CONNECTION PHENIX_FBP_PROTOCOL PHENIX_FBP_MODEL PHENIX_FBP_CREDENTIAL PHENIX_FBP_STATE
          mkdir -p "$HOME" "$XDG_STATE_HOME" "$XDG_CACHE_HOME" "$XDG_CONFIG_HOME" "$XDG_DATA_HOME" "$TMPDIR/project"
          cd "$TMPDIR/project"
          ${editor}/bin/nvim-nix-fbp-${profile} --headless \
            "+lua local ok, err = xpcall(function() assert(vim.env.NVIM_APPNAME == 'phenix-nvim-fbp-${profile}'); dofile('${../tests/distribution_fbp_managed.lua}') end, debug.traceback); if not ok then io.stderr:write(tostring(err)); vim.cmd('cquit 1') end" \
            '+qa!'
          touch "$out"
        '';
      livePrompt = pkgs.writeShellApplication {
        name = "phenix-p1-live-prompt";
        text = ''
          if [ "$#" -eq 0 ]; then
            echo "Usage: phenix-p1-live-prompt PROMPT..." >&2
            echo "Supply OPENAI_API_KEY or PHENIX_MODEL_HTTP_API_KEY at runtime." >&2
            exit 2
          fi
          export PHENIX_P1_PROMPT="$*"
          exec ${nvimNixLive}/bin/nvim-nix-live --headless \
            -l ${phenixAiNvimLive}/share/phenix-ai.nvim/p1_live_prompt.lua
        '';
      };
    in
    {
      apps =
        lib.optionalAttrs hasFbpManagedClient {
          nvim-nix-fbp-managed = {
            type = "app";
            program = "${nvimNixFbpManaged}/bin/nvim-nix-fbp-managed";
          };
        }
        // lib.optionalAttrs hasFbpAdvancedClient {
          nvim-nix-fbp-advanced = {
            type = "app";
            program = "${nvimNixFbpAdvanced}/bin/nvim-nix-fbp-advanced";
          };
        };
      packages = {
        default = nvimNix;
        nvim-nix = nvimNix;
        nvim-nix-managed = nvimNixManaged;
        # This distribution's lock now requires the M1/P1 client closure.
        nvim-nix-basic = nvimNixBasic;
        nvim-nix-live = nvimNixLive;
        phenix-p1-live-prompt = livePrompt;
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
      }
      // lib.optionalAttrs hasOpenAiApiClient {
        nvim-nix-openai-api = nvimNixOpenAiApi;
      }
      // lib.optionalAttrs hasChatGptClient {
        nvim-nix-chatgpt = nvimNixChatGpt;
      }
      // lib.optionalAttrs hasP1AuthClient {
        nvim-nix-p1-auth = nvimNixP1Auth;
      }
      // lib.optionalAttrs hasFbpReviewClient {
        nvim-nix-fbp-review = nvimNixFbpReview;
      }
      // lib.optionalAttrs hasFbpRealClient {
        nvim-nix-fbp = nvimNixFbp;
      }
      // lib.optionalAttrs hasFbpManagedClient {
        nvim-nix-fbp-managed = nvimNixFbpManaged;
      }
      // lib.optionalAttrs hasFbpAdvancedClient {
        nvim-nix-fbp-advanced = nvimNixFbpAdvanced;
      };
      # The pinned source itself decides whether the optional client exists;
      # the distribution adds no second provider, credential or auth state.
      checks =
        lib.optionalAttrs hasOpenAiApiClient {
          openai-api-frontend-wiring = pkgs.runCommand "phenix-nvim-openai-api-wiring" { } ''
            plugin="${phenixAiNvimOpenAiApi}"
            test -x "${nvimNixOpenAiApi}/bin/nvim-nix-openai-api"
            grep -F '/bin/phenix-basic-openai-api-acp' "$plugin/lua/phenix_nvim/config.lua"
            test ! -e "$plugin/lua/phenix.so"
            touch "$out"
          '';
        }
        // lib.optionalAttrs hasChatGptClient {
          chatgpt-auth-frontend-wiring = pkgs.runCommand "phenix-nvim-chatgpt-auth-wiring" { } ''
            plugin="${phenixAiNvimChatGpt}"
            test -x "${nvimNixChatGpt}/bin/nvim-nix-chatgpt"
            grep -F '/bin/phenix-basic-chatgpt-acp' "$plugin/lua/phenix_nvim/config.lua"
            test ! -e "$plugin/lua/phenix.so"
            touch "$out"
          '';
        }
        // lib.optionalAttrs hasFbpReviewClient {
          fbp-review-frontend = pkgs.runCommand "phenix-nvim-fbp-review-frontend" { } ''
            export HOME="$TMPDIR/home"
            export XDG_STATE_HOME="$TMPDIR/state"
            export XDG_CACHE_HOME="$TMPDIR/cache"
            export XDG_CONFIG_HOME="$TMPDIR/config"
            export XDG_DATA_HOME="$TMPDIR/data"
            mkdir -p "$HOME" "$XDG_STATE_HOME" "$XDG_CACHE_HOME" "$XDG_CONFIG_HOME" "$XDG_DATA_HOME" "$TMPDIR/project"
            cd "$TMPDIR/project"
            # Run after normal startup, including the distribution's plugin
            # loader. Neovim's -l script mode disables startup plugin loading.
            ${nvimNixFbpReview}/bin/nvim-nix-fbp-review --headless \
              --cmd "luafile ${../tests/distribution_fbp_review.lua}" \
              "+lua local ok, err = xpcall(function() phenix_fbp_review_product('${phenixAiNvimFbpReview}/share/phenix-ai.nvim/fbp_review_product.lua') end, debug.traceback); if not ok then io.stderr:write(tostring(err)); vim.cmd('cquit 1') end" \
              '+qa!'
            touch "$out"
          '';
        }
        // lib.optionalAttrs hasFbpRealClient {
          fbp-real-frontend = pkgs.runCommand "phenix-nvim-fbp-real-frontend" { } ''
            export HOME="$TMPDIR/home"
            export XDG_STATE_HOME="$TMPDIR/state"
            export XDG_CACHE_HOME="$TMPDIR/cache"
            export XDG_CONFIG_HOME="$TMPDIR/config"
            export XDG_DATA_HOME="$TMPDIR/data"
            export PHENIX_FBP_PROVIDER=ovhcloud-anonymous
            export PHENIX_FBP_CONNECTION=api
            export PHENIX_FBP_PROTOCOL=chat-completions
            export PHENIX_FBP_MODEL=Olala-v1.0-mini-7A1B
            export PHENIX_FBP_CREDENTIAL=anonymous
            export PHENIX_FBP_STATE="$TMPDIR/real-sessions"
            mkdir -p "$HOME" "$XDG_STATE_HOME" "$XDG_CACHE_HOME" "$XDG_CONFIG_HOME" "$XDG_DATA_HOME" "$TMPDIR/project"
            cd "$TMPDIR/project"
            ${nvimNixFbp}/bin/nvim-nix-fbp --headless \
              "+lua local ok, err = xpcall(function() dofile('${../tests/distribution_fbp_real.lua}') end, debug.traceback); if not ok then io.stderr:write(tostring(err)); vim.cmd('cquit 1') end" \
              '+qa!'
            touch "$out"
          '';
        }
        // lib.optionalAttrs hasFbpManagedClient {
          fbp-managed-frontend = managedCheck "managed" nvimNixFbpManaged;
        }
        // lib.optionalAttrs hasFbpAdvancedClient {
          fbp-advanced-frontend = managedCheck "advanced" nvimNixFbpAdvanced;
        }
        // lib.optionalAttrs hasP1AuthClient {
          # This client is required by nvim-nix itself, so this check cannot
          # disappear without the default package failing evaluation.
          default-p1-auth-frontend-wiring = pkgs.runCommand "phenix-default-auth-wiring" { } ''
            plugin="${phenixAiNvim}"
            test -x "${nvimNix}/bin/nvim-nix"
            grep -F '/bin/phenix-basic-p1-auth-acp' "$plugin/lua/phenix_nvim/config.lua"
            test ! -e "$plugin/lua/phenix.so"
            touch "$out"
          '';
          p1-combined-auth-frontend-wiring = pkgs.runCommand "phenix-nvim-p1-auth-wiring" { } ''
            plugin="${phenixAiNvimP1Auth}"
            test -x "${nvimNixP1Auth}/bin/nvim-nix-p1-auth"
            grep -F '/bin/phenix-basic-p1-auth-acp' "$plugin/lua/phenix_nvim/config.lua"
            test ! -e "$plugin/lua/phenix.so"
            touch "$out"
          '';
        };
    };
}
