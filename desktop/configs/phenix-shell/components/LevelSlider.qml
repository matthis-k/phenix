import QtQuick

// A level is bound to the service except during an active adjustment. A
// commit-on-release device must not start a subprocess for every drag point.
StyledSlider {
    id: root

    required property real setPoint
    property bool commitOnRelease: false
    property var adjustmentTarget: null
    property bool _discardGesture: false
    property bool adjustmentPending: false
    property real pendingValue: setPoint
    signal committed(real value)

    function syncValue(): void {
        if (!pressed && !adjustmentPending)
            value = setPoint;
    }

    // Qt's native handle updates the value internally during input. Explicitly
    // reconcile service changes so a device update cannot be lost after a drag.
    Component.onCompleted: syncValue()
    onSetPointChanged: syncValue()
    onAdjustmentTargetChanged: cancelAdjustment()

    function cancelAdjustment() {
        adjustmentPending = false;
        if (pressed)
            _discardGesture = true;
        syncValue();
    }

    onMoved: {
        if (_discardGesture) return;
        if (commitOnRelease && pressed) {
            pendingValue = value;
            adjustmentPending = true;
        } else {
            committed(value);
            syncValue();
        }
    }

    onPressedChanged: {
        if (pressed) {
            _discardGesture = false;
            return;
        }
        _discardGesture = false;
        if (adjustmentPending) {
            const next = pendingValue;
            adjustmentPending = false;
            if (enabled)
                committed(next);
        }
        syncValue();
    }

    onEnabledChanged: if (!enabled) cancelAdjustment()
}
