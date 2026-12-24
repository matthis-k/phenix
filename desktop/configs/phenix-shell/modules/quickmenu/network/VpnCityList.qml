import QtQuick
import QtQuick.Layouts
import qs.services
import qs.components

SemanticColumn {
    id: root

    required property var country
    required property var directory
    property var tabSwipeTarget: null
    property string selectedId: ""
    readonly property var destinations: (directory?.cities ?? []).map(city => ({
        id: root.country.id,
        rowId: "city-" + city,
        kind: "city",
        city,
        label: city.replace(/_/g, " "),
        countryLabel: root.country.label
    }))
    signal locationSelected(var destination)


    DashboardListRow {
        objectName: "vpnFastestInCountry"
        title: qsTr("Fastest in %1").arg(root.country.label)
        iconName: "network-vpn-symbolic"
        minimumRowHeight: 34
        titleSize: 13
        onClicked: root.locationSelected(root.country)
    }

    RowLayout {
        Layout.fillWidth: true
        visible: (root.directory?.state ?? "loading") !== "ready"

        SemanticLabel {
            role: SemanticLabel.Supporting
            objectName: "vpnCityLoadState"
            Layout.fillWidth: true
            text: (root.directory?.state ?? "loading") === "loading" ? qsTr("Loading cities…") : qsTr("Couldn't load cities")
        }

        SmallButton {
            visible: (root.directory?.state ?? "loading") === "error"
            text: qsTr("Retry")
            onClicked: root.directory?.load()
        }
    }

    VpnDestinationList {
        Layout.fillWidth: true
        visible: (root.directory?.state ?? "loading") === "ready"
        selectedId: root.selectedId
        matches: root.destinations
        emptyText: qsTr("No cities listed for this country")
        tabSwipeTarget: root.tabSwipeTarget
        onDestinationSelected: destination => root.locationSelected(destination)
    }
}
