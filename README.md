# Phenix

A personal desktop and app suite: an AI agent, a canvas, a desktop shell and an
editor. All programs live here and share one `flake.lock`. The hosts that
install them are in [phenix-hosts](https://github.com/matthis-k/phenix-hosts).

| Folder | Contents | Start it |
| --- | --- | --- |
| [`agent/`](agent/packages/phenix-agent-cli/README.md) | AI agent and its launcher | `nix run .#phenix` |
| [`canvas/`](canvas/README.md) | Drawing and notes, for Linux and Android | `nix run .#phenix-canvas` |
| `desktop/` | Shell, Hyprland session, greeter, lock screen | `nix run .#phenix-shell` |
| [`editor/`](editor/README.md) | Neovim distribution | `nix run .#phenix-nvim` |
| [`editor-chat/`](editor-chat/README.md) | Neovim client for the agent | part of the editor |
| [`qt/`](qt/README.md) | Qt style and controls | `nix run .#phenix-qt-controls-preview` |
| [`plugin-lib/`](plugin-lib/README.md) | Rust plugin library | |
| [`ci/`](ci/README.md) | Test and CI helpers | |

The agent needs a frontend, a profile and a provider. This runs it without an
account:

```sh
echo hello | nix run .#phenix -- run --frontend terminal --profile local --provider fake --database :memory:
```

The default editor still runs the agent from before the graph rewrite, the
`phenix-ai-legacy` input, until phenix-ai#1497 is accepted.

## Use it from another flake

| Output | Contents |
| --- | --- |
| `packages`, `apps` | Every program, by name. `nix flake show` lists them |
| `nixosModules`, `homeModules` | Desktop modules, with `default` as the full set |
| `overlays.desktop`, `overlays.editor` | The same packages as overlays |
| `lib.phenixHyprlandWrapper` | Hyprland with the Phenix configuration |

## Work on it

```sh
nix develop .#canvas                                 # or agent, desktop, qt, plugin-lib
nix build .#checks.x86_64-linux.agent-clippy         # one check, named <folder>-<check>
nix run .#phenix-maintenance -- check                # formatting, linting, workflows
nix run .#phenix-maintenance -- fix
```

Each folder's `outputs.nix` is a flake's `outputs` function.
[`nix/programs.nix`](nix/programs.nix) loads it as if it were its own flake, so
a change in one folder does not rebuild the others. Upstream versions are only
in the root [`flake.nix`](flake.nix).

See [CONTRIBUTING.md](CONTRIBUTING.md) for reports, reviews and terms.

## History

Every folder has the full history of its former repository, with paths and
issue numbers rewritten: `phenix-ai#12` in a commit message is issue 12 of that
repository. `git log -- canvas` shows a folder's history.
