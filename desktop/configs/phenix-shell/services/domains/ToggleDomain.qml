pragma ComponentBehavior: Bound

import QtQuick
import qs.services

DashboardDomain {
    property bool checked: false
    property bool switchAvailable: true
    property string switchLabel: label
    signal toggleRequested(bool checked)
}
