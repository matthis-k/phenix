# Phenix Wayland login and lock

Phenix provides the Quickshell UI; **greetd** handles login and opens the
authenticated session. **Cage** runs only the greeter before login. The Phenix Hyprland preset defaults to **UWSM**. Other NixOS systems use their
registered Wayland sessions. The greeter does not
read account credentials or let a user type a launch command.

Start with the disposable VM:

```sh
nix build .#phenix-greeter-vm
```

The test starts real graphical greetd sessions with and without automatic
login. It checks logout, a display manager restart, a wrong password, a
direct retry using German key positions and a non-default desktop. A new
boot must start the default session again. The screenshots are in the result.
The separate boot VM runs the full Hyprland login, lock and resume cycle.

After a rejected password, the password-only greeter focuses a fresh masked
field for the same user. Type the next password directly or press Escape
to change users. A failed password is never sent again. With fingerprint
login enabled, select Continue to start another scan.

To test on a machine that has a working login method, select the greeter
from a test NixOS configuration:

```nix
services.displayManager.phenix.enable = true;
# Optional: services.displayManager.defaultSession = "hyprland-uwsm";
```

The Phenix desktop preset still defaults to SDDM. Standalone setups can import
`inputs.phenix.nixosModules.phenixGreeter` (or the same output from Phenix DE)
and register a Wayland session with `services.displayManager.sessionPackages`.
The `desktop` and `hyprland` outputs already import both auth modules.
Automatic login is opt-in via the standard NixOS display-manager options:

```nix
services.displayManager.autoLogin = {
  enable = true;
  user = "your-user";
};
```

Phenix maps these options to `services.greetd.settings.initial_session`.
Greetd starts the configured Wayland session once per boot. Logging out
returns to the Phenix greeter, even if the display manager restarts.
The next boot starts the default session again. A password-protected
account keeps its password. Locking and resuming still require authentication.

Automatic startup can also work for an account whose password is disabled.
That account needs another working authentication method to unlock or
sign back in after logout. Check this before enabling screen locking.
The greeter follows NixOS XKB settings and enables touchpad tapping through
its Cage compositor. Power actions use logind and require confirmation;
only actions available without interactive authorization are shown.
Keep a working fallback generation while testing on hardware.

## Sign-in choices

- The account picker reads local account metadata from the system
  AccountsService. Avatars are optional and hidden users are omitted from the
  picker. You can always type a username, even if it is not in the list.
- The clock uses local time and the greeter shows its locale and XKB keyboard
  layout. The greeter uses the first NixOS XKB layout and variant; this does not
  set the keyboard layout inside the session you start.
- The session picker lists installed Wayland sessions registered in
  `services.displayManager.sessionPackages`. The standard
  `services.displayManager.defaultSession` sets the initial choice; if unset the
  first available Wayland entry is used. X11 sessions are not offered by this Wayland greeter. A picker choice
  is a session ID, not an arbitrary command. Sign-in still uses greetd/PAM.
- This is not the lock screen. None of these choices start or alter a session
  when unlocking an existing desktop.

## Appearance

The shell and greeter load the same `PhenixTheme.qml`. Both can read the
machine-wide preset at `/etc/xdg/phenix/theme.json`, which can be declared
with NixOS `environment.etc."xdg/phenix/theme.json".text = builtins.toJSON { … };`.
Keys include `radius`, `density`, `controlHeight`, and the Catppuccin colour
names (for example `base`, `text`, and `blue`). The shell may still use its
per-user palette; the pre-login greeter never reads a user's home directory.

The fullscreen greeter keeps the artwork in its own area. All inputs are in
the right sidebar: date and time, account, authentication, and a compact
desktop session picker. Both dropdowns filter as you type without committing
suggestions. An unmatched username is used as typed without revealing
hidden users. Custom desktop sessions must be registered in Nix; the greeter
does not run text typed as a command. `Alt+U` and `Alt+S` select the current
username and desktop text for editing. The action and input controls use the same component
source as Shell; the auth processes only receive the small packaged subset.
Both sign-in and lock password fields offer an eye icon when text is entered.
Hold it to reveal the password temporarily; releasing it or losing field focus
masks the password again. The underlying password input remains masked for
clipboard operations. The fingerprint icon occupies the same slot when empty.

## Optional fingerprint sign-in

```nix
services.fprintd.enable = true; # Enable the reader on a compatible machine.
services.displayManager.phenix = {
  enable = true;
  fingerprint.enable = true;
};
```

This is disabled by default, even with fprintd installed. The fingerprint icon
means a supported reader responded; it does not disclose whether the selected
user has an enrolled finger. Set up enrollment separately through fprintd.
The icon appears inside the empty password field and starts the same greetd/PAM
conversation as Continue. When the user
has an enrolled finger and a reader is present, PAM tries one scan with an
eight-second scan window. If a reader or enrollment is missing, or the scan
fails or times out, the normal password prompt follows. Greetd exposes just one
PAM conversation, so a password cannot be checked during the scan. Verify
password login before opting in, and keep a working fallback generation.
The lock screen's authentication is configured separately.

For the independent lock screen test, run `nix build .#phenix-lock-vm`.

### Full boot and resume (manual)

Before committing boot, greeter, or suspend changes, run the full x86_64 Linux
VM on a machine with KVM and a warm Nix store. This target is intentionally not
run on pull requests or by `nix flake check`; CI still runs the smaller greeter
and lock VMs.

```sh
nix build --accept-flake-config -L .#phenix-boot-vm --out-link boot-vm-result
```

Review the PNGs in `boot-vm-result/` for the GRUB, Plymouth, and desktop handoff.
To keep screenshots even when an assertion fails, run the same driver directly:

```sh
nix build --accept-flake-config -L .#phenix-boot-vm-driver --out-link boot-vm-driver
mkdir -p boot-vm-screenshots
./boot-vm-driver/bin/nixos-test-driver -o "$PWD/boot-vm-screenshots"
```

It runs the exact Quickshell lock UI with Sway's Wayland session-lock protocol
and NixOS PAM. It verifies a wrong password, a correct password, and input
remaining blocked after the locker process is killed. The tested guest is
disposable; do not reproduce the crash check on a machine you are using.

The opt-in NixOS locker choice is separate from the greeter:

```nix
programs.phenix-lock.enable = true;
```

On a standalone NixOS setup import `inputs.phenix.nixosModules.phenixLock`
(or the same output from Phenix DE). This requires a Wayland compositor with
session-lock support and uses the normal `services.hypridle` integration by
default. Set `services.hypridle.enable = false` if you provide your own lock
trigger. The locker can be requested with
`systemctl --user reload-or-restart phenix-lock.service` in the graphical session.

The existing Phenix Hyprland preset options remain working defaults. Direct
`services.displayManager.phenix` and `programs.phenix-lock` settings take precedence.

### Lock background and power

The lock screen uses the same sidebar layout as sign-in, without account or
desktop session selectors. It shows the clock, keyboard layout, unlock field,
and media from the current session. Power off, restart and hibernate are only
offered when logind reports the action is available without an interactive
authorization request. Each action needs confirmation and respects inhibitors.

The default artwork is fully opaque. Set
`programs.phenix-lock.background = "blurred";` in Nix to opt into the
blurred desktop mode. This takes a bounded snapshot before a lock is requested,
downscales it to at most 48×27 pixels and blurs/darkens it. Raw pixels travel
only through a pipe, never to disk or to the lock UI. The small derivative is
removed on unlock. If capture fails or misses the 900 ms deadline, the locker
uses the opaque Phenix wallpaper. No background switch is exposed while locked.
