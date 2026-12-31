import QtQuick
import QtQuick.Controls.Basic as Controls
import QtQuick.Layouts
import "Paint.js" as Paint

Controls.TextField {
    id: control
    property var theme: localTheme
    // Settings fields may keep a large pointer target with compact chrome
    // and a unit suffix. Ordinary forms retain the default presentation.
    property bool compact: false
    property int targetHeight: 48
    property string unit: ""
    property string widthSample: ""
    TextMetrics { id: sampleMetric; font: control.font; text: control.widthSample || "0" }
    ControlTheme { id: localTheme; target: control }
    implicitHeight: compact ? Math.max(targetHeight,sampleMetric.height+16)
        : theme.authControlHeight ?? Math.max(40, theme.controlHeight + theme.unit * 4)
    Layout.minimumHeight: compact ? implicitHeight : -1
    Binding {
        target: control
        property: "implicitWidth"
        when: control.compact
        value: control.widthSample.length
            ? Math.max(control.targetHeight, Math.ceil(Math.max(sampleMetric.advanceWidth,sampleMetric.width))
                + control.leftPadding + control.rightPadding + 2)
            : Math.max(control.targetHeight,100)
    }
    padding: compact ? 0 : theme.unit * 3
    leftPadding: compact ? 8 : padding
    rightPadding: compact ? (suffix.visible ? suffix.implicitWidth+12 : 8) : padding
    topInset: compact ? Math.max(0,(height-Math.max(28,sampleMetric.height+10))/2) : 0
    bottomInset: topInset
    verticalAlignment: TextInput.AlignVCenter
    Controls.Label {
        id:suffix
        visible:control.compact && control.unit !== ""
        text:control.unit
        color:control.theme.subtext1
        font:control.font
        anchors.right:parent.right
        anchors.rightMargin:7
        anchors.verticalCenter:parent.verticalCenter
        Accessible.ignored:true
    }
    color: theme.text
    placeholderTextColor: theme.subtext1
    selectedTextColor: theme.crust
    selectionColor: theme.blue
    Accessible.name: placeholderText

    background: Rectangle {
        radius: Math.max(0, control.compact ? control.theme.radius/2 : control.theme.radius - control.theme.unit)
        color: control.theme.base
        border.width: control.activeFocus ? 2 : 1
        border.color: {
            if (control.activeFocus) return Paint.focusInk(control.theme.blue, color, control.theme.text);
            const surface = localTheme.parentSurface;
            return control.theme === localTheme && surface
                ? localTheme.tones.actionOutline(surface.contentBackdrop, localTheme.tones.text)
                : control.theme.surface1;
        }
    }
}
