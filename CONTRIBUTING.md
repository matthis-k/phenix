# Contributing to Phenix

This guide applies to humans and agents. It covers branches, ownership, reports
and review.

## Branches and releases

- `main` is the only long-lived branch. It changes through pull requests that
  pass `gate`: the source checks and the flake checks the change affects. A pull
  request need not run again because `main` moved.
- Every merge runs the same checks on `main`, plus benchmarks and other slow
  workflows. If that run fails, fix or revert before merging anything else.
- Squash a topic. Use a merge commit when another open pull request builds on
  the branch or when it brings in history.
- Draft pull requests run nothing. Several slow workflows also start by hand.
- A release is the commit that `phenix-hosts` locks. Lock only commits whose run
  on `main` passed.

[`ci/checks.py`](ci/checks.py) explains how the affected checks are found.

## Find the owner

| Folder | Owns |
| --- | --- |
| `agent/` | Flow-based AI runtime and the `phenix-agent` launcher. The empty composition does nothing. Plugins join a composition through declared extension points without editing it. |
| `canvas/` | Spatial document framework and its plugins, for desktop and Android. |
| `desktop/` | Shell, desktop session, greeter, lock screen and freedesktop integration. |
| `editor/` | Neovim distribution and configuration. |
| `editor-chat/` | Neovim client for the agent. |
| `qt/` | Qt Quick Controls style and shared QML components. Usable without Quickshell. |
| `plugin-lib/` | Rust plugin registration and loading shared by the agent and the canvas. |
| `ci/` | Which checks a CI run builds, and the advisory code quality report. |
| `nix/` | Which folder uses which inputs, and the outputs of the root flake. |

Host settings, secrets and installers live in
[phenix-hosts](https://github.com/matthis-k/phenix-hosts).

A folder reaches another one only through an input that
[`nix/programs.nix`](nix/programs.nix) gives it. Change a shared folder and its
users in one pull request.

## From report to acceptance

### Where to respond

| What you have | Where it belongs |
| --- | --- |
| A question or an early idea | Answer in the conversation. Ask for clarification only when the answer changes the work. |
| A bug report | Use an issue and name the folder. Record what happened and what should have happened. The reporter can leave the cause unknown. |
| A feature request | Use an issue. Describe who needs what, give an example and state how to recognize success. An implementation proposal is optional. |
| A reviewable fix, feature or documentation change | Open a PR against `main`. Link any issue that defines the outcome. A self-contained correction can go straight to review. |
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
| New problem or request | File it here and name the folder. Separate observations from suspected causes. |

Age alone says nothing about acceptance. Before retiring a stale issue or PR,
compare the current behavior, original discussion, tests and unmerged changes.
Link any replacement and carry forward unmet requirements and unique evidence.
If the outcome is still uncertain, leave it open and identify the missing check.

For example, search for both the shared control and its host-specific behavior.

```sh
repo=matthis-k/phenix # phenix-de, phenix-ai and the others hold older threads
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
- Use `Refs owner/repo#123` for partial or cross-repository work. Reserve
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

## Try the change first

When a change can be seen or used, try it in the running program before you
rely on tests or CI. Do what the reporter would do, with the same clicks and
keys, and look at the result. People and agents follow the same rule and only
use the program differently.

| Folder | A person | An agent |
| --- | --- | --- |
| `agent/` | `nix run .#phenix-agent` | `phenix-agent` |
| `editor/`, `editor-chat/` | `nix run .#nvim` | `phenix-nvim` |
| `desktop/`, `qt/` | `nix run .#phenix-shell` | `phenix-shell` |
| `canvas/` | `nix run .#phenix-canvas` | `phenix-canvas` |

The agent column names MCP servers in [`.mcp.json`](.mcp.json). Each starts an
isolated copy of the program. Run your version of it, not an older build.

- For a defect, reproduce it first and repeat the same steps after the fix.
- Then keep what you found as a test. Trying it does not replace the checks.
- Say in the PR what you tried and attach a picture for a visible change. If
  the server cannot reach something, such as real hardware or Hyprland, say so.

## Shared engineering practices

Use the [code quality guide](docs/code-quality.md) for Rust and Qt QML design
and review. Trace one likely follow-up edit. Keep the decision in its owner
and review any extra places that would have to change. Automated reports are
advisory. Existing required checks keep their own acceptance criteria.

The owning folder defines its constraints and checks. Include regression
tests for defects, measurements for performance claims and visual evidence
for visible UI changes. Explain any missing verification. Resolve blocking
findings without weakening checks. Consult these references as needed.

| When | Practice | Expected result |
| --- | --- | --- |
| A term changes meaning or crosses a folder boundary | [Domain modeling][model] | Check the definition against one concrete example and one counterexample. Update the shared vocabulary below or the owning product's glossary. |
| A design decision affects several products or is expensive to undo | [Grill with docs][grill] combines [grilling][questions] and [domain modeling][model] | Inspect existing behavior first. Ask only unresolved questions, give a recommendation and explain the tradeoff. Record the decision on the issue and review the implementation in the PR. |
| A bug is hard to reproduce or a performance claim is disputed | [Diagnosing bugs][diagnose] | Reproduce it, isolate the cause and show the same scenario after the change. |
| A feature changes observable behavior | [Test-driven development][tdd] | Exercise a public interface through one failing example, make it pass and refactor. Use a consumer test for shared contracts. |
| A PR is ready for review | [Code review][review] and [PR evidence][pr] | Review the diff against the requested behavior and repository conventions separately. Include relevant before and after evidence and rollback risk. |
| Review feedback challenges a decision | [Receiving code review][feedback] | Verify the claim against the implementation. Explain the decision and cite the test or example that settled it. |
| A fix or release is declared ready | [Verification before completion][verify] | Identify the tested revision, run the relevant checks and distinguish passed, failed, skipped and untested behavior. |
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
| Provider / consumer | A folder supplying a dependency / a folder using it. In AI, qualify a model provider explicitly when both meanings are possible. |
| Framework / composition | The mechanisms a product exposes / the selected plugins and connections that give an instance behavior. Basic and Advanced are AI compositions. |
| Shell / development shell | The graphical Quickshell interface / a Nix environment for development. Check the migration notes for today's source locations. |
| Worker / builder | A GitHub Actions job contributing capacity / a Nix build endpoint running there. Nix schedules builds. |

### Keeping guidance current

This guide defines ownership, branches, shared language and review
expectations. A folder's `AGENTS.md` gives local commands and constraints and
links here instead of repeating them. Keep long rationale
and the work queue out of agent instructions. See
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

Use a separate worktree for each concurrent change and give each one writer.
Close a superseded PR only after linking its replacement and accounting for its
unique work.

### AI-authored pull requests

Use the same review standard for every author. Stay within the user's
permission to publish and merge only with delegated authority; passing CI
alone grants none. Report new findings, decisions and blockers. When handing
off, link the issue and PR, name the tested revision and say what passed,
failed or remains unverified.

A useful PR description answers four questions.

- What changes for the user, and what is deliberately out of scope?
- Which folders and open PRs does this depend on?
- What was tested on this revision, and what still needs human review?
- Which decision or tradeoff matters later, and how can we roll back?

## Reconcile documentation

Before a release, a reviewer inspects the diff from the previous one
and affected consumers. Read README examples, flake outputs, contracts,
diagrams, glossaries, decisions and agent guidance. Compare actual locked and
standalone behavior. Run changed examples. Classify each claim by meaning.

| Claim | Authority | Resolve a mismatch |
| --- | --- | --- |
| IS · description | Implementation and evidence at this revision | Correct inaccurate instructions, examples and diagrams. |
| OUGHT · accepted contract | Agreed requirement | Repair the implementation or get an explicit design decision before revising the contract. |
| FUTURE · proposal | Current product direction | Keep, revise or retire the proposal. Identify the issue tracking it. |

For example, a diagram showing a retired provider needs an edit. A gate that
silently accepts a forbidden provider needs a regression test and fix.

Record each material finding with the claim, classification, evidence,
decision and linked fix or open issue. Hold the release for unmet requirements
unless the maintainer explicitly revises scope.

## Pause and resume

Open issues and pull requests are the queue. Before a pause, open one issue
that records the last good commit on `main`, PR links, unsubmitted work,
blockers and next action. Close it when work resumes. Use the dispositions
**keep**, **extract**, **superseded** and **defer**. During a pause, hold
releases and new feature starts, and preserve branch tips and local
worktrees. Compare content before closing or deleting anything.
