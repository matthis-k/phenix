import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import Quickshell
import Quickshell.Io
import Quickshell.Services.Pam
import Quickshell.Wayland
import "theme" as ShellStyle

ShellRoot {
    id: root

    ShellStyle.PhenixTheme { id: theme }

    Component.onCompleted: Quickshell.watchFiles = false

    // There is no unlock IPC and there is no non-Wayland fallback.
    property bool lockRequested: true
    property bool responding: false
    readonly property bool canRespond: pam.active && pam.responseRequired && !responding
    property string status: ""

    // Keep the Wayland client alive after unlock so the compositor can
    // process unlock_and_destroy. IPC permits locking only.
    IpcHandler {
        target: "phenixLock"

        function request(): void {
            if (root.lockRequested)
                return;
            root.lockRequested = true;
            root.status = "";
            sessionLock.locked = true;
        }
    }

    function begin(): void {
        if (!sessionLock.secure || pam.active || !root.lockRequested)
            return;
        root.status = "Starting authentication…";
        if (!pam.start())
            root.status = "Could not start authentication. Try again.";
    }

    function submit(response: string): void {
        if (sessionLock.secure && root.canRespond && response.length > 0) {
            root.responding = true;
            root.status = "Checking…";
            pam.respond(response);
        }
    }

    PamContext {
        id: pam

        // Unset user authenticates the real user running the locker.
        config: "phenix-lock"

        onPamMessage: {
            if (responseRequired) {
                // All responses are masked, even if a PAM module requests echo.
                root.responding = false;
                root.status = message || "Enter your password";
            } else if (message) {
                root.status = message;
            }
        }

        onCompleted: result => {
            root.responding = false;
            if (result === PamResult.Success && sessionLock.secure) {
                root.lockRequested = false;
                sessionLock.locked = false;
                return;
            }

            root.status = result === PamResult.Error ? "Authentication is unavailable. Try again." : "Authentication failed. Try again.";
        }
    }

    // Only the compositor can confirm that all outputs are locked. Never
    // request credentials before confirmation, or present a desktop overlay
    // that could be mistaken for a lock on an unsupported compositor.
    Timer {
        interval: 10000
        running: root.lockRequested && !sessionLock.secure
        onTriggered: Qt.exit(1)
    }

    WlSessionLock {
        id: sessionLock
        locked: true

        surface: WlSessionLockSurface {
            color: theme.mantle

            Rectangle {
                anchors.fill: parent
                color: theme.mantle

                ColumnLayout {
                    anchors.centerIn: parent
                    width: Math.min(336, Math.max(0, parent.width - 32))
                    spacing: theme.sectionGap

                    Label {
                        text: "Session locked"
                        color: theme.text
                        font.pixelSize: 24
                    }

                    TextField {
                        id: password
                        Layout.fillWidth: true
                        Layout.minimumHeight: Math.max(40, theme.controlHeight + theme.unit * 4)
                        focus: true
                        enabled: sessionLock.secure
                        readOnly: !root.canRespond
                        placeholderText: "Password"
                        echoMode: TextInput.Password
                        passwordMaskDelay: 0
                        selectByMouse: false
                        inputMethodHints: Qt.ImhHiddenText | Qt.ImhSensitiveData | Qt.ImhNoPredictiveText
                        color: theme.text
                        placeholderTextColor: theme.subtext1
                        background: Rectangle {
                            color: theme.base
                            radius: Math.max(0, theme.radius - theme.unit)
                            border.color: password.activeFocus ? theme.blue : theme.surface2
                        }

                        onAccepted: {
                            const response = text;
                            clear();
                            root.submit(response);
                        }
                        // The lock does not need clipboard or selection shortcuts.
                        Keys.onPressed: event => {
                            if ((event.key === Qt.Key_Return || event.key === Qt.Key_Enter) && !pam.active) {
                                root.begin();
                                event.accepted = true;
                                return;
                            }
                            if (event.matches(StandardKey.Paste) || event.matches(StandardKey.Copy) || event.matches(StandardKey.Cut)) {
                                event.accepted = true;
                            }
                        }
                    }

                    Label {
                        Layout.fillWidth: true
                        visible: text.length > 0
                        color: theme.subtext1
                        wrapMode: Text.Wrap
                        text: root.status
                    }

                    Button {
                        Layout.fillWidth: true
                        Layout.minimumHeight: Math.max(36, theme.controlHeight + theme.unit * 3)
                        enabled: sessionLock.secure && (!pam.active || (root.canRespond && password.length > 0))
                        text: pam.active ? (root.canRespond ? "Unlock" : "Checking…") : "Authenticate"
                        onClicked: {
                            if (pam.active)
                                password.accepted();
                            else
                                root.begin();
                        }
                    }

                    Connections {
                        target: pam
                        function onPamMessage(): void {
                            if (pam.responseRequired)
                                password.forceActiveFocus();
                        }
                        function onResponseRequiredChanged(): void {
                            if (!pam.responseRequired)
                                password.clear();
                        }
                        function onCompleted(): void {
                            password.clear();
                            if (root.lockRequested)
                                password.forceActiveFocus();
                        }
                    }
                }
            }
        }

        onSecureChanged: {
            if (secure)
                root.begin();
        }
    }
}
