# Maintain Nix CI

`agent/outputs.nix` defines the agent's checks. The root flake exposes them as `checks.x86_64-linux.agent-*` and CI builds every one of them. Run the commands below from `agent/`.

## Dependency reuse

Each Rust check receives only its transitive Cargo path-dependency source
closure, including dev/build dependencies. Workspace members are narrowed in
a generated root manifest. Offline Cargo metadata prunes local lock records
before locked commands execute; registry dependencies come exclusively from
the shared `importCargoLock` vendor derivation. Tests use the debug profile;
only the smoke artifact uses the release profile. Compiled Cargo target
directories are not shared across independent checks. The vendor derivation
is shared, but this is not a claim of shared compiled Rust dependencies.

New explicit workspace members and direct path dependencies are discovered
from Cargo manifests, including new shared schema and integration crates.
The dependency reader expects direct dependency tables. Extend it before adding target-specific or inherited workspace dependencies.
Fixtures are retained without an extension allowlist. All nested `target`
and `.git` directories are excluded. Root documentation does not enter Rust source closures. Documentation inside a crate can affect that crate's checks. Shared lockfile changes conservatively invalidate
Rust checks. Changes to another member's manifest only affect checks whose
closure or generated workspace policy actually changes.

Run `python3 ci/verify-invalidation.py` to compare real derivation paths after
isolated source mutations. It never edits the working tree. The test verifies
documentation independence and graph/storage source isolation.

## Launcher plugin selection

`nix/agent-plugins.nix` implements the plugin list of `mkPhenixAgent`. The
`agent-core` check builds the launcher without plugins. The `agent-plugins` check
builds a trimmed selection with a provider declared as data, and a provider and
a subcommand from the outside crate in `verification/agent-plugin`, in the debug profile. That
crate locks one package the workspace lacks; keep it that way so the check
covers lock merging. See [its usage](../packages/phenix-agent-cli/README.md#select-plugins-with-nix).

## What runs when

The required CI builds the flake checks that a pull request affects, and runs
again on `main` after the merge. For
the paths they touch, pull requests also run `agent-loom.yml` (concurrency
models) and `agent-provider-sdk.yml`. `agent-live-provider.yml` sends one real
request after a push to `main`. The benchmarks in `packages/phenix-graphs` have
no workflow; run them by hand.

## Run checks locally

Run the relevant checks:

```sh
nix build .#checks.x86_64-linux.agent-clippy
nix build .#kernel-smoke
./result/bin/kernel-smoke
nix shell --inputs-from . nixpkgs#python3 -c python3 ci/verify-invalidation.py
```

For newly created, untracked infrastructure files, use `path:.` instead of
`.` while evaluating locally; Git flakes do not include untracked files.
