import QtQuick
import QtQuick.Layouts

import qs.services
import qs.components

DashboardSection {
    id: root

    property QtObject interactionState: null
    property var networks: []
    property int contentWidth: 320
    property int itemSpacing: Config.spacing.itemStack
    property int rowHeight: 36
    property int iconSlotWidth: 28
    property int itemIconSize: 22
    property int itemTextSize: 16
    property int itemSubtextSize: 12
    property int iconTextGap: Config.spacing.rowContentGap
    property int horizontalPadding: Config.spacing.rowInset
    property int verticalPadding: Config.spacing.itemStack
    property var tabSwipeTarget: null

    function revealFirstNetwork() {
        const flickable = networkScroll.contentItem;
        if (flickable)
            flickable.contentY = flickable.originY;
    }

    Layout.fillWidth: true
    Layout.fillHeight: true
    Layout.minimumHeight: 120
    Layout.preferredHeight: 120
    fillBodyHeight: true
    title: qsTr("Available networks")
    headerAccessory: Component {
        DashboardIconButton {
            enabled: NetworkService.wifiEnabled
            iconName: "view-refresh-symbolic"
            fallbackIconName: "view-refresh-symbolic"
            accessibleName: qsTr("Rescan Wi-Fi networks")
            onClicked: NetworkService.rescan()
        }
    }

    DashboardScrollArea {
        id: networkScroll
        Layout.fillWidth: true
        Layout.fillHeight: true
        contentSpacing: root.itemSpacing
        tabSwipeTarget: root.tabSwipeTarget

        Repeater {
            model: root.networks

            delegate: NetworkRow {
                required property var modelData
                Layout.fillWidth: true
                network: modelData
                interactionState: root.interactionState
                contentWidth: root.contentWidth
                itemSpacing: root.itemSpacing
                rowHeight: root.rowHeight
                iconSlotWidth: root.iconSlotWidth
                itemIconSize: root.itemIconSize
                itemTextSize: root.itemTextSize
                itemSubtextSize: root.itemSubtextSize
                iconTextGap: root.iconTextGap
                horizontalPadding: root.horizontalPadding
                verticalPadding: root.verticalPadding
            }
        }

        Text {
            visible: root.networks.length === 0
            text: NetworkService.scanning
                ? qsTr("Scanning for Wi-Fi networks…")
                : qsTr("No Wi-Fi networks found")
            color: Config.styling.text2
            font.pixelSize: 12
        }
    }
}
