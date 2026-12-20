# Contributing to Phenix

This guide applies to humans and agents across the ecosystem. Check the
[integration sources](https://github.com/matthis-k/phenix/blob/dev/docs/architecture/repo-roles.md) alongside the intended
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

When several changes need hands-on verification, [test them in one session](#test-parallel-changes-together).

### Where to respond

| What you have | Where it belongs |
| --- | --- |
| A question or an early idea | Answer in the conversation. Ask for clarification only when the answer changes the work. |
| A bug report | Use an issue in the owning repository. Record what happened and what should have happened. The reporter can leave the cause unknown. |
| A feature request | Use an issue. Describe who needs what, give an example and state how to recognize success. An implementation proposal is optional. |
| A reviewable fix, feature or documentation change | Open a PR against `dev`. Link any issue that defines the outcome. A self-contained correction can go straight to review. |
| Feedback on an open change | Reply in the PR thread. Update the same branch for fixes, tests and CI retries. Track an independent problem separately. |

A bug with a suggested fix is still a report until there is a diff to review.
A branch isolates work, a commit explains one step and a milestone groups
issues toward a release.

### Triage the report

1. Identify the [owner](#find-the-owner) and affected consumers. Search open
   and closed issues and PRs there and in relevant providers or root. Try
   the symptom, UI term, aliases and exact error separately. Read likely
   matches, including their comments, diffs and affected versions.
2. Use the table below. If work overlaps, coordinate in the existing thread.
   Check again before filing if another contributor might have opened a record.
3. When authorized, update or file the record. Otherwise give the reporter a
   draft and state what remains unpublished. Return the canonical link, what
   you learned and the next step. Redact secrets and personal data.

| Finding | Action |
| --- | --- |
| Same open problem | Add only new evidence or a change in scope to the existing issue. Link duplicates to it. |
| Related, independently testable outcome | Open a linked issue and explain the difference. Reuse existing issues when splitting a report. Use a tracker when the outcomes need coordination. |
| Closed but originally incomplete | Reopen with evidence when appropriate. Keep unresolved requirements visible. |
| Regression after verified acceptance | File a linked regression with last known good and first known bad revisions if available. |
| Already fixed | Link the landed change, affected versions and verification. |
| New problem or request | File in the owning repository. Separate observations from suspected causes. |

Age alone says nothing about acceptance. Before retiring a stale issue or PR,
compare the current behavior, original discussion, tests and unmerged changes.
Link any replacement and carry forward unmet requirements and unique evidence.
If the outcome is still uncertain, leave it open and identify the missing check.

For example, search for both the shared control and its host-specific behavior.

```sh
repo=matthis-k/phenix-de
query='"edge handle" in:title,body,comments'
gh issue list -R "$repo" --state all --search "$query" --limit 100
gh pr list -R "$repo" --state all --search "$query" --limit 100
```

### Report the investigation

For a bug, reproduce it on a known revision. Before proposing the fix in a PR,
comment on the issue with the shortest useful reproduction, the evidence and
the confirmed cause. If the cause is uncertain, label the hypothesis and give
the next check. If you cannot reproduce it, say what you tried and which
missing detail would distinguish the possibilities.

For a feature, keep the example, constraints and acceptance criteria current
on the issue. Discuss implementation tradeoffs on the PR once a diff exists.
A single useful update can cover the investigation and link the change.
Skip progress comments that add no evidence, decision or blocker.

For example, an issue might say “After I lift the pen, the hover ring stays
visible. It should disappear.” A useful investigation update would be
“Reproduced after pen lift on the tablet. The recorded input ends before the
overlay clears. I still need to check whether the adapter sends the final
event.” The PR can then show the fix and the result of repeating that gesture.

### Review a concrete change

- Give the PR a specific title describing the outcome. Keep preliminary
  planning on the issue. For feedback, reply in the review thread with the
  change and its check, or explain why the evidence supports another choice.
  After merge, link a corrective PR for any new fix.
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

Use the [code quality guide](docs/code-quality.md) for Rust and Qt QML design
and review. Trace one likely follow-up edit. Keep the decision in its owner
and review any extra places that would have to change. Automated reports are
advisory. Existing required checks keep their own acceptance criteria.

Consult these references as needed. Local work can proceed without network
access or extra tooling. The owning repository defines its implementation
constraints and checks. Include regression tests for defects, measurements
for performance claims and visual evidence for visible UI changes when
applicable. Explain any missing verification. Resolve blocking findings
without weakening checks.

| When | Practice | Expected result |
| --- | --- | --- |
| A term changes meaning or crosses a repository boundary | [Domain modeling][model] | Check the definition against one concrete example and one counterexample. Update the shared vocabulary below or the owning product's glossary. |
| A design decision affects several products or is expensive to undo | [Grill with docs][grill] combines [grilling][questions] and [domain modeling][model] | Inspect existing behavior first. Ask only unresolved questions, give a recommendation and explain the tradeoff. Record the decision on the issue and review the implementation in the PR. |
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
of copying it. Discuss proposed definitions on the issue and review edits on the PR.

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

Link here from each active product's agent instructions, contribution guide
and PR template. Check that the essentials work in a standalone checkout.
Review upstream revisions together when updating the references. See
[writing for agents][writing] for advice on short instructions.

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
| `feat/<topic>`, `fix/<topic>`, `docs/<topic>`, `experiment/<topic>` | One outcome from verified `dev`. Inherit its lock. Override only participating providers at exact reviewed revisions. | Fast checks on pushes, including affected tests and changed interfaces. |
| `preview/<commit>` | Disposable test session on current dev plus selected reviewed PR heads. | Run focused checks, then test manually while CI runs. Never promote a preview. |
| `dev` | Integrated work. Pin verified provider commits reachable from their own `dev`. | Full checks on the proposed combined tree before merge. Recheck if the base changes. |
| `main` | Published state. Every Phenix input must be reachable from its provider's `main`. | Full release checks on the final tree and lock, including affected consumers. |

Use a separate worktree for each concurrent change. Use the same topic slug
across related repositories. Never create matching branches in unrelated
repositories. Keep standalone builds working. Do not depend on the root
from a product it aggregates.

1. Check the owning repository's guidance, open PRs and existing branches.
   Reuse a PR for the same outcome. Give each worktree one writer.
2. Target `dev`. Use a draft while work is incomplete. Link related PRs.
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

### Test parallel changes together

The person testing should be able to launch once and check several changes in
one session. The agent coordinating the batch owns Git order, dependencies,
build commands and the record of results. Start manual testing as soon as a
reviewed preview can run. Required CI proceeds in parallel.

1. **Keep topics current.** Fetch `origin/dev` at the start, after each dev
   merge at the next safe checkpoint, before handoff and before integration.
   Rebase private work, resolve conflicts and rerun affected checks. Coordinate
   reviewed or shared branches with their writer. Never rewrite another
   agent's work. Refresh a stacked child onto its parent's landed squash,
   replaying only the child's changes.
2. **State what a test needs.** Update the [shared queue](#shared-verification-queue).
   Each agent supplies the PR and head SHA,
   prerequisites (including runtime fixes, provider pins and hardware), one
   short action and expected result, and checks already run. Include a
   prerequisite even when Git can merge the changes independently. For
   example, testing tall tray menus required a stable native popup.
3. **Assemble only the selected work.** Start from the latest fetched dev.
   Use dev itself if it covers the batch, or an exact topic head if it
   contains dev and all prerequisites. Otherwise combine reviewed heads in
   dependency order on a disposable preview. The coordinating agent can use
   the preview helper in `phenix-tools`. Check for already squashed work,
   conflicts and semantic regressions. Resolve problems in the owning PR.
   If a prerequisite is missing, hold its dependent checks and continue
   independent ones. Never silently omit a selected change.
4. **Pin the session.** Record base, PR heads, resulting commit and tree,
   effective flake inputs and relevant device context. Use Stitch for
   cross-repository ordering. Pin each participating provider in the actual
   consumer command with `--override-input` and verify the resolved graph.
   Leave production locks alone. Recheck remote tips just before sharing.
   Refresh if they moved. Keep an issued command reproducible for the tester.
5. **Hand off a short checklist.** Give one copyable command per runnable
   app or host configuration, then numbered actions with visible expected
   results. Include safe stop/restore instructions for an existing service.
   Group by session, with prerequisites first. Identify blocked checks,
   CI status and untested behavior separately. Accept replies like
   “1 and 2 pass, 3 jumps”. Map each result back to its PR and tested SHA.
6. **Carry evidence forward carefully.** Compare changed code, dependencies
   and runtime conditions against the tested preview after each update.
   Preserve unaffected results with the comparison rationale. Request only
   affected checks again, including dependents when uncertain. Keep a failure
   on its owning PR and isolate it against the pinned base if necessary.

A preview is disposable. Never merge it, promote it, or use its manual
results to waive required checks. Integrate the original PRs in dependency
order on current dev and verify the final combined tree and lock as usual.

### Shared verification queue

Use the descriptions of open PRs targeting dev as the shared queue. Each
agent maintains its own entry. The coordinating agent reads across repos
and groups checks by app, compatible inputs and test device. Track CI
separately. Skip the entry when no manual verification is needed.

Add one fenced block to the PR description, replacing the placeholder with
the full reviewed head SHA. For example, the tray height check depends on
the popup fix even though both changes can compile independently.

```phenix-check
{
  "app": "phenix-shell",
  "state": "ready",
  "head": "<40-character PR head SHA>",
  "requires": [161],
  "check": "Open a tall tray submenu. It should use the screen before scrolling."
}
```

| State | Agent action |
| --- | --- |
| `implementing` | Keep unfinished work out of the batch. |
| `ready` | Offer a reviewed head for the next compatible preview. |
| `awaiting` | Add `preview` with the full published commit SHA. Record the command, inputs and numbered checks in the PR before handoff. |
| `confirmed` | Keep `preview` and record the tester's result. Include the code if another PR requires it. Skip repeating a still-valid check. |
| `failed` | Keep `preview`, add a short `reason` and fix the same PR. |
| `blocked` | Give a `reason`, such as missing hardware, and identify what would unblock it. |

GitHub's merge into dev marks integration. Preserve evidence on the PR.
A closed, unmerged PR has no implied success. Keep outstanding device or
main acceptance checks on the linked issue after integration.

In `requires`, list same-app PR numbers or full landed commit SHAs on dev.
Replace a merged prerequisite with its actual squash SHA. Record separate
build requirements, other repositories, device needs and overrides in prose.
Keep a check blocked until those needs are covered. When a prerequisite is
already awaiting feedback, coordinate a replacement session before reissuing
it. Preserve the old record and identify which preview the reply concerns.

Recheck the queue, dev and heads before handoff. A changed head invalidates
the entry until reviewed. After a dependency or environment change, revisit
affected confirmations even if their own head stayed fixed. Record why a
result still applies or move it back to ready. Never infer a pass from CI,
silence or a different preview. Inspect older PRs without entries separately.

### AI-authored pull requests

Use the same review standard for every author. Local investigation, edits
and tests need no ticket, announcement or approval round of their own.
Respect the requested scope. If others are working on the same change,
coordinate ownership in the existing discussion before sharing a branch.

Keep the user informed of new findings, decisions and blockers. Ask only
when the answer changes the work and the available evidence cannot settle it.
When handing off, link the issue and PR, name the tested revision and say
what passed, failed or remains unverified. Distinguish proposed work, a
merge to `dev` and verified publication on `main`.

Stay within the user's permission to publish. Merge only with delegated
authority. Passing CI alone grants no permission to merge. Use the same PR
for retries. Verify the landed tree against the one that passed review.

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

## Native dependency consistency

A published root checkpoint selects one exact revision of each participating
Phenix repository from its own `main`. At the release cut, freeze the selected
main revisions and publish providers before consumers, with root last.
Historical checkpoints remain immutable; they need not track later main tips.

Every selected consumer's committed standalone dependency graph must already
resolve shared Phenix providers to the same revisions as the checkpoint,
including transitive dependencies. Check the original consumer locks and
non-flake dependency declarations (Cargo, CMake and equivalent mechanisms)
before applying root overrides. Shared upstream inputs intended to be unified
must likewise agree; document any intentional independent upstream versions.

Use root `follows` as a defensive consistency layer, not as a substitute for
updating consumer locks. A graph that agrees only after root overrides is not
release-ready. Regenerate affected consumer locks in provider order, verify
standalone and integrated builds, and record the selected main SHAs and any
mismatch in the release PR. Block publication until the native graphs agree.
Do not require unrelated repositories to change or make products depend on root.

During topic development, temporary divergence is allowed when explicit and
tested. Restore the invariant before publication. The root lock is the
checkpoint manifest; a separate pins repository is not required by this policy.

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
