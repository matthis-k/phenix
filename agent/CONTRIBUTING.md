# Contributing to Phenix AI

Follow the [shared guide](https://github.com/matthis-k/phenix/blob/main/CONTRIBUTING.md).

## Phenix AI-specific checks

Read [AGENTS.md](AGENTS.md), the [foundation specification](docs/fbp-design.md), and the [CI operations guide](docs/infrastructure.md) before changing architecture or infrastructure. Keep the kernel responsible for generic execution and plugins responsible for domain behavior and authoritative live state. Prefer maintained protocol crates at adapter boundaries. Verify the affected contract, authority and lifecycle semantics, including cancellation, failure, recovery and selected product compositions. For a replacement, verify the release and downstream package contracts before switching the baseline; do not retain parallel compatibility implementations merely to split the work.
