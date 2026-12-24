.pragma library

// Canonical system icon names remain valid fallbacks outside Phenix.
// Only repeated Phenix-owned system concepts are mapped, not all XDG icons.
const symbols = Object.freeze({
    "network-wired-symbolic": "ethernet",
    "network-wireless-disabled-symbolic": "wifi-off",
    "network-wireless-offline-symbolic": "wifi-offline",
    "bluetooth": "bluetooth",
    "bluetooth-symbolic": "bluetooth",
    "bluetooth-active": "bluetooth",
    "bluetooth-paired": "bluetooth",
    "bluetooth-disabled": "bluetooth-off",
    "bluetooth-disabled-symbolic": "bluetooth-off",
    "audio-volume-high-symbolic": "volume-high",
    "audio-volume-medium-symbolic": "volume-medium",
    "audio-volume-low-symbolic": "volume-low",
    "audio-volume-muted-symbolic": "volume-off",
    "audio-volume-off-symbolic": "volume-off",
    "notifications-symbolic": "bell",
    "notifications-disabled-symbolic": "bell-off",
    "preferences-system-notifications-symbolic": "bell",
    "view-grid-symbolic": "grid",
    "utilities-system-monitor-symbolic": "stats",
    "dialog-warning-symbolic": "warning"
});

const wifiLevels = Object.freeze({
    "network-wireless-signal-none-symbolic": 0,
    "network-wireless-signal-weak-symbolic": 1,
    "network-wireless-signal-ok-symbolic": 2,
    "network-wireless-signal-good-symbolic": 3,
    "network-wireless-signal-excellent-symbolic": 4,
    "network-wireless-symbolic": 4
});

function wifiLevel(name) {
    return Object.prototype.hasOwnProperty.call(wifiLevels, name) ? wifiLevels[name] : -1;
}

function asset(name) {
    const battery = /^phenix-(battery-(?:[0-4]|charge))$/.exec(name);
    if (battery) return battery[1];
    return Object.prototype.hasOwnProperty.call(symbols, name) ? symbols[name] : "";
}
