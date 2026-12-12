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
    property alias themeTokens: theme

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
    readonly property var accountChoices: accounts.concat([{username: "", displayName: qsTr("Other user…"), avatar: ""}])
    property bool manualEntry: accounts.length === 0
    readonly property string selectedUsername: manualEntry ? username.text.trim() : accountChoices[account.currentIndex]?.username ?? ""
    property bool fingerprintAvailable: false
    readonly property string fingerprintHelper: Quickshell.env("PHENIX_GREETER_FINGERPRINT_HELPER")

    Process {
        running: root.fingerprintHelper !== "" && Quickshell.env("PHENIX_GREETER_FINGERPRINT") === "1"
        command: [root.fingerprintHelper]
        stdout: StdioCollector {
            onStreamFinished: root.fingerprintAvailable = text.trim() === "true"
        }
    }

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
            const user = selectedUsername;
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
                Qt.callLater(() => root.manualEntry ? username.forceActiveFocus() : account.forceActiveFocus());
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
        fullscreen: true
        color: theme.crust
        implicitWidth: 1280
        implicitHeight: 800

        Rectangle {
            id: artwork
            anchors.left: parent.left
            anchors.right: sidebar.left
            anchors.top: parent.top
            anchors.bottom: parent.bottom
            gradient: Gradient {
                GradientStop { position: 0; color: theme.crust }
                GradientStop { position: 0.48; color: Qt.tint(theme.crust, Qt.alpha(theme.blue, 0.08)) }
                GradientStop { position: 1; color: theme.crust }
            }

            Image {
                anchors.centerIn: parent
                width: parent.width * 0.60
                height: parent.height * 0.64
                fillMode: Image.PreserveAspectFit
                source: "assets/rising.svg"
                sourceSize.width: Math.ceil(width * 2)
                sourceSize.height: Math.ceil(height * 2)
            }
        }

        Rectangle {
            id: sidebar
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.bottom: parent.bottom
            width: Math.min(parent.width, Math.max(Math.min(360, parent.width), Math.min(440, parent.width / 4)))
            color: theme.mantle

            Rectangle {
                width: 1
                height: parent.height
                color: theme.surface0
            }

            Controls.ScrollView {
                id: viewport
                anchors.fill: parent
                contentWidth: availableWidth
                contentHeight: Math.max(availableHeight, 590)
                clip: true

                Item {
                    width: viewport.availableWidth
                    height: viewport.contentHeight
                    readonly property int inset: Math.min(theme.panelInset + theme.unit * 2, Math.floor(width / 8))

                    ColumnLayout {
                        id: dates
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.top: parent.top
                        anchors.margins: parent.inset
                        anchors.topMargin: Math.round(parent.height * 0.082)
                        spacing: 0

                        Text {
                            text: {
                                const locale = Qt.locale();
                                const format = locale.timeFormat(Locale.ShortFormat).replace(/([:.]\s*)s{1,2}\b/g, "");
                                return clock.date.toLocaleTimeString(locale, format);
                            }
                            color: theme.text
                            font.pixelSize: Math.min(68, Math.floor(sidebar.width / 6))
                        }

                        Text {
                            text: clock.date.toLocaleDateString(Qt.locale(), "dddd, d MMMM")
                            color: theme.subtext1
                            font.pixelSize: 17
                        }
                    }

                    ColumnLayout {
                        id: form
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.leftMargin: parent.inset
                        anchors.rightMargin: parent.inset
                        spacing: theme.unit * 3

                        Text {
                            text: qsTr("Sign in")
                            color: theme.text
                            font.pixelSize: 25
                            font.weight: Font.DemiBold
                        }

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: theme.unit * 2

                            ShellStyle.PlainComboBox {
                                id: account
                                theme: root.themeTokens
                                Layout.fillWidth: true
                                enabled: root.startingUser
                                implicitHeight: Math.max(40, theme.controlHeight + theme.unit * 4)
                                Accessible.name: qsTr("User account")
                                model: root.accountChoices
                                textRole: "displayName"
                                displayText: root.manualEntry ? qsTr("Other user…") : currentText
                                focus: true
                                leftPadding: currentIndex >= 0 && !root.manualEntry ? 42 : theme.unit * 3
                                onActivated: index => {
                                    root.manualEntry = !root.accountChoices[index]?.username;
                                    if (root.manualEntry)
                                        Qt.callLater(() => username.forceActiveFocus());
                                }

                                Rectangle {
                                    anchors.left: parent.left
                                    anchors.leftMargin: theme.unit * 2
                                    anchors.verticalCenter: parent.verticalCenter
                                    visible: account.currentIndex >= 0 && !root.manualEntry
                                    width: 26
                                    height: 26
                                    radius: 13
                                    color: theme.surface0

                                    Text {
                                        anchors.centerIn: parent
                                        visible: selectedAvatar.status !== Image.Ready
                                        text: (root.accountChoices[account.currentIndex]?.displayName ?? "?").slice(0, 1).toUpperCase()
                                        color: theme.blue
                                        font.weight: Font.DemiBold
                                    }

                                    Image {
                                        id: selectedAvatar
                                        anchors.fill: parent
                                        source: root.accountChoices[account.currentIndex]?.avatar ?? ""
                                        sourceSize.width: 52
                                        sourceSize.height: 52
                                        fillMode: Image.PreserveAspectFit
                                        asynchronous: true
                                    }
                                }

                                delegate: Controls.ItemDelegate {
                                    required property int index
                                    width: account.width
                                    height: 42
                                    highlighted: account.highlightedIndex === index
                                    Accessible.name: root.accountChoices[index]?.displayName ?? ""
                                    contentItem: RowLayout {
                                        spacing: theme.unit * 2

                                        Rectangle {
                                            visible: !!root.accountChoices[index]?.username
                                            Layout.preferredHeight: 28
                                            Layout.preferredWidth: 28
                                            radius: 14
                                            color: theme.surface0
                                            Text {
                                                anchors.centerIn: parent
                                                visible: avatar.status !== Image.Ready
                                                text: (root.accountChoices[index]?.displayName ?? "?").slice(0, 1).toUpperCase()
                                                color: theme.blue
                                            }
                                            Image {
                                                id: avatar
                                                anchors.fill: parent
                                                source: root.accountChoices[index]?.avatar ?? ""
                                                sourceSize.width: 56
                                                sourceSize.height: 56
                                                fillMode: Image.PreserveAspectFit
                                                asynchronous: true
                                            }
                                        }

                                        Text {
                                            Layout.fillWidth: true
                                            text: root.accountChoices[index]?.displayName ?? ""
                                            textFormat: Text.PlainText
                                            color: theme.text
                                            elide: Text.ElideRight
                                        }
                                    }
                                }
                            }

                            // Hooked to the actual PAM capability probe in the greeter package.
                            ShellStyle.PlainButton {
                                id: fingerprint
                                theme: root.themeTokens
                                visible: root.fingerprintAvailable
                                enabled: root.startingUser && root.selectedUsername !== ""
                                Layout.preferredWidth: implicitHeight
                                Accessible.name: qsTr("Start fingerprint sign-in")
                                onClicked: root.submit()

                                contentItem: Item {
                                    Image {
                                        anchors.centerIn: parent
                                        width: 24
                                        height: 24
                                        source: "assets/fingerprint-blue.svg"
                                    }
                                }
                            }
                        }

                        ShellStyle.PlainTextField {
                            id: username
                            theme: root.themeTokens
                            Layout.fillWidth: true
                            visible: root.manualEntry
                            enabled: root.startingUser && Greetd.available
                            placeholderText: qsTr("Username")
                            maximumLength: 256
                            selectByMouse: true
                            inputMethodHints: Qt.ImhNoPredictiveText | Qt.ImhNoAutoUppercase
                            onAccepted: root.submit()
                        }

                        ShellStyle.PlainTextField {
                            id: challenge
                            theme: root.themeTokens
                            Layout.fillWidth: true
                            visible: root.responseRequired
                            enabled: visible
                            placeholderText: root.echoResponse ? qsTr("Response") : qsTr("Password")
                            echoMode: root.echoResponse ? TextInput.Normal : TextInput.Password
                            passwordMaskDelay: 0
                            inputMethodHints: Qt.ImhNoPredictiveText | Qt.ImhNoAutoUppercase | Qt.ImhHiddenText | Qt.ImhSensitiveData
                            onAccepted: root.submit()
                        }

                        Text {
                            readonly property bool unavailable: !Greetd.available || !root.sessionCommand.startsWith("/")
                            Layout.fillWidth: true
                            visible: unavailable || root.notice !== ""
                            wrapMode: Text.Wrap
                            textFormat: Text.PlainText
                            text: unavailable ? qsTr("Login service unavailable.") : root.notice
                            color: unavailable || root.noticeIsError ? theme.red : theme.subtext1
                            font.pixelSize: 13
                        }

                        ShellStyle.PlainButton {
                            id: submit
                            theme: root.themeTokens
                            primary: true
                            Layout.fillWidth: true
                            enabled: Greetd.available && root.sessionCommand.startsWith("/")
                                && (root.startingUser ? root.selectedUsername !== "" : root.responseRequired)
                            text: root.startingUser ? qsTr("Continue") : qsTr("Sign in")
                            font.weight: Font.DemiBold
                            onClicked: root.submit()
                        }

                        ShellStyle.PlainButton {
                            id: cancel
                            theme: root.themeTokens
                            visible: !root.startingUser && Greetd.state !== GreetdState.Launching
                            Layout.fillWidth: true
                            text: qsTr("Cancel")
                            onClicked: {
                                challenge.clear();
                                root.notice = "";
                                root.responseRequired = false;
                                Greetd.cancelSession();
                            }
                        }

                        Keys.onReturnPressed: event => {
                            if (submit.enabled && account.activeFocus && !account.popup.opened) {
                                root.submit();
                                event.accepted = true;
                            }
                        }
                    }

                    ColumnLayout {
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.bottom: parent.bottom
                        anchors.margins: parent.inset
                        spacing: theme.unit * 3

                        Rectangle {
                            Layout.fillWidth: true
                            implicitHeight: 1
                            color: theme.surface0
                        }

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: theme.unit * 2

                            Text {
                                Layout.fillWidth: true
                                text: root.keyboardLayout.toUpperCase()
                                    + (root.keyboardVariant ? " (" + root.keyboardVariant + ")" : "")
                                    + " · " + root.locale.split(".")[0]
                                Accessible.name: qsTr("Keyboard: %1. Locale: %2.").arg(root.keyboardLayout).arg(root.locale)
                                color: theme.subtext1
                                font.pixelSize: 12
                                elide: Text.ElideRight
                            }

                            ShellStyle.PlainComboBox {
                                id: desktopSession
                                theme: root.themeTokens
                                Layout.preferredWidth: sidebar.width * 0.49
                                visible: root.installedSessions.length > 0
                                enabled: root.startingUser
                                model: root.installedSessions
                                textRole: "name"
                                font.pixelSize: 13
                                Accessible.name: qsTr("Desktop session")
                            }
                        }
                    }
                }
            }
        }

        Shortcut {
            sequence: "Escape"
            enabled: cancel.visible
            onActivated: cancel.clicked()
        }

        Shortcut {
            sequence: "Ctrl+U"
            enabled: root.startingUser
            onActivated: {
                root.manualEntry = true;
                account.currentIndex = root.accountChoices.length - 1;
                Qt.callLater(() => username.forceActiveFocus());
            }
        }

        Shortcut {
            sequence: "Ctrl+S"
            enabled: desktopSession.enabled && desktopSession.visible
            onActivated: desktopSession.forceActiveFocus()
        }
    }
}
