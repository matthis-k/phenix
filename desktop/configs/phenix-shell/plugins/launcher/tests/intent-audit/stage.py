"""Install disposable QtTest dependencies; do not mock search policy."""
import pathlib
import re
import shutil
import sys

source, dest = map(pathlib.Path, sys.argv[1:])
launcher = dest / "imports" / "qs" / "plugins" / "launcher"
launcher.mkdir(parents=True)
for name in ("logic", "policies", "backends", "worker", "providers"):
    shutil.copytree(source / name, launcher / name)
shutil.copy(source / "PolicyRegistry.qml", launcher)
shutil.copytree(source.parents[1] / "utils", launcher.parents[1] / "utils")
for name in ("network/NetworkActions.qml", "network/WifiConnectQuery.js", "vpn/VpnActions.qml", "vpn/VpnConnectQuery.js", "bluetooth/BluetoothActions.qml", "bluetooth/BluetoothDeviceQuery.js",
             "audio/AudioActions.qml", "audio/AudioModels.qml", "notifications/NotificationActions.qml", "power/BrightnessActions.qml", "power/PowerActions.qml"):
    (launcher.parent / name).parent.mkdir(exist_ok=True)
    shutil.copy(source.parent / name, launcher.parent / name)
(launcher / "qmldir").write_text("singleton PolicyRegistry 1.0 PolicyRegistry.qml\n")
for path in launcher.rglob("*.qml"):
    code = path.read_text()
    if path.parent.name == "logic" and code.startswith("pragma Singleton"):
        with (path.parent / "qmldir").open("a") as out:
            out.write(f"singleton {path.stem} 1.0 {path.name}\n")
    code = re.sub(r'^import "[^"]*\.qml"\n', "", code, flags=re.M)
    code = re.sub(r'(?<=\.)final\(|(?<=function )final\(|(?m:^        final\()', lambda m: m[0].replace("final", "recordFinal"), code)
    path.write_text(code)

def module(name, components):
    path = dest / "imports" / name.replace(".", "/")
    path.mkdir(parents=True, exist_ok=True)
    lines = ["module " + name]
    for key, (singleton, body) in components.items():
        lines.append(("singleton " if singleton else "") + f"{key} 1.0 {key}.qml")
        (path / (key + ".qml")).write_text(("pragma Singleton\n" if singleton else "") + "import QtQml\n" + body)
    (path / "qmldir").write_text("\n".join(lines) + "\n")

module("Quickshell", {
    "Singleton": (False, "QtObject {}"),
    "Quickshell": (True, 'QtObject { function env(key) { return ""; } }'),
})
module("Quickshell.Io", {
    "Process": (False, "QtObject { property var stdout; property var stderr; property bool running; signal exited(int code, int status); function exec(options) {} }"),
    "SplitParser": (False, "QtObject { property string splitMarker; signal read(string data) }"),
    "StdioCollector": (False, "QtObject { property bool waitForEnd; property string text; signal streamFinished() }"),
})
module("qs.services", {
    "DesktopApplications": (True, '''QtObject { property var entries: [
        {id:"firefox.desktop",name:"Firefox",actions:[{id:"private-window",name:"New Private Window"},{id:"new-window",name:"New Window"}]},
        {id:"files.desktop",name:"Files",actions:[{id:"new-window",name:"New Window"}]},
        {id:"web-browser.desktop",name:"Web Browser"}, {id:"terminal.desktop",name:"Terminal"},
        {id:"thunar.desktop",name:"Thunar File Manager",genericName:"File Manager",icon:"org.xfce.thunar",actions:[
            {id:"open-home",name:"Home",icon:"user-home-symbolic"},{id:"open-computer",name:"Computer"},{id:"open-trash",name:"Trash"}]},
        {id:"xfce4-terminal.desktop",name:"Xfce Terminal",actions:[{id:"preferences",name:"Terminal Preferences"}]},
        {id:"xfce4-terminal-settings.desktop",name:"Xfce Terminal Settings"},
        {id:"first-studio.desktop",name:"Same Studio",actions:[{id:"settings",name:"Settings"}]},
        {id:"second-studio.desktop",name:"Same Studio",actions:[{id:"settings",name:"Settings"}]},
        {id:"third-studio.desktop",name:"Same Studio"},
        {id:"long-actions.desktop",name:"Many Actions",actions:[
            {id:"one",name:"First"},{id:"two",name:"Second"},{id:"three",name:"Third"},
            {id:"four",name:"Fourth"},{id:"five",name:"Fifth"},{id:"six",name:"Sixth"},
            {id:"seven",name:"Seventh"},{id:"eight",name:"Eighth"}]}

    ] }'''),
    "TestMode": (True, "QtObject { property bool isActive: false; function fixturePath(kind) { return ''; } function loadFixtureSync(path) { return []; } }"),
    "LauncherUsage": (True, "QtObject { function metricsFor(node) { return {count:0,lastUsedDaysAgo:9999}; } }"),
    "NetworkService": (True, 'QtObject { property bool wifiAvailable: true; property bool wifiEnabled: true; property bool wifiHardwareEnabled:true; property string connectedSsid; property bool hasWiredConnection; property var connectedNetwork; property string iconName:"network-wireless"; property var networks:[]; property bool scanning; property bool busy }'),
    "VpnService": (True, '''QtObject { property bool connected; property bool connecting; property bool requested: connected || connecting; property string country; property var destinations:[
        {name:"Fastest",value:null,kind:"fastest"}, {name:"Germany",value:"Germany",kind:"country"},
        {name:"Sweden",value:"Sweden",kind:"country"},
        {id:"group-Dedicated_IP",name:"Dedicated IP",value:"Dedicated_IP",kind:"group"},
        {id:"group-P2P",name:"P2P",value:"P2P",kind:"group"}] }'''),
    "BluetoothService": (True, 'QtObject { property int _revision; property bool enabled; property string iconName:"bluetooth" }'),
    "PowerService": (True, 'QtObject { property int profile:1; property string iconName:"power"; property string iconColor:"#aaaaaa"; function profileLabel(p){return "Balanced";} function profileIconName(p){return "power";} function profileColor(p){return "#aaaaaa";} function profileIndex(p){return p;} }'),
    "NotificationCenter": (True, "QtObject { property bool doNotDisturbEnabled; property bool hasCritical }"),
    "DashboardPresentation": (True, 'QtObject { property var tabOrder:["overview","audio","wifi","bluetooth","energy","notifications","stats"] }'),
    "Stats": (True, 'QtObject { property var presentation: ({color:"#aaaaaa"}) }'),
    "Brightness": (True, 'QtObject { property bool available:true; property int percent:65; property string iconName:"brightness" }'),
    "AudioService": (True, '''QtObject { property int _revision; property bool outputMuted; property int outputVolume:40; property string outputIconName:"audio";
        function outputDeviceEntries(){return [
            {id:"speakers",name:"Built-in Speakers",default:true,control:{kind:"slider",target:"pipewire",nodeId:"speakers",from:0,to:150,value:40}},
            {id:"usb",name:"USB Headset",control:{kind:"slider",target:"pipewire",nodeId:"usb",from:0,to:150,value:30}}];}
        function streamEntriesForOutput(id){return id === "speakers" ? [{id:"firefox",name:"Firefox",volume:60,control:{kind:"slider",target:"pipewire",nodeId:"firefox",from:0,to:150,value:60}}] : [];}
    }'''),
})
for name in ("Logger", "Profiler", "Config"):
    path = dest / "imports/qs/services"
    shutil.copy(source / f"tests/wifi-connect/stubs/{name}.qml", path)
    with (path / "qmldir").open("a") as out:
        out.write(f"singleton {name} 1.0 {name}.qml\n")

# Typed fixture ports for the stock Qt ranker, not alternate search logic.
contracts = launcher.parents[1] / "services" / "domains"
contracts.mkdir()
for name, code in {
    "FeatureSet": """QtObject {
        property QtObject audio: AudioDomain {}
        property QtObject energy: EnergyDomain {}
        property QtObject notifications: NotificationsDomain {}
        property QtObject network: QtObject {
            readonly property QtObject wifi: QtObject {
                property bool checked: NetworkService.wifiEnabled
                property bool wifiEnabled: checked
                property bool wifiHardwareEnabled: true
                property string connectedSsid: ""
                property var connectedNetwork: null
                property string wifiStatusIconName: "network-wireless-symbolic"
                property color accent: "#89b4fa"
            }
            readonly property QtObject vpn: QtObject {
                property bool connected: VpnService.connected
                property bool connecting: VpnService.connecting
                property bool requested: VpnService.requested
                property string country: VpnService.country
                property var destinations: VpnService.destinations
                property color iconColor: "#89b4fa"
            }
            readonly property QtObject wired: QtObject { property bool connected: false }
        }
        property QtObject bluetooth: QtObject {
            property int revision: 0
            property bool checked: BluetoothService.enabled
            property bool canDiscover: true
            property var devices: []
            property string glyph: "bluetooth-symbolic"
            property string emptyText: ""
            function deviceKey(device) { return device.id; }
            function displayName(device) { return device.name; }
            function launcherOperation(device) {
                if (!canDiscover || !device || device.blocked || device.connected || device.pairing || device.connecting) return null;
                return device.paired || device.bonded ? "connect" : "pair";
            }
        }
        property var added: []
    }""",
    "AudioDomain": """QtObject {
        property int revision: 0
        property string glyph: "audio-volume-high-symbolic"
        property color accent: "#89b4fa"
        function executePayload(payload) { return true; }
        readonly property QtObject outputs: QtObject { property var entries: AudioService.outputDeviceEntries() }
        function streamEntriesForOutput(id) { return AudioService.streamEntriesForOutput(id); }
        function applicationStreamGroups() { return [
            {key:"id:org.mozilla.firefox", label:"Firefox", names:["Firefox","firefox"], count:2}
        ]; }
    }""",
    "EnergyDomain": """QtObject {
        property int profile: PowerService.profile
        property string glyph: "power-profile-balanced-symbolic"
        readonly property QtObject brightness: QtObject {
            property bool available: Brightness.available
            property int value: Brightness.percent
            property color accent: "#f9e2af"
        }
        function profileLabel(p) { return PowerService.profileLabel(p); }
        function profileIconName(p) { return PowerService.profileIconName(p); }
        function profileColor(p) { return PowerService.profileColor(p); }
        function profileIndex(p) { return PowerService.profileIndex(p); }
    }""",
    "NotificationsDomain": """QtObject {
        property bool checked: NotificationCenter.doNotDisturbEnabled
        property bool hasCritical: NotificationCenter.hasCritical
    }""",
    "DashboardNavigation": """QtObject {
        readonly property var tabOrder: DashboardPresentation.tabOrder
        readonly property var byRole: ({overview:{accent:"#89b4fa"}})
        function searchLabel(tab) { return tab === "wifi" ? "Wi-Fi" : tab; }
        function navigationGlyph(tab) { return "view-grid-symbolic"; }
    }""",
}.items():
    (contracts / (name + ".qml")).write_text("import QtQuick\nimport qs.services\n" + code + "\n")

tests = launcher / "tests"
tests.mkdir()
fixture = source / "tests/intent-audit"
controller = (source / "LauncherController.qml").read_text()
production_policies = "\n".join(line for line in controller.splitlines() if re.match(r"    P\.\w+ \{", line))
assert production_policies
(tests / "tst_intent.qml").write_text((fixture / "IntentProbe.qml.in").read_text().replace("// @POLICIES@", production_policies))
shutil.copy(fixture / "cases.json", tests)
shutil.copy(fixture / "agreed-cases.json", tests)
