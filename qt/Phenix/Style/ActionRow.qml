import QtQuick
import QtQuick.Controls.Basic as Controls
import QtQuick.Layouts
import "Paint.js" as Paint

Controls.ItemDelegate {
    id: row

    property string description: ""
    // Optional hint (for example a shortcut). Never elide it into a partial key sequence.
    property string trailingText: ""
    property string checkMark: checkable && checked ? "✓" : ""
    property url glyph
    property Component leading
    property Component trailing
    property bool submenu: false
    property string submenuChevron: mirrored ? "‹" : "›"
    property bool branchActive: false
    // Flat rows are useful inside an already-painted panel; ordinary menus
    // keep the existing control surface. A host may supply semantic ink.
    property bool flat: false
    property color textColor: tones.text
    property color trailingTextColor: tones.accent
    property real titlePixelSize: 14
    property bool penActivation: false
    // Unset for ordinary locally owned checkmarks. Bind the real observation
    // for model-backed rows; onClicked still expresses intent exactly once.
    property var observedChecked: undefined
    Loader {
        active: row.checkable && row.observedChecked !== undefined
        sourceComponent: ToggleIntent {
            button: row
            observed: !!row.observedChecked
        }
    }
    property real cornerRadius: PhenixConfig.baseRadius
    property bool joinsAbove: false
    property bool joinsBelow: false
    property real minimumTarget: PhenixConfig.controlHeight
    property Tones tones: Paint.enclosingSurface(row)?.tones ?? PhenixConfig.tones

    padding: PhenixConfig.layout.rowInset
    topPadding: PhenixConfig.layout.textPair
    bottomPadding: PhenixConfig.layout.textPair
    spacing: PhenixConfig.layout.inlineGap
    hoverEnabled: true
    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset,
        chrome.naturalWidth + leftPadding + rightPadding)
    implicitHeight: Math.max(minimumTarget, implicitContentHeight + topPadding + bottomPadding)
    Accessible.role: Accessible.MenuItem
    Accessible.name: text
    Accessible.description: description || (submenu ? qsTr("Open submenu") : "")
    Accessible.checkable: checkable
    Accessible.checked: checked

    // Qt Basic handles Space natively. Give Return and keypad Enter the
    // same press/release lifetime, without a second action dispatch path.
    property int _activationKey: 0
    readonly property bool keyboardActivating: _activationKey !== 0
    onActiveFocusChanged: if (!activeFocus) _activationKey = 0
    onEnabledChanged: if (!enabled) _activationKey = 0
    onVisibleChanged: if (!visible) _activationKey = 0

    function holdActivation(event: KeyEvent): void {
        event.accepted = true;
        if (!event.isAutoRepeat && _activationKey === 0)
            _activationKey = event.key;
    }

    Keys.onReturnPressed: event => holdActivation(event)
    Keys.onEnterPressed: event => holdActivation(event)
    Keys.onReleased: event => {
        if (event.key !== Qt.Key_Return && event.key !== Qt.Key_Enter)
            return;
        event.accepted = true;
        if (event.isAutoRepeat || _activationKey !== event.key)
            return;
        _activationKey = 0;
        if (activeFocus && enabled && visible)
            click();
    }

    TapHandler {
        enabled: row.penActivation && row.enabled
        acceptedDevices: PointerDevice.Stylus | PointerDevice.Airbrush
        acceptedPointerTypes: PointerDevice.Pen | PointerDevice.Eraser
        gesturePolicy: TapHandler.DragThreshold
        onTapped: row.click()
    }
    background: Surface {
        tones: row.tones
        radius: row.cornerRadius
        surfaceColor: row.branchActive || row.keyboardActivating ? row.tones.control : row.flat ? "transparent" : undefined
        joinsAbove: row.joinsAbove
        joinsBelow: row.joinsBelow
        border.width: row.visualFocus ? 2 : 0
        border.color: Paint.focusInk(row.tones.accent, paintedBackground, row.tones.text)
        MotionColorBehavior on color {}
    }

    contentItem: RowLayout {
        id: chrome

        // Compute from intrinsic sizes, not allocated widths or the hint's
        // visibility. This avoids a feedback loop when a menu grows or shrinks.
        readonly property real reservedWidth: (leadingSlot.active ? leadingSlot.implicitWidth + spacing : 0)
            + (!row.leading && String(row.glyph) !== "" ? glyphSlot.Layout.preferredWidth + spacing : 0)
            + (row.checkable || row.checkMark !== "" ? stateMark.Layout.preferredWidth + spacing : 0)
            + (row.submenu && row.trailing === null ? chevron.implicitWidth + spacing : 0)
            + (trailingSlot.active ? trailingSlot.implicitWidth + spacing : 0)
        readonly property real preferredTitleWidth: Math.max(label.implicitWidth,
            row.description !== "" ? subtitle.implicitWidth : 0)
        readonly property real minimumTitleWidth: Math.min(preferredTitleWidth,
            Math.max(PhenixConfig.spacingUnit * 12, row.availableWidth * (2 / 3)))
        readonly property real naturalWidth: preferredTitleWidth + reservedWidth
            + (row.trailingText !== "" ? shortcut.implicitWidth + spacing : 0)

        spacing: row.spacing
        opacity: row.enabled ? 1 : 0.55

        Loader {
            id: leadingSlot
            active: row.leading !== null
            visible: active
            sourceComponent: row.leading
        }
        Image {
            id: glyphSlot
            visible: !row.leading && String(row.glyph) !== ""
            source: visible ? row.glyph : ""
            Layout.preferredWidth: PhenixConfig.spacingUnit * 4
            Layout.preferredHeight: Layout.preferredWidth
            fillMode: Image.PreserveAspectFit
        }
        ColumnLayout {
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            spacing: 0

            Controls.Label {
                id: label
                textFormat: Text.PlainText
                Layout.fillWidth: true
                text: row.text
                font.pixelSize: row.titlePixelSize
                color: row.textColor
                elide: Text.ElideRight
            }
            Controls.Label {
                id: subtitle
                textFormat: Text.PlainText
                visible: row.description !== ""
                Layout.fillWidth: true
                text: row.description
                font.pixelSize: 12
                color: Qt.alpha(row.tones.text, 0.72)
                elide: Text.ElideRight
            }
        }
        Controls.Label {
            id: shortcut
            objectName: "actionShortcutHint"
            textFormat: Text.PlainText
            visible: text !== "" && row.availableWidth >= chrome.reservedWidth
                + chrome.minimumTitleWidth + implicitWidth + chrome.spacing
            text: row.trailingText
            font.pixelSize: 12
            color: row.trailingTextColor
        }
        Controls.Label {
            id: stateMark
            objectName: "actionCheckMark"
            textFormat: Text.PlainText
            visible: row.checkable || text !== ""
            Layout.preferredWidth: Math.max(PhenixConfig.spacingUnit * 3, implicitWidth)
            horizontalAlignment: Text.AlignHCenter
            text: row.checkMark
            font.pixelSize: 12
            color: row.tones.accent
            Accessible.ignored: true
        }
        Controls.Label {
            id: chevron
            textFormat: Text.PlainText
            objectName: "submenuChevron"
            visible: row.submenu && row.trailing === null
            text: row.submenuChevron
            color: row.tones.text
        }
        Loader {
            id: trailingSlot
            active: row.trailing !== null
            visible: active
            sourceComponent: row.trailing
        }
    }
}
