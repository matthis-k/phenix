# Launcher Wi-Fi picker

Open the launcher and choose how far to type:

| Input | Result |
| --- | --- |
| `wifi` (no trailing space) | The radio toggle. |
| `wifi ` (trailing space) | Wi-Fi actions, with Connect first so browsing does not default to toggling the radio. |
| `wifi on`, `wifi off`, or another matching action | The matching action, not an SSID with the same name. |
| `wifi SSID 1` | Searches Wi-Fi Connect's network names if no action matches, with a lower ranking score than explicit Connect. |
| `wifi connect` or `wifi connect SSID 1` | Explicitly browses or filters nearby networks, including names such as `on` that otherwise match actions. |

Action matching uses the existing Wi-Fi action vocabulary and recognizable
prefixes. SSID matching is case-insensitive, literal name filtering without
fuzzy matching or global aliases.

The picker shows cached results immediately. It asks for a scan on entry
when Wi-Fi is available and idle, and at most once every 10 seconds while
the picker stays open. Editing the name filters the current list locally.
Scan updates refresh the same scoped result list; leaving the scope or
closing the launcher stops new scans. An already-running scan can finish.

Selecting an open network requests its connection. Selecting a secured
one opens the existing Wi-Fi dashboard at that network. Enter any needed
password there, not in the launcher query. Hidden networks are not shown.
The Wi-Fi results are scoped to this picker, not persisted as launcher
usage history or added to global search.

## Verification

Run the focused Qt tests with the shell development dependencies:

```sh
nix develop .#launcher-visual --command bash configs/phenix-shell/plugins/launcher/tests/run-wifi-connect-tests.sh
```

The test uses the real launcher search engine and Wi-Fi backend with a
deterministic service port. It does not scan or connect to live networks
and is not a full native Quickshell/Wayland replay. Run the existing
launcher visual replay separately for changes to native controls.
