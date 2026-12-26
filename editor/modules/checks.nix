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
      clientRevision =
        inputs.phenix-ai-nvim.packages.${system}.phenix-ai-nvim
        + "/share/phenix-ai.nvim/phenix-ai-revision";

      editorTest =
        name: script:
        pkgs.runCommand "phenix-nvim-${name}"
          {
            nativeBuildInputs = [
              pkgs.coreutils
              pkgs.python3
            ];
          }
          ''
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

            # run EDITOR FILE...: load each Lua test file; fail on the first error.
            run() {
              local editor=$1
              shift
              local args=()
              for file in "$@"; do
                args+=("+lua local ok, err = pcall(dofile, '$repo_root/$file'); if not ok then io.stderr:write(tostring(err)); vim.cmd('cquit 1') end")
              done
              "$editor" --headless "''${args[@]}" '+qa!'
            }

            ${script}
            touch "$out"
          '';

      # The editor starts, registers :Phenix and selects the expected ACP launcher.
      launcherTest = editor: launcher: ''
        ${editor} --headless \
          "+lua local ok, m = pcall(require, 'phenix_nvim'); assert(ok and type(m.authenticate) == 'function'); assert(vim.fn.exists(':Phenix') == 2); local c = require('phenix_nvim.config').get(); assert(c.command:find('${launcher}', 1, true))" \
          '+qa!'
      '';

      bin = name: lib.getExe' self'.packages.${name} name;
    in
    {
      checks = lib.optionalAttrs (system == "x86_64-linux") {
        editor-distribution = editorTest "editor-distribution" ''
          test "$(cat ${clientRevision})" = ${lib.escapeShellArg (inputs.phenix-ai.rev or "dirty")}
          # Every command name must start this distribution, not stock Neovim.
          for name in nvim vi vim; do
            test "$(realpath ${self'.packages.nvim-nix}/bin/$name)" = "$(realpath ${bin "nvim-nix"})"
          done
          run ${bin "nvim-nix"} tests/queue.lua tests/review.lua tests/bars_fold_column.lua tests/folds.lua tests/distribution.lua tests/bars_render.lua
          PATH=${pkgs.git}/bin:$PATH ${
            lib.getExe inputs.neovim-nightly.packages.${system}.default
          } --clean --headless -l tests/review_alone.lua
        '';

        # The default editor exposes :Phenix auth with no credential configuration.
        editor-presets = editorTest "editor-presets" ''
          run ${bin "nvim-nix"} tests/distribution.lua tests/distribution_p1_auth_no_env.lua
          test "$(stat -c %a "$XDG_STATE_HOME/phenix/p1-auth-credentials")" = 700
          run ${bin "nvim-nix-managed"} tests/distribution_managed_providers.lua
          # The Basic launcher owns storage initialization.
          run ${bin "nvim-nix-basic"} tests/distribution_p1.lua
          test -s "$XDG_STATE_HOME/phenix/basic.sqlite"
          test "$(stat -c %a "$XDG_STATE_HOME/phenix/basic.sqlite")" = 600
        '';

        editor-openai-api = editorTest "editor-openai-api" (
          launcherTest (bin "nvim-nix-openai-api") "phenix-basic-openai-api-acp"
        );

        # Real installed ACP auth from a clean user state.
        editor-p1-auth = editorTest "editor-p1-auth" ''
          ${launcherTest (bin "nvim-nix-p1-auth") "phenix-basic-p1-auth-acp"}
          run ${bin "nvim-nix-p1-auth"} tests/distribution_p1_auth_no_env.lua
          test "$(stat -c %a "$XDG_STATE_HOME/phenix/p1-auth-credentials")" = 700
        '';

        # Neovim -> ACP -> a local streaming HTTP provider, no API billing.
        editor-live-provider = editorTest "editor-live-provider" ''
          python3 tests/distribution_live.py ${bin "phenix-p1-live-prompt"} "$TMPDIR/live"
          test -s "$TMPDIR/live/result.json"
        '';
      };
    };
}
