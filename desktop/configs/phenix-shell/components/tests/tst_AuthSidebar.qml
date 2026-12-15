import QtQuick
import QtQuick.Layouts
import QtTest
import ".." as UI
import "../../style/Phenix/Style" as Style

Item {
    id: scene
    width: 720
    height: 640

    Style.LayoutMetrics { id: metrics }
    readonly property var theme: ({
        unit: 4, radius: 12, layout: metrics, authControlHeight: 44,
        mantle: "#181825", base: "#1e1e2e", crust: "#11111b", text: "#cdd6f4",
        subtext1: "#bac2de", surface0: "#313244", surface1: "#45475a", surface2: "#585b70",
        blue: "#89b4fa", red: "#f38ba8", peach: "#fab387", sapphire: "#74c7ec"
    })

    MouseArea {
        id: outside
        width: 120
        height: 120
        property int clicks: 0
        onClicked: clicks++
    }

    Shortcut {
        sequence: "Escape"
        enabled: power.pendingAction !== ""
        onActivated: power.cancelConfirmation()
    }

    UI.AuthSidebar {
        id: sidebar
        anchors.right: parent.right
        height: parent.height
        theme: scene.theme
        timeText: "16:42"
        dateText: "Monday, 14. December 2026"
        heading: "Session locked"
        fields: [
            UI.PasswordField {
                id: field
                theme: scene.theme
                Layout.fillWidth: true
                placeholderText: "Password"
            }
        ]
        options: [
            UI.AuthPowerRow {
                id: power
                Layout.fillWidth: true
                theme: scene.theme
                canShutdown: true
                canRestart: true
                canHibernate: true
            }
        ]
    }

    SignalSpy { id: confirmed; target: power; signalName: "confirmed" }
    TestCase {
        name: "SharedAuthSidebar"
        when: windowShown

        function init() {
            scene.height = 640;
            power.cancelConfirmation();
            power.canShutdown = true;
            power.busy = false;
            confirmed.clear();
            wait(10);
        }

        function test_small_viewport_scrolls_without_changing_field_height() {
            compare(sidebar.radius, 0);
            compare(field.height, 44);
            const viewport = findChild(sidebar, "authViewport");
            verify(viewport.contentHeight <= viewport.height);
            scene.height = 210;
            tryVerify(() => viewport.contentHeight > viewport.height);
            compare(field.height, 44);
        }

        function test_power_requires_confirmation_in_the_same_button() {
            const shutdown = findChild(power, "authRequestShutdown");
            const restart = findChild(power, "authRequestRestart");
            tryVerify(() => shutdown.visible && Math.abs(shutdown.width - restart.width) < 1);
            const position = shutdown.mapToItem(scene, 0, 0);
            const siblingPosition = restart.mapToItem(scene, 0, 0);
            const originalSize = Qt.size(shutdown.width, shutdown.height);
            mouseClick(shutdown);
            compare(power.pendingAction, "PowerOff");
            compare(confirmed.count, 0);
            compare(shutdown.Accessible.name, "Confirm Shut down");
            compare(shutdown.contentItem.iconName, "emblem-ok-symbolic");
            const tip = findChild(shutdown, "lockPowerTooltip");
            verify(tip.parent === shutdown);
            mouseMove(shutdown);
            tryVerify(() => tip.opened);
            compare(tip.text, "Activate again: Shut down");
            compare(confirmed.count, 0);
            compare(shutdown.mapToItem(scene, 0, 0), position);
            compare(restart.mapToItem(scene, 0, 0), siblingPosition);
            compare(Qt.size(shutdown.width, shutdown.height), originalSize);
            verify(shutdown.activeFocus);
            wait(power.sessionConfirmation.guardInterval + 40);
            mouseClick(shutdown);
            compare(confirmed.count, 1);
            compare(confirmed.signalArguments[0][0], "PowerOff");
            compare(power.pendingAction, "");
            compare(shutdown.contentItem.iconName, "system-shutdown-symbolic");
        }

        function test_rapid_and_held_second_press_cannot_confirm() {
            const shutdown = findChild(power, "authRequestShutdown");
            mouseDoubleClickSequence(shutdown);
            compare(confirmed.count, 0);
            compare(power.pendingAction, "PowerOff");
            power.cancelConfirmation();
            mouseClick(shutdown);
            mousePress(shutdown);
            wait(power.sessionConfirmation.guardInterval + 40);
            mouseRelease(shutdown);
            compare(confirmed.count, 0);
            mouseClick(shutdown);
            compare(confirmed.count, 1);
        }

        function test_escape_and_outside_click_cancel_without_eating_the_click() {
            const shutdown = findChild(power, "authRequestShutdown");
            mouseClick(shutdown);
            keyClick(Qt.Key_Escape);
            compare(power.pendingAction, "");
            verify(shutdown.activeFocus);
            mouseClick(shutdown);
            mouseClick(field);
            compare(power.pendingAction, "");
            mouseClick(shutdown);
            const initialClicks = outside.clicks;
            mouseClick(outside);
            compare(outside.clicks, initialClicks + 1);
            compare(power.pendingAction, "");
            compare(confirmed.count, 0);
        }

        function test_switch_action_never_confirms_previous() {
            const shutdown = findChild(power, "authRequestShutdown");
            const restart = findChild(power, "authRequestRestart");
            mouseClick(shutdown);
            mouseClick(restart);
            compare(power.pendingAction, "Reboot");
            compare(confirmed.count, 0);
            wait(power.sessionConfirmation.guardInterval + 40);
            mouseClick(restart);
            compare(confirmed.count, 1);
            compare(confirmed.signalArguments[0][0], "Reboot");
        }

        function test_keyboard_hold_and_release() {
            const shutdown = findChild(power, "authRequestShutdown");
            shutdown.forceActiveFocus(Qt.TabFocusReason);
            keyClick(Qt.Key_Space);
            compare(power.pendingAction, "PowerOff");
            compare(confirmed.count, 0);
            keyPress(Qt.Key_Space);
            wait(power.sessionConfirmation.guardInterval + 40);
            keyRelease(Qt.Key_Space);
            compare(confirmed.count, 0);
            keyClick(Qt.Key_Space);
            compare(confirmed.count, 1);
        }

        function test_return_and_touch_follow_same_two_step_policy() {
            const shutdown = findChild(power, "authRequestShutdown");
            shutdown.forceActiveFocus(Qt.TabFocusReason);
            keyClick(Qt.Key_Return);
            compare(power.pendingAction, "PowerOff");
            keyPress(Qt.Key_Return);
            wait(power.sessionConfirmation.guardInterval + 40);
            keyRelease(Qt.Key_Return);
            compare(confirmed.count, 0);
            keyClick(Qt.Key_Enter);
            compare(confirmed.count, 1);
            confirmed.clear();
            const x = shutdown.width / 2;
            const y = shutdown.height / 2;
            touchEvent(shutdown).press(0, shutdown, x, y).commit();
            touchEvent(shutdown).release(0, shutdown, x, y).commit();
            compare(power.pendingAction, "PowerOff");
            compare(confirmed.count, 0);
            wait(power.sessionConfirmation.guardInterval + 40);
            touchEvent(shutdown).press(0, shutdown, x, y).commit();
            touchEvent(shutdown).release(0, shutdown, x, y).commit();
            compare(confirmed.count, 1);
        }

        function test_losing_availability_clears_confirmation() {
            const shutdown = findChild(power, "authRequestShutdown");
            mouseClick(shutdown);
            power.busy = true;
            compare(power.pendingAction, "");
            power.busy = false;
            mouseClick(shutdown);
            power.canShutdown = false;
            compare(power.pendingAction, "");
            compare(confirmed.count, 0);
        }
    }
}
