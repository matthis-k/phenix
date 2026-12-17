# Phenix

Phenix is a Nix flake workspace composed from independent provider and consumer repositories.

The root repository is aggregation-only. It pins child flakes, re-exports packages, apps, modules, and host configurations, and provides the workspace development shell.

## Agent architecture

Phenix uses the AI runtime and Neovim integration:

- `phenix-ai` owns AI runtime and provider contracts.
- `phenix-ai.nvim` supplies the Neovim client and runtime compositions.
- `phenix-nvim` packages the editor with a compatible pinned client/runtime pair.
- `phenix-hosts` installs the editor for concrete systems.

Retired standalone runtime and harness repositories are no longer root inputs.

## Local workspace

The root owns the desired Phenix repository set through its lock graph and `.stitch-workspace.json` policy. Local clones live under the gitignored `repos/` directory.

```sh
# Clone missing repositories and fast-forward clean existing clones.
nix run .#init-workspace

# Preview or apply removal of obsolete wrapper-managed clones.
nix run .#clean-workspace
nix run .#clean-workspace -- --apply

# Run arbitrary Nix commands against the root with local flake overrides.
nix run .#nixdev -- flake check
nix run .#nixdev -- develop
nix run .#nixdev -- build .#nvim-nix
```

`nixdev` changes to the Phenix root, injects `--override-input` for every local Phenix flake, and then forwards the remaining arguments directly to Nix. The convenience apps `dev` and `check-local` remain aliases for `nixdev -- develop` and `nixdev -- flake check`.

The local commands use `git+file:` input overrides and do not modify the production lock file. Dirty tracked changes are evaluated immediately. New files only need `git add`; they do not need to be committed.

## Maintenance

Repository checks are defined locally in `maintenance.nix` and executed through standalone devenv:

```sh
devenv test
devenv tasks run maintenance:check
devenv tasks run maintenance:fix
```

## Workspace coordination

Cross-repository selection and ordering are provided by Stitch. Stitch does not define repository-specific checks; it invokes the command supplied by the caller:

```sh
stitch exec --changed --closure downstream --order providers-first -- devenv test
```

## Live installer

Build the keyless image with `nix build --accept-flake-config .#live-iso` or publish a verified portable image with `nix run --accept-flake-config .#build-live-iso -- --keyless --output phenix-keyless.iso`. For a private, locally built image, use `--keyed --output phenix-keyed.iso` instead; the private age identity is never put into the Nix store. Keep the encrypted ISO private.

The installer checks the mounted SquashFS before showing the partitioning wizard. `phenix-verify-media` repeats this check; `phenix-installer --skip-media-check -d` explicitly skips it for diagnosis only. A matching raw ISO checksum does not guarantee successful decompression on the booted hardware.

The workspace, live system and installed system share the NixOS, nix-community, Hyprland, NixOS CUDA and Flox signed binary caches. The actual installer passes the additional caches explicitly to `nixos-install`, with fallback, one build job and two or four cores based on available RAM. On low-memory encrypted Btrfs targets with sufficient free disk space, it creates and removes a temporary 16 GiB swapfile. No unencrypted target swap is created. Cache misses can still require local builds.

If Calamares fails after generating the target flake, preserve the partitions and generated configuration. Verify the target root and EFI are still mounted, then use `sudo phenix-install-target --encrypted-root --root <mounted-root> --flake path:<mounted-root>/etc/nixos#matthisk-elitebook-phenix --no-root-passwd --option build-dir /nix/var/nix/builds` (omit `--encrypted-root` if the target is unencrypted). A manually resumed install bypasses later Calamares jobs; verify the user password and UEFI entry before rebooting.
