# Agent guidance

## Issues and pull requests

- Answer questions directly. Before filing, search open and closed issues and PRs here and in the former repository of the affected folder. Reuse the matching thread.
- Report bugs and feature requests as the [shared guide](CONTRIBUTING.md#from-report-to-acceptance) describes. Keep issues open until acceptance on `main`.
- Branch from `main` and open PRs against it, as [Branches and releases](CONTRIBUTING.md#branches-and-releases) describes. Merge only with delegated authority.

## Working here

- Find the [owner](CONTRIBUTING.md#find-the-owner) of a rule and read that folder's `AGENTS.md`. Change shared code and its users in one PR.
- Add an upstream input in the root `flake.nix` and hand it to a folder in `nix/programs.nix`. Folders have no flake or lock file.
- [Try a visible change](CONTRIBUTING.md#try-the-change-first) through the program's MCP server before running checks or pushing.
- `nix develop` gives the Rust tools of `agent`. Other folders have their own shell, such as `nix develop .#canvas`.
- Build the affected `checks.x86_64-linux.<folder>-*` while iterating. The check `x` in `<folder>/outputs.nix` is called `<folder>-x` there. Run `nix run .#phenix-maintenance -- check` before review.
- Every build and test in the gate is a flake check. CI runs only the checks whose inputs changed since they last passed; `ci/checks.py` picks them.
- Keep logs, result links, caches and generated diagnostics out of commits.

## Code review

Use the [code quality guide](docs/code-quality.md). Identify the owner of the changed rule and check one likely follow-up edit.
