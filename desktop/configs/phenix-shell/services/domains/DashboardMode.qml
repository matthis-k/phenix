import QtQml
import qs.services

QtObject {
    id: root

    readonly property string overviewMode: "overview"
    readonly property string detailedMode: "detailed"
    required property DashboardNavigation navigation
    readonly property var tabOrder: navigation.tabOrder

    property string mode: overviewMode
    readonly property bool detailed: mode === detailedMode

    // Keep the existing UI API, but the resolved color belongs to the domain.
    function accentFor(role) {
        return navigation.byRole[role]?.accent ?? Config.styling.text0;
    }

    function normalizeMode(value) {
        return String(value || "").toLowerCase() === root.detailedMode
            ? root.detailedMode
            : root.overviewMode;
    }

    function setMode(value) {
        root.mode = root.normalizeMode(value);
    }

    function toggle() {
        root.mode = root.detailed ? root.overviewMode : root.detailedMode;
    }
}
