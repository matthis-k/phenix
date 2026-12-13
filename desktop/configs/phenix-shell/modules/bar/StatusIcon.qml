import QtQuick
import QtQuick.Layouts
import qs.animations as Animations
import qs.services
import qs.components

InteractiveButton {
    id: root
    objectName: tabName !== "" ? "barStatus:" + tabName : ""
    property var screenState
    readonly property bool active: screenState ? screenState.isIndicatorActive(tabName) : false
    property bool leadingEdge: false
    property bool trailingEdge: false
    property int stripRadius: 0
    property string indicatorStyle: "underline"
    property string tabName: ""
    property string label: ""
    property string hoverStatus: ""
    property string iconName: "dialog-warning"
    // Only the built-in status strip uses these glyphs; tray apps keep their own icons.
    property string statusGlyph: ""
    readonly property var statusGlyphSource: statusGlyph
        ? Qt.resolvedUrl("../../assets/status/" + statusGlyph + ".svg") : undefined
    property string fallbackIconName: "dialog-warning"
    property color iconColor: DashboardPresentation.accentFor(tabName)
    property string badgeText: ""
    property color badgeColor: Config.styling.primaryAccent
    property alias smooth: statusIcon.smooth
    property alias mipmap: statusIcon.mipmap
    property string overlayIconName: ""
    property color overlayIconColor: Config.styling.text0
    property real overlayIconScale: 0.68

    readonly property int transitionMs: screenState
        ? screenState.dashboardTransitionMs
        : Config.motion.short

    implicitWidth: parent ? parent.height : 24
    implicitHeight: parent ? parent.height : 24
    Layout.fillWidth: true
    Layout.fillHeight: true
    // Status cells use the whole row. Default Button padding is for text labels.
    padding: 0
    // Scale glyphs only; cell chrome and hit targets stay anchored to the strip.
    scaleTarget: null

    accessibleName: root.label || root.tabName
    accessibleDescription: root.hoverStatus || (root.label === "" ? "" : qsTr("Open %1").arg(root.label))

    toolTipAbovePanel: true
    toolTipTitle: root.hoverStatus !== "" ? root.label : ""
    toolTipText: root.hoverStatus || root.label
    toolTipAccent: root.iconColor
    toolTipDelay: 420
    toolTipTimeout: 0

    scaleIcon: true
    iconScaleTarget: statusIcon
    hoveredScale: 1.0
    unhoveredScale: active ? 1.0 : 0.92

    Accessible.checkable: root.tabName !== ""
    Accessible.checked: root.active

    background: StatusCellChrome {
        open: root.active
        hovered: root.hovered
        pressed: root.down
        keyboardFocus: root.visualFocus
        indicatorStyle: root.indicatorStyle
        leadingEdge: root.leadingEdge
        trailingEdge: root.trailingEdge
        stripRadius: root.stripRadius
        inset: Config.spacing.unit
        accent: root.iconColor
        focusColor: Config.styling.primaryAccent
        hoverFill: Config.styling.bg4
        pressFill: Config.styling.bg5
    }

    contentItem: Item {
        implicitWidth: root.implicitWidth
        implicitHeight: root.implicitHeight

        Icon {
            id: statusIcon
            anchors.centerIn: parent
            iconName: root.iconName
            source: root.statusGlyphSource
            fallbackIconName: root.fallbackIconName
            color: root.iconColor
            implicitSize: Math.round(root.height * 0.7)

            Animations.ScaleBehavior on scale {
                duration: root.transitionMs > 0 ? Config.motion.micro : 0
            }
        }

        Badge {
            anchors.top: statusIcon.top
            anchors.right: statusIcon.right
            anchors.topMargin: -Config.spacing.xxs
            anchors.rightMargin: -Config.spacing.xxs
            text: root.badgeText
            badgeColor: root.badgeColor
        }

        Icon {
            anchors.bottom: statusIcon.bottom
            anchors.right: statusIcon.right
            anchors.bottomMargin: -3
            anchors.rightMargin: -6
            iconName: root.overlayIconName
            color: root.overlayIconColor
            implicitSize: statusIcon.implicitSize * root.overlayIconScale
            visible: root.overlayIconName !== ""
        }
    }

    onClicked: {
        if (!screenState || tabName === "")
            return;

        screenState.toggleDashboard(tabName);
    }
}
