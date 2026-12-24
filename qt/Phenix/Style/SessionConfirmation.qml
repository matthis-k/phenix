import QtQuick

// Shared interaction policy only. The caller still checks permissions and dispatches.
Item {
    id: root

    required property Item scope

    property Item pendingButton: null
    readonly property int guardInterval: Math.max(400, Qt.styleHints.mouseDoubleClickInterval)
    property Item earlyPress: null
    property Item returnKeyButton: null
    signal confirmed(Item button)

    function cancelConfirmation(): bool {
        if (!pendingButton)
            return false;
        pendingButton = null;
        returnKeyButton = null;
        earlyPress = null;
        guard.stop();
        expiry.stop();
        return true;
    }

    function notePress(button: Item): void {
        // Sample on press, not release: a fast second press held past the guard
        // is still part of the original double-click, not a deliberate confirm.
        earlyPress = pendingButton === button && guard.running ? button : null;
    }

    function handleReturn(button: Item, event: KeyEvent, pressing: bool): void {
        if (event.key !== Qt.Key_Return && event.key !== Qt.Key_Enter)
            return;
        event.accepted = true;
        if (event.isAutoRepeat)
            return;
        if (pressing) {
            returnKeyButton = button;
            notePress(button);
            return;
        }
        const target = returnKeyButton;
        returnKeyButton = null;
        if (target === button && button.activeFocus && button.enabled && button.visible)
            button.clicked();
    }

    function activate(button: Item): void {
        if (!button.enabled || !button.visible)
            return;
        if (pendingButton === button) {
            if (guard.running || earlyPress === button)
                return;
            cancelConfirmation();
            confirmed(button);
            return;
        }
        cancelConfirmation();
        returnKeyButton = null;
        guard.restart();
        expiry.restart();
        pendingButton = button;
        if (!button.activeFocus)
            button.forceActiveFocus(Qt.OtherFocusReason);
    }

    Timer { id: guard; interval: root.guardInterval }
    Timer { id: expiry; interval: 6000; onTriggered: root.cancelConfirmation() }

    Connections {
        target: root.pendingButton
        function onActiveFocusChanged() {
            if (root.pendingButton && !root.pendingButton.activeFocus)
                root.cancelConfirmation();
        }
        function onVisibleChanged() {
            if (root.pendingButton && !root.pendingButton.visible)
                root.cancelConfirmation();
        }
        function onEnabledChanged() {
            if (root.pendingButton && !root.pendingButton.enabled)
                root.cancelConfirmation();
        }
    }

    Item {
        id: outsideObserver
        // A passive handler above the window contents sees the press even
        // when an underlying control accepts it without changing focus.
        parent: root.scope.Window.window?.contentItem ?? null
        anchors.fill: parent
        z: 1000
        enabled: root.pendingButton !== null
        PointHandler {
            acceptedButtons: Qt.LeftButton | Qt.RightButton | Qt.MiddleButton
            onActiveChanged: {
                const button = root.pendingButton;
                if (active && button && !button.contains(button.mapFromItem(outsideObserver, point.position)))
                    root.cancelConfirmation();
            }
        }
    }
}
