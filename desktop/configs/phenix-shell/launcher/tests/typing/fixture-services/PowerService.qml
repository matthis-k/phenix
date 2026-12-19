pragma Singleton
import QtQml
QtObject {
    property int profile: 1
    property var profileCalls: []
    readonly property string iconName: "power-profile-balanced-symbolic"
    readonly property string iconColor: "#89b4fa"
    function profileLabel(value) {
        return value === 0 ? "Power Saver" : value === 2 ? "Performance" : "Balanced";
    }
    function profileIconName(value) {
        return value === 0 ? "power-profile-power-saver-symbolic"
            : value === 2 ? "power-profile-performance-symbolic"
            : "power-profile-balanced-symbolic";
    }
    function profileColor(value) { return "#89b4fa"; }
    function profileIndex(value) { return Number(value); }
    function profileFromIndex(index) { return Math.max(0, Math.min(2, Math.round(index))); }
    function setProfile(value) {
        profileCalls = profileCalls.concat([value]);
        profile = Math.max(0, Math.min(2, Math.round(value)));
        return true;
    }
    function executePayload(payload) { return true; }
}
