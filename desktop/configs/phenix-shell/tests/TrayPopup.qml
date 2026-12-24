import QtQuick
import Quickshell
import "modules/bar" as Bar

ShellRoot {
    id: root
    property int phase: 0
    property int completed: 0

    PanelWindow {
        id: panel
        anchors { top: true; left: true }
        implicitWidth: 420
        implicitHeight: 40

        Bar.TrayIndicator {
            id: tray
            screenState: null
            width: implicitWidth
            height: parent.height
            expanded: false
            nativeActions: false
        }
    }

    function named(item, name) {
        if (!item || !item.visible) return null;
        if (item.objectName === name) return item;
        for (const child of item.children || []) {
            const result = named(child, name);
            if (result) return result;
        }
        return null;
    }

    function popupWindow() {
        for (const object of tray.resources) {
            if (object.objectName === "trayPopup") return object;
        }
        return null;
    }

    function fail(reason) {
        console.error("TRAY_POPUP_FAIL", reason);
        Qt.exit(1);
    }

    Timer {
        interval: 25
        repeat: true
        running: true
        onTriggered: {
            const popup = root.popupWindow();
            if (!popup) return;
            // A positive request must be maintained even when no page is laid out.
            if (popup.implicitWidth < 1 || popup.implicitHeight < 1)
                return root.fail("Non-positive popup size: " + popup.implicitWidth + "x" + popup.implicitHeight);

            if (root.phase === 0) {
                // TrayIndicator collapses when the watcher initially has no items.
                // Expand only after the actual SNI fixture has registered.
                if (!tray.trayItems.some(item => item.id === "phenix-tray-regression")) return;
                if (!tray.expanded) tray.expanded = true;
                const button = root.named(tray, "trayApp:phenix-tray-regression");
                if (!button?.hasMenu || tray.reveal < button.width) return;
                // Programmatic opening has no seat-input serial for an xdg_popup grab.
                // Keep the real Wayland positioner, but use an ungrabbed test popup.
                popup.grabFocus = false;
                root.phase = 1;
                // Exercise the same opening path as the real tray's click handler.
                tray.openMenu(button, button.modelData);
            } else if (root.phase === 1) {
                const action = root.named(popup.contentItem, "trayMenu:Fixture action");
                if (!popup.visible || !action || popup.width < 100 || popup.height < 50) return;
                root.phase = 2;
                action.clicked();
            } else if (root.phase === 2 && !popup.visible && !tray.selectedButton) {
                if (++root.completed === 3) {
                    console.log("TRAY_POPUP_PASS");
                    Qt.quit();
                } else {
                    root.phase = 0;
                }
            }
        }
    }

    Timer {
        interval: 15000
        running: true
        onTriggered: root.fail("Timed out in phase " + root.phase + " after " + root.completed + " cycles"
            + "; popup=" + !!root.popupWindow() + "; items=" + tray.trayItems.map(item => item.id).join(",")
            + "; expanded=" + tray.expanded + "; reveal=" + tray.reveal
            + "; selected=" + !!tray.selectedButton + "; visible=" + root.popupWindow()?.visible
            + "; size=" + root.popupWindow()?.width + "x" + root.popupWindow()?.height
            + "; action=" + !!root.named(root.popupWindow()?.contentItem, "trayMenu:Fixture action"))
    }
}
