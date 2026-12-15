import QtQuick
import qs.services

DashboardIconButton {
    id: root
    objectName: "dashboardRowDisclosure"

    required property bool detailed
    required property bool forcedDetailed
    required property bool localDetailed
    property bool available: true
    property string subject: qsTr("component")

    signal toggleRequested()

    enabled: !root.forcedDetailed
    visible: root.available && !root.forcedDetailed
    implicitWidth: root.available && !root.forcedDetailed ? 24 : 0
    implicitHeight: implicitWidth
    iconName: root.detailed ? "go-up-symbolic" : "go-down-symbolic"
    fallbackIconName: iconName
    iconColor: root.localDetailed
        ? Config.styling.primaryAccent
        : (hovered && enabled ? Config.styling.text0 : Config.styling.text2)
    backgroundColor: hovered && enabled ? Config.styling.bg3 : "transparent"
    fillOnHover: true
    indicatorOnHover: false
    active: false
    accessibleName: root.localDetailed
        ? qsTr("Hide details for %1").arg(root.subject)
        : qsTr("Show details for %1").arg(root.subject)
    toolTipText: accessibleName

    onClicked: root.toggleRequested()
}
