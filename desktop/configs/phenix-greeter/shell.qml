import QtQuick
import QtQuick.Controls.Basic as Controls
import QtQuick.Layouts
import Quickshell
import Quickshell.Io
import Quickshell.Services.Greetd
import "theme" as ShellStyle
import "style/Phenix/Style" as UI

ShellRoot {
    id: root

    ShellStyle.PhenixTheme {
        id: theme
    }
    property alias themeTokens: theme
    UI.ThemeBinding {
        tones: theme.controlTones
        motion: UI.MotionPalette {}
        radius: theme.radius
        controlHeight: theme.controlHeight
        unit: theme.unit
        density: theme.density
    }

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
    property string powerStatus: ""

    function logindCall(method: string): list<string> {
        return [busctl, "--system", "--allow-interactive-authorization=no", "call", "org.freedesktop.login1", "/org/freedesktop/login1", "org.freedesktop.login1.Manager", method];
    }

    function canPower(action: string): bool {
        return action === "PowerOff" ? shutdown.available : action === "Reboot" ? restart.available : action === "Hibernate" ? hibernate.available : false;
    }

    function confirmPower(action: string): void {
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
            if (code !== 0)
                capability.available = false;
        }
    }
    PowerCapability {
        id: shutdown
        method: "PowerOff"
    }
    PowerCapability {
        id: restart
        method: "Reboot"
    }
    PowerCapability {
        id: hibernate
        method: "Hibernate"
    }
    Process {
        id: powerRequest
        onExited: (code, _status) => root.powerStatus = code === 0 ? qsTr("Request sent") : qsTr("Request declined")
    }

    property var installedSessions: []
    property var accounts: []
    readonly property string selectedUsername: account.value
    readonly property bool fingerprintEnabled: Quickshell.env("PHENIX_GREETER_FINGERPRINT") === "1"
    property bool retryFingerprint: false
    property bool fingerprintAvailable: false
    readonly property string fingerprintHelper: Quickshell.env("PHENIX_GREETER_FINGERPRINT_HELPER")

    Process {
        running: root.fingerprintHelper !== "" && root.fingerprintEnabled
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
    UI.ClockFormat {
        id: clockFormat
        date: clock.date
        formatLocaleName: root.timeLocaleName
        messageLocaleName: root.locale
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
                root.installedSessions = preferred > 0 ? [catalog[preferred], ...catalog.slice(0, preferred), ...catalog.slice(preferred + 1)] : catalog;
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
    property bool passwordSubmitted: false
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
            passwordSubmitted = false;
            Greetd.createSession(user);
            return;
        }
        if (!responseRequired)
            return;
        responseRequired = false;
        const response = challenge.text;
        passwordSubmitted = !echoResponse && response.length > 0 && !fingerprintEnabled;
        challenge.clear();
        notice = "";
        noticeIsError = false;
        Greetd.respond(response);
    }

    function retryPassword(user: string): void {
        if (root.startingUser && Greetd.available && user && user === root.selectedUsername)
            Greetd.createSession(user);
    }

    Connections {
        target: Greetd

        function onAuthMessage(message, error, responseRequired, echoResponse) {
            const normalPassword = !error && responseRequired && !echoResponse && String(message || "").trim().replace(/:\s*$/, "").toLocaleLowerCase() === qsTr("Password").toLocaleLowerCase();
            // Keep the rejection visible alongside the next empty password field.
            if (!normalPassword || !root.noticeIsError) {
                root.notice = normalPassword ? "" : message;
                root.noticeIsError = error;
            }
            root.echoResponse = echoResponse;
            root.responseRequired = responseRequired;
            challenge.clear();
            if (responseRequired) {
                root.passwordSubmitted = false;
                challenge.forceActiveFocus();
            }
        }

        function resetRetry() {
            challenge.clear();
            root.responseRequired = false;
            root.passwordSubmitted = false;
            root.notice = qsTr("Sign-in failed. Try again.");
            root.noticeIsError = true;
        }

        function onAuthFailure(_message) {
            // Wait for greetd to retire the previous session. Never replay a
            // response, initiate a fingerprint scan or loop on startup failure.
            if (root.passwordSubmitted)
                Qt.callLater(root.retryPassword, root.selectedUsername);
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
                    if (!root.startingUser)
                        return;
                    if (root.retryFingerprint) {
                        root.retryFingerprint = false;
                        root.submit();
                    } else if (root.noticeIsError) {
                        // Text typed after a failure must never enter the username.
                        signInButton.forceActiveFocus();
                    } else {
                        account.forceActiveFocus();
                    }
                });
            }
        }

        function onReadyToLaunch() {
            challenge.clear();
            root.passwordSubmitted = false;
            root.responseRequired = false;
            root.notice = qsTr("Starting session…");
            const selected = desktopSession.matched;
            const args = selected ? [root.sessionHelper, "launch", root.sessionDirectory, selected.id] : [root.sessionCommand];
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
                GradientStop {
                    position: 0
                    color: theme.crust
                }
                GradientStop {
                    position: 0.48
                    color: Qt.tint(theme.crust, Qt.alpha(theme.blue, 0.08))
                }
                GradientStop {
                    position: 1
                    color: theme.crust
                }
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

        UI.AuthSidebar {
            id: sidebar
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.bottom: parent.bottom
            timeText: clockFormat.timeText
            dateText: clockFormat.dateText
            heading: qsTr("Sign in")

            fields: [
                UI.FilterComboBox {
                    id: account
                    Layout.fillWidth: true
                    enabled: root.startingUser
                    focus: true
                    choices: root.accounts
                    idRole: "username"
                    labelRole: "displayName"
                    placeholderText: qsTr("Username")
                    showAvatars: true
                    onAccepted: root.submit()
                },
                UI.PasswordField {
                    id: challenge
                    Layout.fillWidth: true
                    visible: root.responseRequired || (root.fingerprintAvailable && root.selectedUsername !== "")
                    readOnly: !root.responseRequired
                    activeFocusOnTab: root.responseRequired
                    placeholderText: !root.responseRequired
                        ? (root.startingUser ? qsTr("Continue to enter a password") : qsTr("Waiting for password prompt…"))
                        : (root.echoResponse ? qsTr("Response") : qsTr("Password"))
                    Accessible.description: root.responseRequired ? "" : qsTr("Password entry is not ready yet.")
                    secret: !(root.responseRequired && root.echoResponse)
                    trailingControlWidth: fingerprint.visible ? fingerprint.width : 0
                    inputMethodHints: Qt.ImhNoPredictiveText | Qt.ImhNoAutoUppercase | Qt.ImhHiddenText | Qt.ImhSensitiveData
                    onAccepted: if (root.responseRequired) root.submit()

                    Controls.ToolButton {
                        id: fingerprint
                        anchors.right: parent.right
                        anchors.verticalCenter: parent.verticalCenter
                        width: 44
                        height: challenge.height
                        visible: root.fingerprintAvailable && challenge.text.length === 0 && !(root.responseRequired && root.echoResponse)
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

                        background: UI.FieldEndSurface {
                            field: challenge
                            highlighted: fingerprint.activeFocus || fingerprint.hovered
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
                },
                Text {
                    readonly property bool unavailable: !Greetd.available || !root.sessionCommand.startsWith("/")
                    Layout.fillWidth: true
                    visible: unavailable || root.notice !== ""
                    wrapMode: Text.Wrap
                    textFormat: Text.PlainText
                    text: unavailable ? qsTr("Login service unavailable.") : root.notice
                    color: unavailable || root.noticeIsError ? theme.red : theme.subtext1
                    font.pixelSize: 13
                },
                UI.PlainButton {
                    id: signInButton
                    primary: true
                    Layout.fillWidth: true
                    enabled: Greetd.available && root.sessionCommand.startsWith("/") && (root.startingUser ? root.selectedUsername !== "" : root.responseRequired)
                    text: root.startingUser ? qsTr("Continue") : qsTr("Sign in")
                    font.weight: Font.DemiBold
                    onClicked: root.submit()
                },
                UI.PlainButton {
                    id: cancel
                    visible: !root.startingUser && Greetd.state !== GreetdState.Launching
                    Layout.fillWidth: true
                    text: qsTr("Cancel")
                    onClicked: {
                        challenge.clear();
                        root.notice = "";
                        root.noticeIsError = false;
                        root.passwordSubmitted = false;
                        root.responseRequired = false;
                        Greetd.cancelSession();
                    }
                }
            ]
            options: [
                RowLayout {
                    Layout.fillWidth: true
                    spacing: theme.layout.gap("controls")

                    UI.AuthInputStatus {
                        Layout.fillWidth: true
                        layoutName: root.keyboardLayout
                        layoutVariant: root.keyboardVariant
                        formatsLocale: clockFormat.formatLocale.name
                        interfaceLocale: root.locale
                    }

                    UI.FilterComboBox {
                        id: desktopSession
                        Layout.preferredWidth: Math.min(200, Math.round(sidebar.width / 2))
                        visible: root.installedSessions.length > 0
                        enabled: root.startingUser
                        choices: root.installedSessions
                        placeholderText: qsTr("Desktop session")
                        openAbove: true
                        Accessible.name: qsTr("Desktop session")
                    }
                },
                ShellStyle.AuthPowerRow {
                    theme: root.themeTokens
                    id: sessionPower
                    Layout.fillWidth: true
                    canHibernate: hibernate.available
                    canRestart: restart.available
                    canShutdown: shutdown.available
                    busy: powerRequest.running
                    status: root.powerStatus
                    onConfirmed: operation => root.confirmPower(operation)
                }
            ]
        }

        Shortcut {
            sequence: "Escape"
            enabled: sessionPower.pendingAction !== "" || cancel.visible
            onActivated: {
                if (!sessionPower.cancelConfirmation())
                    cancel.clicked();
            }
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
