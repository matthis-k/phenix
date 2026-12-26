#!/usr/bin/env python3
"""Render production dashboard pages and launcher offscreen, without a compositor.
Only top-level window plumbing is swapped. No system actions are exercised.
"""
import argparse
import os
import re
from pathlib import Path
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]


def replace_once(text, before, after=""):
    if text.count(before) != 1:
        raise ValueError(f"window fixture needs updating: {before!r}")
    return text.replace(before, after, 1)


def adapt_window(path, launcher=False):
    text = "import QtQuick.Window as Desktop\n" + path.read_text()
    text = replace_once(text, "PanelWindow {", "Desktop.Window {\n    width: 1920\n    height: 1080")
    text = replace_once(text, "    focusable: true\n")
    anchor_order = ("top", "left", "right", "bottom") if launcher else ("top", "right", "bottom", "left")
    text = replace_once(text, "    anchors {\n" + "".join(f"        {a}: true\n" for a in anchor_order) + "    }\n")
    text = replace_once(text, "        if (WlrLayershell)\n            WlrLayershell.layer = WlrLayer.Overlay;\n")
    if not launcher:
        text = replace_once(text, "    mask: Region {\n        item: inputSurface\n    }\n")
        text = replace_once(text, "    Component.onCompleted: {\n    }\n")
    path.write_text(text)


def add_preview_data(config, tmp):
    """Supply synthetic inputs where desktop services are unavailable."""
    bin_dir = tmp / "bin"
    bin_dir.mkdir()
    scripts = {
        "nmcli": r"""#!/bin/sh
case "$*" in
  networking) echo enabled;;
  '-g WIFI-HW,WIFI radio') printf 'enabled:enabled\n';;
  '-g CONNECTIVITY general') echo full;;
  '-g DEVICE,TYPE,STATE,IP4.ADDRESS device status') echo 'wlan0:wifi:connected:192.0.2.10';;
  '-g ACTIVE,SIGNAL,FREQ,SSID,BSSID,SECURITY d wifi')
    cat <<'NETS'
yes:87:5180:Studio:02\:00\:00\:00\:00\:01:WPA2
no:72:2437:Workshop:02\:00\:00\:00\:00\:02:WPA2
no:57:5200:Guest:02\:00\:00\:00\:00\:03:--
no:42:2412:Library:02\:00\:00\:00\:00\:04:WPA3
NETS
    ;;
  monitor) exec sleep 60;;
esac
""",
        "brightnessctl": f"""#!/bin/sh
state="{tmp}/brightness-state"
[ -f "$state" ] || echo 60 > "$state"
case "$*" in
  '-q -c backlight g') cat "$state";;
  '-q -c backlight m') echo 100;;
  *" set "*)
    for value do :; done
    printf '%s\\n' "${{value%\\%}}" > "$state"
    ;;
esac
""",
    }
    for name, script in scripts.items():
        path = bin_dir / name
        path.write_text(script)
        path.chmod(0o755)
    power = config / "plugins/power/PowerService.qml"
    seeded = replace_once(power.read_text(), "battery: UPower.displayDevice",
                          "battery: ({ isLaptopBattery: true, percentage: 0.76, timeToEmpty: 16920, iconName: 'battery-level-80-symbolic' })")
    seeded = replace_once(seeded, "hasBattery && UPower.onBattery", "hasBattery")
    seeded = replace_once(seeded, "profile: PowerProfiles.profile", "profile: PowerProfile.Balanced")
    power.write_text(seeded)
    notifications = config / "plugins/notifications/NotificationCenter.qml"
    notifications.write_text(replace_once(
        notifications.read_text(), "notifications: server.trackedNotifications.values || []",
        """notifications: [
        { id: 1, appName: "Files", appIcon: "folder-symbolic", summary: "Export finished",
          body: "The notebook PDF is ready.", actions: [], urgency: NotificationUrgency.Low },
        { id: 2, appName: "System", appIcon: "dialog-information-symbolic", summary: "Updates ready",
          body: "Two updates are available.", actions: [], urgency: NotificationUrgency.Normal },
        { id: 3, appName: "Backup", appIcon: "dialog-warning-symbolic", summary: "Backup failed",
          body: "The destination drive is full.", actions: [], urgency: NotificationUrgency.Critical }
    ]"""))
    return bin_dir

def keep_feature_plugins(config):
    """Leave out plugins with windows, which need a compositor. Fixtures show those themselves."""
    path = config / "Plugins.qml"
    lines = path.read_text().splitlines()
    for plugin in (config / "plugins").glob("*/Plugin.qml"):
        if re.search(r"^    surface:", plugin.read_text(), re.M):
            name = plugin.parent.name
            lines = [line for line in lines if f'"plugins/{name}"' not in line and f'pluginId: "{name}"' not in line]
    path.write_text("\n".join(lines) + "\n")


def add_preview_audio(config):
    """Populate the default output control without opening a PipeWire session."""
    audio = config / "plugins/audio/AudioService.qml"
    source = replace_once(audio.read_text(),
        "    readonly property var defaultSink: Pipewire.defaultAudioSink",
        """    readonly property var defaultSink: QtObject {
        readonly property int id: 501
        readonly property string nickname: "Speakers"
        readonly property bool isSink: true
        readonly property bool isStream: false
        readonly property var audio: QtObject {
            property real volume: 0.65
            property bool muted: false
            signal volumesChanged
            onVolumeChanged: volumesChanged()
        }
    }""")
    source = replace_once(source,
        "root.audioModels.collectNodes(Pipewire.nodes.values || [])",
        "[root.defaultSink]")
    audio.write_text(replace_once(source, """    PwObjectTracker {
        objects: root.allNodes
    }""", "    // QtObject fixtures do not use the PipeWire object tracker."))


def add_preview_icons(config, icon_root):
    """Use the host theme's SVGs directly when offscreen Qt has no icon theme."""
    import json
    candidates = {}
    for path in sorted(icon_root.resolve().rglob("*.svg")):
        candidates.setdefault(path.stem, path.as_uri())
    if not candidates:
        raise ValueError(f"No SVG icons found under {icon_root}")
    icon = config / "components/Icon.qml"
    source = icon.read_text()
    # Substitute only the theme lookup. Exercise the real built-in resolver.
    marker = "    readonly property var iconPath:"
    names = "    readonly property var previewIcons: (" + json.dumps(candidates) + ")\n"
    source = replace_once(source, marker, names + marker)
    source = replace_once(source, "Quickshell.iconPath(themeIconName, true)", "previewIcons[themeIconName]")
    source = replace_once(source, "Quickshell.iconPath(themeFallbackIconName, true)", "previewIcons[themeFallbackIconName]")
    icon.write_text(source)

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--quickshell", default="quickshell")
    parser.add_argument("--icon-root", type=Path, help="directory of SVG theme icons for offscreen use")
    parser.add_argument("--calculator", action="store_true", help="replay calculator keystrokes")
    parser.add_argument("--geometry", action="store_true", help="test overview sizes and gestures")
    parser.add_argument("--audio-fixture", action="store_true", help="seed a default output device for preview")
    parser.add_argument("--source", type=Path, default=ROOT, help="shell config to render")
    parser.add_argument("--density", choices=("compact", "standard", "roomy"))
    parser.add_argument("--corner-radius", type=int)
    parser.add_argument("--control-height", type=int)
    args = parser.parse_args()
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="phenix-spacing-") as tmp:
        tmp = Path(tmp)
        config = tmp / "qs"
        shutil.copytree(args.source, config, ignore=shutil.ignore_patterns("tests"))
        keep_feature_plugins(config)
        style = config / "services/PhenixTheme.qml"
        content = style.read_text()
        for value, declaration in ((f'"{args.density}"' if args.density else None, 'density: "standard"'),
                                   (args.corner_radius, "radius: 12"),
                                   (args.control_height, "controlHeight: 28")):
            if value is not None:
                name, _ = declaration.split(":", 1)
                content = replace_once(content, declaration, f"{name}: {value}")
        style.write_text(content)
        adapt_window(config / "plugins/dashboard/Window.qml")
        adapt_window(config / "plugins/launcher/Launcher.qml", launcher=True)
        # This test root supplies screen state and does not start the Wayland bar/background.
        fixture = ("CalculatorReplay.qml.in" if args.calculator else
                   "OverviewGeometry.qml.in" if args.geometry else "SpacingRender.qml.in")
        shutil.copyfile(Path(__file__).with_name(fixture), config / "shell.qml")
        fixture_bin = add_preview_data(config, tmp)
        if args.geometry:
            network = config / "services/NetworkService.qml"
            network.write_text(replace_once(network.read_text(),
                "    function setWifiEnabled(enabled) {", """    property var previewWifiRequests: []
    function setWifiEnabled(enabled) {
        previewWifiRequests = previewWifiRequests.concat([enabled]);
        wifiEnabled = enabled;
    }

    function realSetWifiEnabledIsNeverCalled(enabled) {"""))
            power = config / "plugins/power/PowerService.qml"
            power.write_text(replace_once(power.read_text(),
                "readonly property var battery: ({ isLaptopBattery: true, percentage: 0.76, timeToEmpty: 16920, iconName: 'battery-level-80-symbolic' })",
                """readonly property var battery: QtObject {
        property bool isLaptopBattery: true
        property real percentage: 0.76
        property bool previewCharging: false
        readonly property int state: previewCharging ? UPowerDeviceState.Charging : UPowerDeviceState.Discharging
        readonly property string iconName: "preview-host-theme-icon-symbolic"
        readonly property int timeToEmpty: 16920
        readonly property int timeToFull: 3300
    }"""))
            session = config / "services/SessionController.qml"
            qml = replace_once(session.read_text(), "    function execute(operation) {",
                               """    property var previewExecutions: []
    function execute(operation) {
        previewExecutions = [...previewExecutions, operation];
        return true;
    }

    function realExecuteIsNeverCalled(operation) {""")
            session.write_text(qml)
            brightness = config / "plugins/power/Brightness.qml"
            brightness.write_text(replace_once(brightness.read_text(),
                "    function setPercent(targetPercent) {", """    property var previewReleases: []
    function setPercent(targetPercent) {
        previewReleases = previewReleases.concat([targetPercent]);"""))
        if args.audio_fixture:
            add_preview_audio(config)
        if args.icon_root:
            add_preview_icons(config, args.icon_root)
        runtime = tmp / "run"
        runtime.mkdir(0o700)
        env = dict(os.environ, QT_QPA_PLATFORM="offscreen", QT_QUICK_BACKEND="software",
                   PATH=str(fixture_bin) + os.pathsep + os.environ["PATH"],
                   PHENIX_SHELL_TEST_MODE="0", PHENIX_SPACING_OUT=str(out),
                   XDG_RUNTIME_DIR=str(runtime), XDG_CONFIG_HOME=str(tmp / "config"),
                   XDG_STATE_HOME=str(tmp / "state"), XDG_CACHE_HOME=str(tmp / "cache"))
        with (out / "quickshell.log").open("w") as log:
            subprocess.run([args.quickshell, "-p", str(config)], check=True,
                           timeout=55, env=env, stdout=log, stderr=subprocess.STDOUT)
        expected = [f"{i:02}-{tab}-{mode}.png"
                    for i, tab in enumerate(("wifi", "bluetooth", "audio", "notifications", "energy", "stats", "overview"))
                    for mode in ("overview", "detailed")] + ["07-launcher-wifi.png", "08-launcher-math.png", "09-launcher-brightness.png",
                                                  "10-launcher-power.png", "11-launcher-volume.png"]
        if args.geometry:
            expected = [f"overview-{height}-{mode}.png" for height, mode in
                        ((1080, "overview"), (1080, "detailed"), (768, "overview"),
                         (480, "overview"), (360, "overview"))]
        if args.geometry:
            expected += ["overview-power-confirm.png", "battery-overview-charging.png", "battery-detail-charging.png"]
            log_text = (out / "quickshell.log").read_text()
            if "agree at low, charging, full and absent" not in log_text or "share five level glyphs" not in log_text:
                raise RuntimeError("Status glyph replay did not reach its final checkpoint")
        if args.calculator:
            expected = [f"{i:02}.png" for i in range(1, 11)]
        missing = [name for name in expected if not (out / name).is_file()]
        if missing:
            raise RuntimeError(f"Missing screenshots: {missing}; see {out / 'quickshell.log'}")


if __name__ == "__main__":
    main()
