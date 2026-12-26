import QtQuick
import QtQuick.Layouts
import "../../services/domains" as Model

import qs.animations as Animations
import qs.components
import qs.services

Item {
    id: root

    property bool showControls: false
    property bool compact: false
    property bool detailed: false
    property int maxEntries: -1
    property string emptyTitle: qsTr("No notifications")
    property string emptyDescription: inbox.emptyDescription
    property string expandedKey: ""
    required property NotificationsDomain inbox

    readonly property var orderedNotifications: maxEntries > 0
        ? inbox.ordered.slice(0, maxEntries) : inbox.ordered

    SnapshotListModel {
        id: cardModel
        items: root.orderedNotifications
    }

    function closeLocalView() {
        if (detailed || expandedKey === "")
            return false;
        const key = expandedKey;
        expandedKey = "";
        for (let i = 0; i < cards.count; i++) {
            const card = cards.itemAt(i);
            if (card && card.notificationKey === key) {
                card.focusDisclosure();
                break;
            }
        }
        return true;
    }

    onOrderedNotificationsChanged: {
        if (expandedKey !== "" && !orderedNotifications.some(
                entry => entry.key === root.expandedKey))
            expandedKey = "";
    }

    implicitWidth: parent ? parent.width : 320
    implicitHeight: listContainer.implicitHeight
        + (controls.visible ? controls.implicitHeight + Config.spacing.sectionContent : 0)

    SemanticColumn {
        anchors.fill: parent

        SemanticRow {
            id: controls
            Layout.fillWidth: true
            Layout.preferredHeight: visible ? clearAllButton.implicitHeight : 0
            visible: root.showControls

            Item { Layout.fillWidth: true }

            ConfirmSmallButton {
                id: clearAllButton
                enabled: root.inbox.count > 0
                text: qsTr("Clear all")
                confirmText: qsTr("Confirm clear")
                onConfirmed: root.inbox.clearAll()
            }
        }

        Item {
            id: listContainer
            Layout.fillWidth: true
            Layout.fillHeight: true
            implicitHeight: emptyState.visible ? 120 : Math.min(feedColumn.implicitHeight, 320)

            Flickable {
                id: notificationScroll
                anchors.fill: parent
                OverflowScrollPolicy {
                    viewport: notificationScroll
                }
                contentWidth: width
                contentHeight: feedColumn.implicitHeight
                clip: true

                SemanticColumn {
                    id: feedColumn
                    width: parent.width

                    Repeater {
                        id: cards
                        model: cardModel.model

                        delegate: InsetCard {
                            id: notificationCard
                            objectName: "notificationCard:" + notificationKey

                            required property string key
                            required property var payload
                            readonly property var notification: payload?.notification
                            readonly property string notificationKey: key
                            visible: !!notification
                            readonly property var actions: root.inbox.presentationActions(notification)
                            readonly property string title: notification?.summary || notification?.appName || qsTr("Notification")
                            readonly property string imageSource: root.inbox.imageSource(notification)
                            readonly property bool expanded: root.detailed
                                || root.expandedKey === notificationKey
                            readonly property bool inspectable: imageSource !== "" || bodyText.implicitHeight > bodyText.collapsedHeight
                            function focusDisclosure() {
                                if (disclosure.visible)
                                    disclosure.forceActiveFocus(Qt.OtherFocusReason);
                            }
                            Layout.fillWidth: true
                            implicitWidth: feedColumn.width
                            implicitHeight: body.implicitHeight + 2 * contentInset

                            Column {
                                id: body
                                anchors.left: parent.left
                                anchors.right: parent.right
                                anchors.top: parent.top
                                anchors.margins: notificationCard.contentInset
                                spacing: Config.spacing.gap("pair")

                                ControlGroup {
                                    width: body.width
                                    joinMode: "separate"

                                    Icon {
                                        useBuiltInGlyph: false
                                        iconName: notification?.appIcon
                                            || "preferences-system-notifications-symbolic"
                                        color: root.inbox.urgencyColor(notification)
                                        implicitSize: 18
                                    }

                                    SemanticColumn {
                                        Layout.fillWidth: true
                                        Layout.minimumWidth: 0
                                        group: SemanticColumn.TextPair

                                        SemanticLabel {
                                            role: SemanticLabel.Heading
                                            Layout.fillWidth: true
                                            text: notificationCard.title
                                            textFormat: Text.PlainText
                                            elide: Text.ElideRight
                                        }

                                        SemanticLabel {
                                            role: SemanticLabel.Caption
                                            Layout.fillWidth: true
                                            visible: !!notification?.appName
                                                && notification?.appName !== notification?.summary
                                            text: notification?.appName || ""
                                            textFormat: Text.PlainText
                                            elide: Text.ElideRight
                                        }
                                    }

                                    Badge {
                                        visible: root.inbox.isCritical(notification)
                                        text: qsTr("Urgent")
                                        badgeColor: Config.styling.critical
                                    }

                                    DashboardDetailToggle {
                                        id: disclosure
                                        available: notificationCard.inspectable
                                        detailed: notificationCard.expanded
                                        forcedDetailed: root.detailed
                                        localDetailed: root.expandedKey === notificationCard.notificationKey
                                        subject: notificationCard.title
                                        onToggleRequested: root.expandedKey =
                                            localDetailed ? "" : notificationCard.notificationKey
                                    }

                                    ActionButton {
                                        implicitWidth: 32
                                        implicitHeight: 32
                                        backgroundColor: "transparent"
                                        accessibleName: qsTr("Dismiss %1").arg(
                                            notification?.summary
                                                || notification?.appName
                                                || qsTr("notification"))
                                        onClicked: root.inbox.dismiss(notification)

                                        contentItem: Icon {
                                            iconName: "window-close-symbolic"
                                            color: Config.styling.text1
                                            implicitSize: 16
                                        }
                                    }
                                }

                                SemanticLabel {
                                    id: bodyText
                                    objectName: "notificationBody"
                                    readonly property real collapsedHeight: Math.ceil(bodyMetrics.lineSpacing) * (root.compact ? 3 : 4)
                                    role: SemanticLabel.Supporting
                                    width: body.width
                                    height: notificationCard.expanded ? implicitHeight
                                        : Math.min(implicitHeight, collapsedHeight)
                                    visible: text !== ""
                                    text: root.inbox.renderBody(notification?.body)
                                    textFormat: Text.RichText
                                    wrapMode: Text.Wrap
                                    clip: true
                                    onLinkActivated: link => Qt.openUrlExternally(link)

                                    FontMetrics {
                                        id: bodyMetrics
                                        font: bodyText.font
                                    }
                                }

                                InsetSurface {
                                    cornerOf: notificationCard
                                    width: body.width
                                    height: visible
                                        ? (root.compact ? 104 : 156)
                                        : 0
                                    visible: notificationCard.expanded
                                        && notificationCard.imageSource !== ""
                                        && notificationImage.status !== Image.Error
                                    color: Config.styling.bg0
                                    border.width: 1
                                    border.color: Config.styling.bg4
                                    clip: true

                                    Image {
                                        id: notificationImage

                                        anchors.fill: parent
                                        anchors.margins: parent.contentInset
                                        source: notificationCard.imageSource
                                        asynchronous: true
                                        cache: true
                                        fillMode: Image.PreserveAspectFit
                                        smooth: true
                                        mipmap: true

                                        Accessible.role: Accessible.Graphic
                                        Accessible.name: qsTr("Image from %1").arg(
                                            notification?.appName || qsTr("notification"))
                                    }
                                }

                                Flow {
                                    id: actionStrip
                                    objectName: "notificationActions"
                                    width: body.width
                                    visible: notificationCard.actions.length > 0
                                    spacing: Config.spacing.gap("items")

                                    Repeater {
                                        model: notificationCard.actions

                                        delegate: ActionButton {
                                            id: actionButton
                                            required property var modelData
                                            objectName: "notificationAction:" + modelData.action.identifier
                                            leftPadding: Config.spacing.xs
                                            rightPadding: Config.spacing.xs
                                            width: Math.min(actionStrip.width, implicitWidth)
                                            text: modelData.text
                                            accessibleName: qsTr("%1: %2").arg(text).arg(notificationCard.title)
                                            toolTipText: actionLabel.truncated ? text : ""
                                            accentColor: modelData.isDefault
                                                ? Config.styling.primaryAccent : Config.styling.text1

                                            contentItem: SemanticLabel {
                                                id: actionLabel
                                                role: SemanticLabel.Action
                                                text: actionButton.text
                                                textFormat: Text.PlainText
                                                elide: Text.ElideRight
                                                horizontalAlignment: Text.AlignHCenter
                                                verticalAlignment: Text.AlignVCenter
                                            }

                                            onClicked: root.inbox.invokeAction(notificationCard.notification,
                                                modelData.action, notificationCard.Window.window)
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            EmptyState {
                id: emptyState
                anchors.fill: parent
                visible: root.orderedNotifications.length === 0
                opacity: visible ? 1 : 0
                title: root.emptyTitle
                description: root.emptyDescription

                Animations.RevealBehavior on opacity {}
            }
        }
    }
}
