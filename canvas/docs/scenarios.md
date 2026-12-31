# Scenarios and the Canvas MCP server

A scenario is a JSON file with input and what must hold afterwards. The same
engine, the `control` plugin, plays scenario files in CI and serves an agent
through MCP, so a finding from an interactive session becomes a test unchanged.

It exists only in verification builds (`nix build .#canvas-verification`). It always
works on temporary notebooks and settings; a notebook named by `copy_of` is
copied first.

## MCP server

`.mcp.json` offers `phenix-canvas` to agents started in this repository. Run
`nix build .#canvas-mcp` once before; the first build includes the application.
Restart the server to pick up a change to Canvas. For a faster loop, point it at
a CMake build with `-DCANVAS_BUILD_VERIFICATION=ON -DCANVAS_EXTRA_PLUGINS=control`:

```console
nix run .#canvas-mcp -- --app build/phenix-canvas --scenarios scenarios
```

| Tool | Purpose |
|---|---|
| `open` | Start over, optionally from a copy of a notebook, or `visible` on your display |
| `act` | Run steps through the real window; stops at the first failure; returns the state |
| `look` | A picture of the window |
| `inspect` | Document state, tools, or visible controls |
| `save_scenario` | Write the session to `scenarios/`, after two fresh runs reproduced it |
| `replay_scenario` | Run a file as CI does |

## Files

```json
{
  "version": 1,
  "name": "line",
  "description": "A stroke stays after the pen lifts",
  "steps": [
    {"do": "tool", "tool": "phenix.ink.pen"},
    {"do": "pen", "points": [[400, 300], [700, 500]]},
    {"do": "expect", "state": {"objects.count": 1}}
  ]
}
```

`window` is optional (`[1280, 800]`). A file needs at least one `expect`; an
unknown command or field is an error. Any step may carry a `note`, which names
it in the log.

| `do` | Fields |
|---|---|
| `open` | `copy_of`, relative to the file |
| `tool` | `tool` |
| `parameter` | `tool`, `key`, `value` |
| `pen` | `points` of `[x, y]` or `[x, y, pressure]`; `pressure`, `tilt`, `button: "barrel"`, `hover`, `modifiers` |
| `mouse` | `points`; `button`, `hover`, `modifiers` |
| `touch` | `fingers`: one list of points per finger |
| `key` | `key` such as `Ctrl+Z`; `press`: `tap`, `down` or `up` |
| `type` | `text` |
| `click` | `control` or `at`; `with`: `mouse`, `pen` or `touch`; optional `hold_ms` |
| `wait` | `ms` |
| `screenshot` | `name` |
| `expect` | `state`: paths into the state, each with a value or a rule |

Gestures also take `duration_ms`, `hold_ms`, `samples` between points and
`frames`, the number of pictures taken on the way. Rules are `at_least`,
`at_most`, `near` with `within`, `not` and `contains`.

Play one with `phenix-canvas --scenario FILE --artifacts DIR`. A failure saves a
screenshot there and prints the state.

## Limits

- Input enters at Qt's window-system interface. Compositor, driver and tablet
  behavior, latency and the feel of the pen need a [device test](user-test.md).
- CI renders offscreen in software. GPU output has its own job.
- A saved scenario records what Canvas did, which may be the bug. Whoever adds
  one decides that its expectations are right.
