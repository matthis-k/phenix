# Phenix greeter prototype

Phenix provides the Quickshell UI; **greetd** handles login and opens the
authenticated session. **Cage** runs only the greeter before login. The fixed
session command then asks **UWSM** to start Hyprland. The greeter does not
read account credentials or let a user type a launch command.

Start with the disposable VM:

```sh
nix build .#phenix-greeter-vm
```

The test drives a real graphical greetd session: it captures the form, sends
a wrong password and checks no session starts, then signs in with the VM-only
account and verifies the launched session runs as that user. The screenshots
are in the result. The authenticated VM fixture is deliberately smaller than
a real Hyprland desktop: it proves the greetd handoff, not hardware compatibility.

To test on a machine that has a working login method, select the greeter
from a test NixOS configuration:

```nix
phenix.de.hyprland.displayManager.backend = "phenix";
```

The default remains SDDM. The prototype does not silently convert auto-login
or unlock a password-locked account. Keep a working fallback generation and
verify the account's authentication before switching this on outside the VM.
