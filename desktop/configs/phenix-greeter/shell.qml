import QtQuick
import QtQuick.Controls.Basic as Controls
import QtQuick.Layouts
import Quickshell
import Quickshell.Io
import Quickshell.Services.Greetd
import "theme" as ShellStyle

ShellRoot {
    id: root

    ShellStyle.PhenixTheme { id: theme }

    readonly property string sessionCommand: Quickshell.env("PHENIX_GREETER_SESSION")
    readonly property string sessionHelper: Quickshell.env("PHENIX_GREETER_SESSION_HELPER")
    readonly property string sessionDirectory: Quickshell.env("PHENIX_GREETER_SESSION_DIR")
    readonly property string defaultSession: Quickshell.env("PHENIX_GREETER_DEFAULT_ID")
    readonly property string accountsHelper: Quickshell.env("PHENIX_GREETER_ACCOUNTS_HELPER")
    readonly property string keyboardLayout: Quickshell.env("XKB_DEFAULT_LAYOUT") || "us"
    readonly property string keyboardVariant: Quickshell.env("XKB_DEFAULT_VARIANT")
    readonly property string locale: Quickshell.env("LC_ALL") || Quickshell.env("LC_MESSAGES") || Quickshell.env("LANG") || Qt.locale().name
    readonly property var hiddenUsers: root.loadList(Quickshell.env("PHENIX_GREETER_HIDDEN_USERS"))
    property var installedSessions: []
    property var accounts: []

    function loadList(output) {
        try {
            const values = JSON.parse(output);
            return Array.isArray(values) ? values : [];
        } catch (_error) {
            return [];
        }
    }

    SystemClock {
        id: clock
        precision: SystemClock.Minutes
    }

    Process {
        running: root.sessionDirectory !== "" && root.sessionHelper !== ""
        command: [root.sessionHelper, "list", root.sessionDirectory]
        stdout: StdioCollector {
            onStreamFinished: {
                const catalog = root.loadList(text);
                const preferred = catalog.findIndex(entry => entry.id === root.defaultSession);
                root.installedSessions = preferred > 0
                    ? [catalog[preferred], ...catalog.slice(0, preferred), ...catalog.slice(preferred + 1)]
                    : catalog;
            }
        }
    }

    Process {
        running: root.accountsHelper !== ""
        command: [root.accountsHelper]
        stdout: StdioCollector {
            onStreamFinished: root.accounts = root.loadList(text).filter(entry => !root.hiddenUsers.includes(entry.username))
        }
    }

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
            const selected = root.installedSessions[desktopSession.currentIndex];
            const args = selected && selected.id !== root.defaultSession
                ? [root.sessionHelper, "launch", root.sessionDirectory, selected.id]
                : [root.sessionCommand];
            Greetd.launch(args, selected && selected.id !== root.defaultSession ? [
                "XDG_SESSION_TYPE=wayland",
                "XDG_SESSION_DESKTOP=" + selected.id
            ] : [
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
        color: theme.mantle
        implicitWidth: 1024
        implicitHeight: 640

        Controls.Control {
            anchors.centerIn: parent
            width: Math.min(420, parent.width - 48)
            height: form.implicitHeight + theme.panelInset * 2
            palette.window: theme.mantle
            palette.base: theme.base
            palette.button: theme.surface0
            palette.buttonText: theme.text
            palette.text: theme.text
            palette.windowText: theme.text
            palette.highlight: theme.blue
            palette.highlightedText: theme.crust
            background: Rectangle {
                radius: theme.radius
                color: theme.base
                border.color: theme.surface1
            }

            ColumnLayout {
                id: form
                anchors.fill: parent
                anchors.margins: theme.panelInset
                spacing: theme.sectionGap

                RowLayout {
                    Layout.fillWidth: true
                    spacing: theme.unit * 3

                    Text {
                        text: clock.date.toLocaleTimeString(Qt.locale(), Locale.ShortFormat)
                        color: theme.text
                        font.pixelSize: 24
                    }

                    Item {
                        Layout.fillWidth: true
                    }

                    Text {
                        text: qsTr("Keyboard: %1").arg(root.keyboardLayout.toUpperCase()
                            + (root.keyboardVariant ? " (" + root.keyboardVariant + ")" : ""))
                            + "\n" + qsTr("Locale: %1").arg(root.locale)
                        horizontalAlignment: Text.AlignRight
                        color: theme.subtext1
                        font.pixelSize: 12
                    }
                }

                Text {
                    text: qsTr("Phenix")
                    color: theme.blue
                    font.pixelSize: 28
                    font.weight: Font.DemiBold
                }

                Text {
                    text: qsTr("Sign in")
                    color: theme.text
                    font.pixelSize: 20
                }

                Controls.ComboBox {
                    id: account
                    Layout.fillWidth: true
                    visible: root.startingUser && root.accounts.length > 0
                    implicitHeight: Math.max(36, theme.controlHeight + theme.unit * 3)
                    Accessible.name: qsTr("Choose an account")
                    model: root.accounts
                    textRole: "displayName"
                    currentIndex: root.accounts.findIndex(entry => entry.username === username.text)
                    displayText: currentIndex < 0 ? qsTr("Choose an account") : currentText
                    onActivated: index => {
                        username.text = root.accounts[index].username;
                        username.forceActiveFocus();
                    }
                    delegate: Controls.ItemDelegate {
                        required property int index
                        width: account.width
                        height: 48
                        highlighted: account.highlightedIndex === index
                        Accessible.name: root.accounts[index]?.displayName ?? ""
                        contentItem: RowLayout {
                            spacing: theme.unit * 3
                            Rectangle {
                                Layout.preferredHeight: 28
                                Layout.preferredWidth: 28
                                radius: 14
                                color: theme.surface1
                                Text {
                                    anchors.centerIn: parent
                                    visible: avatar.status !== Image.Ready
                                    text: (root.accounts[index]?.displayName ?? "?").slice(0, 1).toUpperCase()
                                    color: theme.text
                                }
                                Image {
                                    id: avatar
                                    anchors.fill: parent
                                    source: root.accounts[index]?.avatar ?? ""
                                    sourceSize.width: 56
                                    sourceSize.height: 56
                                    fillMode: Image.PreserveAspectFit
                                    asynchronous: true
                                }
                            }
                            Text {
                                Layout.fillWidth: true
                                text: root.accounts[index]?.displayName ?? ""
                                textFormat: Text.PlainText
                                elide: Text.ElideRight
                            }
                        }
                    }
                }

                Controls.TextField {
                    id: username
                    Layout.fillWidth: true
                    implicitHeight: Math.max(40, theme.controlHeight + theme.unit * 4)
                    placeholderText: qsTr("Username")
                    Accessible.name: placeholderText
                    focus: true
                    enabled: root.startingUser && Greetd.available
                    color: theme.text
                    placeholderTextColor: theme.subtext1
                    padding: theme.unit * 3
                    maximumLength: 256
                    selectByMouse: true
                    inputMethodHints: Qt.ImhNoPredictiveText | Qt.ImhNoAutoUppercase
                    onAccepted: root.submit()
                    background: Rectangle {
                        radius: Math.max(0, theme.radius - theme.unit)
                        color: theme.mantle
                        border.color: username.activeFocus ? theme.blue : theme.surface2
                    }
                }

                Controls.ComboBox {
                    id: desktopSession
                    Layout.fillWidth: true
                    implicitHeight: Math.max(36, theme.controlHeight + theme.unit * 3)
                    visible: root.installedSessions.length > 0
                    enabled: root.startingUser
                    model: root.installedSessions
                    textRole: "name"
                    Accessible.name: qsTr("Desktop session")
                    displayText: qsTr("Session: %1").arg(currentText)
                }

                Controls.TextField {
                    id: challenge
                    visible: root.responseRequired
                    enabled: visible
                    Layout.fillWidth: true
                    implicitHeight: Math.max(40, theme.controlHeight + theme.unit * 4)
                    placeholderText: root.echoResponse ? qsTr("Response") : qsTr("Password")
                    Accessible.name: placeholderText
                    echoMode: root.echoResponse ? TextInput.Normal : TextInput.Password
                    passwordMaskDelay: 0
                    color: theme.text
                    placeholderTextColor: theme.subtext1
                    padding: theme.unit * 3
                    inputMethodHints: Qt.ImhNoPredictiveText | Qt.ImhNoAutoUppercase | Qt.ImhHiddenText | Qt.ImhSensitiveData
                    onAccepted: root.submit()
                    background: Rectangle {
                        radius: Math.max(0, theme.radius - theme.unit)
                        color: theme.mantle
                        border.color: challenge.activeFocus ? theme.blue : theme.surface2
                    }
                }

                Text {
                    readonly property bool unavailable: !Greetd.available || !root.sessionCommand.startsWith("/")
                    Layout.fillWidth: true
                    visible: unavailable || root.notice !== ""
                    wrapMode: Text.Wrap
                    text: unavailable ? qsTr("Login service unavailable.") : root.notice
                    color: unavailable || root.noticeIsError ? theme.red : theme.subtext1
                    font.pixelSize: 14
                }

                Controls.Button {
                    id: submit
                    Layout.fillWidth: true
                    implicitHeight: Math.max(40, theme.controlHeight + theme.unit * 4)
                    enabled: Greetd.available && root.sessionCommand.startsWith("/")
                        && (root.startingUser ? username.text.trim().length > 0 : root.responseRequired)
                    text: root.startingUser ? qsTr("Continue") : qsTr("Sign in")
                    onClicked: root.submit()
                    contentItem: Text {
                        text: submit.text
                        color: submit.enabled ? theme.crust : theme.subtext1
                        font.weight: Font.DemiBold
                        horizontalAlignment: Text.AlignHCenter
                        verticalAlignment: Text.AlignVCenter
                    }
                    background: Rectangle {
                        radius: Math.max(0, theme.radius - theme.unit)
                        color: submit.enabled ? theme.blue : theme.surface1
                        border.color: submit.activeFocus ? "#ffffff" : "transparent"
                        border.width: 2
                    }
                }

                Controls.Button {
                    id: cancel
                    visible: root.responseRequired
                    Layout.fillWidth: true
                    implicitHeight: Math.max(36, theme.controlHeight + theme.unit * 3)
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
