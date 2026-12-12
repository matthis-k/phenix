# Tooltip policy

A tooltip answers one of two questions: **What does this icon do?** or **What's
the current state without opening the panel?** Don't repeat the visible label of
a clearly named row, conceal required controls, or put clickable controls inside
the bubble.

1. Default to one short phrase; a second line is fine for a state plus its
   qualifier. Use real text for actions, binary states, errors and unavailable
   readings. A tooltip is never the sole accessible label.
2. Add a visual only when it reduces reading: an icon or a known country flag
   to identify a row, and an arc only for an available continuously changing
   magnitude. Keep the exact percentage beside the arc. Don't use a chart for
   mute, connection, notification, or toggle states.
3. Keep richer status to a few rows. Detail panels own timelines, device
   lists, settings, and actions. Use data the shell already has rather than
   scanning or fetching on hover. Omit unsupported or unknown values, and
   use a neutral symbol or text instead of guessing.
4. Delay on hover, dismiss on press/leave. First try below, then above, then
   either side while keeping the same anchor gap. Hide if none fits. Keep text
   plain, bound custom decoration, and never intercept mouse or touch input.

## Shell audit

| Surface | Presentation | Why |
| --- | --- | --- |
| Bar networking | Wi-Fi name and reported signal, Ethernet status, compact VPN row; plain unavailable/offline states | One bar glyph represents several links, so compact labeled rows are easier to scan than a paragraph. |
| VPN (network bar overlay) | Country/city and verified offline flag when bundled; VPN glyph otherwise | The flag identifies location, not trust or connection quality. Pending, disconnected, and recovery states stay textual. |
| CPU / memory | Two live usage arcs with exact percentages; show readings only when sampled | Separate magnitudes; history and per-core detail stay in System Monitor. |
| Volume | Arc + device when unmuted; plain text for muted/unavailable | The magnitude matters only for audible output; capped graphic with exact number for amplification above 100%. |
| Battery / power | Charge arc, ETA or power state, current profile | Charge is a continuous quantity; charging/profile are states, not additional gauges. |
| Bluetooth, notifications, Quick Settings | Text only | Device names, count/urgency, and the open/close action don't benefit from a decorative graph. |
| Workspace, task thumbnails | Workspace names in text; keep the existing task preview instead of a second tooltip | Resolves compact workspace controls without fighting the preview's hover timing. |
| Tray | App tooltip/status text; no tooltip on already labeled D-Bus rows | Keep app activation and menus separate; app-supplied strings remain plain text. |
| Dashboard icon-only actions | Plain by default from their accessible label (scan, section/details, back, mode, transport); contextual mute and icon-only power-profile labels | Most of these answer “what happens if I click?”, not “how much?”. |
| Dashboard labeled rows, switches, sliders, detailed trends | No extra tooltip unless a hidden secondary action needs a label | The panel already presents the information and parameters in context. |
| Launcher | Plain full text for clipped result titles and child labels only | Search match highlighting is not copied into the tip. Readable results, calculator rows, and inline controls already describe their behavior. |
| Lock | Plain labels for icon-only power actions | Confirmation is a separate action. Status images and unnecessary charts do not help identify these buttons. |

## Component API

Set `toolTipText` on an InteractiveButton / ActionButton for normal tooltips.
Optional `toolTipTitle` supplies a heading. Use `toolTipContent: someComponent`
only for a decorative body. Keep equivalent short text in `toolTipText`; it
also becomes part of the owning control's accessibility description. The body
uses its item’s implicit size, with a 288 px width cap for the whole bubble
and 104 px height cap for the decoration. It is disabled and clipped.
