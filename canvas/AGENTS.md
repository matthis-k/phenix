# Architecture rules

- Do not add built-in semantic object types or tools to core. Standard and external contributions share the same contract.
- Use open traits for open behavior; use closed enums only for intentionally closed protocols. Avoid enum-plus-Custom dispatch wrappers.
- Reuse the standalone Phenix plugin foundation; no parallel lifecycle or registration framework. No FBP/agent dependencies.
- Avoid forcing optional capabilities into a universal trait; prove interoperation with independent plugins before generalizing.
- Keep semantic payloads separate from render caches and retain unknown payloads during round trips.
- Keep note-taking responsive; no storage or expensive widget execution on the live input path.
- Test actual behavior: core-only composition, external plugin symmetry, transactional rollback, preservation with absent providers.
- Keep documentation concise and central. Add implementation details in code only where non-obvious.
