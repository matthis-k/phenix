# Shell status glyphs

Use the usual system icon name with `Icon`; do not select a different SVG
just because the surface is the status bar rather than a dashboard or launcher
row. State decisions belong in the corresponding service. The renderer maps
shared system meanings to the bundled glyphs; explicit sources and ordinary
desktop-theme icons still work.

| Meaning | Shared state / presentation | Intentional exceptions |
| --- | --- | --- |
| Wi-Fi, Ethernet | NetworkService picks the current link and Wi-Fi level. The bar, Overview, network rows, metrics and launcher use the same artwork. | When Ethernet is preferred, the bar shows Ethernet, while the Wi-Fi toggle still describes the radio. Offline, radio off, and connected zero are distinct. |
| Bluetooth | The adapter state maps to the same enabled or disabled glyph across the bar, Overview and launcher. | Headset, keyboard and other paired-device icons describe the hardware, not the adapter. |
| Audio | One speaker/signal family for the existing volume and mute states; use current audio presentation. | An actual microphone, headset or application stream keeps its own identity. |
| Battery | The battery service chooses a single charge bucket or charging glyph for bar, Overview, Power & Display and dashboard launcher shortcut. | On AC-only hardware, a power profile is not a battery state. |
| Notification and monitoring | Notification bell/DND and aggregate system normal/warning use a shared state icon. | Per-app notification icons and individual CPU/memory/storage indicators have their own meaning. |
| VPN, brightness, and session | Reuse the same service/operation icon names on their surfaces. Session controls share their in-place confirmation checkmark. | Flags and branded tray icons are content, not system status glyphs. |

## Signal meter

The meter uses the same geometry for all strengths: one dot and three arcs.
The current thresholds are unchanged (0, 1–24, 25–49, 50–74, 75–100%);
active shapes fill from the inside out. Unused shapes use 45% of that same
tint. Disabled/offline are different icons rather than misleading zero-strength
readings. There are no overlapping masks or blend effects to maintain.

The 16 and 24 px Qt pixel tests verify all four shapes remain visible and
that changing the level only brightens the next shape. Quickshell's
`render-spacing.py --geometry` exercises the strip, Overview and network detail
with all five strengths, plus offline, disabled and wired.
