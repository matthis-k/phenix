# Build these independently on release runners. Keep the workstation closures
# out of the fast workspace inventory check.
{ inputs, ... }:
{
  perSystem =
    { pkgs, system, ... }:
    let
      apps = inputs.self.apps.${system};
      packages = inputs.self.packages.${system};
      client = inputs.phenix-ai-nvim;
      # The editor runs the pre-FBP runtime until phenix-ai#1497 is accepted.
      editorRuntime = inputs.phenix-nvim.inputs.phenix-ai;
      canvasVerification = inputs.phenix-canvas.packages.${system}.qt-verification;
    in
    {
      packages = pkgs.lib.optionalAttrs (system == "x86_64-linux") {
        checkpoint-agent = pkgs.runCommand "checkpoint-agent" { } ''
          for launcher in "${apps.phenix.program}" "${apps.phenix-ai.program}"; do
            printf 'smoke\n' | "$launcher" run --frontend terminal \
              --profile local --provider fake --database :memory: | tee reply
            grep -q smoke reply
          done
          touch "$out"
        '';

        checkpoint-editor = pkgs.runCommand "checkpoint-editor" { } ''
          export HOME="$TMPDIR/home"
          export XDG_STATE_HOME="$HOME/state" XDG_CACHE_HOME="$HOME/cache"
          export XDG_CONFIG_HOME="$HOME/config" XDG_DATA_HOME="$HOME/data"
          mkdir -p "$XDG_STATE_HOME" "$XDG_CACHE_HOME" "$XDG_CONFIG_HOME" "$XDG_DATA_HOME"
          export PHENIX_BASIC_SQLITE_PATH="$TMPDIR/basic.sqlite"
          export PHENIX_P1_BIN="${packages.phenix-ai-basic-acp}/bin/phenix-basic-acp"
          export PHENIX_AUTH_BIN="${
            editorRuntime.packages.${system}.phenix-basic-p1-auth-acp
          }/bin/phenix-basic-p1-auth-acp"
          test -x "$PHENIX_AUTH_BIN"
          test -x "$PHENIX_P1_BIN"
          test "$(cat ${packages.phenix-ai-nvim}/share/phenix-ai.nvim/phenix-ai-revision)" = "${editorRuntime.rev}"
          # Start the installed distribution normally. Check its auth launcher,
          # then exercise the installed client with the scripted ACP composition.
          timeout 180 "${apps.phenix-nvim.program}" --headless \
            "+lua local ok, err = pcall(dofile, '${./tests/editor.lua}'); if not ok then io.stderr:write(tostring(err)); vim.cmd('cquit 1') end" \
            "+lua local ok, err = pcall(dofile, '${client}/tests/p1_client_product.lua'); if not ok then io.stderr:write(tostring(err)); vim.cmd('cquit 1') end" \
            '+qa!'
          test -s "$PHENIX_BASIC_SQLITE_PATH"
          touch "$out"
        '';

        checkpoint-shell = pkgs.runCommand "checkpoint-shell" { } ''
          "${apps.phenix-shell.program}" --check-runtime
          touch "$out"
        '';

        checkpoint-canvas = pkgs.runCommand "checkpoint-canvas" { } ''
          export QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software
          export FONTCONFIG_FILE="${pkgs.makeFontsConf { fontDirectories = [ pkgs.dejavu_fonts ]; }}"
          export HOME="$TMPDIR/home" XDG_RUNTIME_DIR="$TMPDIR/runtime"
          mkdir -m 700 "$HOME" "$XDG_RUNTIME_DIR"
          # The production app omits verification commands; smoke-test uses the
          # separately packaged runner built from the same Qt application.
          timeout 240 "${canvasVerification}/bin/phenix-canvas" --smoke-test
          touch "$out"
        '';
      };
    };
}
