import QtQuick
import QtQuick.Layouts
import qs.services
import qs.components

ColumnLayout {
    id: root

    required property var country
    property var tabSwipeTarget: null
    property string selectedId: ""
    readonly property var destinations: directory.cities.map(city => ({
        id: root.country.id,
        rowId: "city-" + city,
        kind: "city",
        city,
        label: city.replace(/_/g, " "),
        countryLabel: root.country.label
    }))
    signal locationSelected(var destination)

    spacing: Config.spacing.xs

    VpnCityDirectory {
        id: directory
        country: root.country.value
    }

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
        visible: directory.state !== "ready"

        Text {
            objectName: "vpnCityLoadState"
            Layout.fillWidth: true
            text: directory.state === "loading" ? qsTr("Loading cities…") : qsTr("Couldn't load cities")
            color: Config.styling.text1
            font.pixelSize: 12
        }

        SmallButton {
            visible: directory.state === "error"
            text: qsTr("Retry")
            onClicked: directory.load()
        }
    }

    VpnDestinationList {
        Layout.fillWidth: true
        visible: directory.state === "ready"
        selectedId: root.selectedId
        matches: root.destinations
        emptyText: qsTr("No cities listed for this country")
        tabSwipeTarget: root.tabSwipeTarget
        onDestinationSelected: destination => root.locationSelected(destination)
    }
}
