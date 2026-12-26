pragma ComponentBehavior: Bound

import QtQuick
import Quickshell.Services.Notifications
import Quickshell.Services.Mpris
import qs.services
import "services/domains" as Model
import "media" as Media
import "plugins/network" as Network
import "plugins/vpn" as Vpn
import "plugins/bluetooth" as Bluetooth
import "plugins/audio" as Audio
import "plugins/notifications" as Notifications
import "plugins/power" as Power
import "plugins/stats" as Stats

Model.FeatureSet {
    id: fixture

    enum Scenario { Healthy, Busy, Offline }
    property int scenario: MockFeatureSet.Healthy
    readonly property bool offline: scenario === MockFeatureSet.Offline
    readonly property bool busy: scenario === MockFeatureSet.Busy
    property var intents: []
    function record(action, value) { intents = intents.concat([{ action, value }]); return true; }

    readonly property Network.NetworkDomain network: Network.NetworkDomain {
        backend: networkPort
        interfaceBackend: addressPort
        trafficBackend: statsPort
        links: [fixture.vpn]
    }
    readonly property Vpn.VpnDomain vpn: Vpn.VpnDomain {
        backend: vpnPort
        cityLookupComponent: Component {
            Item {
                property string country: ""
                readonly property string state: "ready"
                readonly property var cities: ["Berlin", "Frankfurt"]
                function load() {}
            }
        }
    }

    readonly property Bluetooth.BluetoothDomain bluetooth: Bluetooth.BluetoothDomain { backend: bluetoothPort }
    readonly property Audio.AudioDomain audio: Audio.AudioDomain { audioBackend: audioPort; mediaBackend: playbackPort }
    readonly property Notifications.NotificationsDomain notifications: Notifications.NotificationsDomain { backend: inboxPort }
    readonly property Power.EnergyDomain energy: Power.EnergyDomain {
        powerBackend: powerPort
        brightnessBackend: brightnessPort
        keyboardBacklightBackend: keyboardBacklightPort
        historyBackend: statsPort
    }
    readonly property Stats.StatsDomain stats: Stats.StatsDomain { backend: statsPort }
    added: [
        Model.Feature {
            domain: fixture.network.wifi
            tiles: [fixture.network.wifi].concat(fixture.network.links)
            barIcon: Component { Network.NetworkIcon { networkState: fixture.network } }
            page: Component { Network.NetworkPage { networkState: fixture.network } }
        },
        Model.Feature {
            domain: fixture.bluetooth
            barIcon: Component { Bluetooth.BluetoothIcon { domain: fixture.bluetooth } }
            page: Component { Bluetooth.BluetoothPage { domain: fixture.bluetooth } }
        },
        Model.Feature {
            domain: fixture.audio
            barIcon: Component { Audio.AudioIcon { domain: fixture.audio } }
            page: Component { Audio.AudioPage { domain: fixture.audio } }
            overview: Component { Audio.AudioOverview { domain: fixture.audio } }
        },
        Model.Feature {
            domain: fixture.notifications
            barIcon: Component { Notifications.NotificationIcon { domain: fixture.notifications } }
            page: Component { Notifications.NotificationsPage { domain: fixture.notifications } }
        },
        Model.Feature {
            domain: fixture.energy
            barIcon: Component { Power.EnergyIcon { domain: fixture.energy } }
            barIconShown: fixture.energy.hasBattery
            page: Component { Power.EnergyPage { domain: fixture.energy } }
            overview: Component { Power.PowerOverview { domain: fixture.energy.brightness } }
            overviewShown: fixture.energy.brightness.available
        },
        Model.Feature {
            domain: fixture.stats
            barIcon: Component { Stats.StatsIcon { domain: fixture.stats } }
            page: Component { Stats.StatsPage { domain: fixture.stats } }
        }
    ]
    readonly property var actions: [networkActions, audioActions, notificationActions, brightnessActions, powerActions]
    readonly property var networkActions: Network.NetworkActions { network: fixture.network; allowScans: false }
    readonly property var audioActions: Audio.AudioActions { audio: fixture.audio }
    readonly property var notificationActions: Notifications.NotificationActions { notifications: fixture.notifications }
    readonly property var brightnessActions: Power.BrightnessActions { brightness: fixture.energy.brightness }
    readonly property var powerActions: Power.PowerActions { energy: fixture.energy }

    property QtObject networkPort: QtObject {
        readonly property bool networkingEnabled: true
        readonly property bool wifiHardwareEnabled: !fixture.offline
        property bool wifiEnabled: !fixture.offline
        readonly property bool wifiAvailable: wifiHardwareEnabled && wifiEnabled
        readonly property bool hasWiredConnection: false
        readonly property string wiredDeviceName: ""
        readonly property bool scanning: fixture.busy
        property bool connecting: false
        readonly property bool busy: scanning || connecting
        readonly property bool connected: wifiAvailable && !fixture.busy
        readonly property string connectedSsid: connected ? "Studio" : ""
        readonly property string connectivity: connected ? "full" : "none"
        readonly property string wifiStatusIconName: connected ? "network-wireless-signal-excellent-symbolic" : "network-wireless-offline-symbolic"
        readonly property string iconName: wifiStatusIconName
        readonly property var connectedNetwork: connected ? networks[0] : null
        readonly property string currentOperationKind: scanning ? "scan" : ""
        readonly property string currentOperationLastError: ""
        readonly property string currentOperationTarget: ""
        property var scanResults: null
        property bool submittedExpectedDraft: false
        readonly property var networks: wifiAvailable ? (scanResults ?? [
            {id:"studio", ssid:"Studio", connected, security:"WPA2", strength:87, signalStrength:0.87, frequency:5180},
            {id:"library", ssid:"Library", connected:false, security:"WPA3", strength:72, signalStrength:0.72, frequency:5240},
            {id:"guest", ssid:"Guest", connected:false, security:"Open", strength:45, signalStrength:0.45, frequency:2412}
        ]) : []
        function setWifiEnabled(value) { return fixture.record("wifi", value); }
        function setNetworkingEnabled(value) { return fixture.record("networking", value); }
        function connectToNetwork(ssid, password) {
            submittedExpectedDraft = password === "abc";
            return fixture.record("connectWiFi", ssid);
        }
        function connectNetwork(id, options) { return fixture.record("connectWiFi", id); }
        function disconnectWifi() { return fixture.record("disconnectWiFi", ""); }
        function disconnectWired() { return fixture.record("disconnectWired", ""); }
        function rescan(callback) { return fixture.record("scanWiFi", ""); }
        function executePayload(payload) { return fixture.record("networkCommand", payload.op); }
        function networkKey(entry) { return entry?.id || ""; }
        function isOpenNetwork(entry) { return entry?.security === "Open"; }
        function securityNeedsPsk(security) { return /^WPA/.test(security); }
        function securityLabel(entry) { return entry?.security || ""; }
        function connectivityLabel(value) { return value === "full" ? "Internet available" : "Disconnected"; }
        function wifiIconName(entry) { return entry?.connected ? iconName : "network-wireless-symbolic"; }
        function wifiChannel(frequency) { return frequency >= 5000 ? (frequency - 5000) / 5 : (frequency - 2407) / 5; }
        function wifiBand(frequency) { return frequency >= 5000 ? "5 GHz" : "2.4 GHz"; }
    }

    property QtObject addressPort: QtObject {
        readonly property int revision: fixture.scenario
        readonly property string lastError: ""
        function activeInterface() { return fixture.offline ? null : {name:"wlan0", mac:"02:00:00:00:00:12", state:"UP", mtu:1500, ipv4:["192.0.2.10"], ipv6:[]}; }
        function formatAddresses(values) { return (values || []).join(", "); }
    }

    property QtObject vpnPort: QtObject {
        readonly property bool available: true
        readonly property bool managed: false
        readonly property bool busy: fixture.busy
        readonly property bool connected: !fixture.offline && !fixture.busy
        readonly property bool connecting: fixture.busy
        readonly property bool requested: connected || connecting
        readonly property bool needsSignIn: false
        readonly property bool onDedicatedIp: false
        readonly property string providerName: "NordVPN"
        readonly property string city: connected ? "Berlin" : ""
        readonly property string country: connected ? "Germany" : ""
        readonly property string server: connected ? "de123" : ""
        readonly property string location: connected ? "Berlin, Germany" : ""
        readonly property string technology: "NordLynx"
        readonly property string protocol: "UDP"
        readonly property string iconName: connected ? "network-vpn-symbolic" : "network-vpn-disconnected-symbolic"
        readonly property color iconColor: connected ? Config.styling.good : Config.styling.warning
        readonly property string statusText: connected ? "Connected" : connecting ? "Connecting…" : "Not connected"
        readonly property string statusDetail: ""
        readonly property string currentOperationKind: connecting ? "connect" : ""
        readonly property string currentOperationTarget: connecting ? "Germany" : ""
        readonly property string currentOperationLastError: fixture.offline ? "Connection timed out" : ""
        readonly property var destinations: [
            {id:"fastest", value:"fastest", kind:"fastest", label:"Fastest server", subtext:""},
            {id:"country-Germany", value:"Germany", kind:"country", name:"Germany", label:"Germany", subtext:"Europe"}
        ]
        function connect(destination, city) { return fixture.record("vpnConnect", destination); }
        function disconnect() { return fixture.record("vpnDisconnect", ""); }
        function toggle() { return fixture.record("vpnToggle", ""); }
        function signIn() { return fixture.record("vpnSignIn", ""); }
        function executePayload(payload) { return fixture.record("vpnCommand", payload.op); }
    }

    property Component bluetoothFixtureDevice: Component {
        QtObject {
            required property string address
            required property string deviceName
            property string icon: "audio-headphones-symbolic"
            property bool paired: false
            property bool pairing: false
            property bool connected: false
            property bool bonded: false
            property bool trusted: false
            property bool wakeAllowed: false
            property bool blocked: false
            property bool batteryAvailable: false
            property real battery: 0
            property var adapter: null
        }
    }

    function makeBluetoothDevice(address, name, paired) {
        return bluetoothFixtureDevice.createObject(fixture, { address, deviceName: name, paired, icon: paired ? "audio-headphones-symbolic" : "input-keyboard-symbolic" });
    }

    property QtObject bluetoothPort: QtObject {
        readonly property bool available: !fixture.offline
        readonly property bool blocked: false
        readonly property bool enabled: available
        readonly property bool scanning: fixture.busy
        readonly property int _revision: fixture.scenario
        property var suppliedDevices: null
        readonly property var devices: suppliedDevices ?? (available ? [{
            address:"02:00:00:00:00:11", deviceName:"Studio headphones", icon:"audio-headphones-symbolic",
            paired:true, connected:!fixture.busy, batteryAvailable:true, battery:0.68, trusted:true
        }] : [])
        readonly property var connectedDevices: devices.filter(device => device.connected)
        readonly property int connectedCount: connectedDevices.length
        readonly property string state: !available ? "unavailable" : connectedCount ? "connected" : "enabled"
        readonly property string iconName: available ? "bluetooth-symbolic" : "bluetooth-disabled-symbolic"
        readonly property color iconColor: available ? Config.styling.bluetooth : Config.styling.critical
        function deviceKey(device) { return device?.address || ""; }
        function displayName(device) { return device?.deviceName || ""; }
        function launcherOperation(device) { return null; }
        function deviceTypeLabel(device) { return "Headphones"; }
        function batteryLabel(device) { return Math.round((device.battery || 0) * 100) + "%"; }
        function deviceStatusLabel(device) { return device.connected ? "Connected" : "Paired"; }
        function setEnabled(value) { return fixture.record("bluetooth", value); }
        function scan(value) { return fixture.record("bluetoothScan", value); }
        function connectDevice(device) { return fixture.record("bluetoothConnect", deviceKey(device)); }
        function disconnectDevice(device) { return fixture.record("bluetoothDisconnect", deviceKey(device)); }
        function pairOrCancelDevice(device) {
            return fixture.record(device.pairing ? "bluetoothCancelPair" : "bluetoothPair", deviceKey(device));
        }
        function forgetDevice(device) { return fixture.record("bluetoothForget", deviceKey(device)); }
        function toggleTrusted(device) { return fixture.record("bluetoothTrust", deviceKey(device)); }
        function executePayload(payload) { return fixture.record("bluetoothCommand", payload.op); }
    }

    property QtObject inboxPort: QtObject {
        readonly property bool doNotDisturbEnabled: fixture.busy
        readonly property string iconName: doNotDisturbEnabled ? "notifications-disabled-symbolic" : "notifications-symbolic"
        readonly property var notifications: fixture.offline ? [] : [
            {id:24, appName:"Files", summary:"Export complete", body:"The notebook PDF is ready.", urgency:NotificationUrgency.Normal, actions:[]},
            {id:25, appName:"Backup", summary:"Backup delayed", body:"External drive is unavailable.",
                urgency:fixture.busy ? NotificationUrgency.Critical : NotificationUrgency.Low, actions:[]}
        ]
        readonly property int count: notifications.length
        readonly property int criticalCount: notifications.filter(notice => notice.urgency === NotificationUrgency.Critical).length
        readonly property bool hasCritical: criticalCount > 0
        readonly property string badgeText: count ? String(count) : ""
        function clearAll() { return fixture.record("clearNotifications", count); }
        function dismiss(notice) { return fixture.record("dismiss", notice.id); }
        function presentationActions(notice) { return notice.actions || []; }
        function imageSource(notice) { return ""; }
        function urgencyColor(notice) { return notice.urgency === NotificationUrgency.Critical ? Config.styling.critical : Config.styling.text1; }
        function renderBody(body) { return body; }
        function invokeAction(notice, action, window) { return fixture.record("notificationAction", notice.id); }
        function setDoNotDisturb(value) { return fixture.record("dnd", value); }
        function executePayload(payload) { return fixture.record("notificationCommand", payload.op); }
    }

    property QtObject audioPort: QtObject {
        property int outputVolume: 64
        property int streamVolume: 42
        property bool headsetPresent: true
        property bool extraOutputPresent: false
        property bool outputsReordered: false
        property int observedStreamOutput: 1
        readonly property bool outputMuted: fixture.busy
        readonly property int _revision: fixture.scenario
        property bool useHeadsetAsDefault: false
        readonly property QtObject speakers: QtObject { property var audio: ({}) }
        readonly property QtObject headset: QtObject { property var audio: ({}) }
        readonly property QtObject defaultSink: fixture.offline ? null : (useHeadsetAsDefault ? headset : speakers)
        readonly property string outputDeviceName: fixture.offline ? "" : "Speakers"
        readonly property color outputIconColor: outputMuted ? Config.styling.text2 : Config.colors.blue
        readonly property string outputIconName: outputMuted || fixture.offline ? "audio-volume-muted-symbolic" : "audio-volume-high-symbolic"
        readonly property var outputEntries: {
            if (fixture.offline) return [];
            const browser = {id:11,name:"Browser",targetId:observedStreamOutput,
                targetName:observedStreamOutput === 2 ? "USB headset" : "Speakers",
                defaultTarget:observedStreamOutput === 1, muted:false, volume:streamVolume,
                iconName:"web-browser-symbolic",iconColor:Config.colors.blue};
            const speakers = {id:1, name:"Speakers", default:true, raw:{}, muted:outputMuted, volume:outputVolume,
                iconName:outputIconName, iconColor:outputIconColor, streams:observedStreamOutput === 1 ? [browser] : []};
            const headset = {id:2, name:"USB headset",default:false,raw:{},muted:false,volume:36,
                iconName:"audio-headphones-symbolic",iconColor:Config.colors.blue,streams:observedStreamOutput === 2 ? [browser] : []};
            const hdmi = {id:4, name:"HDMI monitor",default:false,raw:{},muted:false,volume:60,
                iconName:"audio-speakers-symbolic",iconColor:Config.colors.blue,streams:[]};
            return (outputsReordered ? [headset, hdmi, speakers] : [speakers, headset, hdmi])
                .filter(entry => (entry !== headset || headsetPresent) && (entry !== hdmi || extraOutputPresent));
        }
        readonly property var inputEntries: fixture.offline ? [] : [
            {id:3,name:"Microphone",default:true,raw:{},muted:false,volume:53,iconName:"audio-input-microphone-symbolic",iconColor:Config.colors.blue}
        ]
        function setOutputVolume(value) { return fixture.record("volume", value); }
        function toggleOutputMute() { return fixture.record("mute", "output"); }
        function setDefaultInput(id) { return fixture.record("defaultInput", id); }
        function setDefaultOutput(id) { return fixture.record("defaultOutput", id); }
        function toggleMuteById(id) { return fixture.record("mute", id); }
        function setVolumeById(id, value) { return fixture.record("volume", value); }
        function moveStreamTo(stream, sink) { return fixture.record("moveStream", sink); }
        function levelColor(available, muted, volume) { return muted ? Config.styling.text2 : Config.colors.blue; }
        function isAudioControl(control) { return !!control && control.target === "audio"; }
        function nodeForControl(control) { return null; }
        function nodeIcon(node) { return outputIconName; }
        function streamEntriesForOutput(id) { return outputEntries.find(item => item.id === id)?.streams || []; }
        function volumePercentById(id) { return outputVolume; }
        function executePayload(payload) { return fixture.record("audioCommand", payload.op); }
    }

    property QtObject playbackPort: QtObject {
        property bool secondPresent: false
        property bool secondFirst: false
        property bool firstRestarted: false
        readonly property Media.PlayerState first: firstRestarted ? replacement : player
        readonly property var players: fixture.offline ? [] : !secondPresent ? [first]
            : secondFirst ? [secondary, first] : [first, secondary]
        readonly property Media.PlayerState primary: fixture.offline ? null : first

        component FixturePlayer: Media.PlayerState {
            id: playerState
            required property string busName
            required property string name
            property bool playingInitially: false
            source: QtObject {
                readonly property string dbusName: playerState.busName
                property bool isPlaying: playerState.playingInitially
                readonly property string trackTitle: playerState.name
                readonly property string trackArtist: "Tycho"
                readonly property bool canControl: true
                readonly property bool canTogglePlaying: true
                readonly property bool canGoPrevious: true
                readonly property bool canGoNext: true
                readonly property bool lengthSupported: true
                readonly property bool positionSupported: true
                readonly property bool canSeek: true
                property real position: 72
                readonly property real length: 315
                readonly property int uniqueId: 1
                readonly property int playbackState: isPlaying ? MprisPlaybackState.Playing : MprisPlaybackState.Paused
                function togglePlaying() { fixture.record("playPause", isPlaying); isPlaying = !isPlaying; }
                function previous() { fixture.record("previous", ""); }
                function next() { fixture.record("next", ""); }
                function stop() { fixture.record("stop", ""); }
            }
        }

        readonly property Media.PlayerState model: FixturePlayer {
            id: player
            busName: "org.mpris.MediaPlayer2.primary"
            name: "A Walk"
            playingInitially: !fixture.busy
        }
        readonly property Media.PlayerState replacementModel: FixturePlayer {
            id: replacement
            busName: "org.mpris.MediaPlayer2.primary"
            name: "New session"
        }
        readonly property Media.PlayerState secondaryModel: FixturePlayer {
            id: secondary
            busName: "org.mpris.MediaPlayer2.secondary"
            name: "Second player"
        }
    }

    property QtObject brightnessPort: QtObject {
        readonly property bool available: !fixture.offline
        property real percent: 60
        readonly property color iconColor: Config.colors.yellow
        readonly property string iconName: "display-brightness-high-symbolic"
        function setPercent(value) { return fixture.record("brightness", value); }
        function executePayload(payload) { return fixture.record("brightnessCommand", payload.op); }
    }

    property QtObject keyboardBacklightPort: QtObject {
        readonly property bool available: !fixture.offline
        property bool isToggle: false
        property int maxValue: 3
        property int value: 2
        readonly property color iconColor: value > 0 ? Config.colors.yellow : Config.styling.text1
        readonly property string iconName: value <= 0 ? "keyboard-brightness-off-symbolic"
            : value <= Math.ceil(maxValue / 2) ? "keyboard-brightness-medium-symbolic"
            : "keyboard-brightness-high-symbolic"
        function setValue(next) { return fixture.record("keyboardBacklight", next); }
        function setEnabled(enabled) { return fixture.record("keyboardBacklight", enabled ? maxValue : 0); }
    }

    property QtObject powerPort: QtObject {
        readonly property bool hasBattery: !fixture.offline
        readonly property real batteryPercent: fixture.busy ? 14 : 76
        readonly property bool charging: false
        readonly property bool onBattery: hasBattery
        readonly property int timeToFull: 0
        readonly property int timeToEmpty: fixture.busy ? 1840 : 16920
        readonly property int profile: fixture.busy ? 0 : 1
        readonly property var profiles: [0,1,2]
        readonly property string iconName: fixture.busy ? "battery-level-10-symbolic" : "battery-level-80-symbolic"
        readonly property color iconColor: fixture.busy ? Config.styling.critical : Config.styling.good
        function profileLabel(value) { return ["Power Saver","Balanced","Performance"][value] || ""; }
        function profileIconName(value) { return ["power-profile-power-saver-symbolic","power-profile-balanced-symbolic","power-profile-performance-symbolic"][value] || ""; }
        function profileColor(value) { return [Config.colors.green,Config.colors.blue,Config.colors.peach][value] || Config.styling.text1; }
        function profileIndex(value) { return value; }
        function profileFromIndex(index) { return Math.round(index); }
        function setProfile(value) { return fixture.record("powerProfile", value); }
        function executePayload(payload) { return fixture.record("powerCommand", payload.op); }
        function formatDuration(seconds, prefix) { return seconds > 0 ? prefix + Math.floor(seconds/60) + "m" : ""; }
    }

    property QtObject statsPort: QtObject {
        readonly property bool cpuSampleReady: !fixture.offline
        readonly property real cpuPercent: fixture.busy ? 93 : 34
        readonly property var cpuCorePercents: fixture.offline ? [] : [30, 43, 26, 37]
        readonly property int cpuRevision: fixture.scenario
        readonly property int graphRevision: fixture.scenario
        readonly property bool cpuHistoryAvailable: false
        readonly property bool memorySampleReady: !fixture.offline
        readonly property real memoryPercent: fixture.busy ? 86 : 42
        readonly property int memoryUsedMiB: Math.round(memoryPercent * 163.84)
        readonly property int memoryTotalMiB: 16384
        readonly property real swapPercent: 0
        readonly property int swapUsedMiB: 0
        readonly property int swapTotalMiB: 0
        readonly property bool memoryHistoryAvailable: false
        readonly property bool gpuAvailable: false
        readonly property string gpuName: ""
        readonly property real gpuUtilPercent: 0
        readonly property real gpuVramPercent: 0
        readonly property real gpuVramTotalMiB: 0
        readonly property real gpuVramUsedMiB: 0
        readonly property bool gpuHistoryAvailable: false
        readonly property var diskPartitions: []
        readonly property real rootDiskPercent: 47
        readonly property bool physicalRatesAvailable: !fixture.offline
        readonly property string primaryInterface: fixture.offline ? "" : "wlan0"
        readonly property real rxBytesPerSecond: 421700
        readonly property real txBytesPerSecond: 33560
        readonly property bool vpnRatesAvailable: !fixture.offline && !fixture.busy
        readonly property real vpnRxBytesPerSecond: 103220
        readonly property real vpnTxBytesPerSecond: 16400
        readonly property string iconName: "utilities-system-monitor-symbolic"
        readonly property string statusText: "CPU " + cpuPercent + "% · RAM " + memoryPercent + "%"
        function calculateCpuGraphSeries() { return []; }
        function calculateMemoryGraphSeries() { return []; }
        function calculateGpuGraphSeries() { return []; }
        function calculateBatteryGraphSeries() { return []; }
    }
}
