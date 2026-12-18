# Contributing to Phenix

This guide applies to humans and agents across the ecosystem. Check the
[current locations](docs/architecture/repo-roles.md) alongside the intended
ownership below. During migration, product names and repository paths differ.

## Find the owner

| Repository | Owns |
| --- | --- |
| `phenix` | Central user-facing flake and reproducible ecosystem snapshot. Expose products here and independently. Select one revision of each Phenix product across the entire resolved graph. |
| `phenix-plugins` | Shared Rust plugin authoring and loading infrastructure for AI and Canvas. Justify custom machinery against existing crates with concrete authoring examples. |
| `phenix-ai` | Flow-based AI framework. The empty composition does nothing. Ship Basic and Advanced as examples, with Basic a subset of Advanced. Support plugins joining a fixed composition through declared extension points without editing it. |
| `phenix-qt-lib` | Qt Quick Controls style and shared QML components. Provide automatic spacing, rounding and color defaults with explicit overrides. Keep the library usable without Quickshell. |
| `phenix-shell` | Quickshell desktop interface, launcher, system controls and interaction policy. Consume the shared Qt library. |
| `phenix-de` | Shell integration, desktop session and freedesktop compatibility. |
| `phenix-canvas` | Spatial document framework and selectable first-party plugin set. Consume both shared libraries. Keep tool behavior and geometry here. |
| `phenix-flake-ci` | Test semantics, execution interface and Nix backend generating GitHub Actions. Nix schedules builds. GitHub jobs supply workers through Tailscale and Nix remote builders. Configure shared caches here. Keep the consumer declaration simpler than equivalent YAML. |
| `phenix-hosts` | Desktop, laptop, EliteBook and live-installer configurations, keyed and unkeyed ISO outputs and installation acceptance scenarios. Keep key material out of Git and public artifacts. |
| `phenix-ai.nvim` | Neovim harness experience and client protocol integration. |
| `phenix-nvim` | Neovim distribution and configuration, including the AI client. |

### Migration notes

At the initial audit the graphical shell lived in `phenix-de/configs/phenix-shell`.
The GitHub repository called `phenix-shell` supplied development shells.
The Qt and plugin libraries did not yet have dedicated repositories.
Trace shared components to their provider before touching either consumer.
The live installer work began in [root PR #50](https://github.com/matthis-k/phenix/pull/50). Move its implementation to Hosts
and retain convenient root outputs. Keep the integrated ACP compatibility
pin until [FBP acceptance](https://github.com/matthis-k/phenix-ai/issues/1497).

Stitch owns dependency discovery and ordered execution. Tools currently
contains workspace operations. Pins and Packages supply shared Nix inputs and
packaging. Preserve their current responsibilities until a migration is
agreed. Keep retired runtimes out of new dependencies.

## From report to acceptance

Use the same process for human and AI contributions. An issue preserves the
problem and its acceptance criteria. A pull request reviews a concrete change
against a base. A branch isolates work, a commit explains a coherent step,
and a milestone groups issues toward a release.

### Triage the report

1. Read the report, local guidance, current implementation and relevant
   glossary. Identify the owner and affected consumers. Answer questions
   directly. Track actionable defects, requirements, investigations and
   deferred work. A trivial edit can go straight to review.
2. Search open **and closed** issues and PRs in the owner, providers,
   consumers and root. Try the symptom, UI term, aliases and exact error
   separately. Inspect candidate descriptions, comments, linked diffs and
   the version the reporter used. Check again before filing if others are
   working on the same area.
3. Apply the decision table. When authorized, update or file the record.
   Otherwise give the reporter the draft and state what remains unpublished.
   Return the canonical link, related work, what differs and the next step.

| Finding | Action |
| --- | --- |
| Same open problem | Add new evidence or clarify acceptance on the existing issue. Skip empty updates. |
| Related, independently testable outcome | Open a linked issue and explain the difference. Split multi-part reports under a tracker, reusing existing issues. |
| Closed but originally incomplete | Reopen with evidence when appropriate. Keep unresolved requirements visible. |
| Regression after verified acceptance | File a linked regression with last known good and first known bad revisions if available. |
| Already fixed | Link the landed change, affected versions and verification. |
| New problem | File in the owning repository. Record the observation separately from the suspected cause. |

For example, search for both the shared control and its host-specific behavior.

```sh
repo=matthis-k/phenix-de
query='"edge handle" in:title,body,comments'
gh issue list -R "$repo" --state all --search "$query" --limit 100
gh pr list -R "$repo" --state all --search "$query" --limit 100
```

Record the expected and actual behavior, environment, revision, reproduction,
relevant evidence, constraints, non-goals, dependencies and testable acceptance.
Keep requirements and major decisions current in the issue. Redact secrets
and private data. A duplicate should point to its canonical record.

### Review a concrete change

- Start a PR when there is a reviewable diff. Keep preliminary planning in
  the issue. Reuse an open PR for defects in its implementation, review
  feedback, CI corrections and missing tests. After merge use a corrective PR.
- One issue can take several PRs. One cohesive PR can cover related issues.
  Link each outcome to its test. Keep unrelated fixes separate. Prefer short
  stacks with explicit dependencies. Explain large inseparable changes.
- Use `Refs owner/repo#123` for dev, partial or cross-repository work. Reserve
  `Closes #123` for a default-branch merge that satisfies every criterion.
  If post-merge CI, device testing or consumer adoption remains, close the
  issue manually after evidence on main. Leave parent trackers open until
  their own criteria pass.
- A superseded experiment can close with a replacement link or decision.
  Carry unresolved acceptance forward. Keep tradeoffs and benchmark evidence
  in review and preserve lasting contracts near the implementation.

### Document the public flake interface

In the product README, identify its scope and supported systems, show a
minimal consumer example and list the public outputs and customization
points. Test the example at the revision under review. Clearly label proposed
APIs. Link deeper design and operational material from the overview.

## Shared engineering practices

Use these practices across Phenix. The linked skills are reference material
at reviewed revisions. Read the relevant sections directly when your editor
has no skill support. The local workflow governs where decisions live, who
can publish changes and which checks establish readiness.

| When | Practice | Expected result |
| --- | --- | --- |
| A term changes meaning or crosses a repository boundary | [Domain modeling][model] | Check the definition against one concrete example and one counterexample. Update the shared vocabulary below or the owning product's glossary. |
| A design decision affects several products or is expensive to undo | [Grill with docs][grill] combines [grilling][questions] and [domain modeling][model] | Inspect existing behavior first. Ask only unresolved questions, give a recommendation and explain the tradeoff. Keep the discussion in the PR. |
| A bug is hard to reproduce or a performance claim is disputed | [Diagnosing bugs][diagnose] | Reproduce it, isolate the cause and show the same scenario after the change. |
| A feature changes observable behavior | [Test-driven development][tdd] | Exercise a public interface through one failing example, make it pass and refactor. Use a consumer test for shared contracts. |
| A PR is ready for review | [Code review][review] and [PR evidence][pr] | Review the diff against the requested behavior and repository conventions separately. Include relevant before and after evidence and rollback risk. |
| Review feedback challenges a decision | [Receiving code review][feedback] | Verify the claim against the implementation. Explain the decision and cite the test or example that settled it. |
| A fix or promotion is declared ready | [Verification before completion][verify] | Identify the tested revision, run the relevant checks and distinguish passed, failed, skipped and untested behavior. |
| Work is consolidated | [Triage][triage] and [architecture review][architecture] | Reconcile overlapping work. Inspect frequently changed areas for duplicated policy or awkward interfaces. Prioritize one concrete improvement when warranted. |

For a typo, a focused diff review is enough. For a shared edge handle,
verify that both Canvas and Shell consume the same Qt component and that
each retains its own activation behavior. A screenshot alone cannot establish
that the implementation is shared.

### Shared vocabulary

Keep cross-product terminology here. Use a product's own `GLOSSARY.md` for
specialized terms when needed. Link to the authoritative definition instead
of copying it. Keep proposals in PR discussions until accepted.

| Term | Meaning in Phenix |
| --- | --- |
| Provider / consumer | A repository supplying a dependency / a repository using it. In AI, qualify a model provider explicitly when both meanings are possible. |
| Framework / composition | The mechanisms a product exposes / the selected plugins and connections that give an instance behavior. Basic and Advanced are AI compositions. |
| Shell / development shell | The graphical Quickshell interface / a Nix environment for development. Check the migration notes for today's source locations. |
| Worker / builder | A GitHub Actions job contributing capacity / a Nix build endpoint running there. Nix schedules builds. |
| Candidate / checkpoint | A tagged, verified integration snapshot under consideration / a published, verified root revision and its complete locked dependency graph. |

### Keeping guidance current

`CONTRIBUTING.md` defines ownership, shared language, review expectations
and promotion policy for everyone. `AGENTS.md` gives agents brief triggers,
local commands and repository-specific constraints. Keep long rationale and
the WIP queue out of agent instructions.

- [ ] **Rollout** — Add a short link to this guide in
  each active product's agent instructions and PR template. Test discovery
  from a standalone clone without a harness. Review upstream revisions
  together when updating the references. Use [writing for agents][writing]
  to keep the instructions focused.

[model]: https://github.com/mattpocock/skills/blob/61703f8f71d668e40369940cc95e0d758d02e67b/skills/engineering/domain-modeling/SKILL.md
[grill]: https://github.com/mattpocock/skills/blob/61703f8f71d668e40369940cc95e0d758d02e67b/skills/engineering/grill-with-docs/SKILL.md
[questions]: https://github.com/mattpocock/skills/blob/61703f8f71d668e40369940cc95e0d758d02e67b/skills/productivity/grilling/SKILL.md
[diagnose]: https://github.com/mattpocock/skills/blob/61703f8f71d668e40369940cc95e0d758d02e67b/skills/engineering/diagnosing-bugs/SKILL.md
[tdd]: https://github.com/mattpocock/skills/blob/61703f8f71d668e40369940cc95e0d758d02e67b/skills/engineering/tdd/SKILL.md
[review]: https://github.com/mattpocock/skills/blob/61703f8f71d668e40369940cc95e0d758d02e67b/skills/engineering/code-review/SKILL.md
[pr]: https://github.com/mattpocock/skills/blob/61703f8f71d668e40369940cc95e0d758d02e67b/skills/engineering/pr/SKILL.md
[triage]: https://github.com/mattpocock/skills/blob/61703f8f71d668e40369940cc95e0d758d02e67b/skills/engineering/triage/SKILL.md
[architecture]: https://github.com/mattpocock/skills/blob/61703f8f71d668e40369940cc95e0d758d02e67b/skills/engineering/improve-codebase-architecture/SKILL.md
[writing]: https://github.com/mattpocock/skills/blob/61703f8f71d668e40369940cc95e0d758d02e67b/skills/productivity/writing-for-agents/SKILL.md
[feedback]: https://github.com/obra/superpowers/blob/522986dabe61efd8bee711a6ffe30df679cf6195/skills/receiving-code-review/SKILL.md
[verify]: https://github.com/obra/superpowers/blob/522986dabe61efd8bee711a6ffe30df679cf6195/skills/verification-before-completion/SKILL.md

## Work in parallel

| Branch | Scope and inputs | Verification |
| --- | --- | --- |
| `feat/<topic>`, `fix/<topic>`, `experiment/<topic>` | One outcome from verified `dev`. Inherit its lock. Override only participating providers at exact reviewed revisions. | Fast checks on pushes, including affected tests and changed interfaces. |
| `dev` | Integrated work. Pin verified provider commits reachable from their own `dev`. | Full checks on the proposed combined tree before merge. Recheck if the base changes. |
| `main` | Published state. Every Phenix input must be reachable from its provider's `main`. | Full release checks on the final tree and lock, including affected consumers. |

Use a separate worktree for each concurrent change. Use the same topic slug
across related repositories. Never create matching branches in unrelated
repositories. Keep standalone builds working. Do not depend on the root
from a product it aggregates.

1. Check the owning repository's guidance, open PRs and existing branches.
   Reuse a PR for the same outcome. Give each worktree one writer.
2. Open a draft targeting `dev`. Link related provider and consumer PRs.
   Prefer independent topics. If a stack is essential, identify the parent
   and rebase the child onto the landed squash before changing its base.
3. Put design alternatives, experiments, screenshots and review questions
   in the PR. Update its description as decisions settle. Keep enduring
   contracts, operating instructions and consequential tradeoffs near the
   implementation. Link the discussion for evidence.
4. Before review, fold fixups and reversals into coherent commits on the
   author's private topic. Keep independently useful steps. Coordinate any
   rewrite of reviewed work. Never rewrite shared history. Rerun checks
   after the final edit. Keep a meaningful squash title and rationale.
5. Land providers first. Replace temporary inputs with actual landed
   revisions and regenerate locks with Nix. Verify the combined result,
   then squash each topic into `dev`. If a required check fails, hold
   promotion. A skipped check needs an explicit reason.
6. Close superseded PRs only after linking their replacement and accounting
   for unique work. Delete a topic only once consumers and open PRs have
   moved off it.

### AI-authored pull requests

Use the same review standard for every author. Before starting, claim the
scope in the existing discussion. Avoid parallel agents editing the same
branch. Report what actually ran, what failed and what remains unverified.
Do not start a new PR for a CI retry or merge without delegated authority.

A useful PR description answers four questions.

- What changes for the user, and what is deliberately out of scope?
- Which repositories, PRs and exact input revisions does this depend on?
- What was tested on this revision, and what still needs human review?
- Which decision or tradeoff matters later, and how can we roll back?

## Reconcile documentation

After integration and **before tagging the candidate**, a reviewer inspects
the diff from the previous checkpoint and affected consumers. This is a
judgment step in release preparation. Record it in the release PR, without
a separate CI job or tag.

Read README examples, flake outputs, contracts, diagrams, glossaries,
decisions and agent guidance. Compare actual locked and standalone behavior.
Run changed examples. Classify each claim by meaning, even within a paragraph.

| Claim | Authority | Resolve a mismatch |
| --- | --- | --- |
| IS · description | Implementation and evidence at this revision | Correct inaccurate instructions, examples and diagrams. |
| OUGHT · accepted contract | Agreed requirement | Repair the implementation or get an explicit design decision before revising the contract. |
| FUTURE · proposal | Current product direction | Keep, revise or retire the proposal. Identify the issue tracking it. |

For example, a diagram showing a retired provider needs an edit. A gate
that silently accepts a forbidden provider needs a regression test and fix.
A proposed portable Qt library must remain distinguishable from its current
source location.

Record each material finding with the claim, classification, evidence,
decision and linked fix or open issue. Hold promotion for unmet requirements
unless the maintainer explicitly revises scope. Recheck affected behavior
and documentation after fixes and after final provider repins.

## Cut a checkpoint

Review the integrated set weekly or after two or three related features,
whichever comes first. A review can end with a decision to defer release.
Keep unfinished topics separate. Freeze promotions in participating repos
during the cut. Feature work can continue.

1. Complete [documentation reconciliation](#reconcile-documentation).
   Record the verified root `dev` SHA and lock, and tag that commit with
   an immutable candidate name such as `checkpoint/2026-12-18-rc.1`.
   Use a new candidate number for any content change.
2. In provider order, prepare a short-lived `release/<id>` from each
   current `main`. Apply the selected candidate tree. Verify newer main
   fixes are included. Change only promotion-related inputs to landed
   provider main SHAs. Review the diff against the candidate explicitly.
3. Revisit changed claims against final pins. Run full checks on each final release tree. Squash the release PR into
   `main` and verify the resulting tree matches the tested tree. Record
   the mapping from candidate to landed SHA in the release PR.
4. Reconcile `main` into `dev` by a regular synchronization merge before
   reopening integration. Restore the verified dev inputs and test the
   result. This maintains shared ancestry across repeated squash releases.
   Never force-reset a shared branch or squash this synchronization.
5. Publish the root last. Verify every Phenix dependency resolves to one
   revision across flake locks, Cargo sources and CMake fetches. Reject
   topic refs and unaccounted source copies. Exercise user-facing outputs
   and affected host or VM scenarios. Tag the actual root main commit as
   `checkpoint/2026-12-18` or the appropriate unique release ID.

The root lock is the published manifest. A failed cut leaves the previous
root checkpoint available. Resume from the last verified provider or revert
through a reviewed change. Do not move published tags.

## Pause and resume

Use one root tracking issue for the current queue. Record the checkpoint,
PR links, unsubmitted work, blockers, responsible person and next action.
Use the dispositions **keep**, **extract**, **superseded** and **defer**.
Keep changing counts and CI logs out of this guide.

During a pause, hold promotions and new feature starts. Preserve branch tips,
unpublished patches and local worktrees. Let useful verification finish.
Compare content before closing or deleting anything. A squash can leave
an already integrated branch outside main's ancestry.

To bootstrap, inspect any existing dev branch, preserve its tip, reconcile
it with main, repair the dependency graph and run full checks. Establish the
first verified root lock before resuming parallel promotion. Apply these
rules prospectively. Retain the published history.
