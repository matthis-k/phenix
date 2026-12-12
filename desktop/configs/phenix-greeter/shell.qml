import QtQuick
import QtQuick.Controls.Basic as Controls
import QtQuick.Layouts
import Quickshell
import Quickshell.Services.Greetd

ShellRoot {
    id: root

    // A single, absolute session command comes from the Nix configuration.
    // The greeter never executes a command entered by the person signing in.
    readonly property string sessionCommand: Quickshell.env("PHENIX_GREETER_SESSION")
    readonly property bool startingUser: Greetd.state === GreetdState.Inactive
    property bool responseRequired: false
    property bool echoResponse: false
    property string notice: ""
    property bool noticeIsError: false

    function submit() {
        if (!Greetd.available || !sessionCommand.startsWith("/"))
            return;
        if (startingUser) {
            const user = username.text.trim();
            if (!user)
                return;
            notice = "";
            noticeIsError = false;
            Greetd.createSession(user);
            return;
        }
        if (!responseRequired)
            return;
        responseRequired = false;
        const response = challenge.text;
        challenge.clear();
        Greetd.respond(response);
    }

    Connections {
        target: Greetd

        function onAuthMessage(message, error, responseRequired, echoResponse) {
            root.notice = message;
            root.noticeIsError = error;
            root.echoResponse = echoResponse;
            root.responseRequired = responseRequired;
            challenge.clear();
            if (responseRequired)
                challenge.forceActiveFocus();
        }

        function resetRetry() {
            challenge.clear();
            root.responseRequired = false;
            root.notice = qsTr("Sign-in failed. Try again.");
            root.noticeIsError = true;
        }

        function onAuthFailure(_message) {
            resetRetry();
        }

        function onError(_message) {
            // Some greetd/PAM errors arrive through the generic error signal.
            // Keep a useful retry state without exposing raw PAM diagnostics.
            if (Greetd.state === GreetdState.Launching) {
                challenge.clear();
                root.responseRequired = false;
                root.notice = qsTr("Could not start the session.");
                root.noticeIsError = true;
            } else {
                resetRetry();
            }
        }

        function onStateChanged() {
            if (Greetd.state === GreetdState.Inactive)
                Qt.callLater(() => username.forceActiveFocus());
        }

        function onReadyToLaunch() {
            challenge.clear();
            root.responseRequired = false;
            root.notice = qsTr("Starting session…");
            Greetd.launch([root.sessionCommand], [
                "XDG_SESSION_TYPE=wayland",
                "XDG_SESSION_DESKTOP=Hyprland",
                "XDG_CURRENT_DESKTOP=Hyprland"
            ]);
        }
    }

    FloatingWindow {
        id: window
        title: qsTr("Phenix sign in")
        visible: true
        color: "#171824"
        implicitWidth: 1024
        implicitHeight: 640

        Rectangle {
            anchors.centerIn: parent
            width: Math.min(420, parent.width - 48)
            height: form.implicitHeight + 64
            radius: 12
            color: "#242636"
            border.color: "#3d4055"

            ColumnLayout {
                id: form
                anchors.fill: parent
                anchors.margins: 32
                spacing: 16

                Text {
                    text: qsTr("Phenix")
                    color: "#b9d1ff"
                    font.pixelSize: 28
                    font.weight: Font.DemiBold
                }

                Text {
                    text: qsTr("Sign in")
                    color: "#e5e8f4"
                    font.pixelSize: 20
                }

                Controls.TextField {
                    id: username
                    Layout.fillWidth: true
                    implicitHeight: 44
                    placeholderText: qsTr("Username")
                    Accessible.name: placeholderText
                    focus: true
                    enabled: root.startingUser && Greetd.available
                    color: "#e5e8f4"
                    placeholderTextColor: "#b8bed2"
                    padding: 12
                    maximumLength: 256
                    selectByMouse: true
                    inputMethodHints: Qt.ImhNoPredictiveText | Qt.ImhNoAutoUppercase
                    onAccepted: root.submit()
                    background: Rectangle {
                        radius: 8
                        color: "#171824"
                        border.color: username.activeFocus ? "#b9d1ff" : "#50556e"
                    }
                }

                Controls.TextField {
                    id: challenge
                    visible: root.responseRequired
                    enabled: visible
                    Layout.fillWidth: true
                    implicitHeight: 44
                    placeholderText: root.echoResponse ? qsTr("Response") : qsTr("Password")
                    Accessible.name: placeholderText
                    echoMode: root.echoResponse ? TextInput.Normal : TextInput.Password
                    passwordMaskDelay: 0
                    color: "#e5e8f4"
                    placeholderTextColor: "#b8bed2"
                    padding: 12
                    inputMethodHints: Qt.ImhNoPredictiveText | Qt.ImhNoAutoUppercase | Qt.ImhHiddenText | Qt.ImhSensitiveData
                    onAccepted: root.submit()
                    background: Rectangle {
                        radius: 8
                        color: "#171824"
                        border.color: challenge.activeFocus ? "#b9d1ff" : "#50556e"
                    }
                }

                Text {
                    readonly property bool unavailable: !Greetd.available || !root.sessionCommand.startsWith("/")
                    Layout.fillWidth: true
                    visible: unavailable || root.notice !== ""
                    wrapMode: Text.Wrap
                    text: unavailable ? qsTr("Login service unavailable.") : root.notice
                    color: unavailable || root.noticeIsError ? "#ffb5c6" : "#bcc5dc"
                    font.pixelSize: 14
                }

                Controls.Button {
                    id: submit
                    Layout.fillWidth: true
                    implicitHeight: 44
                    enabled: Greetd.available && root.sessionCommand.startsWith("/")
                        && (root.startingUser ? username.text.trim().length > 0 : root.responseRequired)
                    text: root.startingUser ? qsTr("Continue") : qsTr("Sign in")
                    onClicked: root.submit()
                    contentItem: Text {
                        text: submit.text
                        color: submit.enabled ? "#172137" : "#b8bed2"
                        font.weight: Font.DemiBold
                        horizontalAlignment: Text.AlignHCenter
                        verticalAlignment: Text.AlignVCenter
                    }
                    background: Rectangle {
                        radius: 8
                        color: submit.enabled ? "#b9d1ff" : "#3d4055"
                        border.color: submit.activeFocus ? "#ffffff" : "transparent"
                        border.width: 2
                    }
                }

                Controls.Button {
                    id: cancel
                    visible: root.responseRequired
                    Layout.fillWidth: true
                    implicitHeight: 40
                    text: qsTr("Cancel")
                    onClicked: {
                        challenge.clear();
                        root.notice = "";
                        root.responseRequired = false;
                        Greetd.cancelSession();
                    }
                }
            }
        }

        Shortcut {
            sequence: "Escape"
            enabled: cancel.visible
            onActivated: cancel.clicked()
        }
    }
}
