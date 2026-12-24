# The editor's MCP server

`nvim-mcp` lets an agent use Phenix Neovim as a person does and see the result.
It is a development tool: no editor package contains or needs it.

`.mcp.json` offers it as `phenix-nvim` to agents started in this repository. Run
`nix build .#nvim-mcp` once before; the first build includes the editor
(`nvim-nix-fbp-advanced`). To use another Neovim:

```console
nix run .#nvim-mcp -- --editor "$(command -v nvim)"
```

| Tool | Purpose |
|---|---|
| `open` | Start a fresh editor, with files, a directory, a size or environment variables |
| `attach` | Join an editor you have open; without a socket, list them |
| `act` | Press keys, type, click, scroll, wait; stops at the first failure; returns the screen as text |
| `look` | The same screen as a picture, with colors and icons |
| `inspect` | Windows, past notifications and messages, or the keys available here |
| `close` | Quit the started editor, or leave the joined one |

## What it can reach

- `open` uses a temporary home and drops the environment, so sign-ins, sessions,
  API keys and the clipboard stay out. This is isolation from your settings, not
  a sandbox: the editor can still read and write your files.
- `personal: true` uses your real settings, sign-ins and sessions.
- `attach` types into your open editor. You see everything as it happens, and it
  keeps running when the agent leaves.

## Limits

- Input and drawing go through Neovim's UI protocol. The terminal's own key
  handling, fonts and inline images need a test in a real terminal.
- `idle` means that Neovim has handled the input. A plugin that asks for a key,
  such as which-key, also counts as idle; the screen shows it.
- Pictures leave out color emoji.
- Notifications come from the history of `snacks.nvim`. Without it, `inspect`
  has only `:messages`.

`editor-mcp` is the check. For a faster loop, run its test on a Cargo build:

```console
python3 tests/session.py target/debug/nvim-mcp "$(command -v nvim)" FONT.ttf
```
