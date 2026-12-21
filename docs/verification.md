# Verification

For one repository:

```sh
devenv test
```

For affected repositories, run each repository's local checks in provider-first
order according to the root lock graph. The root maintenance gate is:

```sh
nix run .#phenix-maintenance -- all
```

CI is read-only. Mutating formatting and safe cleanup run through `devenv tasks run maintenance:fix` before review, never inside the final CI gate.
