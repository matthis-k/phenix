import QtQuick
import QtQuick.Layouts
import qs.services
import qs.components

ColumnLayout {
    id: root

    required property var matches
    property string selectedId: ""
    property var tabSwipeTarget: null
    property string emptyText: qsTr("No matching destinations")
    signal destinationSelected(var destination)
    signal browseCountry(var destination)

    spacing: Config.spacing.xs

    DashboardScrollArea {
        Layout.fillWidth: true
        Layout.preferredHeight: Math.min(140, root.matches.length * 33)
        visible: root.matches.length > 0
        contentSpacing: 3
        tabSwipeTarget: root.tabSwipeTarget

        Repeater {
            model: root.matches

            delegate: DashboardListRow {
                required property var modelData
                readonly property bool current: root.selectedId.toLowerCase() === (modelData.rowId || modelData.id).toLowerCase()
                objectName: "vpnDestination:" + (modelData.rowId || modelData.id)
                minimumRowHeight: 30
                verticalPadding: 2
                titleSize: 13
                statusSize: 11
                title: modelData.label
                status: current ? qsTr("Selected") : modelData.kind === "group" ? qsTr("Group") : ""
                statusColor: current ? Config.colors.blue : Config.styling.text1
                active: current
                accessibleName: modelData.label
                accessory: modelData.kind === "country" ? cityButton : null
                Component {
                    id: cityButton
                    SmallButton {
                        objectName: "vpnCities:" + modelData.id
                        text: qsTr("Cities ›")
                        accessibleName: qsTr("Browse cities in %1").arg(modelData.label)
                        onClicked: root.browseCountry(modelData)
                    }
                }
                onClicked: root.destinationSelected(modelData)
            }
        }
    }

    Text {
        Layout.fillWidth: true
        objectName: "vpnNoResults"
        visible: root.matches.length === 0
        text: root.emptyText
        color: Config.styling.text1
        font.pixelSize: 12
    }
}
