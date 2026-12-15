# Launcher typing and corrections

Run the offscreen Qt fixture against any Phenix DE checkout:

```sh
python3 run-typing-offscreen.py ../phenix-de/configs/phenix-shell --qmltestrunner /path/to/Qt/bin/qmltestrunner
```

This instantiates the shared SearchField and the launcher key router, runs Qt
Quick Test key events, and uses the repository's LauncherController, search
session, policies, real desktop and calculator backends, and real Wi-Fi
action node. Tests use three synthetic apps, a fixed Wi-Fi state, and a
deliberately late async response. No network or desktop actions execute.
Quickshell service APIs and the layer shell surface are outside this fixture.
The source is copied for Qt 6.8 import and trace-name compatibility; your
checkout is unchanged.

The fixture covers exact and abbreviated application actions, competing app
names, web fallback priority, Wi-Fi action spelling and trailing spaces,
partial math, mid-query cursor correction, and older async-search
cancellation. The logs show the query and result/action snapshot at each
settled edit. Action tests compare original desktop entry/action IDs and
verify that ambiguous choices require confirmation.

A separate Wi-Fi backend fixture (`../run-wifi-connect-tests.sh`) exercises
SSID fallback, scan throttling, and security-aware connection actions. It
asserts that a connected network shows status rather than an action and that
a secured network presents “Connect…” without changing its full setup action.
