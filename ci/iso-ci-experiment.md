# Generated ISO CI experiment

This is an independent candidate, not a replacement for the existing ISO acceptance gate.
The existing six acceptance steps remain ordered on one runner, and the original workflow
remains unchanged. The generator provides runner setup, Nix installation, cache policy,
scoped command invocation, concurrency and the final gate.

Regenerate: `nix eval --raw --no-update-lock-file .#lib.isoCiWorkflow > .github/workflows/iso-ci-candidate.yml`.

Known differences: the generator skips draft PRs, has no path filter or diagnostic artifact
upload configuration, and restores the cache before runner disk preparation. Do not promote
this candidate until diagnostic parity and cold/warm timing are verified. No remote builder
credentials are assumed. The generated cache writes on main only; the candidate can restore
a compatible cache but cannot populate main's cache from a PR.
