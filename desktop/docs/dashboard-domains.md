# Shell domain map

The system backends own observations and operations. Each feature is a
[plugin](plugins.md). Its domain projects those observations to read-only QML
properties, translates them to presentation state, and forwards named intents; it doesn't keep a second copy of system
state. Domain instances keep their identity throughout the lifetime of the
QML engine. The overview, each detail page, status strip, rich status tooltips,
and launcher consume the same projections.

```text
ShellDomains.added    the features of the listed plugins, by plugin
├─ network
│  ├─ wifi           radio, networks, scan, connection status and intents
│  ├─ wired          Ethernet connection and disconnect
│  ├─ interfaces     active interface and addresses
│  └─ links          connections from plugins, such as VPN
├─ bluetooth         adapter, discovery, device presentation and intents
├─ audio            devices, mixer streams, routes and audio intents
│  └─ playback      stable player projections: primary, list and transport
├─ notifications     ordered inbox, urgency, DND and actions
├─ power             battery, power profile and history
│  ├─ brightness     availability, value and commit
│  └─ keyboard-backlight availability, current/maximum level and commit
└─ stats             CPU, memory, GPU, storage, link and tunnel traffic

DashboardDomains     routes, page order, and Overview composition
ShellSession         lock/logout/power session intents, separate from Energy
```

- **Flow:** system backend → domain projection → view. The view requests an
  intent; the domain calls the backend. The backend's next observation updates
  all consumers. Never mirror a checked flag or write a system property in a
  view.
- **Navigation:** the plugin list gives the tab order, and a feature's `tiles`
  appear on Overview. The VPN role opens Network; brightness opens Power &
  Display. Overview is not a feature domain. `DashboardPresentation` retains
  dashboard-wide compact/detailed mode.
- **Keyboard backlight:** Power & Display uses the maximum reported by UPower
  or the Linux LED interface. A maximum of 1 gives a switch, 2 gives Off / Low /
  High, and higher values give a slider. Without a device, the control is hidden.
- **View-local state:** retain search text, focus, expansion, a pending
  confirmation and uncommitted drags with their surfaces. A view can select
  relevant history and decorate a series without resampling the backend.
  For example, the VPN picker retains its selection and pending confirmation;
  the loaded country catalogue comes from the Network/VPN domain.
- **Launcher:** matching, ranking, routes and interaction history stay in
  the launcher. Flat and tree delegates share its inline control projection.
  Command ports call the same feature domains as the settings pages.
- **Audio:** MPRIS remains the playback truth. Overview reads
  the audio domain's `playback.primary` while Audio reads
  `playback.players`. The lock screen shares the lower-level
  player projection without importing the dashboard, and still disallows
  raising apps and loading remote artwork.
- **Other boundaries:** tray protocol, wallpaper, workspace/compositor
  integration, theme, and authentication are independent of these feature
  domains. Don't migrate unrelated state into the dashboard to achieve a
  single import.

## Regression checks

Run `python3 configs/phenix-shell/tests/check-domain-boundaries.py` from the
repository root to catch direct feature-backend access in Shell views and
launcher adapters. The guard is a lightweight source check, not a QML parser.

The offscreen atlas checks identity, routes, error/state priority, shared tooltips,
current audio state and launcher result semantics. Geometry replay also verifies
that the launcher and Power & Display read the same brightness value and each
commit goes through the same command exactly once. Dedicated replays exercise
VPN, playback, notification actions and status tooltips.

## Composing typed views

`plugins/dashboard/Window.qml` and `plugins/bar/Bar.qml` are Shell composition
roots. This is where a page or status widget receives a feature domain. A page
can pass a narrower contract to its children: the Overview slider takes
`LevelDomain`, not Audio; its media card takes a single player projection;
the network metrics widget takes formatted strings rather than a Stats service.
Pages that genuinely use most of a feature may take that feature's model.

```qml
OverviewLevel {
    domain: volumeModel
    onMuteRequested: volumeModel.muteRequested()
    onValueRequested: value => volumeModel.valueModified(value)
}
```

The control never writes the model or invokes the backend. The parent chooses
what to do with the intent, while the control follows the next observed value.
The same separation applies to session confirmation, Bluetooth row actions,
and Wi-Fi connection rows. Presentation mode and page accent are provided by
parents; the leaf doesn't search for global settings state. Shared theme
tokens intentionally remain available through `Config`.

The boundary guard rejects global feature/navigation lookups in the migrated
view trees. The standalone `render-typed-views.py` replay deletes the Shell
registry and system adapters from a temporary copy before loading the real
toggle and slider, then injects fake models and checks updates and one-shot
intents. Launcher adapters retain their existing shared-domain lookup.

## Native mock states

`FeatureSet` holds the same typed domains for live and mock composition.
The domain types require explicit QObject ports; the live singleton is where
NetworkManager, VPN, Bluetooth, audio, power and telemetry are wired. Mock ports
are ordinary QML objects; they don't change the view, add a runtime test flag,
or run command-line programs. The page/router, status strip, and launcher's
inline control model can be exercised with one shared feature set, or with
independent feature sets and presentation modes in the same engine.

Run the fixture manually with Quickshell available (the flake also exposes
`quickshell`):

```sh
python3 configs/phenix-shell/components/tests/render-native-domain-states.py /tmp/phenix-previews
```

The test removes all live feature singletons and the live city lookup, then
renders healthy, busy, and offline scenarios on all seven pages. The offscreen
harness substitutes only the outer window; the page and status-strip QML are
unchanged. It checks isolated instances, shared readings, three exact
control intents, and that page navigation and visual state changes send no
commands. The protocol bindings themselves still need the separate live suite.
The Quick Settings mock includes the shared inline control projection; a
separate launcher mock exercises app search and dispatch.


The shared `DomainToggleSwitch` keeps the backend observation authoritative.
A native Switch updates itself when clicked, even if an asynchronous request
fails or has not been acknowledged. The wrapper emits the proposed value and
reattaches the observation binding. The fixture checks that the visible knob
stays at the old value until an external observation changes it, without
emitting a second command.

## When to use Qt Quick State

- Use `State` for one **named visual configuration** that changes several
  properties together. The session button's `armed` and `working` states
  coordinate its icon and feedback; the default state restores its base
  bindings. Confirmation logic and backend commands never live in a state.
- Use an ordinary binding for a single derived property or independent facts.
  The Wi-Fi section subtitle is a binding, not a pair of visual states.
  VPN connectivity, device availability and mute are domain observations,
  not properties that a QML visual state should own.
- Use `Transition` when motion belongs to a specific state change; use
  `Behavior` for one property that should animate whenever its value changes.
  Don't use both to drive the same property for the same change.
- Avoid putting commands, model or Loader replacement, and side-effectful
  bindings inside states/transitions. Qt may evaluate end states and rewind
  them. Keep one animation owner. The shared disclosure still owns its
  interruption-aware progress, clipping and focus handoff; converting it
  mechanically would discard behavior that the shell already verifies.

Qt references: [States](https://doc.qt.io/qt-6/qtquick-statesanimations-states.html),
[PropertyChanges](https://doc.qt.io/qt-6/qml-qtquick-propertychanges.html), and
[Transition](https://doc.qt.io/qt-6/qml-qtquick-transition.html).

## Launcher boundary

The standard launcher is the only launcher surface in this candidate.
Overview stays Quick Settings only. A compact application launcher was a
separate proof of substituting the same search/launch logic, not production
composition.

- `LiveLauncher` is the only launcher file which resolves the Shell domain
  registry, session command port, live desktop catalogue, or activation shim.
- `LauncherState` owns the provider set, query engine, result selection, and
  command routing. Backends and the controller receive explicit state and
  capability ports. They do not refer to an input field, a window, or a result
  delegate. An app launch is emitted as an argv list and a desktop ID; the
  live composition root supplies the platform activation context.
- `LauncherContents` is the layout: search input, feedback, and a results
  viewport. Edits and key presses are routed as intents. Scroll position,
  hover, focus and animation stay with the view. Shell-wide operational state
  does not live there.
- Phenix.Style provides `SearchField`, `IntentBinding`, and `ToggleIntent`
  without Shell imports. Shared styling and interaction rules are library
  concerns; operation authorization, commands and policy remain with the Shell.

Run the independent native tests in a checkout with Quickshell available:

```sh
python3 configs/phenix-shell/components/tests/render-native-domain-states.py /tmp/phenix-previews
python3 configs/phenix-shell/components/tests/render-launcher-boundary.py /tmp/phenix-launcher-proof
```

The launcher proof deletes the live Shell registry, desktop catalogue and
activation shim from the temporary test copy. It types into the standard
launcher, renders the real result row, and intercepts exactly one launch
intent. A second launcher state in the same engine keeps its own query and
provider choice. The native Quick Settings test checks three states on all
seven pages, including that Overview has no app launcher.
