# Agent check flow

Run the narrow check for the change while iterating. Before merge, verify
the proposed tree with the owning repository's checks. Follow its
`AGENTS.md` for commands. Use the root lock graph to identify affected consumers
when a shared contract changes.

In the [PR](../../CONTRIBUTING.md#review-a-concrete-change), link the issue
when applicable. State the tested revision, results and any remaining gaps.
Recheck if the base or diff changes.
