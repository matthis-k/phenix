# Desktop UI review follow-up

The existing layout stays in place. The changes are to behavior, state labels,
and the shared controls that render them.

- **Notification actions:** The feed consumes the actual action list. No
  default callback means no Open button. A default is presented once; distinct
  named actions retain their identities even when their labels match. An
  expansion caret shares the Network/Bluetooth style. Action dispatch keeps its
  original activation token, window and desktop ID.
- **Levels:** `LevelSlider` owns service synchronization and the
  immediate/on-release commit distinction. `LevelValueEntry` owns the editable
  readout. Overview and Power & Display use the same warm Brightness accent and
  commit once per drag; keyboard and exact-value changes do not need a drag.
  Existing Audio mute colors, value storage and controls remain separate.
- **Session actions:** `SessionConfirmation` shows the named action and Cancel
  in Overview, login and lock. Cancel has initial keyboard focus, Escape
  cancels without closing the surface, and leaving Overview clears a pending
  action. Lock stays one click. The callers retain all authentication, session
  and power policy. Greeter explicitly labels the read-only, before-challenge
  fingerprint field, and distinguishes keyboard from regional formats.
- **Launcher:** A sufficiently strong, unique app prefix plus its named action
  ranks ahead of generic fallback. Ambiguous choices do not run on the first
  activation, and actions preserve their actual desktop/action IDs. Wi-Fi
  results identify the current connection and keep short verbs visible.
  Existing Wi-Fi token priority and partial math are unchanged.
- **Network and Bluetooth:** Show readable link status and avoid repeating
  the connected signal within the same card. Available readings of zero remain
  distinct from missing data. Relevant Pair/Connect actions and pending states
  use the same row slot; Forget is a detail action with confirmation.
- **VPN:** Keep country click-to-connect and the city gesture. Search hints make
  the keyboard path discoverable. Explicit switches show both current and
  proposed targets and retry stays scoped to the failed operation.
- **History:** The graph distinguishes unavailable, collecting, hidden series
  and genuinely flat zero data. CPU/Memory/GPU/Storage no longer reorder when
  live severity crosses a threshold.
- **Tray and tooltips:** Widen the tray's in-bar hit target while retaining the
  narrow separator and not overlapping status icons. Extra details can appear
  as delayed text on keyboard focus; pointer hover retains rich previews.
  Status icons keep a single selector contract for all consumers.

## Verification

Run the following through the existing Nix or host Qt/Quickshell environment:

```sh
python3 configs/phenix-shell/components/tests/run-semantic-containers.py
python3 configs/phenix-shell/components/tests/run-auth-components.py
python3 configs/phenix-shell/plugins/launcher/tests/typing/run-typing-offscreen.py configs/phenix-shell
python3 configs/phenix-shell/components/tests/render-spacing.py /tmp/phenix-geometry --geometry --audio-fixture
python3 configs/phenix-shell/components/tests/render-desktop-wallpaper.py /tmp/phenix-states --atlas
python3 configs/phenix-shell/components/tests/render-notification-actions.py /tmp/phenix-notifications
```

Offscreen replays use synthetic devices and a catalog fixture, and the session
replay substitutes the command dispatcher before exercising real buttons. This
does not exercise the live NordVPN tray item, hardware routing, real Greetd/PAM,
Wayland compositor security, login hardware or suspend/resume. Do not treat
it as proof of hardware deployment readiness.
