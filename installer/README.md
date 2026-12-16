# Phenix live installer (experimental)

Build on x86_64-linux:

    nix build --accept-flake-config .#live-iso
    ls result/iso/phenix-live-x86_64.iso

For Ventoy, simply copy result/iso/phenix-live-x86_64.iso onto the Ventoy data partition. For an ordinary USB stick, use an image writer (this erases the selected USB). On an HP EliteBook, boot using F9 and select the UEFI USB entry.

## Fresh Phenix-first dual boot

If the existing disk can be erased, boot the live ISO, open Installer in the launcher, and choose manual partitioning. On the internal disk create a GPT layout with a 2 GiB FAT32 EFI System Partition mounted at /boot, followed by the desired Linux root partition mounted at /. Leave the remaining space at the end unallocated. Review all operations before confirming. After Phenix is installed, boot Windows Setup in UEFI mode and select only the unallocated space. Windows may change the default UEFI boot entry; use F9 to select Linux Boot Manager or Windows Boot Manager and adjust the order as needed.

The pinned NixOS Calamares package disables LUKS in manual partitioning. Do not expect manual encryption support from this build; automated encryption is a separate upstream option.

## Dual boot on a Windows disk

**Do not use this experimental installer on a disk with important data until the dual-boot VM test below has passed.** The GUI is Calamares; manual partitioning is preselected and a final confirmation is required, but the erase and replace options are still present. No automatic Windows-preservation guarantee is implemented.

1. Back up Windows, save the BitLocker recovery key if applicable, and suspend BitLocker protection before changing UEFI/Secure Boot settings.
2. Shrink the Windows volume from Windows Disk Management, leaving unallocated space. Fully shut Windows down; disable Fast Startup if necessary.
3. Boot the USB in UEFI mode. Open Installer from the application launcher.
4. Choose manual partitioning. Leave Windows, Microsoft Reserved, recovery and existing EFI partitions untouched. Allocate Linux root in the unallocated space. Use an existing suitable EFI partition mounted at /boot without formatting it, or create a separate FAT32 EFI System Partition (recommend 1–2 GiB) for Phenix if space permits. With a separate ESP, use the HP F9 menu to select Windows if it is not shown in systemd-boot.
5. Inspect the final partition operations before confirming. Abort if any Windows partition is being deleted or formatted.
6. Use a password for the installed account. The live nixos account has no password and autologin; its passwordless privilege policy is not imported into the target.

The installer generates storage and hardware settings from the new machine and keeps the selected username. It installs the pinned Phenix desktop profile (Hyprland, Quickshell, styling, greeter, Home Manager, Phenix Neovim, Harness and development tools), not the old laptop's hard-coded disk layout or personal credentials. The initial installed configuration resides in /etc/nixos and can be rebuilt with:

    sudo nixos-rebuild switch --flake /etc/nixos#phenix

The personal workstation profile, Git/SSH identity, encrypted secrets, and existing host configuration are not automatically migrated. Network access may be required during installation.

## Acceptance checks (not yet run)

- Build the ISO and boot in an x86_64 UEFI VM.
- Verify passwordless live autologin, shell, network, keyboard, installer launcher.
- Use a disposable GPT disk with Windows/EFI/recovery test partitions. Confirm the installer preserves them when allocating Linux in free space.
- Test both shared EFI (adequate capacity) and a separate EFI partition.
- Reboot into Phenix, verify password login/lock, both UEFI boot entries, and a rebuild from /etc/nixos.
- Check LUKS and Btrfs separately before using those options on a real disk.
