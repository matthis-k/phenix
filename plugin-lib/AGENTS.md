# Agent guidance

`plugin-lib/` owns the shared Rust plugin lifecycle and contribution registry. Check `agent/` and `canvas/` for consumer behavior. The [root guidance](../AGENTS.md) applies here too.

## Local requirements

- Follow [CONTRIBUTING.md](CONTRIBUTING.md).
- Keep this crate free of graph, storage, kernel, agent, UI and product dependencies.
- Preserve typed contribution identity, revision-lease lifetime and exact failure ownership across API changes.
- Add regression tests to the owning module or `tests/`; verify with `nix build .#checks.x86_64-linux.plugin-lib-phenix-plugin-tests`.

## Code review

For Rust changes, apply the [Phenix quality guide](../docs/code-quality.md).
Keep registration and lease ownership here. A new plugin must not require this crate to know its product.
Use the `code-quality` artifact to investigate warnings. Its findings are advisory.
