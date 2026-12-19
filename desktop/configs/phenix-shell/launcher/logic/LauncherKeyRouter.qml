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
    signal contextInteractionRequested(string key, int qtKey, int modifiers)
    signal actionMenuRequested()
    signal copyRequested(bool extended)

    function actions() {
        return controller && controller.actions ? controller.actions : null;
    }

    function navigation() {
        return controller && controller.navigation ? controller.navigation : null;
    }

    function isActionMenuOpen() {
        var a = router.actions();
        return !!(a && a.actionMenuOpen);
    }

    function handle(event: KeyEvent, inputLength: int, hasSelection: bool): bool {
        DebugLogger.log("key", "pressed", {
            key: event.key, text: event.text, modifiers: event.modifiers,
            activeNodeKey: controller.activeNodeKey, currentTreeKey: controller.currentTreeKey,
            selectedIndex: controller.selectedIndex, queryLength: inputLength
        });

        if (event.key === Qt.Key_Escape) {
            if (event.isAutoRepeat) return true;
            var a = router.actions();
            if (router.isActionMenuOpen() && a && typeof a.closeActionMenu === "function") {
                a.closeActionMenu();
                return true;
            }
            if (inputLength) {
                clearRequested();
                return true;
            }
            if (controller && controller.navigation && controller.navigation.isInTree()) {
                var parentIndex = controller.selectedIndex;
                if (controller.navigation.selectRoot && controller.navigation.selectRoot(parentIndex))
                    return true;
                if (controller.navigation.exitTree) {
                    controller.navigation.exitTree();
                    return true;
                }
            }
            closeRequested();
            return true;
        }

        if (event.modifiers & Qt.AltModifier) {
            if (event.modifiers & Qt.GroupSwitchModifier) return false;
            if (event.modifiers & Qt.ControlModifier) return false;
            if (event.key === Qt.Key_Tab || event.key === Qt.Key_Backtab) return false;
            if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
                if (event.isAutoRepeat) return true;
                var menuActions = router.actions();
                if (menuActions && typeof menuActions.toggleActionMenu === "function")
                    menuActions.toggleActionMenu("actions");
                else
                    actionMenuRequested();
                return true;
            }
            var altKey = altKeyName(event);
            if (!altKey) return false;
            contextInteractionRequested(altKey, event.key, event.modifiers);
            interactionRequested(altKey, event.key);
            return true;
        }

        if (event.modifiers & Qt.ControlModifier) {
            if (event.key === Qt.Key_C) {
                if (event.modifiers & Qt.ShiftModifier) {
                    if (!event.isAutoRepeat) {
                        var ca = router.actions();
                        if (ca && typeof ca.copySelected === "function")
                            ca.copySelected(true);
                        else
                            copyRequested(true);
                    }
                    return true;
                }
                if (hasSelection)
                    return false;
                if (!event.isAutoRepeat) {
                    var actionsRef = router.actions();
                    if (actionsRef && typeof actionsRef.copySelected === "function")
                        actionsRef.copySelected(false);
                    else
                        copyRequested(false);
                }
                return true;
            }
            return handleControl(event.key);
        }

        if (router.isActionMenuOpen()) {
            var menu = router.actions();
            if (event.key === Qt.Key_Down || event.key === Qt.Key_J) {
                if (menu && typeof menu.moveActionMenuSelection === "function")
                    menu.moveActionMenuSelection(1);
                return true;
            }
            if (event.key === Qt.Key_Up || event.key === Qt.Key_K) {
                if (menu && typeof menu.moveActionMenuSelection === "function")
                    menu.moveActionMenuSelection(-1);
                return true;
            }
            if ((event.key === Qt.Key_Return || event.key === Qt.Key_Enter) && !event.isAutoRepeat) {
                if (menu && typeof menu.activateMenuItem === "function")
                    menu.activateMenuItem();
                return true;
            }
            if (event.text && event.text.length > 0 && !event.isAutoRepeat) {
                if (menu && typeof menu.closeActionMenu === "function")
                    menu.closeActionMenu();
                return false;
            }
        }

        if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
            if (!event.isAutoRepeat) {
                var returnActions = router.actions();
                if (router.isActionMenuOpen() && returnActions &&
                        typeof returnActions.activateMenuItem === "function")
                    returnActions.activateMenuItem();
                else
                    activateRequested(!!(event.modifiers & Qt.ShiftModifier));
            }
            return true;
        }

        if (event.key === Qt.Key_Tab || event.key === Qt.Key_Backtab) {
            var backward = event.key === Qt.Key_Backtab || !!(event.modifiers & Qt.ShiftModifier);
            if (!event.isAutoRepeat) {
                var tabActions = router.actions();
                if (tabActions && typeof tabActions.contextualTab === "function") {
                    tabActions.contextualTab(backward);
                } else if (backward) {
                    var nav = router.navigation();
                    if (nav && typeof nav.exitTree === "function" && nav.isInTree())
                        nav.exitTree();
                    else if (tabActions && typeof tabActions.runRecipeSlot === "function")
                        tabActions.runRecipeSlot("complete");
                } else if (tabActions && typeof tabActions.runRecipeSlot === "function") {
                    tabActions.runRecipeSlot("complete");
                }
            }
            return true;
        }

        if (event.key === Qt.Key_Down || event.key === Qt.Key_Up) {
            var selectionNav = router.navigation();
            if (selectionNav && typeof selectionNav.moveSelection === "function")
                selectionNav.moveSelection(event.key === Qt.Key_Down ? 1 : -1);
            return true;
        }

        return false;
    }

    function handleControl(key: int): bool {
        const nav = router.navigation();
        if (!nav)
            return false;
        switch (key) {
        case Qt.Key_Down:
        case Qt.Key_N:
        case Qt.Key_J:
            if (router.isActionMenuOpen()) {
                var menuDown = router.actions();
                if (menuDown && typeof menuDown.moveActionMenuSelection === "function")
                    menuDown.moveActionMenuSelection(1);
                return true;
            }
            nav.moveSelection(1);
            return true;
        case Qt.Key_Up:
        case Qt.Key_P:
        case Qt.Key_K:
            if (router.isActionMenuOpen()) {
                var menuUp = router.actions();
                if (menuUp && typeof menuUp.moveActionMenuSelection === "function")
                    menuUp.moveActionMenuSelection(-1);
                return true;
            }
            nav.moveSelection(-1);
            return true;
        case Qt.Key_H:
            if (nav.isInTree()) {
                if (typeof nav.treeCollapseSelected === "function")
                    nav.treeCollapseSelected();
                else
                    nav.exitTree();
            } else {
                nav.toggleCollapseResultTree();
            }
            return true;
        case Qt.Key_L:
            if (nav.isInTree()) {
                if (typeof nav.treeExpandSelected === "function")
                    nav.treeExpandSelected();
            } else {
                nav.toggleExpandResultTree();
            }
            return true;
        default:
            return false;
        }
    }

    function altKeyName(event) {
        const key = event.key;
        if (key === Qt.Key_Delete) return "delete";
        if (key === Qt.Key_Backspace) return "backspace";
        if (key === Qt.Key_Tab) return "tab";
        if (key === Qt.Key_Question) return "?";
        if (key === Qt.Key_Slash && (event.modifiers & Qt.ShiftModifier)) return "?";
        if (key === Qt.Key_Space) return "space";
        if (key <= 0 || key > 0x10ffff) return "";
        const character = String.fromCodePoint(key);
        if (!character || character.trim().length === 0) return "";
        return character.toLowerCase();
    }
}
