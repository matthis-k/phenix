# The Neovim client together with the agent that it starts.
{
  self,
  nixpkgs,
  phenix-ai,
  ...
}:
let
  # The agent is built for this system only.
  system = "x86_64-linux";
  pkgs = nixpkgs.legacyPackages.${system};
  inherit (pkgs) lib;
  inherit (phenix-ai.packages.${system}) phenix-agent phenix-agent-shell;
  source = lib.cleanSource ./.;
  revision = phenix-ai.rev or "dirty";

  # The editor forwards ACP. It owns no provider sign-in, model or permission.
  launcher = pkgs.writeShellApplication {
    name = "phenix-nvim-agent";
    # The agent looks for them on PATH.
    runtimeInputs = [
      phenix-agent-shell
      pkgs.bubblewrap
    ];
    text = ''
      umask 077
      # The name is older than this launcher. Sign-ins and chats are here.
      root="''${XDG_STATE_HOME:-$HOME/.local/state}/phenix/fbp-managed"
      mkdir -p -- "$root"
      # Agents may use a project only if the user names it. They do not
      # ask for each file, and a check runs code that they wrote.
      agents=()
      if [ -n "''${PHENIX_AGENT_PROJECT:-}" ]; then
        agents+=(--agent-project "$PHENIX_AGENT_PROJECT")
        while IFS= read -r check; do
          [ -z "$check" ] || agents+=(--agent-check "$check")
        done <<< "''${PHENIX_AGENT_CHECKS:-}"
      fi
      limits=()
      [ -z "''${PHENIX_MAX_TOOL_CALLS:-}" ] || limits=(--max-tool-calls "$PHENIX_MAX_TOOL_CALLS")
      shell=()
      [ -z "''${PHENIX_SHELL:-}" ] || shell=(--shell)
      # Separated by colons, as in PATH.
      if [ -n "''${PHENIX_PROTECT:-}" ]; then
        IFS=: read -ra protected <<< "$PHENIX_PROTECT"
        for path in "''${protected[@]}"; do shell+=(--protect "$path"); done
      fi
      reads=()
      [ -z "''${PHENIX_ASK_EVERY_READ:-}" ] || reads=(--ask-every-read)
      exec ${phenix-agent}/bin/phenix-agent run \
        --frontend acp --workspace "$(pwd -P)" "''${limits[@]}" \
        --credential-store auto "''${agents[@]}" "''${reads[@]}" "''${shell[@]}" \
        --grant-provider openrouter/api --grant-provider openai/api \
        --grant-provider openai/chatgpt --grant-provider opencode-go/api \
        --grant-provider anthropic/api \
        --session-root "$root" \
        --model-classes "''${XDG_CONFIG_HOME:-$HOME/.config}/phenix/model-classes.json" \
        --grant-anonymous-model ovhcloud-anonymous/api/chat-completions/Olala-v1.0-mini-7A1B \
        --grant-anonymous-model claude-code/local/claude-code/sonnet \
        --grant-anonymous-model claude-code/local/claude-code/opus \
        --grant-anonymous-model claude-code/local/claude-code/haiku \
        --grant-anonymous-model 'claude-code/local/claude-code/*' \
        --provider-timeout-seconds 600
    '';
  };

  plugin = pkgs.vimUtils.buildVimPlugin {
    pname = "phenix-ai.nvim";
    version = "0";
    src = source;
    postInstall = ''
      substituteInPlace "$out/lua/phenix_nvim/config.lua" \
        --replace-fail 'command = "phenix-nvim-agent"' 'command = "${lib.getExe launcher}"'
      # Tests that also run inside a complete editor.
      for test in chat_product accounts_product tree_driver live_account chat_live project_live; do
        install -Dm644 "${source}/tests/$test.lua" "$out/share/phenix-ai.nvim/$test.lua"
      done
      printf '%s\n' ${lib.escapeShellArg revision} > "$out/share/phenix-ai.nvim/phenix-ai-revision"
    '';
  };

  clientTest =
    name: script:
    pkgs.runCommand "phenix-ai-nvim-${name}" { nativeBuildInputs = [ pkgs.neovim ]; } ''
      set -euo pipefail
      export HOME="$TMPDIR/home"
      export XDG_STATE_HOME="$TMPDIR/state" XDG_CACHE_HOME="$TMPDIR/cache"
      export XDG_CONFIG_HOME="$TMPDIR/config"
      mkdir -p "$HOME" "$XDG_STATE_HOME" "$XDG_CACHE_HOME" "$XDG_CONFIG_HOME" "$TMPDIR/project"
      cd "$TMPDIR/project"
      # run PLUGIN TEST ARG...: one test in a fresh Neovim without a configuration.
      run() {
        local plugin=$1 test=$2
        shift 2
        nvim --headless -u NONE --cmd "set rtp^=$plugin" --cmd "runtime plugin/phenix.lua" \
          -l "${source}/tests/$test.lua" "$@"
      }
      ${script}
      touch "$out"
    '';
in
{
  packages.${system} = {
    default = plugin;
    phenix-ai-nvim = plugin;
  };

  checks.${system} = {
    # Syntax alone, so that a malformed test does not fail only after a build.
    lua-syntax = pkgs.runCommand "phenix-ai-nvim-lua-syntax" { nativeBuildInputs = [ pkgs.luajit ]; } ''
      set -euo pipefail
      while IFS= read -r -d "" file; do
        luajit -b "$file" /dev/null
      done < <(find ${source}/lua ${source}/tests -type f -name '*.lua' -print0)
      touch "$out"
    '';
    # The client and its windows against a scripted agent.
    ui = clientTest "ui" ''
      for test in \
          agents client_sdk p1_client_close p1_client_transport p1_model_picker commands \
          provider_auth_model_ux p1_permission p1_transcript p1_transcript_tail \
          p1_transcript_updates p1_transcript_disclosure p1_ui_runtime p1_native_auth_ui \
          p1_auth_cancel p1_auth_env_source p1_oauth_ux_journey n5_submission_lifecycle \
          n5_editor_context_isolation n5_client_tool_admission queue_lifecycle \
          p1_runtime_generation p1_provider_catalog p1_provider_read_queries managed_selection \
          managed_model_command usage_limits p1_credential_revoke p1_scoped_credential_ui \
          session_titles session_buffers references compose_files image ui_state \
          transcript_prompt_focus p1_model_config structured_ui; do
        run ${source} "$test"
      done
    '';
    # The installed plugin with the agent's offline model.
    chat = clientTest "chat" ''
      test "$(cat ${plugin}/share/phenix-ai.nvim/phenix-ai-revision)" = ${lib.escapeShellArg revision}
      export PHENIX_TEST_AGENT=${phenix-agent}/bin/phenix-agent PHENIX_TEST_STATE="$TMPDIR/sessions"
      install -d -m 700 "$PHENIX_TEST_STATE"
      run ${plugin} chat_product
      run ${plugin} startup_recovery
      printf %s synthetic-file-data > sample.txt
      run ${plugin} project_tools_product "$PHENIX_TEST_AGENT"
    '';
    # The agent as this plugin starts it, without an account.
    accounts = clientTest "accounts" "run ${plugin} accounts_product";
  };
}
