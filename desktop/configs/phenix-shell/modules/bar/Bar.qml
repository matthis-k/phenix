import QtQuick
import QtQuick.Layouts
import qs.animations as Animations
import qs.services

Rectangle {
    id: root
    property var screenState
    anchors.fill: parent
    color: Config.styling.bg0

    readonly property real rightStatusWidth: right.width
    readonly property bool rightExpanded: !!screenState && screenState.barExpandedForDashboard
    readonly property int transitionMs: screenState
        ? screenState.dashboardTransitionMs
        : 0

    RowLayout {
        id: left
        anchors {
            top: parent.top
            bottom: parent.bottom
            left: parent.left
        }
        HyprlandWidget {}
    }

    RowLayout {
        id: center
        anchors {
            top: parent.top
            bottom: parent.bottom
            horizontalCenter: parent.horizontalCenter
        }
        Clock { format: "HH:mm" }
    }

    TrayIndicator {
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        anchors.right: right.left
        width: implicitWidth
        availableWidth: Math.max(0, right.x - (center.x + center.width) - Config.spacing.xs)
        screenState: root.screenState
    }

    StatusStrip {
        id: right
        objectName: "statusIconGroup"
        anchors {
            top: parent.top
            bottom: parent.bottom
            right: parent.right
        }
        width: root.rightExpanded ? root.screenState.dashboardWidth : implicitWidth
        requestedStyle: Config.bar.statusIndicatorStyle
        shapeRadius: Config.styling.shapeRadius
        unit: Config.spacing.unit
        color: Config.styling.bg3
        clip: true

        Animations.PanelBehavior on width {
            duration: root.transitionMs
        }

        NetworkIcon {
            screenState: root.screenState
            leadingEdge: true
            stripRadius: right.radius
            indicatorStyle: right.effectiveStyle
        }

        BluetoothIcon    { screenState: root.screenState; indicatorStyle: right.effectiveStyle }
        AudioIcon        { screenState: root.screenState; indicatorStyle: right.effectiveStyle }
        NotificationIcon { screenState: root.screenState; indicatorStyle: right.effectiveStyle }
        EnergyIcon       { screenState: root.screenState; indicatorStyle: right.effectiveStyle }
        StatsIcon        { screenState: root.screenState; indicatorStyle: right.effectiveStyle }

        OverviewIcon {
            screenState: root.screenState
            trailingEdge: true
            stripRadius: right.radius
            indicatorStyle: right.effectiveStyle
        }
    }
}
