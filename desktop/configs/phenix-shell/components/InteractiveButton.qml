import QtQuick
import QtQuick.Controls.Basic
import qs.animations as Animations
import qs.services

Button {
    id: root

    // For buttons whose command can change while a key or pointer is held.
    // Use stableClicked instead of clicked when binding an activation context.
    property var activationContext
    signal stableClicked()
    property bool _activationRetargeted: false
    property bool _activationTracking: false

    onPressed: {
        if (activationContext === undefined)
            return;
        _activationTracking = true;
        _activationRetargeted = false;
    }
    onActivationContextChanged: {
        if (_activationTracking)
            _activationRetargeted = true;
    }
    onCanceled: _activationTracking = false
    onReleased: if (_activationTracking) Qt.callLater(endActivation)
    onClicked: {
        if (!_activationTracking || !_activationRetargeted)
            stableClicked();
        endActivation();
    }
    function endActivation() {
        // released precedes clicked; a new press must not be reset by an old release.
        if (!pressed)
            _activationTracking = false;
    }

    property url iconSource: ""
    property string iconName: ""
    property string accessibleName: ""
    property string accessibleDescription: ""
    property string toolTipText: ""
    property string toolTipTitle: ""
    // Decorative body; retain equivalent short text in toolTipText for assistive tech.
    property Component toolTipContent
    property var toolTipAccent: undefined
    property bool toolTipAbovePanel: false
    // Keyboard focus reveals useful additional text, never just a repeated
    // action label. The rich preview is reserved for intentional hover.
    property bool toolTipOnKeyboardFocus: true
    readonly property bool keyboardToolTipWanted: toolTipOnKeyboardFocus && visualFocus
        && toolTipText !== (accessibleName || text)
    readonly property bool toolTipWanted: enabled && visible && !down
        && toolTipText !== "" && (hovered || keyboardToolTipWanted)
    property int toolTipDelay: 500
    property int toolTipTimeout: 5000
    property real toolTipOffset: 8

    property Item scaleTarget: root.contentItem
    property Item iconScaleTarget: null
    property Item textScaleTarget: null
    property bool scaleIcon: false
    property bool scaleText: false
    property real hoveredScale: 1.0
    property real unhoveredScale: 1.0
    property real baseScale: 1.0
    property int scaleAnimationDuration: Config.motion.micro
    property int scaleAnimationEasing: Easing.OutCubic
    property int cursorShape: Qt.PointingHandCursor

    property bool _toolTipShown: false

    hoverEnabled: true
    focusPolicy: Qt.TabFocus | Qt.ClickFocus
    background: null
    contentItem: defaultContent

    Accessible.role: Accessible.Button
    Accessible.name: root.accessibleName || root.text
    Accessible.description: {
        const description = root.accessibleDescription;
        const tip = root.toolTipText;
        const name = root.accessibleName || root.text;
        if (!tip || tip === name || tip === description) return description;
        return description ? description + "\n" + tip : tip;
    }

    function hideToolTip() {
        toolTipDelayTimer.stop();
        toolTipTimeoutTimer.stop();
        root._toolTipShown = false;
    }

    function scheduleToolTip() {
        root.hideToolTip();
        if (!root.toolTipWanted)
            return;
        if (root.toolTipDelay <= 0) {
            root.showToolTip();
            return;
        }
        toolTipDelayTimer.restart();
    }

    function showToolTip() {
        if (!root.toolTipWanted)
            return;
        root._toolTipShown = true;
        if (root.toolTipTimeout > 0)
            toolTipTimeoutTimer.restart();
    }

    Timer {
        id: toolTipDelayTimer
        interval: Math.max(0, root.toolTipDelay)
        repeat: false
        onTriggered: root.showToolTip()
    }

    Timer {
        id: toolTipTimeoutTimer
        interval: Math.max(1, root.toolTipTimeout)
        repeat: false
        onTriggered: root._toolTipShown = false
    }

    ShellTooltip {
        target: root
        title: root.toolTipTitle
        detail: root.toolTipText
        contentComponent: root.hovered ? root.toolTipContent : null
        accent: root.toolTipAccent
        gap: root.toolTipOffset
        abovePanel: root.toolTipAbovePanel
        requested: root._toolTipShown && root.toolTipWanted
    }

    function applyScale(target, targetScale) {
        if (!target)
            return;

        target.scale = targetScale;
    }

    function updateScale() {
        const hoverFactor = hovered ? hoveredScale : unhoveredScale;
        const targetScale = baseScale * hoverFactor;

        applyScale(scaleTarget, targetScale);

        if (scaleIcon && iconScaleTarget)
            applyScale(iconScaleTarget, targetScale);

        if (scaleText && textScaleTarget)
            applyScale(textScaleTarget, targetScale);
    }

    Item {
        id: defaultContent

        Animations.ScaleBehavior on scale {
            duration: root.scaleAnimationDuration
            easingType: root.scaleAnimationEasing
        }
    }

    HoverHandler {
        id: hoverHandler
        cursorShape: root.cursorShape
    }

    onHoveredChanged: root.updateScale()
    onToolTipWantedChanged: {
        if (root.toolTipWanted)
            root.scheduleToolTip();
        else
            root.hideToolTip();
    }
    onBaseScaleChanged: updateScale()
    onHoveredScaleChanged: updateScale()
    onUnhoveredScaleChanged: updateScale()
    onScaleTargetChanged: updateScale()
    onIconScaleTargetChanged: updateScale()
    onTextScaleTargetChanged: updateScale()
    onScaleIconChanged: updateScale()
    onScaleTextChanged: updateScale()
    Component.onCompleted: updateScale()
}
