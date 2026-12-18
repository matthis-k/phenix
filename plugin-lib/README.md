# Phenix Plugins

`phenix-plugins` is the shared Rust foundation for typed plugin factories,
contribution registration, staged lifecycle management, failure ownership and
exact revision leases. It owns no graph, agent, kernel or product semantics.

The crate is named `phenix-plugin` and supports Rust 2024. Depend on an exact
repository revision:

```toml
[dependencies]
phenix-plugin = { git = "https://github.com/matthis-k/phenix-plugins.git", rev = "<revision>" }
```

## Public contract

- `PluginCatalog` creates typed plugin instances from raw configuration.
- `PluginSet` and `StagedPlugin` prepare, activate, replace and unload plugin
  sets while preserving existing revision leases.
- `Contribution`, `Contributions` and `Registrar` let independent crates publish
  typed contributions without coupling to host or product types.
- `Failure`, `CallbackError` and `CallbackPhase` retain structured error context
  and phase ownership across lifecycle and callback boundaries.
- Existing handles remain valid after reloads and reject use after unload or
  failed replacement.

The library provides no parallel graph, storage, agent or UI framework. Add
capabilities by extending the shared contract or defining contributions in the
owning repository.

## Verification

```sh
cargo test --locked
cargo test --doc --locked
nix flake check
nix run .#phenix-maintenance -- test rust
```

CI and git hooks are generated from `modules/development.nix` through
`phenix-flake-ci`. Edit the Nix declaration rather than `.github/workflows/ci.yml`.
