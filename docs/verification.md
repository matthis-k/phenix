# Verification

Each repository's full gate is its maintenance command:

```sh
nix run .#phenix-maintenance -- all
```

For a change that crosses repositories, run each affected repository's gate
in provider order, using the root lock graph to find consumers. CI is
read-only; apply formatting with the repository's `fix` command before review.
