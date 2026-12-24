import QtQuick
import QtQuick.Controls.Basic as Controls
import QtQuick.Layouts

Surface {
    id: root

    property var theme: PhenixConfig.controlTheme
    required property string timeText
    required property string dateText
    required property string heading
    property alias fields: form.data
    property alias media: extras.data
    property alias options: settings.data
    readonly property real sideInset: Math.min(theme.layout.xl, theme.layout.panelInset + theme.layout.xs, Math.floor(width / 8))

    width: Math.min(parent.width, Math.max(360, Math.min(440, parent.width / 4)))
    radius: 0
    color: theme.mantle

    Rectangle {
        width: 1
        height: parent.height
        color: root.theme.surface0
    }

    Controls.ScrollView {
        id: viewport
        objectName: "authViewport"
        anchors.fill: parent
        contentWidth: availableWidth
        contentHeight: pane.implicitHeight
        clip: true

        SemanticColumn {
            id: pane
            x: root.sideInset
            y: 0
            width: Math.max(0, viewport.availableWidth - root.sideInset * 2)
            height: Math.max(viewport.availableHeight, implicitHeight)
            metrics: root.theme.layout
            group: SemanticColumn.Sections

            SemanticColumn {
                Layout.fillWidth: true
                Layout.topMargin: Math.min(root.theme.layout.xxxl, Math.max(root.theme.layout.lg, Math.round(viewport.availableHeight * 0.08)))
                metrics: root.theme.layout
                group: SemanticColumn.Flush

                Text {
                    Layout.fillWidth: true
                    text: root.timeText
                    color: root.theme.text
                    font.pixelSize: Math.min(68, Math.floor(root.width / 6))
                    elide: Text.ElideRight
                }
                Text {
                    Layout.fillWidth: true
                    text: root.dateText
                    color: root.theme.subtext1
                    font.pixelSize: 17
                    wrapMode: Text.Wrap
                }
            }

            Item {
                Layout.fillHeight: true
                Layout.preferredHeight: 0
            }

            SemanticColumn {
                Layout.fillWidth: true
                metrics: root.theme.layout

                Text {
                    Layout.fillWidth: true
                    text: root.heading
                    color: root.theme.text
                    font.pixelSize: 25
                    font.weight: Font.DemiBold
                    wrapMode: Text.Wrap
                    Accessible.role: Accessible.Heading
                }

                SemanticColumn {
                    id: form
                    Layout.fillWidth: true
                    metrics: root.theme.layout
                }
            }

            Item {
                Layout.fillHeight: true
                Layout.preferredHeight: 0
            }

            SemanticColumn {
                Layout.fillWidth: true
                Layout.bottomMargin: root.sideInset
                metrics: root.theme.layout
                group: SemanticColumn.Flush

                SemanticColumn {
                    id: extras
                    Layout.fillWidth: true
                    // Keep the container visible so its layout can measure newly visible children.
                    metrics: root.theme.layout
                }

                Rectangle {
                    Layout.fillWidth: true
                    Layout.topMargin: extras.implicitHeight > 0 ? root.theme.layout.gap("content") : 0
                    Layout.bottomMargin: root.theme.layout.gap("content")
                    implicitHeight: 1
                    color: root.theme.surface0
                }

                SemanticColumn {
                    id: settings
                    Layout.fillWidth: true
                    metrics: root.theme.layout
                }
            }
        }
    }
}
