# Start the installed editor as a user would and check its sign-in launcher,
# then run the client's product test inside it.
{
  pkgs,
  editor,
  client,
  agent,
}:
pkgs.runCommand "phenix-editor-installed" { } ''
  export HOME="$TMPDIR/home"
  export XDG_STATE_HOME="$HOME/state" XDG_CACHE_HOME="$HOME/cache"
  export XDG_CONFIG_HOME="$HOME/config" XDG_DATA_HOME="$HOME/data"
  mkdir -p "$XDG_STATE_HOME" "$XDG_CACHE_HOME" "$XDG_CONFIG_HOME" "$XDG_DATA_HOME"
  export PHENIX_BASIC_SQLITE_PATH="$TMPDIR/basic.sqlite"
  export PHENIX_P1_BIN="${agent.phenix-basic-acp}/bin/phenix-basic-acp"
  export PHENIX_AUTH_BIN="${agent.phenix-basic-p1-auth-acp}/bin/phenix-basic-p1-auth-acp"
  test -x "$PHENIX_AUTH_BIN"
  test -x "$PHENIX_P1_BIN"
  timeout 180 "${editor}/bin/nvim-nix" --headless \
    "+lua local ok, err = pcall(dofile, '${../tests/editor.lua}'); if not ok then io.stderr:write(tostring(err)); vim.cmd('cquit 1') end" \
    "+lua local ok, err = pcall(dofile, '${client}/tests/p1_client_product.lua'); if not ok then io.stderr:write(tostring(err)); vim.cmd('cquit 1') end" \
    '+qa!'
  test -s "$PHENIX_BASIC_SQLITE_PATH"
  touch "$out"
''
