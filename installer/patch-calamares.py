"""Patch the pinned NixOS Calamares extension, failing on upstream drift."""
import pathlib
import sys

source = sys.argv[1]
settings = pathlib.Path("config/settings.conf")
partition = pathlib.Path("config/modules/partition.conf")
job = pathlib.Path("modules/nixos/main.py")


def replace_once(text, old, new):
    if text.count(old) != 1:
        raise RuntimeError(f"Expected one occurrence of {old!r}")
    return text.replace(old, new, 1)


settings.write_text(
    replace_once(
        replace_once(settings.read_text(), "  - packagechooser\n", ""),
        "prompt-install: false",
        "prompt-install: true",
    )
)
partition.write_text(
    partition.read_text() + "\ninitialPartitioningChoice: manual\n"
)

text = job.read_text()
# Use UEFI GRUB like phenix-hosts; the separate, unencrypted ESP means
# GRUB never has to unlock the LUKS2 root itself.
text = replace_once(
    text,
    '  # Use the systemd-boot EFI boot loader.\n'
    '  boot.loader.systemd-boot.enable = true;\n',
    '  # Use the Phenix UEFI GRUB policy.\n'
    '  boot.loader.grub = {\n'
    '    enable = true;\n'
    '    efiSupport = true;\n'
    '    device = "nodev";\n'
    '    useOSProber = true;\n'
    '    default = "saved";\n'
    '  };\n',
)
text = replace_once(
    text,
    '    gs = libcalamares.globalstorage\n',
    '    gs = libcalamares.globalstorage\n'
    '    gs.insert("packagechooser_packagechooser", "phenix")\n',
)
flake = """{
  description = "Installed Phenix system";
  inputs.phenix.url = "path:./phenix-source";
  inputs.nixpkgs.follows = "phenix/nixpkgs";
  outputs = { self, phenix, nixpkgs }: {
    nixosConfigurations.phenix = nixpkgs.lib.nixosSystem {
      system = "x86_64-linux";
      modules = [
        ./configuration.nix
        phenix.nixosModules.installerDesktop
        { phenix.installer.user = @USERNAME@; }
      ];
    };
  };
}
"""
anchor = '    # build nixos-install command\n'
addition = (
    '    # Install the exact Phenix source used to construct the live medium.\n'
    '    target = os.path.join(root_mount_point, "etc/nixos")\n'
    '    subprocess.check_call(["pkexec", "cp", "-r", "--no-preserve=mode,ownership", '
    + repr(source) + ', os.path.join(target, "phenix-source")])\n'
    '    libcalamares.utils.host_env_process_output(["cp", "/dev/stdin", '
    'os.path.join(target, "flake.nix")], None, ' + repr(flake) + '.replace("@USERNAME@", __import__("json").dumps(gs.value("username"))))\n'
    # nixos-install first resolves flake metadata to a URL containing its NAR
    # hash, then builds that URL. Creating flake.lock during metadata changes
    # the source tree between those operations. Lock it before resolving it.
    '    subprocess.check_call(["pkexec"] + generateProxyStrings() + [\n'
    '        "nix", "--extra-experimental-features", "nix-command flakes",\n'
    '        "flake", "lock", "path:" + target,\n'
    '    ])\n'
    '\n'
)
text = replace_once(text, anchor, addition + anchor)
text = replace_once(
    text,
    '            "--no-root-passwd",\n',
    '            "--no-root-passwd",\n'
    '            "--flake",\n'
    '            "path:" + target + "#phenix",\n'
    '            "--no-update-lock-file",\n'
    '            "--no-write-lock-file",\n',
)
compile(text, str(job), "exec")
job.write_text(text)
