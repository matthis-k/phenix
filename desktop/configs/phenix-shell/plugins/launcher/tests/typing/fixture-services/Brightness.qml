pragma Singleton
import QtQml
QtObject {
    property bool available: true
    property int percent: 42
    property int step: 5
    property var calls: []
    readonly property string accent: "#89b4fa"
    readonly property string iconName: "display-brightness-high-symbolic"
    function setPercent(value) {
        calls = calls.concat([Math.max(0, Math.min(100, Math.round(value)))]);
        percent = Math.max(0, Math.min(100, Math.round(value)));
        return true;
    }
}
