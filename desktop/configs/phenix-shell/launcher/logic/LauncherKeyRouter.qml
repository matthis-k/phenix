import QtQuick
import "DebugLogger.js" as DebugLogger

// Launcher-specific interaction, not input-field styling. Ordinary editing
// and IME handling stay with the native TextField.
QtObject {
    id: router

    required property var controller
    signal closeRequested()
    signal clearRequested()
    signal activateRequested(bool alternate)
    signal interactionRequested(string key, int qtKey)

    function handle(event: KeyEvent, inputLength: int): bool {
        DebugLogger.log("key", "pressed", {
            key: event.key, text: event.text, modifiers: event.modifiers,
            activeNodeKey: controller.activeNodeKey, currentTreeKey: controller.currentTreeKey,
            selectedIndex: controller.selectedIndex, queryLength: inputLength
        });

        if (event.key === Qt.Key_Escape) {
            // A held Escape must not clear the query and then close the window.
            if (event.isAutoRepeat) return true;
            if (inputLength) clearRequested();
            else closeRequested();
            return true;
        }
        if (event.modifiers & Qt.AltModifier) {
            // Qt reserves values above Unicode for modifier/navigation keys.
            // Truncating Key_Alt to 16 bits would turn the modifier into "#".
            if (event.key <= 0 || event.key > 0x10ffff) return false;
            const key = String.fromCodePoint(event.key).toLowerCase();
            interactionRequested(key, event.key);
            return true;
        }
        if (event.modifiers & Qt.ControlModifier)
            return handleControl(event.key);
        if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
            if (!event.isAutoRepeat)
                activateRequested(!!(event.modifiers & Qt.ShiftModifier));
            return true;
        }
        if (event.key === Qt.Key_Tab && !(event.modifiers & Qt.ShiftModifier)) {
            if (!event.isAutoRepeat)
                controller.actions.runRecipeSlot("complete");
            return true;
        }
        return false;
    }

    function handleControl(key: int): bool {
        const nav = controller.navigation;
        switch (key) {
        case Qt.Key_Down:
        case Qt.Key_N:
        case Qt.Key_J: nav.moveSelection(1); return true;
        case Qt.Key_Up:
        case Qt.Key_P:
        case Qt.Key_K: nav.moveSelection(-1); return true;
        case Qt.Key_H:
            if (nav.isInTree()) nav.treeCollapseSelected();
            else nav.toggleCollapseResultTree();
            return true;
        case Qt.Key_L:
            if (nav.isInTree()) nav.treeExpandSelected();
            else nav.toggleExpandResultTree();
            return true;
        default: return false;
        }
    }
}
