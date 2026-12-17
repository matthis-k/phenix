# Generated ISO CI experiment

Independent of the ISO synchronization and existing acceptance gate.

The candidate uses the upstream runner/artifact policy in phenix-flake-ci PR #78.
Render CI evaluates that exact library revision with an explicit input override.
The existing generated workflow remains the baseline until the library is merged,
its Nix-generated input lock is committed, and the new generated workflow passes
cold/warm VM acceptance with diagnostic parity. No remote builder credentials are assumed.

The generated cache writes on main only. Benchmark its restore overhead and actual
reuse before enabling it as the required acceptance path.
