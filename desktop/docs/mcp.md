# The shell's MCP server

`shell-mcp` lets an agent use the Phenix shell as a person does and see the
result. It is a development tool: no desktop package contains or needs it.

`.mcp.json` offers it as `phenix-shell` to agents started in this repository. Run
`nix build .#shell-mcp` once before; the first build includes the shell.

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

## What it can reach

The shell runs under a Sway of its own that draws to memory, in a `bwrap`
sandbox with an empty home. It has no network and no system services, and can
write only to its temporary directory. Switching Wi-Fi off or shutting down
therefore changes nothing outside. It can read files outside `/home`, `/root`,
`/run` and `/tmp`; `readable` adds more.

It never touches the desktop you are using, and cannot join it.

## How it reads the screen

Elements come from the accessibility tree, so a new part of the shell shows up
without a change here. An element needs an `Accessible.role` and
`Accessible.name` to be listed. Plain `Text` is not listed; use a picture.

The patch in `modules/patches/sway-surfaces.patch` adds a request to Sway that
lists where its windows are. Programs only know positions within a window.

## Limits

- Workspaces, window previews and other Hyprland features are missing under Sway.
- Wi-Fi, Bluetooth, sound, battery, brightness and VPN look unavailable.
- The shell runs in its test mode, because it finds its screen only through
  Hyprland otherwise. Launcher results do not start programs, and the list of
  applications is empty.
- Rows scrolled out of a list may still be listed. A picture shows the truth.
- The lock screen and the login screen are not covered.

`desktop-shell-mcp` is the check. For a faster loop, run its test on a Cargo
build, with the programs of the package in `PATH`:

```console
python3 tests/session.py target/debug/shell-mcp "$(command -v quickshell)" \
  AT_SPI2_CORE/share/dbus-1/services
```
