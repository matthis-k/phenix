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
| `act` | Press keys, type, click, scroll, look, wait for or expect something; stops at the first failure; returns the final screen as text |
| `look` | The screen or one window as a picture, with colors and icons |
| `inspect` | Windows, past notifications and messages, or the keys available here |
| `play` | Play a [scenario](#scenarios) in an editor of its own |
| `lua` | Run Lua with the `vim` API and get its return values, to set up or read state |
| `close` | Quit the started editor, or leave the joined one |

A whole chain fits into one `act` call. `look` steps return the screen in
between, and `interval_ms` types at a person's pace:

```json
[
  {"do": "keys", "keys": ":Phenix session new<CR>"},
  {"do": "wait_for", "for": {"type": "text", "text": "Choose where"}},
  {"do": "look", "window": 0},
  {"do": "keys", "keys": "jj<CR>", "interval_ms": 150}
]
```

With `"save": true`, `look` is for you and not for the agent: it saves the
picture and returns only its path and size, which spares the agent the cost of an
image. The agent can then attach or publish the file. The server picks the name,
in a folder that only you can read, and deletes the folder when it ends.

`wait_for` waits until a condition holds, `expect` checks it once. Both take
`"not": true` for the opposite.

| `type` | Holds when |
|---|---|
| `text` | `text` is on one line of the screen, or of one `window` or `buffer` |
| `window` | a visible window has this `filetype`, `title`, `name` or `current` |
| `mode` | Neovim is in this `mode`, such as `insert` |
| `event` | the autocommand `event` ran, optionally with a `pattern`, since the call began |
| `lua` | `code` returns something true |

An event counts even if it came before its `wait_for`, and each one counts once.

## Scenarios

A scenario is a test that uses the editor as a person does. The files in
`editor/scenarios/` are Lua, but the helpers only make data: the same steps that
`act` takes, played from outside against the packaged editor. Nothing is
installed in it.

```lua
return scenario("ask about a file", {
  keys("<Space>pp", { interval_ms = 100 }),
  wait_for({ type = "window", filetype = "markdown", current = true }),
  input("what does this do?"),
  expect("what does this do?"),
  expect_no({ type = "text", text = "Error" }),
  look({ window = 0 }),
}, {
  size = { 100, 30 },
  files = { ["src/a.lua"] = "return 1" },
  arguments = { "src/a.lua" },
})
```

| Helper | Step |
|---|---|
| `keys(keys, options)` | keys in Neovim's notation |
| `input(text, options)` | text exactly as written |
| `click(text or { column, row })`, `scroll({ column, row }, direction, { times = 3 })` | mouse |
| `wait_for(condition, options)`, `wait_for_no(...)` | wait until it holds, or no longer does |
| `expect(condition)`, `expect_no(condition)` | check once |
| `look(options)` | keep a picture |
| `lua(code)` | set something up inside the editor |
| `resize(columns, rows)`, `wait(ms)` | |

A plain string as the condition means that text on the screen. Steps may be
nested lists, so a local function can return a beginning that several scenarios
share. The last argument of `scenario` takes `size`, `files`, `arguments` and
`environment`, as `open` does. Every scenario starts without sign-ins.

```console
nix run .#nvim-mcp -- play --artifacts /tmp/pictures editor/scenarios
```

A failure names the line and prints the screen; `--artifacts` also keeps
pictures. The `editor-scenarios` check plays all files. Prefer `wait_for` to
`wait`, or the test is slow here and too fast on a busy computer.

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
- A window's picture and text include what other windows draw on top of it.
- Pictures leave out color emoji.
- Notifications come from the history of `snacks.nvim`. Without it, `inspect`
  has only `:messages`.

`editor-mcp` is the check. For a faster loop, run its test on a Cargo build:

```console
python3 tests/session.py target/debug/nvim-mcp "$(command -v nvim)" FONT.ttf
```
