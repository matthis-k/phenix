#!/usr/bin/env bash
# Run inside an isolated or existing 1920x1080 Wayland session with Phenix running.
set -euo pipefail

shell="${PHENIX_SHELL_BIN:-phenix-shell}"
target="${PHENIX_SHELL_IPC_NAMESPACE:+${PHENIX_SHELL_IPC_NAMESPACE}.}dashboard"
"$shell" ipc call "$target" open overview
trap '"$shell" ipc call "$target" close >/dev/null 2>&1 || true' EXIT

report=
expected_players="${PHENIX_EXPECTED_PLAYERS:-0}"
for attempt in $(seq 1 40); do
    report="$("$shell" ipc call "$target" layout)" || true
    if jq -e --argjson count "$expected_players" '
        any(.[]; .activeTab == "overview" and .phase == "open"
            and (.panel.pages | all(.loaded))
            and (.panel.pages | any(.tab == "overview" and .mediaPlayerCount >= $count)))
    ' <<<"$report" >/dev/null 2>&1; then
        break
    fi
    sleep 0.25
done

printf '%s\n' "$report" | jq .
jq -e --argjson count "$expected_players" '
    any(.[]; .screenWidth == 1920 and .screenHeight == 1080
        and .activeTab == "overview" and .phase == "open"
        and .panel.width == .dashboardWidth
        and ((.barStatusWidth - .panel.width) | fabs) < 1
        and (.panel.pages | all(.loaded and .width == 392))
        and .panel.missingOverviewIcons == []
        and (.panel.pages | any(.tab == "overview" and .contentHeight > 0
            and .height > 0 and .contentHeight <= .height + 1
            and .mediaPlayerCount >= $count
            and (.sessionActions | map(.operation) == ["lock", "logout", "hibernate", "reboot", "shutdown"])
            and (.sessionActions | all(.visible and .width >= 44 and .height >= 44
                and (.confirmation == (.operation != "lock"))))
            and ($count == 0 or .activeMediaTitle == "Playing fixture")))
        and (.panel.pages | any(.tab == "audio" and .mediaPlayerCount >= $count)))
' <<<"$report"

if [[ -n "${PHENIX_OVERVIEW_SCREENSHOT:-}" ]]; then
    grim "$PHENIX_OVERVIEW_SCREENSHOT"
fi
