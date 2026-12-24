pragma ComponentBehavior: Bound

import QtQuick
import qs.services

DashboardDomain {
    property bool available: true
    property bool muted: false
    property bool hasMuteControl: false
    property bool commitOnRelease: false
    property real value: 0
    // Optional identity for a control whose endpoint can change in place.
    property var adjustmentTarget: null
    signal valueModified(real value)
    signal muteRequested
}
