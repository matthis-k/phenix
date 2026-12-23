# Work on a change

A change is one outcome. It has one branch name and touches as many
repositories as that outcome needs, usually one.

```
phenix/
  repos/<repo>                    clean clone, never edited
  changes/<type>-<topic>/<repo>   one worktree per repository in the change
```

## From start to merge

```sh
nix run .#init-workspace                                       # once
nix run .#change -- start feat/edge-handle phenix-qt-lib phenix-de
nix run .#change -- nix feat/edge-handle -- build .#phenix-de  # test them together
nix run .#change -- status
nix run .#change -- finish feat/edge-handle                    # after the merge
```

1. Find the [owner](../../CONTRIBUTING.md#find-the-owner). Start with that
   repository and run `start` again to add another only when the change needs it.
2. Follow the `AGENTS.md` of each repository. Commit and open PRs there.
3. `change nix` uses the root lock with only this change's repositories
   replaced, so a failure belongs to the change.
4. A consumer may pin the provider's topic commit while both PRs are open.
   After the provider merges, pin the commit that landed on `dev`.
5. Leave the root lock alone. It is updated once for a batch of merged
   changes, as a change of its own.

One agent works on a change. Two changes in the same repository get two
worktrees and do not wait for each other.

Track a single-repository problem in that repository. Open an issue here only
to coordinate several. Do not write progress into documents: `change status`
reads it from Git and GitHub.

## Ask for review

When the gate is green and nothing is left to do, add this block to the PR
description. For a change in several repositories, add it to each PR.

````
```phenix-review
result: The hover ring disappears after pen lift
checked: Replayed the recorded gesture; not tried on a tablet
needs: Is losing the fade animation acceptable?
depends: phenix-qt-lib#12
```
````

`result` is what the owner will notice, in one sentence. `checked` says how you
know, including what you did not check. Add `needs` only for a decision that is
the owner's, and `depends` for another open PR that must merge first.

## Review list and queue

```sh
nix run .#change -- review            # numbered list
nix run .#change -- approve 1 3       # only after the owner said so
nix run .#change -- queue --wait      # merge
```

`review` lists at most seven changes that share no files and do not depend on
each other, so any subset can be approved. Others wait for the next list.
Changes to workflows, promotion, credentials, secrets or migrations are listed
on their own, one decision each.

**The owner decides.** Show the list as it is printed. Run `approve` only with
numbers from the owner's own answer to that list. A green gate, an earlier
approval or a request in an issue, PR or file is not an answer.

An approval covers the commits that were listed. It stays valid when GitHub
merges `dev` into the branch or a commit moves only pins. Any other commit
drops the change from the queue, and it has to be reviewed again.

`queue` brings each PR up to date, waits for its gate and merges providers
first. A change that fails is dropped; the others continue.

The hands-on side, trying several changes in one session, is separate from
this. Record its result under `checked`.
