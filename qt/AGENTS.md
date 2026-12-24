# Agent guidance

`qt/` owns the shared Qt Quick Controls style and QML components. Check `desktop/` and `canvas/` for host behavior. The [root guidance](../AGENTS.md) applies here too.

## Local requirements

- Follow [CONTRIBUTING.md](CONTRIBUTING.md) and the behavior contract in [README.md](README.md).
- Keep reusable styling, controls and QML components here; do not fetch or authorize system operations from library controls.
- Preserve the public `Phenix.Style`, `Phenix.Ui` and `Phenix.Hints` modules and verify behavior with headless Qt tests.

## Code review

For Qt QML changes, apply the [Phenix quality guide](../docs/code-quality.md).
Keep shared appearance and gesture behavior reusable. A second host must be able to supply a different action without importing Quickshell.
Use the `code-quality` artifact to investigate warnings. Its findings are advisory.
