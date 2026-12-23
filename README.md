# Phenix

Phenix is a Nix flake workspace composed from independent provider and consumer repositories.

The root repository is aggregation-only. It pins child flakes, re-exports packages, apps, modules, and host configurations, and provides the workspace development shell.

## Agent architecture

The `phenix` and `phenix-ai` apps run the FBP launcher `phenix-agent` from the selected `phenix-ai` revision. The default editor still runs the earlier ACP revision (`phenix-ai` `dbfe3476`) until [phenix-ai#1497](https://github.com/matthis-k/phenix-ai/issues/1497) accepts FBP there.

The launcher needs a frontend, a profile and a provider, so a bare `nix run .#phenix` prints its help. Try it without credentials:

```sh
echo hello | nix run .#phenix -- run --frontend terminal --profile local --provider fake --database :memory:
```

- `phenix-ai` owns the headless ACP runtime, provider integration, sessions, routing, workflows, and execution semantics.
- `phenix-ai.nvim` owns the editor-side AI plugin and FBP preview work.
- `phenix-nvim` is the Neovim frontend and runs the pinned ACP revision of `phenix-ai`.
- `phenix-plugins` owns the shared Rust plugin lifecycle, contribution registry, and revision leases.
- `phenix-qt-lib` owns the shared Qt Quick Controls style, QML style modules, and UI components.
- `phenix-de` owns the desktop environment and graphical shell integration.
- `phenix-hosts` installs the frontend and runtime for concrete systems.

All Phenix inputs in this root are unified through `follows` so the root lock graph contains one revision of each participating repository. The editor's `phenix-ai` revision is the one exception, listed in [`pin-exceptions.json`](pin-exceptions.json). Product flakes keep their standalone pins; the root resolves them to this checkpoint baseline.

## Flake interface

| Output | Use |
| --- | --- |
| `packages.<system>.default`, `phenix-workspace` | Workspace lifecycle CLI |
| `packages.x86_64-linux.phenix`, `phenix-ai` | `phenix-agent` launcher, also exposed as apps |
| `packages.x86_64-linux.phenix-ai-basic-acp` | ACP executable of the editor's earlier runtime |
| `packages.<system>.phenix-ai-nvim`, `phenix-nvim` | Editor client and Neovim distribution |
| `apps.<system>.phenix-shell`, `phenix-canvas` | Graphical desktop shell and Canvas |
| `nixosConfigurations` | [Host configurations](https://github.com/matthis-k/phenix-hosts) |
| `nixosModules`, `homeModules` | [Selected provider modules](phenix-re-exports.nix) |

Run `nix run .#phenix-workspace -- --help` or build the integrated editor with
`nix build .#phenix-nvim`. Use the locked flake for acceptance. Local
workspace overrides can select newer sources, including an incompatible
AI package layout. See [the topology](docs/architecture/flake-topology.md).

## Local workspace

The root owns the desired Phenix repository set through its lock graph and `.phenix-workspace.json` policy. Local clones live under the gitignored `repos/` directory.

```sh
# Clone missing repositories and fast-forward clean existing clones.
nix run .#init-workspace

# Preview or apply removal of obsolete wrapper-managed clones.
nix run .#clean-workspace
nix run .#clean-workspace -- --apply

# Run arbitrary Nix commands against the root with local flake overrides.
nix run .#nixdev -- flake check
nix run .#nixdev -- develop
nix run .#nixdev -- build .#phenix
```

`nixdev` changes to the Phenix root, injects `--override-input` for every local Phenix flake, and then forwards the remaining arguments directly to Nix. The convenience apps `dev` and `check-local` remain aliases for `nixdev -- develop` and `nixdev -- flake check`.

The local commands use `git+file:` input overrides and do not modify the production lock file. Dirty tracked changes are evaluated immediately. New files only need `git add`; they do not need to be committed.

## Maintenance

Repository checks are defined through the shared `phenix-flake-ci` interface in `modules/development.nix`:

```sh
nix run .#phenix-maintenance -- all
nix run .#phenix-maintenance -- check
nix run .#phenix-maintenance -- test
nix run .#phenix-maintenance -- fix
```

## Workspace coordination

Workspace commands derive the desired repositories from the root lock and policy.
Run affected repository checks in provider-first order after updating any provider.
The root maintenance gate validates the pinned inputs independently of local clones.
