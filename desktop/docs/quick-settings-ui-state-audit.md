# Quick Settings state and content audit

Each view should give users a reason to be there. Overview answers “what can I change quickly?”; a tab owns the complete list and local actions; Detailed adds diagnostics or less common actions. An on/off control should not repeat its own state in adjacent prose unless the prose explains a consequence. A detail belonging to a row stays within that row’s card.

| Surface | Owns | States to review | Consolidation |
| --- | --- | --- | --- |
| Overview | Immediate volume and brightness; primary media; switches; links into full tabs; session actions | No media vs playing/paused; no output vs muted/normal; Wi-Fi off, absent, connected or blocked by master; VPN waiting/connecting/up; Bluetooth unavailable/blocked/up; DND; laptop/desktop | Wi-Fi tile reports Wi-Fi, not Ethernet. “Active” notifications is not an unread count. |
| Network | Current physical link, nearby Wi-Fi networks, connection actions | Global off/recovery; Wi-Fi off, scanning, empty, connected; Ethernet only; captive portal; limited; failed connect | Compact shows the radio control, not a second similar master switch. Detailed or global-off exposes the master. Normal link identity stays in its card. Connection exception stays in header. |
| VPN (Network subpage) | State, connect/disconnect and destination selection; detailed tunnel diagnostics | Unavailable, sign-in, offline/waiting, connecting, connected, disconnecting, error, country/city, search, group | Overview shows one destination/status. Network opens this subpage. VPN traffic is tunnel traffic, not the physical-link counter. Do not infer bypass by subtracting counters. |
| Bluetooth | Radio, device details, battery where reported, scan/stop, pairing and connection controls | No adapter, blocked/off, idle, scanning, paired, connected, pairing, multiple devices | The heading owns status, kind and battery. The expanded card adds only the address, adapter and applicable flags, plus device actions when opened. It does not repeat diagnostics from the heading or show rows of “No” flags. |
| Audio | Volume controls and device routing, player controls, stream routing | No input/output, output muted/active, several devices, more than one stream per app, no/paused/playing media | Output level lives on the slider, not also the page heading. Primary player in Overview is a shortcut; all players remain in Audio. |
| Notifications | DND, current count, grouped notification feed, clear action | Empty, low/normal/critical, DND, confirm clear | DND switch owns on/off; “Toasts paused” explains a consequence. The empty state replaces (rather than accompanies) the count and Clear all; the tray and Overview say “active”, not “unread”. |
| Power & Display | Battery charge/state/history, supported power controls, screen and keyboard backlight | No battery, charging/discharging/low, screen or keyboard backlight present/absent, keyboard backlight slider, Off/Low/High, or on/off, profile changes | Summary values in Overview are useful; a fully unavailable page explains why it is empty; keyboard backlight stays out of Overview. |
| System stats | CPU/RAM/GPU/storage telemetry and detailed physical link diagnostics | Idle/loaded, memory pressure/no swap, absent GPU, storage warning, no network/active network | Short summary in Overview; keep link throughput here only as an explicitly named Detailed diagnostic. |

Use QML `State` for mutually exclusive view presentation where multiple visual properties or a layout change are owned by a view. Derive conditions from backend state, not a second mutable copy. Ordinary values such as percentages and headings remain bindings.

Offscreen screenshots exercise the shipped Qt layouts against controlled data, not physical devices or live external services. Treat unrendered action transitions as uncovered, even when their steady-state screen is present.

Long names in device and location rows, the mixer, and media titles use the same
single-line marquee. The start pauses, the text slides to reveal the end, and
then it snaps back. The clipped viewport is limited to the label; neighboring
icons, controls and status text stay in place. Static captions and metrics do
not scroll. Only the hovered row or caption scrolls; media titles explicitly
opt into autoplay. Leaving a hovered row restores its static ellipsis.
Short labels, offscreen rows and reduced-motion mode stay still.
