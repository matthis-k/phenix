# The shell's MCP server

`shell-mcp` lets an agent use the Phenix shell as a person does and see the
result. It is a development tool: no desktop package contains or needs it.

How you start it decides what the agent gets. No tool can change that later.

| Started with | The agent gets |
|---|---|
| nothing | A hidden shell of its own, apart from your desktop |
| `--visual` | Pictures of what you pick in the share dialog of your Hyprland desktop |
| `--input` | The same, and clicks and keys inside what you picked |

`.mcp.json` offers the first as `phenix-shell` to agents started in this
repository. Run `nix build .#shell-mcp` once before; the first build includes the
shell. The other two are yours to add, from a terminal in your session:

```console
claude mcp add my-desktop -- nix run .#shell-mcp -- --visual
```

With `save` set, `look` is for you and not for the agent: it saves the picture and
returns only its path and size, which spares the agent the cost of an image. The
agent can then attach or publish the file. The server picks the name, in a folder
under `$XDG_RUNTIME_DIR` that only you can read, and deletes the folder when it ends.

## A hidden shell

| Tool | Purpose |
|---|---|
| `open` | Start a fresh shell, with a screen size, a checkout to run, or environment variables |
| `act` | Click, hover, drag, scroll, press keys, type, wait; stops at the first failure; returns what is on the screen |
| `look` | The same with a picture |
| `run` | Run a command in the session, such as `phenix-shell ipc show` or `notify-send` |
| `log` | What the shell printed, with QML errors |
| `close` | End the session |

To work on the shell, open it with `source` set to the `desktop` directory of the
checkout. It reloads when a file changes. Quickshell sometimes crashes during a
reload; `log` tells, and `open` starts it again.

### What it can reach

The shell runs under a Sway of its own that draws to memory, in a `bwrap`
sandbox with an empty home. It has no network and no system services, and can
write only to its temporary directory. Switching Wi-Fi off or shutting down
therefore changes nothing outside. It can read files outside `/home`, `/root`,
`/run` and `/tmp`; `readable` adds more.

It never touches the desktop you are using.

### How it reads the screen

Elements come from the accessibility tree, so a new part of the shell shows up
without a change here. An element needs an `Accessible.role` and
`Accessible.name` to be listed. Plain `Text` is not listed; use a picture.

The patch in `modules/patches/sway-surfaces.patch` adds a request to Sway that
lists where its windows are. Programs only know positions within a window.

### Limits

- Workspaces, window previews and other Hyprland features are missing under Sway.
- Wi-Fi, Bluetooth, sound, battery, brightness and VPN look unavailable.
- The shell runs in its test mode, because it finds its screen only through
  Hyprland otherwise. Launcher results do not start programs, and the list of
  applications is empty.
- Rows scrolled out of a list may still be listed. A picture shows the truth.
- The lock screen and the login screen are not covered.

## Your own desktop

With `--visual` or `--input`, the tools are `look`, `stop` and, for `--input`,
`act`. The first `look` opens the share dialog of the desktop portal. Pick a
window, an area or a screen; the agent gets pictures of that and of nothing else.
Without a pick it gets nothing, and a dialog that nobody answers closes after five
minutes. It has no list of elements, since accessibility
would tell it about every window. Sharing ends with `stop`, or when the agent does.
Saved pictures go away with it. If you end it from the desktop, that happens at the
agent's next call.

Hyprland's portal has no part for input, so the server itself checks every click
and key against your pick, just before it makes them:

- Outside the pick, on a locked desktop, or where another window, a bar or a menu
  may cover a shared window, clicks are refused.
- Keys need the shared window to have the keyboard. For an area or a screen, the
  window with the keyboard has to be entirely inside.
- Key combinations with Super, and those bound in Hyprland, are refused.
- A shared workspace can only be seen.

This keeps an agent from mistakes. It is no sandbox: an agent that may run
commands as you can take pictures and start this server with other options by
itself. A click in a terminal or browser window also reaches everything that this
program can do. And you share one mouse and keyboard, so between the check and the
click you may still move something in the way. A launcher on another screen can
take the keys meant for a shared area or screen.

The portal does not tell which window or area you picked. The Phenix desktop wraps
the share dialog of every program so that it notes this in
`$XDG_RUNTIME_DIR/phenix-share-pick` and closes when nobody answers
(`modules/nixos/hyprland/share-picker.nix`). Without that, input works only for
whole screens.

## Tests

`desktop-shell-mcp` checks the hidden shell. For a faster loop, run its test on a Cargo
build, with the programs of the package in `PATH`:

```console
python3 tests/session.py target/debug/shell-mcp "$(command -v quickshell)" \
  AT_SPI2_CORE/share/dbus-1/services
```

`nix build .#phenix-share-vm` checks the shared desktop with real Hyprland and its
portal in a virtual machine. A script stands in for the person at the dialog.
