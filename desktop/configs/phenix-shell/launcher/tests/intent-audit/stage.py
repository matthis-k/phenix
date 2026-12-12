"""Install disposable QtTest dependencies; do not mock search policy."""
import pathlib
import re
import shutil
import sys

source, dest = map(pathlib.Path, sys.argv[1:])
for name in ("logic", "policies", "backends", "worker"):
    shutil.copytree(source / name, dest / name)
shutil.copy(source / "PolicyRegistry.qml", dest)
(dest / "qmldir").write_text("singleton PolicyRegistry 1.0 PolicyRegistry.qml\n")
for path in dest.rglob("*.qml"):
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
    "DesktopEntries": (True, '''QtObject { property var applications: ({values:[
        {id:"firefox.desktop",name:"Firefox",actions:[{id:"private-window",name:"New Private Window"},{id:"new-window",name:"New Window"}]},
        {id:"files.desktop",name:"Files",actions:[{id:"new-window",name:"New Window"}]},
        {id:"web-browser.desktop",name:"Web Browser"}, {id:"terminal.desktop",name:"Terminal"}
    ]}) }'''),
})
module("Quickshell.Io", {
    "Process": (False, "QtObject { property var stdout; property bool running; signal exited(int code, int status) }"),
    "SplitParser": (False, "QtObject { signal read(string data) }"),
    "StdioCollector": (False, "QtObject { property bool waitForEnd; property string text; signal streamFinished() }"),
})
module("qs.services", {
    "TestMode": (True, "QtObject { property bool isActive: false; function fixturePath(kind) { return ''; } function loadFixtureSync(path) { return []; } }"),
    "LauncherUsage": (True, "QtObject { function metricsFor(node) { return {count:0,lastUsedDaysAgo:9999}; } }"),
    "NetworkService": (True, 'QtObject { property bool wifiAvailable: true; property bool wifiEnabled: true; property bool wifiHardwareEnabled:true; property string connectedSsid; property bool hasWiredConnection; property var connectedNetwork; property string iconName:"network-wireless"; property var networks:[]; property bool scanning; property bool busy }'),
    "VpnService": (True, '''QtObject { property bool connected; property bool connecting; property bool requested: connected || connecting; property string country; property var destinations:[
        {name:"Fastest",value:null,kind:"fastest"}, {name:"Germany",value:"Germany",kind:"country"},
        {name:"Sweden",value:"Sweden",kind:"country"}] }'''),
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

tests = dest / "tests"
tests.mkdir()
fixture = source / "tests/intent-audit"
controller = (source / "LauncherController.qml").read_text()
production_policies = "\n".join(line for line in controller.splitlines() if re.match(r"    P\.\w+ \{", line))
assert production_policies
(tests / "tst_intent.qml").write_text((fixture / "IntentProbe.qml.in").read_text().replace("// @POLICIES@", production_policies))
shutil.copy(fixture / "cases.json", tests)
