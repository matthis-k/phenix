# Installed-editor tests. Each starts a packaged editor headless from a clean
# user state, as a user would. The flake check set is what CI builds.
{ inputs, ... }:
{
  perSystem =
    {
      pkgs,
      self',
      system,
      ...
    }:
    let
      inherit (pkgs) lib;
      source = lib.cleanSource ../.;
      inherit (self'.packages) nvim;
      plugin = inputs.phenix-ai-nvim.packages.${system}.phenix-ai-nvim;
      clientRevision = "${plugin}/share/phenix-ai.nvim/phenix-ai-revision";

      editorTest =
        name: script:
        pkgs.runCommand "phenix-nvim-${name}" { } ''
          export HOME="$TMPDIR/home"
          export XDG_CACHE_HOME="$TMPDIR/cache" XDG_CONFIG_HOME="$TMPDIR/config"
          export XDG_DATA_HOME="$TMPDIR/data" XDG_STATE_HOME="$TMPDIR/state"
          export XDG_RUNTIME_DIR="$TMPDIR/run"
          mkdir -p "$HOME" "$XDG_CACHE_HOME" "$XDG_CONFIG_HOME" "$XDG_DATA_HOME" "$XDG_STATE_HOME"
          mkdir -m 700 "$XDG_RUNTIME_DIR"
          cp -r ${source} source
          chmod -R u+w source
          cd source
          repo_root="$PWD"

          # run FILE...: load each Lua test file; fail on the first error.
          run() {
            local args=()
            for file in "$@"; do
              args+=("+lua local ok, err = pcall(dofile, '$repo_root/$file'); if not ok then io.stderr:write(tostring(err)); vim.cmd('cquit 1') end")
            done
            ${nvim}/bin/nvim --headless "''${args[@]}" '+qa!'
          }

          ${script}
          touch "$out"
        '';

    in
    {
      checks = {
        editor-distribution = editorTest "editor-distribution" ''
          test "$(cat ${clientRevision})" = ${lib.escapeShellArg (inputs.phenix-ai.rev or "dirty")}
          # Every command name must start this editor, not stock Neovim.
          for name in vi vim; do
            test "$(realpath ${nvim}/bin/$name)" = "$(realpath ${nvim}/bin/nvim)"
          done
          run tests/queue.lua tests/review.lua tests/bars_fold_column.lua tests/folds.lua tests/distribution.lua tests/bars_render.lua
          PATH=${pkgs.git}/bin:$PATH ${
            lib.getExe inputs.neovim-nightly.packages.${system}.default
          } --clean --headless -l tests/review_alone.lua
        '';

        # Accounts, a chat and its restart, with the agent the editor starts.
        editor-agent = editorTest "editor-agent" "run tests/distribution_agent.lua";

        # Prompts, tools and a reload, with the agent's offline model.
        editor-chat = editorTest "editor-chat" ''
          export PHENIX_TEST_AGENT=${inputs.phenix-ai.packages.${system}.phenix-agent}/bin/phenix-agent
          export PHENIX_TEST_STATE="$TMPDIR/sessions"
          install -d -m 700 "$PHENIX_TEST_STATE"
          ln -s ${plugin}/share/phenix-ai.nvim/chat_product.lua tests/
          run tests/chat_product.lua
        '';
      };
    };
}
