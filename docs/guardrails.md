# Guardrails

- No repository may depend on a retired implementation.
- No temporary workflow, diagnostic log, result link, cache, or local state belongs in Git.
- The root repository remains aggregation-only; workspace scripts only handle local discovery and overrides.
- Workspace commands remain unaware of repository-specific maintenance semantics.
- CI must be reproducible and read-only.
- Provider changes propagate through consumer locks only after provider validation.
