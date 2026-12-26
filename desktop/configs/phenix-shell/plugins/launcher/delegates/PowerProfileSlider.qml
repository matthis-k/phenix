import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import qs.animations as Animations
import qs.components
import qs.services

SemanticColumn {
    id: root
    group: SemanticColumn.TextPair
    implicitHeight: labelSlot.implicitHeight + sliderRow.implicitHeight + Config.spacing.textPair

    property real value: 1
    property int sliderFocusPolicy: Qt.TabFocus | Qt.ClickFocus
    property string sliderObjectName: ""
    signal valueModified(real value)

    function modeIndex() { return Math.round(root.value); }

    function modeLabel() {
        switch (modeIndex()) {
        case 0: return qsTr("Power Saver");
        case 2: return qsTr("Performance");
        default: return qsTr("Balanced");
        }
    }

    function modeColor() {
        switch (modeIndex()) {
        case 0: return Config.styling.good;
        case 2: return Config.styling.critical;
        default: return Config.colors.yellow;
        }
    }

    Text {
        id: labelSlot
        Layout.fillWidth: true
        horizontalAlignment: Text.AlignRight
        elide: Text.ElideRight
        text: root.modeLabel()
        color: root.modeColor()
        font.pixelSize: 12
        font.bold: true

        Animations.StateColorBehavior on color {}
    }

    StyledSlider {
        id: sliderRow
        objectName: root.sliderObjectName
        Layout.fillWidth: true
        from: 0
        to: 2
        stepSize: 1
        snapMode: Slider.SnapAlways
        accentColor: root.modeColor()
        focusPolicy: root.sliderFocusPolicy

        Binding {
            target: sliderRow
            property: "value"
            value: root.value
            when: !sliderRow.pressed
        }

        onMoved: root.valueModified(value)
    }
}
