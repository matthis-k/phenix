# Agent guidance

1. Read the owning repository's guidance, `maintenance.nix`, and `.stitch.json` before changing code.
2. Keep repository-specific verification local to `maintenance.nix`.
3. Use `nix run .#phenix-maintenance -- all` for the complete read-only repository gate.
4. Use Stitch only for workspace discovery, closure selection, ordering, and generic command execution.
5. Update providers before consumers and regenerate consumer lock files after provider merges.
6. Do not commit logs, result links, caches, local devenv state, temporary workflows, or generated diagnostics.
7. The root repository must remain aggregation-only.

## When to consult the shared guide

- On an actionable report, follow [intake](CONTRIBUTING.md#from-report-to-acceptance). Search open and closed issues and PRs across the owner and consumers before filing. Return the canonical issue and explain any related work. Use an existing PR for corrections to its diff.
- After integration and before tagging, [reconcile documentation](CONTRIBUTING.md#reconcile-documentation). Record evidence in the release PR. Fix contract violations at their source.

- Before editing, locate the [owner and current source](CONTRIBUTING.md#find-the-owner). Check the existing PR for that work.
- When names or responsibilities change, check the [shared vocabulary](CONTRIBUTING.md#shared-vocabulary). For an unresolved design choice, read [grilling](https://github.com/mattpocock/skills/blob/61703f8f71d668e40369940cc95e0d758d02e67b/skills/productivity/grilling/SKILL.md) and [domain modeling](https://github.com/mattpocock/skills/blob/61703f8f71d668e40369940cc95e0d758d02e67b/skills/engineering/domain-modeling/SKILL.md). Resolve code questions locally before asking the user.
- When debugging, changing behavior or reviewing a PR, fetch the relevant [engineering practice](CONTRIBUTING.md#shared-engineering-practices) as Markdown. Apply it directly if the harness cannot invoke it. Follow local permissions for tools, delegation and publication.
- Before reporting success, [verify the current revision](https://github.com/obra/superpowers/blob/522986dabe61efd8bee711a6ffe30df679cf6195/skills/verification-before-completion/SKILL.md). Report the command, outcome and remaining gaps.
- Before promotion, check the [checkpoint procedure](CONTRIBUTING.md#cut-a-checkpoint). Never infer merge approval from a passing check.
