import QtQuick
import QtQuick.Layouts
import "../../services/domains" as Model

import qs.services
import qs.components

DashboardPage {
    id: root
    required property Model.NotificationsDomain domain

    title: domain.pageTitle
    accentColor: domain.accent
    subtitle: domain.pageSubtitle
    fillHeight: true
    headerAccessory: Component {
        SemanticRow {

            Text {
                text: root.domain.switchLabel
                color: Config.styling.text1
                font.pixelSize: 12
                font.bold: true
            }

            DomainToggleSwitch {
                Accessible.name: root.domain.switchLabel
                accentColor: root.accentColor
                observedChecked: root.domain.checked
                onChangeRequested: requested => root.domain.toggleRequested(requested)
            }
        }
    }

    SemanticRow {
        visible: root.domain.count > 0
        Layout.fillWidth: true

        InfoRow {
            Layout.fillWidth: true
            iconName: root.domain.glyph
            iconColor: root.accentColor
            labelColor: iconColor
            label: qsTr("Current notifications")
            value: String(root.domain.count)
            valueColor: iconColor
        }

        ConfirmSmallButton {
            enabled: root.domain.count > 0
            text: qsTr("Clear all")
            confirmText: qsTr("Confirm clear")
            onConfirmed: root.domain.clearAll()
        }
    }

    function closeLocalView() { return feed.closeLocalView(); }

    NotificationFeed {
        inbox: root.domain
        id: feed
        Layout.fillWidth: true
        Layout.fillHeight: true
        detailed: root.detailed
    }
}
