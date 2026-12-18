# Agent instructions

- Follow [CONTRIBUTING.md](CONTRIBUTING.md).
- Keep this crate free of graph, storage, kernel, agent, UI and product dependencies.
- Preserve typed contribution identity, revision-lease lifetime and exact failure ownership across API changes.
- Add regression tests to the owning module or `tests/`; verify with `nix run .#phenix-maintenance -- test rust`.
