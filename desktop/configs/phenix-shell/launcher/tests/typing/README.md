# Launcher typing and corrections

Run the offscreen Qt fixture against any Phenix DE checkout:

```sh
python3 run-typing-offscreen.py ../phenix-de/configs/phenix-shell --qmltestrunner /path/to/Qt/bin/qmltestrunner
```

This extracts the existing launcher TextField and its key handlers, runs Qt
Quick Test key events, and uses the repository's LauncherController, search
session, policies, real desktop and calculator backends, and real Wi-Fi
action node. Tests use two synthetic apps, a fixed Wi-Fi state, and a
deliberately late async response. No network or desktop actions execute.
Quickshell service APIs and the layer shell surface are outside this fixture.
The source is copied for Qt 6.8 import and trace-name compatibility; your
checkout is unchanged.

Five behavior tests (plus setup/cleanup) cover stepping through an app name
and action, switch actions and a trailing space, math, mid-query cursor
correction, and rapid typing that cancels an older search. The logs show the
query and result/action snapshot at each settled edit. Baseline main and the
container experiment had the same 102 step snapshots across 127 Qt keypresses
including navigation, clearing and rapid edits.

Existing search-policy outliers on the tested baseline: `aurora` finds the
app and `aurora ` exposes its New Window action, but `aurora browser` and
`aurora new window` produce no rows; `(1+5)*4` yields 24 but
`(1 + 5) * 4` does not. `wifi ` and a typo like `wifi ofx` still
show the toggle; `wifi of` and `wifi off` restore Turn Wi-Fi off.
Incomplete math also emits warnings while typing. The tests report these
outcomes without claiming to address those search-policy issues.
