"""Patch the pinned NixOS Calamares extension, failing on upstream drift."""
import pathlib
import re
import sys

source, username, hostname = sys.argv[1:4]
settings = pathlib.Path("config/settings.conf")
partition = pathlib.Path("config/modules/partition.conf")
users = pathlib.Path("config/modules/users.conf")
job = pathlib.Path("modules/nixos/main.py")


def replace_once(text, old, new):
    if text.count(old) != 1:
        raise RuntimeError(f"Expected one occurrence of {old!r}")
    return text.replace(old, new, 1)


settings_text = settings.read_text()
for page in ("locale", "keyboard", "packagechooser", "notesqml@unfree"):
    settings_text = replace_once(settings_text, f"  - {page}\n", "")
settings.write_text(
    replace_once(settings_text, "prompt-install: false", "prompt-install: true")
)
users_text = replace_once(users.read_text(), "setRootPassword: true", "setRootPassword: false")
users_text = replace_once(
    users_text, "doAutologin: false", "doAutologin: false\ndisplayAutologin: false"
)
users.write_text(
    users_text + "\n"
    "presets:\n"
    "  fullName:\n"
    f"    value: {username!r}\n"
    "    editable: false\n"
    "  loginName:\n"
    f"    value: {username!r}\n"
    "    editable: false\n"
)
partition.write_text(
    replace_once(
        replace_once(partition.read_text(), "recommendedSize: 1GiB", "recommendedSize: 2GiB"),
        'defaultFileSystemType: "ext4"',
        'defaultFileSystemType: "btrfs"',
    ) + "\ninitialPartitioningChoice: manual\n"
)

text = job.read_text()
# Locale, regional formats, timezone and keyboard are owned by the shared
# Phenix workstation module. Hidden Calamares pages still seed global storage,
# so suppress their generated Nix snippets rather than just hiding the pages.
for name in ("cfgtime", "cfglocale", "cfglocaleextra", "cfgkeymap", "cfgconsole"):
    pattern = rf'(?ms)^{name} = """.*?^"""# The shared workstation module owns the state version. Remove the generic
# generated assignment rather than overriding it with a second value.
text = replace_once(
    text,
    '  system.stateVersion = "@@nixosversion@@"; # Did you read the comment?\n',
    '',
)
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
    '    gs.insert("packagechooser_packagechooser", "phenix")\n'
    '    gs.insert("nixos_allow_unfree", True)\n'
    f'    gs.insert("hostname", {hostname!r})\n'
    f'    if gs.value("username") != {username!r}:\n'
    '        raise RuntimeError("Unexpected installed account")\n',
)
flake = """{
  description = "Installed Phenix system";
  inputs.phenix.url = "path:./phenix-source";
  inputs.nixpkgs.follows = "phenix/nixpkgs";
  outputs = { self, phenix, nixpkgs }: {
    nixosConfigurations.@HOSTNAME@ = nixpkgs.lib.nixosSystem {
      system = "x86_64-linux";
      modules = [
        ./configuration.nix
        phenix.nixosModules.installerLaptop
        { phenix.installer.provisionedIdentity = @KEYED@; }
      ];
    };
  };
}
"""
anchor = '    # build nixos-install command\n'
addition = (
    '    # Install the exact Phenix source used to construct the live medium.\n'
    '    target = os.path.join(root_mount_point, "etc/nixos")\n'
    '    identity = os.environ.get("PHENIX_INSTALLER_IDENTITY")\n'
    '    if identity:\n'
    '        if not root_is_encrypted:\n'
    '            return ("Encrypted root required", "The private ISO requires LUKS2 root storage.")\n'
    '        identity_dir = os.path.join(root_mount_point, "var/lib/sops-nix")\n'
    '        subprocess.check_call(["pkexec", "install", "-d", "-m", "0700", identity_dir])\n'
    '        subprocess.check_call(["pkexec", "install", "-m", "0600", "-o", "root", "-g", "root", identity, os.path.join(identity_dir, "key.txt")])\n'
    '    subprocess.check_call(["pkexec", "cp", "-r", "--no-preserve=mode,ownership", '
    + repr(source) + ', os.path.join(target, "phenix-source")])\n'
    '    libcalamares.utils.host_env_process_output(["cp", "/dev/stdin", '
    'os.path.join(target, "flake.nix")], None, ' + repr(flake.replace("@HOSTNAME@", hostname)) + '.replace("@KEYED@", "true" if identity else "false"))\n'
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
    f'            "path:" + target + "#{hostname}",\n'
    '            "--no-update-lock-file",\n'
    '            "--no-write-lock-file",\n',
)
compile(text, str(job), "exec")
job.write_text(text)

    text, count = re.subn(pattern, f'{name} = ""', text)
    if count != 1:
        raise RuntimeError(f"Expected one Calamares template for {name}")

# The shared workstation module owns the state version. Remove the generic
# generated assignment rather than overriding it with a second value.
text = replace_once(
    text,
    '  system.stateVersion = "@@nixosversion@@"; # Did you read the comment?\n',
    '',
)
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
    '    gs.insert("packagechooser_packagechooser", "phenix")\n'
    '    gs.insert("nixos_allow_unfree", True)\n'
    f'    gs.insert("hostname", {hostname!r})\n'
    f'    if gs.value("username") != {username!r}:\n'
    '        raise RuntimeError("Unexpected installed account")\n',
)
flake = """{
  description = "Installed Phenix system";
  inputs.phenix.url = "path:./phenix-source";
  inputs.nixpkgs.follows = "phenix/nixpkgs";
  outputs = { self, phenix, nixpkgs }: {
    nixosConfigurations.@HOSTNAME@ = nixpkgs.lib.nixosSystem {
      system = "x86_64-linux";
      modules = [
        ./configuration.nix
        phenix.nixosModules.installerLaptop
        { phenix.installer.provisionedIdentity = @KEYED@; }
      ];
    };
  };
}
"""
anchor = '    # build nixos-install command\n'
addition = (
    '    # Install the exact Phenix source used to construct the live medium.\n'
    '    target = os.path.join(root_mount_point, "etc/nixos")\n'
    '    identity = os.environ.get("PHENIX_INSTALLER_IDENTITY")\n'
    '    if identity:\n'
    '        if not root_is_encrypted:\n'
    '            return ("Encrypted root required", "The private ISO requires LUKS2 root storage.")\n'
    '        identity_dir = os.path.join(root_mount_point, "var/lib/sops-nix")\n'
    '        subprocess.check_call(["pkexec", "install", "-d", "-m", "0700", identity_dir])\n'
    '        subprocess.check_call(["pkexec", "install", "-m", "0600", "-o", "root", "-g", "root", identity, os.path.join(identity_dir, "key.txt")])\n'
    '    subprocess.check_call(["pkexec", "cp", "-r", "--no-preserve=mode,ownership", '
    + repr(source) + ', os.path.join(target, "phenix-source")])\n'
    '    libcalamares.utils.host_env_process_output(["cp", "/dev/stdin", '
    'os.path.join(target, "flake.nix")], None, ' + repr(flake.replace("@HOSTNAME@", hostname)) + '.replace("@KEYED@", "true" if identity else "false"))\n'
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
    f'            "path:" + target + "#{hostname}",\n'
    '            "--no-update-lock-file",\n'
    '            "--no-write-lock-file",\n',
)
compile(text, str(job), "exec")
job.write_text(text)
