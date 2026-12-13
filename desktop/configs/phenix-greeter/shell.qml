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
    readonly property string busctl: Quickshell.env("PHENIX_GREETER_BUSCTL")
    property string powerConfirmation: ""
    property string powerStatus: ""

    function logindCall(method: string): list<string> {
        return [busctl, "--system", "--allow-interactive-authorization=no", "call", "org.freedesktop.login1", "/org/freedesktop/login1", "org.freedesktop.login1.Manager", method];
    }

    function canPower(action: string): bool {
        return action === "PowerOff" ? shutdown.available : action === "Reboot" ? restart.available : action === "Hibernate" ? hibernate.available : false;
    }

    function choosePower(action: string): void {
        if (canPower(action) && !powerRequest.running) {
            powerConfirmation = action;
            powerStatus = "";
        }
    }

    function confirmPower(): void {
        const action = powerConfirmation;
        powerConfirmation = "";
        if (!canPower(action) || powerRequest.running)
            return;
        powerStatus = qsTr("Sending request…");
        powerRequest.command = logindCall(action).concat(["b", "false"]);
        powerRequest.running = true;
    }

    component PowerCapability: Process {
        id: capability
        required property string method
        property bool available: false
        running: root.busctl !== ""
        command: root.logindCall("Can" + method)
        stdout: StdioCollector {
            onStreamFinished: capability.available = text.trim() === 's "yes"'
        }
        onExited: (code, _status) => {
            if (code !== 0) capability.available = false;
        }
    }
    PowerCapability { id: shutdown; method: "PowerOff" }
    PowerCapability { id: restart; method: "Reboot" }
    PowerCapability { id: hibernate; method: "Hibernate" }
    Process {
        id: powerRequest
        onExited: (code, _status) => root.powerStatus = code === 0 ? qsTr("Request sent") : qsTr("Request declined")
    }

    property var installedSessions: []
    property var accounts: []
    readonly property string selectedUsername: account.value
    property bool retryFingerprint: false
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

    readonly property string timeLocaleName: Quickshell.env("LC_ALL") || Quickshell.env("LC_TIME") || Quickshell.env("PHENIX_DEFAULT_TIME_LOCALE") || Quickshell.env("LANG")
    readonly property var timeLocale: timeLocaleName ? Qt.locale(timeLocaleName.split(".")[0]) : Qt.locale()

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
            if (desktopSession.custom) {
                notice = qsTr("Choose an installed session, or register your custom session in Nix.");
                noticeIsError = true;
                return;
            }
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
            const normalPassword = !error && responseRequired && !echoResponse
                && String(message || "").trim().replace(/:\s*$/, "").toLocaleLowerCase()
                    === qsTr("Password").toLocaleLowerCase();
            root.notice = normalPassword ? "" : message;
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
            if (Greetd.state === GreetdState.Inactive) {
                Qt.callLater(() => {
                    if (root.retryFingerprint) {
                        root.retryFingerprint = false;
                        root.submit();
                    } else {
                        account.forceActiveFocus();
                    }
                });
            }
        }

        function onReadyToLaunch() {
            challenge.clear();
            root.responseRequired = false;
            root.notice = qsTr("Starting session…");
            const selected = desktopSession.matched;
            const args = selected
                ? [root.sessionHelper, "launch", root.sessionDirectory, selected.id]
                : [root.sessionCommand];
            Greetd.launch(args, ["XDG_SESSION_TYPE=wayland"]);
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
                contentHeight: Math.max(availableHeight, 700)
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
                                const locale = root.timeLocale;
                                const format = locale.timeFormat(Locale.ShortFormat).replace(/([:.]\s*)s{1,2}\b/g, "");
                                return clock.date.toLocaleTimeString(locale, format);
                            }
                            color: theme.text
                            font.pixelSize: Math.min(68, Math.floor(sidebar.width / 6))
                        }

                        Text {
                            text: clock.date.toLocaleDateString(root.timeLocale, Locale.LongFormat)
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

                        ShellStyle.FilterComboBox {
                            id: account
                            theme: root.themeTokens
                            Layout.fillWidth: true
                            enabled: root.startingUser
                            focus: true
                            implicitHeight: Math.max(40, theme.controlHeight + theme.unit * 4)
                            choices: root.accounts
                            idRole: "username"
                            labelRole: "displayName"
                            placeholderText: qsTr("Username")
                            showAvatars: true
                            onAccepted: root.submit()
                        }

                        ShellStyle.PlainTextField {
                            id: challenge
                            theme: root.themeTokens
                            Layout.fillWidth: true
                            visible: root.responseRequired || (root.fingerprintAvailable && root.selectedUsername !== "")
                            readOnly: !root.responseRequired
                            placeholderText: root.responseRequired && root.echoResponse ? qsTr("Response") : qsTr("Password")
                            echoMode: root.responseRequired && root.echoResponse ? TextInput.Normal : TextInput.Password
                            passwordMaskDelay: 0
                            rightPadding: fingerprint.visible ? fingerprint.width + theme.unit : theme.unit * 3
                            inputMethodHints: Qt.ImhNoPredictiveText | Qt.ImhNoAutoUppercase | Qt.ImhHiddenText | Qt.ImhSensitiveData
                            onAccepted: root.submit()

                            Controls.ToolButton {
                                id: fingerprint
                                anchors.right: parent.right
                                anchors.verticalCenter: parent.verticalCenter
                                width: 44
                                height: challenge.height
                                visible: root.fingerprintAvailable && challenge.text.length === 0
                                    && !(root.responseRequired && root.echoResponse)
                                enabled: root.startingUser || root.responseRequired
                                Accessible.name: qsTr("Use fingerprint")
                                onClicked: {
                                    if (root.startingUser) {
                                        root.submit();
                                    } else if (root.responseRequired) {
                                        root.retryFingerprint = true;
                                        root.responseRequired = false;
                                        Greetd.cancelSession();
                                    }
                                }

                                background: Rectangle {
                                    color: fingerprint.activeFocus || fingerprint.hovered ? theme.surface0 : "transparent"
                                    radius: Math.max(0, theme.radius - theme.unit)
                                }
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
                                    + " · " + root.timeLocale.name
                                Accessible.name: qsTr("Keyboard: %1. Date and time locale: %2. Message locale: %3.").arg(root.keyboardLayout).arg(root.timeLocale.name).arg(root.locale)
                                color: theme.subtext1
                                font.pixelSize: 12
                                elide: Text.ElideRight
                            }

                            ShellStyle.FilterComboBox {
                                id: desktopSession
                                theme: root.themeTokens
                                Layout.preferredWidth: sidebar.width * 0.49
                                visible: root.installedSessions.length > 0
                                enabled: root.startingUser
                                choices: root.installedSessions
                                placeholderText: qsTr("Desktop session")
                                openAbove: true
                                Accessible.name: qsTr("Desktop session")
                            }
                        }

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: theme.unit * 2
                            visible: root.powerConfirmation === "" && (shutdown.available || restart.available || hibernate.available)
                            ShellStyle.LockSessionIconButton {
                                Layout.fillWidth: true
                                Layout.preferredWidth: 1
                                theme: root.themeTokens
                                visible: shutdown.available
                                iconName: "system-shutdown-symbolic"
                                accent: theme.red
                                text: qsTr("Shutdown")
                                onClicked: root.choosePower("PowerOff")
                            }
                            ShellStyle.LockSessionIconButton {
                                Layout.fillWidth: true
                                Layout.preferredWidth: 1
                                theme: root.themeTokens
                                visible: restart.available
                                iconName: "system-reboot-symbolic"
                                accent: theme.peach
                                text: qsTr("Restart")
                                onClicked: root.choosePower("Reboot")
                            }
                            ShellStyle.LockSessionIconButton {
                                Layout.fillWidth: true
                                Layout.preferredWidth: 1
                                theme: root.themeTokens
                                visible: hibernate.available
                                iconName: "system-suspend-hibernate-symbolic"
                                fallbackIconName: "weather-clear-night-symbolic"
                                accent: theme.sapphire
                                text: qsTr("Hibernate")
                                onClicked: root.choosePower("Hibernate")
                            }
                        }

                        Text {
                            Layout.fillWidth: true
                            visible: root.powerConfirmation !== "" || root.powerStatus !== ""
                            color: theme.subtext1
                            wrapMode: Text.Wrap
                            text: root.powerConfirmation === "PowerOff" ? qsTr("Shut down this computer?") : root.powerConfirmation === "Reboot" ? qsTr("Restart this computer?") : root.powerConfirmation === "Hibernate" ? qsTr("Hibernate this computer?") : root.powerStatus
                        }

                        RowLayout {
                            Layout.fillWidth: true
                            visible: root.powerConfirmation !== ""
                            spacing: theme.unit * 2
                            ShellStyle.PlainButton {
                                Layout.fillWidth: true
                                theme: root.themeTokens
                                text: qsTr("Cancel")
                                onClicked: root.powerConfirmation = ""
                            }
                            ShellStyle.PlainButton {
                                Layout.fillWidth: true
                                theme: root.themeTokens
                                text: qsTr("Confirm")
                                onClicked: root.confirmPower()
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
            sequences: ["Alt+U", "Ctrl+U"]
            context: Qt.ApplicationShortcut
            enabled: root.startingUser
            onActivated: account.selectText()
        }

        Shortcut {
            sequences: ["Alt+S", "Ctrl+S"]
            context: Qt.ApplicationShortcut
            enabled: desktopSession.enabled && desktopSession.visible
            onActivated: desktopSession.selectText()
        }
    }
}
