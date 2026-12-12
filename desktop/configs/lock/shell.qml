import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import Quickshell
import Quickshell.Io
import Quickshell.Services.Pam
import Quickshell.Wayland

ShellRoot {
    id: root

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
            color: "#171923"

            Rectangle {
                anchors.fill: parent
                color: "#171923"

                ColumnLayout {
                    anchors.centerIn: parent
                    width: Math.min(336, Math.max(0, parent.width - 32))
                    spacing: 12

                    Label {
                        text: "Session locked"
                        color: "#e5e9f4"
                        font.pixelSize: 24
                    }

                    TextField {
                        id: password
                        Layout.fillWidth: true
                        Layout.minimumHeight: 44
                        focus: true
                        enabled: sessionLock.secure
                        readOnly: !root.canRespond
                        placeholderText: "Password"
                        echoMode: TextInput.Password
                        passwordMaskDelay: 0
                        selectByMouse: false
                        inputMethodHints: Qt.ImhHiddenText | Qt.ImhSensitiveData | Qt.ImhNoPredictiveText
                        color: "#e5e9f4"
                        placeholderTextColor: "#adb6cb"
                        background: Rectangle {
                            color: "#232838"
                            radius: 8
                            border.color: password.activeFocus ? "#91baff" : "#59637a"
                        }

                        onAccepted: {
                            const response = text;
                            clear();
                            root.submit(response);
                        }
                        // The lock does not need clipboard or selection shortcuts.
                        Keys.onPressed: event => {
                            if (event.matches(StandardKey.Paste) || event.matches(StandardKey.Copy) || event.matches(StandardKey.Cut)) {
                                event.accepted = true;
                            }
                        }
                    }

                    Label {
                        Layout.fillWidth: true
                        visible: text.length > 0
                        color: "#c5cee1"
                        wrapMode: Text.Wrap
                        text: root.status
                    }

                    Button {
                        Layout.fillWidth: true
                        Layout.minimumHeight: 40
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
