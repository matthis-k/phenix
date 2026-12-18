# Agent instructions

- Follow [CONTRIBUTING.md](CONTRIBUTING.md) and the behavior contract in [README.md](README.md).
- Keep reusable styling, controls and QML components here; do not fetch or authorize system operations from library controls.
- Preserve the public `Phenix.Style`, `Phenix.Ui` and `Phenix.Hints` modules and verify behavior with headless Qt tests.
- CI and git hooks are generated from `modules/development.nix`; edit the Nix declaration rather than `.github/workflows/ci.yml`.
