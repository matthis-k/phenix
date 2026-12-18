# Flake topology

The root [lock](../../flake.lock) selects one revision per participating
Phenix repository. [Stitch](../stitch.md) derives edges directly from the lock.
[Root metadata](../../.stitch.json) supplies only the role so edges are declared once. The input alias
`phenix-ai-nvim` resolves to `phenix-ai.nvim`.

The [dependency diagram](current-topology.mmd) points from consumer to
provider. The root also imports every listed provider directly.
Use provider-first order for integration. See [current roles](repo-roles.md).

The standalone editor flakes retain separate FBP preview inputs. The root
makes both runtime inputs follow the selected ACP compatibility revision.
A successful standalone preview does not qualify the integrated editor.
See [production FBP acceptance](https://github.com/matthis-k/phenix-ai/issues/1497).

Run `stitch workspace inventory . --json` to see the desired repositories
and `stitch graph verify . --strict` to validate a populated workspace.
Use `nix flake check` to check the pinned inputs independently of local
development clones.
