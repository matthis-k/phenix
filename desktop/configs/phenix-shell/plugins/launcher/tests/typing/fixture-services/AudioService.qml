pragma Singleton
import QtQml
QtObject {
    property var volumes: ({ stream: 50, speakers: 64 })
    property var volumeCalls: []
    property bool outputMuted: false
    property int outputVolume: 64
    readonly property string outputIconName: "audio-volume-high-symbolic"
    property int revision: 0
    function nodeForControl(control) {
        return { id: control.nodeId, audio: { muted: false, volume: volumePercentById(control.nodeId) / 100 } };
    }
    function nodeIcon(node) { return outputIconName; }
    function levelColor(available, muted, volume) { return "#89b4fa"; }
    function volumePercentById(id) { return volumes[id] === undefined ? 50 : volumes[id]; }
    function setVolumeById(id, percent) {
        const value = Math.max(0, Math.min(100, Math.round(percent)));
        volumes[id] = value;
        volumeCalls = volumeCalls.concat([{ id: id, value: value }]);
        return true;
    }
    function streamEntriesForOutput(id) { return []; }
    function executePayload(payload) { return true; }
}
