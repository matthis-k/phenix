# Flake topology

The root [lock](../../flake.lock) selects one revision per participating
Phenix repository. The worktree policy [`.phenix-workspace.json`](../../.phenix-workspace.json)
constrains local clone discovery; the input alias `phenix-ai-nvim` resolves to
`phenix-ai.nvim`.

The [dependency diagram](current-topology.mmd) points from consumer to
provider. The root also imports every listed provider directly.
Use provider-first order for integration. See [current roles](repo-roles.md).

The standalone editor flakes retain separate FBP preview inputs. The root
makes both runtime inputs follow the selected ACP compatibility revision.
A successful standalone preview does not qualify the integrated editor.
See [production FBP acceptance](https://github.com/matthis-k/phenix-ai/issues/1497).

Run `nix run .#init-workspace -- --dry-run` to see the desired repositories,
`nix run .#workspace-overrides` to inspect local flake overrides, and
`nix run .#phenix-maintenance -- check` for source checks. Use
`nix flake check` to check the pinned inputs independently of local clones.
